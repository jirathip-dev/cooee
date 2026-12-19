//! The CLI's slice of legacy cooee's scripted shed (`tests/support/shed/*`): `hello`, `agents`, the
//! `account.*` reads and the terminal calls a pooled client makes, on shed-client's fake server.

use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use cooee_core::shed_proto::{ErrorCode, Hello, Method, RpcError};
use serde_json::{Value, json};
use shed_client::fake::Server;

use super::owned;

/// The methods this fake answers; `gate("hangup")` hangs each up.
const ANSWERED: [Method; 7] = [
    Method::Hello,
    Method::Get,
    Method::State,
    Method::Send,
    Method::Agents,
    Method::AccountLs,
    Method::AccountStatus,
];

/// cooee's scripted shed on shed-client's fake server, its socket at `dir/shed.sock` and its CLI at `dir/shed`.
#[derive(Clone)]
pub struct FakeShed {
    pub dir: PathBuf,
    server: Arc<Server>,
    script: Arc<Script>,
}

/// What the built-in handlers answer from. It holds no [`Server`]: the handlers live in the server, so a handle
/// on it there would keep it alive past the last [`FakeShed`], and with it every connection it ever accepted.
struct Script {
    dir: PathBuf,
    hello: Mutex<Hello>,
    hellos: Mutex<Vec<Value>>,
    accounts: Mutex<BTreeMap<(String, String), Value>>,
}

impl FakeShed {
    /// Starts a fake shed in `dir` that answers `hello` with its own.
    pub fn start(dir: &Path, hello: Hello) -> Self {
        fs::create_dir_all(dir).unwrap();
        let server = Server::start().unwrap();
        drop(owned(server.socket().parent().unwrap().to_owned()));
        let link = |at: &str, to: &Path| {
            fs::remove_file(dir.join(at)).ok();
            symlink(to, dir.join(at)).unwrap();
        };
        link("shed.sock", server.socket());
        let cli = dir.join("shed");
        fs::remove_file(&cli).ok();
        let script = format!("#!/bin/sh\nexec '{}' \"$@\"\n", server.cli().display());
        fs::write(&cli, script).unwrap();
        fs::set_permissions(&cli, fs::Permissions::from_mode(0o755)).unwrap();
        let shed = Self {
            dir: dir.to_owned(),
            server: Arc::new(server),
            script: Arc::new(Script {
                dir: dir.to_owned(),
                hello: Mutex::new(hello),
                hellos: Mutex::default(),
                accounts: Mutex::default(),
            }),
        };
        shed.install();
        shed
    }

    fn install(&self) {
        for method in ANSWERED {
            let script = Arc::clone(&self.script);
            self.server
                .handle(method, move |_, p| script.answer(method, &p));
        }
    }

    /// Runs `f` on the fake server's world: a test emits a terminal's events or reads its screen.
    pub fn with<R>(&self, f: impl FnOnce(&mut shed_client::fake::World) -> R) -> R {
        self.server.with(f)
    }

    /// Answers `method` with `handler` from now on, over the built-in one.
    pub fn handle(
        &self,
        method: Method,
        handler: impl Fn(&mut shed_client::fake::World, Value) -> Result<Value, RpcError>
        + Send
        + Sync
        + 'static,
    ) {
        self.server.handle(method, handler);
    }

    /// Every call but `hello` so far, in order, with its params.
    pub fn seen(&self) -> Vec<(Method, Value)> {
        self.server.seen()
    }

    /// Kills this server, as a shed restart does: its socket is gone and every connection closed.
    pub fn stop(&self) {
        self.server.stop();
    }

    /// `hangup`: each call is recorded, then its connection closed unanswered, until it is opened again.
    pub fn gate(&self, name: &str, shut: bool) {
        assert_eq!(name, "hangup", "this fake shed gates only `hangup`");
        if shut {
            for m in ANSWERED {
                self.server.hang_up(m);
            }
        } else {
            self.install();
        }
    }

    /// How many connections said `hello`.
    pub fn connects(&self) -> usize {
        self.script.hellos.lock().unwrap().len()
    }

