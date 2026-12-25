use std::{
    iter::once,
    path::{Component, Path, PathBuf},
};

use serde::Deserialize as _;

use super::{
    Effect, Rule,
    glob::{glob, tails},
    host,
    place::at_home,
    reach::{commands, given_text, redirects, spaced},
};
use crate::action::{Action, Kind};

#[must_use]
pub(super) fn outside(path: &str, folder: &Path) -> bool {
    folder.as_os_str().is_empty()
        || path.starts_with('~')
        || !settled(&folder.join(path)).starts_with(folder)
}

/// The pattern of exactly the command `line`: its own `*` stand for themselves.
#[must_use]
pub fn exactly(line: &str) -> String {
    spaced(line).replace('*', "\\*")
}

/// Whether command `line`, run in `folder`, redirects to or from a file outside it.
#[must_use]
pub fn strays(line: &str, folder: &Path) -> bool {
    let copies = |f: &str| f.chars().all(|c| c.is_ascii_digit());
    let away = |f: &String| {
        f != "/dev/null" && !copies(f) && (f.contains(['$', '{']) || outside(f, folder))
    };
    redirects(line).iter().any(away)
}

pub(super) fn settled(path: &Path) -> PathBuf {
    let mut at = PathBuf::new();
    for c in path.components() {
        match c {
            Component::ParentDir => {
                at.pop();
            }
            Component::CurDir => {}
            c => at.push(c),
        }
    }
    at
}

impl Action {
    /// Where it happens for one in `folder`: the folder a command names, else `folder`.
    #[must_use]
    pub fn place(&self, folder: &Path) -> PathBuf {
        let named = self.folder.as_ref().filter(|_| self.kind == Kind::Run);
        named.map_or_else(
            || folder.to_path_buf(),
            |f| settled(&folder.join(at_home(f))),
        )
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
        let folder = folder.map(|f| at_home(&f.to_string_lossy()));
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
            Kind::Run
                if a.subject.contains('*')
                    || given_text(&a.subject)
                    || commands(&a.subject).len() > 1
                    || strays(&a.subject, folder) =>
            {
                exactly(&a.subject)
            }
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
            folder: Some(a.place(folder)),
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
                .map_or_else(|| p.to_owned(), |p| format!("{p} …"))
                .replace("\\*", "*"),
            (_, p) => p.to_owned(),
        };
        let place = self.folder.as_ref().map(|f| format!(" in {}", f.display()));
        format!("{verb} {pattern}{}", place.unwrap_or_default())
            .trim()
            .to_owned()
    }

    /// Whether it is about `subject`, an action's in space `folder`; a deny or ask rule on a file ignores case, as the Mac's disk does.
    #[must_use]
    pub fn matches(&self, subject: &str, folder: &Path) -> bool {
        match self.kind {
            Kind::Read | Kind::Edit | Kind::Search => {
                let base = self.folder.as_deref().unwrap_or(folder);
                let (pattern, path) = (base.join(at_home(&self.pattern)), folder.join(subject));
                let is = |pattern: &Path, path: &Path| {
                    let (p, s) = (pattern.to_string_lossy(), path.to_string_lossy());
                    glob(&p, &s, Some('/'))
                };
                if self.effect == Effect::Allow {
                    return !path.components().any(|c| c == Component::ParentDir)
                        && is(&pattern, &path);
                }
                let lower = |p: &Path| PathBuf::from(settled(p).to_string_lossy().to_lowercase());
                let (pattern, path) = (lower(&pattern), lower(&path));
                let dir = matches!(subject.rsplit('/').next(), Some("" | "." | ".."));
                is(&pattern, &path) || dir && is(&pattern, &path.join(""))
            }
            Kind::Run => {
                let p = spaced(&self.pattern);
                glob(&p, subject, None) || p.strip_suffix(" *").is_some_and(|p| p == subject)
            }
            Kind::Fetch => glob(&self.pattern.to_lowercase(), &host(subject), None),
            Kind::Tool => glob(&self.pattern, subject, Some('/')),
            Kind::Other => glob(&self.pattern, subject, None),
        }
    }

    /// Whether it is about the command `line` read from any of its words on, so a wrapper's (`env ..`, `sudo ..`) counts as the wrapped one's.
    #[must_use]
    pub fn reaches(&self, line: &str) -> bool {
        let p = spaced(&self.pattern).to_lowercase();
        let line = &line.to_lowercase();
        let bare = p.strip_suffix(" *").and_then(|p| line.strip_suffix(p));
        let starts = once(' ').chain(line.chars());
        bare.is_some_and(|before| before.is_empty() || before.ends_with(' '))
            || starts
                .zip(tails(&p, line, None))
                .any(|(before, matched)| before == ' ' && matched)
    }
}
