use std::path::PathBuf;

#[cfg(target_os = "macos")]
mod guard;
#[cfg(target_os = "macos")]
pub mod mac;
#[cfg(target_os = "macos")]
mod viewer;

#[cfg(target_os = "macos")]
pub use viewer::Viewer;

/// What the viewer shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    Page(String),
    File {
        path: PathBuf,
        folder: PathBuf,
        scripts: bool,
    },
}
