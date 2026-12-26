use std::{env, io, path::PathBuf, process::Command, sync::Arc, thread, time::Duration};

use cooee_core::{
    Shed,
    computer::{Ask, Open, Place, keep, ready},
    mcp::{COOEE, VAR},
    note,
    runner::command,
};
use rustix::process::{Resource, getrlimit, setrlimit};

const LOOK: Duration = Duration::from_secs(10);
const FILES: u64 = 4096;

pub(crate) fn hold(place: Place, shed: Shed, url: String) {
    if let Err(e) = more_files() {
        note!("cooee: keeping its limit of open files: {e}");
    }
    let of = place.clone();
    let named = thread::Builder::new().name("computer-link".to_owned());
    if let Err(e) = named.spawn(move || follow(&of, &shed)) {
        note!("cooee: the bots' computer: {e}");
    }
    let exe = env::current_exe().unwrap_or_else(|_| PathBuf::from("cooee"));
    let open: Open = Arc::new(move |ask| tools(&exe, &url, ask));
    tokio::spawn(keep(place, open, |line| note!("cooee: {line}")));
}

fn more_files() -> io::Result<()> {
    let mut limit = getrlimit(Resource::Nofile);
    let most = limit.maximum.map_or(FILES, |most| most.min(FILES));
    if limit.current.is_none_or(|now| now >= most) {
        return Ok(());
    }
    limit.current = Some(most);
    Ok(setrlimit(Resource::Nofile, limit)?)
}

fn tools(exe: &PathBuf, url: &str, ask: &Ask) -> Command {
    let mut run = command(exe);
    if ask.server == COOEE {
        run.args(["mcp", "serve", "--away", "--thread", &ask.chat]);
    } else {
        run.args(["mcp", "proxy", &ask.server, "--thread", &ask.chat]);
    }
    run.env(VAR, format!("{url} {}", ask.token));
    run
}

fn follow(place: &Place, shed: &Shed) {
    let (mut last, mut up) = (None, false);
    loop {
        let made = place.ssh_config().is_file();
        up = made && place.wanted() && (up || ready(place));
        let done = if up {
            shed.link(place.name(), &place.ssh_config())
        } else if made && !place.wanted() {
            shed.unlink(place.name())
        } else {
            Ok(())
        };
        let why = done.err().map(|e| e.to_string());
        if why != last {
            if let Some(why) = &why {
                note!("cooee: the bots' computer: shed cannot link to it: {why}");
            }
            last = why;
        }
        cooee_core::clock::sleep(LOOK);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(server: &str) -> Vec<String> {
        let ask = Ask {
            server: server.to_owned(),
            chat: "t1f".to_owned(),
            token: "ab12".to_owned(),
        };
        let run = tools(
            &PathBuf::from("/x/cooee"),
            "http://127.0.0.1:1/api/v1",
            &ask,
        );
        let var = run.get_envs().find(|(k, _)| *k == VAR);
        let var = var.unwrap().1.unwrap().to_string_lossy().into_owned();
        let args = run.get_args().map(|a| a.to_string_lossy().into_owned());
        args.chain([var]).collect()
    }

    #[test]
    fn cooee_may_open_more_files_than_launchd_gives_it() {
        more_files().unwrap();
        let limit = getrlimit(Resource::Nofile);
        assert!(limit.current.is_none_or(|now| now >= 1024), "{limit:?}");
    }

    #[test]
    fn a_bot_gets_cooees_tools_or_a_picked_server_with_its_own_token_only() {
        let var = "http://127.0.0.1:1/api/v1 ab12";
        assert_eq!(
            asked("cooee"),
            ["mcp", "serve", "--away", "--thread", "t1f", var]
        );
        assert_eq!(
            asked("files"),
            ["mcp", "proxy", "files", "--thread", "t1f", var]
        );
    }
}
