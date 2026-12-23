//! One rule: parsed from the owner's words, proposed by Always allow, read back in plain words and matched.

use std::path::{Component, Path, PathBuf};

use serde::Deserialize as _;

use super::{Effect, Rule, host};
use crate::action::{Action, Kind};

fn expand_home(folder: &Path) -> PathBuf {
    let home = crate::env_var("HOME")
        .map(PathBuf::from)
        .filter(|h| h.is_absolute());
    match (folder.strip_prefix("~"), home) {
        (Ok(rest), Some(home)) => home.join(rest),
        _ => folder.to_path_buf(),
    }
}

impl Rule {
    /// A rule from the owner's words, checked: `effect` and `kind` by name, a one-line pattern, an absolute folder (`~` expands against `$HOME`).
    pub fn parse(
        effect: &str,
        kind: &str,
        pattern: &str,
        folder: Option<&Path>,
    ) -> Result<Self, String> {
        let word = |w: &str| serde_json::Value::String(w.to_owned());
        let effect = Effect::deserialize(word(effect))
            .map_err(|_| format!("no effect {effect:?}: allow, ask or deny"))?;
        let kind = Kind::deserialize(word(kind)).map_err(|_| format!("no kind {kind:?}"))?;
        let pattern = pattern.trim();
        if pattern.is_empty() || pattern.contains('\n') {
            return Err("a rule needs a one-line pattern".to_owned());
        }
        let folder = folder.map(expand_home);
        if folder.as_deref().is_some_and(Path::is_relative) {
            return Err("a rule's folder is an absolute path".to_owned());
        }
        Ok(Self {
            id: String::new(),
            effect,
            kind,
            pattern: pattern.to_owned(),
            folder,
            by: String::new(),
            at: 0,
        })
    }

    /// What Always allow saves for `a` in `folder`: a command's words and `*` or the line, a folder, a host or itself.
    #[must_use]
    pub fn proposed(a: &Action, folder: &Path) -> Self {
        let pattern = match a.kind {
            Kind::Read | Kind::Edit | Kind::Search => "**".to_owned(),
            Kind::Fetch => host(&a.subject),
            Kind::Run if commands(&a.subject).len() > 1 => spaced(&a.subject),
            Kind::Run => {
                let first = commands(&a.subject).into_iter().next().unwrap_or_default();
                let plain = |w: &&str| !w.starts_with('-') && !w.contains(['/', '.']);
                let lead: Vec<&str> = first.split(' ').take_while(plain).collect();
                if lead.is_empty() || lead.len() == first.split(' ').count() {
                    first
                } else {
                    format!("{} *", lead.join(" "))
                }
            }
            Kind::Tool | Kind::Other => a.subject.clone(),
        };
        Self {
            id: String::new(),
            effect: Effect::Allow,
            kind: a.kind,
            pattern,
            folder: Some(folder.to_path_buf()),
            by: String::new(),
            at: 0,
        }
    }

    /// The rule in plain words: `Allow running cargo test … in /code/cooee`.
    #[must_use]
    pub fn words(&self) -> String {
        let effect = match self.effect {
            Effect::Allow => "Allow",
            Effect::Ask => "Ask before",
            Effect::Deny => "Deny",
        };
        format!("{effect} {}", self.what())
    }

    /// What it is about, without its effect: `running cargo test … in /code/cooee`.
    #[must_use]
    pub fn what(&self) -> String {
        let verb = match self.kind {
            Kind::Read => "reading",
            Kind::Edit => "editing",
            Kind::Run => "running",
            Kind::Search => "searching",
            Kind::Fetch => "fetching from",
            Kind::Tool => "the tool",
            Kind::Other => "",
        };
        let pattern = match (self.kind, self.pattern.as_str()) {
            (Kind::Read | Kind::Edit | Kind::Search, "**") => "any file".to_owned(),
            (Kind::Run, p) => p
                .strip_suffix(" *")
                .map_or_else(|| p.to_owned(), |p| format!("{p} …")),
            (_, p) => p.to_owned(),
        };
        let place = self.folder.as_ref().map(|f| format!(" in {}", f.display()));
        format!("{verb} {pattern}{}", place.unwrap_or_default())
            .trim()
            .to_owned()
    }

