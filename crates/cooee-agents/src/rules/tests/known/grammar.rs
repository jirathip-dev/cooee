use std::path::Path;

use super::{act, wrong};
use crate::{action::Kind, rules::runs_alone};

const PLAIN: &[&str] = &[
    "ls",
    "ls -la src/a.rs",
    "cat a && ls src; pwd | wc -l",
    "cd src && make 2>&1 | tail -5",
    "git log --format=%h -5 a@b:c,d+e",
    "cargo test 2>/dev/null",
    "ls >/dev/null 2>&1; pwd",
];

const QUOTED: &[&str] = &[
    "grep 'a $x `ls` \\ ! {b} ~ # * ? [c] <d> (e) & | ;' src",
    "grep \"a 'b' {c} ~ # * ? [d] <e> (f) & | ; = ^\" src",
    "echo a'b c'\"d e\"f",
    "echo ''",
];

const GLOBS: &[&str] = &[
    "ls ./*.rs",
    "ls src/*.rs src/**/a?.rs",
    "wc -l .github/workflows/*",
    "ls a_b-c.d/?/*",
];

const OUTSIDE: &[&str] = &[
    "",
    " ",
    ";",
    "ls;",
    "ls ;; pwd",
    "ls &&",
    "| ls",
    "ls && | pwd",
    "ls || pwd",
    "ls & pwd",
    "ls &",
    "ls |& cat",
    "ls\npwd",
    "ls\n",
    "ls\tsrc",
    "ls \\\nsrc",
    "ls 'src",
    "ls \"src",
    "ls \"$x\"",
    "ls \"`x`\"",
    "ls \"a\\b\"",
    "ls \"a!b\"",
    "ls > a",
    "ls >a",
    "ls >> a",
    "ls < a",
    "ls 2> /dev/null",
    "ls > /dev/null",
    "ls 1>/dev/null",
    "ls 2>/dev/nullx",
    "ls 2>/dev/null/x",
    "ls 2>&12",
    "ls 2>&1x",
    "ls 2>&1 2>a",
    "ls a>/dev/null",
    "ls &>/dev/null",
    ">/dev/null",
    "ls 1>&2",
    "ls =cat",
    "ls ''=cat",
    "ls \"=\"cat",
    "x=a",
    "x=a ls",
    "'x'=a ls",
    "ls *",
    "ls *.rs",
    "ls a*",
    "ls */a",
    "ls ?/a",
    "ls /*",
    "ls -*/a",
    "ls ../*",
    "ls src/../*",
    "ls src/.*",
    "ls ./.?/a",
    "ls ./*/../a",
    "ls 'a b'/*",
    "ls a=b/*",
    "ls a:b/*",
    "ls ./*'a'",
    "ls caf\u{e9}",
    "ls 'caf\u{e9}'",
    "ls\u{a0}src",
    "cd",
    "cd -",
    "cd +1",
    "cd -1",
    "cd ''",
    "cd a b",
    "cd src/*",
    "cd src | ls",
    "ls | cd src",
];

const ENDS: &str = ";|&'\"*?";

fn reads(line: &str) -> bool {
    runs_alone(&act(Kind::Run, line), Path::new("/w"), &|_, _| true)
}

fn with(line: &str, at: usize, more: &str) -> String {
    let (before, after) = line.split_at(at);
    format!("{before}{more}{after}")
}

#[test]
fn a_simple_line_is_read_and_any_other_asks_even_when_every_command_is_saved() {
    for lines in [PLAIN, QUOTED, GLOBS] {
        for line in lines {
            assert!(reads(line), "{line}");
        }
    }
    for line in OUTSIDE {
        assert!(!reads(line), "{line:?}");
    }
}

#[test]
fn a_character_outside_the_grammar_asks_wherever_it_stands() {
    let known = |c: char| c.is_ascii_alphanumeric() || "_./:=@%+,- ".contains(c);
    let ascii = (0..=127).map(char::from);
    let odd = ascii.filter(|&c| !known(c) && !ENDS.contains(c));
    let wide = [
        '\u{85}', '\u{a0}', '\u{e9}', '\u{200b}', '\u{2028}', '\u{ff1b}',
    ];
    for c in odd.chain(wide) {
        for line in PLAIN {
            for at in 0..=line.len() {
                let line = with(line, at, &c.to_string());
                assert!(!reads(&line), "{line:?}");
            }
        }
    }
    for c in (0..32).chain([127]).map(char::from).chain(wide) {
        for quote in ['\'', '"'] {
            let line = format!("grep {quote}a{c}b{quote} src");
            assert!(!reads(&line), "{line:?}");
        }
    }
    for c in ['$', '`', '\\', '!'] {
        let line = format!("grep \"a{c}b\" src");
        assert!(!reads(&line), "{line:?}");
    }
}

#[test]
fn a_word_outside_the_grammar_asks_wherever_it_stands() {
    let odd = [
        "$x", "${x}", "$(ls)", "`ls`", "$((1))", "~", "~/a", "{a,b}", "a\\ b", "<a", "<<A", "<<<a",
        ">a", ">>a", ">&2", "2>a", "<(ls)", "&", "||", "|&", "!", "#", "(", ")", "{", "}", "[",
        "]", "[a]", "=a", "*", "?", "*.rs", "a*", ".*/a", "^a", "'a", "\"a", "\"$x\"",
    ];
    for line in PLAIN {
        let gaps = line.match_indices(' ').map(|(at, _)| at);
        for at in gaps.chain([0, line.len()]) {
            for word in odd {
                let line = with(line, at, &format!(" {word} "));
                assert!(!reads(&line), "{line:?}");
            }
        }
    }
}

#[test]
fn a_command_that_runs_or_loops_another_asks() {
    let mut lines = Vec::new();
    for lead in [
        "time",
        "env",
        "nice",
        "nohup",
        "timeout 5",
        "command",
        "builtin",
        "exec",
        "eval",
        "xargs",
        "sudo",
        "noglob",
        "nocorrect",
        "-",
        "if",
        "then",
        "do",
        "while",
        "until",
        "for i in a",
        "case a in",
        "function",
        "coproc",
        "repeat 2",
        "select x in",
        "env A=b",
        "find . -exec",
        "stdbuf -o0",
        "caffeinate",
        "source",
        ".",
        "trap",
        "bash -c",
        "sh -lc",
        "zsh",
    ] {
        lines.push(format!("{lead} ls"));
        lines.push(format!("{lead} 'ls'"));
        lines.push(format!("pwd | {lead} ls"));
        lines.push(format!("{lead} ls; done"));
    }
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    assert_eq!(wrong(&lines, true), Vec::<String>::new());
}

#[test]
fn a_line_longer_than_4_kb_asks() {
    let line = |len: usize| format!("echo {}", "a".repeat(len - 5));
    assert!(reads(&line(4096)));
    assert!(!reads(&line(4097)));
}
