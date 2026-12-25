use cooee_proto::api::SignIn;
use cooee_proto::logins::View;
use cooee_proto::provider::AccountSignIn;
use cooee_proto::shed_proto::Window;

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

/// One provider usage window (percentage used & optional reset timestamp).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct UsageWindow {
    pub id: String,
    pub used_pct: u32,
    pub resets_at: Option<u64>,
}

impl From<Window> for UsageWindow {
    fn from(w: Window) -> Self {
        Self {
            id: w.id,
            used_pct: w.used_pct,
            resets_at: w.resets_at,
        }
    }
}

/// One provider account in Settings › Sign-ins (`GET /signins`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SignInRow {
    pub id: String,
    pub provider: String,
    pub account: String,
    pub title: String,
    pub who: Option<String>,
    pub folder: Option<String>,
    pub state: AccountState,
    pub resets_at: Option<u64>,
    pub hot: Option<String>,
    pub windows: Vec<UsageWindow>,
    pub read_at: Option<u64>,
}

impl From<SignIn> for SignInRow {
    fn from(s: SignIn) -> Self {
        let (windows, read_at) = match s.account.usage {
            Some(u) => (
                u.windows.into_iter().map(Into::into).collect(),
                Some(u.read_at),
            ),
            None => (Vec::new(), None),
        };
        Self {
            id: s.id,
            provider: s.account.provider,
            account: s.account.name,
            title: s.title,
            who: s.account.who,
            folder: s.account.folder.map(|p| p.display().to_string()),
            state: s.state.into(),
            resets_at: s.resets_at,
            hot: s.hot,
            windows,
            read_at,
        }
    }
}

/// Live state of an inline shed CLI login (`GET /logins/{provider}`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LoginScreen {
    pub state: String,
    pub screen: String,
    pub links: Vec<String>,
    pub why: Option<String>,
}

impl From<View> for LoginScreen {
    fn from(v: View) -> Self {
        Self {
            state: v.state,
            screen: v.screen,
            links: v.links,
            why: v.why,
        }
    }
}
