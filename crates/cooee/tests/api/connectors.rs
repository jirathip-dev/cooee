use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    thread,
};

use cooee_core::{
    agents::Agent,
    api::{ConnectorAdded, ConnectorsSheet, FlowState, Said, SignInStart},
};
use serde_json::{Value, json};

use crate::{
    served,
    support::{Cooee, FakeShed},
};

const SIGNED: &str = "/connectors/callback";

#[test]
fn a_catalogue_entry_is_added_listed_and_removed() {
    let (cooee, _shed) = served("api-connectors", "");
    let sheet: ConnectorsSheet = cooee.typed("/connectors");
    assert_eq!(sheet.connectors, []);
    let entry = sheet
        .catalogue
        .first()
        .expect("a reviewed catalogue")
        .clone();
    assert!(entry.reviewed && entry.source == "catalogue", "{entry:?}");
    let added: ConnectorAdded = cooee.post("/connectors", &json!({ "catalogue": entry.name }));
    assert_eq!(
        added,
        ConnectorAdded {
            name: entry.name.clone(),
            reviewed: true
        }
    );
    let sheet: ConnectorsSheet = cooee.typed("/connectors");
    let names: Vec<&str> = sheet.connectors.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, [entry.name.as_str()]);
    let left = sheet.catalogue.iter().any(|c| c.name == entry.name);
    assert!(!left, "the catalogue offers only what is not added");
    let r = cooee.send(
        "DELETE",
        &format!("/connectors/{}", entry.name),
        &[],
        &json!({}),
    );
    assert_eq!(r.status, 200, "{}", r.text());
    assert!(r.typed::<Said>().text.starts_with("Removed"));
    let sheet: ConnectorsSheet = cooee.typed("/connectors");
    assert_eq!(sheet.connectors, []);
}

#[test]
fn an_unknown_connector_or_flow_is_refused() {
    let (cooee, _shed) = served("api-connectors-refused", "");
    let r = cooee.send("POST", "/connectors", &[], &json!({ "catalogue": "nope" }));
    assert_eq!(r.status, 400);
    assert!(
        r.text().contains("the catalogue has no nope"),
        "{}",
        r.text()
    );
    let signin = json!({ "account": "main", "origin": "https://mac.example" });
    let r = cooee.send("POST", "/connectors/nope/signin", &[], &signin);
    assert!(
        r.text().contains("there is no connector nope"),
        "{}",
        r.text()
    );
    let r = cooee.send(
        "POST",
        "/connectors/nope/token",
        &[],
        &json!({ "flow": "f", "value": "v" }),
    );
    assert_eq!(r.status, 400, "{}", r.text());
    let r = cooee.send(
        "POST",
        "/connectors/nope/signout",
        &[],
        &json!({ "account": "main" }),
    );
    assert_eq!(r.status, 400, "{}", r.text());
    let r = cooee.send(
        "POST",
        "/connectors/nope/client",
        &[],
        &json!({ "id": "c" }),
    );
    assert_eq!(r.status, 400, "{}", r.text());
    assert_eq!(cooee.get("/connectors/flows/nope").status, 404);
}

#[test]
fn the_callback_is_open_and_an_unknown_state_ends_nothing() {
    let (cooee, _shed) = served("api-connectors-back", "");
    let other = cooee.stranger();
    let r = other.raw("GET", &format!("{SIGNED}?state=nope&code=c"), &[], b"");
    assert_eq!(r.status, 400, "{}", r.text());
    assert!(
        r.text().contains("start it again from the app"),
        "{}",
        r.text()
    );
    assert_eq!(
        other.get("/connectors").status,
        401,
        "the sheet needs a paired device"
    );
}

