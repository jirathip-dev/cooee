use super::{Body, Change, Chat, Item};
use crate::{
    Answer, ChatCard,
    agents::show::{self, Kit, Refusal, Reply, Shown, Told, Unsent},
};

#[derive(Debug, Clone, Default)]
pub(super) enum Tries {
    #[default]
    Fresh,
    Asked(Box<Refusal>),
    Spent,
}

impl Chat {
    fn keep(&mut self, card: ChatCard, at: u64) -> Vec<Change> {
        let body = Body::Card(Reply { card, sent: None });
        vec![Change::Item(self.push(at, 0, body))]
    }

    pub(super) fn unasked(&mut self, at: u64) -> Option<Change> {
        let Tries::Asked(no) = std::mem::take(&mut self.tries) else {
            return None;
        };
        self.keep(no.plain(), at).pop()
    }

    /// A persona's `show` call with card `text` under `kit`: drawn, refused once with what to fix, then plain.
    pub fn show(&mut self, kit: Kit, text: &str, at: u64) -> (Shown, Vec<Change>) {
        if matches!(self.tries, Tries::Spent) {
            return (Shown::Spent, Vec::new());
        }
        match (std::mem::take(&mut self.tries), show::read(kit, text)) {
            (was, Ok(card)) => {
                if matches!(was, Tries::Asked(_)) {
                    self.tries = Tries::Spent;
                }
                (Shown::Drawn, self.keep(card, at))
            }
            (Tries::Asked(_), Err(no)) => {
                self.tries = Tries::Spent;
                (Shown::Plain, self.keep(no.plain(), at))
            }
            (_, Err(no)) => {
                let say = no.say();
                self.tries = Tries::Asked(Box::new(no));
                (Shown::Again(say), Vec::new())
            }
        }
    }

    /// The owner's answer `a` to reply `item`, checked: the persona's next turn, or none for the same answer again.
    #[expect(clippy::missing_errors_doc, reason = "the error is show::Unsent")]
    pub fn act(
        &mut self,
        item: u64,
        a: &Answer,
        (by, at): (&str, u64),
    ) -> Result<(Option<Told>, Vec<Change>), Unsent> {
        let found = self.items.iter().find(|i| i.id == item);
        let Some(Body::Card(Reply { card, sent })) = found.map(|i| &i.body) else {
            return Err(Unsent::Gone);
        };
        let Some((s, told)) = show::told((item, card, sent.as_ref()), a, (by, at))? else {
            return Ok((None, Vec::new()));
        };
        let changed = self.answer(item, Some(s));
        Ok((Some(told), changed.map(Change::Item).into_iter().collect()))
    }

    /// Sets or clears reply `item`'s answer.
    pub fn answer(&mut self, item: u64, to: Option<show::Sent>) -> Option<Item> {
        self.update(item, 0, |b| {
            if let Body::Card(r) = b {
                r.sent = to;
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CardKind;

    const BAD: &str = r#"{"kind": "choice", "question": "Go?", "options": []}"#;
    const GOOD: &str = r#"{"kind": "prose", "markdown": "Hello"}"#;

    fn kinds(chat: &Chat) -> Vec<CardKind> {
        let cards = chat.items.iter().filter_map(|i| match &i.body {
            Body::Card(r) => Some(r.card.kind()),
            _ => None,
        });
        cards.collect()
    }

    #[test]
    fn a_reply_refused_twice_is_plain_after_one_retry_and_a_third_is_not_read() {
        let mut chat = Chat::default();
        let kit = show::kit("show").unwrap();
        let outcomes = [BAD, BAD, GOOD].map(|text| chat.show(kit, text, 1).0);
        assert!(
            matches!(outcomes, [Shown::Again(_), Shown::Plain, Shown::Spent]),
            "{outcomes:?}"
        );
        assert_eq!(kinds(&chat), [CardKind::Prose]);
    }

    #[test]
    fn a_turn_that_ends_after_one_refusal_keeps_its_plain_text_and_the_next_turn_starts_fresh() {
        let mut chat = Chat::default();
        let kit = show::kit("show").unwrap();
        assert!(matches!(chat.show(kit, BAD, 1).0, Shown::Again(_)));
        chat.end(2, 0, None);
        assert_eq!(kinds(&chat), [CardKind::Prose]);
        assert_eq!(chat.show(kit, GOOD, 3).0, Shown::Drawn);
        assert_eq!(kinds(&chat), [CardKind::Prose, CardKind::Prose]);
    }

    #[test]
    fn an_answered_card_tells_the_persona_once() {
        let mut chat = Chat::default();
        let kit = show::kit("show").unwrap();
        let choice = r#"{"kind": "choice", "question": "Go?",
            "options": [{"value": "y", "label": "Yes"}, {"value": "n", "label": "No"}]}"#;
        assert_eq!(chat.show(kit, choice, 1).0, Shown::Drawn);
        let yes = Answer::Choice {
            choice: "y".to_owned(),
        };
        let (told, changes) = chat.act(1, &yes, ("iPhone", 2)).unwrap();
        assert_eq!(told.map(|t| t.item), Some(1));
        assert_eq!(changes.len(), 1);
        assert_eq!(chat.act(1, &yes, ("iPhone", 3)).unwrap().0, None);
        assert_eq!(chat.act(9, &yes, ("iPhone", 3)).unwrap_err(), Unsent::Gone);
    }
}
