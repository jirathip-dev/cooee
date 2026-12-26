use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `GET /connectors`: the reviewed catalogue's entries not added yet, and each registry server.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorsSheet {
    /// The catalogue's entries whose name no registry server has.
    pub catalogue: Vec<ConnectorRow>,
    /// The registry's servers.
    pub connectors: Vec<ConnectorRow>,
}

/// One connector: a catalogue entry or a registry server.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorRow {
    /// Its name.
    pub name: String,
    /// Its label.
    pub label: String,
    /// Who publishes it (empty: not a catalogue entry).
    pub publisher: String,
    /// `catalogue`, `typed` or `command`.
    pub source: String,
    /// Whether it is a reviewed catalogue entry.
    pub reviewed: bool,
    /// The host it reaches (empty: a command).
    pub host: String,
    /// One reviewed sentence: what goes to the publisher.
    pub leaves: String,
    /// When its entry was reviewed.
    pub checked: Option<String>,
    /// How it signs in: `none`, `token` or `oauth`.
    pub auth: String,
    /// Whether it is on.
    pub enabled: bool,
    /// Its signed-in accounts.
    pub accounts: Vec<AccountRow>,
    /// Its tools.
    pub tools: ToolsRow,
}

/// A connector's tools: those that run, those that ask first, those never offered.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolsRow {
    /// They run.
    pub read: Vec<String>,
    /// They ask first.
    pub write: Vec<String>,
    /// They are not offered.
    pub never: Vec<String>,
}

/// One account of a connector.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountRow {
    /// Its name.
    pub name: String,
    /// `signed_in` or `needs_sign_in`.
    pub state: String,
    /// Why it needs a sign-in.
    pub why: Option<String>,
    /// The scopes it was granted.
    pub scopes: Vec<String>,
    /// When it signed in (Unix ms).
    pub since: u64,
    /// The personas that use it, by name.
    pub personas: Vec<String>,
}

/// A sign-in started: its flow's id, and a token flow's help or the URL an OAuth one opens.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignInStart {
    /// The flow's id: poll `GET /connectors/flows/{flow}`.
    pub flow: String,
    /// A token flow's help: where to make the token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
    /// The URL an OAuth flow opens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open: Option<String>,
    /// What an OAuth flow comes back to (`cooee`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<String>,
}

impl fmt::Debug for SignInStart {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SignInStart")
            .field("flow", &self.flow)
            .finish_non_exhaustive()
    }
}

/// A sign-in's state: `waiting`, `signed_in` or `failed` (and why).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlowState {
    /// `waiting`, `signed_in` or `failed`.
    pub state: String,
    /// The connector.
    pub connector: String,
    /// The account.
    pub account: String,
    /// Why it failed.
    pub why: Option<String>,
}

/// `POST /connectors`: adds catalogue entry `catalogue`, or a custom MCP server at `url`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorAdd {
    /// A reviewed catalogue entry's name.
    #[serde(default)]
    pub catalogue: String,
    /// A custom MCP server URL (`https://…`, or `http://` on localhost).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Optional name for a custom URL server (derived from its host when omitted).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// What adding a connector made.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorAdded {
    /// Its name.
    pub name: String,
    /// Whether it is reviewed (true for catalogue entries, false for custom URLs).
    pub reviewed: bool,
}

/// `POST /connectors/{id}/signin`: signs `account` in, from the app at `origin`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorSignIn {
    /// The account's name.
    pub account: String,
    /// The app's origin.
    pub origin: String,
}

/// `POST /connectors/{id}/token`: the token pasted into token flow `flow`.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenPaste {
    /// The flow.
    pub flow: String,
    /// The token.
    pub value: String,
}

impl fmt::Debug for TokenPaste {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TokenPaste")
            .field("flow", &self.flow)
            .finish_non_exhaustive()
    }
}

/// `POST /connectors/{id}/client`: the owner's own OAuth client.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnerClient {
    /// The client id.
    pub id: String,
    /// Its secret, if it has one.
    pub secret: Option<String>,
}

impl fmt::Debug for OwnerClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OwnerClient")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

/// `POST /mcp/agent/rpc`: a thread's JSON-RPC message for a remote server it was granted (free-form JSON-RPC).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Piped {
    /// The thread.
    pub thread: String,
    /// The server.
    pub server: String,
    /// The JSON-RPC message.
    pub message: Value,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_sign_in_carries_is_not_in_its_debug_text() {
        let start = SignInStart {
            flow: "f1".to_owned(),
            open: Some("https://auth.example/?state=s3cret".to_owned()),
            ..SignInStart::default()
        };
        let paste = TokenPaste {
            flow: "f1".to_owned(),
            value: "s3cret".to_owned(),
        };
        let client = OwnerClient {
            id: "app-1".to_owned(),
            secret: Some("s3cret".to_owned()),
        };
        let said = format!("{start:?} {paste:?} {client:?}");
        assert!(said.contains("app-1") && !said.contains("s3cret"), "{said}");
    }
}
