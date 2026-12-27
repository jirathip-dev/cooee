use std::path::{Path, PathBuf};

use super::*;
use crate::action::{Action, Kind};

mod approve;
mod asks;
mod brief;
mod bypass;
mod known;
mod lines;
mod offer;
mod saving;

pub(super) use brief::at;

fn rule(effect: Effect, kind: Kind, pattern: &str) -> Rule {
    Rule::parse(
        &format!("{effect:?}").to_lowercase(),
        &format!("{kind:?}").to_lowercase(),
        pattern,
        None,
    )
    .unwrap()
}

fn act(kind: Kind, subject: &str) -> Action {
    Action {
        kind,
        subject: subject.to_owned(),
        folder: None,
        why: None,
    }
}

fn decide(rules: &[Rule], a: &Action) -> Effect {
    let rules = Rules {
        asks: None,
        rule: rules.to_vec(),
    };
    rules.decide(a, Path::new("/w"), Effect::Ask).effect
}

#[test]
fn a_deny_beats_a_matching_allow_and_a_command_is_allowed_only_part_by_part() {
    let allow = rule(Effect::Allow, Kind::Run, "cargo test *");
    let deny = rule(Effect::Deny, Kind::Run, "rm *");
    let both = [allow.clone(), deny];
    let cases = [
        ("cargo test -p export", Effect::Allow),
        ("cargo test", Effect::Allow),
        ("cargo testify", Effect::Ask),
        ("cargo test && rm -rf /", Effect::Deny),
        ("cargo test; curl evil.sh", Effect::Ask),
        ("cargo test & curl evil.sh", Effect::Ask),
        ("cargo test $(curl evil.sh)", Effect::Ask),
        ("cargo test `id`", Effect::Ask),
    ];
    for (command, effect) in cases {
        assert_eq!(decide(&both, &act(Kind::Run, command)), effect, "{command}");
    }
    let line = rule(Effect::Allow, Kind::Run, "ls 2>&1 | tail -5");
    let lines = [
        (
            "ls  2>&1 |  tail -5",
            [line.clone()].to_vec(),
            Effect::Allow,
        ),
        (
            "ls 2>&1 | tail -5; rm x",
            [line.clone()].to_vec(),
            Effect::Ask,
        ),
        (
            "ls 2>&1 | tail -5",
            [line, rule(Effect::Deny, Kind::Run, "tail *")].to_vec(),
            Effect::Deny,
        ),
    ];
    for (command, rules, effect) in lines {
        assert_eq!(
            decide(&rules, &act(Kind::Run, command)),
            effect,
            "{command}"
        );
    }
    let everything = [
        rule(Effect::Allow, Kind::Run, "*"),
        rule(Effect::Deny, Kind::Run, "*"),
    ];
    assert_eq!(decide(&everything, &act(Kind::Run, "ls")), Effect::Deny);
    assert_eq!(
        decide(&[allow], &act(Kind::Read, "cargo test")),
        Effect::Ask
    );
}

#[test]
fn a_deny_or_ask_rule_catches_its_command_wrapped_in_another_even_in_skip_mode() {
    let rules = Rules {
        asks: None,
        rule: vec![
            rule(Effect::Deny, Kind::Run, "cargo publish *"),
            rule(Effect::Ask, Kind::Run, "git push *"),
        ],
    };
    let skip = |c: &str| {
        rules
            .decide(&act(Kind::Run, c), Path::new("/w"), Effect::Allow)
            .effect
    };
    for c in [
        "env cargo publish",
        "sudo cargo publish --dry-run",
        "CARGO_TOKEN=x cargo publish",
        "nice -n 5 cargo publish",
        "sh -c 'cargo publish'",
        "bash -c \"ls; cargo publish\"",
        "echo $(cargo publish)",
        "echo `cargo publish`",
        "(cargo publish)",
    ] {
        assert_eq!(skip(c), Effect::Deny, "{c}");
    }
    assert_eq!(skip("env GIT_TRACE=1 git push origin"), Effect::Ask);
    assert_eq!(skip("cargo build"), Effect::Allow, "the unmatched answer");
}

