#[cfg(target_os = "macos")]
pub(crate) mod bot;
pub mod chat;
#[cfg(target_os = "macos")]
pub(crate) mod connectors;
#[cfg(target_os = "macos")]
pub(crate) mod devices;
#[cfg(any(target_os = "macos", test))]
pub(crate) mod files;
#[cfg(target_os = "macos")]
pub(crate) mod groups;
pub mod home;
#[cfg(target_os = "macos")]
mod look;
#[cfg(any(target_os = "macos", test))]
mod memory;
#[cfg(any(target_os = "macos", test))]
pub(crate) mod notifications;
#[cfg(target_os = "macos")]
mod routines;
#[cfg(target_os = "macos")]
mod rules;
#[cfg(target_os = "macos")]
pub(crate) mod search;
#[cfg(target_os = "macos")]
pub(crate) mod settings;
#[cfg(any(target_os = "macos", test))]
pub(crate) mod signins;
#[cfg(any(target_os = "macos", test))]
mod skills;
pub mod updates;
