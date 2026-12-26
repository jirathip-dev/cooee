use cooee_core::{Calls as _, api::SecretAsk, mcp};

use super::*;

fn drop_into(hub: &Hub, id: &str, terminal: &str) -> Result<(), HubError> {
    let token = mcp::token(&hub.areas.grants.mcp_key, id);
    let ask = json!({ "name": "SITE_KEY", "terminal": terminal });
    let ask: SecretAsk = serde_json::from_value(ask).unwrap();
    hub.secret(id, &token, ask)?;
    let card = lock(&*hub.live(id)?).chat.items.last().unwrap().id;
    hub.approve(id, card, "approve", Some("hush"), "phone")
        .map(drop)
}

#[test]
fn a_secret_for_a_bot_on_the_computer_goes_into_its_terminal_there_and_never_one_of_this_mac() {
    let server = shed_with_a_computer();
    let (dir, hub) = opened("away-secret", &server);
    for name in ["login", "cooee-computer/login"] {
        let run = json!({ "name": name, "cwd": "/", "cmd": ["sh"] });
        let run = serde_json::from_value(run).unwrap();
        hub.shed().run(&run).unwrap();
    }
    let typed = || {
        let seen = server.seen().into_iter();
        let typed = seen.filter(|(m, p)| *m == Method::Send && p["text"] == "hush");
        typed.map(|(_, p)| p["name"].clone()).collect::<Vec<_>>()
    };
    let here = start(&hub, &scout()).id;
    drop_into(&hub, &here, "login").unwrap();
    assert_eq!(typed(), ["login"]);

    turn_on(&dir);
    let there = hub.create("claude-acp", Path::new(""), "hello", "r2", &scout());
    let there = there.unwrap();
    for name in ["login", "cooee-computer/login"] {
        drop_into(&hub, &there, name).unwrap();
        assert_eq!(typed().last().unwrap(), "cooee-computer/login");
    }
    for name in ["mini/login", "/login", "cooee-computer/mini/login"] {
        let why = drop_into(&hub, &there, name).unwrap_err().to_string();
        assert!(why.contains("isn't on your computer"), "{why}");
    }
    assert_eq!(typed().len(), 3);
    let no_link = RpcError::new(ErrorCode::NoLink, "cooee-computer is offline");
    server.fail(Method::Get, no_link);
    let why = drop_into(&hub, &there, "login").unwrap_err().to_string();
    assert!(why.contains("computer is off or still starting"), "{why}");
}
