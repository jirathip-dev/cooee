#[cfg(test)]
mod tests;

use std::{fs, io, path::Path, process::Stdio, sync::Arc, thread, time::Duration};

use tokio::{
    net::UnixListener,
    process::Command,
    sync::{Semaphore, oneshot},
    time::sleep,
};

use crate::{
    Container, Place, door,
    make::restore,
    tail::{REASON, Tail, one_line},
    web,
};

const LOOK: Duration = Duration::from_secs(10);
const AGAIN: Duration = Duration::from_secs(3);

#[derive(Debug, PartialEq, Eq)]
enum Held {
    Stopped,
    TurnedOff,
}

struct Rooms {
    web: Arc<Semaphore>,
    door: door::Room,
}

/// Holds the computer's way to the web and to cooee's tools (`open`) while the owner has it on, starts it again when it stopped, and stops it when turned off.
pub async fn keep(place: Place, open: door::Open, say: fn(&str)) {
    let rooms = Rooms {
        web: web::room(),
        door: door::room(),
    };
    let mut stopped = true;
    loop {
        if place.wanted() || !stopped {
            let held = hold(&place, &rooms, &open, say).await;
            stopped = held == Ok(Held::Stopped);
            if let Err(e) = held {
                say(&format!("the bots' computer: {e}"));
                sleep(LOOK).await;
            }
            sleep(AGAIN).await;
        } else {
            sleep(LOOK).await;
        }
    }
}

async fn hold(
    place: &Place,
    rooms: &Rooms,
    open: &door::Open,
    say: fn(&str),
) -> Result<Held, String> {
    let of = place.clone();
    let restored = aside(move || {
        restore(&Container, &of, &mut |step| {
            say(&format!("the bots' computer: {step}"));
        })
    });
    if !restored.await?? {
        return Ok(Held::Stopped);
    }
    let web = listen(&place.web()).map_err(|e| e.to_string())?;
    let door = listen(&place.door()).map_err(|e| e.to_string())?;
    tokio::select! {
        done = tunnel(place) => done.map(|()| Held::TurnedOff),
        end = web::serve(web, &rooms.web) => Err(ended("web filter", end)),
        end = door::serve(door, &rooms.door, open) => Err(ended("way to cooee's tools", end)),
    }
}

fn ended(what: &str, end: io::Result<()>) -> String {
    let why = end.err().map_or_else(String::new, |e| format!(": {e}"));
    format!("its {what} ended{why}")
}

async fn aside<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    let (done, end) = oneshot::channel();
    let named = thread::Builder::new().name("computer".to_owned());
    let started = named.spawn(move || drop(done.send(work())));
    started.map_err(|e| e.to_string())?;
    end.await.map_err(|e| e.to_string())
}

fn listen(at: &Path) -> io::Result<UnixListener> {
    match fs::remove_file(at) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    UnixListener::bind(at)
}

async fn tunnel(place: &Place) -> Result<(), String> {
    let mut ssh = Command::new("/usr/bin/ssh");
    ssh.arg("-F").arg(place.ssh_config());
    for option in [
        "ExitOnForwardFailure=yes",
        "ServerAliveInterval=15",
        "BatchMode=yes",
    ] {
        ssh.args(["-o", option]);
    }
    for (port, at) in [(3128, place.web()), (3129, place.door())] {
        let from = format!("127.0.0.1:{port}:{}", at.display());
        ssh.args(["-R", &from]);
    }
    ssh.args(["-T", place.name(), "cooee-ready"]);
    held(ssh, LOOK, || place.wanted()).await
}

async fn held(mut ssh: Command, look: Duration, wanted: impl Fn() -> bool) -> Result<(), String> {
    ssh.stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let mut child = ssh.spawn().map_err(|e| e.to_string())?;
    let _ends_with_cooee = child.stdin.take();
    let errors = child
        .stderr
        .take()
        .ok_or("its web link has no error stream")?;
    let ended = async { tokio::try_join!(Tail::new(REASON).drain(errors), child.wait()) };
    tokio::pin!(ended);
    loop {
        tokio::select! {
            end = &mut ended => {
                let (why, _) = end.map_err(|e| e.to_string())?;
                let why = one_line(&String::from_utf8_lossy(&why));
                return Err(format!("its web link ended: {why}"));
            }
            () = sleep(look) => if !wanted() { return Ok(()); },
        }
    }
}
