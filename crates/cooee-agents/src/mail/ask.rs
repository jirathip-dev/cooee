//! An agent's `mail` tool (#220): list, search, read or send on its persona's inbox; a send goes at once only when a
//! rule allows `mail/<to>`, else on the owner's approved card.

use std::{
    collections::HashMap,
    path::Path,
    sync::{Mutex, PoisonError},
};

use serde::Deserialize;

use crate::{action::Action, agents::Agent, rules::Effect};

/// An agent's `mail` (#220): one of list, search, read or send.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MailAsk {
    /// The unread mails.
    pub list: bool,
    /// Mails by sender or date.
    pub search: Option<Search>,
    /// One mail by id.
    pub read: Option<String>,
    /// A mail to send.
    pub send: Option<Outgoing>,
}

/// A search: the sender contains `from`, the date contains `date`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Search {
    /// Part of the sender.
    pub from: String,
    /// Part of the date.
    pub date: String,
}

/// A mail to send.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Outgoing {
    /// The one recipient.
    pub to: String,
    /// Its subject.
    pub subject: String,
    /// Its text.
    pub text: String,
}

/// Each persona's last read verification code, kept for `secret MAIL_CODE` and taken once.
#[derive(Debug, Default)]
pub struct Codes(Mutex<HashMap<String, String>>);

impl Codes {
    /// Persona `persona`'s kept code, taken.
    #[must_use]
    pub fn take(&self, persona: &str) -> Option<String> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(persona)
    }

    fn keep(&self, persona: &str, code: String) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(persona.to_owned(), code);
    }
}

/// What approving a send's card does.
pub type Send = Box<dyn FnOnce() -> Result<String, String> + std::marker::Send>;

/// Persona `persona`'s agent's `mail` `a`, on its inbox in `data`: a read's code is kept in `codes`; a send asks
/// `decide` for the rule on `mail/<to>`, and on `ask` raises `card` (what, detail) whose approval sends it.
pub fn answer(
    data: &Path,
    persona: &Agent,
    a: MailAsk,
    codes: &Codes,
    decide: impl FnOnce(&Action) -> Effect,
    card: impl FnOnce((String, String), Send) -> Result<(), String>,
) -> Result<String, String> {
    let inbox = persona.mail.clone().filter(|m| m.on);
    let inbox = inbox.ok_or_else(|| "NO_INBOX: mail is off for this persona".to_owned())?;
    let b = super::open(data, &persona.id, &inbox)?;
    if let Some(s) = a.search {
        return super::search(b.as_ref(), &s.from, &s.date);
    }
    if let Some(m) = a.read {
        let (text, code) = super::read(b.as_ref(), &m)?;
        if let Some(code) = code {
            codes.keep(&persona.id, code);
        }
        return Ok(text);
    }
    let Some(s) = a.send else {
        return super::list(b.as_ref());
    };
    super::addressed(&s.to, &s.subject)?;
    let sent = format!("sent to {}", s.to);
    match decide(&Action::tool("mail", &s.to)) {
        Effect::Deny => Err(format!("mail/{}: denied by a rule", s.to)),
        Effect::Allow => b.send(&s.to, &s.subject, &s.text).map(|()| sent),
        Effect::Ask => {
            let what = format!("{} · send mail to {}: {}", persona.name, s.to, s.subject);
            let detail = s.text.clone();
            let go = Box::new(move || b.send(&s.to, &s.subject, &s.text).map(|()| sent));
            card((what, detail), go)?;
            Ok(
                "Asked the owner: it is sent once they approve the card; nothing was sent."
                    .to_owned(),
            )
        }
    }
}
