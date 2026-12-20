use std::collections::HashSet;

use serde::Serialize;

use crate::{Body, Item, Store, StoreError, redact, store::Page};

mod watermark;

pub use watermark::{Beat, Watermark, watermark};

/// At most this many hits a search.
pub const HITS: usize = 5;
/// A hit's snippet is at most this many characters.
pub(crate) const SNIPPET: usize = 200;
/// A read is at most this many characters.
pub const PAGE: usize = 4000;
/// A consolidation or heartbeat run reads at most this many characters of new history (#219, #498); a [`Watermark`]
/// marks where each run read to.
pub const NEW: usize = 20_000;

/// What `threads` said after line `mark` (ms), a routine's prompts left out: none when nothing was said since, or with `owner`, when the owner said nothing since; else the newest lines that fit in [`NEW`] characters, oldest first, `<thread> <date> <who>: <text>` each, and the newest line's time, the next mark.
pub fn since(
    store: &Store,
    threads: &[String],
    (mark, owner_only): (u64, bool),
) -> Result<Option<(String, u64)>, StoreError> {
    let (mut lines, mut owner) = (Vec::new(), false);
    for id in threads {
        for i in store.items(id)?.iter().filter(|i| i.at > mark) {
            if matches!(
                &i.body,
                Body::You {
                    routine: Some(_),
                    ..
                }
            ) {
                continue;
            }
            let Some((who, text)) = said(i) else { continue };
            owner |= matches!(i.body, Body::You { .. });
            lines.push((i.at, format!("{id} {} {who}: {text}", date(i.at))));
        }
    }
    if lines.is_empty() || (owner_only && !owner) {
        return Ok(None);
    }
    lines.sort_by_key(|l| std::cmp::Reverse(l.0));
    let newest = lines.first().map_or(mark, |l| l.0);
    let (mut out, mut left) = (Vec::new(), NEW);
    for (_, line) in lines {
        let n = line.chars().count() + 1;
        if n > left {
            if out.is_empty() {
                out.push(line.chars().take(left - 1).collect());
            }
            break;
        }
        left -= n;
        out.push(line);
    }
    out.reverse();
    Ok(Some((out.join("\n"), newest)))
}

pub(crate) fn said(i: &Item) -> Option<(&str, String)> {
    let (who, text) = match &i.body {
        Body::You { text, .. } => ("owner", text),
        Body::Agent { text, .. } if i.speaker.is_empty() => ("reply", text),
        Body::Agent { text, .. } => (i.speaker.as_str(), text),
        _ => return None,
    };
    Some((
        who,
        redact(&text.split_whitespace().collect::<Vec<_>>().join(" ")),
    ))
}

pub(crate) fn date(ms: u64) -> String {
    let days = i64::try_from(ms / 86_400_000).unwrap_or(0) + 719_468;
    let (era, doe) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (
        doy - (153 * mp + 2) / 5 + 1,
        if mp < 10 { mp + 3 } else { mp - 9 },
    );
    format!("{:04}-{m:02}-{d:02}", yoe + era * 400 + i64::from(m <= 2))
}

/// A message a search found: its thread and item, its time (Unix ms), who said it (`owner`, `reply` or the speaker), a snippet of it and each typed word's place in the snippet (character ranges).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct Hit {
    pub thread: String,
    pub item: u64,
    pub at: u64,
    pub who: String,
    pub snippet: String,
    pub marks: Vec<[usize; 2]>,
}

/// None for a blank `query`; else the newest message across `threads` holding every word of `query` (case-insensitive) per thread, newest first, at most `limit` and [`HITS`]; its snippet at most [`SNIPPET`] characters, starting `lead` characters before the first word.
pub fn hits(
    store: &Store,
    threads: &[String],
    query: &str,
    (limit, lead): (usize, usize),
) -> Result<Vec<Hit>, StoreError> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return Ok(Vec::new());
    }
    let mut left: HashSet<&str> = threads.iter().map(String::as_str).collect();
    let want = limit.min(HITS);
    let mut hits = Vec::new();
    store.said(&words, |id, i| {
        if hits.len() >= want {
            return false;
        }
        let Some((who, text)) = said(i) else {
            return true;
        };
        let lower = text.to_lowercase();
        if !words.iter().all(|w| lower.contains(w.as_str())) || !left.remove(id) {
            return true;
        }
        let at = words
            .first()
            .and_then(|w| ranges(&text, w).first().map(|r| r[0]))
            .unwrap_or(0);
        let from = at.saturating_sub(lead);
        let snippet: String = text.chars().skip(from).take(SNIPPET).collect();
        hits.push(Hit {
            thread: id.to_owned(),
            item: i.id,
            at: i.at,
            who: who.to_owned(),
            marks: marks(&snippet, &words),
            snippet,
        });
        true
    })?;
    hits.sort_by_key(|h| std::cmp::Reverse(h.at));
    Ok(hits)
}

