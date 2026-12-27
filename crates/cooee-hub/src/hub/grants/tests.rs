use std::fs;

use cooee_core::{Config, Providers, Shed, logins::Logins};
use serde_json::json;
use shed_client::fake::Server;

use crate::{
    hub::{
        setup::tests::opened,
        tests::{alive, hub, hub_with, scratch, seed},
    },
    recipe::again,
};

#[test]
fn a_weak_mcp_key_is_remade() {
    for weak in ["", "short\n"] {
        let dir = scratch(&format!("weak-key-{}", weak.len()));
        fs::create_dir_all(dir.join("data")).unwrap();
        fs::write(dir.join("data/mcp.key"), weak).unwrap();
        seed(&dir, "t1", "");
        let hub = hub(&dir);
        let guess = cooee_core::mcp::token(weak.trim(), "t1");
        assert!(
            hub.token_of("t1", &guess).is_err(),
            "{weak:?} key token accepted"
        );
        let key = fs::read_to_string(dir.join("data/mcp.key")).unwrap();
        assert!(key.trim().len() >= 64);
        let real = cooee_core::mcp::token(key.trim(), "t1");
        assert!(hub.token_of("t1", &real).is_ok());
        fs::remove_dir_all(&dir).ok();
    }
}

#[test]
fn a_grant_read_again_names_the_account_and_server_of_now() {
    let dir = scratch("grant-again");
    let config = Config {
        path: Some(dir.join("config/config.toml")),
        ..Config::default()
    };
    let save = |account: &str, path: &str| {
        let home = dir.join("config/agents/ada");
        fs::create_dir_all(&home).unwrap();
        let ada = format!(
            "name = \"Ada\"\nagent = \"x\"\n\n[[mcp]]\nserver = \"acme\"\naccount = \"{account}\"\n"
        );
        fs::write(home.join("agent.toml"), ada).unwrap();
        let acme = format!(
            "[[mcp]]\nname = \"acme\"\ntype = \"http\"\nurl = \"https://acme.example/{path}\"\nauth = \"token\"\n"
        );
        fs::write(dir.join("config/config.toml"), acme).unwrap();
    };
    save("a", "one");
    let meta = json!({ "format": 1, "thread": { "id": "t", "title": "t", "messages": [],
        "terminal": "cooee-t", "profile": "ada" } });
    fs::write(dir.join("data/threads/t.json"), meta.to_string()).unwrap();
    fs::write(dir.join("data/threads/t.jsonl"), "").unwrap();
    let server = Server::start().unwrap();
    alive(&server, "cooee-t");
    let hub = hub_with(&dir, &server, Providers::default(), &config);
    let key = fs::read_to_string(dir.join("data/mcp.key")).unwrap();
    let token = cooee_core::mcp::token(key.trim(), "t");
    let read = || {
        let (_, pick, s) = hub.granted("t", &token, "acme").unwrap();
        (pick.account.unwrap(), s.url)
    };
    let is = |account: &str, path: &str| {
        let want = (account.to_owned(), format!("https://acme.example/{path}"));
        assert_eq!(read(), want);
        assert!(hub.call(("t", &token), ("acme", "write")).is_ok());
    };
    is("a", "one");
    save("b", "one");
    is("b", "one");
    save("b", "two");
    is("b", "two");
}

#[test]
fn a_connector_with_an_unknown_key_is_neither_started_nor_granted() {
    let (dir, hub) = opened("grant-unread");
    let (data, config) = (dir.join("data"), dir.join("config"));
    let logins = Logins::new(
        Shed::new(Some(&dir.join("no-shed-dir"))),
        Providers::default(),
        &data,
    );
    let token = cooee_core::mcp::token(&hub.areas.grants.mcp_key, "t");
    let pick = "[[mcp]]\nserver = \"files\"\n";
    let bot = "name = \"Ada\"\nagent = \"x\"\n";
    hub.listening("http://127.0.0.1:1".to_owned());
    for on in [true, false] {
        let server = "[[mcp]]\nname = \"files\"\ncommand = \"files-mcp\"\n";
        fs::write(
            config.join("config.toml"),
            format!("{server}enabled = {on}\n"),
        )
        .unwrap();
        for (key, reads) in [("", true), ("tool = [\"read\"]\n", false)] {
            let card = config.join("agents/ada/agent.toml");
            fs::write(card, format!("{bot}{pick}{key}")).unwrap();
            assert_eq!(hub.persona("ada").mcp.len(), 1, "still there to edit");
            let (recipe, _) = again(&hub, &logins, (&data, Some(&config)), "t").unwrap();
            assert_eq!(recipe.mcp.len(), usize::from(reads));
            let launch = hub.mcp_launch(("t", "cooee-t"), &recipe);
            assert_eq!(launch.is_ok(), on || !reads, "{launch:?}");
            let names = launch.map_or(0, |l| l.mcp.len());
            assert_eq!(names, usize::from(on || !reads) + usize::from(on && reads));
            assert_eq!(hub.grant("t", &token, "files").is_ok(), on && reads);
            assert_eq!(hub.granted("t", &token, "files").is_ok(), on && reads);
        }
    }
    fs::remove_dir_all(&dir).ok();
}
