use super::reach::{reached_in, said};

pub(super) const LEADS: &str = "if then else elif do while until ! time eval exec builtin command env nohup nice timeout \
    gtimeout xargs stdbuf sudo doas export local declare readonly";

const VALUED: &str = "-u -s -k -n -I -P -L -d -E -S -C --unset --signal --kill-after";

const KEEPS_WORDS: &str = "echo printf grep egrep fgrep rg ag ls cat head tail less wc cd pushd mkdir touch cp mv \
    ln chmod test [ [[ git cargo make diff sort uniq sed awk jq yq tr cut tee file stat du \
    find which type command whereis man for case select return tree basename dirname \
    realpath ps pgrep tar zip rustfmt swift xcodebuild";

const RUNS: [&str; 4] = ["-exec", "-execdir", "-ok", "-okdir"];

const SHELLS: &str = "sh bash zsh dash ksh fish eval watch trap parallel su tmux screen script";

const TAKES_CODE: [&str; 6] = ["python", "node", "perl", "ruby", "php", "osascript"];

const READS: &str = "read done fi true column rev base64 shasum md5 pbcopy";

const RUNS_INPUT: [&str; 2] = ["swift", "make"];

const MOST_STARTS: usize = 64;

const NEAR: usize = 3;

pub(super) fn among(list: &str, word: &str) -> bool {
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

pub(super) fn split(command: &str) -> Vec<String> {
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

pub(super) fn program(command: &str) -> String {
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
        commands.iter().any(|words| self.in_command(words)) || runs && self.in_code(line)
    }

    fn in_code(&self, line: &str) -> bool {
        let words = line.replace(['\'', '"', ',', '[', ']', '(', ')'], " ");
        words.split(['\n', ';']).map(split).any(|words| {
            words.iter().enumerate().any(|(at, word)| {
                let verbs = self.verbs.iter().filter(|(p, _)| p == word);
                let near = words.iter().skip(at + 1).take(NEAR);
                let mut near = near.map(String::as_str);
                verbs.into_iter().any(|(_, v)| near.any(|w| v.contains(&w)))
            })
        })
    }

    fn in_quotes(&self, word: &str) -> bool {
        reached_in(word).iter().map(|c| split(c)).any(|words| {
            let at = lead(&words).and_then(|at| words.get(at..));
            let found = at.and_then(<[String]>::split_first);
            found.is_some_and(|(program, rest)| self.does(named(program), rest))
        })
    }

    fn in_command(&self, words: &[String]) -> bool {
        let after = words.iter().enumerate();
        let after = after.filter(|(_, w)| RUNS.contains(&w.as_str()));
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
                let quoted = |w: &String| w.contains(char::is_whitespace);
                let runner = !among(KEEPS_WORDS, program);
                self.does(program, rest)
                    || runner && self.any_of(rest)
                    || runner && rest.iter().any(|w| quoted(w) && self.in_quotes(w))
            })
    }
}

fn code(word: &str) -> bool {
    let name = base(word).trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    TAKES_CODE.contains(&name)
}

pub(super) fn only_reads(line: &str) -> bool {
    let reads = |words: Vec<String>| {
        let words = bare(words);
        let program = lead(&words).and_then(|at| words.get(at));
        let hands = words.iter().any(|w| named(w) == "xargs");
        let reads = |p: &str| among(READS, p) || among(KEEPS_WORDS, p) && !RUNS_INPUT.contains(&p);
        !hands && program.is_none_or(|p| reads(named(p)))
    };
    said(line).into_iter().all(reads)
}

pub(super) fn has_shell(line: &str) -> bool {
    let shell = |w: &String| among(SHELLS, base(w));
    said(line).iter().flatten().any(shell)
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

#[cfg(test)]
mod tests {
    use super::super::script::script;
    use super::*;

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
}
