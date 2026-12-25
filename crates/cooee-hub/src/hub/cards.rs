use cooee_core::{
    Body, Calls as _, Change, Item, Kind, Queued, ShedError,
    shed_proto::{Applied, ErrorCode, Method, Policy, SetParams, Setting},
};

use super::{Hub, HubError, live::Live, lock, now};

impl Hub {
    /// `by`'s answer to approval `item`: sent once (stored first) to shed, or settled by cooee's own card's answer.
    pub fn approve(
        &self,
        id: &str,
        item: u64,
        option: &str,
        value: Option<&str>,
        by: &str,
    ) -> Result<Option<Item>, HubError> {
        if option == Item::SAY {
            return self.deny_saying(id, item, value.unwrap_or_default(), by);
        }
        let live = self.live(id)?;
        let (terminal, tapped) = {
            let mut l = lock(&live);
            let Some(tapped) = l.chat.tap(item, option, by, now()) else {
                return Ok(l.chat.items.iter().find(|i| i.id == item).cloned());
            };
            l.publish(self, vec![Change::Item(tapped.clone())])?;
            (l.meta.terminal.clone(), tapped)
        };
        let form = match &tapped.body {
            Body::Approval { card, .. } => card.form.as_deref(),
            _ => None,
        };
        let sent = match form {
            None => return self.shed_approve(&live, &terminal, tapped, option),
            Some(
                "mcp" | "skill" | "memory" | "routine" | "secret" | "tool" | "change" | "keep",
            ) => Ok(self.proposal_answer(id, item, option, value)),
            Some(super::fallback::FALLBACK) => Ok(super::fallback::waited(option)),
            Some("persona") => Ok(self.persona_answer(id, item, option)),
            Some(other) => Err(HubError::Refused(format!(
                "this version can't answer a {other} card"
            ))),
        };
        self.settle_answer(&live, item, option, sent)
    }

    fn settle_answer(
        &self,
        live: &std::sync::Mutex<Live>,
        item: u64,
        option: &str,
        sent: Result<Result<Option<String>, String>, HubError>,
    ) -> Result<Option<Item>, HubError> {
        let mut live = lock(live);
        let done = live.chat.update(item, 0, |b| {
            if let Body::Approval {
                tapped,
                chosen,
                card,
                ..
            } = b
            {
                match &sent {
                    Ok(Ok(said)) => {
                        *chosen = Some(option.to_owned());
                        card.line.clone_from(said);
                    }
                    Ok(Err(why)) => card.line = Some(why.clone()),
                    Err(_) => *tapped = None,
                }
            }
        });
        live.publish(self, done.clone().map(Change::Item).into_iter().collect())?;
        sent.map(|_| done)
    }

    fn deny_saying(
        &self,
        id: &str,
        item: u64,
        text: &str,
        by: &str,
    ) -> Result<Option<Item>, HubError> {
        let live = self.live(id)?;
        let (terminal, tapped, reject) = {
            let mut l = lock(&live);
            let card = l.chat.items.iter().find(|i| i.id == item).cloned();
            let reject = card.as_ref().and_then(Item::sayable).map(|o| o.id.clone());
            let Some(reject) = reject.filter(|_| !text.trim().is_empty()) else {
                return Err(HubError::Refused(
                    "deny and say needs the agent's own approval and your text".to_owned(),
                ));
            };
            let Some(tapped) = l.chat.tap(item, &reject, by, now()) else {
                return Ok(card);
            };
            let said = l.chat.update(item, 0, |b| {
                if let Body::Approval { card, .. } = b {
                    card.said = Some(text.to_owned());
                }
            });
            let tapped = said.unwrap_or(tapped);
            l.publish(self, vec![Change::Item(tapped.clone())])?;
            (l.meta.terminal.clone(), tapped, reject)
        };
        let denied = self.shed_approve(&live, &terminal, tapped, &reject)?;
        let random_id = format!("deny-{item}");
        let q = |l: &Live| {
            Ok(Queued {
                denied: Some(item),
                ..self.take(l, text, &random_id, &[])?
            })
        };
        self.enqueue(id, &random_id, q)?;
        Ok(denied)
    }

    /// Adds `body` to thread `id` as cooee's own line (#75: a made routine's).
    pub fn say(&self, id: &str, body: Body) -> Result<Item, HubError> {
        let live = self.live(id)?;
        let mut live = lock(&live);
        let item = live.chat.push(now(), 0, body);
        live.publish(self, vec![Change::Item(item.clone())])?;
        Ok(item)
    }

    /// A line in thread `id` linked to thread `other` (#553 row 35): a handoff's `continued in` (`out`), or a line `from` it.
    pub fn link(&self, id: &str, other: &str, text: &str, out: bool) -> Result<Item, HubError> {
        let title = self.thread(other)?.0.title;
        let live = self.live(id)?;
        let mut live = lock(&live);
        let body = Body::Link {
            text: text.to_owned(),
            thread: other.to_owned(),
            title,
            out,
            message: None,
        };
        let item = live.chat.push(now(), 0, body);
        live.publish(self, vec![Change::Item(item.clone())])?;
        Ok(item)
    }

