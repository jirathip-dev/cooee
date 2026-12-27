use std::{io, mem};

use toml::Value as Toml;
use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, Table, TableLike, Value};

/// `text` with only the keys that differ between TOML `was` and `now` changed; every other line and comment stays, and so does a key neither names. An edit that would drop such a value is refused.
pub fn patch(text: &str, was: &str, now: &str) -> io::Result<String> {
    let bad = |e: String| io::Error::new(io::ErrorKind::InvalidData, e);
    let mut doc: DocumentMut = text.parse().map_err(|e| bad(format!("{e}")))?;
    let mut items: DocumentMut = now.parse().map_err(|e| bad(format!("{e}")))?;
    items.as_table_mut().iter_mut().for_each(|(_, i)| loose(i));
    let parse = |t: &str| toml::from_str::<toml::Table>(t).map_err(|e| bad(e.to_string()));
    let (was, now) = (parse(was)?, parse(now)?);
    keys(doc.as_table_mut(), &was, &now, items.as_table()).map_err(bad)?;
    Ok(doc.to_string())
}

fn loose(item: &mut Item) {
    match item {
        Item::Table(t) => unplaced(t),
        Item::ArrayOfTables(a) => a.iter_mut().for_each(unplaced),
        _ => {}
    }
}

fn unplaced(t: &mut Table) {
    t.set_position(None);
    t.iter_mut().for_each(|(_, i)| loose(i));
}

type Done<T = ()> = Result<T, String>;

fn keys(
    doc: &mut dyn TableLike,
    was: &toml::Table,
    now: &toml::Table,
    items: &dyn TableLike,
) -> Done {
    for k in was.keys().filter(|k| !now.contains_key(*k)) {
        doc.remove(k);
    }
    for (k, item) in items.iter() {
        let (w, n) = (was.get(k), now.get(k));
        if w == n {
            continue;
        }
        let there = doc.get_mut(k).map(|d| merged(d, w, n, item));
        if !there.transpose()?.unwrap_or_default() {
            doc.insert(k, item.clone());
        }
    }
    Ok(())
}

fn merged(doc: &mut Item, was: Option<&Toml>, now: Option<&Toml>, item: &Item) -> Done<bool> {
    if let (Some(d), Some(i)) = (doc.as_table_like_mut(), item.as_table_like()) {
        keys(d, &table(was), &table(now), i)?;
        if let Item::Value(Value::InlineTable(d)) = doc {
            tidy(d);
        }
        return Ok(true);
    }
    if let Ok(new) = item.clone().into_array_of_tables() {
        let (was, now) = (array(was), array(now));
        match doc {
            Item::ArrayOfTables(d) => tables(d, was, now, new)?,
            Item::Value(Value::Array(d)) => inline(d, was, now, new)?,
            _ => return Ok(false),
        }
        return Ok(true);
    }
    if let (Item::Value(d), true) = (&*doc, item.is_table_like()) {
        replaceable(d, was)?;
    }
    let (Item::Value(d), Item::Value(i)) = (doc, item) else {
        return Ok(false);
    };
    let decor = d.decor().clone();
    *d = i.clone();
    *d.decor_mut() = decor;
    Ok(true)
}

fn replaceable(old: &Value, was: Option<&Toml>) -> Done {
    let mut bare = old.clone();
    bare.decor_mut().clear();
    let read = toml::from_str::<toml::Table>(&format!("v = {bare}")).map_err(|e| e.to_string())?;
    let mut known: Vec<Toml> = table(was).into_iter().map(|(_, v)| v).collect();
    let mut named = |v: &Toml| {
        let at = known.iter().position(|k| k == v);
        at.map(|at| known.swap_remove(at)).is_some()
    };
    if array(read.get("v")).iter().all(&mut named) {
        return Ok(());
    }
    Err("a setting written as a list has a value this Cooee can’t keep; write it as a table with named keys, then change it".to_owned())
}

fn table(v: Option<&Toml>) -> toml::Table {
    v.and_then(Toml::as_table).cloned().unwrap_or_default()
}

fn array(v: Option<&Toml>) -> &[Toml] {
    v.and_then(Toml::as_array).map_or(&[], Vec::as_slice)
}

fn tidy(d: &mut InlineTable) {
    if !d.to_string().contains('\n') {
        d.fmt();
    }
}

fn tables(doc: &mut ArrayOfTables, was: &[Toml], now: &[Toml], new: ArrayOfTables) -> Done {
    let from = sources(was, now);
    let mut held: Vec<Option<Table>> = mem::take(doc).into_iter().map(Some).collect();
    let moved = !from.iter().flatten().is_sorted();
    for ((at, n), item) in from.into_iter().zip(now).zip(new) {
        let old = at.and_then(|at| Some((held.get_mut(at)?.take()?, was.get(at))));
        let mut row = if let Some((mut row, w)) = old {
            keys(&mut row, &table(w), &table(Some(n)), &item)?;
            row
        } else {
            item
        };
        if moved {
            unplaced(&mut row);
        }
        doc.push(row);
    }
    Ok(())
}

fn inline(doc: &mut Array, was: &[Toml], now: &[Toml], new: ArrayOfTables) -> Done {
    let mut held: Vec<Option<Value>> = doc.iter().cloned().map(Some).collect();
    doc.clear();
    for ((at, n), item) in sources(was, now).into_iter().zip(now).zip(new) {
        let old = at.and_then(|at| Some((held.get_mut(at)?.take()?, was.get(at))));
        match old {
            Some((row, w)) if w == Some(n) => doc.push_formatted(row),
            Some((Value::InlineTable(mut row), w)) => {
                keys(&mut row, &table(w), &table(Some(n)), &item)?;
                tidy(&mut row);
                doc.push_formatted(row.into());
            }
            Some((row, w)) => {
                replaceable(&row, w)?;
                doc.push(item.into_inline_table());
            }
            None => doc.push(item.into_inline_table()),
        }
    }
    if !doc.to_string().contains('\n') {
        doc.fmt();
    }
    Ok(())
}

type Same<'a> = &'a dyn Fn(&Toml, &Toml) -> bool;

fn sources(was: &[Toml], now: &[Toml]) -> Vec<Option<usize>> {
    let only = |rows: &[Toml], r: &Toml| rows.iter().filter(|o| name(o) == name(r)).count() == 1;
    let passes: [Same<'_>; 3] = [
        &|w, n| w == n,
        &|w, n| name(w) == name(n) && w.get("account") == n.get("account"),
        &|w, n| name(w) == name(n) && only(was, w) && only(now, n),
    ];
    let mut free: Vec<(usize, &Toml)> = was.iter().enumerate().collect();
    let mut from = vec![None; now.len()];
    for same in passes {
        for (n, at) in now.iter().zip(&mut from).filter(|(_, at)| at.is_none()) {
            let found = free.iter().position(|(_, w)| same(w, n));
            *at = found.map(|i| free.remove(i).0);
        }
    }
    from
}

fn name(row: &Toml) -> Option<(&str, &Toml)> {
    let keys = ["id", "server", "agent"];
    keys.into_iter().find_map(|k| Some((k, row.get(k)?)))
}
