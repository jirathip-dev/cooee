use super::{
    ansi::ansi,
    reach::{parts, reached_in, said},
};

const LEADS: &str = "if then else elif do while until ! time eval exec builtin command env nohup nice timeout \
    gtimeout xargs stdbuf sudo doas export local declare readonly";

const VALUED: &str = "-u -s -k -n -I -P -L -d -E -S -C --unset --signal --kill-after";

const KEEPS_WORDS: &str = "echo printf grep egrep fgrep rg ag ls cat head tail less wc cd pushd mkdir touch cp mv \
    ln chmod test [ [[ git cargo make diff sort uniq sed awk jq yq tr cut tee file stat du \
    find which type command whereis man for case select return tree basename dirname \
    realpath ps pgrep tar zip rustfmt swift xcodebuild";

const RUNS: [&str; 4] = ["-exec", "-execdir", "-ok", "-okdir"];

const SHELLS: &str = "sh bash zsh dash ksh fish eval watch trap parallel su tmux screen script";

const TAKES_CODE: [&str; 6] = ["python", "node", "perl", "ruby", "php", "osascript"];

const MOST_STARTS: usize = 64;

fn among(list: &str, word: &str) -> bool {
    list.split(' ').any(|w| w == word)
}

pub(super) fn base(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

fn named(word: &str) -> &str {
    base(word).split('@').next().unwrap_or_default()
}

fn listed(word: &str) -> &str {
    if word.contains("/bin/") {
        named(word)
    } else {
        word.split('@').next().unwrap_or_default()
    }
}

fn bare(words: Vec<String>) -> Vec<String> {
    let words = words
        .into_iter()
        .map(|w| w.trim_start_matches('(').to_owned());
    let words = words.map(|w| match w.strip_prefix('{') {
        Some(rest) if !w.ends_with('}') => rest.to_owned(),
        _ => w,
    });
    words
        .filter(|w| !matches!(w.as_str(), "" | "}" | ")"))
        .collect()
}

fn split(command: &str) -> Vec<String> {
    bare(command.split(' ').map(str::to_owned).collect())
}

fn lead(words: &[String]) -> Option<usize> {
    let mut at = 0;
    while let Some(word) = words.get(at).map(String::as_str) {
        let next = words.get(at + 1).map_or("", String::as_str);
        at += match named(word) {
            _ if among(VALUED, word) || matches!(word, ">" | "<" | ">>") => 2,
            _ if word.starts_with(['-', '>', '<']) || word.contains('=') => 1,
            _ if word.starts_with(|c: char| c.is_ascii_digit()) => 1,
            "command" if matches!(next, "-v" | "-V") => return Some(at),
            name if among(LEADS, name) => 1,
            _ => return Some(at),
        };
    }
    None
}

fn program(command: &str) -> String {
    let words = split(command);
    let at = lead(&words).and_then(|at| words.get(at));
    at.map_or_else(String::new, |w| named(w).to_owned())
}

pub(super) struct Acts<'a> {
    pub(super) reaches: &'a [&'a str],
    pub(super) verbs: &'a [(&'a str, &'a [&'a str])],
}

impl Acts<'_> {
    fn does(&self, program: &str, rest: &[String]) -> bool {
        let verbs = self.verbs.iter().find(|(p, _)| *p == program);
        let says = |v: &&str| rest.iter().any(|w| w == v);
        program.starts_with('$')
            || self.reaches.contains(&program)
            || verbs.is_some_and(|(_, verbs)| verbs.iter().any(says))
    }

    fn any_of(&self, words: &[String]) -> bool {
        let first = |p: &str| words.iter().position(|w| listed(w) == p);
        self.reaches.iter().any(|p| first(p).is_some())
            || self.verbs.iter().any(|(p, _)| {
                let rest = first(p).and_then(|at| words.get(at..));
                rest.is_some_and(|rest| self.does(p, rest))
            })
    }

    pub(super) fn in_line(&self, line: &str, runs: bool) -> bool {
        let mut commands: Vec<Vec<String>> = said(line).into_iter().map(bare).collect();
        if runs {
            commands.extend(reached_in(line).iter().map(|c| split(c)));
        }
        commands.iter().any(|words| self.in_command(words))
    }

    fn in_command(&self, words: &[String]) -> bool {
        let opens = |w: &str| RUNS.contains(&w) || arm(w);
        let after = words.iter().enumerate().filter(|(_, w)| opens(w));
        let starts: Vec<usize> = std::iter::once(0)
            .chain(after.map(|(at, _)| at + 1))
            .take(MOST_STARTS + 1)
            .collect();
        starts.len() > MOST_STARTS
            || starts.into_iter().any(|start| {
                let rest = words.get(start..).unwrap_or_default();
                let Some((program, rest)) = lead(rest)
                    .and_then(|at| rest.get(at..))
                    .and_then(<[String]>::split_first)
                else {
                    return false;
                };
                let program = named(program);
                self.does(program, rest) || !among(KEEPS_WORDS, program) && self.any_of(rest)
            })
    }
}

