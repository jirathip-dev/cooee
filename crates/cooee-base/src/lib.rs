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
    SYNCS, hex, lock_file, lock_of, random, sha256, sync_dir, sync_file, write_private,
};
pub use redact::{links, redact};
pub use retired::note_retired;
pub use toml_text::toml_text;
