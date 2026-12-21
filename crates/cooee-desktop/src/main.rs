//! `cooee-desktop`: opens the window (macOS).

use std::io::Write as _;
use std::process::ExitCode;

fn main() -> ExitCode {
    if std::env::args()
        .skip(1)
        .any(|arg| arg == "--version" || arg == "-V")
    {
        let version = cooee_desktop::model::updater::BuildInfo::current().cli_version();
        drop(writeln!(std::io::stdout(), "{version}"));
        return ExitCode::SUCCESS;
    }
    run_platform()
}

#[cfg(target_os = "macos")]
fn run_platform() -> ExitCode {
    cooee_desktop::ui::run();
    ExitCode::SUCCESS
}

#[cfg(not(target_os = "macos"))]
fn run_platform() -> ExitCode {
    drop(
        std::io::stderr().write_all(b"cooee-desktop: the GPUI window runs on macOS only for now\n"),
    );
    ExitCode::FAILURE
}
