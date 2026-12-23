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
