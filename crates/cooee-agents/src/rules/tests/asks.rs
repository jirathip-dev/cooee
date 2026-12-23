use std::path::Path;

use crate::{
    action::{Action, Kind},
    rules::{Asks, Effect, Rule, Rules},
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
fn each_mode_asks_or_runs_a_plain_command_an_outside_write_a_network_call_an_rm_and_a_push() {
    let folder = Path::new("/w");
    let cases = [
        (act(Kind::Run, "cargo test -p export"), false),
        (act(Kind::Read, "src/a.rs"), false),
        (act(Kind::Edit, "/w/src/a.rs"), false),
        (act(Kind::Edit, "/etc/hosts"), true),
        (act(Kind::Edit, "src/../../etc/hosts"), true),
        (act(Kind::Run, "echo hi > /tmp/x"), true),
        (act(Kind::Run, "cat ../secret"), true),
        (act(Kind::Fetch, "https://docs.rs/csv"), true),
        (act(Kind::Run, "curl -s example.com"), true),
        (act(Kind::Run, "cargo build && wget x.io/a"), true),
        (act(Kind::Run, "rm -rf target"), true),
        (act(Kind::Run, "/bin/rm a.txt"), true),
        (act(Kind::Run, "git push origin main"), true),
        (act(Kind::Run, "git -C . push"), true),
        (act(Kind::Run, "git status"), false),
        (act(Kind::Run, "ls $(cat x)"), true),
    ];
    let rules = Rules::default();
    for (a, risky) in cases {
        for (mode, effect) in [
            (Asks::All, Effect::Ask),
            (Asks::Skip, Effect::Allow),
            (Asks::Risky, if risky { Effect::Ask } else { Effect::Allow }),
        ] {
            let got = rules.decide(&a, folder, mode.unmatched(&a, folder, false));
            assert_eq!(got.effect, effect, "{mode:?} {a:?}");
        }
    }
    let away = Action {
        folder: Some("/elsewhere".to_owned()),
        ..act(Kind::Run, "make")
    };
    assert_eq!(Asks::Risky.unmatched(&away, folder, false), Effect::Ask);
    let gone = act(Kind::Edit, "/w/a.rs");
    assert_eq!(Asks::Risky.unmatched(&gone, folder, true), Effect::Ask);
    assert_eq!(
        Asks::Risky.unmatched(&gone, Path::new(""), false),
        Effect::Ask
    );
}

#[test]
fn always_allow_and_deny_rules_answer_before_every_mode() {
    let folder = Path::new("/w");
    let rule = |effect: &str, pattern: &str| {
        let mut r = Rule::parse(effect, "run", pattern, None).unwrap();
        r.folder = Some(folder.to_path_buf());
        r
    };
    let rules = Rules {
        asks: None,
        rule: vec![rule("allow", "git push *"), rule("deny", "cargo publish *")],
    };
    for mode in [Asks::All, Asks::Risky, Asks::Skip] {
        let decide = |line: &str| {
            let a = act(Kind::Run, line);
            rules
                .decide(&a, folder, mode.unmatched(&a, folder, false))
                .effect
        };
        assert_eq!(decide("git push origin x"), Effect::Allow, "{mode:?}");
        assert_eq!(decide("cargo publish --dry-run"), Effect::Deny, "{mode:?}");
    }
}
