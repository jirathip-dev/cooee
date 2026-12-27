const SIDE: usize = 120;

fn unseen(c: char) -> bool {
    let joins_or_turns = matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{180b}'..='\u{180f}'
        | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}'
        | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{fff0}'..='\u{fffb}'
        | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}');
    let blank = matches!(
        c,
        '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{2800}' | '\u{3164}' | '\u{ffa0}'
    );
    let private = matches!(c, '\u{e000}'..='\u{f8ff}' | '\u{f0000}'..='\u{10ffff}');
    c.is_control() || c.is_whitespace() || joins_or_turns || blank || private
}

fn marked(text: &str, reserved: &[char]) -> Vec<String> {
    let mut before = None;
    let mut rest = text.chars().peekable();
    let mut pieces = Vec::new();
    while let Some(c) = rest.next() {
        let beside = [before, rest.peek().copied()];
        let between_words = beside.iter().all(|c| c.is_some_and(|c| !c.is_whitespace()));
        pieces.push(match c {
            '\n' => " ⏎ ".to_owned(),
            '\t' => "⇥".to_owned(),
            ' ' if between_words => " ".to_owned(),
            ' ' => "␣".to_owned(),
            '⏎' | '⇥' | '␣' | '⟨' => code(c),
            c if unseen(c) || reserved.contains(&c) => code(c),
            c => c.to_string(),
        });
        before = Some(c);
    }
    pieces
}

fn code(c: char) -> String {
    format!("⟨U+{:04X}⟩", u32::from(c))
}

fn clipped(pieces: &[String]) -> (String, String) {
    let length = pieces.len();
    if length <= 2 * SIDE {
        return (pieces.concat(), String::new());
    }
    let start: String = pieces.iter().take(SIDE).map(String::as_str).collect();
    let end: String = pieces
        .iter()
        .skip(length - SIDE)
        .map(String::as_str)
        .collect();
    let cut = format!(" ({} of {length} characters shown)", 2 * SIDE);
    (format!("{start}…{end}"), cut)
}

pub(crate) fn plain(text: &str) -> String {
    let (text, cut) = clipped(&marked(text, &[]));
    format!("{text}{cut}")
}

pub(crate) fn quoted<T: AsRef<str>>(texts: &[T]) -> String {
    let each = texts.iter().map(|t| marked(t.as_ref(), &['”']));
    let all: Vec<Vec<String>> = each.collect();
    let (text, cut) = clipped(&all.join(&"”, “".to_owned()));
    format!("“{text}”{cut}")
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn commands_that_differ_only_in_what_is_not_seen_are_shown_apart() {
        let alike = [
            "printf '%s' \\\nnext",
            "printf '%s' \\ \nnext",
            "printf '%s' \\\n next",
            "printf '%s' \\\n\nnext",
            "printf '%s' \\\nnext\n",
            "printf '%s' \\\nnext ",
            " printf '%s' \\\nnext",
            "printf  '%s' \\\nnext",
            "printf\t'%s' \\\nnext",
            "printf\\t'%s' \\\nnext",
            "printf⇥'%s' \\\nnext",
            "printf␣␣'%s' \\\nnext",
            "printf\u{a0}'%s' \\\nnext",
            "printf '%s' \\\r\nnext",
            "printf '%s' \\ ⏎ next",
            "printf '%s' \\⟨U+000A⟩next",
            "printf '%s' \\\nnext\u{feff}",
            "printf '%s' \\\nnext\u{ad}",
            "printf '%s' \\\nnext\u{fe0f}",
            "printf '%s' \\\nnext\u{3164}",
            "printf '%s' \\\nnext\u{e0041}",
        ];
        let shown: BTreeSet<String> = alike.iter().map(|c| quoted(&[c])).collect();
        assert_eq!(shown.len(), alike.len(), "{shown:#?}");
        let plainly: BTreeSet<String> = alike.iter().map(|c| plain(c)).collect();
        assert_eq!(plainly.len(), alike.len(), "{plainly:#?}");
    }

    #[test]
    fn what_is_not_seen_is_written_out_and_words_stay_as_they_are() {
        for (text, shown) in [
            ("git add .", "“git add .”"),
            ("cp a ..", "“cp a ..”"),
            ("echo \"it's\" \\", "“echo \"it's\" \\”"),
            ("เปิดไฟล์นี้ให้ที é", "“เปิดไฟล์นี้ให้ที é”"),
            ("a \\ \nb", "“a \\␣ ⏎ b”"),
            ("if b; then\n  rm\nfi\n", "“if b; then ⏎ ␣␣rm ⏎ fi ⏎ ”"),
            ("ls /tmp/a\u{feff}", "“ls /tmp/a⟨U+FEFF⟩”"),
            ("ls\r\u{202e}rm\ta", "“ls⟨U+000D⟩⟨U+202E⟩rm⇥a”"),
            ("ls” once. “", "“ls⟨U+201D⟩ once. “”"),
        ] {
            assert_eq!(quoted(&[text]), shown);
        }
        assert_eq!(quoted(&["/a, b", "/c"]), "“/a, b”, “/c”");
        assert_eq!(plain("Allow (“make”)"), "Allow (“make”)");
    }

    #[test]
    fn a_long_text_shows_both_ends_and_says_what_it_leaves_out() {
        assert_eq!(quoted(&["é".repeat(240)]), format!("“{}”", "é".repeat(240)));
        let long = format!("make {}\nrm -rf ~/c", "é".repeat(300));
        let (start, end) = ("é".repeat(115), "é".repeat(109));
        assert_eq!(
            quoted(&[long]),
            format!("“make {start}…{end} ⏎ rm -rf ~/c” (240 of 316 characters shown)")
        );
        let hidden = "\u{200b}".repeat(241);
        assert!(plain(&hidden).ends_with("⟨U+200B⟩ (240 of 241 characters shown)"));
    }
}
