use cooee_core::Change;

use super::{
    summary::{Summary, key},
    told::Told,
};
use crate::hub::{Hub, ask::Waiter, live::Live, lock, now};

pub(super) struct Over {
    state: String,
    note: Option<String>,
    failed: bool,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(in crate::hub) enum Leaves {
    #[default]
    Nothing,
    Going,
    Over,
}

impl Summary {
    pub(super) fn whole(&mut self) -> Option<String> {
        let failed = self.over.as_ref().is_some_and(|o| o.failed);
        self.said.take_if(|_| !failed)
    }
}

impl Live {
    fn summary_end(&self, failed: bool) -> Over {
        let turn = &self.chat.turn;
        let (state, note) = if self.turning() {
            ("done".to_owned(), None)
        } else {
            (turn.state.clone(), turn.note.clone())
        };
        Over {
            state,
            note,
            failed,
        }
    }

    pub(super) fn rest(&mut self, over: Over) -> Vec<Change> {
        if !self.turning() {
            return Vec::new();
        }
        let mut changes = self.chat.reported(&over.state, over.note);
        changes.push(Change::State(self.chat.turn.clone()));
        changes
    }

    pub(super) fn turn_over(&mut self) -> Vec<Change> {
        self.rest(self.summary_end(false))
    }

    pub(super) fn left_over(&mut self, told: &Told) -> Vec<Change> {
        let (after, drops) = match (self.reach.leaves, told) {
            (Leaves::Nothing, _) => return Vec::new(),
            (_, Told::Failed | Told::Over) | (Leaves::Over, Told::Unsaid | Told::Overtaken) => {
                (Leaves::Nothing, true)
            }
            (_, Told::Said(_) | Told::Unsaid) => (Leaves::Nothing, false),
            (leaves, _) => (leaves, false),
        };
        self.reach.leaves = after;
        if drops {
            self.chat.unsaid(now())
        } else {
            Vec::new()
        }
    }
}

impl Hub {
    pub(in crate::hub) fn summing_again(
        &self,
        l: &mut Live,
        told: Option<Told>,
        asked: bool,
    ) -> Vec<Change> {
        let failed = matches!(told, Some(Told::Failed));
        let over = failed || matches!(told, Some(Told::Over));
        let ended = l.chat.turn.state == "ended";
        let going = l.reach.leaves == Leaves::Going;
        if (over || ended) && going || ended && self.has_summary(l) {
            l.reach.leaves = Leaves::Over;
        }
        let told = match told {
            None if l.chat.turn.state == "done" => Told::Unsaid,
            Some(told) if asked => told,
            _ => return Vec::new(),
        };
        if over
            && let Some(Waiter::Summary(s)) = lock(&self.areas.ask.asks).get_mut(&key(&l.meta.id))
            && (failed || s.said.is_none())
        {
            s.over = Some(l.summary_end(failed));
            return Vec::new();
        }
        self.summing(l, "working", told)
    }

    pub(in crate::hub) fn finish_summaries(&self) {
        for live in self.all() {
            let mut l = lock(&live);
            let Some(mut summary) = self.summary_over(&l.meta.id) else {
                continue;
            };
            let said = summary.whole();
            let over = summary.over.map(|o| l.rest(o));
            let mut changes = over.unwrap_or_default();
            match said {
                Some(text) => _ = summary.tx.send(text),
                None => changes.extend(l.chat.unsaid(now())),
            }
            if let Err(e) = l.publish(self, changes) {
                cooee_core::note!("cooee: {e}");
            }
        }
    }

    pub(super) fn has_summary(&self, l: &Live) -> bool {
        lock(&self.areas.ask.asks).contains_key(&key(&l.meta.id))
    }

    fn summary_over(&self, id: &str) -> Option<Summary> {
        let mut asks = lock(&self.areas.ask.asks);
        let over = |w: &mut Waiter| matches!(w, Waiter::Summary(s) if s.over.is_some());
        match asks.extract_if(|k, w| *k == key(id) && over(w)).next() {
            Some((_, Waiter::Summary(summary))) => Some(summary),
            _ => None,
        }
    }
}
