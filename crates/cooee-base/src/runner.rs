use std::{ffi::OsStr, process::Command};

/// A `Command` that runs `prog`; every crate's processes start from here.
pub fn command(prog: impl AsRef<OsStr>) -> Command {
    Command::new(prog)
}

/// This machine's short host name, or `this machine`.
#[must_use]
pub fn local_name() -> String {
    let host = command("hostname").arg("-s").output();
    let local = host.map_or_else(
        |_| String::new(),
        |o| String::from_utf8_lossy(&o.stdout).trim().to_owned(),
    );
    if local.is_empty() {
        "this machine".to_owned()
    } else {
        local
    }
}
