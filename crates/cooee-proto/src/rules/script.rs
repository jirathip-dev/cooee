use super::{
    programs::{has_shell, only_reads, runs_text, takes_code},
    reach::hides,
};

const DEPTH: usize = 3;

const MOST: usize = 16;

pub(super) struct Script {
    pub(super) text: String,
    pub(super) runs: bool,
    pub(super) given: bool,
}

struct Here<'a> {
    ends: String,
    expands: bool,
    at: usize,
    body: Vec<&'a str>,
}

fn delimiter(rest: &str, at: usize) -> (Here<'_>, &str) {
    let rest = rest.strip_prefix('-').unwrap_or(rest);
    let rest = rest.trim_start_matches([' ', '\t']);
    let over = |c: char| c.is_whitespace() || ";&|<>()".contains(c);
    let (word, rest) = rest.split_at(rest.find(over).unwrap_or(rest.len()));
    let here = Here {
        ends: word.replace(['\'', '"', '\\'], ""),
        expands: !word.contains(['\'', '"', '\\']),
        at,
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

const MESSAGE: [&str; 9] = [
    "-m",
    "-am",
    "--message",
    "--body",
    "-b",
    "--title",
    "-t",
    "--notes",
    "-n",
];

fn printed<'a>(text: &str, rest: &'a str, ends: &mut bool) -> Option<(Here<'a>, &'a str)> {
    let rest = rest.strip_prefix("$(cat <<").filter(|_| *ends)?;
    *ends = false;
    let before = text.trim_end_matches('"').trim_end_matches([' ', '=']);
    let word = before.rsplit(char::is_whitespace).next()?;
    let (mut here, rest) = delimiter(rest, text.len());
    MESSAGE.contains(&word).then_some(())?;
    let rest = rest.strip_prefix('\n').filter(|_| !here.expands)?;
    let rest = fill(&mut here, rest).trim_start().strip_prefix(')')?;
    *ends = true;
    Some((here, rest))
}

impl Here<'_> {
    fn head<'t>(&self, text: &'t str) -> &'t str {
        let before = text.get(..self.at).and_then(|t| t.rfind('\n'));
        let line = text.get(before.map_or(0, |n| n + 1)..).unwrap_or_default();
        line.split_once('\n').map_or(line, |(line, _)| line)
    }

    fn patched(&self) -> String {
        let names = self.body.iter().filter(|l| l.starts_with("*** "));
        let names = names.filter_map(|l| l.split_once(": "));
        names.map(|(_, path)| path).collect::<Vec<_>>().join("\n")
    }

    fn told(&self, text: &str, runs: bool, depth: usize) -> (String, bool) {
        let (head, body) = (self.head(text), self.body.join("\n"));
        if head.trim_start().starts_with("apply_patch") {
            let run = (self.expands && hides(&body)).then(|| read(&body, depth).text);
            let texts = [self.patched(), run.unwrap_or_default()];
            (texts.join("\n"), false)
        } else if takes_code(head) || !only_reads(head) && !has_shell(head) {
            (body, true)
        } else if runs || takes_code(text) || !only_reads(head) {
            (read(&body, depth).text, true)
        } else if self.expands && hides(&body) {
            (read(&body, depth).text, false)
        } else {
            (String::new(), false)
        }
    }
}

pub(super) fn script(line: &str) -> Script {
    read(line, DEPTH)
}

fn read(line: &str, depth: usize) -> Script {
    let Some(depth) = depth.checked_sub(1) else {
        return Script {
            text: line.to_owned(),
            runs: true,
            given: true,
        };
    };
    let (mut text, heres) = apart(line);
    let mut runs = runs_text(&text);
    let few = heres.len() <= MOST;
    let told = heres.iter().map(|h| {
        if few {
            h.told(&text, runs, depth)
        } else {
            (h.body.join("\n"), true)
        }
    });
    let told: Vec<(String, bool)> = told.collect();
    for (body, run) in told.into_iter().filter(|(body, _)| !body.is_empty()) {
        text.push('\n');
        text.push_str(&body);
        runs |= run;
    }
    Script {
        text,
        runs,
        given: !heres.is_empty(),
    }
}

fn apart(line: &str) -> (String, Vec<Here<'_>>) {
    let (mut text, mut rest) = (String::new(), line);
    let (mut quote, mut starts) = (None, true);
    let mut heres: Vec<Here<'_>> = Vec::new();
    let mut waiting = Vec::new();
    let mut ends = true;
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
                let (here, left) = delimiter(after.get(1..).unwrap_or_default(), text.len());
                waiting.push(here);
                rest = left;
                continue;
            }
            (None | Some('"'), '$') if let Some((here, left)) = printed(&text, rest, &mut ends) => {
                text.push('_');
                heres.push(here);
                rest = left;
                continue;
            }
            (None, '\n') => {
                rest = after;
                for here in &mut waiting {
                    rest = fill(here, rest);
                }
                heres.append(&mut waiting);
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
        if (quote, c) != (None, '\n') {
            rest = after;
        }
    }
    heres.append(&mut waiting);
    (text, heres)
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
