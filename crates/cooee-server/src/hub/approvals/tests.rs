use std::fs;
use std::path::Path;
use std::sync::Arc;

use cooee_core::shed_proto::ApprovalOption;
use cooee_core::{Body, Config, Shed};
use serde_json::json;

use super::super::tests::{ask, event, scratch};
use super::super::*;

fn persona_hub(dir: &Path, server: &shed_client::fake::Server) -> Arc<Hub> {
    agent_hub(dir, server, "x", cooee_core::Providers::default())
}

fn agent_hub(
    dir: &Path,
    server: &shed_client::fake::Server,
    agent: &str,
    providers: cooee_core::Providers,
) -> Arc<Hub> {
    let toml = dir.join("config/agents/ada/agent.toml");
    fs::create_dir_all(toml.parent().unwrap()).unwrap();
    fs::write(&toml, format!("name = \"Ada\"\nagent = \"{agent}\"\n")).unwrap();
    let meta = json!({ "format": 1, "thread": { "id": "a", "title": "a", "messages": [], "terminal": "cooee-a",
        "profile": "ada", "agent": agent, "folder": "/w" } });
    fs::write(dir.join("data/threads/a.json"), meta.to_string()).unwrap();
    fs::write(dir.join("data/threads/a.jsonl"), "").unwrap();
    let config = Config {
        path: Some(dir.join("config/config.toml")),
        ..Config::default()
    };
    Hub::open(Seed {
        shed: Shed::new(Some(server.socket().parent().unwrap())),
        providers,
        data: &dir.join("data"),
        config: &config,
    })
    .unwrap()
}

fn ask_command(hub: &Hub, seq: u64, line: &str) {
    let option = |id: &str, kind: &str| ApprovalOption {
        id: id.into(),
        name: id.into(),
        kind: kind.into(),
    };
    let call = json!({ "toolCallId": format!("t{seq}"), "title": line, "kind": "execute",
        "rawInput": { "command": line } });
    hub.apply(event(
        "a",
        seq,
        ask(
            format!("q{seq}"),
            line.into(),
            vec![option("once", "allow_once"), option("no", "reject_once")],
            Some(call),
        ),
    ));
}

fn approval_cards(hub: &Hub) -> Vec<u64> {
    let items = hub.slice("a", None, 50, 0).unwrap().items;
    let open = |i: &&cooee_core::Item| matches!(i.body, Body::Approval { .. });
    items.iter().filter(open).map(|i| i.id).collect()
}

#[test]
fn always_allow_on_a_command_answers_the_same_command_again_until_the_rule_is_removed() {
    use cooee_core::rules::Rules;
    use cooee_core::shed_proto::Method;
    let dir = scratch("always-allow");
    let server = shed_client::fake::Server::start().unwrap();
    server.answer(Method::Send, json!({}));
    let hub = persona_hub(&dir, &server);
    let line = "drover status 2>&1 | tail -5";
    ask_command(&hub, 1, line);
    let first = approval_cards(&hub);
    assert_eq!(first.len(), 1);
    hub.approve("a", first[0], "always", None, "phone").unwrap();
    let home = cooee_core::agents::home(&dir.join("config"), "ada").unwrap();
    let saved = Rules::load(&home, None).list().to_vec();
    assert_eq!(saved.len(), 1, "{saved:?}");
    ask_command(&hub, 2, line);
    assert_eq!(approval_cards(&hub), first, "the same command asked again");
    Rules::remove(&home, None, &saved[0].id).unwrap();
    ask_command(&hub, 3, line);
    assert_eq!(
        approval_cards(&hub).len(),
        2,
        "a removed rule still answered"
    );
}

#[test]
fn each_permission_mode_asks_or_runs_a_plain_command_an_outside_write_a_network_call_an_rm_and_a_push()
 {
    use cooee_core::rules::{Asks, Rules};
    use cooee_core::shed_proto::Method;
    let dir = scratch("asks-modes");
    let server = shed_client::fake::Server::start().unwrap();
    server.answer(Method::Send, json!({}));
    let providers = cooee_core::Providers::new(&cooee_core::provider::defaults());
    let telling = providers.iter().find(|p| p.risky()).unwrap();
    let agent = telling.spec().agent.clone();
    let hub = agent_hub(&dir, &server, &agent, providers);
    let home = cooee_core::agents::home(&dir.join("config"), "ada").unwrap();
    let lines = [
        ("cargo test -p export", false),
        ("echo hi > /tmp/x", true),
        ("curl -s https://example.com", true),
        ("rm notes.txt", true),
        ("git push origin main", true),
    ];
    let mut seq = 0;
    for mode in [Asks::Risky, Asks::All, Asks::Skip] {
        Rules::set_asks(&home, None, mode).unwrap();
        for (line, risky) in lines {
            let before = approval_cards(&hub).len();
            seq += 1;
            ask_command(&hub, seq, line);
            let asked = approval_cards(&hub).len() > before;
            let want = match mode {
                Asks::All => true,
                Asks::Risky => risky,
                Asks::Skip => false,
            };
            assert_eq!(asked, want, "{mode:?}: {line}");
        }
    }
}
