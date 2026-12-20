use std::{fs, path::PathBuf};

use serde_json::json;

use crate::{
    Body, Config,
    agents::Agent,
    mcp::{
        Grant, Pick, Proposal, Server, add, card, edit, entries, grant_of, granted, key, load,
        token, unconnected,
    },
};

fn dir(name: &str) -> PathBuf {
    let d = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-mcp-{name}-{}", std::process::id())),
    );
    fs::remove_dir_all(&d).ok();
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn a_literal_token_in_the_registry_is_refused_at_load_naming_the_key_only() {
    let config = dir("literal").join("config.toml");
    let token = format!("ghp_{}", "z9".repeat(14));
    let refused = |text: &str| {
        fs::write(&config, text).unwrap();
        Config::load(&config).unwrap_err().to_string()
    };
    let e = refused(&format!(
        "[[mcp]]\nname = \"gh\"\ncommand = \"gh-mcp\"\nenv = {{ GH_TOKEN = \"{token}\" }}\n"
    ));
    assert!(
        e.contains("mcp gh: env GH_TOKEN: only a reference") && !e.contains(&token),
        "{e}"
    );
    let e = refused(&format!(
        "[[mcp]]\nname = \"gh\"\ncommand = \"gh-mcp\"\nargs = [\"--token\", \"{token}\"]\n"
    ));
    assert!(
        e.contains("looks like a token") && !e.contains(&token),
        "{e}"
    );
    let e = refused(&format!(
        "[[mcp]]\nname = \"w\"\ntype = \"http\"\nurl = \"https://x/mcp\"\nheaders = {{ Authorization = \"Bearer {token}\" }}\n"
    ));
    assert!(
        e.contains("headers Authorization: only a reference") && !e.contains(&token),
        "{e}"
    );
}

fn sample_proposal(name: &str) -> Proposal {
    Proposal {
        name: name.to_owned(),
        kind: "stdio".to_owned(),
        command: "/bin/fake-mcp".to_owned(),
        args: vec!["--port".to_owned(), "9 9".to_owned()],
        url: String::new(),
        why: format!("  browse the docs{}", "!".repeat(400)),
    }
}

#[test]
fn a_proposal_is_checked_carded_and_added_off_once_approved() {
    let config = dir("propose").join("config.toml");
    fs::write(
        &config,
        "# mine\n\n[[mcp]]\nname = \"fs\"\ncommand = \"fs-mcp\"\n",
    )
    .unwrap();
    let registry = load(Some(&config)).unwrap();
    assert!(
        sample_proposal("fs")
            .checked(&registry)
            .unwrap_err()
            .contains("already")
    );
    let (tool, shown, s) = sample_proposal("web").checked(&registry).unwrap();
    assert!(
        tool.starts_with("add MCP server web (stdio): browse the docs!"),
        "{tool}"
    );
    assert_eq!(
        tool.chars().count(),
        "add MCP server web (stdio): ".len() + 300
    );
    assert_eq!(shown, "/bin/fake-mcp --port '9 9'");
    let item = card(
        (tool, "mcp", shown.clone()),
        &[("approve", "approve"), ("decline", "decline")],
    );
    let Body::Approval { card, options, .. } = &item else {
        panic!("{item:?}")
    };
    assert_eq!(
        (card.form.as_deref(), card.detail.as_deref()),
        (Some("mcp"), Some(shown.as_str()))
    );
    assert_eq!(options.len(), 2);
    assert!(!s.enabled, "a proposal is off");
    let said = add(
        Some(&config),
        Server {
            enabled: true,
            ..s.clone()
        },
    )
    .unwrap();
    assert_eq!(said, "added web, off: turn it on in settings › mcp servers");
    let back = load(Some(&config)).unwrap();
    assert_eq!((back.len(), back[1].enabled), (2, false));
    assert!(fs::read_to_string(&config).unwrap().starts_with("# mine\n"));
    assert!(
        add(Some(&config), s)
            .unwrap_err()
            .contains("already: change it on the Mac")
    );
    let e = edit(Some(&config), |l| {
        l[1].name = "fs".to_owned();
        Ok(String::new())
    });
    assert!(e.unwrap_err().contains("two servers of that name"));
    assert!(edit(None, |_| Ok(String::new())).is_err() && load(None).unwrap().is_empty());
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
