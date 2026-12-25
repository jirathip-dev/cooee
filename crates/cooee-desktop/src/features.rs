#[cfg(target_os = "macos")]
mod bot;
pub mod chat;
#[cfg(target_os = "macos")]
pub(crate) mod devices;
#[cfg(any(target_os = "macos", test))]
pub(crate) mod files;
pub mod home;
#[cfg(target_os = "macos")]
pub(crate) mod search;
#[cfg(target_os = "macos")]
pub(crate) mod settings;
pub mod updates;
