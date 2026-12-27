use std::{fs, io};

use super::{read, refusal, refused};
use crate::agents::Home;

pub(super) fn date(at: u64) -> String {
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
    let _held = home.hold()?;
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
    let _held = home.hold()?;
    let day = date(at);
    let mut body = log(home, &day)?;
    body.extend(["- ", &text.replace(['\n', '\r'], " "), "\n"]);
    crate::write_private(
        &home.path().join(format!("memory/logs/{day}.md")),
        body.as_bytes(),
    )
}
