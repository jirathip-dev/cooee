use std::{fs, path::Path};

use cooee_core::{agents, api::SkillProposal, chief};

use super::{
    super::setup::tests::{approved, carded, opened},
    *,
};

fn waiting(hub: &Hub) -> usize {
    lock(&hub.areas.proposals.proposals).len()
}

fn line(hub: &Hub, item: u64) -> Option<String> {
    let items = hub.slice("t", None, 1000, 0).unwrap().items;
    let card = items.into_iter().find(|i| i.id == item).unwrap();
    match card.body {
        Body::Approval { card, .. } => card.line,
        other => panic!("not a card: {other:?}"),
    }
}

fn delete(config: &Path) {
    let home = agents::home(config, "ada").unwrap();
    agents::remove(&home, || Ok(())).unwrap();
}

#[test]
fn cards_nobody_answered_are_let_go_when_their_chat_is_closed() {
    let (_dir, hub) = opened("cards-closed");
    let cards: Vec<u64> = (0..50).map(|_| carded(&hub)).collect();
    hub.drop_abandoned();
    assert_eq!(waiting(&hub), 50);
    lock(&hub.live("t").unwrap()).meta.closed = true;
    hub.drop_abandoned();
    assert_eq!(waiting(&hub), 0);
    for card in cards {
        assert_eq!(line(&hub, card).as_deref(), Some(CLOSED));
    }
}

#[test]
fn a_card_waits_while_its_bot_is_archived_and_is_let_go_once_it_is_deleted() {
    let (dir, hub) = opened("cards-gone");
    let config = dir.join("config");
    let (first, second) = (carded(&hub), carded(&hub));
    chief::archive(&config, "ada").unwrap();
    hub.drop_abandoned();
    assert_eq!(waiting(&hub), 2);
    chief::restore(&config, "ada").unwrap();
    assert_eq!(approved(&hub, first), "updated Instructions");
    delete(&config);
    hub.drop_abandoned();
    assert_eq!(waiting(&hub), 0);
    assert_eq!(line(&hub, second).as_deref(), Some(GONE));
}

#[test]
fn cards_of_a_thread_that_is_gone_are_let_go() {
    let (_dir, hub) = opened("cards-thread-gone");
    carded(&hub);
    hub.remove("t");
    hub.drop_abandoned();
    assert_eq!(waiting(&hub), 0);
}

#[test]
fn a_skill_card_never_lands_in_a_bot_that_took_the_id() {
    let (dir, hub) = opened("skill-card-replaced");
    let config = dir.join("config");
    let token = cooee_core::mcp::token(&hub.areas.grants.mcp_key, "t");
    let propose = |name: &str| {
        let p = SkillProposal {
            name: name.to_owned(),
            description: "For trips.".to_owned(),
            body: "Pack.".to_owned(),
            ..SkillProposal::default()
        };
        hub.propose_skill(("t", &token), &p).unwrap().id
    };
    let skill = |name: &str| config.join(format!("agents/ada/skills/{name}/SKILL.md"));
    assert_eq!(approved(&hub, propose("trips")), "saved skill trips");
    assert!(skill("trips").exists());
    let card = propose("packing");
    let toml = fs::read_to_string(config.join("agents/ada/agent.toml")).unwrap();
    delete(&config);
    drop(agents::make(&config, "ada", &[("agent.toml", &toml)]).unwrap());
    let line = approved(&hub, card);
    assert!(line.contains("replaced meanwhile"), "{line}");
    assert!(!skill("packing").exists());
}
