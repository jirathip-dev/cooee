//! cooee's `UniFFI` bridge to Swift (the Ardia boundary): the thin `SwiftUI` app reads typed state from here and never
//! re-implements the client, the stream or the birds.
//!
//! - [`models`]: the typed records and enums Swift sees (server, pairing, a thread's [`StreamEvent`]s), each made
//!   from `cooee-core`'s own wire types.
//! - [`client::CooeeClient`]: one paired server: health and status, the pairing calls, and the token they set.
//! - [`pair_link`]: what the owner typed or scanned to pair, split into the server and its code.
//! - [`stream`]: a thread's SSE events and the home stream, reconnecting with `Last-Event-ID` as the legacy
//!   `Client.events` did, delivered to a Swift [`stream::EventListener`].
//! - [`sse`]: the SSE line parser (port of the legacy `SSEParser`/`SSELines`).
//! - [`birds`]: `cooee-birds` drawing on the app's `CAMetalLayer`, or offscreen to pixels.

uniffi::setup_scaffolding!();

pub mod birds;
pub mod client;
pub mod error;
pub mod models;
pub mod pair_link;
pub mod sse;
pub mod stream;
pub mod voice;

mod runtime;

pub use error::FfiError;
pub use models::StreamEvent;

/// This bridge's version, so the app can tell its Rust library and its Swift bindings came from one build.
#[uniffi::export]
#[must_use]
pub fn ffi_version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}
