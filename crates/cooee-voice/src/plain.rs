//! A reply's inline markdown as the words a voice speaks: emphasis, code and strike marks dropped, a link its text.

/// `markdown`'s inline text: `**bold**`, `*italic*`, `_italic_`, `` `code` `` and `~~struck~~` lose their marks,
/// `[text](url)` keeps its text, and a `\` escape keeps the character it escapes.
#[must_use]
pub fn plain(markdown: &str) -> String {
    let chars: Vec<char> = markdown.chars().collect();
    let mut out = String::with_capacity(markdown.len());
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        let next = chars.get(i + 1).copied();
        match c {
            '\\' if next.is_some_and(|n| n.is_ascii_punctuation()) => {
                out.extend(next);
                i += 2;
                continue;
            }
            '*' | '`' => {}
            '~' if next == Some('~') => i += 1,
            '_' if !flanked(&chars, i) => {}
            '[' => {
                if let Some((text, end)) = link(&chars, i) {
                    out.push_str(&plain(&text));
                    i = end;
                    continue;
                }
                out.push(c);
            }
            c => out.push(c),
        }
        i += 1;
    }
    out
}

fn flanked(chars: &[char], i: usize) -> bool {
    let word = |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric());
    word(i.checked_sub(1).and_then(|p| chars.get(p))) && word(chars.get(i + 1))
}

fn link(chars: &[char], open: usize) -> Option<(String, usize)> {
    let close = open + 1 + chars.get(open + 1..)?.iter().position(|&c| c == ']')?;
    if chars.get(close + 1) != Some(&'(') {
        return None;
    }
    let end = close + 2 + chars.get(close + 2..)?.iter().position(|&c| c == ')')?;
    Some((chars.get(open + 1..close)?.iter().collect(), end + 1))
}
