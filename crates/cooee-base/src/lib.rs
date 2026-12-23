//! cooee's small OS helpers, what every runtime crate stands on: private atomic writes, hashes and random bytes, the
//! clock, the one stdout and stderr writer, child programs and their groups, and TOML edited in place.

#![forbid(unsafe_code)]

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

pub use bytes::{
    SYNCS, hex, lock_file, lock_of, random, sha256, sync_dir, sync_file, write_private,
};
pub use redact::{links, redact};
pub use retired::note_retired;
pub use toml_text::toml_text;
