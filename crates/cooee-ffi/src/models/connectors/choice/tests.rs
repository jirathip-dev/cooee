use super::super::{ConnectorAccountInfo, ConnectorToolsInfo};
use super::*;

fn account(name: &str, state: &str) -> ConnectorAccountInfo {
    ConnectorAccountInfo {
        name: name.into(),
        state: state.into(),
        why: None,
        scopes: Vec::new(),
        since: 0,
        personas: Vec::new(),
    }
}

fn info(name: &str, auth: &str, accounts: Vec<ConnectorAccountInfo>) -> ConnectorInfo {
    ConnectorInfo {
        name: name.into(),
        label: titled(name),
        publisher: String::new(),
        source: "catalogue".into(),
        reviewed: true,
        host: String::new(),
        leaves: String::new(),
        checked: None,
        auth: auth.into(),
        enabled: true,
        accounts,
        tools: ConnectorToolsInfo {
            read: vec!["list_items".into(), "get_item".into()],
            write: vec!["send_item".into()],
            never: vec!["drop_all".into()],
        },
    }
}

fn pick(server: &str, account: Option<&str>, tools: Option<&[&str]>) -> ConnectorPick {
    ConnectorPick {
        server: server.into(),
        account: account.map(Into::into),
        tools: tools.map(|t| t.iter().map(|t| (*t).to_owned()).collect()),
    }
}

fn all() -> Vec<ConnectorInfo> {
    let accounts = vec![
        account("old", "needs_sign_in"),
        account("work", "signed_in"),
    ];
    vec![
        info("email", "oauth", accounts),
        info("notes", "token", Vec::new()),
        info("maps", "none", Vec::new()),
    ]
}

fn change(picks: &[ConnectorPick], change: PickChange) -> Vec<ConnectorPick> {
    picked(all(), picks.to_vec(), Vec::new(), change)
}

fn turn(connector: &str, on: bool) -> PickChange {
    PickChange::Use {
        connector: connector.into(),
        on,
    }
}

fn tool(tool: &str, on: bool) -> PickChange {
    PickChange::Tool {
        connector: "email".into(),
        tool: tool.into(),
        on,
    }
}

#[test]
fn a_row_says_the_account_what_asks_first_and_who_is_signed_out() {
    let picks = [pick("email", Some("work"), Some(&["list_items"]))];
    let rows = bot_connectors(all(), picks.to_vec());
    let said: Vec<_> = rows.iter().map(|r| (r.about.as_str(), r.on)).collect();
    let expected = [
        ("Work", true),
        ("Signed out", false),
        ("Asks before changes", false),
    ];
    assert_eq!(said, expected);
    assert_eq!(rows[0].sign_in, None);
    assert_eq!(rows[1].sign_in.as_deref(), Some("default"));
    let rows = bot_connectors(all(), vec![pick("email", Some("work"), None)]);
    assert_eq!(rows[0].about, "Work · asks before changes");
    let tools: Vec<_> = rows[0]
        .tools
        .iter()
        .map(|t| (t.label.as_str(), t.about.as_str()))
        .collect();
    let expected = [
        ("List items", ""),
        ("Get item", ""),
        ("Send item", "Asks first"),
    ];
    assert_eq!(tools, expected, "one never allowed is not offered");
}

#[test]
fn one_whose_tools_were_not_reviewed_asks_before_each_use() {
    let mut typed = info("typed", "none", Vec::new());
    typed.reviewed = false;
    let row = bot_connectors(vec![typed], Vec::new()).remove(0);
    assert_eq!(
        (row.about.as_str(), row.tools),
        ("Asks before each use", Vec::new())
    );
}

#[test]
fn a_bot_on_a_signed_out_account_is_signed_out_though_another_account_is_not() {
    for gone in ["old", "gone"] {
        let rows = bot_connectors(all(), vec![pick("email", Some(gone), None)]);
        assert_eq!(rows[0].about, "Signed out");
        assert_eq!(rows[0].sign_in.as_deref(), Some(gone));
        let used: Vec<_> = rows[0].accounts.iter().filter(|a| a.on).collect();
        assert_eq!(used.len(), 1);
        assert_eq!((used[0].name.as_str(), used[0].signed_in), (gone, false));
    }
    let rows = bot_connectors(all(), vec![pick("email", None, None)]);
    assert_eq!(
        (rows[0].about.as_str(), &rows[0].sign_in),
        ("Choose an account", &None)
    );
}

