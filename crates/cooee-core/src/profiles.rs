use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::agents::{self, Agent};

/// One agent profile.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    /// Its name: lowercase letters, digits and `-`.
    pub name: String,
    /// What the picker and the thread's header show.
    pub label: String,
    /// The ACP agent (`shed agents` id).
    pub agent: String,
    /// Its provider's account (none: the provider's default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// The folder its threads work in (a root or inside one; none: the one picked).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<PathBuf>,
    /// A file sent before the first message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instructions: Option<PathBuf>,
    /// An agent settings file (its hooks are the profile's guard), passed through the provider's `settings` variable; an agent without one can't start the profile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<PathBuf>,
    /// Variables for the agent: plain text (a `{thread}` in it is the thread's id), or `secret:<NAME>`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// The MCP servers it picks from the registry (`[[mcp]]`: `server`, and `tools`, none for all; #56).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mcp: Vec<crate::mcp::Pick>,
    /// shed's approval policy: `ask` (shed's default), `allow` or `deny`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<String>,
    /// The agents its chats may continue on at a usage limit (#76), in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fallback: Vec<agents::Seat>,
    /// Not offered nor started (its guard can't be proven); `why` says why.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// Why it is hidden.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub why: String,
    /// Its avatar in the sidebar (#86): an image (`https://…` or `data:image/…`), or a sprite of the theme's (`s-<id>` in its `sprites.svg`); none: its initials.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    /// What it is for (#802).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purpose: Option<agents::route::Purpose>,
    /// How Chief reaches it (#802); none: hand-off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<agents::route::Mode>,
}

impl Profile {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let all: serde_json::Value = toml::from_str(text).ok()?;
        let whole = cooee_proto::unknown_keys::<Self>(all).is_ok_and(|k| k.is_empty());
        toml::from_str(text).ok().filter(|_| whole)
    }

    /// Checks its name, then what [`agents::check`] checks; an error names the key, never the value.
    pub fn check(&self) -> Result<(), String> {
        if !agents::is_id(&self.name) {
            return Err("profile: `name` must be lowercase letters, digits and -".to_owned());
        }
        agents::check(&self.clone().into_agent(String::new()))
            .map_err(|e| format!("profile {}: {e}", self.name))
    }

    pub(crate) fn rooted(mut self, base: &Path) -> Self {
        let paths = [&mut self.instructions, &mut self.settings, &mut self.folder];
        for p in paths.into_iter().flatten() {
            *p = agents::whole(p, base);
        }
        self
    }

    pub(crate) fn into_agent(self, instructions: String) -> Agent {
        Agent {
            name: self.label,
            agent: self.agent,
            avatar: self.avatar,
            folder: self
                .folder
                .map_or_else(String::new, |f| f.display().to_string()),
            instructions,
            account: self.account,
            settings: self.settings,
            env: self.env,
            mcp: self.mcp,
            policy: self.policy,
            fallback: self.fallback,
            purpose: self.purpose,
            mode: self.mode,
            ..Agent::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn profile(text: &str) -> Profile {
        toml::from_str(&format!(
            "name = \"p\"\nlabel = \"P\"\nagent = \"a\"\n{text}"
        ))
        .unwrap()
    }

    #[test]
    fn a_secret_inline_or_a_bad_policy_is_refused_naming_the_key_only() {
        assert_eq!(
            profile("env = { A = \"x\", B = \"secret:B_1\" }\npolicy = \"allow\"").check(),
            Ok(())
        );
        let token = format!("sk{}", "a1".repeat(12));
        let e = profile(&format!("env = {{ TOKEN = \"{token}\" }}"))
            .check()
            .unwrap_err();
        assert!(e.contains("env TOKEN") && !e.contains(&token), "{e}");
        assert!(profile("env = { A = \"secret:../x\" }").check().is_err());
        assert!(profile("env = { \"A B\" = \"x\" }").check().is_err());
        assert!(profile("policy = \"yolo\"").check().is_err());
        assert!(profile("").check().is_ok());
        assert!(profile("env = { T = \"{thread}\" }").check().is_ok());
        for ok in ["https://x/a.png", "data:image/png;base64,AA", "idle"] {
            assert!(profile(&format!("avatar = {ok:?}")).check().is_ok(), "{ok}");
        }
        for bad in [
            "/a.png",
            "javascript:alert(1)",
            "http://x/a.png",
            "",
            "Idle",
        ] {
            assert!(
                profile(&format!("avatar = {bad:?}")).check().is_err(),
                "{bad}"
            );
        }
        let own = "name = \"p\"\nlabel = \"P\"\nagent = \"a\"\n";
        let pick = "[[mcp]]\nserver = \"gh\"\n";
        assert!(Profile::parse(&format!("{own}{pick}tools = [\"read\"]")).is_some());
        assert!(Profile::parse(&format!("{own}hooks = 1")).is_none());
        assert!(Profile::parse(&format!("{own}{pick}tool = [\"read\"]")).is_none());
    }

    #[test]
    fn secrets_are_read_from_their_files_and_plain_values_kept() {
        let data = crate::scratch::owned(
            std::env::temp_dir().join(format!("cooee-profile-env-{}", std::process::id())),
        );
        fs::create_dir_all(data.join("secrets")).unwrap();
        crate::write_private(&data.join("secrets/S"), b"s3cret\n").unwrap();
        let p = profile("env = { A = \"x\", B = \"secret:S\" }");
        let (plain, secret) = crate::agents::env(&p.into_agent(String::new()), &data).unwrap();
        assert_eq!(plain, [("A".to_owned(), "x".to_owned())]);
        assert_eq!(secret, [("B".to_owned(), "s3cret".to_owned())]);
        let e = crate::agents::env(
            &profile("env = { B = \"secret:NONE\" }").into_agent(String::new()),
            &data,
        )
        .unwrap_err();
        assert!(e.contains("secret NONE"), "{e}");
        fs::remove_dir_all(&data).unwrap();
    }
}
