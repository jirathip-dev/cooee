use cooee_ffi::models::{LoginScreen, login_opening};
use cooee_proto::logins::SignInStep;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Next {
    Wait,
    Close,
    Stop,
}

#[derive(Debug)]
pub(super) struct Card {
    pub(super) provider: String,
    pub(super) account: Option<String>,
    pub(super) screen: LoginScreen,
    pub(super) problem: Option<String>,
    pub(super) lost: Option<String>,
    pub(super) busy: bool,
    #[cfg(target_os = "macos")]
    pub(super) copied: bool,
    turn: u64,
}

impl Card {
    pub(super) const fn over(&self) -> bool {
        matches!(
            self.screen.step,
            SignInStep::None | SignInStep::Done | SignInStep::Failed
        )
    }

    pub(super) fn wrong(&self) -> Vec<&str> {
        let lost = self
            .lost
            .as_ref()
            .filter(|l| Some(*l) != self.problem.as_ref());
        let all = [self.screen.why.as_ref(), self.problem.as_ref(), lost];
        all.into_iter().flatten().map(String::as_str).collect()
    }
}

#[derive(Debug, Default)]
pub(crate) struct SignIns {
    #[cfg(target_os = "macos")]
    pub(super) rows: Vec<cooee_ffi::models::SignInRow>,
    pub(super) card: Option<Card>,
    #[cfg(target_os = "macos")]
    pub(super) menu: Option<super::page::AccountMenu>,
    turns: u64,
}

impl SignIns {
    pub(super) fn begin(&mut self, provider: &str, account: Option<&str>) -> Option<u64> {
        if let Some(open) = self.card.as_mut().filter(|c| !c.over()) {
            open.problem = Some("Finish or cancel this sign-in first.".to_owned());
            return None;
        }
        Some(self.open(provider, account))
    }

    pub(super) fn again(&mut self) -> Option<u64> {
        let card = self.card.take()?;
        Some(self.open(&card.provider, card.account.as_deref()))
    }

    fn open(&mut self, provider: &str, account: Option<&str>) -> u64 {
        self.turns += 1;
        self.card = Some(Card {
            provider: provider.to_owned(),
            account: account.map(str::to_owned),
            screen: login_opening(provider),
            problem: None,
            lost: None,
            busy: false,
            #[cfg(target_os = "macos")]
            copied: false,
            turn: self.turns,
        });
        self.turns
    }

    pub(super) fn card(&mut self, turn: u64) -> Option<&mut Card> {
        self.card.as_mut().filter(|c| c.turn == turn)
    }

    #[cfg(target_os = "macos")]
    pub(super) fn turn(&self) -> Option<u64> {
        self.card.as_ref().map(|c| c.turn)
    }

    pub(super) fn refused(&mut self, turn: u64, why: String) {
        if let Some(card) = self.card(turn) {
            card.screen.step = SignInStep::Failed;
            card.screen.says = String::new();
            card.screen.why = Some(why);
        }
    }

    pub(super) fn heard(&mut self, turn: u64, answer: Result<LoginScreen, String>) -> Next {
        let Some(card) = self.card(turn) else {
            return Next::Stop;
        };
        match answer {
            Err(why) => {
                card.lost = Some(why);
                Next::Wait
            }
            Ok(screen) => {
                card.lost = None;
                if screen.step != card.screen.step {
                    card.problem = None;
                }
                card.screen = screen;
                match card.screen.step {
                    SignInStep::Done | SignInStep::None => {
                        self.card = None;
                        Next::Close
                    }
                    SignInStep::Failed => Next::Stop,
                    _ => Next::Wait,
                }
            }
        }
    }

    pub(super) fn tried(&mut self, turn: u64, answer: Result<(), String>) -> bool {
        let done = answer.is_ok();
        if let Some(card) = self.card(turn) {
            card.busy = false;
            card.problem = answer.err();
        }
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(step: SignInStep) -> LoginScreen {
        LoginScreen {
            step,
            ..login_opening("codex")
        }
    }

    #[test]
    fn a_card_follows_the_sign_in_and_closes_by_itself_when_it_is_done() {
        let mut s = SignIns::default();
        let turn = s.begin("codex", Some("default")).unwrap();
        assert_eq!(s.card(turn).unwrap().screen.step, SignInStep::Starting);
        assert_eq!(s.heard(turn, Ok(at(SignInStep::EnterCode))), Next::Wait);
        assert_eq!(s.heard(turn, Ok(at(SignInStep::Checking))), Next::Wait);
        assert_eq!(s.heard(turn, Ok(at(SignInStep::Done))), Next::Close);
        assert!(s.card.is_none());
        assert_eq!(s.heard(turn, Ok(at(SignInStep::EnterCode))), Next::Stop);
    }

    #[test]
    fn a_lost_connection_shows_until_the_next_answer_and_a_refusal_until_the_sign_in_moves_on() {
        let mut s = SignIns::default();
        let turn = s.begin("claude", Some("default")).unwrap();
        s.heard(turn, Ok(at(SignInStep::PasteCode)));
        s.tried(turn, Err("Paste the code first.".into()));
        assert_eq!(s.heard(turn, Err("no answer".into())), Next::Wait);
        let card = s.card(turn).unwrap();
        assert_eq!(card.wrong(), ["Paste the code first.", "no answer"]);
        assert_eq!(card.screen.step, SignInStep::PasteCode);
        s.heard(turn, Ok(at(SignInStep::PasteCode)));
        assert_eq!(s.card(turn).unwrap().wrong(), ["Paste the code first."]);
        s.heard(turn, Err("Paste the code first.".into()));
        assert_eq!(s.card(turn).unwrap().wrong(), ["Paste the code first."]);
        s.heard(turn, Ok(at(SignInStep::Checking)));
        assert_eq!(s.card(turn).unwrap().wrong(), Vec::<&str>::new());
    }

    #[test]
    fn a_failed_sign_in_stays_to_say_why_and_starts_again_for_the_same_account() {
        let mut s = SignIns::default();
        let turn = s.begin("claude", Some("work")).unwrap();
        s.refused(turn, "Sign in on the Mini itself.".into());
        let card = s.card(turn).unwrap();
        assert!(card.over() && card.screen.says.is_empty());
        assert_eq!(
            card.screen.why.as_deref(),
            Some("Sign in on the Mini itself.")
        );
        let next = s.again().unwrap();
        let card = s.card(next).unwrap();
        assert_eq!(
            (card.provider.as_str(), card.account.as_deref()),
            ("claude", Some("work"))
        );
        assert!(next > turn);
        assert_eq!(
            s.heard(turn, Ok(at(SignInStep::Done))),
            Next::Stop,
            "an old answer"
        );
        assert_eq!(s.card(next).unwrap().screen.step, SignInStep::Starting);
    }

    #[test]
    fn a_second_sign_in_waits_for_the_first_and_a_refused_code_leaves_the_card_open() {
        let mut s = SignIns::default();
        let turn = s.begin("claude", Some("work")).unwrap();
        assert_eq!(s.begin("codex", Some("default")), None);
        let card = s.card(turn).unwrap();
        assert_eq!(card.provider, "claude");
        assert!(card.problem.is_some());
        card.busy = true;
        assert!(!s.tried(turn, Err("Paste the code first.".into())));
        let card = s.card(turn).unwrap();
        assert!(!card.busy && !card.over());
        assert_eq!(card.problem.as_deref(), Some("Paste the code first."));
        assert!(s.tried(turn, Ok(())));
        assert_eq!(s.card(turn).unwrap().problem, None);
    }
}
