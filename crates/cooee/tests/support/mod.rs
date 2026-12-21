#![allow(dead_code, reason = "each test file uses part of the support")]

mod acp;
mod cooee;
mod events;
mod passkey;
mod scratch;
mod server;
mod shed;
mod slots;

#[allow(unused_imports, reason = "a test file may use none of an area's items")]
pub use {acp::*, cooee::*, events::*, passkey::*, scratch::*, server::*, shed::*, slots::*};
