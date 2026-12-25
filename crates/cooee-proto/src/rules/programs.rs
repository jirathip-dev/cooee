use super::{
    ansi::ansi,
    reach::{commands, reached, said},
};

const LEADS: [&str; 32] = [
    "if",
    "then",
    "else",
    "elif",
    "do",
    "while",
    "until",
    "!",
    "time",
    "eval",
    "exec",
    "builtin",
    "command",
    "env",
    "nohup",
    "nice",
    "timeout",
    "gtimeout",
    "xargs",
    "stdbuf",
    "caffeinate",
    "sudo",
    "doas",
    "npx",
    "bunx",
    "pnpx",
    "uvx",
    "export",
    "local",
    "declare",
    "readonly",
    "noglob",
];

const VALUED: [&str; 14] = [
    "-u",
    "-s",
    "-k",
    "-n",
    "-I",
    "-P",
    "-L",
    "-d",
    "-E",
    "-S",
    "-C",
    "--unset",
    "--signal",
    "--kill-after",
];

const RUNNERS: [(&str, &[&str]); 7] = [
    ("npm", &["exec", "x"]),
    ("pnpm", &["dlx", "exec"]),
    ("yarn", &["dlx", "exec"]),
    ("bun", &["x"]),
    ("uv", &["run"]),
    ("pipx", &["run"]),
    ("poetry", &["run"]),
];

const FINDS: [&str; 4] = ["-exec", "-execdir", "-ok", "-okdir"];

const SHELLS: [&str; 14] = [
    "sh", "bash", "zsh", "dash", "ksh", "fish", "eval", "watch", "trap", "parallel", "su", "tmux",
    "screen", "script",
];

const TAKES_CODE: [&str; 6] = ["python", "python3", "node", "perl", "ruby", "php"];

pub(super) fn base(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

fn named(word: &str) -> &str {
    base(word).split('@').next().unwrap_or_default()
}

fn words(command: &str) -> Vec<&str> {
    let words = command.split(' ');
    let words = words.map(|w| w.trim_start_matches(['(', '{']));
    words.filter(|w| !matches!(*w, "" | "}" | ")")).collect()
}

fn lead(words: &[&str]) -> Option<usize> {
    let mut at = 0;
    while let Some(&word) = words.get(at) {
        let next = words.get(at + 1).copied().unwrap_or_default();
        let name = named(word);
        let runs = RUNNERS.iter().find(|(p, _)| *p == name);
        at += match name {
            _ if VALUED.contains(&word) => 2,
            _ if word.starts_with('-') || word.contains('=') => 1,
            _ if word.starts_with(|c: char| c.is_ascii_digit()) => 1,
            "command" if matches!(next, "-v" | "-V") => return Some(at),
            _ if LEADS.contains(&name) => 1,
            _ if runs.is_some_and(|(_, subs)| subs.contains(&next)) => 2,
            _ if name.starts_with("python") && next == "-m" => 2,
            _ => return Some(at),
        };
    }
    None
}

pub(super) fn program(command: &str) -> &str {
    let words = words(command);
    let at = lead(&words).and_then(|at| words.get(at));
    at.map_or("", |w| named(w))
}

pub(super) fn programs(line: &str) -> Vec<String> {
    let commands = if runs_text(line) {
        reached(line)
    } else {
        said(line)
    };
    let mut found = Vec::new();
    for command in &commands {
        let words = words(command);
        let opens = |w: &str| FINDS.contains(&w) || w.ends_with("()") || arm(w);
        let after = words.iter().enumerate().filter(|(_, w)| opens(w));
        for start in std::iter::once(0).chain(after.map(|(at, _)| at + 1)) {
            let rest = words.get(start..).unwrap_or_default();
            let at = lead(rest).and_then(|at| rest.get(at));
            found.extend(at.map(|w| named(w).to_owned()));
        }
    }
    found
}

fn arm(word: &str) -> bool {
    word.ends_with(')') && !word.contains('(')
}

pub(super) fn runs_text(line: &str) -> bool {
    let code = |w: &str| matches!(w, "-c" | "-e" | "--eval" | "-p");
    said(line).iter().any(|command| {
        let takes = TAKES_CODE.contains(&program(command)) && command.split(' ').any(code);
        takes || command.split(' ').any(|w| SHELLS.contains(&base(w)))
    })
}

fn expanding(line: &str) -> String {
    let (mut out, mut quoted, mut double) = (String::new(), false, false);
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' if !quoted => out.extend(chars.next().filter(|&n| n != '$')),
            '\'' if !double => quoted = !quoted,
            '"' if !quoted => double = !double,
            '$' if quoted => {}
            '$' if !double && chars.as_str().starts_with('\'') => {
                let (text, rest) = ansi(chars.as_str().get(1..).unwrap_or_default());
                out.push_str(&text.replace('$', ""));
                chars = rest.chars();
            }
            c => out.push(c),
        }
    }
    out
}

