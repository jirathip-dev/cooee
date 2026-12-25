use super::{
    programs::{runs_text, takes_code},
    reach::hides,
};

pub(super) struct Script {
    pub(super) text: String,
    pub(super) runs: bool,
}

struct Here<'a> {
    ends: String,
    expands: bool,
    body: Vec<&'a str>,
}

fn delimiter(rest: &str) -> (Here<'_>, &str) {
    let rest = rest.strip_prefix('-').unwrap_or(rest);
    let rest = rest.trim_start_matches([' ', '\t']);
    let over = |c: char| c.is_whitespace() || ";&|<>()".contains(c);
    let (word, rest) = rest.split_at(rest.find(over).unwrap_or(rest.len()));
    let here = Here {
        ends: word.replace(['\'', '"', '\\'], ""),
        expands: !word.contains(['\'', '"', '\\']),
        body: Vec::new(),
    };
    (here, rest)
}

fn fill<'a>(here: &mut Here<'a>, mut rest: &'a str) -> &'a str {
    while !rest.is_empty() {
        let (line, after) = rest.split_once('\n').unwrap_or((rest, ""));
        rest = after;
        if line.trim_start_matches('\t') == here.ends {
            break;
        }
        here.body.push(line);
    }
    rest
}

pub(super) fn script(line: &str) -> Script {
    let (mut text, mut rest) = (String::new(), line);
    let (mut quote, mut starts) = (None, true);
    let mut heres: Vec<Here<'_>> = Vec::new();
    let mut filled = 0;
    while let Some(c) = rest.chars().next() {
        let after = rest.get(c.len_utf8()..).unwrap_or_default();
        let began = std::mem::replace(&mut starts, c.is_whitespace() || ";&|(".contains(c));
        match (quote, c) {
            (None, '#') if began => {
                rest = rest.find('\n').and_then(|n| rest.get(n..)).unwrap_or("");
                starts = true;
                continue;
            }
            (None, '<') if after.starts_with("<<") => {
                text.push_str("<<<");
                rest = after.get(2..).unwrap_or_default();
                continue;
            }
            (None, '<') if after.starts_with('<') => {
                let (here, left) = delimiter(after.get(1..).unwrap_or_default());
                heres.push(here);
                rest = left;
                continue;
            }
            (None, '\n') => {
                rest = after;
                for here in heres.iter_mut().skip(filled) {
                    rest = fill(here, rest);
                }
                filled = heres.len();
                text.push('\n');
                continue;
            }
            (None | Some('"' | '$'), '\\') => {
                text.push(c);
                let next = after.chars().next();
                text.extend(next);
                rest = after.get(next.map_or(0, char::len_utf8)..).unwrap_or("");
                continue;
            }
            (None, '\'') if text.ends_with('$') => quote = Some('$'),
            (None, '\'' | '"') => quote = Some(c),
            (Some('$'), '\'') => quote = None,
            (Some(open), c) if open == c => quote = None,
            _ => {}
        }
        text.push(c);
        rest = after;
    }
    let mut runs = runs_text(&text);
    let run = !heres.is_empty() && (runs || takes_code(&text));
    for here in heres {
        let body = here.body.join("\n");
        if run || here.expands && hides(&body) {
            text.push('\n');
            text.push_str(&script(&body).text);
        }
    }
    runs |= run;
    Script { text, runs }
}

#[cfg(test)]
mod tests {
    use super::script;

    #[test]
    fn comments_and_the_text_of_a_heredoc_are_left_out_unless_something_runs_it() {
        for (line, text) in [
            ("# Let's go\ngh pr", "\ngh pr"),
            ("ls # it's\nls", "ls \nls"),
            (
                "echo a#b '# c' \"# d\" \\# e",
                "echo a#b '# c' \"# d\" \\# e",
            ),
            ("echo $'it\\'s # x' # y", "echo $'it\\'s # x' "),
            (
                "cat > a <<'EOF'\ndoesn't $(x)\nEOF\ngh pr",
                "cat > a \ngh pr",
            ),
            ("cat <<-A <<B; ls\n1\n\tA\n2\nB\nend", "cat  ; ls\nend"),
            ("cat <<EOF\n$(rm x)\nEOF", "cat \n\n$(rm x)"),
            ("sh <<'EOF'\nrm x # y\nEOF", "sh \n\nrm x "),
            (
                "python3 - <<'EOF'\nrun('gh')\nEOF\nls",
                "python3 - \nls\nrun('gh')",
            ),
            ("cat <<< '# x'", "cat <<< '# x'"),
            ("cat <<EOF\nnever ends", "cat \n"),
        ] {
            assert_eq!(script(line).text, text, "{line}");
        }
    }
}
