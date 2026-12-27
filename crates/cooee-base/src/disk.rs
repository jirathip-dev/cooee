use std::{
    fmt::Write as _,
    fs,
    io::{self, Read as _},
    path::Path,
    time::UNIX_EPOCH,
};

use toml_edit::{DocumentMut, Item, Table};

/// A save refused: its files changed on disk since they were read.
#[derive(Debug, thiserror::Error)]
#[error("{0} changed on disk, reload")]
pub struct Stale(pub String);

/// The version of `files` as they are on disk: from each one's mtime, size and content hash, or that it is missing, or there but not readable.
#[must_use]
pub fn version<const N: usize>(files: &[impl AsRef<Path>; N]) -> String {
    read(files).1
}

/// What each of `files` holds, with the [`version`] of just those bytes: a save landing meanwhile never gives old bytes its new version.
#[must_use]
pub fn read<const N: usize>(files: &[impl AsRef<Path>; N]) -> ([io::Result<Vec<u8>>; N], String) {
    let mut all = String::new();
    let held = files.each_ref().map(|f| {
        let one = opened(f.as_ref());
        let (nanos, size, hash) = one.as_ref().map_or_default(|(m, b)| {
            let since = m.modified().ok();
            let since = since.and_then(|t| t.duration_since(UNIX_EPOCH).ok());
            (since.map_or(0, |d| d.as_nanos()), m.len(), crate::sha256(b))
        });
        let unread = one.as_ref().err().map(io::Error::kind);
        match unread.filter(|k| *k != io::ErrorKind::NotFound) {
            Some(why) => writeln!(all, "unread: {why:?}").ok(),
            None => writeln!(all, "{nanos}:{size}:{hash}").ok(),
        };
        one.map(|(_, b)| b)
    });
    let version = crate::sha256(all.as_bytes()).chars().take(16).collect();
    (held, version)
}

/// The text at `path`, none when nothing is there; a link to a missing file is there, so an error like any other file that can't be read.
pub fn text(path: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(path).map_err(|e| unopened(path, e)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        text => text.map(Some),
    }
}

fn unopened(path: &Path, e: io::Error) -> io::Error {
    if e.kind() == io::ErrorKind::NotFound && fs::symlink_metadata(path).is_ok() {
        return io::Error::other("a link to a file that isn't there");
    }
    e
}

fn opened(path: &Path) -> io::Result<(fs::Metadata, Vec<u8>)> {
    let mut file = fs::File::open(path).map_err(|e| unopened(path, e))?;
    let (meta, mut bytes) = (file.metadata()?, Vec::new());
    file.read_to_end(&mut bytes)?;
    Ok((meta, bytes))
}

/// `text` with only the keys that differ between TOML `was` and `now` changed; every other line and comment stays.
pub fn patch(text: &str, was: &str, now: &str) -> io::Result<String> {
    let bad = |e: String| io::Error::new(io::ErrorKind::InvalidData, e);
    let mut doc: DocumentMut = text.parse().map_err(|e| bad(format!("{e}")))?;
    let mut items: DocumentMut = now.parse().map_err(|e| bad(format!("{e}")))?;
    items.as_table_mut().iter_mut().for_each(|(_, i)| loose(i));
    let parse = |t: &str| toml::from_str::<toml::Table>(t).map_err(|e| bad(e.to_string()));
    let (was, now) = (parse(was)?, parse(now)?);
    keys(doc.as_table_mut(), &was, &now, items.as_table());
    Ok(doc.to_string())
}

fn loose(item: &mut Item) {
    let tables: Vec<&mut Table> = match item {
        Item::Table(t) => vec![t],
        Item::ArrayOfTables(a) => a.iter_mut().collect(),
        _ => Vec::new(),
    };
    for t in tables {
        t.set_position(None);
        for (_, i) in t.iter_mut() {
            loose(i);
        }
    }
}

fn keys(doc: &mut Table, was: &toml::Table, now: &toml::Table, items: &Table) {
    for k in was.keys().filter(|k| !now.contains_key(*k)) {
        doc.remove(k);
    }
    for (k, item) in items {
        let (w, n) = (was.get(k), now.get(k));
        if w == n {
            continue;
        }
        let table = |v: Option<&toml::Value>| v.and_then(toml::Value::as_table).cloned();
        let tab = |v: Option<&toml::Value>| table(v).unwrap_or_default();
        let arr = |v: Option<&toml::Value>| v.and_then(toml::Value::as_array).cloned();
        match (doc.get_mut(k), item) {
            (Some(Item::Table(d)), Item::Table(i)) => keys(d, &tab(w), &tab(n), i),
            (Some(Item::ArrayOfTables(d)), Item::ArrayOfTables(i)) => {
                let (w, n) = (arr(w).unwrap_or_default(), arr(n).unwrap_or_default());
                for (at, item) in i.iter().enumerate() {
                    let row = |a: &[toml::Value]| tab(a.get(at));
                    match d.get_mut(at) {
                        Some(d) => keys(d, &row(&w), &row(&n), item),
                        None => d.push(item.clone()),
                    }
                }
                while d.len() > i.len() {
                    d.remove(d.len() - 1);
                }
            }
            (Some(Item::Value(d)), Item::Value(i)) => {
                let decor = d.decor().clone();
                *d = i.clone();
                *d.decor_mut() = decor;
            }
            _ => drop(doc.insert(k, item.clone())),
        }
    }
}