fn marks(snippet: &str, words: &[String]) -> Vec<[usize; 2]> {
    let mut out: Vec<[usize; 2]> = words
        .iter()
        .filter(|w| !w.is_empty())
        .flat_map(|w| ranges(snippet, w))
        .collect();
    out.sort_unstable();
    out
}

/// The character ranges in `text` of each match of `word` (lowercase), counted in `text` itself: lowercasing can change a character's length (`İ`).
fn ranges(text: &str, word: &str) -> Vec<[usize; 2]> {
    let mut lower = String::with_capacity(text.len());
    let mut starts = Vec::new();
    for c in text.chars() {
        starts.push(lower.len());
        lower.extend(c.to_lowercase());
    }
    lower
        .match_indices(word)
        .map(|(b, w)| {
            let start = starts.partition_point(|&s| s <= b).saturating_sub(1);
            [start, starts.partition_point(|&s| s < b + w.len())]
        })
        .collect()
}

/// [`hits`] as the history tool's text: one line each, `<thread> <date>: <snippet>`, the snippet starting a quarter of [`SNIPPET`] before the match.
pub fn search(
    store: &Store,
    threads: &[String],
    query: &str,
    limit: usize,
) -> Result<String, StoreError> {
    let lines: Vec<String> = hits(store, threads, query, (limit, SNIPPET / 4))?
        .into_iter()
        .map(|h| format!("{} {}: {}", h.thread, date(h.at), h.snippet))
        .collect();
    Ok(if lines.is_empty() {
        "no match".to_owned()
    } else {
        lines.join("\n")
    })
}

/// Thread `id`'s messages before item `before` (all without it), oldest first, as many of the newest as fit in [`PAGE`] characters: `<date> <who>: <text>` a line, and `older: before=<item>` last when more are left.
pub fn read(store: &Store, id: &str, before: Option<u64>) -> Result<String, StoreError> {
    let (mut lines, mut left, mut more) = (Vec::new(), PAGE - 40, None);
    let mut from = before.map_or(Page::Last, Page::Before);
    'pages: loop {
        let page = store.page(id, from, 50)?;
        let Some(oldest) = page.first() else { break };
        from = Page::Before(oldest.id);
        for i in page.iter().rev() {
            let Some((who, text)) = said(i) else { continue };
            let line = format!("{} {who}: {text}", date(i.at));
            let n = line.chars().count();
            if n > left && !lines.is_empty() {
                more = lines.last().map(|l: &(u64, String)| l.0);
                break 'pages;
            }
            lines.push((i.id, line.chars().take(left).collect()));
            left = left.saturating_sub(n + 1);
            if left == 0 {
                more = Some(i.id);
                break 'pages;
            }
        }
    }
    let mut out: Vec<String> = lines.into_iter().rev().map(|l| l.1).collect();
    out.extend(more.map(|b| format!("older: before={b}")));
    Ok(out.join("\n"))
}

/// What a session on another provider is told about `thread` so far (#503): the first owner message (500 characters at most), then the last turns, newest kept, up to `cap` characters, then `Older turns: your history tool, thread <id>`.
pub fn handoff(store: &Store, thread: &str, cap: usize) -> Result<String, StoreError> {
    let items = store.items(thread)?;
    let first = items.iter().find(|i| matches!(i.body, Body::You { .. }));
    let mut out = vec!["This chat ran on another provider until now.".to_owned()];
    if let Some((_, text)) = first.and_then(said) {
        let text: String = text.chars().take(500).collect();
        out.push(format!("Its first message: {text}"));
    }
    let (mut turns, mut left) = (Vec::new(), cap);
    for i in items.iter().rev() {
        if first.is_some_and(|f| f.id == i.id) {
            break;
        }
        let Some((who, text)) = said(i) else { continue };
        let line = format!("{who}: {text}");
        let n = line.chars().count() + 1;
        if n > left {
            if turns.is_empty() {
                turns.push(line.chars().take(left).collect());
            }
            break;
        }
        left -= n;
        turns.push(line);
    }
    if !turns.is_empty() {
        out.push("Its last turns:".to_owned());
        out.extend(turns.into_iter().rev());
    }
    out.push(format!("Older turns: your history tool, thread {thread}"));
    Ok(out.join("\n"))
}

#[cfg(test)]
mod tests;
