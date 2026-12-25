use std::path::Path;

use super::*;
use crate::tool::said;

const FLOOD: &str = "yes noise | head -n 700000";

#[test]
fn a_tail_never_holds_more_than_its_most() {
    let mut tail = Tail::new(5);
    for part in ["ab", "cdefgh", "", "ij"] {
        tail.write_all(part.as_bytes()).unwrap();
        assert!(tail.held.len() <= 5);
    }
    assert_eq!(Vec::from(tail.held), b"fghij");
}

#[test]
fn a_program_that_floods_both_streams_gives_back_only_its_last_words() {
    let run = |end: &str| {
        let script = format!("{FLOOD} >&2; {FLOOD}; {end}");
        said(Path::new("/bin/sh"), &["-c", &script], b"", REASON)
    };
    let good = run("echo done").unwrap();
    assert!(good.len() <= REASON && good.ends_with("noise\ndone"));
    let bad = run("echo broke >&2; exit 1").unwrap_err();
    assert!(bad.len() <= REASON && bad.ends_with("noise\nbroke"));
}

#[test]
fn what_the_computer_says_cannot_start_a_line_or_drive_a_terminal() {
    let said = "one\r\ncooee: forged\u{1b}[2J\t\u{7}two\n";
    assert_eq!(one_line(said), "one cooee: forged [2J two");
}
