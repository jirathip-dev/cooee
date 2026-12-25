use std::{
    sync::{Arc, atomic::Ordering},
    thread,
    time::Duration,
};

use cooee_proto::logins::{label, stuck};

use super::{LoginError, Logins, SignInStep, View, kept::LoginFile, lock};
use crate::{
    Calls as _, Shed, ShedError,
    agents::DEFAULT,
    provider::AccountSignIn,
    shed_proto::{Account, AccountAdd, AccountLogin, Login, LoginAnswer, WaitOutcome, WaitParams},
};

pub(crate) const LOGIN_TIMEOUT: f64 = 600.0;

const PROBE: Duration = Duration::from_secs(30);

const ASK: Duration = Duration::from_secs(45);

pub(super) struct Open {
    pub(super) turn: u64,
    pub(super) account: String,
    pub(super) terminal: Option<String>,
    pub(super) view: View,
    pub(super) back: Option<View>,
}

struct Started {
    turn: u64,
    provider: String,
    account: String,
    new: bool,
}

const fn over(step: SignInStep) -> bool {
    matches!(
        step,
        SignInStep::None | SignInStep::Done | SignInStep::Failed
    )
}

fn asked(login: Login) -> View {
    let step = match (&login.link, &login.code, login.answer) {
        (Some(_), _, Some(LoginAnswer::Paste)) => SignInStep::PasteCode,
        (Some(_), _, Some(LoginAnswer::Callback)) => SignInStep::PasteAddress,
        (Some(_), Some(_), _) => SignInStep::EnterCode,
        _ => return SignInStep::Unclear.into_view(),
    };
    View {
        step,
        link: login.link,
        code: login.code,
        why: None,
    }
}

fn failed(why: String) -> View {
    View {
        step: SignInStep::Failed,
        why: Some(why),
        ..View::default()
    }
}

fn ending(
    provider: &str,
    before: SignInStep,
    late: bool,
    now: &Result<Account, ShedError>,
) -> View {
    let name = label(provider);
    let state = match now {
        Ok(a) => AccountSignIn::of(a),
        Err(e) => return failed(format!("Cooee couldn’t check the account: {e}")),
    };
    match (state, before) {
        (AccountSignIn::Ready | AccountSignIn::Limited, _) => SignInStep::Done.into_view(),
        (_, SignInStep::Unclear) => failed(stuck(provider)),
        _ if late => failed("This sign-in ran out of time. Try again.".to_owned()),
        (_, SignInStep::Checking) => failed(format!(
            "{name} didn’t accept that. Try again, and use the new code."
        )),
        _ => failed("The sign-in didn’t finish. Try again.".to_owned()),
    }
}

impl Logins {
    /// Opens provider `name`'s sign-in for `account` (none: the default), or for a new account; [`Logins::view`] follows it.
    pub fn start(
        self: &Arc<Self>,
        name: &str,
        account: Option<&str>,
        new: bool,
    ) -> Result<(), LoginError> {
        let p = self.provider(name)?;
        let provider = self.accounts_of(p.spec()).to_owned();
        let name = label(&provider);
        let record = self.providers.record(&p.spec().agent);
        if record.is_some_and(|r| r.remote_login.is_none()) {
            return Err(LoginError::Refused(format!(
                "Cooee can’t open {name}’s sign-in here. Sign in on the Mini itself, then come back."
            )));
        }
        let wanted = account.filter(|a| !a.is_empty()).unwrap_or(DEFAULT);
        let mut live = lock(&self.live);
        if let Some(open) = live.get(&provider).filter(|o| !over(o.view.step)) {
            if !new && open.account == wanted {
                return Ok(());
            }
            return Err(LoginError::Refused(format!(
                "Another {name} sign-in is open. Cancel it first."
            )));
        }
        let account = if new {
            self.add(&provider)?
        } else {
            wanted.to_owned()
        };
        let turn = self.turns.fetch_add(1, Ordering::Relaxed);
        let open = Open {
            turn,
            account: account.clone(),
            terminal: None,
            view: SignInStep::Starting.into_view(),
            back: None,
        };
        live.insert(provider.clone(), open);
        drop(live);
        let logins = Arc::clone(self);
        let started = Started {
            turn,
            provider,
            account,
            new,
        };
        thread::spawn(move || logins.run(&started));
        Ok(())
    }

    pub(super) fn probe(&self) -> Shed {
        self.shed.clone().timeout(PROBE)
    }