    /// Whether it is about `subject`, an action's in space `folder`.
    #[must_use]
    pub fn matches(&self, subject: &str, folder: &Path) -> bool {
        match self.kind {
            Kind::Read | Kind::Edit | Kind::Search => {
                let base = self.folder.as_deref().unwrap_or(folder);
                let (pattern, path) = (base.join(&self.pattern), folder.join(subject));
                !path.components().any(|c| c == Component::ParentDir)
                    && glob(
                        &pattern.to_string_lossy(),
                        &path.to_string_lossy(),
                        Some('/'),
                    )
            }
            Kind::Run => {
                let p = self
                    .pattern
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                glob(&p, subject, None) || p.strip_suffix(" *").is_some_and(|p| p == subject)
            }
            Kind::Fetch => glob(&self.pattern.to_lowercase(), &host(subject), None),
            Kind::Tool => glob(&self.pattern, subject, Some('/')),
            Kind::Other => glob(&self.pattern, subject, None),
        }
    }
}

/// The commands of `line`, split at `;`, `&`, `|`, `&&`, `||` and newlines; the `&` of a redirect (`2>&1`, `&>`) isn't one.
#[must_use]
pub fn commands(line: &str) -> Vec<String> {
    let line = line.replace("&&", "\n").replace("||", "\n");
    let chars: Vec<char> = line.chars().collect();
    let mut parts = vec![String::new()];
    for (i, &c) in chars.iter().enumerate() {
        let redirect = c == '&'
            && (i
                .checked_sub(1)
                .and_then(|j| chars.get(j))
                .is_some_and(|p| matches!(p, '>' | '<'))
                || chars.get(i + 1) == Some(&'>'));
        match parts.last_mut() {
            Some(_) if matches!(c, ';' | '&' | '|' | '\n') && !redirect => {
                parts.push(String::new());
            }
            Some(part) => part.push(c),
            None => {}
        }
    }
    parts
        .iter()
        .map(|p| spaced(p))
        .filter(|p| !p.is_empty())
        .collect()
}

/// Every command `line` could run, for a deny or ask rule to catch: each command, its quotes, `$(..)`, backticks and
/// brackets opened, from each of its words on, so `env cargo publish`, `sudo ..`, `VAR=1 ..`, `sh -c '..'` and
/// `$(..)` all reach `cargo publish`. It errs toward a match (`echo cargo publish` asks too), never toward a miss.
#[must_use]
pub fn reached(line: &str) -> Vec<String> {
    let opened: String = line
        .replace("$(", " ; ")
        .chars()
        .map(|c| if "()`'\"{}".contains(c) { ';' } else { c })
        .collect();
    commands(&opened)
        .iter()
        .flat_map(|c| {
            let words: Vec<&str> = c.split(' ').collect();
            (0..words.len()).filter_map(move |i| words.get(i..).map(|w| w.join(" ")))
        })
        .collect()
}

/// Whether a command `line` hides a command inside it (`$(..)`, backticks, `<(..)`): no allow rule answers one.
#[must_use]
pub fn hidden(line: &str) -> bool {
    ["$(", "`", "<("].iter().any(|s| line.contains(s))
}

/// `line` with one space between its words.
#[must_use]
pub fn spaced(line: &str) -> String {
    line.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// One step of a glob: a plain char, a `*` that stays inside a `sep` part, a `**` that crosses them, or a
/// `**` + `sep` that starts a part and eats nothing or whole parts.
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
    // Whether the next char starts a part: at the pattern's start or just after a `sep`. A `**/` inside a part
    // (`a**/b`) is a crossing `**` then a plain `sep`, so the `sep` must still be there.
    let mut at_part = true;
    while let Some(c) = chars.next() {
        let starts = std::mem::replace(&mut at_part, Some(c) == sep);
        if c != '*' {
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

/// Whether `s` matches glob `p` (`*` stays inside a `sep` part, `**` crosses them). It fills a table of
/// (step, subject index) from the end, one row at a time, with no recursion: O(pattern × subject) time and
/// O(subject) memory (two rows, reused), so neither a many-star pattern nor a very long subject can stall or overflow the stack.
fn glob(p: &str, s: &str, sep: Option<char>) -> bool {
    let s: Vec<char> = s.chars().collect();
    let n = s.len();
    // `next[j]`: whether the steps after this one match `s[j..]`. Past the last step only the empty tail does.
    let mut next: Vec<bool> = (0..=n).map(|j| j == n).collect();
    // Every cell of `row` is written before it is read, so the old row is reused as is.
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
                // Eats nothing, or everything up to and past the next `sep` and stays.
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
    next.first().copied().unwrap_or(false)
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
        // The recursive matcher went one stack frame deeper per char a star ate, so this aborted the process.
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
        // With `:` as the sep, `/` is a plain char: `**/` is a crossing `**` then a literal `/`.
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
        // At a part's start it still eats nothing or whole parts.
        assert!(glob("x/**/b", "x/b", dirs));
        assert!(glob("**/**/b", "b", dirs));
    }
}