fn arm(word: &str) -> bool {
    word.ends_with(')') && !word.contains('(')
}

fn code(word: &str) -> bool {
    let name = base(word).trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    TAKES_CODE.contains(&name)
}

pub(super) fn takes_code(line: &str) -> bool {
    said(line).iter().flatten().any(|w| code(w))
}

pub(super) fn runs_text(line: &str) -> bool {
    let flag = |w: &String| {
        let short = w.starts_with('-') && !w.starts_with("--");
        short && w.ends_with(['c', 'e', 'p']) || w.starts_with("-c") || w.starts_with("--eval")
    };
    said(line).iter().any(|words| {
        let has = |name: &str| words.iter().any(|w| w == name);
        let any = |start: &str| words.iter().any(|w| w.starts_with(start));
        words.iter().any(|w| among(SHELLS, base(w)))
            || words.iter().any(|w| code(w)) && words.iter().any(flag)
            || has("env") && (any("-S") || any("--split-string"))
            || has("git")
                && (any("--exec") || has("-x") || has("foreach") || has("bisect") || any("alias."))
            || any("system(")
            || words.iter().any(|w| w.contains("system("))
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
            c if (quoted || double) && (c.is_whitespace() || ";&|<>".contains(c)) => out.push('_'),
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
    let ends = |r: &str| r.starts_with(['}', '%', '#']);
    let plain = braced.is_none() || rest.get(end..).is_some_and(ends);
    Some((name, plain))
}

fn is_name(word: &str) -> bool {
    word.starts_with(|c: char| c == '_' || c.is_ascii_alphabetic())
        && word.chars().all(|c| c == '_' || c.is_ascii_alphanumeric())
}

fn sets(command: &str) -> Vec<String> {
    let words = split(command);
    let first = words.iter().position(|w| !among(LEADS, w));
    let words = words.get(first.unwrap_or(0)..).unwrap_or_default();
    let name = |w: &String| w.split_once('=').map(|(name, _)| name.to_owned());
    let set: Option<Vec<String>> = words
        .iter()
        .map(|w| name(w).filter(|n| is_name(n)))
        .collect();
    match words {
        [each, name, ..] if matches!(each.as_str(), "for" | "select") => vec![name.clone()],
        _ => set.unwrap_or_default(),
    }
}

pub(super) fn fills_in(line: &str, runs: bool) -> bool {
    let line = if runs {
        line.to_owned()
    } else {
        expanding(line)
    };
    let shows = !line.contains(['|', '>', '<']);
    let mut set = vec!["PWD".to_owned()];
    parts(&line).iter().any(|command| {
        let harmless = match program(command).as_str() {
            "echo" | "printf" => shows,
            "[" | "[[" | "test" => true,
            _ => false,
        };
        let mut used = command.split('$').skip(1).filter_map(variable);
        let unset = used.any(|(name, plain)| !plain || !set.iter().any(|s| s == name));
        let new = sets(command).into_iter().filter(|n| n != "HOME");
        set.extend(new);
        !harmless && unset
    })
}

#[cfg(test)]
mod tests {
    use super::super::script::script;
    use super::*;

    fn fills(line: &str) -> bool {
        let script = script(line);
        fills_in(&script.text, script.runs)
    }

    fn runs_gh(line: &str) -> bool {
        let script = script(line);
        let acts = Acts {
            reaches: &["gh"],
            verbs: &[("git", &["push"])],
        };
        acts.in_line(&script.text, script.runs)
    }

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
            assert!(runs_gh(line), "{line}");
        }
        for line in [
            "grep -rn \"gh\" src",
            "rg 'gh pr' src",
            "command -v gh",
            "git commit -m \"use gh; not curl\"",
            "echo gh",
        ] {
            assert!(!runs_gh(line), "{line}");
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
            assert!(fills(line), "{line}");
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
            assert!(!fills(line), "{line}");
        }
    }
}
