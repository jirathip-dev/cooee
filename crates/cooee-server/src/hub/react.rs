use cooee_core::{Body, Change, Item};

use super::{Hub, HubError, lock};

fn no(why: impl Into<String>) -> HubError {
    HubError::Refused(why.into())
}

fn emoji(e: &str) -> Result<&str, HubError> {
    let e = e.trim();
    let word = e
        .chars()
        .any(|c| c.is_ascii_alphanumeric() || c.is_whitespace());
    if e.is_empty() || e.len() > 32 || word {
        return Err(no("a reaction is one emoji"));
    }
    Ok(e)
}

fn reply_of(items: &[Item], message: u64) -> Option<u64> {
    let from = items.iter().skip_while(|i| i.id < message);
    for i in from {
        match i.body {
            Body::You { .. } if i.id == message => return Some(i.id),
            Body::You { .. } => return None,
            Body::Agent { .. } | Body::Card(_) => return Some(i.id),
            _ => {}
        }
    }
    None
}

impl Hub {
    /// `by` adds (`on`) or takes back `emoji` on message `message` of thread `id`: the owner's own item, or the agent reply its run of items ends in.
    #[expect(clippy::missing_errors_doc, reason = "a refusal is the toast")]
    pub fn react(
        &self,
        id: &str,
        message: u64,
        (by, e): (&str, &str),
        on: bool,
    ) -> Result<Item, HubError> {
        let e = emoji(e)?;
        let live = self.live(id)?;
        let mut l = lock(&live);
        let item = reply_of(&l.chat.items, message)
            .ok_or_else(|| no(format!("no message {message} to react to")))?;
        if let Some(changed) = l.chat.react(item, by, e, on) {
            l.publish(self, vec![Change::Item(changed)])?;
        }
        let now = l.chat.items.iter().find(|i| i.id == item).cloned();
        now.ok_or_else(|| no(format!("no message {message} to react to")))
    }

    pub(crate) fn bot_react(
        &self,
        (id, token): (&str, &str),
        message: Option<u64>,
        e: &str,
    ) -> Result<String, HubError> {
        let meta = self.token_of(id, token)?;
        let mine = {
            let live = self.live(id)?;
            let l = lock(&live);
            let owners = l.chat.items.iter().rev();
            let mut owners = owners.filter(|i| matches!(i.body, Body::You { .. }));
            match message {
                Some(m) => owners.find(|i| i.id == m),
                None => owners.next(),
            }
            .map(|i| i.id)
        };
        let mine = mine.ok_or_else(|| no("react only to one of the owner's messages"))?;
        let by = if meta.profile.is_empty() {
            &meta.agent
        } else {
            &meta.profile
        };
        self.react(id, mine, (by, e), true)?;
        Ok(format!(
            "Reacted {} to the owner's message {mine}.",
            e.trim()
        ))
    }
}
