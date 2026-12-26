use std::{
    collections::HashMap,
    sync::{Mutex, mpsc},
    time::Duration,
};

use cooee_core::{
    Body, Change, Item, agents,
    agents::route::{Mode, WhoCanMessage},
};

use super::{Hub, HubError, fresh::Summary, lock, now};

const DEPTH: usize = 2;

pub(super) const OWNER_NOTE: &str = "[The owner's note; the asker gets it with your reply]:";

fn no<T>(code: &str, why: &str) -> Result<T, HubError> {
    Err(HubError::Refused(format!("{code}: {why}")))
}

#[derive(Default)]
pub(super) struct State {
    pub(super) asks: Mutex<HashMap<String, Waiter>>,
}

pub(super) enum Waiter {
    Waiting(mpsc::Sender<String>),
    Late(Box<Exchange>),
    Summary(Summary),
}

pub(super) struct Exchange {
    id: String,
    asker: String,
    name: String,
    x: String,
    question: u64,
    ask: u64,
    start: std::time::Instant,
}

fn ask_card((target, name, message): (&str, &str, &str), thread: &str, outcome: &str) -> Body {
    Body::Ask {
        persona: target.to_owned(),
        name: name.to_owned(),
        text: message.to_owned(),
        thread: thread.to_owned(),
        outcome: outcome.to_owned(),
        secs: 0,
        note: String::new(),
    }
}

impl Hub {
    /// Thread `id`'s persona asks `target`, waiting `wait` for the reply; refused `NOT_ALLOWED`, `HAND_OFF` or `DEPTH`.
    #[expect(clippy::missing_errors_doc, reason = "the line names the refusals")]
    pub fn ask_persona(
        &self,
        (id, token): (&str, &str),
        target: &str,
        message: &str,
        wait: Duration,
    ) -> Result<String, HubError> {
        let meta = self.token_of(id, token)?;
        let to = self.agent_of(target);
        let name = to
            .as_ref()
            .map_or_else(|| target.to_owned(), |p| p.name.clone());
        let who = to
            .as_ref()
            .map_or_else(WhoCanMessage::default, |a| a.who_can_message);
        let open = match who {
            WhoCanMessage::Anyone => true,
            WhoCanMessage::Chief => self.is_chief(&meta),
            WhoCanMessage::Nobody => false,
        };
        let asker = agents::find(self.config_dir(), &self.data, &meta.profile).ok();
        let Some(asker) = asker.filter(|_| open) else {
            self.say(id, ask_card((target, &name, message), "", "not_allowed"))?;
            let why = match who {
                WhoCanMessage::Chief => "only from Chief",
                _ => "from no one",
            };
            return no("NOT_ALLOWED", &format!("{name} takes messages {why}"));
        };
        if to.is_some_and(|a| a.mode() == Mode::HandOff) {
            return no("HAND_OFF", &format!("{name} works with the owner directly"));
        }
        let asker = (meta.profile.as_str(), asker.name.as_str());
        self.exchange(id, asker, (target, &name), message, wait)
    }

    pub(super) fn exchange(
        &self,
        id: &str,
        (speaker, asker): (&str, &str),
        (target, name): (&str, &str),
        message: &str,
        wait: Duration,
    ) -> Result<String, HubError> {
        let card = |thread: &str, outcome: &str| ask_card((target, name, message), thread, outcome);
        if self.ask_depth(&self.thread(id)?.0.asked_by) >= DEPTH {
            self.say(id, card("", "depth"))?;
            return no("DEPTH", "an asked persona may ask one more, no further");
        }
        let key = format!("{id}>{target}");
        let (tx, rx) = mpsc::channel();
        {
            let mut asks = lock(&self.areas.ask.asks);
            if asks.contains_key(&key) {
                return no("BUSY", "still waiting for that persona");
            }
            asks.insert(key.clone(), Waiter::Waiting(tx));
        }
        let (rid, by) = (format!("ask-{key}-{}", now()), format!("[{asker}]:"));
        let start = cooee_core::clock::instant();
        let sent = self.send_ask((id, target), message, &rid, &by);
        let x = match sent {
            Ok(x) => x,
            Err(e) => {
                lock(&self.areas.ask.asks).remove(&key);
                self.say(id, card("", "offline"))?;
                return no("OFFLINE", &format!("{target} can't take it: {e}"));
            }
        };
        let prepare = || -> Result<Exchange, HubError> {
            let question = self.revise(
                &x,
                |i| sent_as(i, &rid),
                |i| speaker.clone_into(&mut i.speaker),
            )?;
            let ask = self.say(id, card(&x, "asking"))?.id;
            Ok(Exchange {
                id: id.to_owned(),
                asker: asker.to_owned(),
                name: name.to_owned(),
                x,
                question,
                ask,
                start,
            })
        };
        let exchange = prepare().inspect_err(|_| {
            lock(&self.areas.ask.asks).remove(&key);
        })?;
        self.awaited((&key, target), exchange, &rx, wait)
    }

