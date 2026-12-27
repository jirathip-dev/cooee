use cooee_core::{Body, Item, Thread, Unknown, plain};

use super::{first_waiting, live::Live};

#[derive(Clone)]
pub(super) struct Glance {
    pub(super) ask: Option<(String, String, String)>,
    pub(super) last: String,
    pub(super) speaker: String,
    pub(super) at: Option<u64>,
    pub(super) unseen: usize,
    pub(super) routine: String,
}

pub(super) fn glance(live: &Live) -> Glance {
    let items = &live.chat.items;
    let from = items.partition_point(|i| i.id <= live.meta.read.unwrap_or(0));
    let after = items.get(from..).unwrap_or_default().iter();
    let unseen = after.filter(|i| !matches!(i.body, Body::You { .. }));
    summary(&live.meta, items, unseen.count())
}

pub(super) fn summary(meta: &Thread, items: &[Item], unseen: usize) -> Glance {
    let ask = items.iter().find_map(|i| match &i.body {
        Body::Approval {
            tool,
            tapped: None,
            chosen: None,
            card,
            ..
        } if card.line.is_none() => Some((meta.room.clone(), i.speaker.clone(), tool.clone())),
        _ => None,
    });
    let last = items.last();
    let text = last.map_or("", |i| match &i.body {
        Body::Link { text, title, .. } if text.is_empty() => title,
        Body::You { text, .. }
        | Body::Agent { text, .. }
        | Body::Note { text }
        | Body::Link { text, .. }
        | Body::Ask { text, .. }
        | Body::Ended { text } => text,
        Body::Tool { subject, .. } => subject,
        Body::Approval { tool, .. } => tool,
        Body::Plan { .. } => "plan",
        Body::Card(_) => "card",
        Body::File(f) => &f.title,
        Body::Routine { name, .. } => name,
        Body::Fresh { .. } => "fresh start",
        Body::Unknown(_) => Unknown::LINE,
    });
    let waiting = first_waiting(items).map(|i| match &i.body {
        Body::Approval { tool, .. } => format!("{tool} waiting"),
        _ => Unknown::LINE.to_owned(),
    });
    Glance {
        ask,
        last: waiting.unwrap_or_else(|| {
            plain(text)
                .lines()
                .last()
                .unwrap_or("")
                .chars()
                .take(80)
                .collect()
        }),
        at: last.map(|i| i.at),
        speaker: last.map_or_else(String::new, |i| i.speaker.clone()),
        unseen,
        routine: routine_of(meta, items),
    }
}

fn routine_of(meta: &Thread, items: &[Item]) -> String {
    let you = items.iter().rev().find_map(|i| match &i.body {
        Body::You { routine, .. } => Some(routine),
        _ => None,
    });
    let mark = meta.routine.as_ref().or_else(|| you?.as_ref());
    mark.map_or_else(String::new, |m| m.name.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rows_line_is_the_last_one_said_without_its_marks() {
        let item = |text: &str| {
            let item = serde_json::json!({ "id": 1, "at": 1, "seq": 1, "kind": "agent",
                "text": text, "stop_reason": "end_turn" });
            serde_json::from_value::<Item>(item).unwrap()
        };
        let last = |text: &str| summary(&Thread::default(), &[item(text)], 0).last;
        assert_eq!(
            last("Two work.\nThe **9:20** is quicker"),
            "The 9:20 is quicker"
        );
        assert_eq!(last("| Fast | 9:20 |\n| Slow | 9:45 |"), "Slow · 9:45");
        assert_eq!(last("```\nls\n```"), "ls");
    }
}