fn variable(rest: &str) -> Option<(&str, bool)> {
    let braced = rest.strip_prefix('{');
    let rest = braced.unwrap_or(rest);
    let letter = |c: char| c == '_' || c.is_ascii_alphanumeric();
    let end = rest.find(|c| !letter(c)).unwrap_or(rest.len());
    let name = rest.get(..end).filter(|n| is_name(n))?;
    let plain = braced.is_none() || rest.get(end..).is_some_and(|r| r.starts_with('}'));
    Some((name, plain))
}

fn is_name(word: &str) -> bool {
    word.starts_with(|c: char| c == '_' || c.is_ascii_alphabetic())
        && word.chars().all(|c| c == '_' || c.is_ascii_alphanumeric())
}

fn set_in(commands: &[String]) -> Vec<&str> {
    let mut names = vec!["PWD"];
    for command in commands {
        let words = words(command);
        let first = words.iter().position(|w| !LEADS.contains(w));
        let words = words.get(first.unwrap_or(0)..).unwrap_or_default();
        let sets = words
            .iter()
            .map(|w| w.split_once('=').map(|(name, _)| name));
        let set: Option<Vec<&str>> = sets.map(|name| name.filter(|n| is_name(n))).collect();
        match words {
            ["for" | "select", name, ..] => names.push(name),
            _ => names.extend(set.unwrap_or_default()),
        }
    }
    names.retain(|n| *n != "HOME");
    names
}

pub(super) fn fills_in(line: &str) -> bool {
    let line = if runs_text(line) {
        line.to_owned()
    } else {
        expanding(line)
    };
    let commands = commands(&line);
    let set = set_in(&commands);
    let shows = !line.contains(['|', '>', '<']);
    commands.iter().any(|command| {
        let harmless = match program(command) {
            "echo" | "printf" => shows,
            "[" | "[[" | "test" => true,
            _ => false,
        };
        let mut used = command.split('$').skip(1).filter_map(variable);
        !harmless && used.any(|(name, plain)| !plain || !set.contains(&name))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_is_found_past_keywords_wrappers_and_their_options() {
        for line in [
            "if true; then gh pr merge 5; fi",
            "for p in a b; do gh pr merge $p; done",
            "! gh pr merge 5",
            "env -u GITHUB_TOKEN gh pr merge 5",
            "A=1 timeout -s KILL 30 /opt/homebrew/bin/gh pr merge 5",
            "xargs -I % gh pr merge %",
            r"find . -name x -exec gh pr merge {} \;",
            "eval gh pr merge 5",
            "npx -y gh@latest pr merge",
            "pnpm dlx gh pr merge",
            "python3 -m gh upload",
            "bash -c \"cd x && gh pr merge\"",
            "f() { gh pr merge; }; f",
            "case x in x) gh pr merge;; esac",
            "'gh' pr merge",
        ] {
            assert!(programs(line).contains(&"gh".to_owned()), "{line}");
        }
        for line in [
            "grep -rn \"gh\" src",
            "rg 'gh pr' src",
            "command -v gh",
            "git commit -m \"use gh; not curl\"",
            "echo gh",
        ] {
            assert!(!programs(line).contains(&"gh".to_owned()), "{line}");
        }
    }

    #[test]
    fn a_variable_counts_only_where_the_shell_fills_in_one_the_line_didnt_set() {
        for line in [
            "cat $HOME/.ssh/id",
            "cat \"${DIR}/id\"",
            "echo $HOME/.ssh/id | xargs cat",
            "sh -c 'cat $HOME/.ssh/id'",
            "HOME=x; cat $HOME/id",
            "x=a; cat ${x:-/etc}/hosts",
        ] {
            assert!(fills_in(line), "{line}");
        }
        for line in [
            "for f in src/*.rs; do wc -l \"$f\"; done",
            "awk '{print $NF}' a.txt",
            "[ \"$x\" = \"y\" ]",
            "echo $HOME",
            "x=src; ls ${x}",
            "echo \\$HOME | cat",
            "ls $1",
        ] {
            assert!(!fills_in(line), "{line}");
        }
    }
}
