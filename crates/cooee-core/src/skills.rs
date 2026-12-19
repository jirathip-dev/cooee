//! Skill text helpers; #3 ports the skill library and folders (`shed-skills`).

use std::fmt::Write as _;

/// `old` to `new` as lines: the common head and tail as `  `, the rest `- ` then `+ `.
#[must_use]
pub fn diff(old: &str, new: &str) -> String {
    let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let (a_rest, b_rest) = (
        a.get(head..).unwrap_or_default(),
        b.get(head..).unwrap_or_default(),
    );
    let tail = a_rest
        .iter()
        .rev()
        .zip(b_rest.iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (a_mid, a_tail) = a_rest
        .split_at_checked(a_rest.len() - tail)
        .unwrap_or_default();
    let b_mid = b_rest.get(..b_rest.len() - tail).unwrap_or_default();
    let mut out = String::new();
    let lines = a.iter().take(head).map(|l| ("  ", l));
    let lines = lines
        .chain(a_mid.iter().map(|l| ("- ", l)))
        .chain(b_mid.iter().map(|l| ("+ ", l)))
        .chain(a_tail.iter().map(|l| ("  ", l)));
    for (mark, l) in lines {
        writeln!(out, "{mark}{l}").ok();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_diff_keeps_the_common_head_and_tail_and_marks_the_middle() {
        assert_eq!(
            diff("a\nb\nc\nd\n", "a\nx\ny\nd\n"),
            "  a\n- b\n- c\n+ x\n+ y\n  d\n"
        );
        assert_eq!(diff("same\n", "same\n"), "  same\n");
        assert_eq!(diff("", "new\n"), "+ new\n");
    }
}
