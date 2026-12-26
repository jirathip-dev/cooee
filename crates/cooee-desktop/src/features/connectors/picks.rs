use cooee_ffi::models::{ConnectorInfo, ConnectorPick, PickChange, picked};

#[derive(Debug, Default)]
pub(super) struct Picks {
    pub(super) now: Vec<ConnectorPick>,
    saved: Vec<ConnectorPick>,
    sent: Option<Vec<ConnectorPick>>,
    last: String,
    pub(super) problem: Option<(String, String)>,
}

fn about(change: &PickChange) -> &str {
    match change {
        PickChange::Use { connector, .. }
        | PickChange::Account { connector, .. }
        | PickChange::Tool { connector, .. } => connector,
    }
}

impl Picks {
    pub(super) fn new(saved: Vec<ConnectorPick>) -> Self {
        Self {
            now: saved.clone(),
            saved,
            ..Self::default()
        }
    }

    pub(super) const fn saving(&self) -> bool {
        self.sent.is_some()
    }

    pub(super) fn change(
        &mut self,
        connectors: &[ConnectorInfo],
        had: Vec<ConnectorPick>,
        change: PickChange,
    ) -> Option<Vec<ConnectorPick>> {
        about(&change).clone_into(&mut self.last);
        self.problem = None;
        let now = std::mem::take(&mut self.now);
        self.now = picked(connectors.to_vec(), now, had, change);
        self.next()
    }

    fn next(&mut self) -> Option<Vec<ConnectorPick>> {
        if self.sent.is_some() || self.now == self.saved {
            return None;
        }
        self.sent = Some(self.now.clone());
        self.sent.clone()
    }

    pub(super) fn finish(
        &mut self,
        answer: Result<Vec<ConnectorPick>, String>,
    ) -> Option<Vec<ConnectorPick>> {
        let sent = self.sent.take()?;
        match answer {
            Ok(saved) => {
                self.saved = saved;
                if self.now == sent {
                    self.now = self.saved.clone();
                }
                self.next()
            }
            Err(why) => {
                self.now = self.saved.clone();
                self.problem = Some((self.last.clone(), why));
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(server: &str) -> ConnectorPick {
        ConnectorPick {
            server: server.into(),
            account: None,
            tools: None,
        }
    }

    fn turn(connector: &str, on: bool) -> PickChange {
        PickChange::Use {
            connector: connector.into(),
            on,
        }
    }

    #[test]
    fn a_choice_made_during_a_save_is_saved_after_it() {
        let mut p = Picks::new(vec![pick("a")]);
        assert_eq!(
            p.change(&[], Vec::new(), turn("b", true)),
            Some(vec![pick("a"), pick("b")])
        );
        assert!(p.saving());
        assert_eq!(
            p.change(&[], Vec::new(), turn("a", false)),
            None,
            "one save at a time"
        );
        assert_eq!(p.now, [pick("b")]);
        let next = p.finish(Ok(vec![pick("a"), pick("b")]));
        assert_eq!(next, Some(vec![pick("b")]));
        assert_eq!(p.finish(Ok(vec![pick("b")])), None);
        assert!(!p.saving() && p.problem.is_none());
        assert_eq!(p.now, [pick("b")]);
    }

    #[test]
    fn a_refused_save_puts_the_switch_back_and_says_why_beside_it() {
        let mut p = Picks::new(vec![pick("a")]);
        p.change(&[], Vec::new(), turn("a", false));
        assert_eq!(p.finish(Err("no config folder".into())), None);
        assert_eq!(p.now, [pick("a")]);
        assert_eq!(p.problem, Some(("a".into(), "no config folder".into())));
        assert!(!p.saving());
        p.change(&[], Vec::new(), turn("a", false));
        assert_eq!(p.problem, None);
    }

    #[test]
    fn what_the_server_saved_is_what_shows() {
        let limited = ConnectorPick {
            tools: Some(vec!["read".into()]),
            ..pick("a")
        };
        let mut p = Picks::new(Vec::new());
        p.change(&[], Vec::new(), turn("a", true));
        p.finish(Ok(vec![limited.clone()]));
        assert_eq!(p.now, [limited]);
    }

    #[test]
    fn a_switch_flipped_back_during_a_save_is_saved_back() {
        let mut p = Picks::new(vec![pick("a")]);
        p.change(&[], Vec::new(), turn("a", false));
        assert_eq!(p.change(&[], Vec::new(), turn("a", true)), None);
        assert_eq!(p.finish(Ok(Vec::new())), Some(vec![pick("a")]));
    }
}
