//! Settings › Folders (`GET /api/v1/folders`).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Settings › Folders' view of one folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listing {
    /// The folder shown, resolved.
    pub path: PathBuf,
    /// The home folder, resolved: browsing stops there.
    pub home: PathBuf,
    /// The names of the folders inside it.
    pub dirs: Vec<String>,
    /// The roots.
    pub roots: Vec<PathBuf>,
    /// The folders inside each root, one level, by root then name: the picker's first page.
    pub folders: Vec<PathBuf>,
}

/// `GET /folders`' query: the folder to list (none: home) and whether to show hidden ones (any value).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Browse {
    /// The folder.
    #[serde(default)]
    pub path: Option<PathBuf>,
    /// Show hidden folders when present.
    #[serde(default)]
    pub hidden: Option<String>,
}

/// `POST /roots`: adds root `path`, or removes it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Root {
    /// The folder.
    pub path: PathBuf,
    /// Remove it instead.
    #[serde(default)]
    pub remove: bool,
}

/// `POST /folders/new`: a folder `name` in `parent`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewFolder {
    /// The folder it goes in.
    pub parent: PathBuf,
    /// Its name.
    pub name: String,
}
