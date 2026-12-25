use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io,
    path::Path,
    sync::Mutex,
};

use serde::{Deserialize, Serialize};

use crate::agents::Home;

mod escape;
mod guard;

pub use cooee_proto::memory::Note;
pub use guard::{By, Rule, refusal, shown};

/// The most characters an agent's notes hold in all (#216).
pub const CAP: usize = 2000;

/// A `remember` (#216): drop the notes in `forget`, then add `text`, or put it in place of note `replaces`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Edit {
    /// The note's text.
    pub text: Option<String>,
    /// The id of the note it replaces.
    pub replaces: Option<String>,
    /// The ids of the notes to drop.
    pub forget: Vec<String>,
}

fn refused(why: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, why)
}

fn parse(line: &str) -> Option<Note> {
    let mut rest = line.strip_prefix("- ")?;
    let (mut by, mut at) = ("owner".to_owned(), 0);
    if let Some((text, trailer)) = rest.rsplit_once(" <!-- by:")
        && let Some((who, ms)) = trailer
            .strip_suffix(" -->")
            .and_then(|t| t.split_once(" at:"))
        && let Ok(ms) = ms.parse()
    {
        (rest, by, at) = (text, who.to_owned(), ms);
    }
    let hex = |id: &str| {
        (2..=16).contains(&id.len())
            && id
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    };
    let (id, text) = match rest.strip_prefix('[').and_then(|r| r.split_once("] ")) {
        Some((id, text)) if hex(id) => (id.to_owned(), text),
        _ => (String::new(), rest),
    };
    Some(Note {
        id,
        text: escape::unescape(text),
        by,
        at,
    })
}

pub fn render(mut notes: Vec<Note>) -> (Vec<Note>, String) {
    for i in 0..notes.len() {
        let id = match notes.get(i) {
            Some(n) if n.id.is_empty() => fresh(&notes, n),
            _ => continue,
        };
        if let Some(n) = notes.get_mut(i) {
            n.id = id;
        }
    }
    let text = notes.iter().map(line).collect();
    (notes, text)
}

fn line(n: &Note) -> String {
    let body = escape::escape(&n.text);
    format!("- [{}] {body} <!-- by:{} at:{} -->\n", n.id, n.by, n.at)
}

/// The agent's notes, oldest first; any without an id get one, kept in the file.
#[must_use]
pub fn notes(home: &Home) -> Vec<Note> {
    let _guard = files();
    held_notes(home)
}

fn held_notes(home: &Home) -> Vec<Note> {
    let text = fs::read_to_string(home.path().join("memory.md")).unwrap_or_default();
    let notes: Vec<Note> = text.lines().filter_map(parse).collect();
    if notes.iter().all(|n| !n.id.is_empty()) {
        return notes;
    }
    let (notes, _) = render(notes);
    if let Err(e) = write(&home.path().join("memory.md"), &notes) {
        crate::note!("cooee: {}: notes: {e}", home.path().display());
    }
    notes
}

fn fresh(notes: &[Note], n: &Note) -> String {
    let mut h = DefaultHasher::new();
    (n.text.as_str(), n.at).hash(&mut h);
    let hex = format!("{:016x}", h.finish());
    let id = (2..hex.len())
        .map(|k| &hex[..k])
        .find(|c| notes.iter().all(|o| o.id != *c));
    id.unwrap_or(&hex).to_owned()
}

/// The characters `notes` use against [`CAP`].
#[must_use]
pub fn used(notes: &[Note]) -> usize {
    notes.iter().map(|n| n.text.chars().count()).sum()
}

fn same(w: &Note, n: &Note) -> bool {
    n.id == w.id || (w.id.is_empty() && (&n.text, n.at) == (&w.text, w.at))
}

fn write(path: &Path, notes: &[Note]) -> io::Result<()> {
    let old = read(path)?;
    let (mut left, mut text) = (render(notes.to_vec()).0, String::new());
    for l in old.lines() {
        let was = parse(l);
        let at = was
            .as_ref()
            .and_then(|w| left.iter().position(|n| same(w, n)));
        match (was, at.map(|at| left.remove(at))) {
            (Some(w), Some(n)) if n != w => text.push_str(&line(&n)),
            (None, _) | (Some(_), Some(_)) => text.extend([l, "\n"]),
            (Some(_), None) => {}
        }
    }
    text.extend(left.iter().map(line));
    crate::write_private(path, text.as_bytes())
}

/// Applies `e` `by` at `at` to the agent's notes: the note added or replaced (an exact duplicate is the note already there), none when it only forgets.
pub fn remember(home: &Home, by: By, e: &Edit, at: u64) -> io::Result<Option<Note>> {
    let _guard = files();
    screen(by, e)?;
    apply(
        &home.path().join("memory.md"),
        held_notes(home),
        by,
        e,
        at,
        CAP,
    )
}

static FILES: Mutex<()> = Mutex::new(());

fn files() -> std::sync::MutexGuard<'static, ()> {
    FILES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn screen(by: By, e: &Edit) -> io::Result<()> {
    by.screen(e.text.as_deref())
        .map_err(|why| refused(why.to_owned()))
}