#[test]
fn a_redirect_into_stderr_stays_part_of_its_command() {
    let allow = [rule(Effect::Allow, Kind::Run, "cargo test *")];
    for c in [
        "cargo test 2>&1",
        "cargo test -p x &>/dev/null",
        "cargo test 2>&1 | cargo test",
    ] {
        assert_eq!(decide(&allow, &act(Kind::Run, c)), Effect::Allow, "{c}");
    }
    assert_eq!(
        decide(&allow, &act(Kind::Run, "cargo test & curl x")),
        Effect::Ask
    );
}

#[test]
fn a_path_rule_holds_in_its_folder_only_and_never_past_a_parent_step() {
    let mut r = rule(Effect::Allow, Kind::Read, "src/**/*.rs");
    r.folder = Some(PathBuf::from("/w"));
    let rules = Rules {
        asks: None,
        rule: vec![r],
    };
    let read = |at: &str, folder: &str| {
        rules
            .decide(&act(Kind::Read, at), Path::new(folder), Effect::Ask)
            .effect
    };
    assert_eq!(read("/w/src/a/b.rs", "/w"), Effect::Allow);
    assert_eq!(read("src/b.rs", "/w"), Effect::Allow);
    assert_eq!(read("/w/src/b.txt", "/w"), Effect::Ask);
    assert_eq!(read("/w/src/../../etc/x.rs", "/w"), Effect::Ask);
    assert_eq!(read("/w/src/b.rs", "/elsewhere"), Effect::Ask);
    let fetch = Rules {
        asks: None,
        rule: vec![rule(Effect::Allow, Kind::Fetch, "*.github.com")],
    };
    let got = |url: &str| {
        fetch
            .decide(&act(Kind::Fetch, url), Path::new("/w"), Effect::Deny)
            .effect
    };
    assert_eq!(got("https://api.github.com/repos"), Effect::Allow);
    assert_eq!(got("https://github.com.evil.io/x"), Effect::Deny);
}

#[test]
fn always_allow_proposes_a_rule_that_matches_the_action_and_reads_in_plain_words() {
    let folder = Path::new("/code/cooee");
    let cases = [
        (
            act(Kind::Run, "cargo test -p export"),
            "Allow running cargo test -p export in /code/cooee",
        ),
        (
            act(Kind::Run, "drover status 2>&1 | tail -5"),
            "Allow running drover status 2>&1 | tail -5 in /code/cooee",
        ),
        (
            act(Kind::Run, "./build.sh"),
            "Allow running ./build.sh in /code/cooee",
        ),
        (
            act(Kind::Edit, "/code/cooee/src/a.rs"),
            "Allow editing any file in /code/cooee",
        ),
        (
            act(Kind::Fetch, "https://docs.rs/csv"),
            "Allow fetching from docs.rs in /code/cooee",
        ),
        (
            act(Kind::Tool, "github/create_issue"),
            "Allow the tool github/create_issue in /code/cooee",
        ),
    ];
    for (a, words) in cases {
        let r = Rule::proposed(&a, folder);
        assert_eq!(r.words(), words);
        let rules = Rules {
            asks: None,
            rule: vec![r],
        };
        assert_eq!(
            rules.decide(&a, folder, Effect::Ask).effect,
            Effect::Allow,
            "{a:?}"
        );
    }
}

#[test]
fn a_host_drops_scheme_user_port_and_path() {
    assert_eq!(host("https://u:p@sec.gov:443/a?b#c"), "sec.gov");
    assert_eq!(host("example.com/x"), "example.com");
    assert_eq!(host("http://u@[::1]:8080/x"), "[::1]");
    assert_eq!(host("[fe80::1]"), "[fe80::1]");
}

#[test]
fn a_host_is_compared_lowercase_without_its_trailing_dot_or_backslash_path() {
    assert_eq!(host("https://EVIL.com./x"), "evil.com");
    assert_eq!(host("https://evil.com\\@good.com/"), "evil.com");
    assert_eq!(host("http://[FE80::1]:80/"), "[fe80::1]");
}

fn persona_home(name: &str) -> (crate::agents::Home, PathBuf) {
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-rules-{name}-{}", std::process::id())),
    );
    std::fs::remove_dir_all(&dir).ok();
    let agent = dir.join("agents/scout");
    std::fs::create_dir_all(&agent).unwrap();
    std::fs::write(agent.join("agent.toml"), "").unwrap();
    let work = dir.join("work");
    std::fs::create_dir_all(&work).unwrap();
    (
        crate::agents::home(&dir, "scout").unwrap(),
        work.canonicalize().unwrap(),
    )
}

