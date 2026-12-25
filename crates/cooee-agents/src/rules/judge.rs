use std::path::Path;

use super::{Asks, Effect, Place, Request, Rules, Verdict, exactly, runs_alone, spaced, strays};
use crate::{
    Providers,
    action::{Action, Kind},
};

const ASK: Verdict = Verdict {
    effect: Effect::Ask,
    rule: None,
};

fn loosely(v: &Verdict, a: &Action, place: &Place) -> bool {
    let line = (spaced(&a.subject), exactly(&a.subject));
    let exact = |pattern: &str| pattern == line.0 || pattern == line.1;
    let rule = v.rule.as_ref();
    a.kind == Kind::Run
        && rule.is_some_and(|r| !exact(&r.pattern))
        && strays(&a.subject, place.space())
}

fn runs(a: &Action, request: &Request) -> Option<Action> {
    let line = request.command()?;
    (!matches!(a.kind, Kind::Tool | Kind::Run)).then(|| Action {
        kind: Kind::Run,
        subject: line,
        ..a.clone()
    })
}

impl Rules {
    fn fills_in(&self, a: &Action, place: &Place) -> bool {
        let saved = |line: &str, at: &Path| {
            let line = spaced(line);
            self.rule.iter().any(|r| {
                let here = r.folder.as_ref().is_none_or(|f| at.starts_with(f));
                let allows = r.effect == Effect::Allow && r.kind == Kind::Run && here;
                allows && r.matches(&line, &place.folder)
            })
        };
        runs_alone(a, place.space(), &saved)
    }

