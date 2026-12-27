mod greeting;
mod identity;
mod replay;
mod retry;
mod session;

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use serde_json::{Value, json};

use super::fake::{Answer, FILES, Live, Seen, Web, item, json, pairs};
use crate::{
    agents::Agent,
    connectors::{Allowed, Call, Clock, Connectors, Net},
    mcp::{AuthKind, Pick, Server},
};

const BASE: &str = "http://127.0.0.1:9";
const T0: u64 = 1_800_000_000_000;
const ITEM: &str = "connector.acme.main";
const MAIL: &str = "connector.gmail.main";

static SETUPS: AtomicUsize = AtomicUsize::new(0);

type Hook = Box<dyn FnOnce() + Send>;

struct Service {
    good: Mutex<&'static str>,
    grants: Mutex<Value>,
    hook: Mutex<Option<Hook>>,
    slow: Mutex<Option<Hook>>,
    session: Mutex<Option<&'static str>>,
    dies_at: Mutex<&'static str>,
    fails: Mutex<Option<(&'static str, Answer)>>,
}

impl Service {
    fn answer(&self, s: &Seen) -> Answer {
        let slow = self
            .slow
            .lock()
            .unwrap()
            .take_if(|_| s.url.ends_with("/mcp") || s.url.ends_with("/messages"));
        if let Some(slow) = slow {
            slow();
        }
        if let Some((_, answer)) = self
            .fails
            .lock()
            .unwrap()
            .as_ref()
            .filter(|f| f.0 == method(s))
        {
            return answer.clone();
        }
        if let Some(answer) = self.session_answer(s) {
            return answer;
        }
        match s.url.strip_prefix(BASE).unwrap_or(&s.url) {
            "/.well-known/oauth-authorization-server" => json(
                200,
                &json!({ "issuer": BASE, "authorization_endpoint": format!("{BASE}/authorize"),
                         "token_endpoint": format!("{BASE}/token"),
                         "revocation_endpoint": format!("{BASE}/revoke") }),
            ),
            "/token" => {
                let hook = self.hook.lock().unwrap().take();
                if let Some(hook) = hook {
                    hook();
                }
                json(200, &self.grants.lock().unwrap())
            }
            "/revoke" => json(200, &json!({})),
            path if !self.lets_in(s) && !path.starts_with("/.well-known") => json(401, &json!({})),
            "/sse" | "/moved/sse" => (
                200,
                Vec::new(),
                "event: endpoint\ndata: /messages\n".to_owned(),
            ),
            _ => json(200, &ran()),
        }
    }

    fn lets_in(&self, s: &Seen) -> bool {
        let good = self.good.lock().unwrap();
        s.headers.contains(&format!("Authorization: Bearer {good}"))
    }