    /// The owner's model and effort for thread `id` (#553 row 34): kept on the thread and said in it, `None` keeping its saved effort; they apply from the agent's next start.
    pub fn pick(&self, id: &str, model: &str, effort: Option<&str>) -> Result<Item, HubError> {
        let live = self.live(id)?;
        let mut live = lock(&live);
        self.offers(&live.meta.agent, &live.meta.account, model)?;
        model.clone_into(&mut live.meta.model);
        if let Some(effort) = effort {
            effort.clone_into(&mut live.meta.effort);
        }
        self.save(&live)?;
        let effort = live.meta.effort.clone();
        let say = |what: &str, pick: &str| {
            format!("{what} {}", if pick.is_empty() { "default" } else { pick })
        };
        let text = format!(
            "{} · {} from the next start",
            say("model", model),
            say("effort", &effort)
        );
        let item = live.chat.push(now(), 0, Body::Note { text });
        live.publish(self, vec![Change::Item(item.clone())])?;
        Ok(item)
    }

    /// Sets thread `id`'s effort and permission policy mid-session through shed's `acp.set`.
    pub fn set(
        &self,
        id: &str,
        effort: Option<&str>,
        policy: Option<Policy>,
        confirm: bool,
    ) -> Result<Applied, HubError> {
        if effort.is_none() && policy.is_none() {
            return Err(HubError::Refused(
                "set needs an effort or a mode".to_owned(),
            ));
        }
        let live = self.live(id)?;
        let terminal = {
            let l = lock(&live);
            if l.meta.closed {
                return Err(HubError::Refused("this thread is closed".to_owned()));
            }
            if l.meta.kind == Kind::Room {
                return Err(HubError::Refused(
                    "rooms have no single session to change".to_owned(),
                ));
            }
            l.meta.terminal.clone()
        };
        let params = SetParams {
            name: terminal,
            to: Setting {
                effort: effort.map(str::to_owned),
                policy,
            },
            confirm,
        };
        let raw = serde_json::to_value(&params).map_err(|e| HubError::Refused(e.to_string()))?;
        let answer = self.shed.call_raw(Method::Set, raw).map_err(|e| match e {
            ShedError::Rpc(rpc) if rpc.code != ErrorCode::NoSuchTerminal.code() => {
                let why = rpc.message.split_once(": ").map(|(_, why)| why.to_owned());
                HubError::Refused(why.unwrap_or(rpc.message))
            }
            other => HubError::Shed(other),
        })?;
        let applied: Applied = serde_json::from_value(answer)
            .map_err(|e| HubError::Shed(ShedError::Bad(e.to_string())))?;
        if matches!(applied, Applied::Live | Applied::Restarted) {
            let mut live = lock(&live);
            if let Some(effort) = effort {
                live.chat.turn.effort = Some(effort.to_owned());
                effort.clone_into(&mut live.meta.effort);
                self.save(&live)?;
            }
            if let Some(policy) = policy {
                live.chat.turn.policy = Some(policy);
            }
            let turn = live.chat.turn.clone();
            live.publish(self, vec![Change::State(turn)])?;
        }
        Ok(applied)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{hub, scratch, seed};
    use super::*;

    fn note(item: &cooee_core::Item) -> &str {
        match &item.body {
            Body::Note { text } => text,
            other => panic!("not a note: {other:?}"),
        }
    }

    #[test]
    fn a_model_pick_without_an_effort_keeps_the_threads_effort() {
        let dir = scratch("pick-keeps-effort");
        seed(&dir, "t", "");
        let hub = hub(&dir);
        let set = hub.pick("t", "gpt-5.5", Some("high")).unwrap();
        assert_eq!(
            note(&set),
            "model gpt-5.5 · effort high from the next start"
        );
        let kept = hub.pick("t", "claude-sonnet-5-5", None).unwrap();
        assert_eq!(
            note(&kept),
            "model claude-sonnet-5-5 · effort high from the next start"
        );
        let (meta, _) = hub.thread("t").unwrap();
        assert_eq!(
            (meta.model.as_str(), meta.effort.as_str()),
            ("claude-sonnet-5-5", "high")
        );
        hub.pick("t", "", Some("")).unwrap();
        let (meta, _) = hub.thread("t").unwrap();
        assert_eq!((meta.model.as_str(), meta.effort.as_str()), ("", ""));
    }

    #[test]
    fn a_card_this_version_doesnt_know_is_refused_and_stays_open() {
        let dir = scratch("card-unknown");
        let card = serde_json::json!({ "id": 1, "at": 1, "kind": "approval", "tool": "Buy it", "form": "purchase",
            "options": [{ "id": "approve", "name": "approve", "kind": "" }] });
        seed(&dir, "t", &format!("{card}\n"));
        let hub = hub(&dir);
        let answer = hub.approve("t", 1, "approve", None, "me");
        assert!(matches!(&answer, Err(HubError::Refused(why)) if why.contains("purchase")));
        let items = hub.slice("t", None, 10, 0).unwrap().items;
        assert!(items[0].waits(), "{items:?}");
    }
}
