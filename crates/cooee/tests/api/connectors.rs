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

#[test]
fn a_custom_mcp_url_is_added_listed_and_validated() {
    let (cooee, _shed) = served("api-connectors-url", "");
    let added: ConnectorAdded = cooee.post(
        "/connectors",
        &json!({ "url": "https://mcp.example.com/mcp" }),
    );
    assert_eq!(
        added,
        ConnectorAdded {
            name: "mcp-example-com".to_owned(),
            reviewed: false,
        }
    );
    // Adding the same URL again is idempotent.
    let again: ConnectorAdded = cooee.post(
        "/connectors",
        &json!({ "url": "https://mcp.example.com/mcp" }),
    );
    assert_eq!(again, added);
    // A second URL on the same host disambiguates its generated name and uses SSE transport for `/sse`.
    let second: ConnectorAdded = cooee.post(
        "/connectors",
        &json!({ "url": "https://mcp.example.com/sse" }),
    );
    assert_eq!(
        second,
        ConnectorAdded {
            name: "mcp-example-com-2".to_owned(),
            reviewed: false,
        }
    );
    let sheet: ConnectorsSheet = cooee.typed("/connectors");
    let first = sheet
        .connectors
        .iter()
        .find(|c| c.name == "mcp-example-com")
        .expect("custom url connector listed");
    assert_eq!(
        (
            first.source.as_str(),
            first.host.as_str(),
            first.auth.as_str(),
            first.reviewed
        ),
        ("typed", "mcp.example.com", "none", false)
    );
    // Plain HTTP on a non-localhost host is refused.
    let bad = cooee.send(
        "POST",
        "/connectors",
        &[],
        &json!({ "url": "http://mcp.example.com/mcp" }),
    );
    assert_eq!(bad.status, 400, "{}", bad.text());
    assert!(bad.text().contains("https URL"), "{}", bad.text());
    // Cleanup via DELETE works for custom URL connectors too.
    let del = cooee.send("DELETE", "/connectors/mcp-example-com", &[], &json!({}));
    assert_eq!(del.status, 200, "{}", del.text());
}
