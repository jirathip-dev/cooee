use std::path::Path;

use crate::{
    action::{Kind, Op},
    chat::{Card, card::leaves},
};

pub(super) fn sentence(kind: Kind, subject: &str, card: &Card) -> String {
    let space = card.folder.as_deref().map(Path::new);
    let file = Path::new(subject);
    let name = file
        .file_name()
        .map_or(subject.into(), |n| n.to_string_lossy());
    let outside = card.outside();
    let away = space.is_some_and(|space| leaves(file, space));
    let place = match file
        .parent()
        .filter(|at| away && !at.as_os_str().is_empty())
    {
        Some(at) => format!(" in {}", short(&at.display().to_string())),
        None if outside => ", reaching outside its space".to_owned(),
        None => " in its space".to_owned(),
    };
    let what = match kind {
        Kind::Run if outside => "run a command that reaches outside its space".to_owned(),
        Kind::Run => "run a command in its space".to_owned(),
        Kind::Edit => {
            let does = match card.reach.op {
                Some(Op::Delete) => "delete",
                Some(Op::Move) => "move",
                None => "change",
            };
            format!("{does} {name}{place}")
        }
        Kind::Read => format!("read {name}{place}"),
        Kind::Search if outside => "search outside its space".to_owned(),
        Kind::Search => "search its space".to_owned(),
        Kind::Fetch => format!("open a page on {}", crate::rules::host(subject)),
        Kind::Tool => format!("use {subject}"),
        Kind::Other => return format!("Wants your OK for {subject}{}", reason(card)),
    };
    format!("Wants to {what}{}", reason(card))
}

fn reason(card: &Card) -> String {
    let Some(why) = card.why.as_deref().map(str::trim) else {
        return ".".to_owned();
    };
    let why = why.trim_end_matches('.');
    let mut chars = why.chars();
    let lowered = match (chars.next(), chars.next()) {
        (Some(first), Some(second)) if !second.is_uppercase() => {
            first.to_lowercase().chain(why.chars().skip(1)).collect()
        }
        _ => why.to_owned(),
    };
    format!(": {lowered}.")
}

pub(super) fn touches(kind: Kind, subject: &str, card: &Card) -> Option<String> {
    let name = |verb: &str| match card.reach.paths.as_slice() {
        [] | [_] => {
            let one = card.reach.paths.first().map_or(subject, String::as_str);
            let name = Path::new(one).file_name();
            format!(
                "{verb} {}",
                name.map_or(one.into(), |n| n.to_string_lossy())
            )
        }
        all => format!("{verb} {} files", all.len()),
    };
    Some(match kind {
        Kind::Read => name("reads"),
        Kind::Edit => name(match card.reach.op {
            Some(Op::Delete) => "deletes",
            Some(Op::Move) => "moves",
            None => "changes",
        }),
        Kind::Run => "runs a command".to_owned(),
        Kind::Search => "searches files".to_owned(),
        Kind::Fetch => format!("goes online: {}", crate::rules::host(subject)),
        Kind::Tool => match subject.split_once('/') {
            Some((server, tool)) => format!("uses {tool} from {server}"),
            None => format!("uses {subject}"),
        },
        Kind::Other => return None,
    })
}

pub(super) fn outcome(card: &Card, picked: &str) -> (String, bool) {
    let by = card.by.clone();
    let ran = card.reach.ran.as_ref();
    let status = ran.map(|r| r.status.as_str());
    let failed = matches!(picked, "allow" | "always") && status == Some("failed");
    let (said, how) = match (picked, status) {
        ("allow" | "always", Some("completed")) => {
            let took = ran.and_then(|r| r.ended).zip(card.answered);
            let took = took.map(|(e, a)| format!(" · {}", clock(e.saturating_sub(a))));
            (
                "✓ allowed",
                Some(format!("done{}", took.unwrap_or_default())),
            )
        }
        _ if failed => ("✓ allowed", Some("didn't work".to_owned())),
        ("allow" | "always", Some(_)) => ("✓ allowed", Some("running…".to_owned())),
        ("allow" | "always", None) => ("✓ allowed", by),
        _ => ("✗ denied", by),
    };
    let line = match how {
        Some(how) => format!("{said} · {how}"),
        None => said.to_owned(),
    };
    (line, failed)
}

pub(super) fn settled(card: &Card, picked: Option<&String>) -> Option<String> {
    let by = card.by.as_deref().map_or_default(|b| format!(" · {b}"));
    card.line
        .clone()
        .or_else(|| picked.map(|c| format!("✓ {c}{by}")))
}

fn clock(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

pub(crate) fn short(folder: &str) -> String {
    let home = crate::env_var("HOME").map(|h| h.to_string_lossy().into_owned());
    match home.filter(|h| h.len() > 1) {
        Some(h) if folder == h => "~".to_owned(),
        Some(h) => folder
            .strip_prefix(&format!("{}/", h.trim_end_matches('/')))
            .map_or_else(|| folder.to_owned(), |rest| format!("~/{rest}")),
        None => folder.to_owned(),
    }
}

pub(super) fn is_short_of(short: &str, folder: &str) -> bool {
    let inside = short.strip_prefix('~');
    short == folder || inside.is_some_and(|rest| folder.ends_with(rest))
}
