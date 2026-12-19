//! One rule: parsed from the owner's words, proposed by Always allow, read back in plain words and matched.

use std::{
    iter::once,
    path::{Component, Path},
};

use serde::Deserialize as _;

use super::{Effect, Rule, host};
use crate::action::{Action, Kind};

impl Rule {
    /// A rule from the owner's words, checked: `effect` and `kind` by name, a one-line pattern, an absolute folder.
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
        if folder.is_some_and(Path::is_relative) {
            return Err("a rule's folder is an absolute path".to_owned());
        }
        Ok(Self {
            id: String::new(),
            effect,
            kind,
            pattern: pattern.to_owned(),
            folder: folder.map(Path::to_path_buf),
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

    pub(super) fn matches(&self, subject: &str, folder: &Path) -> bool {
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
pub(super) fn commands(line: &str) -> Vec<String> {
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
pub(super) fn reached(line: &str) -> Vec<String> {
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
pub(super) fn hidden(line: &str) -> bool {
    ["$(", "`", "<("].iter().any(|s| line.contains(s))
}

pub(super) fn spaced(line: &str) -> String {
    line.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn glob(p: &str, s: &str, sep: Option<char>) -> bool {
    let cuts = || s.char_indices().map(|(i, _)| i).chain(once(s.len()));
    let tail = |i: usize| s.split_at_checked(i);
    if let Some(rest) = p.strip_prefix("**") {
        let (rest, dirs) = match rest.strip_prefix('/') {
            Some(r) if sep.is_some() => (r, true),
            _ => (rest, false),
        };
        return cuts().any(|i| {
            tail(i).is_some_and(|(head, t)| {
                (!dirs || head.is_empty() || head.ends_with('/')) && glob(rest, t, sep)
            })
        });
    }
    if let Some(rest) = p.strip_prefix('*') {
        return cuts().any(|i| {
            tail(i).is_some_and(|(head, t)| {
                sep.is_none_or(|c| !head.contains(c)) && glob(rest, t, sep)
            })
        });
    }
    match p.chars().next() {
        None => s.is_empty(),
        Some(c) => match (p.strip_prefix(c), s.strip_prefix(c)) {
            (Some(p), Some(s)) => glob(p, s, sep),
            _ => false,
        },
    }
}
