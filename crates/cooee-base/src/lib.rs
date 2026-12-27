#![forbid(unsafe_code)]

mod authority;
mod bytes;
pub mod clock;
pub mod disk;
pub mod gitignore;
pub mod group;
pub mod out;
mod redact;
mod retired;
pub mod runner;
#[cfg(test)]
mod scratch;
mod toml_text;

pub use authority::{LOOPBACK, host_of};
pub use bytes::{
    SYNCS, create_private, hex, lock_file, lock_of, locked, locked_inside, random, sha256,
    sync_dir, sync_file, try_locked_inside, write_inside, write_private,
};
pub use redact::redact;
pub use retired::{note_once, note_retired};
pub use toml_text::toml_text;
