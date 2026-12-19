use std::fs;

use super::*;

#[test]
fn a_create_that_stopped_partway_is_finished_on_retry() {
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-chief-retry-{}", std::process::id())),
    );
    let (config, data) = (dir.join("config"), dir.join("data"));
    let d = config.join("agents").join(ID);
    fs::create_dir_all(&d).unwrap();
    fs::create_dir_all(&data).unwrap();
    fs::write(d.join("CHARACTER.md"), "half").unwrap();
    let chief = create(&config, &data, "fake-acp").unwrap();
    assert_eq!(chief.role, Role::Chief);
    assert_eq!(chief.character, CHARACTER);
    assert_eq!(chief.instructions, INSTRUCTIONS);
    assert_eq!(
        create(&config, &data, "fake-acp").unwrap().character,
        CHARACTER
    );
}

fn servers() -> Vec<mcp::Server> {
    let s = |name: &str, enabled| mcp::Server {
        name: name.to_owned(),
        command: "x".to_owned(),
        enabled,
        ..mcp::Server::default()
    };
    vec![s("files", true), s("mail", false)]
}

fn picks(server: &str) -> Vec<mcp::Pick> {
    vec![mcp::Pick {
        server: server.to_owned(),
        tools: None,
        account: None,
    }]
}

#[test]
fn chief_removes_or_switches_an_mcp_server_only_by_card() {
    let list = servers();
    let kai = Agent {
        id: "kai".to_owned(),
        mcp: picks("files"),
        ..Agent::default()
    };
    let err = Carded::mcp_remove(&list, std::slice::from_ref(&kai), "files").unwrap_err();
    assert!(err.starts_with("IN_USE: kai picks files"), "{err}");
    let c = Carded::mcp_remove(&list, &[kai], "mail").unwrap();
    assert_eq!(c.change, Change::McpRemove("mail".to_owned()));
    assert!(
        Carded::mcp_remove(&list, &[], "gone")
            .unwrap_err()
            .starts_with("NO_SERVER")
    );
    let on = Carded::mcp_switch(&list, "mail", true).unwrap();
    assert_eq!(on.change, Change::McpSwitch("mail".to_owned(), true));
    assert_eq!(on.title, "turn on MCP server mail");
    assert!(
        Carded::mcp_switch(&list, "files", true).is_err(),
        "on already"
    );
}

#[test]
fn an_access_card_is_agent_tomls_diff_and_names_only_known_servers() {
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-chief-access-{}", std::process::id())),
    );
    let home = dir.join("agents/kai");
    fs::create_dir_all(&home).unwrap();
    fs::write(
        home.join("agent.toml"),
        "name = \"Kai\" # mine\nagent = \"fake-acp\"\n",
    )
    .unwrap();
    let kai = Agent {
        id: "kai".to_owned(),
        name: "Kai".to_owned(),
        agent: "fake-acp".to_owned(),
        ..Agent::default()
    };
    let ask = |server: &str| Access {
        env: None,
        mcp: Some(picks(server)),
    };
    let err = Carded::access(&dir, &kai, ask("gone"), &servers()).unwrap_err();
    assert_eq!(err, "NO_SERVER: no MCP server gone");
    let c = Carded::access(&dir, &kai, ask("files"), &servers()).unwrap();
    let Change::File { text, .. } = &c.change else {
        panic!("{:?}", c.change)
    };
    assert!(text.starts_with("name = \"Kai\" # mine\n"), "{text}");
    assert!(text.contains("server = \"files\""), "{text}");
    assert_eq!(c.title, "change kai's variables or MCP servers");
    fs::remove_dir_all(&dir).ok();
}
