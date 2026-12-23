use serde::Deserialize;

/// `[history]`: thread retention (#364): which items stay in full in `cooee.db` and which move to `<data>/archive/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct History {
    /// An ended thread quiet for this many days moves to its month's archive, and an open thread's items this old do too (default 30).
    pub hot_days: u64,
    /// A tool item this many days old is trimmed when over `trim_over_kb` (default 7).
    pub trim_after_days: u64,
    /// A tool item's text over this many KB keeps its head and tail; the archive keeps it whole (default 4).
    pub trim_over_kb: u64,
    /// A month's archive wholly older than this many days is deleted (default: kept).
    pub archive_max_days: Option<u64>,
    /// The archive's oldest months are deleted while it is over this many MB (default: no cap).
    pub archive_max_mb: Option<u64>,
    /// The oldest uploaded files are deleted while they are over this many MB (default: no cap).
    pub files_max_mb: Option<u64>,
}

impl Default for History {
    fn default() -> Self {
        Self {
            hot_days: 30,
            trim_after_days: 7,
            trim_over_kb: 4,
            archive_max_days: None,
            archive_max_mb: None,
            files_max_mb: None,
        }
    }
}

/// The `[history]` of config text `toml`.
#[cfg(test)]
pub(crate) fn keys(toml: &str) -> Result<History, toml::de::Error> {
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct Config {
        history: History,
    }
    toml::from_str(toml).map(|c: Config| c.history)
}
