#[derive(Clone, Copy)]
enum Step {
    Char(char),
    Star,
    Stars,
    Parts,
}

fn steps(p: &str, sep: Option<char>) -> Vec<Step> {
    let mut out = Vec::new();
    let mut chars = p.chars().peekable();
    let mut at_part = true;
    while let Some(c) = chars.next() {
        let starts = std::mem::replace(&mut at_part, Some(c) == sep);
        if c == '\\' && chars.next_if_eq(&'*').is_some() {
            out.push(Step::Char('*'));
        } else if c != '*' {
            out.push(Step::Char(c));
        } else if chars.next_if_eq(&'*').is_none() {
            out.push(Step::Star);
        } else if starts && sep.is_some_and(|d| chars.next_if_eq(&d).is_some()) {
            out.push(Step::Parts);
            at_part = true;
        } else {
            out.push(Step::Stars);
        }
    }
    out
}

pub(super) fn glob(p: &str, s: &str, sep: Option<char>) -> bool {
    tails(p, s, sep).first().copied().unwrap_or(false)
}

pub(super) fn tails(p: &str, s: &str, sep: Option<char>) -> Vec<bool> {
    let s: Vec<char> = s.chars().collect();
    let n = s.len();
    let mut next: Vec<bool> = (0..=n).map(|j| j == n).collect();
    let mut row = vec![false; n + 1];
    for step in steps(p, sep).into_iter().rev() {
        let mut part_end = None;
        for j in (0..=n).rev() {
            let c = s.get(j).copied();
            if c.is_some() && c == sep {
                part_end = Some(j);
            }
            let cell = match step {
                Step::Char(want) => c == Some(want) && next.get(j + 1).copied().unwrap_or(false),
                Step::Star => {
                    next.get(j).copied().unwrap_or(false)
                        || (c.is_some() && c != sep && row.get(j + 1).copied().unwrap_or(false))
                }
                Step::Stars => {
                    next.get(j).copied().unwrap_or(false)
                        || (c.is_some() && row.get(j + 1).copied().unwrap_or(false))
                }
                Step::Parts => {
                    next.get(j).copied().unwrap_or(false)
                        || part_end.is_some_and(|k| row.get(k + 1).copied().unwrap_or(false))
                }
            };
            if let Some(slot) = row.get_mut(j) {
                *slot = cell;
            }
        }
        std::mem::swap(&mut next, &mut row);
    }
    next
}

#[cfg(test)]
mod tests {
    use super::glob;

    #[test]
    fn a_many_star_pattern_against_a_long_miss_ends_fast() {
        let long = "a".repeat(1_000);
        assert!(!glob("*a*a*a*a*a*b", &long, None));
        assert!(glob("*a*a*a*b", &format!("{long}b"), None));
        assert!(!glob("**a**a**a**b", &long, Some('/')));
        assert!(glob("src/**/x.rs", "src/a/b/x.rs", Some('/')));
        assert!(!glob("src/*/x.rs", "src/a/b/x.rs", Some('/')));
    }

    #[test]
    fn stars_keep_their_part_rules() {
        let dirs = Some('/');
        assert!(glob("src/**/x.rs", "src/x.rs", dirs));
        assert!(!glob("src/**/x.rs", "src/ax.rs", dirs));
        assert!(glob("**/x.rs", "a/b/x.rs", dirs));
        assert!(glob("src/**", "src/a/b", dirs));
        assert!(glob("a/*", "a/", dirs));
        assert!(!glob("a/*", "a/b/c", dirs));
        assert!(glob("a*c", "a/b/c", None));
        assert!(glob("**/x", "ab/x", None));
        assert!(glob("é*ö", "éaöö", None));
        assert!(!glob("*.rs", "x.rsx", dirs));
    }

    #[test]
    fn a_very_long_subject_gets_an_answer_not_a_stack_overflow() {
        let long = "a".repeat(2_000_000);
        assert!(glob("*", &long, None));
        assert!(glob("**", &long, Some('/')));
        assert!(!glob("*b", &long, None));
        assert!(glob("a*a", &long, Some('/')));
    }

    #[test]
    fn a_double_star_part_follows_the_given_sep() {
        let colons = Some(':');
        assert!(glob("a:**:z", "a:b:c:z", colons));
        assert!(glob("a:**:z", "a:z", colons));
        assert!(!glob("a:**:z", "a:bz", colons));
        assert!(!glob("a:*:z", "a:b:c:z", colons));
        assert!(!glob("a/**/z", "a/z", colons));
        assert!(glob("a/**/z", "a/b/z", colons));
    }

    #[test]
    fn a_double_star_sep_inside_a_part_keeps_its_sep() {
        let dirs = Some('/');
        assert!(!glob("a**/b", "ab", dirs));
        assert!(glob("a**/b", "a/b", dirs));
        assert!(glob("a**/b", "ax/y/b", dirs));
        assert!(!glob("x/a**/b", "x/ab", dirs));
        assert!(glob("x/**/b", "x/b", dirs));
        assert!(glob("**/**/b", "b", dirs));
    }
}
