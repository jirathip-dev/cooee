//! Integration tests for `cooee-ffi`: lint sync, pairing, roundtrip, SSE streams, and threads.
#![allow(clippy::unwrap_used, reason = "test helpers fail the test loudly")]

mod common;
mod lints;
mod pairing;
mod panels;
mod roundtrip;
mod streams;
mod surfaces;
mod threads;
mod typed;
mod voice;
mod voice_download;