#[test]
fn a_removed_connector_can_still_be_turned_off() {
    let had = vec![pick("old-one", None, None)];
    let rows = bot_connectors(all(), had.clone());
    let last = rows.last().unwrap();
    assert_eq!(
        (last.label.as_str(), last.about.as_str(), last.on),
        ("Old one", "Removed", true)
    );
    assert_eq!(change(&had, turn("old-one", false)), []);
}

#[test]
fn turning_one_on_takes_the_account_that_is_signed_in_or_what_it_had() {
    assert_eq!(
        change(&[], turn("email", true)),
        [pick("email", Some("work"), None)]
    );
    assert_eq!(change(&[], turn("maps", true)), [pick("maps", None, None)]);
    let had = pick("email", Some("work"), Some(&["get_item"]));
    let again = picked(all(), Vec::new(), vec![had.clone()], turn("email", true));
    assert_eq!(again, std::slice::from_ref(&had), "a limit does not widen");
    assert_eq!(
        change(std::slice::from_ref(&had), turn("email", true)),
        [had],
        "it is on already"
    );
}

#[test]
fn one_turned_on_again_leaves_an_account_signed_out_since_but_keeps_its_tools() {
    let back = |list: Vec<ConnectorInfo>, account: Option<&str>| {
        let had = vec![pick("email", account, Some(&["get_item"]))];
        picked(list, Vec::new(), had, turn("email", true))
    };
    let work = [pick("email", Some("work"), Some(&["get_item"]))];
    for signed_out in [Some("old"), Some("gone"), None] {
        assert_eq!(back(all(), signed_out), work);
    }
    let mut two = all();
    two[0].accounts.insert(0, account("home", "signed_in"));
    assert_eq!(back(two, Some("work")), work, "one still signed in stays");
    let mut none = all();
    none[0].accounts.pop();
    let old = [pick("email", Some("old"), Some(&["get_item"]))];
    assert_eq!(back(none, Some("old")), old, "with no other to use");
}

#[test]
fn one_turned_on_before_any_sign_in_uses_the_first_account_signed_in() {
    let picks = change(&[], turn("notes", true));
    assert_eq!(picks, [pick("notes", Some("default"), None)]);
    let mut list = all();
    let row = |list: &[ConnectorInfo]| bot_connectors(list.to_vec(), picks.clone()).remove(1);
    assert_eq!(row(&list).sign_in.as_deref(), Some("default"));
    list[1].accounts.push(account("default", "signed_in"));
    let ready = row(&list);
    assert_eq!((ready.on, ready.sign_in), (true, None));
    assert_eq!(ready.about, "Asks before changes");
}

#[test]
fn a_tool_turned_off_leaves_the_others_and_the_last_one_turns_the_connector_off() {
    let whole = [pick("email", Some("work"), None)];
    let fewer = change(&whole, tool("send_item", false));
    assert_eq!(
        fewer,
        [pick(
            "email",
            Some("work"),
            Some(&["list_items", "get_item"])
        )]
    );
    let back = change(&fewer, tool("send_item", true));
    let every: &[&str] = &["list_items", "get_item", "send_item"];
    assert_eq!(
        back,
        [pick("email", Some("work"), Some(every))],
        "named, so the server widens it"
    );
    let one = [pick("email", Some("work"), Some(&["get_item"]))];
    assert_eq!(change(&one, tool("get_item", false)), []);
    assert_eq!(change(&[], tool("get_item", true)), []);
}

#[test]
fn another_account_keeps_the_tools() {
    let had = [pick("email", Some("old"), Some(&["get_item"]))];
    let to = PickChange::Account {
        connector: "email".into(),
        account: "work".into(),
    };
    assert_eq!(
        change(&had, to),
        [pick("email", Some("work"), Some(&["get_item"]))]
    );
}
