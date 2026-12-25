use std::iter::once;

use super::{ansi::ansi, script::script};

const DEPTH: usize = 3;

/// The commands of `line`, split at `;`, `&`, `|`, `&&`, `||` and newlines; the `&` of a redirect (`2>&1`, `&>`, not `\>&`) isn't one.
#[must_use]
pub fn commands(line: &str) -> Vec<String> {
    parts(&script(line).text)
}

pub(super) fn given_text(line: &str) -> bool {
    script(line).given
}

pub(super) fn parts(line: &str) -> Vec<String> {
    let mut escaped = false;
    let arrow = |c| {
        let held = escaped && matches!(c, '>' | '<');
        escaped = c == '\\' && !escaped;
        (c, held)
    };
    split(&line.chars().map(arrow).collect::<Vec<_>>())
}

type Marked = (char, bool);

fn split(chars: &[Marked]) -> Vec<String> {
    let text = |piece: Vec<Marked>| piece.iter().map(|&(c, _)| c).collect::<String>();
    let parts = pieces(chars).into_iter().map(|p| spaced(&text(p)));
    parts.filter(|p| !p.is_empty()).collect()
}

fn pieces(chars: &[Marked]) -> Vec<Vec<Marked>> {
    let open = |&(c, held): &(char, bool)| (!held).then_some(c);
    let befores = once(None).chain(chars.iter().map(open));
    let afters = chars.iter().skip(1).map(open).chain(once(None));
    let mut parts = vec![Vec::new()];
    for ((&(c, held), before), after) in chars.iter().zip(befores).zip(afters) {
        let redirect = c == '&'
            && before != Some('&')
            && after != Some('&')
            && (matches!(before, Some('>' | '<')) || after == Some('>'));
        if !held && !redirect && matches!(c, ';' | '&' | '|' | '\n') {
            parts.push(Vec::new());
        } else if let Some(part) = parts.last_mut() {
            part.push((c, held));
        }
    }
    parts
}

fn unquoted(line: &str) -> Vec<Marked> {
    let mut out = Vec::new();
    let mut quote = None;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' if quote != Some('\'') => {
                let next = chars.next();
                let kept = quote.is_some() && !matches!(next, Some('$' | '`' | '"' | '\\' | '\n'));
                out.extend(kept.then_some((c, true)));
                out.extend(next.filter(|&n| n != '\n').map(|n| (n, true)));
            }
            '$' if quote.is_none() => {
                let after = chars.as_str().trim_start_matches("\\\n");
                if let Some(quoted) = after.strip_prefix('\'') {
                    let (text, rest) = ansi(quoted);
                    out.extend(text.chars().map(|c| (c, true)));
                    chars = rest.chars();
                } else if let Some(rest) = after.strip_prefix('$') {
                    out.extend([(c, false); 2]);
                    chars = rest.chars();
                } else if !after.starts_with('"') {
                    out.push((c, false));
                }
            }
            '\'' | '"' if quote.is_none() => quote = Some(c),
            '\'' | '"' if quote == Some(c) => quote = None,
            c => out.push((c, quote.is_some())),
        }
    }
    out
}

/// The commands `line` could run, for a deny or ask rule to catch: its quotes and brackets read as edges, its quotes as nothing, and its words as the shell unquotes them (`$'..'` decoded), then as a shell given those would, up to three deep. It expands no variable, glob or brace list.
#[must_use]
pub fn reached(line: &str) -> Vec<String> {
    reached_in(&script(line).text)
}

pub(super) fn reached_in(line: &str) -> Vec<String> {
    let opened = |line: &str| {
        let line = line.replace("$(", " ; ");
        parts(&line.replace(['(', ')', '`', '\'', '"', '{', '}'], ";"))
    };
    let bare = |line: &str| opened(&line.replace("\\\n", "").replace(['\'', '"', '\\'], ""));
    let mut found = vec![opened(line), bare(line)];
    let mut text = line.to_owned();
    for _ in 0..DEPTH {
        let chars = unquoted(&text);
        let inner: String = chars.iter().map(|&(c, _)| c).collect();
        found.extend([split(&chars), bare(&inner)]);
        if inner == text {
            break;
        }
        text = inner;
    }
    let mut readings: Vec<Vec<String>> = Vec::new();
    for reading in found {
        if !readings.contains(&reading) {
            readings.push(reading);
        }
    }
    readings.into_iter().flatten().collect()
}

fn words(piece: &[Marked]) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut arrow = false;
    for &(c, held) in piece {
        let arrows = !held && matches!(c, '>' | '<');
        let ends = !held && c.is_whitespace();
        if ends || arrows && !arrow {
            words.push(String::new());
        }
        arrow = arrows;
        if let Some(word) = words.last_mut().filter(|_| !ends) {
            word.push(c);
        }
    }
    words.retain(|w| !w.is_empty());
    words
}

