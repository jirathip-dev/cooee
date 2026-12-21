//! cooee's GPUI desktop client (#10): the Grokbot sessions sidebar beside the streaming chat, typed `ChatCard`s,
//! Composer v2 and the live `wgpu` birds, all in Rust.
//!
//! Nothing here re-implements the client: the HTTP calls, the SSE streams and their reconnects are `cooee-ffi`'s
//! [`CooeeClient`](cooee_ffi::client::CooeeClient) (the one the Swift apps use), every value is `cooee-core`'s own
//! type, and every bird pixel comes from `cooee-birds`.
//!
//! - [`model`]: what the window shows, as plain values made from core's types (tested without a window).
//! - `ui` (macOS): the GPUI window drawing them.

pub mod model;
#[cfg(target_os = "macos")]
pub mod ui;