#[test]
fn a_threads_rpc_needs_its_token() {
    let (cooee, _shed) = served("api-connectors-rpc", "");
    let piped = json!({ "thread": "t", "server": "gmail", "message": { "jsonrpc": "2.0", "id": 1, "method": "tools/list" } });
    let r = cooee.stranger().send(
        "POST",
        "/mcp/agent/rpc",
        &[("Authorization", "Bearer nope")],
        &piped,
    );
    assert_eq!(r.status, 400);
    assert!(r.text().contains("MCP token"), "{}", r.text());
}

#[test]
fn a_custom_mcp_url_is_added_listed_and_validated() {
    let (cooee, _shed) = served("api-connectors-url", "");
    let added: ConnectorAdded = cooee.post(
        "/connectors",
        &json!({ "url": "https://mcp.example.com/mcp" }),
    );
    assert_eq!(
        added,
        ConnectorAdded {
            name: "mcp-example-com".to_owned(),
            reviewed: false,
        }
    );
    let again: ConnectorAdded = cooee.post(
        "/connectors",
        &json!({ "url": "https://mcp.example.com/mcp" }),
    );
    assert_eq!(again, added, "adding the same URL again is idempotent");
    let second: ConnectorAdded = cooee.post(
        "/connectors",
        &json!({ "url": "https://mcp.example.com/sse" }),
    );
    assert_eq!(
        second,
        ConnectorAdded {
            name: "mcp-example-com-2".to_owned(),
            reviewed: false,
        },
        "a second URL on the same host gets its own name"
    );
    let sheet: ConnectorsSheet = cooee.typed("/connectors");
    let first = sheet
        .connectors
        .iter()
        .find(|c| c.name == "mcp-example-com")
        .expect("custom url connector listed");
    assert_eq!(
        (
            first.source.as_str(),
            first.host.as_str(),
            first.auth.as_str(),
            first.reviewed
        ),
        ("typed", "mcp.example.com", "none", false)
    );
    let bad = cooee.send(
        "POST",
        "/connectors",
        &[],
        &json!({ "url": "http://mcp.example.com/mcp" }),
    );
    assert_eq!(bad.status, 400, "{}", bad.text());
    assert!(bad.text().contains("https URL"), "{}", bad.text());
    let del = cooee.send("DELETE", "/connectors/mcp-example-com", &[], &json!({}));
    assert_eq!(del.status, 200, "{}", del.text());
}

fn service() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let at = base.clone();
    thread::spawn(move || {
        for stream in listener.incoming().map_while(Result::ok) {
            let mut lines = BufReader::new(stream);
            let mut first = String::new();
            lines.read_line(&mut first).unwrap();
            let (mut line, mut length) = (String::new(), 0);
            while lines.read_line(&mut line).unwrap() > 2 {
                let lower = line.to_ascii_lowercase();
                if let Some(n) = lower.strip_prefix("content-length:") {
                    length = n.trim().parse().unwrap();
                }
                line.clear();
            }
            lines.read_exact(&mut vec![0; length]).unwrap();
            let (status, body) = answer(&at, first.split(' ').nth(1).unwrap_or_default());
            let body = body.to_string();
            let head = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\n");
            let length = format!(
                "Content-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let mut stream = lines.into_inner();
            stream
                .write_all([head, length, body].concat().as_bytes())
                .unwrap();
        }
    });
    base
}

fn answer(base: &str, path: &str) -> (&'static str, Value) {
    match path {
        "/.well-known/oauth-protected-resource/mcp" => (
            "200 OK",
            json!({ "resource": format!("{base}/mcp"), "authorization_servers": [base] }),
        ),
        "/.well-known/oauth-authorization-server" => (
            "200 OK",
            json!({ "issuer": base, "authorization_endpoint": format!("{base}/authorize"),
                    "token_endpoint": format!("{base}/token"), "registration_endpoint": format!("{base}/register"),
                    "code_challenge_methods_supported": ["S256"] }),
        ),
        "/register" => ("201 Created", json!({ "client_id": "cooee-1" })),
        _ => ("404 Not Found", json!({})),
    }
}

