//! A heartbeat run's end (#498): its reply's last line says `NOTIFY` or `SILENT: <why>`; a `NOTIFY` under the owner's
//! notify rule pushes, once per run.

use std::path::Path;

use super::runtime::Alert;
use crate::{Body, Chat, Thread, Turn, agents, history};

/// Why heartbeat run `turn` stays silent, on its `reply`'s last line and the owner's notify `rule`: empty when it pushes.
fn silent(turn: &Turn, rule: &str, last: Option<&str>) -> String {
    match (turn.state.as_str(), last) {
        ("error", _) => format!("it failed: {}", turn.note.as_deref().unwrap_or("no reason")),
        _ if rule.is_empty() => "no notify rule".to_owned(),
        (_, Some("NOTIFY")) => String::new(),
        (_, last) => match last.and_then(|l| l.strip_prefix("SILENT:")).map(str::trim) {
            None => "its reply named no NOTIFY",
            Some("") => "its reply gave no reason",
            Some(why) => why,
        }
        .to_owned(),
    }
}

/// Heartbeat thread `meta`'s turn `turn` ended in `chat` (config folder `config`, data folder `data`): its run's
/// watermark says why it stayed silent, or that it pushed; the push it sends when so (the caller checks the persona's
/// notify level before sending it).
#[must_use]
pub fn ended(
    (config, data): (Option<&Path>, &Path),
    meta: &Thread,
    chat: &Chat,
    turn: &Turn,
) -> Option<Alert> {
    let reply = chat.items.iter().rev().find_map(|i| match &i.body {
        Body::Agent { text, .. } => Some(text.as_str()),
        _ => None,
    });
    let lines: Vec<&str> = reply
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let home = config.and_then(|c| agents::home(c, &meta.profile).ok());
    let rule = home.as_ref().map_or_default(agents::notify);
    let why = silent(turn, &rule, lines.last().copied());
    let pushed = why.is_empty();
    let key = format!("{}-{}", agents::HEARTBEAT, meta.profile);
    let ended = history::watermark(data, &key, |w| {
        let open = w
            .last
            .as_mut()
            .filter(|b| b.run == meta.random_id && !b.pushed && b.why.is_empty());
        open.map(|b| {
            b.why = why;
            b.pushed = pushed;
        })
        .is_some()
    });
    match ended {
        Ok(true) if pushed => {}
        Ok(_) => return None,
        Err(e) => {
            crate::note!("cooee: {key}: {e}");
            return None;
        }
    }
    let name =
        agents::find(config, data, &meta.profile).map_or_else(|_| meta.profile.clone(), |p| p.name);
    let found = lines.iter().find(|l| **l != "NOTIFY");
    Some(Alert {
        title: format!("{name} · heartbeat"),
        body: found
            .map_or("it found something", |l| l)
            .chars()
            .take(120)
            .collect(),
        tag: meta.id.clone(),
        url: format!("/t/{}", meta.id),
        item: chat.items.last().map_or(0, |i| i.id),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(state: &str, note: Option<&str>) -> Turn {
        Turn {
            state: state.to_owned(),
            note: note.map(ToOwned::to_owned),
            ..Turn::default()
        }
    }

    #[test]
    fn a_heartbeat_pushes_only_on_notify_under_a_rule_and_says_why_it_stayed_silent() {
        let done = turn("done", None);
        assert_eq!(silent(&done, "tell me", Some("NOTIFY")), "");
        assert_eq!(silent(&done, "", Some("NOTIFY")), "no notify rule");
        assert_eq!(
            silent(&done, "tell me", Some("SILENT: quiet day")),
            "quiet day"
        );
        assert_eq!(
            silent(&done, "tell me", Some("SILENT:")),
            "its reply gave no reason",
            "a bare SILENT: stays silent"
        );
        assert_eq!(
            silent(&done, "tell me", Some("all good")),
            "its reply named no NOTIFY"
        );
        assert_eq!(
            silent(&turn("error", Some("limit")), "tell me", Some("NOTIFY")),
            "it failed: limit"
        );
        assert_eq!(
            silent(&turn("error", None), "", None),
            "it failed: no reason"
        );
    }
}
