mod choice;
mod words;

pub use choice::{BotAccount, BotConnector, BotTool, PickChange, bot_connectors, picked};
pub use words::{
    ConnectorLine, connector_account_label, connector_from, connector_line, connector_sign_out_says,
};

use cooee_proto::api::{
    AccountRow, ConnectorRow, ConnectorsSheet, FlowState, SignInStart, ToolsRow,
};
use cooee_proto::mcp::Pick;

/// One attached connector + account pair on a persona.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ConnectorPick {
    pub server: String,
    pub account: Option<String>,
    /// The tools it may use; none: every tool, or the limit the server already holds for it.
    #[uniffi(default = None)]
    pub tools: Option<Vec<String>>,
}

impl From<Pick> for ConnectorPick {
    fn from(p: Pick) -> Self {
        Self {
            server: p.server,
            account: p.account,
            tools: p.tools,
        }
    }
}

impl From<ConnectorPick> for Pick {
    fn from(p: ConnectorPick) -> Self {
        Self {
            server: p.server,
            account: p.account,
            tools: p.tools,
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

/// `GET /connectors`: the connected servers, and the reviewed ones not added yet.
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
#[derive(Clone, PartialEq, Eq, uniffi::Record)]
pub struct ConnectorSignInInfo {
    pub flow: String,
    pub help: Option<String>,
    pub open: Option<String>,
    pub until: Option<String>,
}

impl std::fmt::Debug for ConnectorSignInInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectorSignInInfo")
            .field("flow", &self.flow)
            .finish_non_exhaustive()
    }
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
