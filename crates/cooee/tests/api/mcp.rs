//! `/mcp/agent/*`: open past the gate (no paired device), but each call needs its thread's MCP token.

use serde_json::json;

use crate::served;

/// Each own tool's route and arguments it reads its token before.
const TOOLS: [(&str, &str); 10] = [
    ("ask", r#"{"persona":"ada","message":"hi"}"#),
    ("mail", r#"{"list":true}"#),
    ("remember", r#"{"text":"a note"}"#),
    ("history", r#"{"query":"tea"}"#),
    ("persona", r#"{"character":"Kind."}"#),
    ("skill", r#"{"read":"bills"}"#),
    ("grant", r#""gmail""#),
    ("call", r#"{"server":"gmail","tool":"send"}"#),
    ("react", r#"{"emoji":"👋"}"#),
    ("routine", r#"{"name":"x","when":"0 8 * * *","prompt":"p"}"#),
];

#[test]
fn every_own_tool_refuses_a_wrong_token_without_a_paired_device() {
    let (cooee, _shed) = served("api-mcp", "");
    let other = cooee.stranger();
    let bearer = [("Authorization", "Bearer nope")];
    for (tool, server) in TOOLS {
        let server: serde_json::Value = serde_json::from_str(server).unwrap();
        let ask = json!({ "thread": "t-1", "server": server });
        let r = other.send("POST", &format!("/mcp/agent/{tool}"), &bearer, &ask);
        assert_eq!(r.status, 400, "{tool}: {}", r.text());
        assert!(r.text().contains("MCP token"), "{tool}: {}", r.text());
        assert_eq!(r.header("cooee-error"), Some("1"), "{tool}");
    }
}

#[test]
fn a_tools_arguments_are_checked_before_anything_runs() {
    let (cooee, _shed) = served("api-mcp-args", "");
    let other = cooee.stranger();
    let bearer = [("Authorization", "Bearer nope")];
    for tool in ["propose", "secret"] {
        let ask = json!({ "thread": "t-1", "server": { "nonsense": true } });
        let r = other.send("POST", &format!("/mcp/agent/{tool}"), &bearer, &ask);
        assert_eq!(r.status, 400, "{tool}: {}", r.text());
    }
    let r = other.send(
        "POST",
        "/mcp/agent/remember",
        &bearer,
        &json!({ "thread": "t", "server": { "scope": "x" } }),
    );
    assert!(r.text().contains("remember:"), "{}", r.text());
}
