use cooee_core::shed_proto::{ApprovalOption, EventKind, Method, Reported, RunParams};
use serde_json::{Value, json};

use super::FakeShed;

/// A thread's terminal in shed: `cooee-<thread>`.
pub fn terminal(thread: &str) -> String {
    format!("cooee-{thread}")
}

impl FakeShed {
    /// Answers an ACP `run` and `acp.set` from now on, as shed with a working agent does.
    pub fn acp(&self) -> &Self {
        self.handle(Method::Run, |w, p| {
            let run: RunParams = serde_json::from_value(p).unwrap();
            let name = run.name.clone().unwrap_or_default();
            let info = w.run(run)?;
            w.write(&name, "ACP session ready\r\n");
            Ok(json!(info))
        });
        self.handle(Method::Wait, |w, p| {
            let name = p.get("name").and_then(Value::as_str).unwrap_or_default();
            let mut t = json!(w.terminal(name)?.clone());
            if let Some(map) = t.as_object_mut() {
                map.insert("session".to_owned(), json!({ "id": "" }));
            }
            Ok(json!({ "outcome": "matched", "terminal": t }))
        });
        self.handle(Method::State, |w, p| {
            let name = p
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let report: Reported = serde_json::from_value(p).unwrap();
            Ok(json!(w.report(&name, report)?))
        });
        let set = Method::ALL
            .into_iter()
            .find(|m| m.name() == "acp.set")
            .unwrap();
        self.handle(set, |_, _| Ok(json!("live")));
        self
    }

    /// Thread `thread`'s newest terminal: the last `run` labelled with it (a relaunch runs a new one).
    pub fn newest(&self, thread: &str) -> String {
        let last = self
            .seen()
            .into_iter()
            .rev()
            .find(|(m, p)| {
                *m == Method::Run
                    && p.get("labels")
                        .and_then(|l| l.get("cooee.thread"))
                        .and_then(Value::as_str)
                        == Some(thread)
            })
            .map(|(_, p)| {
                p.get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned()
            });
        last.unwrap_or_else(|| terminal(thread))
    }

    /// Thread `thread`'s agent replies `text`, ending its turn.
    pub fn reply(&self, thread: &str, text: &str) {
        let name = self.newest(thread);
        self.with(|w| {
            let said = EventKind::Text {
                text: text.to_owned(),
                parent_call: None,
            };
            w.emit(&name, said);
            let done = EventKind::Reply {
                text: text.to_owned(),
                stop_reason: "end_turn".to_owned(),
            };
            w.emit(&name, done);
        });
    }

    /// Thread `thread`'s agent asks to `tool` with `allow` and `reject`.
    pub fn ask_approval(&self, thread: &str, tool: &str) {
        let option = |id: &str| ApprovalOption {
            id: id.to_owned(),
            name: id.to_owned(),
            kind: String::new(),
        };
        let ask = EventKind::ApprovalRequest {
            id: String::new(),
            tool: tool.to_owned(),
            options: vec![option("allow"), option("reject")],
            call: None,
            parent_call: None,
        };
        let name = self.newest(thread);
        self.with(|w| w.emit(&name, ask));
    }

    /// Thread `thread`'s agent asks for ACP's tool `call`, with a one-time yes and no.
    pub fn ask_call(&self, thread: &str, call: Value) {
        let option = |id: &str, kind: &str| ApprovalOption {
            id: id.to_owned(),
            name: id.to_owned(),
            kind: kind.to_owned(),
        };
        let named = call.get("toolCallId").and_then(Value::as_str);
        let named = named.unwrap_or_default().to_owned();
        let ask = EventKind::ApprovalRequest {
            id: format!("ask-{named}"),
            tool: "tool".to_owned(),
            options: vec![option("once", "allow_once"), option("no", "reject_once")],
            call: Some(call),
            parent_call: None,
        };
        let name = self.newest(thread);
        self.with(|w| w.emit(&name, ask));
    }

    /// The prompts sent to thread `thread`'s agent so far, as shed's `send` params.
    pub fn prompts(&self, thread: &str) -> Vec<Value> {
        let name = terminal(thread);
        let sent = self
            .seen()
            .into_iter()
            .filter(|(m, p)| *m == Method::Send && p["name"] == name);
        sent.map(|(_, p)| p).collect()
    }
}
