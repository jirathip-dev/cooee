use std::path::Path;

use super::{act, rule};
use crate::{
    action::Kind,
    rules::{Asks, Effect, Rule, Rules},
};

fn under(mode: Asks, rules: &[Rule], kind: Kind, subject: &str) -> Effect {
    let (a, folder) = (act(kind, subject), Path::new("/w"));
    let rules = Rules {
        asks: None,
        rule: rules.to_vec(),
    };
    rules
        .decide(&a, folder, mode.unmatched(&a, folder, false))
        .effect
}

#[test]
fn a_deny_or_ask_path_rule_holds_however_the_path_is_spelled() {
    let spellings = [
        ".env",
        "./.env",
        "sub/../.env",
        "sub/./../.env",
        ".//.env",
        "../w/.env",
        "/w/sub/../.env",
        "/w/./.env",
    ];
    for effect in [Effect::Deny, Effect::Ask] {
        for kind in [Kind::Read, Kind::Edit, Kind::Search] {
            for pattern in [".env", "./.env", "sub/../.env", "**/.env"] {
                let rules = [rule(Effect::Allow, kind, "**"), rule(effect, kind, pattern)];
                for mode in [Asks::Risky, Asks::Skip] {
                    for path in spellings {
                        let got = under(mode, &rules, kind, path);
                        assert_eq!(got, effect, "{mode:?} {kind:?} {pattern} {path}");
                    }
                    let other = under(mode, &rules, kind, "sub/.env.sample");
                    assert_eq!(other, Effect::Allow, "{mode:?} {kind:?} {pattern}");
                }
            }
        }
    }
}

#[test]
fn a_deny_on_what_a_folder_holds_catches_the_folder_spelled_with_dots() {
    let rules = [rule(Effect::Deny, Kind::Search, "secrets/**")];
    for path in ["secrets/", "secrets/.", "x/../secrets/", "secrets/a/.."] {
        let got = under(Asks::Skip, &rules, Kind::Search, path);
        assert_eq!(got, Effect::Deny, "{path}");
    }
    for path in ["secrets/../src/a.rs", "src/"] {
        let got = under(Asks::Skip, &rules, Kind::Search, path);
        assert_eq!(got, Effect::Allow, "{path}");
    }
}

#[test]
fn an_allow_path_rule_still_refuses_a_parent_step() {
    let rules = [rule(Effect::Allow, Kind::Read, "**")];
    for path in ["sub/../a.rs", "/w/../etc/hosts"] {
        let got = under(Asks::All, &rules, Kind::Read, path);
        assert_eq!(got, Effect::Ask, "{path}");
    }
}

#[test]
fn risky_asks_for_a_quoted_escaped_prefixed_or_wrapped_command() {
    for line in [
        "cat '/etc/passwd'",
        "cat \"/etc/passwd\"",
        "cat /'etc'/passwd",
        "cat \\/etc/passwd",
        "cat '../secret'",
        "cat .\"./secret\"",
        "echo x > \"/tmp/pwn\"",
        "echo x>\"/tmp/pwn\"",
        "echo x>/tmp/pwn",
        "'rm' -rf target",
        "\\rm -rf target",
        "r\"m\" -rf target",
        "r\\\nm -rf target",
        "\"/bin/rm\" file",
        "'curl' example.com",
        "\\curl example.com",
        "'git' push",
        "git 'push' origin",
        "sudo ls",
        "'sudo' ls",
        "FOO=1 sudo chmod 777 target",
        "env sudo bash",
        "env -i FOO=1 sudo bash",
        "sh -c 'rm -rf target'",
        "bash -c 'curl example.com'",
        "bash -c \"cd x && rm y\"",
        "env -S'rm y'",
        "timeout 5 rm y",
        "ls | xargs rm",
        "echo x >&/tmp/pwn",
        "echo x 1>&/tmp/pwn",
        "echo x >& /tmp/pwn",
        "echo x >&\"/tmp/pwn\"",
        "echo x >&../pwn",
        "echo x &>/tmp/pwn",
        "echo x &>>/tmp/pwn",
        "echo x >|/tmp/pwn",
        "cat <&/etc/passwd",
        "git \"a;b\" push",
        "git -c 'x=a|b' push",
        "git -c x=a\\;b push",
        "git -C \"a (b)\" push",
    ] {
        let got = under(Asks::Risky, &[], Kind::Run, line);
        assert_eq!(got, Effect::Ask, "{line}");
    }
}

