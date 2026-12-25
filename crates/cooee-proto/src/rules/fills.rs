use super::{
    ansi::ansi,
    programs::{LEADS, among, program, split},
    reach::parts,
};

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
