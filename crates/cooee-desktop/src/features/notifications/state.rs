use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::time::Duration;

use cooee_proto::api::{Alert, AlertAnswer, Here};

use crate::shared::exact::quoted;
use crate::shared::lane::Lane;

const FILE: &str = "notifications";
const AWAY: Duration = Duration::from_mins(2);
const AGAIN: Duration = Duration::from_secs(8);

pub(crate) const ALLOW: &str = "allow";
pub(crate) const DENY: &str = "deny";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Permission {
    #[default]
    Unknown,
    Unasked,
    Allowed,
    Blocked,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Click {
    Open(String),
    Answer(Box<Answer>),
    Later(String),
    Front,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Owner {
    Here(Here),
    Left,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Answer {
    pub(crate) alert: Alert,
    pub(crate) thread: String,
    pub(crate) item: u64,
    pub(crate) give: AlertAnswer,
    pub(crate) allows: bool,
}

impl Answer {
    pub(crate) fn reason(&self) -> String {
        let body = quoted(&[&self.alert.body]);
        if self.allows {
            format!("allow {body} this once")
        } else {
            format!("deny {body}")
        }
    }

    pub(crate) fn missed(&self, why: &str) -> Alert {
        Alert {
            title: "Not sent".to_owned(),
            body: format!(
                "{}. Click to answer in the chat.",
                why.trim_end_matches('.')
            ),
            waits: true,
            ask: None,
            ..self.alert.clone()
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Presence {
    pub(crate) idle: Duration,
    pub(crate) locked: bool,
}

impl Presence {
    fn here(self) -> bool {
        !self.locked && self.idle < AWAY
    }

    pub(crate) fn reads(self, front: Option<&str>) -> Option<&str> {
        front.filter(|_| self.here())
    }
}

#[derive(Debug)]
struct Shown {
    alert: Alert,
    waited: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Proving,
    Sent,
}

#[derive(Debug, Default)]
pub(crate) struct Notices {
    off: bool,
    pub(crate) permission: Permission,
    pub(crate) too_old: bool,
    shown: BTreeMap<String, Shown>,
    answering: BTreeMap<String, Step>,
    later: Option<(String, u64)>,
    claimed: Option<(Duration, Here)>,
}

impl Notices {
    pub(crate) fn load(folder: &Path) -> Self {
        let saved = std::fs::read_to_string(folder.join(FILE));
        Self {
            off: saved.is_ok_and(|s| s.trim() == "off"),
            ..Self::default()
        }
    }

    pub(crate) const fn on(&self) -> bool {
        !self.off
    }

    pub(crate) fn turn(&mut self, on: bool, folder: &Path) -> io::Result<()> {
        self.off = !on;
        std::fs::create_dir_all(folder)?;
        let said: &[u8] = if on { b"on" } else { b"off" };
        cooee_base::write_private(&folder.join(FILE), said)
    }

    pub(crate) fn work(&self) -> bool {
        self.on() && self.permission == Permission::Allowed && !self.too_old
    }

    pub(crate) fn takes(&mut self, alert: &Alert, front: Option<&str>) -> bool {
        let seen = front.is_some_and(|f| f == alert.thread);
        if seen || self.answered_here(alert) || !self.work() {
            return false;
        }
        self.keep(alert.clone());
        true
    }

    fn answered_here(&self, alert: &Alert) -> bool {
        let shown = self.shown.get(&alert.tag);
        let missed = shown.is_some_and(|s| s.alert.ask.is_none());
        self.answering.contains_key(&alert.tag) || missed && alert.ask.is_some()
    }

    pub(crate) fn keep(&mut self, alert: Alert) {
        let shown = Shown {
            alert,
            waited: false,
        };
        self.shown.insert(shown.alert.tag.clone(), shown);
    }

    pub(crate) fn clicked(
        &mut self,
        tag: &str,
        button: Option<&str>,
        known: impl FnOnce(&str) -> Option<bool>,
    ) -> Click {
        self.later = None;
        let Some(Shown { alert, .. }) = self.shown.remove(tag) else {
            let chat = Alert::chat_of(tag);
            return match known(chat) {
                Some(true) => Click::Open(chat.to_owned()),
                Some(false) => Click::Front,
                None => Click::Later(chat.to_owned()),
            };
        };
        let answer = alert.ask.as_ref().zip(button).and_then(|(ask, button)| {
            let give = match button {
                ALLOW => &ask.allow,
                DENY => &ask.deny,
                _ => return None,
            };
            Some(Answer {
                thread: ask.thread.clone(),
                item: ask.item,
                give: give.clone(),
                allows: button == ALLOW,
                alert: alert.clone(),
            })
        });
        match answer {
            Some(answer) => {
                self.answering.insert(tag.to_owned(), Step::Proving);
                Click::Answer(Box::new(answer))
            }
            None if alert.thread.is_empty() => Click::Front,
            None => Click::Open(alert.thread),
        }
    }

    pub(crate) fn open_later(&mut self, chat: String, page: u64) {
        self.later = Some((chat, page));
    }

    pub(crate) fn due(&mut self, page: u64, known: impl FnOnce(&str) -> bool) -> Option<String> {
        let (chat, _) = self.later.take_if(|(_, at)| *at == page)?;
        known(&chat).then_some(chat)
    }

    pub(crate) fn over(&mut self, tag: &str) {
        self.answering
            .retain(|t, step| t != tag || *step == Step::Sent);
        self.shown.remove(tag);
    }

    pub(crate) fn waits(&self, answer: &Answer) -> bool {
        self.answering.contains_key(&answer.alert.tag)
    }

    pub(crate) fn sent(&mut self, answer: &Answer) {
        self.answering.insert(answer.alert.tag.clone(), Step::Sent);
    }

    pub(crate) fn given(&mut self, answer: &Answer) -> bool {
        self.answering.remove(&answer.alert.tag).is_some()
    }

    pub(crate) fn seen(&mut self, thread: &str) -> Vec<String> {
        self.take(|s| s.alert.thread == thread)
    }

    pub(crate) fn answered(&mut self, lane: impl Fn(&str) -> Option<Lane>) -> Vec<String> {
        for s in self.shown.values_mut().filter(|s| s.alert.waits) {
            s.waited |= lane(&s.alert.thread) == Some(Lane::Needs);
        }
        self.take(|s| s.waited && lane(&s.alert.thread) != Some(Lane::Needs))
    }

    pub(crate) fn leave(&mut self) -> Vec<String> {
        self.too_old = false;
        self.claimed = None;
        self.answering.clear();
        self.later = None;
        self.take(|_| true)
    }

    pub(crate) fn any(&self) -> bool {
        !self.shown.is_empty()
    }

    fn take(&mut self, gone: impl Fn(&Shown) -> bool) -> Vec<String> {
        let shown = self.shown.extract_if(.., |_, s| gone(s));
        shown.map(|(tag, _)| tag).collect()
    }

    pub(crate) fn claim(
        &mut self,
        now: Duration,
        chat: Option<String>,
        owner: Presence,
    ) -> Option<Owner> {
        let here = Here {
            alerts: self.work(),
            chat,
            idle: u64::try_from(owner.idle.as_millis()).unwrap_or(u64::MAX),
        };
        let says = here.alerts || here.chat.is_some();
        if says && !self.too_old && owner.here() {
            let last = self.claimed.as_ref();
            let new = |said: &Here| (said.alerts, &said.chat) != (here.alerts, &here.chat);
            let due = last.is_none_or(|(at, said)| now >= *at + AGAIN || new(said));
            return due.then(|| {
                self.claimed = Some((now, here.clone()));
                Owner::Here(here)
            });
        }
        self.claimed.take().map(|_| Owner::Left)
    }

    pub(crate) const fn problem(&self) -> Option<(&'static str, &'static str)> {
        if self.off {
            return None;
        }
        match self.permission {
            Permission::Blocked => Some((
                "macOS is blocking them",
                "Allow Cooee, with banners, in System Settings › Notifications.",
            )),
            Permission::Unavailable => Some((
                "They don’t work in this copy",
                "Open Cooee from your Applications folder.",
            )),
            _ if self.too_old => Some((
                "Your server can’t send them yet",
                "Update Cooee on your Mini.",
            )),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
