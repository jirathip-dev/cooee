//! cooee's trust: the secrets store, the paired devices and their file, pairing codes and P-256 passkeys.

#![forbid(unsafe_code)]

pub mod devices;
pub mod pairing;
#[cfg(test)]
#[path = "../../cooee-base/src/scratch.rs"]
mod scratch;
pub mod secrets;

#[cfg(test)]
use cooee_base::lock_of;
use cooee_base::{clock, hex, lock_file, note, random, sha256, write_private};

pub use devices::{Asking, Claim, Credential, Device, Devices, Peek, label};
