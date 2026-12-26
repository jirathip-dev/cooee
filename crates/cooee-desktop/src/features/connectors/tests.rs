use cooee_ffi::models::{ConnectorToolsInfo, PersonaDetail};
use cooee_proto::agents::Agent;

use super::*;

fn limited(server: &str) -> ConnectorPick {
    ConnectorPick {
        server: server.into(),
        account: Some("work".into()),
        tools: Some(vec!["list_issues".into()]),
    }
}

fn info(name: &str) -> ConnectorInfo {
    ConnectorInfo {
        name: name.into(),
        label: name.into(),
        publisher: String::new(),
        source: "catalogue".into(),
        reviewed: true,
        host: String::new(),
        leaves: String::new(),
        checked: None,
        auth: "oauth".into(),
        enabled: true,
        accounts: Vec::new(),
        tools: ConnectorToolsInfo {
            read: vec!["list_issues".into()],
            write: vec!["create_issue".into()],
            never: Vec::new(),
        },
    }
}

fn loaded() -> Connectors {
    let mut c = Connectors::default();
    c.keep(Some(ConnectorsData {
        catalogue: Vec::new(),
        connectors: vec![info("linear")],
    }));
    c
}

fn manage(id: &str, picks: &[ConnectorPick]) -> Bot {
    let mut bot = PersonaDetail::from(Agent::default());
    bot.id = id.into();
    bot.mcp = picks.to_vec();
    Bot::new(&bot)
}

fn turn(c: &mut Connectors, bot: &mut Bot, on: bool) -> Vec<ConnectorPick> {
    let change = PickChange::Use {
        connector: "linear".into(),
        on,
    };
    let (id, sent) = c.change(bot, change).expect("a save");
    assert_eq!(id, bot.id);
    assert_eq!(bot.picks.finish(Ok(sent.clone())), None);
    sent
}

#[test]
fn a_connector_turned_off_and_on_keeps_its_account_and_tools_after_manage_was_closed() {
    let mut c = loaded();
    assert_eq!(
        turn(&mut c, &mut manage("ada", &[limited("linear")]), false),
        []
    );
    let mut again = manage("ada", &[]);
    assert_eq!(turn(&mut c, &mut again, true), [limited("linear")]);
    let other = turn(&mut c, &mut manage("bob", &[]), true);
    assert_eq!(other[0].tools, None, "another bot's limit is its own");
}

#[test]
fn a_removed_connector_that_is_added_again_starts_afresh() {
    let mut c = loaded();
    turn(&mut c, &mut manage("ada", &[limited("linear")]), false);
    c.forget("linear");
    let fresh = turn(&mut c, &mut manage("ada", &[]), true);
    assert_eq!(fresh[0].account.as_deref(), Some("default"));
    assert_eq!(fresh[0].tools, None);
}

#[test]
fn a_used_connector_says_removed_only_once_the_list_is_there() {
    let about = |c: &Connectors| {
        let rows = c.of_bot(&[limited("gone")]);
        rows.iter()
            .filter(|r| r.on)
            .map(|r| r.about.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(about(&Connectors::default()), [""]);
    assert_eq!(about(&loaded()), ["Removed"]);
}
