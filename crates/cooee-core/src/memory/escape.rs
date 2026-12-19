//! A note's text on its one line of `memory.md`: a newline is `<br>`, a literal `<br>` is `\<br>`, and the backslashes
//! right before either are doubled, so every text reads back as itself. A line from before this escaping reads the same.

/// `text` for the file; a lone `\r` counts as a newline.
pub(super) fn escape(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let (mut out, mut slashes, mut rest) = (String::new(), 0, text.as_str());
    while let Some(c) = rest.chars().next() {
        let next = if c == '\\' {
            slashes += 1;
            rest = &rest[1..];
            continue;
        } else if c == '\n' {
            (slashes * 2, "<br>", 1)
        } else if rest.starts_with("<br>") {
            (slashes * 2 + 1, "<br>", 4)
        } else {
            (slashes, &rest[..c.len_utf8()], c.len_utf8())
        };
        out.extend(std::iter::repeat_n('\\', next.0));
        out.push_str(next.1);
        rest = &rest[next.2..];
        slashes = 0;
    }
    out.extend(std::iter::repeat_n('\\', slashes));
    out
}

/// The text `escape` wrote `line` from.
pub(super) fn unescape(line: &str) -> String {
    let (mut out, mut slashes, mut rest) = (String::new(), 0, line);
    while let Some(c) = rest.chars().next() {
        let next = if c == '\\' {
            slashes += 1;
            rest = &rest[1..];
            continue;
        } else if rest.starts_with("<br>") {
            let text = if slashes % 2 == 1 { "<br>" } else { "\n" };
            (slashes / 2, text, 4)
        } else {
            (slashes, &rest[..c.len_utf8()], c.len_utf8())
        };
        out.extend(std::iter::repeat_n('\\', next.0));
        out.push_str(next.1);
        rest = &rest[next.2..];
        slashes = 0;
    }
    out.extend(std::iter::repeat_n('\\', slashes));
    out
}
