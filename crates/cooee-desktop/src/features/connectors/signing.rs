use cooee_ffi::FfiError;
use cooee_ffi::models::{ConnectorFlowInfo, ConnectorSignInInfo};

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Next {
    Wait,
    Done,
    Stop,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Step {
    Starting,
    Browser {
        flow: String,
        open: String,
    },
    Token {
        flow: String,
        help: String,
        typed: String,
        saving: bool,
    },
    Failed,
}

pub(super) struct SignIn {
    pub(super) connector: String,
    pub(super) account: String,
    pub(super) step: Step,
    pub(super) problem: Option<String>,
    turn: u64,
}

impl SignIn {
    pub(super) const fn new(connector: String, account: String, turn: u64) -> Self {
        Self {
            connector,
            account,
            step: Step::Starting,
            problem: None,
            turn,
        }
    }

    pub(super) const fn turn(&self) -> u64 {
        self.turn
    }

    pub(super) fn again(&mut self, turn: u64) {
        self.turn = turn;
        self.step = Step::Starting;
        self.problem = None;
    }

    pub(super) fn started(
        &mut self,
        answer: Result<ConnectorSignInInfo, String>,
    ) -> Option<String> {
        let start = match answer {
            Ok(start) => start,
            Err(why) => {
                self.fail(why);
                return None;
            }
        };
        let (flow, help) = (start.flow, start.help.unwrap_or_default());
        self.step = match start.open.clone() {
            Some(open) => Step::Browser { flow, open },
            None => Step::Token {
                flow,
                help,
                typed: String::new(),
                saving: false,
            },
        };
        start.open
    }

    pub(super) fn heard(&mut self, answer: Result<ConnectorFlowInfo, FfiError>) -> Next {
        match answer {
            Err(e @ (FfiError::Network { .. } | FfiError::Decode { .. })) => {
                self.problem = Some(e.to_string());
                Next::Wait
            }
            Err(e) => self.fail(e.to_string()),
            Ok(flow) => match flow.state.as_str() {
                "signed_in" => Next::Done,
                "waiting" => {
                    self.problem = None;
                    Next::Wait
                }
                _ => {
                    let why = flow.why.filter(|w| !w.is_empty());
                    self.fail(why.unwrap_or_else(|| "The sign-in did not finish.".to_owned()))
                }
            },
        }
    }

    fn fail(&mut self, why: String) -> Next {
        self.step = Step::Failed;
        self.problem = Some(why);
        Next::Stop
    }

    pub(super) const fn typed(&mut self) -> Option<&mut String> {
        match &mut self.step {
            Step::Token {
                typed,
                saving: false,
                ..
            } => Some(typed),
            _ => None,
        }
    }

    pub(super) fn send(&mut self) -> Option<(Option<String>, String)> {
        let again = self.problem.is_some();
        let Step::Token {
            flow,
            typed,
            saving,
            ..
        } = &mut self.step
        else {
            return None;
        };
        if *saving || typed.trim().is_empty() {
            return None;
        }
        *saving = true;
        self.problem = None;
        Some(((!again).then(|| flow.clone()), typed.trim().to_owned()))
    }

    pub(super) fn refused(&mut self, why: String) {
        if let Step::Token { saving, .. } = &mut self.step {
            *saving = false;
        }
        self.problem = Some(why);
    }

    pub(super) const fn saving(&self) -> bool {
        matches!(self.step, Step::Token { saving: true, .. })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start(open: Option<&str>) -> ConnectorSignInInfo {
        ConnectorSignInInfo {
            flow: "f1".into(),
            help: open.is_none().then(|| "Make a token.".into()),
            open: open.map(Into::into),
            until: None,
        }
    }

    fn flow(state: &str, why: Option<&str>) -> ConnectorFlowInfo {
        ConnectorFlowInfo {
            state: state.into(),
            connector: "linear".into(),
            account: "work".into(),
            why: why.map(Into::into),
        }
    }

    fn lost() -> FfiError {
        FfiError::Network {
            why: "no answer".into(),
            offline: false,
        }
    }

    fn sign_in() -> SignIn {
        SignIn::new("linear".into(), "work".into(), 1)
    }

    #[test]
    fn a_browser_sign_in_waits_through_a_lost_connection_until_the_server_says_it_is_done() {
        let mut s = sign_in();
        let page = "https://auth.example/";
        assert_eq!(s.started(Ok(start(Some(page)))).as_deref(), Some(page));
        assert_eq!(s.heard(Ok(flow("waiting", None))), Next::Wait);
        assert_eq!(s.heard(Err(lost())), Next::Wait);
        assert_eq!(s.problem.as_deref(), Some("no answer"));
        assert_eq!(s.heard(Ok(flow("waiting", None))), Next::Wait);
        assert_eq!(s.problem, None);
        assert_eq!(s.heard(Ok(flow("signed_in", None))), Next::Done);
    }

    #[test]
    fn a_failed_sign_in_says_why_and_starts_again() {
        let mut s = sign_in();
        s.started(Ok(start(Some("https://auth.example/"))));
        assert_eq!(s.heard(Ok(flow("failed", Some("denied")))), Next::Stop);
        assert_eq!(
            (s.step == Step::Failed, s.problem.as_deref()),
            (true, Some("denied"))
        );
        s.again(2);
        assert_eq!((s.turn(), s.problem.clone()), (2, None));
        assert!(s.step == Step::Starting);
        let gone = FfiError::Http {
            status: 404,
            text: "no such sign-in".into(),
        };
        assert_eq!(
            s.heard(Err(gone)),
            Next::Stop,
            "a restarted server forgot it"
        );
        assert_eq!(s.started(Err("needs a client".into())), None);
        assert_eq!(s.problem.as_deref(), Some("needs a client"));
    }

    #[test]
    fn a_refused_token_stays_typed_and_the_next_try_starts_another_flow() {
        let mut s = sign_in();
        assert_eq!(s.started(Ok(start(None))), None);
        assert_eq!(s.send(), None, "nothing typed");
        s.typed().unwrap().push_str(" tok-1 ");
        assert_eq!(s.send(), Some((Some("f1".into()), "tok-1".into())));
        assert!(s.saving() && s.typed().is_none());
        assert_eq!(s.send(), None, "one save at a time");
        s.refused("the keychain is locked".into());
        assert_eq!(s.typed().map(|t| t.clone()).as_deref(), Some(" tok-1 "));
        assert_eq!(s.send(), Some((None, "tok-1".into())));
    }
}
