/// `text` without its Markdown marks, for a one-line preview: a table's row reads as its cells, and code fences go.
#[must_use]
pub fn plain(text: &str) -> String {
    let lines = text.lines().filter_map(line);
    lines.collect::<Vec<_>>().join("\n")
}

fn line(line: &str) -> Option<String> {
    let line = line.trim();
    if line.starts_with("```") {
        return None;
    }
    if let Some(row) = line.strip_prefix('|') {
        let cells = row.trim_end_matches('|').split('|').map(str::trim);
        let cells: Vec<&str> = cells.filter(|c| !c.is_empty()).collect();
        let rule = |c: &&str| c.chars().all(|c| matches!(c, '-' | ':'));
        return (!cells.iter().all(rule)).then(|| unmarked(&cells.join(" · ")));
    }
    let title = line.trim_start_matches('#');
    let line = if title.starts_with(' ') { title } else { line };
    let item = line.strip_prefix("- ").or_else(|| line.strip_prefix("* "));
    Some(unmarked(item.unwrap_or(line).trim()))
}

fn unmarked(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(['*', '`']) {
        let (before, from) = rest.split_at(at);
        out.push_str(before);
        let mark = ["**", "*", "`"].into_iter().find(|m| from.starts_with(m));
        let mark = mark.unwrap_or_default();
        let after = from.strip_prefix(mark).unwrap_or_default();
        let opens = !out.chars().next_back().is_some_and(char::is_alphanumeric);
        let inner = after.split_once(mark).filter(|(inner, _)| {
            opens && !inner.is_empty() && (mark == "`" || inner.trim() == *inner)
        });
        if let Some((inner, next)) = inner {
            let code = mark == "`";
            out.push_str(&if code {
                inner.to_owned()
            } else {
                unmarked(inner)
            });
            rest = next;
        } else {
            out.push_str(mark);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_preview_has_the_words_and_not_their_marks() {
        for (said, want) in [
            (
                "The **9:20** is *quicker*, see `ls *.rs`",
                "The 9:20 is quicker, see ls *.rs",
            ),
            ("## Friday\n- **Leave** at 9", "Friday\nLeave at 9"),
            (
                "| Ferry | Leaves |\n|---|:--|\n| **Fast** | 9:20 |",
                "Ferry · Leaves\nFast · 9:20",
            ),
            ("Run\n```sh\nls\n```", "Run\nls"),
            ("**All *of* it**", "All of it"),
        ] {
            assert_eq!(plain(said), want);
        }
    }

    #[test]
    fn a_star_or_hash_that_marks_nothing_stays() {
        for said in [
            "2 * 3 * 4",
            "5*3 and 2*2",
            "crates/**/x.rs",
            "#118 is done",
            "50% **",
            "it`s",
        ] {
            assert_eq!(plain(said), said);
        }
    }
}
