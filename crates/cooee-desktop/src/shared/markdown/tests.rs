use super::*;

fn plain(text: &str) -> Span {
    Span {
        text: text.into(),
        bold: false,
        italic: false,
        code: false,
    }
}

#[test]
fn inline_marks_become_spans() {
    let s = spans("Q3 revenue was **$4.1M**, the deck *agrees* with `10-Q`.");
    assert_eq!(s[0], plain("Q3 revenue was "));
    assert_eq!((s[1].text.as_str(), s[1].bold), ("$4.1M", true));
    assert_eq!((s[3].text.as_str(), s[3].italic), ("agrees", true));
    assert_eq!((s[5].text.as_str(), s[5].code), ("10-Q", true));
    assert_eq!(s.last().unwrap(), &plain("."));
}

#[test]
fn snake_case_and_an_unclosed_tick_stay_plain_and_unicode_is_safe() {
    assert_eq!(spans("a `b file_name"), vec![plain("a `b file_name")]);
    assert_eq!(
        spans("é**ü**"),
        vec![
            plain("é"),
            Span {
                text: "ü".into(),
                bold: true,
                italic: false,
                code: false
            }
        ]
    );
}

#[test]
fn blocks_split_on_fences_tables_headings_and_bullets() {
    let text = "## Sum\nIntro line\nsecond\n\n```sql\nselect 1\nfrom t;\n```\n| q | rev |\n|---|---|\n| Q3 | 4.1 |\n- one\n- two";
    let b = parse(text);
    assert_eq!(b[0], Block::Heading(vec![plain("Sum")]));
    assert_eq!(b[1], Block::Paragraph(vec![plain("Intro line\nsecond")]));
    assert_eq!(
        b[2],
        Block::Code {
            lang: "sql".into(),
            text: "select 1\nfrom t;".into()
        }
    );
    assert_eq!(
        b[3],
        Block::Table(vec![
            vec!["q".into(), "rev".into()],
            vec!["Q3".into(), "4.1".into()]
        ])
    );
    assert_eq!(b[4], Block::Bullet(vec![plain("one")]));
    assert_eq!(b.len(), 6);
}

#[test]
fn a_streaming_fence_is_code_so_far() {
    let b = parse("Look:\n```rust\nfn main() {");
    assert_eq!(
        b[1],
        Block::Code {
            lang: "rust".into(),
            text: "fn main() {".into()
        }
    );
}

#[test]
fn text_shares_a_bubble_and_a_table_or_code_has_its_own() {
    let blocks = parse("One\n\nTwo\n\n|a|\n|-|\n|b|\n\n- Three\n\n```\nx\n```");
    let sizes: Vec<_> = bubbles(&blocks).map(<[Block]>::len).collect();
    assert_eq!(sizes, [2, 1, 1, 1]);
}
