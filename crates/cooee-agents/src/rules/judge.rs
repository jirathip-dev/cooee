//! A session's verdict on an action: the persona's mode, as its provider can keep it, then its rules.

use std::path::Path;

use super::{Rules, Verdict};
use crate::{Providers, action::Action};

impl Rules {
    /// The verdict on `a` in `folder` in a session of ACP agent `agent` for a persona with old `policy`: its mode, [`Asks::Risky`](super::Asks::Risky) asking every action where `agent`'s provider can't tell risky ones apart ([`Providers::asks`]), `deny` denying the unmatched, then the rules; `deletes` when ACP calls it a delete.
    #[must_use]
    pub fn judge(
        &self,
        providers: &Providers,
        (agent, policy): (&str, Option<&str>),
        (a, folder): (&Action, &Path),
        deletes: bool,
    ) -> Verdict {
        let asks = providers.asks(agent, self.asks(policy));
        let unmatched = Self::unmatched(asks, policy, (a, folder), deletes);
        self.decide(a, folder, unmatched)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Spec,
        action::Kind,
        rules::{Asks, Effect, Rule},
    };

    fn act(kind: Kind, subject: &str) -> Action {
        Action {
            kind,
            subject: subject.to_owned(),
            folder: None,
            why: None,
        }
    }

    #[test]
    fn risky_asks_everything_on_a_provider_that_cant_tell_and_rules_still_answer_first() {
        let plain = Spec {
            name: "plain".into(),
            agent: "plain-acp".into(),
            ..Spec::default()
        };
        let mut specs = crate::provider::defaults();
        specs.push(plain);
        let providers = Providers::new(&specs);
        let folder = Path::new("/w");
        let read = act(Kind::Read, "src/a.rs");
        let rules = Rules::default();
        let judged = |agent, policy, a: &Action| {
            rules
                .judge(&providers, (agent, policy), (a, folder), false)
                .effect
        };
        assert_eq!(judged("claude-acp", None, &read), Effect::Allow);
        assert_eq!(
            judged("plain-acp", None, &read),
            Effect::Ask,
            "can't tell: asks"
        );
        assert_eq!(
            judged("nobody-acp", None, &read),
            Effect::Ask,
            "no provider: asks"
        );
        assert_eq!(
            judged("plain-acp", Some("allow"), &read),
            Effect::Allow,
            "skip stays skip"
        );
        assert_eq!(judged("claude-acp", Some("deny"), &read), Effect::Deny);
        let mut allow = Rule::parse("allow", "read", "src/*", None).unwrap();
        allow.folder = Some(folder.to_path_buf());
        let with_rule = Rules {
            asks: Some(Asks::Risky),
            rule: vec![allow],
        };
        let v = with_rule.judge(&providers, ("plain-acp", None), (&read, folder), false);
        assert_eq!(v.effect, Effect::Allow, "a rule answers before the mode");
    }
}
