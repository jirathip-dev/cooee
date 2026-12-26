#[cfg(test)]
mod tests;

use std::{fs::File, io, path::Path};

use serde_json::Value;

use crate::{Place, Tool, tail::REASON, tool::said};

const CPUS: &str = "4";
const MEMORY: &str = "4G";
const KEYS: &str = "cat > /etc/ssh/cooee_keys && chmod 644 /etc/ssh/cooee_keys";

/// How the bots' computer is now; `Old` is made from an earlier cooee's image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    NoTool,
    NotMade,
    Stopped,
    Old { running: bool },
    Running,
}

/// How `place`'s computer is now, or why that cannot be told.
pub fn state(tool: &impl Tool, place: &Place) -> Result<State, String> {
    if tool.program().is_none() {
        return Ok(State::NoTool);
    }
    look(tool, place).map_err(|e| format!("cannot tell how the bots' computer is: {e}"))
}

fn look(tool: &impl Tool, place: &Place) -> Result<State, String> {
    let listed = tool.run(&["list", "--all", "--format", "json"], b"")?;
    let all: Vec<Value> = serde_json::from_str(&listed).map_err(|e| format!("its list: {e}"))?;
    let text = |v: &Value, at: &str| v.pointer(at).and_then(Value::as_str).map(str::to_owned);
    let mut found = None;
    for one in &all {
        let id = text(one, "/configuration/id").ok_or("its list has a container with no id")?;
        if id == place.name() {
            found = Some(one);
        }
    }
    let Some(found) = found else {
        return Ok(State::NotMade);
    };
    let image = text(found, "/configuration/image/reference").unwrap_or_default();
    let status = text(found, "/status").or_else(|| text(found, "/status/state"));
    let running = match status.as_deref() {
        Some("running") => true,
        Some("stopped" | "stopping") => false,
        other => return Err(format!("its status is {}", other.unwrap_or("missing"))),
    };
    Ok(if !image.ends_with(&Place::image()) {
        State::Old { running }
    } else if running {
        State::Running
    } else {
        State::Stopped
    })
}

/// Builds the computer if needed, starts it, lets cooee in, and turns it on for the keeper; `say` hears each slow step.
pub fn up(tool: &impl Tool, place: &Place, say: &mut dyn FnMut(&str)) -> Result<(), String> {
    raise(tool, place, &|| true, say)?;
    place.want(true).map_err(|e| e.to_string())
}

pub(crate) fn restore(
    tool: &impl Tool,
    place: &Place,
    say: &mut dyn FnMut(&str),
) -> Result<bool, String> {
    if place.wanted() {
        let raised = raise(tool, place, &|| place.wanted(), say);
        if place.wanted() {
            return raised.map(|()| true);
        }
    }
    stop(tool, place).map(|()| false)
}

fn raise(
    tool: &impl Tool,
    place: &Place,
    wanted: &dyn Fn() -> bool,
    say: &mut dyn FnMut(&str),
) -> Result<(), String> {
    let program = tool.program().ok_or(
        "the bots' computer needs Apple's container tool: install it with `brew install container`",
    )?;
    if tool.run(&["system", "status"], b"").is_err() {
        say("starting the container service");
        tool.run(&["system", "start", "--enable-kernel-install"], b"")?;
    }
    place.open().map_err(|e| e.to_string())?;
    let _alone = alone(place, say).map_err(|e| e.to_string())?;
    let is = state(tool, place)?;
    if !matches!(is, State::Running | State::Stopped) {
        prepare(tool, place, say)?;
    }
    if !wanted() {
        return Ok(());
    }
    match is {
        State::Running => {}
        State::Stopped => drop(tool.run(&["start", place.name()], b"")?),
        State::NoTool | State::NotMade => create(tool, place)?,
        State::Old { .. } => {
            say("replacing the computer with this version's; its files stay");
            tool.run(&["delete", "--force", place.name()], b"")?;
            create(tool, place)?;
        }
    }
    let_in(tool, place, &program)
}

fn alone(place: &Place, say: &mut dyn FnMut(&str)) -> io::Result<File> {
    let lock = place.making()?;
    if lock.try_lock().is_err() {
        say("waiting: the Cooee server is already setting it up");
        lock.lock()?;
    }
    Ok(lock)
}

/// Turns the computer off and stops it, or says why it may still run; its files stay.
pub fn down(tool: &impl Tool, place: &Place) -> Result<(), String> {
    place.want(false).map_err(|e| e.to_string())?;
    if tool.program().is_none() {
        return Err(
            "cannot stop the bots' computer: Apple's container tool is not installed".into(),
        );
    }
    stop(tool, place)
}

fn stop(tool: &impl Tool, place: &Place) -> Result<(), String> {
    match state(tool, place)? {
        State::Running | State::Old { running: true } => {
            tool.run(&["stop", place.name()], b"").map(drop)
        }
        _ => Ok(()),
    }
}

fn prepare(tool: &impl Tool, place: &Place, say: &mut dyn FnMut(&str)) -> Result<(), String> {
    let (image, home) = (Place::image(), place.home());
    if tool.run(&["image", "inspect", &image], b"").is_err() {
        say("building the computer; the first time takes a few minutes");
        let from = place.write_image().map_err(|e| e.to_string())?;
        let file = from.join("Containerfile");
        let (from, file) = (from.to_string_lossy(), file.to_string_lossy());
        tool.run(&["build", "-t", &image, "-f", &file, &from], b"")?;
    }
    if tool.run(&["volume", "inspect", &home], b"").is_err() {
        tool.run(&["volume", "create", &home], b"")?;
    }
    Ok(())
}

fn create(tool: &impl Tool, place: &Place) -> Result<(), String> {
    let image = Place::image();
    let volume = format!("{}:/home", place.home());
    let args = [
        "run",
        "--detach",
        "--init",
        "--name",
        place.name(),
        "--network",
        "none",
        "--cpus",
        CPUS,
        "--memory",
        MEMORY,
        "--volume",
        &volume,
        &image,
    ];
    tool.run(&args, b"").map(drop)
}

fn let_in(tool: &impl Tool, place: &Place, program: &Path) -> Result<(), String> {
    let key = place.key();
    if !key.exists() {
        let at = key.to_string_lossy();
        let args = [
            "-q",
            "-t",
            "ed25519",
            "-N",
            "",
            "-C",
            place.name(),
            "-f",
            &at,
        ];
        said(Path::new("/usr/bin/ssh-keygen"), &args, b"", REASON)?;
    }
    let public = std::fs::read(key.with_extension("pub")).map_err(|e| e.to_string())?;
    let inside = ["exec", "-i", "-u", "root", place.name(), "sh", "-c", KEYS];
    tool.run(&inside, &public)?;
    let read = [
        "exec",
        place.name(),
        "cat",
        "/etc/ssh/ssh_host_ed25519_key.pub",
    ];
    let host = tool.run(&read, b"")?;
    place
        .write_ssh(program, host.trim())
        .map_err(|e| e.to_string())
}
