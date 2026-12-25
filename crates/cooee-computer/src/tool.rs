use std::{
    io::{Error, Result as IoResult, Write as _},
    path::{Path, PathBuf},
    process::{Output, Stdio},
    thread,
};

use cooee_base::runner::command;

use crate::tail::{REASON, Tail};

const PROGRAMS: [&str; 2] = ["/opt/homebrew/bin/container", "/usr/local/bin/container"];
const ANSWER: usize = 4 * 1024 * 1024;

/// Runs Apple's `container` tool: its full path if it is installed, and what a call printed or why it failed.
pub trait Tool {
    fn program(&self) -> Option<PathBuf>;

    fn run(&self, args: &[&str], input: &[u8]) -> Result<String, String>;
}

/// The tool installed on this Mac.
pub struct Container;

impl Tool for Container {
    fn program(&self) -> Option<PathBuf> {
        PROGRAMS
            .iter()
            .map(PathBuf::from)
            .find(|p| p.is_file() && cfg!(target_os = "macos"))
    }

    fn run(&self, args: &[&str], input: &[u8]) -> Result<String, String> {
        let program = self
            .program()
            .ok_or("the container tool is not installed")?;
        said(&program, args, input, ANSWER)
    }
}

pub(crate) fn said(
    program: &Path,
    args: &[&str],
    input: &[u8],
    most: usize,
) -> Result<String, String> {
    let out =
        output(program, args, input, most).map_err(|e| format!("{}: {e}", program.display()))?;
    let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_owned();
    if out.status.success() {
        return Ok(text(&out.stdout));
    }
    let (err, first) = (text(&out.stderr), args.first().copied().unwrap_or_default());
    let last = err.lines().rev().take(8).collect::<Vec<_>>();
    let last: Vec<&str> = last.into_iter().rev().collect();
    Err(format!("{first} failed: {}", last.join("\n")))
}

fn output(program: &Path, args: &[&str], input: &[u8], most: usize) -> IoResult<Output> {
    let mut child = command(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut to) = child.stdin.take() {
        to.write_all(input).ok();
    }
    let (out, err) = (child.stdout.take(), child.stderr.take());
    let (out, err) = out.zip(err).ok_or_else(|| Error::other("no output"))?;
    let held = thread::scope(|s| {
        let err = s.spawn(|| Tail::new(REASON).drain_blocking(err));
        let out = Tail::new(most).drain_blocking(out);
        let err = err.join().map_err(|_| Error::other("its errors were lost"));
        Ok::<_, Error>((out?, err??))
    });
    let status = child.wait()?;
    let (stdout, stderr) = held?;
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}