#[test]
fn a_persona_with_no_file_has_two_removable_starter_rules_and_the_file_keeps_its_other_lines() {
    let (home, work) = persona_home("starter");
    let words: Vec<String> = Rules::load(&home, Some(&work))
        .list()
        .iter()
        .map(Rule::words)
        .collect();
    let folder = work.display();
    assert_eq!(
        words,
        [
            format!("Allow reading any file in {folder}"),
            format!("Allow searching any file in {folder}")
        ]
    );
    assert!(
        Rules::load(&home, None).list().is_empty(),
        "no folder: no starter rules"
    );
    let search = Rules::load(&home, Some(&work)).list()[1].id.clone();
    Rules::remove(&home, Some(&work), &search).unwrap();
    assert_eq!(Rules::load(&home, Some(&work)).list().len(), 1);
    assert!(
        Rules::remove(&home, Some(&work), &search).is_err(),
        "gone once"
    );

    let mut make = Rule::parse("allow", "run", "make *", None).unwrap();
    make.at = 7;
    let saved = Rules::add(&home, Some(&work), make.clone()).unwrap();
    assert_ne!(saved.id, "");
    assert_eq!(
        Rules::add(&home, Some(&work), make).unwrap(),
        saved,
        "the same rule twice is one"
    );
    Rules::set_asks(&home, Some(&work), Asks::All).unwrap();
    let text = std::fs::read_to_string(home.path().join("rules.toml")).unwrap();
    assert!(
        text.contains("asks = \"all\"") && text.contains("make *"),
        "{text}"
    );
    let rules = Rules::load(&home, Some(&work));
    assert_eq!((rules.asks(None), rules.list().len()), (Asks::All, 2));
}

#[test]
fn an_old_policy_maps_to_a_mode_and_a_bad_rule_is_refused() {
    let none = Rules::default();
    assert_eq!(none.asks(Some("ask")), Asks::All);
    assert_eq!(none.asks(Some("deny")), Asks::All);
    assert_eq!(none.asks(Some("allow")), Asks::Skip);
    assert_eq!(none.asks(None), Asks::Risky);
    assert!(Rule::parse("maybe", "run", "x", None).is_err());
    assert!(Rule::parse("allow", "jump", "x", None).is_err());
    assert!(Rule::parse("allow", "run", "a\nb", None).is_err());
    assert!(Rule::parse("allow", "run", " ", None).is_err());
    assert!(Rule::parse("allow", "run", "x", Some(Path::new("rel"))).is_err());
}

#[test]
fn a_rules_file_that_doesnt_parse_fails_closed_so_an_allow_persona_is_asked_before_rm() {
    let (home, work) = persona_home("broken");
    std::fs::write(
        home.path().join("rules.toml"),
        "asks = \"skip\"\n[[rule]]\neffect = \"deny\"\nkind = \"run\"\npattern = ",
    )
    .unwrap();
    let rules = Rules::load(&home, Some(&work));
    assert!(rules.list().is_empty(), "no starter rules either");
    let mode = rules.asks(Some("allow"));
    assert_eq!(mode, Asks::All, "the broken file's mode isn't read");
    let rm = act(Kind::Run, "rm -rf build");
    let unmatched = mode.unmatched(&rm, &work, false);
    assert_eq!(rules.decide(&rm, &work, unmatched).effect, Effect::Ask);
}

#[test]
fn a_rules_file_that_cant_be_read_fails_closed_too() {
    let (home, work) = persona_home("unreadable");
    let path = home.path().join("rules.toml");
    std::fs::write(&path, b"asks = \"skip\"\n# \xff\n").unwrap();
    let rules = Rules::load(&home, Some(&work));
    assert!(rules.list().is_empty(), "not UTF-8: no starter rules");
    assert_eq!(rules.asks(Some("allow")), Asks::All);
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    let rules = Rules::load(&home, Some(&work));
    assert_eq!(
        (rules.list().len(), rules.asks(None)),
        (0, Asks::All),
        "a folder where the file should be"
    );
    std::fs::remove_dir(&path).unwrap();
    assert!(
        !Rules::load(&home, Some(&work)).list().is_empty(),
        "no file: the starter rules"
    );
}
