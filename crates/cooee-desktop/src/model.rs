//! What the window shows, as plain values made from `cooee-core`'s types: no GPUI here, so every rule is tested.

pub mod chat;
pub mod composer;
#[cfg(any(target_os = "macos", test))]
pub mod guard;
pub mod lane;
pub mod markdown;
pub mod server;
pub mod sidebar;
pub mod theme;
pub mod updater;
