//! A voice call kept in its thread: the thread cut at its calls, each with its spoken lines, length and tool steps.

use crate::{Body, Item, Via};

/// One spoken line of a call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// The owner said it (else the persona).
    pub you: bool,
    /// What was said.
    pub text: String,
}

/// A voice call kept in its thread: its spoken lines, how long it ran and how many tools it used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    /// Its first voice message's id.
    pub id: u64,
    /// How long it ran.
    pub seconds: u64,
    /// What was said, in order.
    pub lines: Vec<Line>,
    /// The tool steps it took.
    pub tools: usize,
}

/// A run of a thread's items: a call (with the steps it took that aren't lines) or the items between calls.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Part {
    /// The call, when this run is one.
    pub call: Option<Call>,
    /// Its other items.
    pub items: Vec<Item>,
    /// The thread's last run.
    pub last: bool,
}

fn voice(item: &Item) -> Option<bool> {
    match &item.body {
        Body::You { via, .. } => Some(*via == Some(Via::Voice)),
        _ => None,
    }
}

impl Call {
    /// The thread cut at its calls: each run of voice turns is one call, with its tool steps after it.
    #[must_use]
    pub fn parts(items: &[Item]) -> Vec<Part> {
        let mut parts: Vec<Part> = Vec::new();
        let mut start = 0;
        for item in items {
            let calling = parts.last().is_some_and(|p| p.call.is_some());
            let you = voice(item);
            if you == Some(true) && !calling {
                parts.push(Part {
                    call: Some(Self {
                        id: item.id,
                        seconds: 0,
                        lines: Vec::new(),
                        tools: 0,
                    }),
                    ..Part::default()
                });
                start = item.at;
            } else if parts.is_empty() || (calling && you == Some(false)) {
                parts.push(Part::default());
            }
            if let Some(p) = parts.last_mut() {
                p.take(item, start);
            }
        }
        if let Some(p) = parts.last_mut() {
            p.last = true;
        }
        parts
    }

    fn take(&mut self, item: &Item, start: u64) {
        self.seconds = self.seconds.max(item.at.saturating_sub(start) / 1000);
        match &item.body {
            Body::You { text, .. } => self.lines.push(Line {
                you: true,
                text: text.clone(),
            }),
            Body::Agent { text, .. } => self.lines.push(Line {
                you: false,
                text: text.clone(),
            }),
            Body::Tool { .. } => self.tools += 1,
            _ => {}
        }
    }
}

impl Part {
    fn take(&mut self, item: &Item, start: u64) {
        let Some(call) = &mut self.call else {
            self.items.push(item.clone());
            return;
        };
        call.take(item, start);
        if !matches!(item.body, Body::You { .. } | Body::Agent { .. }) {
            self.items.push(item.clone());
        }
    }
}
