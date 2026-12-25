use cooee_proto::Asking;
use cooee_proto::api::{DeviceRow, PasskeyRow};
use cooee_proto::pairing::Code;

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
