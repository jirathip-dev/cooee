use std::fs;

use cooee_core::{Config, Shed};
use serde_json::json;

use super::super::tests::{hub_on, scratch};
use super::super::*;

#[test]
fn the_agent_list_is_refreshed_at_most_once_a_minute() {
    use cooee_core::shed_proto::{ErrorCode, Method, RpcError};
    let dir = scratch("agents");
    let server = shed_client::fake::Server::start().unwrap();
    let installed = json!({ "id": "a", "version": "1", "distribution": "npx", "cmd": [] });
    server.answer(
        Method::Agents,
        json!([{ "id": "a", "installed": installed }]),
    );
    let hub = hub_on(&dir, server.socket().parent().unwrap());
    let count = || {
        let seen = server.seen().into_iter();
        seen.filter(|(m, _)| *m == Method::Agents).count()
    };
    assert_eq!(hub.agents().unwrap()[0].id, "a");
    let t0 = now();
    for i in 0..10 {
        hub.refresh(t0 + i * 6_000, false);
        assert_eq!(hub.agents().unwrap()[0].id, "a");
    }
    assert_eq!(count(), 1);
    hub.refresh(t0 + AGENTS_FOR, false);
    assert_eq!(count(), 2);
    server.fail(Method::Agents, RpcError::new(ErrorCode::Internal, "down"));
    hub.refresh(t0 + 2 * AGENTS_FOR, false);
    assert_eq!((count(), hub.agents().unwrap()[0].id.as_str()), (3, "a"));
}

#[test]
fn a_thread_on_its_providers_default_login_opens_on_auto_and_a_chosen_default_stays() {
    let dir = scratch("auto");
    let threads = dir.join("data/threads");
    for (id, agent, account) in [
        ("old", "fake-acp", ""),
        ("label", "fake-acp", "System default"),
        ("chosen", "fake-acp", "default"),
        ("named", "fake-acp", "work"),
        ("plain", "plain-acp", "System default"),
    ] {
        let thread =
            json!({ "id": id, "title": id, "messages": [], "agent": agent, "account": account });
        let meta = json!({ "format": 1, "thread": thread });
        fs::write(threads.join(format!("{id}.json")), meta.to_string()).unwrap();
    }
    let spec = cooee_core::Spec {
        name: "fake".to_owned(),
        agent: "fake-acp".to_owned(),
        ..cooee_core::Spec::default()
    };
    let hub = Hub::open(Seed {
        shed: Shed::new(Some(&dir.join("no-shed-dir"))),
        providers: cooee_core::Providers::new(&[spec]),
        data: &dir.join("data"),
        config: &Config::default(),
    })
    .unwrap();
    let on = |id: &str| hub.thread(id).unwrap().0.account;
    let all = ["old", "label", "chosen", "named", "plain"].map(on);
    assert_eq!(all, ["auto", "auto", "default", "work", ""]);
}
