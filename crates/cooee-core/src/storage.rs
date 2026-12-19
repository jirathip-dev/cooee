use serde::{Deserialize, Serialize};

/// What one retention pass did (#364, #1337).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Retained {
    /// Items moved to the archive or trimmed.
    pub items: usize,
    /// Archive months deleted by `archive_max_days` or `archive_max_mb`.
    pub archives: usize,
    /// Uploaded files deleted: their thread is gone, or they are the oldest over `files_max_mb`.
    pub files: usize,
}

/// What the data folder holds (#1337): `cooee.db`, the archive and the uploaded files.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Storage {
    /// `cooee.db` and its write-ahead log, in bytes.
    pub hot_db_bytes: u64,
    /// The items still in `cooee.db`.
    pub hot_items: u64,
    /// The stored threads.
    pub threads: usize,
    /// `<data>/archive/`, in bytes.
    pub archive_bytes: u64,
    /// The archive's month files.
    pub archives: usize,
    /// `<data>/files/`, in bytes.
    pub files_bytes: u64,
    /// The uploaded files.
    pub files: usize,
}
