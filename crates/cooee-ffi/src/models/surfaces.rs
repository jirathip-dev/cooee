use cooee_proto::ApnsEnv;
use cooee_proto::activity::{Glanced, Overview, Pending};
use cooee_proto::api::{Alert, AlertAnswer, AlertAsk, Here};
use cooee_proto::shed_proto::ApprovalOption;

/// A notification's button: the card's option, and whether the server wants the owner's passkey with it.
#[uniffi::remote(Record)]
pub struct AlertAnswer {
    pub option: String,
    pub face_id: bool,
}

/// The card an [`Alert`] may be answered with, once: a lasting yes is only in the app.
#[uniffi::remote(Record)]
pub struct AlertAsk {
    pub thread: String,
    pub item: u64,
    pub allow: AlertAnswer,
    pub deny: AlertAnswer,
}

/// One notification for a Mac, off [`crate::client::CooeeClient::alerts`].
#[uniffi::remote(Record)]
pub struct Alert {
    pub tag: String,
    pub thread: String,
    pub title: String,
    pub body: String,
    pub waits: bool,
    pub ask: Option<AlertAsk>,
}

/// What a Mac in use says: whether it shows alerts, the chat in front, and how many milliseconds ago the owner touched it.
#[uniffi::remote(Record)]
pub struct Here {
    pub alerts: bool,
    pub chat: Option<String>,
    pub idle: u64,
}

/// Which APNs gateway issued a device or Live Activity token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ApnsEnvironment {
    Sandbox,
    Production,
}

impl From<ApnsEnvironment> for ApnsEnv {
    fn from(value: ApnsEnvironment) -> Self {
        match value {
            ApnsEnvironment::Sandbox => Self::Sandbox,
            ApnsEnvironment::Production => Self::Production,
        }
    }
}

/// One option offered by a pending approval card in the notch island or glance snapshot.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct GlanceOption {
    pub id: String,
    pub name: String,
    pub kind: String,
}

impl From<ApprovalOption> for GlanceOption {
    fn from(o: ApprovalOption) -> Self {
        Self {
            id: o.id,
            name: o.name,
            kind: o.kind,
        }
    }
}

/// An open approval card bound to its `item` id so stale clicks never land on a later card.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct GlancePending {
    pub item: u64,
    pub tool: String,
    pub options: Vec<GlanceOption>,
}

impl From<Pending> for GlancePending {
    fn from(p: Pending) -> Self {
        Self {
            item: p.item,
            tool: p.tool,
            options: p.options.into_iter().map(Into::into).collect(),
        }
    }
}

/// One row of `GET /glance` or `POST /island`: a thread that needs you or is running.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct GlanceItem {
    pub thread: String,
    pub title: String,
    pub persona: String,
    pub name: String,
    pub line: String,
    pub since: u64,
    pub request: Option<GlancePending>,
    pub tools: Option<u32>,
}

impl From<Glanced> for GlanceItem {
    fn from(g: Glanced) -> Self {
        Self {
            thread: g.thread,
            title: g.title,
            persona: g.persona,
            name: g.name,
            line: g.line,
            since: g.since,
            request: g.request.map(Into::into),
            tools: g.tools.map(|n| u32::try_from(n).unwrap_or(u32::MAX)),
        }
    }
}

/// What the widgets and Mac notch island show (`GET /glance`, `POST/DELETE /island`).
#[derive(Debug, Clone, Default, PartialEq, Eq, uniffi::Record)]
pub struct GlanceOverview {
    pub at: u64,
    pub asks: Vec<GlanceItem>,
    pub blocked: Vec<GlanceItem>,
    pub running: Vec<GlanceItem>,
}

impl From<Overview> for GlanceOverview {
    fn from(o: Overview) -> Self {
        Self {
            at: o.at,
            asks: o.asks.into_iter().map(Into::into).collect(),
            blocked: o.blocked.into_iter().map(Into::into).collect(),
            running: o.running.into_iter().map(Into::into).collect(),
        }
    }
}
