use cooee_proto::api::SignIn;
use cooee_proto::logins::{SignInStep, View, about, label, says, sign_out_says};
use cooee_proto::provider::AccountSignIn;

/// A provider account's sign-in state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AccountState {
    SignedOut,
    Ready,
    Limited,
    Drifted,
}

impl From<AccountSignIn> for AccountState {
    fn from(s: AccountSignIn) -> Self {
        match s {
            AccountSignIn::SignedOut => Self::SignedOut,
            AccountSignIn::Ready => Self::Ready,
            AccountSignIn::Limited => Self::Limited,
            AccountSignIn::Drifted => Self::Drifted,
        }
    }
}

/// One provider account in Settings › Sign-ins (`GET /signins`), in the words both apps show.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SignInRow {
    pub id: String,
    pub provider: String,
    pub account: String,
    /// What the owner calls the provider: `ChatGPT`.
    pub name: String,
    /// `Signed in · work account · 15% of this week used`.
    pub about: String,
    pub state: AccountState,
    /// Whether a bot can't work until the owner signs in to it.
    pub needs_sign_in: bool,
    pub can_sign_out: bool,
    /// What the question before a sign-out says: the bots that use the account.
    pub sign_out_says: String,
}

impl From<SignIn> for SignInRow {
    fn from(s: SignIn) -> Self {
        let (provider, account) = (s.account.provider.clone(), s.account.name.clone());
        let out = matches!(s.state, AccountSignIn::SignedOut | AccountSignIn::Drifted);
        Self {
            id: s.id,
            name: label(&provider),
            about: about(&s.account, s.state),
            state: s.state.into(),
            needs_sign_in: out && !s.bots.is_empty(),
            can_sign_out: s.can_sign_out,
            sign_out_says: sign_out_says(&provider, &account, &s.bots),
            provider,
            account,
        }
    }
}

/// Where a sign-in stands, and so what its card shows.
#[uniffi::remote(Enum)]
pub enum SignInStep {
    None,
    Starting,
    EnterCode,
    PasteCode,
    PasteAddress,
    Checking,
    Unclear,
    Done,
    Failed,
}

/// The card of an open sign-in (`GET /logins/{provider}`).
#[derive(Clone, PartialEq, Eq, uniffi::Record)]
pub struct LoginScreen {
    pub step: SignInStep,
    /// `Sign in to ChatGPT`.
    pub title: String,
    /// What the owner does now.
    pub says: String,
    pub link: Option<String>,
    pub code: Option<String>,
    /// Why it failed, or why the last code was refused.
    pub why: Option<String>,
}

impl LoginScreen {
    /// The card of `provider`'s sign-in `view`.
    #[must_use]
    pub fn new(provider: &str, view: View) -> Self {
        Self {
            step: view.step,
            title: format!("Sign in to {}", label(provider)),
            says: says(provider, view.step),
            link: view.link,
            code: view.code,
            why: view.why,
        }
    }
}

impl std::fmt::Debug for LoginScreen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoginScreen")
            .field("step", &self.step)
            .field("why", &self.why)
            .finish_non_exhaustive()
    }
}

/// The card of a sign-in the owner has just asked for, before the server answers.
#[uniffi::export]
#[must_use]
pub fn login_opening(provider: &str) -> LoginScreen {
    LoginScreen::new(provider, SignInStep::Starting.into_view())
}