    /// Every request (method, params): the hellos, then the rest in order.
    pub fn requests(&self) -> Vec<(String, Value)> {
        let hellos = self.script.hellos.lock().unwrap().clone();
        let hellos = hellos.into_iter().map(|p| ("hello".to_owned(), p));
        let seen = self.server.seen().into_iter();
        hellos
            .chain(seen.map(|(m, p)| (m.name().to_owned(), p)))
            .collect()
    }

    /// Puts `account` (shed's JSON) in this shed's list, as `account.ls` gives it.
    pub fn put_account(&self, account: Value) {
        let key = |k: &str| account[k].as_str().unwrap().to_owned();
        let key = (key("provider"), key("name"));
        self.script.accounts.lock().unwrap().insert(key, account);
    }
}

impl Script {
    fn answer(&self, method: Method, p: &Value) -> Result<Value, RpcError> {
        let name = p["name"].as_str().unwrap_or_default();
        match method {
            Method::Hello => self.answer_hello(p),
            Method::Get | Method::State => Ok(terminal(name)),
            Method::Send => Ok(json!({})),
            Method::Agents => Ok(self.agents()),
            Method::AccountLs => {
                let mut all: Vec<Value> = self.accounts.lock().unwrap().values().cloned().collect();
                all.retain(|a| p["provider"].is_null() || a["provider"] == p["provider"]);
                all.sort_by_key(|a| a["name"] != "default");
                Ok(json!(all))
            }
            Method::AccountStatus => {
                let provider = p["provider"].as_str().unwrap_or_default().to_owned();
                let key = (provider.clone(), name.to_owned());
                let accounts = self.accounts.lock().unwrap();
                Ok(accounts.get(&key).cloned().unwrap_or_else(|| {
                    json!({ "provider": provider, "name": name, "state": "signed-out",
                            "flow": { "state": "signed_out", "since": 1, "row": "" }, "line": "" })
                }))
            }
            other => Err(RpcError::new(ErrorCode::MethodNotFound, other.name())),
        }
    }

    fn answer_hello(&self, params: &Value) -> Result<Value, RpcError> {
        self.hellos.lock().unwrap().push(params.clone());
        let theirs: Hello = serde_json::from_value(params.clone()).unwrap();
        let ours = self.hello.lock().unwrap().clone();
        let oldest = theirs.oldest.unwrap_or(theirs.protocol);
        let protocol = ours.protocol == 0 || (oldest..=theirs.protocol).contains(&ours.protocol);
        if theirs.product == ours.product && theirs.version == ours.version && protocol {
            Ok(json!(ours))
        } else {
            Err(RpcError::version(&theirs, &ours))
        }
    }

    /// `dir/agents.json` (one `fake-acp` when there is none), each plain entry as an installed agent.
    fn agents(&self) -> Value {
        let fake = json!([{ "id": "fake-acp", "version": "1.0.0", "distribution": "npx", "cmd": ["fake-acp"] }]);
        let listed = fs::read_to_string(self.dir.join("agents.json"))
            .map_or(fake, |t| serde_json::from_str(&t).unwrap());
        let info = |a: &Value| {
            if a.get("installed").or_else(|| a.get("provider")).is_some() {
                return a.clone();
            }
            let record = json!({ "id": a["id"], "efforts": ["low", "high"] });
            json!({ "id": a["id"], "installed": a, "provider": record })
        };
        json!(
            listed
                .as_array()
                .unwrap()
                .iter()
                .map(info)
                .collect::<Vec<_>>()
        )
    }
}

/// A running terminal `name`, as shed's `get` gives it.
fn terminal(name: &str) -> Value {
    json!({
        "name": name,
        "labels": { "cooee": "1" },
        "cwd": "/",
        "cmd": [],
        "keep": false,
        "state": "running",
        "flow": { "state": "running", "since": 0, "row": "" },
        "exit": null,
        "pid": 1,
        "reported": null,
        "acp": "fake-acp",
    })
}

/// The hello this build sends: its shed version, build and protocol.
pub fn version() -> Hello {
    Hello::ours()
}
