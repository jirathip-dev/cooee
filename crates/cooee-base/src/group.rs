use std::process::{Child, Stdio};

/// Sends `sig` (`-TERM`, `-KILL`) to the process group `child` leads; whether it did.
pub fn signal(child: &mut Child, sig: &str) -> bool {
    let pid = child.id().to_string();
    if child.id() <= 1 || !matches!(child.try_wait(), Ok(None)) || !leads_group(&pid) {
        return false;
    }
    crate::runner::command("kill")
        .args([sig, "--", &format!("-{pid}")])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn leads_group(pid: &str) -> bool {
    crate::runner::command("ps")
        .args(["-o", "pgid=", "-p", pid])
        .stderr(Stdio::null())
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == pid)
}