pub(super) fn said(line: &str) -> Vec<Vec<String>> {
    let mut chars = unquoted(line);
    for c in &mut chars {
        if matches!(c, ('(' | ')', false)) {
            c.0 = ';';
        }
    }
    pieces(&chars).into_iter().map(|p| words(&p)).collect()
}

/// Whether a command `line` hides a command inside it (`$(..)`, backticks, `<(..)`, `>(..)`): no allow rule answers one.
#[must_use]
pub fn hidden(line: &str) -> bool {
    hides(&script(line).text)
}

pub(super) fn hides(line: &str) -> bool {
    ["$(", "`", "<(", ">("].iter().any(|s| line.contains(s))
}

#[must_use]
pub(crate) fn redirects(line: &str) -> Vec<String> {
    let script = script(line);
    let mut found = files(&script.text);
    if script.runs {
        found.extend(reached_in(&script.text).iter().flat_map(|c| files(c)));
    }
    found
}

fn files(line: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut chars = unquoted(line).into_iter().peekable();
    while let Some(c) = chars.next() {
        if !matches!(c, ('>' | '<', false)) {
            continue;
        }
        let edge = |&(c, held): &(char, bool)| {
            !held && (c.is_whitespace() || matches!(c, '>' | '<' | '&' | '|' | '-'))
        };
        while chars.next_if(edge).is_some() {}
        let ends = |&(c, held): &(char, bool)| {
            !held && (c.is_whitespace() || matches!(c, '>' | '<' | '&' | '|' | ';' | ')'))
        };
        let mut file = String::new();
        while let Some((c, _)) = chars.next_if(|c| !ends(c)) {
            file.push(c);
        }
        found.push(file);
    }
    found
}

/// `line` with one space between its words.
#[must_use]
pub fn spaced(line: &str) -> String {
    line.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::{commands, reached, redirects};

    #[test]
    fn the_commands_read_from_a_line_grow_with_it_not_with_its_square() {
        let words = "a ".repeat(50_000);
        for (line, most) in [
            (words.clone(), 3),
            (format!("'{words}'"), 3),
            (format!("$'{words}'"), 4),
            (format!("sh -c \"sh -c '{words}'\""), 8),
            ("$'\\x61' ".repeat(20_000), 4),
            ("$".repeat(100_000), 4),
        ] {
            let read: usize = reached(&line).iter().map(String::len).sum();
            assert!(read <= most * line.len(), "{read} for {}", line.len());
        }
    }

    #[test]
    fn a_redirects_file_is_read_as_the_shell_unquotes_it() {
        for (line, files) in [
            ("cargo test > out.txt 2>&1", vec!["out.txt", "1"]),
            ("a >>'/tmp/my log' <in", vec!["/tmp/my log", "in"]),
            ("a 2>|/tmp/x;b", vec!["/tmp/x"]),
            ("a &>/tmp/x", vec!["/tmp/x"]),
            ("echo '>' \\> x", vec![]),
        ] {
            assert_eq!(redirects(line), files, "{line}");
        }
    }

    #[test]
    fn a_quoted_or_escaped_separator_stays_in_its_command() {
        for line in ["git 'a;b' push", "git \"a;b\" push", "git a\\;b push"] {
            assert!(reached(line).contains(&"git a;b push".to_owned()), "{line}");
        }
    }

    #[test]
    fn an_ansi_c_quote_is_read_as_the_shell_decodes_it() {
        for (quoted, word) in [
            (r"$'\x70ush'", "push"),
            (r"$'\x{70}ush'", "push"),
            (r"$'\160ush'", "push"),
            (r"$'\u0070ush'", "push"),
            (r"$'\U00000070ush'", "push"),
            (r"$'\push'", "push"),
            (r"$'push\0 x'", "push"),
            (r"$'push\c@ x'", "push"),
            (r"$'\xc3\xa9'", "é"),
            (r"$'it\'s'", "it's"),
            (r"$'a\;b'", "a;b"),
            (r"$$'push'", "$$push"),
            (r"\$'push'", "$push"),
            (r"'$'push", "$push"),
            ("$\\\n'push'", "push"),
        ] {
            let line = format!("git {quoted} origin");
            let want = format!("git {word} origin");
            assert!(reached(&line).contains(&want), "{line}");
        }
    }

    #[test]
    fn an_escaped_arrow_makes_no_redirect_of_the_separator_after_it() {
        for (line, count) in [
            (r"echo \>&ls", 2),
            (r"echo \<&ls", 2),
            (r"echo x&\>ls", 2),
            (r"echo \\>&2", 1),
            ("echo x >&2", 1),
            ("echo x 2>&1", 1),
            ("echo x &>out", 1),
        ] {
            assert_eq!(commands(line).len(), count, "{line}");
        }
    }
}
