use crate::shed_proto::{ApprovalOption, EventKind};

use super::{Body, Card, Change, Chat, Item, Ran};
use crate::action::{Action, Call};

impl Chat {
    fn tool(
        &mut self,
        at: u64,
        seq: u64,
        id: String,
        (status, exit): (String, Option<i32>),
        read: Action,
        facts: bool,
    ) -> Vec<Change> {
        let ended = matches!(status.as_str(), "completed" | "failed").then_some(at);
        let found = self.find(|b| matches!(b, Body::Tool { call, .. } if *call == id));
        let (call, ran) = (id.clone(), status.clone());
        let kind = read.kind;
        let body = move |subject, ruled| Body::Tool {
            call: id,
            subject,
            action: kind,
            status,
            ended,
            ruled,
        };
        self.turn.doing = Some(if ended.is_some() {
            Self::THINKING.to_owned()
        } else {
            kind.doing(&read.subject)
        });
        let item = match found {
            Some(n) => self.update(n, seq, |b| {
                let ruled = match b {
                    Body::Tool { ruled, .. } => ruled.take(),
                    _ => None,
                };
                let subject = match b {
                    Body::Tool {
                        subject, action, ..
                    } if !facts && *action == kind => std::mem::take(subject),
                    _ => read.subject,
                };
                *b = body(subject, ruled);
            }),
            None => Some(self.push(at, seq, body(read.subject, None))),
        };
        let row = item.as_ref().map(|i| Ran {
            row: i.id,
            status: ran,
            ended,
            exit,
        });
        let card = row.and_then(|r| self.ran(&call, seq, r));
        item.into_iter().chain(card).map(Change::Item).collect()
    }

    fn tool_call(
        &mut self,
        at: u64,
        seq: u64,
        event: EventKind,
        read: &dyn Fn(&Call) -> Action,
    ) -> Vec<Change> {
        let EventKind::ToolCall {
            id,
            title,
            status,
            kind,
            locations,
            raw_input,
            exit_code,
            ..
        } = event
        else {
            return Vec::new();
        };
        let call = Call {
            title: &title,
            kind: kind.as_deref(),
            locations: &locations,
            raw_input: raw_input.as_ref(),
            execute: None,
        };
        let facts = !locations.is_empty() || raw_input.is_some();
        self.tool(at, seq, id, (status, exit_code), read(&call), facts)
    }

    fn ran(&mut self, call: &str, seq: u64, ran: Ran) -> Option<Item> {
        let asked = |b: &Body| matches!(b, Body::Approval { card, .. } if card.reach.call.as_deref() == Some(call));
        let n = self.find(asked)?;
        self.update(n, seq, |b| {
            if let Body::Approval { card, .. } = b {
                card.reach.ran = Some(ran);
            }
        })
    }

    fn account(&mut self, at: u64, seq: u64, account: &str, was: Option<String>) -> Change {
        let text = was.map_or_else(
            || format!("on {account}"),
            |was| format!("{was} hit its limit; now on {account}"),
        );
        Change::Item(self.push(at, seq, Body::Note { text }))
    }

    fn session(&mut self, session: &crate::shed_proto::AcpSession) -> Vec<Change> {
        if self.turn.apply_session(session) {
            vec![Change::State(self.turn.clone())]
        } else {
            Vec::new()
        }
    }

    fn asked(
        &mut self,
        (at, seq): (u64, u64),
        id: String,
        tool: String,
        options: Vec<ApprovalOption>,
    ) -> Change {
        let mut card = Card::default();
        card.reach.ask = Some(id).filter(|id| !id.is_empty());
        let body = Body::Approval {
            tool,
            options,
            tapped: None,
            chosen: None,
            card,
        };
        Change::Item(self.push(at, seq, body))
    }