    fn add(&self, provider: &str) -> Result<String, LoginError> {
        let taken: Vec<String> = (self.shed.accounts(Some(provider))?.into_iter())
            .map(|a| a.name)
            .collect();
        let account = (2..=u16::MAX)
            .map(|i| format!("account-{i}"))
            .find(|n| !taken.contains(n))
            .ok_or_else(|| LoginError::Refused("no free account name".to_owned()))?;
        self.shed.account_add(&AccountAdd {
            provider: provider.to_owned(),
            name: account.clone(),
            ..AccountAdd::default()
        })?;
        Ok(account)
    }

    fn change(&self, s: &Started, act: impl FnOnce(&mut Open)) -> bool {
        let mut live = lock(&self.live);
        let open = live.get_mut(&s.provider).filter(|o| o.turn == s.turn);
        open.map(act).is_some()
    }

    fn run(&self, s: &Started) {
        let params = AccountLogin {
            provider: s.provider.clone(),
            name: s.account.clone(),
            remote: true,
            ..AccountLogin::default()
        };
        let file = self.login_file(&s.provider, &s.account);
        let end = match self.shed.clone().timeout(ASK).account_login(&params) {
            Err(e) => failed(format!("The sign-in didn’t start: {e}")),
            Ok(login) => {
                let terminal = login.terminal.clone();
                let shown = |o: &mut Open| {
                    o.terminal = Some(terminal.clone());
                    o.view = asked(login);
                };
                if !self.change(s, shown) {
                    self.close(s, &terminal);
                }
                self.ended(s, &terminal, file.as_ref())
            }
        };
        if s.new && end.step != SignInStep::Done {
            self.probe().account_rm(&s.provider, &s.account).ok();
        }
        self.change(s, |o| o.view = end);
    }

    fn close(&self, s: &Started, terminal: &str) {
        let live = lock(&self.live);
        let taken = live
            .get(&s.provider)
            .is_some_and(|o| o.turn != s.turn && o.account == s.account && !over(o.view.step));
        if !taken {
            self.shed.close(terminal).ok();
        }
    }

    fn ended(&self, s: &Started, terminal: &str, file: Option<&LoginFile>) -> View {
        let clock = crate::clock::instant();
        let wait = WaitParams {
            name: terminal.to_owned(),
            timeout: Some(LOGIN_TIMEOUT + 30.0),
            ..WaitParams::default()
        };
        let waited = self.shed.wait(&wait);
        let late = clock.elapsed().as_secs_f64() >= LOGIN_TIMEOUT - 40.0
            || waited.is_ok_and(|r| r.outcome == WaitOutcome::Timeout);
        let mut before = SignInStep::None;
        self.change(s, |o| {
            before = o.view.step;
            o.back = None;
            o.view = SignInStep::Checking.into_view();
        });
        self.close(s, terminal);
        let now = self.probe().account_status(&s.provider, &s.account);
        let only_file = |a: &Account| file.is_some_and(|f| f.only_it_changed(a));
        if now.as_ref().is_ok_and(only_file) {
            return failed(format!(
                "The Mini kept the old sign-in. Sign in to {} on the Mini itself.",
                label(&s.provider)
            ));
        }
        ending(&s.provider, before, late, &now)
    }

    /// Where provider `name`'s sign-in stands.
    pub fn view(&self, name: &str) -> Result<View, LoginError> {
        let p = self.provider(name)?;
        let provider = self.accounts_of(p.spec());
        let live = lock(&self.live);
        Ok((live.get(provider)).map_or_else(View::default, |o| o.view.clone()))
    }

    /// Cancels provider `name`'s sign-in, even one shed is still starting.
    pub fn cancel(&self, name: &str) -> Result<(), LoginError> {
        let Ok(p) = self.provider(name) else {
            return Ok(());
        };
        let provider = self.accounts_of(p.spec());
        let Some(open) = lock(&self.live).remove(provider) else {
            return Ok(());
        };
        if over(open.view.step) {
            return Ok(());
        }
        let starting = || {
            let all = self.shed.accounts(Some(provider)).ok()?;
            all.into_iter().find(|a| a.name == open.account)?.login
        };
        if let Some(terminal) = open.terminal.clone().or_else(starting) {
            self.shed.close(&terminal)?;
        }
        Ok(())
    }

    /// Reads every account's status again (the Sign-ins page opened), in the background.
    pub fn ask(self: &Arc<Self>) {
        let logins = Arc::clone(self);
        thread::spawn(move || {
            for s in logins.sheets() {
                for a in s.accounts {
                    if let Err(e) = logins.probe().account_status(&a.provider, &a.name) {
                        crate::note!("cooee: account.status {}/{}: {e}", a.provider, a.name);
                    }
                }
            }
        });
    }
}