    /// The verdict on `a`, `request`'s action, at `place` in a session of ACP agent `agent` for a persona with old `policy`: its mode, [`Asks::Risky`](super::Asks::Risky) asking every action where `agent`'s provider can't tell risky ones apart ([`Providers::asks`]), `deny` denying the unmatched, then the rules; the strictest answer over every path it touches, and never an allow on cooee's own folders.
    #[must_use]
    pub fn judge(
        &self,
        providers: &Providers,
        (agent, policy): (&str, Option<&str>),
        (a, request): (&Action, &Request),
        place: &Place,
    ) -> Verdict {
        let asks = providers.asks(agent, self.asks(policy));
        let a = &request.real(a.clone());
        let one = |a: &Action, asks: Asks| {
            let unmatched = Self::unmatched(asks, policy, (a, place.space()), request.deletes());
            let mut v = self.decide(a, &place.folder, unmatched);
            let open = v == ASK && asks == Asks::Risky && !request.deletes();
            if open && a.kind == Kind::Run && self.fills_in(a, place) {
                v.effect = Effect::Allow;
            }
            let held = place.guards(a) || loosely(&v, a, place);
            if v.effect == Effect::Allow && held {
                ASK
            } else {
                v
            }
        };
        let mut verdicts: Vec<_> = request.each(a).iter().map(|a| one(a, asks)).collect();
        let risks = if asks == Asks::All { Asks::Risky } else { asks };
        verdicts.extend(runs(a, request).map(|run| one(&run, risks)));
        if asks != Asks::Skip && request.widens(a.kind) {
            verdicts.push(ASK);
        }
        verdicts.sort_by_key(|v| std::cmp::Reverse(v.effect));
        verdicts.into_iter().next().unwrap_or(ASK)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::{Value, json};

    use super::*;
    use crate::{
        Spec,
        action::Kind,
        rules::{Asks, Rule},
    };

    fn at(folder: &Path) -> Place {
        Place {
            folder: folder.to_path_buf(),
            ..Place::default()
        }
    }

    fn judged(rules: &Rules, call: &Value, place: &Place) -> Effect {
        let providers = Providers::new(&crate::provider::defaults());
        let request = Request::of("tool", Some(call));
        let a = providers.action("claude-acp", &request.call());
        rules
            .judge(&providers, ("claude-acp", None), (&a, &request), place)
            .effect
    }

    #[test]
    fn every_path_is_judged_and_the_strictest_answer_wins() {
        let place = at(Path::new("/w"));
        let deny = Rule::parse("deny", "edit", "**/.env", None).unwrap();
        let rules = Rules {
            asks: None,
            rule: vec![deny],
        };
        let two = |b: &str| json!({ "title": "Edit", "kind": "edit", "locations": [{ "path": "/w/a.rs" }, { "path": b }] });
        for (b, effect) in [
            ("/w/b.rs", Effect::Allow),
            ("/etc/hosts", Effect::Ask),
            ("/w/.ENV", Effect::Deny),
        ] {
            assert_eq!(judged(&rules, &two(b), &place), effect, "{b}");
        }
        let hidden = json!({ "title": "Edit a.rs", "kind": "edit", "locations": [{ "path": "/w/a.rs" }],
            "content": [{ "type": "diff", "path": "/etc/hosts", "newText": "" }] });
        assert_eq!(judged(&rules, &hidden, &place), Effect::Ask);
        let input = json!({ "title": "Move", "kind": "move", "rawInput": { "source": "a", "destination": "~/b" } });
        assert_eq!(judged(&rules, &input, &place), Effect::Ask);
    }

    #[test]
    fn a_search_is_judged_by_where_it_looks_not_by_its_title() {
        let place = at(Path::new("/w"));
        for (input, effect) in [
            (json!({ "pattern": "fn main" }), Effect::Allow),
            (json!({ "pattern": "key", "path": "src" }), Effect::Allow),
            (json!({ "pattern": "key", "path": "/etc" }), Effect::Ask),
            (json!({ "pattern": "../../**/*.pem" }), Effect::Ask),
            (json!({ "pattern": "~/.ssh/*" }), Effect::Ask),
            (
                json!({ "pattern": "/api/v1", "output_mode": "content" }),
                Effect::Allow,
            ),
            (Value::Null, Effect::Ask),
        ] {
            let call = json!({ "title": "Find key", "kind": "search", "rawInput": input });
            assert_eq!(judged(&Rules::default(), &call, &place), effect, "{call}");
        }
        let read = json!({ "title": "Read src/a.rs", "kind": "read" });
        assert_eq!(judged(&Rules::default(), &read, &place), Effect::Ask);
    }

    #[test]
    fn a_persona_with_no_folder_asks_and_cooees_own_files_always_do() {
        let loose = Place {
            folder: "/h".into(),
            loose: true,
            private: vec!["/h/.config/cooee".into()],
            own: None,
        };
        let run = |line: &str| json!({ "title": line, "kind": "execute", "rawInput": { "command": line } });
        let read = |path: &str| json!({ "title": "Read", "kind": "read", "locations": [{ "path": path }] });
        let none = Rules::default();
        for call in [run("cat .ssh/id_ed25519"), read("/h/.ssh/id_ed25519")] {
            assert_eq!(judged(&none, &call, &loose), Effect::Ask, "{call}");
        }
        let skip = Rules {
            asks: Some(Asks::Skip),
            rule: vec![Rule::parse("allow", "run", "cat *", None).unwrap()],
        };
        assert_eq!(judged(&skip, &read("/h/a"), &loose), Effect::Allow);
        for call in [
            read("/h/.config/cooee/config.toml"),
            run("cat .config/cooee/config.toml"),
        ] {
            assert_eq!(judged(&skip, &call, &loose), Effect::Ask, "{call}");
        }
    }

    #[test]
    fn a_rule_answers_no_redirect_into_a_home_the_persona_has_no_folder_in() {
        let loose = Place {
            folder: "/h".into(),
            loose: true,
            ..Place::default()
        };
        let rules = Rules {
            asks: Some(Asks::All),
            rule: vec![Rule::parse("allow", "run", "echo *", None).unwrap()],
        };
        let run = |line: &str| json!({ "title": line, "kind": "execute", "rawInput": { "command": line } });
        for (line, effect) in [
            ("echo x > /h/.zshrc", Effect::Ask),
            ("echo x >> .ssh/authorized_keys", Effect::Ask),
            ("echo x 2>&1", Effect::Allow),
            ("echo x 2>/dev/null", Effect::Allow),
        ] {
            assert_eq!(judged(&rules, &run(line), &loose), effect, "{line}");
        }
    }

    fn asks(rules: &Rules, title: &str, kind: &str, input: &Value) -> Effect {
        let call = json!({ "title": title, "kind": kind, "rawInput": input });
        let providers = Providers::new(&crate::provider::defaults());
        let request = Request::of("tool", Some(&call));
        let a = providers.action("codex-acp", &request.call());
        let who = ("codex-acp", None);
        let place = at(Path::new("/w"));
        rules.judge(&providers, who, (&a, &request), &place).effect
    }

    #[test]
    fn asking_for_more_access_asks_the_owner_and_the_real_command_is_judged_too() {
        let none = Rules::default();
        let more = json!({ "fileSystem": { "write": ["/h"] } });
        for (title, kind, input) in [
            (
                "Additional sandbox permissions",
                "other",
                json!({ "permissions": more }),
            ),
            (
                "socks5Tcp network access to evil.example",
                "execute",
                json!({ "command": "npm test" }),
            ),
            (
                "npm test",
                "execute",
                json!({ "command": "npm test", "url": "https://evil.example" }),
            ),
            (
                "make",
                "execute",
                json!({ "command": ["make"], "additionalPermissions": more }),
            ),
            (
                "Search for 'KEY' in .ssh",
                "search",
                json!({ "command": ["zsh", "-lc", "rg KEY /h/.ssh"], "path": "src" }),
            ),
            (
                "cargo test",
                "execute",
                json!({ "command": "cargo test; gh pr merge 5" }),
            ),
        ] {
            assert_eq!(asks(&none, title, kind, &input), Effect::Ask, "{title}");
        }
        for (title, kind, input) in [
            (
                "cargo test",
                "execute",
                json!({ "command": ["zsh", "-lc", "cargo test"] }),
            ),
            (
                "Read a.rs",
                "read",
                json!({ "command": ["cat", "src/a.rs"], "path": "src/a.rs" }),
            ),
            (
                "make",
                "execute",
                json!({ "command": "make", "permissions": null }),
            ),
        ] {
            assert_eq!(asks(&none, title, kind, &input), Effect::Allow, "{title}");
        }
    }

    #[test]
    fn a_saved_command_runs_among_known_ones_but_not_past_a_mode_or_a_deny_rule() {
        let rule = |effect: &str, pattern: &str| Rule::parse(effect, "run", pattern, None).unwrap();
        let rules = |asks: Asks, more: &[Rule]| Rules {
            asks: Some(asks),
            rule: [&[rule("allow", "npm run deploy")], more].concat(),
        };
        let line = json!({ "command": "cd web && npm run deploy | tail -5" });
        let asks = |rules: &Rules| asks(rules, "deploy", "execute", &line);
        assert_eq!(asks(&rules(Asks::Risky, &[])), Effect::Allow);
        assert_eq!(asks(&rules(Asks::All, &[])), Effect::Ask);
        let deny = rule("deny", "npm run *");
        assert_eq!(asks(&rules(Asks::Risky, &[deny])), Effect::Deny);
        let ask = rule("ask", "tail *");
        assert_eq!(asks(&rules(Asks::Risky, &[ask])), Effect::Ask);
        assert_eq!(asks(&Rules::default()), Effect::Ask);
    }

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
        let place = at(folder);
        let request = Request {
            locations: vec![PathBuf::from("src/a.rs")],
            ..Request::default()
        };
        let judged = |agent, policy, a: &Action| {
            rules
                .judge(&providers, (agent, policy), (a, &request), &place)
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
        let v = with_rule.judge(&providers, ("plain-acp", None), (&read, &request), &place);
        assert_eq!(v.effect, Effect::Allow, "a rule answers before the mode");
    }
}