    /// Applies shed event `seq` of this thread's terminal at time `at`, a tool call's action as `read` reads it.
    pub fn apply(
        &mut self,
        at: u64,
        seq: u64,
        event: EventKind,
        read: &dyn Fn(&Call) -> Action,
    ) -> Vec<Change> {
        match event {
            EventKind::Started
            | EventKind::Resources(_)
            | EventKind::Mode { .. }
            | EventKind::Turn { .. }
            | EventKind::MemLimit { .. }
            | EventKind::LockCleared { .. }
            | EventKind::Quota(_)
            | EventKind::Phase { .. }
            | EventKind::Steer { .. }
            | EventKind::Question(_)
            | EventKind::QuestionClosed { .. }
            | EventKind::Labels
            | EventKind::Flow { .. }
            | EventKind::Stuck { .. } => Vec::new(),
            EventKind::Session(s) => self.session(&s),
            EventKind::Account { account, was, .. } => vec![self.account(at, seq, &account, was)],
            EventKind::Usage(u) => {
                let measured = self.turn.measure(&u);
                measured
                    .then(|| Change::State(self.turn.clone()))
                    .into_iter()
                    .collect()
            }
            EventKind::State(r) => {
                let over = matches!(r.state.as_str(), "done" | "error");
                let mut changes = if over { self.moved_on(seq) } else { Vec::new() };
                changes.push(self.state(&r.state, r.note));
                changes
            }
            EventKind::Text { text, .. } => {
                self.turn.text.push_str(&text);
                self.turn.doing = Some(Self::TYPING.to_owned());
                vec![Change::Text(text)]
            }
            call @ EventKind::ToolCall { .. } => self.tool_call(at, seq, call, read),
            EventKind::Plan { entries, .. } => self.plan(at, seq, entries),
            EventKind::ApprovalRequest {
                id, tool, options, ..
            } => vec![self.asked((at, seq), id, tool, options)],
            EventKind::Approved { option, .. } => self.approved(seq, option),
            EventKind::Reply { text, stop_reason } => self.replied(at, seq, text, stop_reason),
            EventKind::Exited { .. } | EventKind::Killed
                if matches!(self.turn.state.as_str(), "ended" | "unconnected") =>
            {
                Vec::new()
            }
            EventKind::Exited { code } => {
                let text = code.map_or("The agent stopped.".to_owned(), |c| {
                    format!("The agent exited ({c}).")
                });
                self.ended(at, seq, text)
            }
            EventKind::Killed => self.ended(at, seq, "The thread was closed.".to_owned()),
        }
    }

    fn plan(&mut self, at: u64, seq: u64, entries: Vec<serde_json::Value>) -> Vec<Change> {
        let word = |e: &serde_json::Value, k| e.get(k)?.as_str().map(str::to_owned);
        let step = entries
            .iter()
            .find(|e| word(e, "status").as_deref() == Some("in_progress"));
        if let Some(step) = step.and_then(|e| word(e, "content")) {
            self.turn.doing = Some(step);
        }
        let plan = |b: &Body| matches!(b, Body::Plan { .. });
        let item = match self.find(plan) {
            Some(item) => self.update(item, seq, |b| *b = Body::Plan { entries }),
            None => Some(self.push(at, seq, Body::Plan { entries })),
        };
        item.map(Change::Item).into_iter().collect()
    }

    fn approved(&mut self, seq: u64, option: String) -> Vec<Change> {
        let open = |i: &&Item| {
            matches!(
                i.body,
                Body::Approval {
                    chosen: None,
                    card: Card {
                        request: None,
                        form: None,
                        ..
                    },
                    ..
                }
            )
        };
        let given =
            |i: &&Item| matches!(&i.body, Body::Approval { tapped: Some(t), .. } if *t == option);
        let mut waiting = self.items.iter().rev().filter(open);
        let latest = waiting.clone().next();
        let item = waiting.find(given).or(latest).map(|i| i.id).and_then(|id| {
            self.update(id, seq, |b| {
                if let Body::Approval { chosen, .. } = b {
                    *chosen = Some(option);
                }
            })
        });
        item.map(Change::Item).into_iter().collect()
    }

    fn replied(&mut self, at: u64, seq: u64, text: String, stop_reason: String) -> Vec<Change> {
        let status = (stop_reason == "cancelled").then_some("cancelled");
        let mut changes = self.end(at, seq, status);
        changes.push(Change::Item(self.push(
            at,
            seq,
            Body::Agent { text, stop_reason },
        )));
        if matches!(
            self.turn.state.as_str(),
            "working" | "connecting" | "blocked"
        ) {
            changes.push(self.state("done", None));
        }
        changes
    }

    /// The session is over: the turn ends and an `ended` row says why.
    pub fn ended(&mut self, at: u64, seq: u64, text: String) -> Vec<Change> {
        let mut changes = self.end(at, seq, Some("cancelled"));
        changes.push(Change::Item(self.push(
            at,
            seq,
            Body::Ended { text: text.clone() },
        )));
        changes.push(self.state("ended", Some(text)));
        changes
    }

    /// Tool call `call`'s row says the rule that answered its request.
    pub fn ruled(&mut self, call: &str, words: String) -> Option<Item> {
        let n = self.find(|b| matches!(b, Body::Tool { call: c, .. } if c == call))?;
        self.update(n, 0, |b| {
            if let Body::Tool { ruled, .. } = b {
                *ruled = Some(words);
            }
        })
    }

    /// Records `by`'s tap of `option` on approval `id` at `now`.
    pub fn tap(&mut self, id: u64, option: &str, by: &str, now: u64) -> Option<Item> {
        if !self.items.iter().any(|i| i.id == id && i.waits()) {
            return None;
        }
        self.update(id, 0, |b| {
            if let Body::Approval {
                tapped,
                chosen,
                card,
                ..
            } = b
            {
                *tapped = Some(option.to_owned());
                *chosen = None;
                card.by = Some(by.to_owned());
                card.answered = Some(now);
            }
        })
    }
}

#[cfg(test)]
mod tests;
