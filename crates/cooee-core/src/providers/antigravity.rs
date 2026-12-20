//! Google Antigravity (`antigravity-acp`), cooee's Gemini provider.

use std::sync::Arc;

use serde_json::json;

use crate::{
    Entry, Provider, Spec,
    action::Kind,
    provider::{Builtin, Channel, Gap, Setup, Want},
};

/// Google Antigravity's ACP server: the brief and its built-ins off through `_meta.antigravity`.
#[derive(Debug)]
pub struct Antigravity(Spec);

pub(crate) const ENTRY: Entry = Entry {
    name: "antigravity",
    defaults,
    build: |s| Arc::new(Antigravity(s)),
};

const OFFABLE: [(Builtin, &[&str]); 2] = [
    (Builtin::Web, &["search_web", "read_url_content"]),
    (Builtin::SubAgents, &["invoke_subagent", "run_workflow"]),
];

const STILL_ON: [Builtin; 2] = [Builtin::Memory, Builtin::Skills];

impl Provider for Antigravity {
    fn spec(&self) -> &Spec {
        &self.0
    }

    fn risky(&self) -> bool {
        true
    }

    fn session(&self, want: &Want) -> Setup {
        let off = |b: &Builtin| want.off.contains(b);
        let disabled: Vec<&str> = (OFFABLE.iter().filter(|(b, _)| off(b)))
            .flat_map(|(_, names)| names.iter().copied())
            .collect();
        let mut gaps = vec![Gap::PersonalFiles];
        gaps.extend(STILL_ON.iter().filter(|b| off(b)).copied().map(Gap::StillOn));
        gaps.extend([Kind::Read, Kind::Search].map(Gap::AsksNot));
        gaps.extend((!off(&Builtin::Web)).then_some(Gap::AsksNot(Kind::Fetch)));
        Setup {
            meta: Some(json!({ "antigravity": {
                "systemPrompt": { "append": want.brief },
                "disabledTools": disabled,
            } })),
            brief: Channel::System,
            gaps,
            ..Setup::default()
        }
    }
}

fn defaults() -> Spec {
    Spec {
        name: "antigravity".into(),
        agent: "antigravity-acp".into(),
        cheapest: "flash".into(),
        ..Spec::default()
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use shed_catalog::Catalog;

    #[test]
    fn a_persona_gets_its_own_antigravity_home_with_only_the_owners_sign_in() {
        let dir = crate::scratch::owned(
            std::env::temp_dir().join(format!("cooee-antigravity-home-{}", std::process::id())),
        );
        fs::remove_dir_all(&dir).ok();
        let (owner, run) = (dir.join("owner"), dir.join("run"));
        let global = owner.join(".gemini");
        fs::create_dir_all(global.join("antigravity-acp")).unwrap();
        fs::write(global.join("antigravity-acp/acp_token.json"), "{\"t\":1}").unwrap();
        fs::write(global.join("GEMINI.md"), "MARKER: the owner's own instructions").unwrap();
        fs::write(global.join("settings.json"), "{\"mcpServers\":{\"mail\":{}}}").unwrap();
        let catalog = Catalog::built_in();
        let record = catalog.by_id("antigravity-acp").unwrap();
        let (var, home) = crate::provider::own_home(record, &owner, &run).unwrap().unwrap();
        assert_eq!((var.as_str(), home.clone()), ("GEMINI_HOME", run.join("home")));
        let names: Vec<_> = fs::read_dir(&home).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, ["antigravity-acp"]);
        let token = home.join("antigravity-acp/acp_token.json");
        assert_eq!(fs::read_to_string(token).unwrap(), "{\"t\":1}");
        assert_eq!(fs::read_dir(home.join("antigravity-acp")).unwrap().count(), 1);
    }
}
