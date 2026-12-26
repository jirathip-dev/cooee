use cooee_core::shed_proto::{EventKind, Reported, SteerOutcome};

use super::summary::ASK;

const SYNC: &str = "cloud sync: ";

pub(in crate::hub) enum Told {
    Taken,
    Said(String),
    Unsaid,
    Overtaken,
    Settled,
    Over,
    Failed,
    Nothing,
}

impl Told {
    pub(in crate::hub) fn of(kind: &EventKind) -> Self {
        match kind {
            EventKind::Reply { text, stop_reason }
                if whole(stop_reason) && !text.trim().is_empty() =>
            {
                Self::Said(text.clone())
            }
            EventKind::Reply { .. } | EventKind::Exited { .. } | EventKind::Killed => Self::Unsaid,
            EventKind::Flow { fact, .. } if fact == "lost" => Self::Unsaid,
            EventKind::Turn { prompt, .. } if prompt.trim() == ASK => Self::Taken,
            EventKind::Turn { .. }
            | EventKind::Steer {
                outcome: SteerOutcome::Joined,
                ..
            } => Self::Overtaken,
            EventKind::State(r) => Self::reported(r),
            EventKind::Text { .. } | EventKind::ToolCall { .. } => Self::Settled,
            _ => Self::Nothing,
        }
    }

    pub(in crate::hub) fn reported(r: &Reported) -> Self {
        match r.state.as_str() {
            "error" | "rate-limited" => Self::Failed,
            "done" if r.note.as_deref().is_some_and(cut_short) => Self::Failed,
            "done" | "hibernated" => Self::Over,
            "running" if !r.children.is_empty() => Self::Over,
            "working" | "blocked" | "waiting-approval" => Self::Nothing,
            _ => Self::Settled,
        }
    }

    pub(super) fn begun(&self) -> bool {
        !matches!(self, Self::Settled | Self::Over | Self::Nothing)
    }
}

fn whole(stop: &str) -> bool {
    matches!(stop, "end_turn" | "stop_sequence")
}

fn cut_short(note: &str) -> bool {
    let stop = note.split("; ").next().unwrap_or_default();
    !whole(stop) && !stop.starts_with(SYNC)
}
