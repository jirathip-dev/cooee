//! The connectors: the sheet, adding and removing a catalogue entry, the sign-in calls, and the open callback.

use cooee_core::api::{ConnectorAdded, ConnectorsSheet, Said};
use serde_json::json;

use crate::served;

#[test]
fn a_catalogue_entry_is_added_listed_and_removed() {
    let (cooee, _shed) = served("api-connectors", "");
    let sheet: ConnectorsSheet = cooee.typed("/connectors");
    assert_eq!(sheet.connectors, []);
    let entry = sheet
        .catalogue
        .first()
        .expect("a reviewed catalogue")
        .clone();
    assert!(entry.reviewed && entry.source == "catalogue", "{entry:?}");
    let added: ConnectorAdded = cooee.post("/connectors", &json!({ "catalogue": entry.name }));
    assert_eq!(
        added,
        ConnectorAdded {
            name: entry.name.clone(),
            reviewed: true
        }
    );
    let sheet: ConnectorsSheet = cooee.typed("/connectors");
    let names: Vec<&str> = sheet.connectors.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, [entry.name.as_str()]);
    let r = cooee.send(
        "DELETE",
        &format!("/connectors/{}", entry.name),
        &[],
        &json!({}),
    );
    assert_eq!(r.status, 200, "{}", r.text());
    assert!(r.typed::<Said>().text.starts_with("Removed"));
    let sheet: ConnectorsSheet = cooee.typed("/connectors");
    assert_eq!(sheet.connectors, []);
}

#[test]
fn an_unknown_connector_or_flow_is_refused() {
    let (cooee, _shed) = served("api-connectors-refused", "");
    let r = cooee.send("POST", "/connectors", &[], &json!({ "catalogue": "nope" }));
    assert_eq!(r.status, 400);
    assert!(
        r.text().contains("the catalogue has no nope"),
        "{}",
        r.text()
    );
    let signin = json!({ "account": "main", "origin": "https://mac.example" });
    let r = cooee.send("POST", "/connectors/nope/signin", &[], &signin);
    assert!(
        r.text().contains("there is no connector nope"),
        "{}",
        r.text()
    );
    let r = cooee.send(
        "POST",
        "/connectors/nope/token",
        &[],
        &json!({ "flow": "f", "value": "v" }),
    );
    assert_eq!(r.status, 400, "{}", r.text());
    let r = cooee.send(
        "POST",
        "/connectors/nope/signout",
        &[],
        &json!({ "account": "main" }),
    );
    assert_eq!(r.status, 400, "{}", r.text());
    let r = cooee.send(
        "POST",
        "/connectors/nope/client",
        &[],
        &json!({ "id": "c" }),
    );
    assert_eq!(r.status, 400, "{}", r.text());
    assert_eq!(cooee.get("/connectors/flows/nope").status, 404);
}

#[test]
fn the_callback_is_open_and_an_unknown_state_ends_nothing() {
    let (cooee, _shed) = served("api-connectors-back", "");
    let other = cooee.stranger();
    let r = other.get("/connectors/callback?state=nope&code=c");
    assert_eq!(r.status, 400, "{}", r.text());
    assert!(
        r.text().contains("start it again from the app"),
        "{}",
        r.text()
    );
    assert_eq!(
        other.get("/connectors").status,
        401,
        "the sheet needs a paired device"
    );
}

#[test]
fn a_threads_rpc_needs_its_token() {
    let (cooee, _shed) = served("api-connectors-rpc", "");
    let piped = json!({ "thread": "t", "server": "gmail", "message": { "jsonrpc": "2.0", "id": 1, "method": "tools/list" } });
    let r = cooee.stranger().send(
        "POST",
        "/mcp/agent/rpc",
        &[("Authorization", "Bearer nope")],
        &piped,
    );
    assert_eq!(r.status, 400);
    assert!(r.text().contains("MCP token"), "{}", r.text());
}
