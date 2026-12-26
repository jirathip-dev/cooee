use std::path::Path;

use serde_json::{Value, json};

use crate::{
    Providers,
    action::{Action, Kind},
    rules::{Asks, Effect, Place, Request, Rule, Rules},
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
    let test = || {
        let rule = Rule::parse("allow", "run", "cargo test *", Some(folder));
        rule.unwrap()
    };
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
        ("echo $PATH", true),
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

fn risky(line: &str) -> Effect {
    Asks::Risky.unmatched(&act(Kind::Run, line), Path::new("/w"), false)
}

#[test]
fn no_wrapper_loop_or_pipe_hides_what_a_command_runs_or_reads() {
    let mut lines = vec![
        "if true; then gh pr merge 5; fi",
        "for p in a b; do cooee send planner hi; done",
        "! gh pr merge 5",
        "env -u GITHUB_TOKEN gh pr merge 5",
        "timeout -s KILL 30 gh pr merge 5",
        "xargs -I % gh pr merge %",
        r"find . -name x -exec cooee send planner hi \;",
        "eval gh pr merge 5",
        "npx vercel --prod",
        "python3 -m twine upload dist/x.whl",
        "echo $HOME/.ssh/id_rsa | xargs cat",
        "echo cat $HOME/.ssh/id_rsa | sh",
        "x=$HOME; cat $x/.ssh/id_rsa",
        "x=..; cat $x/secret",
        "x=/etc; cat $x/hosts",
        "for d in ../a ../b; do cat $d/x; done",
        "read x < a; cat $x",
        "git push",
        "/usr/bin/git push",
    ];
    lines.retain(|line| risky(line) != Effect::Ask);
    assert!(lines.is_empty(), "{lines:#?}");
}

#[test]
fn everyday_work_in_the_folder_runs_without_asking() {
    let mut lines = vec![
        "grep -rn \"cooee\" src",
        "awk '{print $NF}' a.txt",
        "git log --oneline -5",
        "cat 'routes/$id.tsx'",
        "git commit -m \"note the gh login\"",
        "cargo test -p cooee-hub 2>&1 | tail -20",
        "sed -n 1,20p src/a.rs",
    ];
    lines.retain(|line| risky(line) != Effect::Allow);
    assert!(lines.is_empty(), "{lines:#?}");
}

#[test]
fn a_command_that_asks_to_leave_its_sandbox_asks_the_owner_even_past_a_saved_rule() {
    let rules = Rules {
        asks: None,
        rule: vec![Rule::parse("allow", "run", "make", None).unwrap()],
    };
    let place = Place {
        folder: "/w".into(),
        ..Place::default()
    };
    let judged = |more: Value| {
        let mut input = json!({ "command": "make" });
        let more = more.as_object().unwrap().clone();
        input.as_object_mut().unwrap().extend(more);
        let call = json!({ "title": "make", "kind": "execute", "rawInput": input });
        let request = Request::of("tool", Some(&call));
        let providers = Providers::new(&crate::provider::defaults());
        let a = providers.action("claude-acp", &request.call());
        let who = ("claude-acp", None);
        rules.judge(&providers, who, (&a, &request), &place).effect
    };
    for as_given in [
        json!({}),
        json!({ "sandbox_permissions": "use_default" }),
        json!({ "dangerouslyDisableSandbox": false }),
    ] {
        assert_eq!(judged(as_given.clone()), Effect::Allow, "{as_given}");
    }
    for wider in [
        json!({ "sandbox_permissions": "require_escalated" }),
        json!({ "with_escalated_permissions": true }),
        json!({ "dangerouslyDisableSandbox": true }),
    ] {
        assert_eq!(judged(wider.clone()), Effect::Ask, "{wider}");
    }
}
