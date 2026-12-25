use std::{sync::Arc, thread, time::Duration};

use cooee_proto::logins::label;

use super::{LoginError, Logins, SignInStep, View, lock};
use crate::{Calls as _, shed_proto::AccountAnswer};

const LOCAL: [&str; 2] = ["http://localhost:", "http://127.0.0.1:"];

const PATIENCE: Duration = Duration::from_secs(20);

const LOOK: Duration = Duration::from_millis(250);

struct Sent {
    turn: u64,
    provider: String,
    account: String,
    terminal: Option<String>,
}

fn asking(screen: &str) -> Option<&str> {
    let last = screen.lines().rev().map(str::trim);
    last.into_iter().find(|l| !l.is_empty())
}

fn asks_again(before: &str, now: &str) -> bool {
    before != now && asking(before).is_some() && asking(before) == asking(now)
}

fn what(step: SignInStep) -> &'static str {
    if step == SignInStep::PasteAddress {
        "address"
    } else {
        "code"
    }
}

impl Logins {
    /// Hands the waiting sign-in of provider `name` what the owner pasted: the page's code, or the address it ended on.
    pub fn send(self: &Arc<Self>, name: &str, text: &str) -> Result<(), LoginError> {
        self.hand(name, text, PATIENCE)
    }

    pub(super) fn hand(
        self: &Arc<Self>,
        name: &str,
        text: &str,
        patience: Duration,
    ) -> Result<(), LoginError> {
        let p = self.provider(name)?;
        let provider = self.accounts_of(p.spec()).to_owned();
        let text = text.trim();
        let sent = self.take(provider, text)?;
        let before = self.screen(&sent);
        let answer = AccountAnswer {
            provider: sent.provider.clone(),
            name: sent.account.clone(),
            answer: text.to_owned(),
            machine: None,
        };
        if let Err(e) = self.probe().account_answer(&answer) {
            self.back(&sent, |_| None);
            return Err(e.into());
        }
        let logins = Arc::clone(self);
        thread::spawn(move || logins.follow(&sent, before.as_deref(), patience));
        Ok(())
    }

    fn take(&self, provider: String, text: &str) -> Result<Sent, LoginError> {
        let refused = |why: &str| Err(LoginError::Refused(why.to_owned()));
        let mut live = lock(&self.live);
        let waits = |s| matches!(s, SignInStep::PasteCode | SignInStep::PasteAddress);
        let Some(open) = live.get_mut(&provider).filter(|o| waits(o.view.step)) else {
            return refused("No sign-in is waiting for a code.");
        };
        if text.is_empty() {
            return refused("Paste the code first.");
        }
        let address = open.view.step == SignInStep::PasteAddress;
        if address && !LOCAL.iter().any(|l| text.starts_with(l)) {
            return refused("Paste the whole address. It starts with http://localhost.");
        }
        let shown = std::mem::replace(&mut open.view, SignInStep::Checking.into_view());
        open.back = Some(shown);
        let (turn, account) = (open.turn, open.account.clone());
        let terminal = open.terminal.clone();
        drop(live);
        Ok(Sent {
            turn,
            provider,
            account,
            terminal,
        })
    }

    fn screen(&self, s: &Sent) -> Option<String> {
        self.probe().screen(s.terminal.as_deref()?).ok()
    }

    fn checking(&self, s: &Sent) -> bool {
        let live = lock(&self.live);
        let open = live.get(&s.provider).filter(|o| o.turn == s.turn);
        open.is_some_and(|o| o.back.is_some())
    }

    fn back(&self, s: &Sent, why: impl FnOnce(SignInStep) -> Option<String>) {
        let mut live = lock(&self.live);
        let open = live.get_mut(&s.provider).filter(|o| o.turn == s.turn);
        if let Some(open) = open
            && let Some(shown) = open.back.take()
        {
            let why = why(shown.step).or_else(|| shown.why.clone());
            open.view = View { why, ..shown };
        }
    }

    fn follow(&self, s: &Sent, before: Option<&str>, patience: Duration) {
        let name = label(&s.provider);
        let clock = crate::clock::instant();
        while self.checking(s) {
            let now = self.screen(s);
            if (before.zip(now.as_deref())).is_some_and(|(before, now)| asks_again(before, now)) {
                return self.back(s, |step| {
                    let what = what(step);
                    Some(format!(
                        "{name} didn’t accept that. Copy the whole {what} and paste it again."
                    ))
                });
            }
            if clock.elapsed() >= patience {
                return self.back(s, |step| {
                    let what = what(step);
                    Some(format!(
                        "{name} hasn’t answered. If the {what} was wrong, copy it again and paste it here."
                    ))
                });
            }
            crate::clock::sleep(LOOK);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_login_asks_again_when_its_question_is_back_under_something_new() {
        let first = "visit:\nhttps://a.example/x\nPaste code here if prompted > \n";
        let typed = "visit:\nhttps://a.example/x\nPaste code here if prompted > hello\n";
        let told = format!("{typed}That doesn't look like the full code.\n");
        let again = format!("{told}Paste code here if prompted >\n");
        assert!(!asks_again(first, first), "nothing typed yet");
        assert!(!asks_again(first, typed));
        assert!(!asks_again(first, &told));
        assert!(asks_again(first, &again));
        assert!(!asks_again("", "\n"), "no question to look for");
    }
}
