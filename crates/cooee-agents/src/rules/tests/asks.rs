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
        assert_eq!(decide("CARGO Publish --dry-run"), Effect::Deny, "{mode:?}");
    }
}

#[test]
fn an_allow_rule_on_a_command_covers_no_file_outside_unless_it_is_that_exact_line() {
    let folder = Path::new("/w");
    let allow = |line: &str| {
        let mut r = Rule::proposed(&act(Kind::Run, line), folder);
        r.id = line.to_owned();
        r
    };
    let decide = |rule: Rule, line: &str| {
        let rules = Rules {
            asks: Some(Asks::All),
            rule: vec![rule],
        };
        rules
            .decide(&act(Kind::Run, line), folder, Effect::Ask)
            .effect
    };
    let test = || allow("cargo test -p a");
    assert_eq!(decide(test(), "cargo test > out.txt 2>&1"), Effect::Allow);
    assert_eq!(decide(test(), "cargo test 2>/dev/null"), Effect::Allow);
    for line in [
        "cargo test > ~/.zshrc",
        "cargo test > '/tmp/x'",
        "cargo test >> $HOME/x",
        "cargo test < ../secret",
        "cargo test > >(tee /tmp/x)",
    ] {
        assert_eq!(decide(test(), line), Effect::Ask, "{line}");
    }
    let line = "cargo test > /tmp/x";
    assert_eq!(decide(allow(line), line), Effect::Allow);
}

#[test]
fn a_command_that_leaves_deletes_publishes_or_drives_cooee_asks() {
    let folder = Path::new("/w");
    for (line, risky) in [
        ("cat $HOME/.ssh/id_ed25519", true),
        ("cat ${HOME}/x", true),
        ("echo $PATH", false),
        ("echo hi > \"$HOME/x\"", true),
        ("awk '{print $1}' a.txt", false),
        ("cd && cat .ssh/id_ed25519", true),
        ("sh -c 'cd; cat .netrc'", true),
        ("cd - && ls", true),
        ("cd src && ls", false),
        ("cd \"my dir\" && ls", false),
        ("find . -name '*.o' -delete", true),
        ("find . -name '*.o'", false),
        ("npm publish", true),
        ("npm test", false),
        ("cargo publish", true),
        ("gh pr merge 4", true),
        ("env X=1 gh pr merge 4", true),
        ("cooee send hi", true),
        ("cargo test -p cooee", false),
        ("make DESTDIR=/usr", true),
        ("tee >(cat)", true),
    ] {
        let want = if risky { Effect::Ask } else { Effect::Allow };
        let got = Asks::Risky.unmatched(&act(Kind::Run, line), folder, false);
        assert_eq!(got, want, "{line}");
    }
}
