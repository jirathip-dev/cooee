use std::{fs, path::PathBuf};

use serde_json::json;

use crate::{
    agents::Agent,
    mcp::{Grant, Pick, Server, entries, grant_of, granted, key, token, unconnected},
};

fn dir(name: &str) -> PathBuf {
    let d = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-mcp-{name}-{}", std::process::id())),
    );
    fs::remove_dir_all(&d).ok();
    fs::create_dir_all(&d).unwrap();
    d
}

fn servers() -> (Server, Server) {
    let files = Server {
        name: "files".to_owned(),
        kind: "stdio".to_owned(),
        command: "files-mcp".to_owned(),
        enabled: true,
        ..Server::default()
    };
    let web = Server {
        name: "web".to_owned(),
        kind: "http".to_owned(),
        url: "https://x/mcp".to_owned(),
        enabled: false,
        ..Server::default()
    };
    (files, web)
}

#[test]
fn a_thread_is_granted_only_its_picked_servers_on() {
    let dir = dir("grant");
    let (files, web) = servers();
    let pick = |s: &str| Pick {
        server: s.to_owned(),
        tools: Some(vec!["a".to_owned()]),
        account: None,
    };
    let persona = Agent {
        mcp: vec![pick("files"), pick("web")],
        ..Agent::default()
    };
    let all = vec![files.clone(), web.clone()];
    let (p, s) = granted(&persona, all.clone(), ("t1", "files")).unwrap();
    assert_eq!((p.server.as_str(), s.name.as_str()), ("files", "files"));
    let e = granted(&persona, all.clone(), ("t1", "web")).unwrap_err();
    assert_eq!(e, "MCP server web is off or gone");
    let unread = Agent {
        unknown: vec!["mcp[0].tool".to_owned()],
        ..persona
    };
    assert!(granted(&unread, all.clone(), ("t1", "files")).is_err());
    let e = granted(&Agent::default(), all, ("t1", "files")).unwrap_err();
    assert_eq!(e, "thread t1's profile doesn't pick MCP server files");
    let Ok(Grant::Run(child)) = grant_of(files, p.tools, &dir) else {
        panic!()
    };
    assert_eq!(
        (child.command.as_str(), child.tools),
        ("files-mcp", Some(vec!["a".to_owned()]))
    );
    let on = Server {
        enabled: true,
        ..web
    };
    assert!(matches!(grant_of(on, None, &dir), Ok(Grant::Pipe)));
}

#[test]
fn a_thread_launches_cooee_and_its_picks_through_the_proxy_with_its_token() {
    let dir = dir("launch");
    let key = key(&dir.join("mcp.key")).unwrap();
    assert_eq!(
        crate::mcp::key(&dir.join("mcp.key")).unwrap(),
        key,
        "made once"
    );
    assert_ne!(token(&key, "t1"), token(&key, "t2"));
    let (files, web) = servers();
    let all = vec![files, web];
    let launch = |picked: &[&str]| {
        let picked: Vec<String> = picked.iter().map(|&p| p.to_owned()).collect();
        entries(
            ("t1", "http://127.0.0.1:4747", "/bin/cooee"),
            (&all, &picked),
            (&dir, &key),
        )
    };
    let got = launch(&["files"]).unwrap();
    let value = format!("http://127.0.0.1:4747 {}", token(&key, "t1"));
    assert_eq!(
        got[0],
        json!({ "name": "cooee", "command": "/bin/cooee", "args": ["mcp", "serve", "--thread", "t1"], "env": [{ "name": "COOEE_MCP", "value": value }] })
    );
    assert_eq!(
        got[1]["args"],
        json!(["mcp", "proxy", "files", "--thread", "t1"])
    );
    assert_eq!(
        launch(&["web"]).unwrap_err(),
        "MCP server web is off: settings › mcp servers"
    );
    assert_eq!(unconnected(&all, &["files".to_owned()]), "");
    let said = unconnected(
        &all,
        &["gh".to_owned(), "files".to_owned(), "linear".to_owned()],
    );
    assert!(
        said.starts_with("These MCP servers you expect aren't connected yet: gh, linear."),
        "{said}"
    );
}
