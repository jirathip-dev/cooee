use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use serde_json::{Value, json};

use super::fake::{Answer, Seen, Web, json};
use crate::{
    connectors::{
        Auth, Builtin, Decision, HttpsUrl, Target, builtin::answer, decide, entry, net::Watched,
    },
    mcp::Server,
};

const T0: u64 = 1_800_000_000_000;
const BASE: &str = "http://127.0.0.1:9";

fn google(s: &Seen) -> Answer {
    let path = s.url.strip_prefix(BASE).unwrap_or(&s.url);
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let v = match path {
        "/gmail/messages" => json!({ "messages": [{ "id": "m1" }, { "id": "m2" }] }),
        "/gmail/messages/m1" | "/gmail/messages/m2" if query.contains("format=full") => json!({
            "snippet": "hi",
            "payload": { "mimeType": "multipart/alternative", "headers": [{ "name": "Subject", "value": "Big" }],
                         "parts": [{ "mimeType": "text/plain", "body": { "data": B64.encode("x".repeat(20_000)) } }] }
        }),
        "/gmail/messages/m1" | "/gmail/messages/m2" => json!({
            "snippet": "y".repeat(1000),
            "payload": { "headers": [{ "name": "From", "value": "a@example.com" }, { "name": "Subject", "value": "Hello" }] }
        }),
        "/cal/users/me/calendarList" => {
            json!({ "items": [{ "id": "primary", "summary": "Me", "primary": true }] })
        }
        "/cal/calendars/primary/events" => json!({ "items": [
            { "id": "e1", "summary": "z".repeat(50_000), "start": { "dateTime": "2026-11-20T09:00:00Z" } }
        ] }),
        _ => json!({ "error": { "message": "not here" } }),
    };
    let status = if v.get("error").is_some() { 404 } else { 200 };
    json(status, &v)
}

fn call_builtin(web: &Web, b: Builtin, url: &str, tool: &str, args: &Value) -> (String, bool) {
    let url = HttpsUrl::try_from(url.to_owned()).unwrap();
    let bearer = ["Authorization: Bearer acc-1".to_owned()];
    let msg = json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call",
                      "params": { "name": tool, "arguments": args } });
    let net = Watched::new(web, &|| Ok(()));
    let got = answer(b, (&net, &url), (&bearer, T0), &msg);
    let r = &got[0]["result"];
    (
        r["content"][0]["text"].as_str().unwrap().to_owned(),
        r["isError"] == true,
    )
}

fn refuses_every_write(web: &Web, name: &str, b: Builtin, url: &str) {
    let s = Server {
        name: name.to_owned(),
        kind: "stdio".to_owned(),
        catalogue: true,
        enabled: true,
        ..Server::default()
    };
    for write in [
        "send_mail",
        "create_event",
        "delete_event",
        "trash_mail",
        "modify",
    ] {
        assert_eq!(decide(&s, write), Decision::Deny, "{write}");
        let (said, failed) = call_builtin(web, b, url, write, &json!({}));
        assert!(failed && said.contains("reads only"), "{said}");
    }
}

#[test]
fn a_builtin_offers_only_its_reviewed_read_tools_and_no_write_is_sent() {
    let web = Web::new(google);
    for (name, b, api) in [
        ("gmail", Builtin::Gmail, "gmail"),
        ("google-calendar", Builtin::GoogleCalendar, "cal"),
    ] {
        let e = entry(name).unwrap();
        assert!(matches!(e.target, Target::Builtin { builtin, .. } if builtin == b));
        assert!(e.tools.write.is_empty() && e.tools.never.is_empty());
        assert!(matches!(&e.auth, Auth::OAuth { scopes, .. }
                if !scopes.is_empty() && scopes.iter().all(|s| s.ends_with(".readonly"))));
        let url = HttpsUrl::try_from(format!("{BASE}/{api}/")).unwrap();
        let list = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
        let net = Watched::new(&web, &|| Ok(()));
        let listed: Vec<String> = answer(b, (&net, &url), (&[], T0), &list)[0]["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(
            listed, e.tools.read,
            "{name}: the code offers what the entry reviewed"
        );
        refuses_every_write(&web, name, b, url.as_str());
    }
    assert!(web.lines().is_empty(), "a refused tool sends nothing");
    for (b, api, tool) in [
        (Builtin::Gmail, "gmail", "search_mail"),
        (Builtin::Gmail, "gmail", "read_mail"),
        (Builtin::GoogleCalendar, "cal", "list_calendars"),
        (Builtin::GoogleCalendar, "cal", "list_events"),
    ] {
        call_builtin(
            &web,
            b,
            &format!("{BASE}/{api}/"),
            tool,
            &json!({ "id": "m1" }),
        );
    }
    let seen = web.lines();
    assert!(
        seen.len() >= 4 && seen.iter().all(|l| l.starts_with("GET ")),
        "{seen:?}"
    );
}

fn gmail_results_keep_their_caps(web: &Web, gmail: &str) {
    let (found, _) = call_builtin(
        web,
        Builtin::Gmail,
        gmail,
        "search_mail",
        &json!({ "query": "from:a", "limit": 1000 }),
    );
    assert!(
        found.starts_with("m1 · ") && found.contains("Hello") && !found.contains(&"y".repeat(301)),
        "{found}"
    );
    let (mail, failed) = call_builtin(
        web,
        Builtin::Gmail,
        gmail,
        "read_mail",
        &json!({ "id": "m1" }),
    );
    assert!(!failed && mail.contains("Subject: Big"));
    assert!(
        mail.contains(&"x".repeat(8_000))
            && !mail.contains(&"x".repeat(8_001))
            && mail.ends_with("(cut at 8000 characters)")
    );
}

#[test]
fn a_builtin_result_keeps_its_size_caps() {
    let web = Web::new(google);
    gmail_results_keep_their_caps(&web, &format!("{BASE}/gmail/"));
    let calendar = format!("{BASE}/cal/");
    let cal = |args: &Value, tool: &str| {
        call_builtin(&web, Builtin::GoogleCalendar, &calendar, tool, args)
    };
    let (calendars, _) = cal(&json!({}), "list_calendars");
    assert_eq!(calendars, "primary · Me (primary)\n");
    let (events, _) = cal(&json!({}), "list_events");
    assert_eq!(
        events.chars().count(),
        40_000 + "… (cut at 40000 characters)".chars().count()
    );
    let (missing, failed) = cal(&json!({ "calendar": "gone" }), "list_events");
    assert!(
        failed && missing.contains("HTTP 404: not here"),
        "{missing}"
    );
    let seen = web.lines();
    assert!(
        seen[0].contains("q=from%3Aa") && seen[0].contains("maxResults=25"),
        "{}",
        seen[0]
    );
    let listed = seen
        .iter()
        .find(|l| l.contains("/cal/calendars/primary/events"))
        .unwrap();
    assert!(
        listed.contains("timeMin=2027-01-15T08%3A00%3A00Z") && listed.contains("singleEvents=true"),
        "{listed}"
    );
}