fn param(url: &str, name: &str) -> String {
    let found = url.split(['?', '&']).find_map(|p| {
        let (key, value) = p.split_once('=')?;
        (key == name).then(|| value.to_owned())
    });
    let value = found.unwrap_or_else(|| panic!("no {name} in {url}"));
    value.replace("%3A", ":").replace("%2F", "/")
}

fn state(cooee: &Cooee, flow: &str) -> FlowState {
    cooee.typed(&format!("/connectors/flows/{flow}"))
}

#[test]
fn a_browser_sign_in_comes_back_to_the_address_the_service_was_given() {
    let base = service();
    let acme = format!(
        "[[mcp]]\nname = \"acme\"\ntype = \"http\"\nurl = \"{base}/mcp\"\nauth = \"oauth\"\nissuer = \"{base}\"\n"
    );
    let (cooee, _shed) = served("api-connectors-oauth", &acme);
    let origin = format!("http://{}", cooee.addr);
    let started: SignInStart = cooee.post(
        "/connectors/acme/signin",
        &json!({ "account": "work", "origin": origin }),
    );
    let open = started.open.expect("a page to open");
    assert_eq!(state(&cooee, &started.flow).state, "waiting");
    let back = param(&open, "redirect_uri");
    let path = back.strip_prefix(&origin).expect("this cooee's address");
    let said = format!("{path}?state={}&error=access_denied", param(&open, "state"));
    let r = cooee.stranger().raw("GET", &said, &[], b"");
    assert_eq!(r.status, 302, "{}", r.text());
    let app = format!("cooee://connector?flow={}", started.flow);
    assert_eq!(r.header("location"), Some(app.as_str()));
    let ended = state(&cooee, &started.flow);
    assert_eq!(
        (ended.state.as_str(), ended.account.as_str()),
        ("failed", "work")
    );
    assert_eq!(
        ended.why.as_deref(),
        Some("the service said: access_denied")
    );
}

fn with_ada(name: &str) -> (Cooee, FakeShed) {
    let (cooee, shed) = served(name, "");
    let home = cooee.config.parent().unwrap().join("agents/ada");
    fs::create_dir_all(&home).unwrap();
    let toml = "name = \"Ada\"\nagent = \"fake-acp\"\n\n[[mcp]]\nserver = \"gmail\"\naccount = \"main\"\n\n[[mcp]]\nserver = \"notion\"\n";
    fs::write(home.join("agent.toml"), toml).unwrap();
    fs::write(home.join("INSTRUCTIONS.md"), "").unwrap();
    let _: ConnectorAdded = cooee.post("/connectors", &json!({ "catalogue": "gmail" }));
    (cooee, shed)
}

fn adas(cooee: &Cooee) -> Vec<String> {
    let ada: Agent = cooee.typed("/personas/ada");
    ada.mcp.into_iter().map(|p| p.server).collect()
}

#[test]
fn a_removed_connector_leaves_every_bot_that_used_it() {
    let (cooee, _shed) = with_ada("api-connectors-detach");
    let r = cooee.send("DELETE", "/connectors/gmail", &[], &json!({}));
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(adas(&cooee), ["notion"]);
}

#[test]
fn a_connector_that_cannot_be_signed_out_stays_with_the_bots_that_use_it() {
    let (cooee, _shed) = with_ada("api-connectors-stays");
    let accounts = cooee.data.join("connectors.json");
    fs::write(&accounts, "{").unwrap();
    let r = cooee.send("DELETE", "/connectors/gmail", &[], &json!({}));
    assert_eq!(r.status, 400, "{}", r.text());
    assert_eq!(adas(&cooee), ["gmail", "notion"]);
    fs::remove_file(&accounts).unwrap();
    let sheet: ConnectorsSheet = cooee.typed("/connectors");
    assert!(sheet.connectors.iter().any(|c| c.name == "gmail"));
    let r = cooee.send("DELETE", "/connectors/gmail", &[], &json!({}));
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(adas(&cooee), ["notion"]);
}