#[test]
fn risky_asks_for_a_dollar_quoted_command_or_an_escaped_url() {
    for line in [
        "r'm' -rf x",
        "r$'m' -rf x",
        "r$\"m\" -rf x",
        "$'rm' -rf x",
        "git pu$'sh'",
        "git pu$\"sh\"",
        "cu$'rl' example.com",
        "cu$\"rl\" example.com",
        "r$\\\n'm' -rf x",
        "$'\\x72m' -rf x",
        "$'\\162\\155' -rf x",
        "$'\\u0072m' -rf x",
        "$'rm\\0z' -rf x",
        "$'\\sudo' ls",
        "cat $'\\x2fetc/passwd'",
        "sh -c \"r$'m' x\"",
        "sh -c \"r\\$'m' x\"",
        "sh -c \"r\\$'\\\\x6d' x\"",
        "sh -c 'r$'\\''\\x6d'\\'' x'",
        "sh -c r\\$\\'\\\\x6d\\'\\ x",
        "sh -c 'cd y; r$'\\''\\x6d'\\'' x'",
        "sh -c \"sh -c 'r\\$'\\\\''\\\\x6d'\\\\'' x'\"",
        "sh -c $'ls\\nrm x'",
        "sh -c $'ls\\tx;rm\\tx'",
        "echo $$'a\\' ; rm x",
        "sh -c \"\\rm y\" 'x$' z",
        "open https:/\\/evil.com",
        "open https:'//evil.com'",
        "open $'https:\\x2f/evil.com'",
    ] {
        let got = under(Asks::Risky, &[], Kind::Run, line);
        assert_eq!(got, Effect::Ask, "{line}");
    }
}

#[test]
fn risky_still_runs_plain_quoted_and_wrapped_commands() {
    for line in [
        "git commit -m 'close the gap'",
        "cat 'src/a b.rs' \"/w/src/a.rs\"",
        "sh -c 'cargo test'",
        "FOO=1 env BAR=2 cargo test 2>&1",
        "cargo test > /dev/null 2>/dev/null",
        "cargo test &> \"/dev/null\"",
        "cargo test >&/dev/null",
        "cargo test >&out.log 2>&1",
        "git \"a;b\" status",
        "git diff main..HEAD",
        "grep $'\\t' src/a.rs",
        "printf '%s\\n' \"$HOME\" $'a\\nb'",
        "git commit -m $'it\\'s done'",
        "echo $\"hi\" '$'",
        "cat sub/../src/a.rs",
    ] {
        let got = under(Asks::Risky, &[], Kind::Run, line);
        assert_eq!(got, Effect::Allow, "{line}");
    }
}

#[test]
fn a_deny_command_rule_catches_a_quoted_or_escaped_spelling() {
    let rules = [rule(Effect::Deny, Kind::Run, "cargo publish *")];
    for line in [
        "\\cargo publish",
        "'cargo' publish --dry-run",
        "cargo 'publish'",
        "c\"arg\"o publish",
        "sh -c '\\cargo publish'",
    ] {
        let got = under(Asks::Skip, &rules, Kind::Run, line);
        assert_eq!(got, Effect::Deny, "{line}");
    }
}

#[test]
fn a_deny_command_rule_catches_a_dollar_quoted_spelling() {
    let rules = ["rm *", "git push *"].map(|p| rule(Effect::Deny, Kind::Run, p));
    for line in [
        "r'm' -rf x",
        "r$'m' -rf x",
        "r$\"m\" -rf x",
        "git pu$'sh'",
        "git pu$\"sh\" origin",
        "$'\\x72m' -rf x",
        "env $'\\162m' x",
        "$'git\\x20push'",
        "sh -c 'r$'\\''\\x6d'\\'' x'",
        "sh -c $'ls\\ngit push'",
    ] {
        let got = under(Asks::Skip, &rules, Kind::Run, line);
        assert_eq!(got, Effect::Deny, "{line}");
    }
    for line in ["cu$'rl' example.com", "echo $'\\x72un'", "git $'status'"] {
        let got = under(Asks::Skip, &rules, Kind::Run, line);
        assert_eq!(got, Effect::Allow, "{line}");
    }
}

#[test]
fn an_allow_command_rule_answers_no_second_command_after_an_escaped_arrow() {
    let rules = [rule(Effect::Allow, Kind::Run, "echo *")];
    for (line, effect) in [
        ("echo \\>&rm -rf x", Effect::Ask),
        ("echo \\<&rm -rf x", Effect::Ask),
        ("echo x >&2", Effect::Allow),
    ] {
        let got = under(Asks::All, &rules, Kind::Run, line);
        assert_eq!(got, effect, "{line}");
    }
}

#[test]
fn a_deny_command_rule_catches_a_command_with_a_quoted_separator() {
    let rules = [rule(Effect::Deny, Kind::Run, "git * push*")];
    for line in [
        "git \"a;b\" push",
        "git -c 'x=a && b' push origin",
        "git -c x=a\\|b push",
        "env git \"a;b\" push",
    ] {
        let got = under(Asks::Skip, &rules, Kind::Run, line);
        assert_eq!(got, Effect::Deny, "{line}");
    }
}

#[test]
fn a_very_long_quoted_command_still_gets_the_right_answer() {
    let long = format!("echo '{}'", "a ".repeat(10_000));
    let rules = [rule(Effect::Deny, Kind::Run, "cargo publish *")];
    for (tail, effect) in [
        ("", Effect::Allow),
        ("; rm y", Effect::Ask),
        ("; cargo publish", Effect::Deny),
    ] {
        let got = under(Asks::Risky, &rules, Kind::Run, &format!("{long}{tail}"));
        assert_eq!(got, effect, "{tail}");
    }
}
