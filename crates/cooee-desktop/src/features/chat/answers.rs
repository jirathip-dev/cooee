use std::collections::{HashMap, HashSet};

use crate::features::devices::passkey::Refused;

type Ask = (String, u64);

#[derive(Default)]
pub(crate) struct Answers {
    going: HashSet<Ask>,
    refused: HashMap<Ask, Refused>,
}

impl Answers {
    pub(super) fn start(&mut self, thread: &str, item: u64) -> bool {
        let ask = (thread.to_owned(), item);
        self.refused.remove(&ask);
        self.going.insert(ask)
    }

    pub(super) fn end(&mut self, thread: &str, item: u64, refused: Option<Refused>) {
        let ask = (thread.to_owned(), item);
        self.going.remove(&ask);
        if let Some(why) = refused {
            self.refused.insert(ask, why);
        }
    }

    pub(super) fn going(&self, thread: &str, item: u64) -> bool {
        self.going.contains(&(thread.to_owned(), item))
    }

    pub(super) fn refused(&self, thread: &str, item: u64) -> Option<&Refused> {
        self.refused.get(&(thread.to_owned(), item))
    }

    pub(crate) fn passkey_made(&mut self) {
        self.refused.retain(|_, why| *why != Refused::NoPasskey);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ask_is_answered_once_at_a_time_and_says_why_it_is_still_open() {
        let mut answers = Answers::default();
        assert!(answers.start("t", 4) && !answers.start("t", 4));
        assert!(answers.start("t", 5), "another ask");
        answers.end("t", 4, Some(Refused::Cancelled));
        assert!(!answers.going("t", 4) && answers.going("t", 5));
        assert_eq!(answers.refused("t", 4), Some(&Refused::Cancelled));
        assert_eq!(answers.refused("other", 4), None);
        assert!(answers.start("t", 4), "it can be tried again");
        assert_eq!(answers.refused("t", 4), None);
        answers.end("t", 4, None);
        assert!(!answers.going("t", 4) && answers.refused("t", 4).is_none());
    }

    #[test]
    fn a_new_passkey_takes_away_only_the_reason_it_settles() {
        let mut answers = Answers::default();
        answers.end("t", 4, Some(Refused::NoPasskey));
        answers.end("t", 5, Some(Refused::Cancelled));
        answers.passkey_made();
        assert_eq!(answers.refused("t", 4), None);
        assert_eq!(answers.refused("t", 5), Some(&Refused::Cancelled));
    }
}