    fn session_answer(&self, s: &Seen) -> Option<Answer> {
        let id = (*self.session.lock().unwrap()).filter(|_| s.url.ends_with("/mcp"))?;
        let method = method(s);
        if method == *self.dies_at.lock().unwrap() {
            *self.good.lock().unwrap() = "acc-2";
        }
        let sent = s.headers.iter().find(|h| h.starts_with("Mcp-Session-Id"));
        let own = format!("Mcp-Session-Id: {id}");
        let status = match sent {
            Some(h) if *h != own => 404,
            _ if !self.lets_in(s) => 401,
            None if method != "initialize" => 400,
            _ => return (method == "initialize").then(|| (200, vec![own], ran().to_string())),
        };
        Some(json(status, &json!({})))
    }
}

fn ran() -> Value {
    json!({ "jsonrpc": "2.0", "id": 1, "result": { "ran": true } })
}

fn method(s: &Seen) -> String {
    let msg: Value = serde_json::from_str(&s.body).unwrap_or_default();
    msg["method"].as_str().unwrap_or_default().to_owned()
}

struct Setup {
    data: PathBuf,
    c: Arc<Connectors>,
    web: Arc<Web>,
    live: Arc<Live>,
    service: Arc<Service>,
}

fn signed_in(
    name: &str,
    credential: &Value,
    (good, issues): (&'static str, &'static str),
) -> Setup {
    let n = SETUPS.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let data =
        crate::scratch::owned(std::env::temp_dir().join(format!("cooee-refresh-{name}-{pid}-{n}")));
    fs::remove_dir_all(&data).ok();
    fs::create_dir_all(&data).unwrap();
    for name in [ITEM, MAIL] {
        (FILES.set)(&data, name, &credential.to_string()).unwrap();
    }
    let account = |connector: &str| {
        json!({ "connector": connector, "name": "main", "state": "signed_in", "issuer": BASE,
                "client": "cooee-1", "scopes": [], "since": T0 })
    };
    let file = json!({
        "format": 1,
        "clients": [{ "issuer": BASE, "redirect": "", "client_id": "cooee-1", "has_secret": false }],
        "accounts": [account("acme"), account("gmail")],
    });
    fs::write(data.join("connectors.json"), file.to_string()).unwrap();
    let service = Arc::new(Service {
        good: Mutex::new(good),
        grants: Mutex::new(json!({ "access_token": issues, "refresh_token": "ref-2" })),
        hook: Mutex::default(),
        slow: Mutex::default(),
        session: Mutex::default(),
        dies_at: Mutex::default(),
        fails: Mutex::default(),
    });
    let s = Arc::clone(&service);
    let web = Arc::new(Web::new(move |seen| s.answer(seen)));
    let live = Arc::new(Live::new(&web));
    let cloned: Arc<Live> = Arc::clone(&live);
    let net: Arc<dyn Net> = cloned;
    let c = Arc::new(Connectors::new(&data, FILES, net));
    Setup {
        data,
        c,
        web,
        live,
        service,
    }
}

fn oauth(expires: u64) -> Value {
    json!({ "kind": "oauth", "access": "acc-1", "refresh": "ref-1", "expires": expires })
}

fn server(kind: &str, auth: AuthKind) -> Server {
    let issuer = if auth == AuthKind::OAuth { BASE } else { "" };
    Server {
        name: "acme".to_owned(),
        kind: kind.to_owned(),
        url: format!("{BASE}/{}", if kind == "sse" { "sse" } else { "mcp" }),
        auth: Some(auth),
        issuer: issuer.to_owned(),
        read: vec!["a".to_owned()],
        enabled: true,
        ..Server::default()
    }
}

fn pick() -> Pick {
    Pick {
        server: "acme".to_owned(),
        tools: None,
        account: Some("main".to_owned()),
    }
}

fn call(c: &Connectors, server: &Server) -> Result<Vec<Value>, String> {
    call_tool(c, server, "a")
}

fn call_tool(c: &Connectors, server: &Server, tool: &str) -> Result<Vec<Value>, String> {
    let msg =
        json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": tool } });
    tell(c, server, &msg, &|| T0)
}

fn tell(
    c: &Connectors,
    server: &Server,
    msg: &Value,
    now: Clock<'_>,
) -> Result<Vec<Value>, String> {
    let pick = Pick {
        server: server.name.clone(),
        ..pick()
    };
    let raise =
        |_: &str, _: (String, String), _: Allowed| -> Result<(), String> { panic!("no card") };
    let call = Call {
        thread: "t1",
        persona: &Agent::default(),
        pick: &pick,
        server,
        granted: &|| Ok((pick.clone(), server.clone())),
        check: &|_| Ok(()),
        raise: &raise,
    };
    c.rpc(&call, msg, now)
}

fn switch_user(c: &Connectors, server: &Server) {
    c.signout("acme", "main").unwrap();
    sign_in(c, server);
}

fn sign_in(c: &Connectors, server: &Server) {
    let host = (BASE, "127.0.0.1:9");
    let open = c.signin(server, "main", host, T0).unwrap().open.unwrap();
    let state = pairs(open.split_once('?').unwrap().1)["state"].clone();
    c.callback(&state, Ok("another-user"), T0).unwrap();
}

fn sent(web: &Web, path: &str) -> usize {
    let url = format!("{BASE}{path}");
    let seen = web.seen.lock().unwrap();
    seen.iter().filter(|s| s.url == url).count()
}

fn kept(data: &Path) -> String {
    fs::read_to_string(item(data, ITEM)).unwrap()
}

fn during_a_refresh(
    t: &Setup,
    act: impl FnOnce(&Connectors) -> Result<String, String> + Send + 'static,
) -> String {
    let (entered, refreshing) = mpsc::channel();
    let (go, wait) = mpsc::channel::<()>();
    *t.service.hook.lock().unwrap() = Some(Box::new(move || {
        entered.send(()).unwrap();
        wait.recv().unwrap();
    }));
    let c = Arc::clone(&t.c);
    let refresh = thread::spawn(move || {
        c.credential(&server("http", AuthKind::OAuth), ("main", ""), &|| T0, None)
    });
    refreshing.recv().unwrap();
    let c = Arc::clone(&t.c);
    let (done, out) = mpsc::channel();
    thread::spawn(move || done.send(act(&c)).unwrap());
    let early = out.recv_timeout(Duration::from_millis(200));
    go.send(()).unwrap();
    refresh.join().unwrap().unwrap();
    assert!(early.is_err(), "it waits for the refresh: {early:?}");
    out.recv().unwrap().unwrap()
}

#[test]
fn two_setups_of_one_name_keep_their_own_files() {
    let first = signed_in("twins", &oauth(T0), ("acc-1", "acc-2"));
    let second = signed_in("twins", &oauth(T0), ("acc-1", "acc-2"));
    second.c.signout("acme", "main").unwrap();
    assert!(!item(&second.data, ITEM).exists());
    assert!(kept(&first.data).contains("acc-1"));
}

#[test]
fn a_sign_out_during_a_refresh_waits_for_it_and_leaves_no_token() {
    let t = signed_in("signout", &oauth(T0), ("acc-2", "acc-2"));
    let said = during_a_refresh(&t, |c| c.signout("acme", "main"));
    assert!(said.contains("revoked"), "{said}");
    assert!(!item(&t.data, ITEM).exists(), "no token is left");
    let seen = t.web.seen.lock().unwrap();
    let revoked = seen.iter().find(|s| s.url.ends_with("/revoke")).unwrap();
    assert_eq!(pairs(&revoked.body)["token"], "ref-2", "the newest token");
}

#[test]
fn a_sign_in_during_a_refresh_keeps_its_own_token() {
    let t = signed_in("signin", &oauth(T0), ("acc-2", "acc-2"));
    let pasted = server("http", AuthKind::Token);
    let started = t.c.signin(&pasted, "main", (BASE, "127.0.0.1:9"), T0);
    let flow = started.unwrap().flow;
    during_a_refresh(&t, move |c| c.paste("acme", &flow, "tok-new", T0));
    assert!(kept(&t.data).contains("tok-new"));
}

#[test]
fn a_refresh_saves_no_token_for_an_account_that_is_gone() {
    let t = signed_in("gone", &oauth(T0), ("acc-2", "acc-2"));
    let data = t.data.clone();
    *t.service.hook.lock().unwrap() = Some(Box::new(move || {
        fs::remove_file(data.join("connectors.json")).unwrap();
        (FILES.remove)(&data, ITEM).unwrap();
    }));
    let e =
        t.c.credential(&server("http", AuthKind::OAuth), ("main", ""), &|| T0, None)
            .unwrap_err();
    assert!(e.contains("needs sign-in"), "{e}");
    assert!(!item(&t.data, ITEM).exists());
}