/// Shared facts in the owner's configuration.
pub fn owner(config: &Path) -> io::Result<Vec<Note>> {
    let text = read(&config.join("memory/owner.md"))?;
    Ok(render(text.lines().filter_map(parse).collect()).0)
}

fn read(path: &Path) -> io::Result<String> {
    match fs::read_to_string(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        result => result,
    }
}

/// Applies `e` `by` (the owner's never scanned, a persona's refused per [`refusal`]) to the shared owner facts.
pub fn owner_edit(config: &Path, by: By, e: &Edit, at: u64) -> io::Result<Option<Note>> {
    let _guard = files();
    screen(by, e)?;
    apply(
        &config.join("memory/owner.md"),
        owner(config)?,
        by,
        e,
        at,
        1000,
    )
}

fn missing(by: By, gone: &str, ids: &str) -> io::Error {
    refused(match by {
        By::Owner => "That note is already gone.".to_owned(),
        By::Persona => format!("no note {gone}; the notes are: {ids}"),
    })
}

fn full(by: By, (before, after, cap): (usize, usize, usize), ids: &str) -> io::Error {
    refused(match by {
        By::Owner => format!(
            "Memory holds {cap} characters and this would make {after}. Shorten the note, or forget another one first."
        ),
        By::Persona => format!(
            "memory full: {before} of {cap} characters used, this makes {after}; merge or forget notes first ({ids})"
        ),
    })
}

fn apply(
    path: &Path,
    mut notes: Vec<Note>,
    by: By,
    e: &Edit,
    at: u64,
    cap: usize,
) -> io::Result<Option<Note>> {
    let before = used(&notes);
    let ids: Vec<&str> = notes.iter().map(|n| n.id.as_str()).take(100).collect();
    let ids = ids.join(", ");
    let mut named = e.forget.iter().chain(&e.replaces);
    if let Some(gone) = named.find(|f| notes.iter().all(|n| n.id != **f)) {
        return Err(missing(by, gone, &ids));
    }
    notes.retain(|n| !e.forget.contains(&n.id));
    let text = e.text.as_deref().unwrap_or_default().trim();
    let who = by.as_str().to_owned();
    let kept = match (text, &e.replaces) {
        ("", None) if !e.forget.is_empty() => None,
        ("", _) => return Err(refused("a note needs text".to_owned())),
        (text, Some(r)) => {
            let n = notes.iter_mut().find(|n| n.id == *r);
            let n = n.ok_or_else(|| refused(format!("note {r} is forgotten too")))?;
            (n.text, n.by, n.at) = (text.to_owned(), who, at);
            Some(n.clone())
        }
        (text, None) => {
            let duplicate = notes.iter().find(|n| n.text == text).cloned();
            duplicate.or_else(|| {
                let mut n = Note {
                    id: String::new(),
                    text: text.to_owned(),
                    by: who,
                    at,
                };
                n.id = fresh(&notes, &n);
                notes.push(n.clone());
                Some(n)
            })
        }
    };
    let after = used(&notes);
    if after > cap && after > before {
        return Err(full(by, (before, after, cap), &ids));
    }
    write(path, &notes)?;
    Ok(kept)
}

/// Clears the agent's notes, and only them: its skills stay.
pub fn forget(home: &Home) -> io::Result<()> {
    let _guard = files();
    remove(&home.path().join("memory.md"))
}

/// Clears the shared owner facts.
pub fn forget_owner(config: &Path) -> io::Result<()> {
    let _guard = files();
    remove(&config.join("memory/owner.md"))
}

fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn date(at: u64) -> String {
    crate::routines::local(at, 0).chars().take(10).collect()
}

fn valid(day: &str) -> bool {
    day.len() == 10
        && day.bytes().all(|b| b.is_ascii_digit() || b == b'-')
        && crate::routines::parse_local(&format!("{day} 00:00"), 0).is_some_and(|t| date(t) == day)
}

/// A single UTC work log, read only on request.
pub fn log(home: &Home, day: &str) -> io::Result<String> {
    if !valid(day) {
        return Err(refused("expected YYYY-MM-DD".into()));
    }
    read(&home.path().join(format!("memory/logs/{day}.md")))
}

/// Keep today and the preceding days, leaving unrelated files alone.
pub fn prune(home: &Home, at: u64, days: u16) -> io::Result<()> {
    let _guard = files();
    let dir = home.path().join("memory/logs");
    if !dir.is_dir() {
        return Ok(());
    }
    let first = date(at.saturating_sub(u64::from(days.saturating_sub(1)) * 86_400_000));
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        if let Some(d) = name.to_str().and_then(|n| n.strip_suffix(".md"))
            && valid(d)
            && d < first.as_str()
            && entry.file_type()?.is_file()
        {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

/// Append one short consolidation summary.
pub fn append_log(home: &Home, at: u64, text: &str) -> io::Result<()> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > 1000 || refusal(text).is_some() {
        return Err(refused("invalid log entry".into()));
    }
    let _guard = files();
    let day = date(at);
    let mut body = log(home, &day)?;
    body.extend(["- ", &text.replace(['\n', '\r'], " "), "\n"]);
    crate::write_private(
        &home.path().join(format!("memory/logs/{day}.md")),
        body.as_bytes(),
    )
}

#[cfg(test)]
mod tests;
