use super::reach::said;

pub(super) const LEADS: &str = "if then else elif do while until ! time eval exec builtin command env nohup nice timeout \
    gtimeout xargs stdbuf sudo doas export local declare readonly";

const VALUED: &str = "-u -s -k -n -I -P -L -d -E -S -C --unset --signal --kill-after";

const KEEPS_WORDS: &str = "echo printf grep egrep fgrep rg ag ls cat head tail less wc cd pushd mkdir touch cp mv \
    ln chmod test [ [[ git cargo make diff sort uniq sed awk jq yq tr cut tee file stat du \
    find which type command whereis man for case select return tree basename dirname \
    realpath ps pgrep tar zip rustfmt swift xcodebuild";

const SHELLS: &str = "sh bash zsh dash ksh fish eval watch trap parallel su tmux screen script";

const TAKES_CODE: [&str; 6] = ["python", "node", "perl", "ruby", "php", "osascript"];

const READS: &str = "read done fi true column rev base64 shasum md5 pbcopy";

const RUNS_INPUT: [&str; 2] = ["swift", "make"];

pub(super) fn among(list: &str, word: &str) -> bool {
    list.split(' ').any(|w| w == word)
}

const FOLDERS: [&str; 4] = [
    "/bin/",
    "/usr/bin/",
    "/usr/local/bin/",
    "/opt/homebrew/bin/",
];

pub(super) fn installed(program: &str) -> Option<&str> {
    let name = FOLDERS.iter().find_map(|f| program.strip_prefix(f));
    Some(name.unwrap_or(program)).filter(|name| !name.contains('/'))
}

pub(super) fn base(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

fn named(word: &str) -> &str {
    base(word).split('@').next().unwrap_or_default()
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
