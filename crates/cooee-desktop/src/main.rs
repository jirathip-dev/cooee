//! `cooee-desktop`: opens the window (macOS).

use std::process::ExitCode;

#[cfg(target_os = "macos")]
fn main() -> ExitCode {
    cooee_desktop::ui::run();
    ExitCode::SUCCESS
}

#[cfg(not(target_os = "macos"))]
fn main() -> ExitCode {
    use std::io::Write as _;
    std::io::stderr()
        .write_all(b"cooee-desktop: the GPUI window runs on macOS only for now\n")
        .ok();
    ExitCode::FAILURE
}
