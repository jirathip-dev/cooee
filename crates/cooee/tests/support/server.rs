//! The server a [`Cooee`] talks to, on a free port against the fake shed: by default `cooee_server` served inside
//! the test process (no `cooee serve` + `cooee pair` + `kill` per test), or a `cooee serve` child for the tests of
//! the binary itself (its pairing, its signals, its crash log and its instances).

use std::{
    fs,
    io::{BufRead, BufReader},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

use cooee_core::{Config, ops::CRASHES_FILE};
use cooee_server::Stop;

use super::{Cooee, Slot};

/// How long a server may take to listen: past it, the test fails rather than hangs the suite.
const START: Duration = Duration::from_secs(60);

/// A running server: the [`Cooee`] that started it stops it when dropped.
pub enum Server {
    /// `cooee_server` on a thread of this process, until its [`Stop`]; its [`Slot`] goes back once it stops.
    InProcess(Stop, thread::JoinHandle<()>, Slot),
    /// A `cooee serve` process (group), until `SIGTERM`.
    Child(Child),
}

/// The config `cooee serve` reads: data in `dir/data`, the shed at `shed`, root `dir/root`, no providers (unless
/// `extra` names some) and `extra`'s lines.
fn write_config(dir: &Path, shed: &Path, extra: &str) -> PathBuf {
    let root = dir.join("root");
    fs::create_dir_all(root.join("project")).unwrap();
    let q = |p: &Path| format!("{:?}", p.to_string_lossy());
    let providers = if extra.contains("providers") {
        ""
    } else {
        "providers = []\n"
    };
    let toml = format!(
        "port = 0\ndata = {}\nroots = [{}]\nshed = {}\nshed_dir = {}\n{providers}{extra}",
        q(&dir.join("data")),
        q(&root),
        q(&shed.join("shed")),
        q(shed),
    );
    let config = dir.join("config.toml");
    fs::write(&config, toml).unwrap();
    config
}

impl Cooee {
    /// The server in-process with [`write_config`]'s config in `dir`, paired. `/status` reads crashes where a
    /// `cooee serve` with `XDG_STATE_HOME=dir/state` would: `dir/state/cooee/crashes.jsonl`.
    pub fn start(dir: &Path, shed: &Path, extra: &str) -> Self {
        let mut cooee = Self::unpaired(dir, shed, extra);
        let token = cooee.pair().expect("pairing");
        cooee.cookie = format!("cooee={token}");
        cooee
    }

    /// [`Cooee::start`] without pairing.
    pub fn unpaired(dir: &Path, shed: &Path, extra: &str) -> Self {
        let path = write_config(dir, shed, extra);
        let config = Config {
            instance: "cooee".to_owned(),
            ..Config::load(&path).unwrap()
        };
        let crashes = dir.join("state").join("cooee").join(CRASHES_FILE);
        let slot = Slot::take();
        let stop = Stop::default();
        let (tx, rx) = mpsc::channel();
        let serving = stop.clone();
        let thread = thread::spawn(move || {
            let listening = tx.clone();
            let served = cooee_server::serve_until(&config, crashes, &serving, |addr| {
                listening.send(Ok(addr)).ok();
            });
            if let Err(e) = served {
                tx.send(Err(e.to_string())).ok();
            }
        });
        let addr = rx
            .recv_timeout(START)
            .expect("the server did not listen in time (or its thread ended)")
            .unwrap_or_else(|e| panic!("serving: {e}"));
        Self {
            server: Some(Server::InProcess(stop, thread, slot)),
            addr: addr.to_string(),
            config: path,
            cookie: String::new(),
            data: dir.join("data"),
            pair_by_cli: false,
        }
    }

    /// `cooee serve` (the binary) with [`write_config`]'s config in `dir`, paired with `cooee pair`; its stderr in
    /// `dir/cooee.err`.
    pub fn spawned(dir: &Path, shed: &Path, extra: &str) -> Self {
        let mut cooee = Self::unpaired_with(dir, shed, &dir.join("state"), None, extra);
        let token = cooee.pair().expect("pairing");
        cooee.cookie = format!("cooee={token}");
        cooee
    }

    /// `cooee serve` (the binary), unpaired, with an explicit `XDG_STATE_HOME` and optional `--instance` name.
    pub fn unpaired_with(
        dir: &Path,
        shed: &Path,
        state: &Path,
        instance: Option<&str>,
        extra: &str,
    ) -> Self {
        let config = write_config(dir, shed, extra);
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_cooee"));
        cmd.env("XDG_STATE_HOME", state)
            .arg("--config")
            .arg(&config);
        if let Some(name) = instance {
            cmd.arg("--instance").arg(name);
        }
        let mut child = cmd
            .arg("serve")
            .stdout(Stdio::piped())
            .stderr(fs::File::create(dir.join("cooee.err")).unwrap())
            .process_group(0)
            .spawn()
            .unwrap();
        let out = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut line = String::new();
            BufReader::new(out).read_line(&mut line).ok();
            tx.send(line).ok();
        });
        let line = rx.recv_timeout(START).unwrap_or_default();
        let Some(addr) = line.trim().strip_prefix("cooee: listening on http://") else {
            stop_child(child);
            let err = fs::read_to_string(dir.join("cooee.err")).unwrap_or_default();
            panic!("`cooee serve` did not listen in time: {line:?}: {err}");
        };
        let addr = addr.to_owned();
        Self {
            server: Some(Server::Child(child)),
            addr,
            config,
            cookie: String::new(),
            data: dir.join("data"),
            pair_by_cli: true,
        }
    }
}

/// Waits for `done` at most `limit`: whether it finished.
fn within(limit: Duration, done: impl FnOnce() + Send + 'static) -> bool {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        done();
        tx.send(()).ok();
    });
    rx.recv_timeout(limit).is_ok()
}

impl Drop for Cooee {
    fn drop(&mut self) {
        match self.server.take() {
            None => {}
            // A stream still open drains for up to 30s: the thread is left to it rather than waited for.
            Some(Server::InProcess(stop, thread, slot)) => {
                stop.stop();
                within(Duration::from_secs(5), move || {
                    thread.join().ok();
                });
                drop(slot);
            }
            Some(Server::Child(child)) => stop_child(child),
        }
    }
}

/// `SIGTERM` to `child`'s process group, then `SIGKILL` if it outlives 5s.
fn stop_child(mut child: Child) {
    let group = format!("-{}", child.id());
    let signal = move |sig: &str| {
        Command::new("kill")
            .args([sig, "--", &group])
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    };
    signal("-TERM");
    let (tx, rx) = mpsc::channel();
    let waiter = thread::spawn(move || {
        child.wait().ok();
        tx.send(()).ok();
    });
    if rx.recv_timeout(Duration::from_secs(5)).is_err() {
        signal("-KILL");
        rx.recv_timeout(Duration::from_secs(5)).ok();
    }
    if signal("-0") {
        signal("-KILL");
    }
    waiter.join().ok();
}
