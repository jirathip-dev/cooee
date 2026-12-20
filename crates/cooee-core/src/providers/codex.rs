//! Codex (`codex-acp`).

use std::sync::Arc;

use serde_json::json;

use crate::{
    Entry, Provider, Spec,
    action::{Action, Call, Kind},
    provider::{Builtin, Channel, Gap, Setup, Want},
};

/// Codex: the brief as developer instructions and its built-ins off through `CODEX_CONFIG`; its global files stay out by its own config home (#909); codex-acp titles an MCP call `mcp.<server>.<tool>` and a command with its shell prefix stripped.
#[derive(Debug)]
pub struct Codex(Spec);

pub(crate) const ENTRY: Entry = Entry {
    name: "codex",
    defaults,
    build: |s| Arc::new(Codex(s)),
};

impl Provider for Codex {
    fn spec(&self) -> &Spec {
        &self.0
    }

    fn action(&self, call: &Call) -> Action {
        let mcp = call.title.strip_prefix("mcp.").and_then(|t| t.split_once('.'));
        match (mcp, Action::plain(call)) {
            (Some((server, tool)), _) if !server.is_empty() && !tool.is_empty() => {
                Action::tool(server, tool)
            }
            (_, plain) if plain.kind == Kind::Run => {
                let justified = call.raw_input.and_then(|v| v.get("justification"));
                let justified = justified.and_then(serde_json::Value::as_str);
                Action {
                    subject: call.title.to_owned(),
                    why: plain.why.or_else(|| justified.map(str::to_owned)),
                    ..plain
                }
            }
            (_, plain) => plain,
        }
    }

    fn risky(&self) -> bool {
        true
    }

    fn session(&self, want: &Want) -> Setup {
        let on = |b| !want.off.contains(&b);
        let mut config = json!({
            "developer_instructions": want.brief,
            "tools": { "web_search": on(Builtin::Web) },
            "features": { "multi_agent": on(Builtin::SubAgents), "memories": on(Builtin::Memory) },
            "skills": { "bundled": { "enabled": on(Builtin::Skills) } },
        });
        let mut gaps = vec![Gap::PersonalFiles];
        gaps.extend([Kind::Read, Kind::Search, Kind::Run].map(Gap::AsksNot));
        let policy = ("approval_policy".to_owned(), json!("on-request"));
        config.as_object_mut().map(|c| c.insert(policy.0, policy.1));
        let env = vec![
            ("INITIAL_AGENT_MODE".to_owned(), "read-only".to_owned()),
            ("CODEX_CONFIG".to_owned(), config.to_string()),
        ];
        Setup {
            env,
            brief: Channel::System,
            gaps,
            ..Setup::default()
        }
    }
}

fn defaults() -> Spec {
    Spec {
        name: "codex".into(),
        agent: "codex-acp".into(),
        cheapest: "mini".into(),
        ..Spec::default()
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use shed_catalog::Catalog;

    #[test]
    fn a_persona_gets_its_own_codex_home_with_only_the_owners_sign_in() {
        let dir = crate::scratch::owned(
            std::env::temp_dir().join(format!("cooee-codex-home-{}", std::process::id())),
        );
        fs::remove_dir_all(&dir).ok();
        let (owner, run) = (dir.join("owner"), dir.join("run"));
        let global = owner.join(".codex");
        fs::create_dir_all(&global).unwrap();
        fs::write(global.join("auth.json"), "{\"signed\":true}").unwrap();
        fs::write(global.join("AGENTS.md"), "MARKER: the owner's own instructions").unwrap();
        fs::write(global.join("config.toml"), "[mcp_servers.mail]\ncommand = \"mail\"\n").unwrap();
        let catalog = Catalog::built_in();
        let record = catalog.by_id("codex-acp").unwrap();
        let (var, home) = crate::provider::own_home(record, &owner, &run).unwrap().unwrap();
        assert_eq!((var.as_str(), home.clone()), ("CODEX_HOME", run.join("home")));
        let names: Vec<_> = fs::read_dir(&home).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, ["auth.json"]);
        assert_eq!(fs::read_to_string(home.join("auth.json")).unwrap(), "{\"signed\":true}");
        fs::write(global.join("auth.json"), "{\"refreshed\":true}").unwrap();
        assert_eq!(fs::read_to_string(home.join("auth.json")).unwrap(), "{\"refreshed\":true}");
        assert!(crate::provider::own_home(record, &owner, &run).unwrap().is_some(), "again: same home");
        fs::remove_file(global.join("auth.json")).unwrap();
        assert_eq!(crate::provider::own_home(record, &owner, &dir.join("other")).unwrap(), None);
    }
}