    fn awaited(
        &self,
        (key, target): (&str, &str),
        exchange: Exchange,
        rx: &mpsc::Receiver<String>,
        wait: Duration,
    ) -> Result<String, HubError> {
        let got = rx.recv_timeout(wait);
        if let Ok(reply) = got {
            return self.returned(&exchange, reply);
        }
        let secs = exchange.start.elapsed().as_secs();
        self.answered(&exchange.id, exchange.ask, "timeout", secs, "")?;
        if got == Err(mpsc::RecvTimeoutError::Disconnected) {
            return no("TIMEOUT", &format!("{target} stopped without a reply"));
        }
        let raced = {
            let mut asks = lock(&self.areas.ask.asks);
            match rx.try_recv() {
                Ok(reply) => Some((exchange, reply)),
                Err(mpsc::TryRecvError::Disconnected) => None,
                Err(mpsc::TryRecvError::Empty) => {
                    asks.insert(key.to_owned(), Waiter::Late(Box::new(exchange)));
                    None
                }
            }
        };
        if let Some((e, reply)) = raced {
            self.late(&e, reply)?;
        }
        no(
            "TIMEOUT",
            &format!("no reply from {target} in time; a late reply will follow when ready"),
        )
    }

    pub(super) fn finish_exchange(&self, key: &str, text: String) -> Result<(), HubError> {
        let late = {
            let mut asks = lock(&self.areas.ask.asks);
            match asks.remove(key) {
                Some(Waiter::Waiting(tx)) => {
                    tx.send(text).ok();
                    None
                }
                Some(Waiter::Late(e)) => Some((e, text)),
                _ => None,
            }
        };
        if let Some((e, text)) = late {
            self.late(&e, text)?;
        }
        Ok(())
    }

    fn late(&self, e: &Exchange, reply: String) -> Result<(), HubError> {
        let reply = self.returned(e, reply)?;
        let text = format!("[Late reply from {}]: {reply}", e.name);
        let rid = format!("late-{}-{}", e.x, e.ask);
        let open = {
            let live = self.live(&e.id)?;
            let l = lock(&live);
            !l.meta.closed && (l.chat.turn.state != "ended" || l.lost())
        };
        if open {
            self.queue_as(&e.id, (&text, &rid), &[], (None, None))?;
        }
        Ok(())
    }

    fn returned(&self, e: &Exchange, reply: String) -> Result<String, HubError> {
        let notes = self.notes(&e.x, e.question)?;
        let secs = e.start.elapsed().as_secs();
        self.answered(&e.id, e.ask, "replied", secs, &notes)?;
        let with = if notes.is_empty() {
            ""
        } else {
            " with your note"
        };
        let back = format!("returned to {}{with} · {secs}s", e.asker);
        self.say(&e.x, Body::Note { text: back })?;
        Ok(if notes.is_empty() {
            reply
        } else {
            format!("{reply}\n\n[The owner's note to {}: {notes}]", e.name)
        })
    }

    fn ask_depth(&self, asked_by: &str) -> usize {
        let (mut depth, mut up) = (0, asked_by.to_owned());
        while !up.is_empty() {
            depth += 1;
            up = self
                .thread(&up)
                .map_or_else(|_| String::new(), |t| t.0.asked_by);
        }
        depth
    }

    fn send_ask(
        &self,
        (id, target): (&str, &str),
        message: &str,
        rid: &str,
        by: &str,
    ) -> Result<String, HubError> {
        let open = self.all().into_iter().find_map(|l| {
            let m = &lock(&l).meta;
            (m.asked_by == id && m.profile == target && !m.closed).then(|| m.id.clone())
        });
        match open {
            Some(x) => self.send_on(&x, (message, rid), by).map(|_| x),
            None => self.seat(target, (message, rid, &[]), |r| {
                id.clone_into(&mut r.asked_by);
                format!("{}\n\n{by}", r.instructions.trim_end())
                    .trim_start()
                    .clone_into(&mut r.instructions);
            }),
        }
    }

    fn answered(
        &self,
        id: &str,
        item: u64,
        outcome: &str,
        secs: u64,
        note: &str,
    ) -> Result<u64, HubError> {
        self.revise(
            id,
            |i| i.id == item,
            |i| {
                if let Body::Ask {
                    outcome: o,
                    secs: s,
                    note: n,
                    ..
                } = &mut i.body
                {
                    outcome.clone_into(o);
                    *s = secs;
                    note.clone_into(n);
                }
            },
        )
    }

    fn notes(&self, x: &str, question: u64) -> Result<String, HubError> {
        let live = self.live(x)?;
        let live = lock(&live);
        let owner = live
            .chat
            .items
            .iter()
            .filter(|i| i.id > question && i.speaker.is_empty());
        let notes: Vec<&str> = owner
            .filter_map(|i| match &i.body {
                Body::You { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        Ok(notes.join("\n"))
    }

    pub(super) fn revise(
        &self,
        id: &str,
        pick: impl Fn(&Item) -> bool,
        f: impl FnOnce(&mut Item),
    ) -> Result<u64, HubError> {
        let live = self.live(id)?;
        let mut live = lock(&live);
        let Some(item) = live.chat.items.iter_mut().rev().find(|i| pick(i)) else {
            return Ok(0);
        };
        f(item);
        let item = item.clone();
        live.publish(self, vec![Change::Item(item.clone())])?;
        Ok(item.id)
    }
}

pub(super) fn sent_as(item: &Item, random_id: &str) -> bool {
    matches!(&item.body, Body::You { random_id: r, .. } if r == random_id)
}
