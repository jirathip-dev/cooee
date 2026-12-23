//! Typed Settings v2 models for Swift: Sign-ins, Devices, Pairing approvals, Passkeys and Connectors.

use cooee_proto::Asking;
use cooee_proto::api::{
    AccountRow, ConnectorRow, ConnectorsSheet, DeviceRow, FlowState, PasskeyRow, SignIn,
    SignInStart, ToolsRow,
};
use cooee_proto::logins::View;
use cooee_proto::pairing::Code;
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

/// One paired device (`GET /devices`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeviceInfo {
    pub id: String,
    pub label: String,
    pub created: u64,
    pub used: u64,
    pub me: bool,
    pub by: String,
}

impl From<DeviceRow> for DeviceInfo {
    fn from(d: DeviceRow) -> Self {
        Self {
            id: d.id,
            label: d.label,
            created: d.created,
            used: d.used,
            me: d.me,
            by: d.by,
        }
    }
}

/// A pending pairing request awaiting Face ID approval (`GET /pair/asks`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PairAskInfo {
    pub id: String,
    pub word: String,
    pub label: String,
    pub at: u64,
}

impl From<Asking> for PairAskInfo {
    fn from(a: Asking) -> Self {
        Self {
            id: a.id,
            word: a.word,
            label: a.label,
            at: a.at,
        }
    }
}

/// A freshly generated pairing code + link (`POST /devices/pair`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PairCodeInfo {
    pub code: String,
    pub link: String,
    pub host: String,
}

impl From<Code> for PairCodeInfo {
    fn from(c: Code) -> Self {
        Self {
            code: c.code,
            link: c.link,
            host: c.host,
        }
    }
}

/// One registered passkey (`GET /passkeys`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PasskeyInfo {
    pub id: String,
    pub label: String,
    pub created: u64,
    pub used: u64,
    pub mine: bool,
}

impl From<PasskeyRow> for PasskeyInfo {
    fn from(p: PasskeyRow) -> Self {
        Self {
            id: p.id,
            label: p.label,
            created: p.created,
            used: p.used,
            mine: p.mine,
        }
    }
}

/// A connector's read / write / never tool groups.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ConnectorToolsInfo {
    pub read: Vec<String>,
    pub write: Vec<String>,
    pub never: Vec<String>,
}

impl From<ToolsRow> for ConnectorToolsInfo {
    fn from(t: ToolsRow) -> Self {
        Self {
            read: t.read,
            write: t.write,
            never: t.never,
        }
    }
}

/// One account on a connector.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ConnectorAccountInfo {
    pub name: String,
    pub state: String,
    pub why: Option<String>,
    pub scopes: Vec<String>,
    pub since: u64,
    pub personas: Vec<String>,
}

impl From<AccountRow> for ConnectorAccountInfo {
    fn from(a: AccountRow) -> Self {
        Self {
            name: a.name,
            state: a.state,
            why: a.why,
            scopes: a.scopes,
            since: a.since,
            personas: a.personas,
        }
    }
}

/// One connector (connected server or reviewed catalogue entry).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ConnectorInfo {
    pub name: String,
    pub label: String,
    pub publisher: String,
    pub source: String,
    pub reviewed: bool,
    pub host: String,
    pub leaves: String,
    pub checked: Option<String>,
    pub auth: String,
    pub enabled: bool,
    pub accounts: Vec<ConnectorAccountInfo>,
    pub tools: ConnectorToolsInfo,
}

impl From<ConnectorRow> for ConnectorInfo {
    fn from(c: ConnectorRow) -> Self {
        Self {
            name: c.name,
            label: c.label,
            publisher: c.publisher,
            source: c.source,
            reviewed: c.reviewed,
            host: c.host,
            leaves: c.leaves,
            checked: c.checked,
            auth: c.auth,
            enabled: c.enabled,
            accounts: c.accounts.into_iter().map(Into::into).collect(),
            tools: c.tools.into(),
        }
    }
}

/// `GET /connectors`: both the connected servers and the unadded reviewed catalogue.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ConnectorsData {
    pub catalogue: Vec<ConnectorInfo>,
    pub connectors: Vec<ConnectorInfo>,
}

impl From<ConnectorsSheet> for ConnectorsData {
    fn from(s: ConnectorsSheet) -> Self {
        Self {
            catalogue: s.catalogue.into_iter().map(Into::into).collect(),
            connectors: s.connectors.into_iter().map(Into::into).collect(),
        }
    }
}

/// Answer from `POST /connectors/{id}/signin`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ConnectorSignInInfo {
    pub flow: String,
    pub help: Option<String>,
    pub open: Option<String>,
    pub until: Option<String>,
}

impl From<SignInStart> for ConnectorSignInInfo {
    fn from(s: SignInStart) -> Self {
        Self {
            flow: s.flow,
            help: s.help,
            open: s.open,
            until: s.until,
        }
    }
}

/// Answer from `GET /connectors/flows/{flow}`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ConnectorFlowInfo {
    pub state: String,
    pub connector: String,
    pub account: String,
    pub why: Option<String>,
}

impl From<FlowState> for ConnectorFlowInfo {
    fn from(f: FlowState) -> Self {
        Self {
            state: f.state,
            connector: f.connector,
            account: f.account,
            why: f.why,
        }
    }
}
