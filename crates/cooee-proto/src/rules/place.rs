use std::path::{Path, PathBuf};

use super::{
    Rule,
    reach::reached,
    rule::{exactly, settled},
};
use crate::action::{Action, Kind};

/// Where a persona works, as its rules and its permission mode see it.
#[derive(Debug, Clone, Default)]
pub struct Place {
    /// The folder its actions run in, which its rules are about.
    pub folder: PathBuf,
    /// `folder` is a scratch one cooee made, as its chat was given none.
    pub scratch: bool,
    /// It was given no folder of its own (it runs in the home folder), so nothing counts as inside its space.
    pub loose: bool,
    /// cooee's own folders: no rule or mode answers for an action on one.
    pub private: Vec<PathBuf>,
    /// The part of those the persona may read, its own.
    pub own: Option<PathBuf>,
}

fn lower(path: &Path) -> PathBuf {
    PathBuf::from(path.to_string_lossy().to_lowercase())
}

#[must_use]
pub(crate) fn at_home(path: &str) -> PathBuf {
    let home = crate::env_var("HOME")
        .map(PathBuf::from)
        .filter(|h| h.is_absolute());
    let rest = ["~", "$HOME", "${HOME}"]
        .iter()
        .find_map(|p| path.strip_prefix(p))
        .filter(|rest| rest.is_empty() || rest.starts_with('/'));
    match (rest, home) {
        (Some(rest), Some(home)) => home.join(rest.trim_start_matches('/')),
        _ => PathBuf::from(path),
    }
}

impl Place {
    /// The space its mode lets it act in without asking; empty: none.
    #[must_use]
    pub fn space(&self) -> &Path {
        if self.loose {
            Path::new("")
        } else {
            &self.folder
        }
    }

    /// `rule`, which Always allow would save for `a`; with no folder of its own, about the file's folder and not all of home, and the file alone in a hidden one.
    #[must_use]
    pub fn narrowed(&self, a: &Action, rule: Rule) -> Rule {
        if self.loose && a.kind == Kind::Run {
            let pattern = exactly(&a.subject);
            return Rule { pattern, ..rule };
        }
        if !self.loose || !matches!(a.kind, Kind::Read | Kind::Edit | Kind::Search) {
            return rule;
        }
        let file = settled(&self.folder.join(at_home(&a.subject)));
        let near = file.strip_prefix(&self.folder).unwrap_or(&file);
        let hidden = near
            .to_string_lossy()
            .split('/')
            .any(|p| p.starts_with('.'));
        let folder = near
            .parent()
            .filter(|f| f.components().count() > 1 || f.is_relative());
        let folder = folder.filter(|f| !hidden && !f.as_os_str().is_empty());
        let pattern = folder.map_or_else(|| near.to_path_buf(), |f| f.join("**"));
        Rule {
            pattern: pattern.display().to_string(),
            ..rule
        }
    }

    /// Whether `a` names a file of cooee's own that isn't the persona's to use.
    #[must_use]
    pub fn guards(&self, a: &Action) -> bool {
        match a.kind {
            Kind::Read | Kind::Search => self.guarded(&a.subject, true),
            Kind::Edit => self.guarded(&a.subject, false),
            Kind::Run => {
                let edge = |c: char| c.is_whitespace() || "=:<>&;|()'\"`".contains(c);
                let named = |line: &String| line.split(edge).any(|w| self.guarded(w, false));
                reached(&a.subject).iter().any(named)
            }
            Kind::Fetch | Kind::Tool | Kind::Other => false,
        }
    }

    fn guarded(&self, path: &str, reads: bool) -> bool {
        if path.is_empty() {
            return false;
        }
        let at = lower(&settled(&self.folder.join(at_home(path))));
        let inside = |f: &Path| !f.as_os_str().is_empty() && at.starts_with(lower(f));
        let kept = |f: &Path| self.private.iter().any(|p| f.starts_with(lower(p)));
        kept(&at)
            && !(kept(&lower(&self.folder)) && inside(&self.folder))
            && !(reads && self.own.as_deref().is_some_and(inside))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn act(kind: Kind, subject: &str) -> Action {
        Action {
            kind,
            subject: subject.to_owned(),
            folder: None,
            why: None,
        }
    }

    #[test]
    fn always_allow_in_a_home_is_about_the_files_folder_and_never_a_hidden_one() {
        let place = Place {
            folder: "/h".into(),
            loose: true,
            ..Place::default()
        };
        let rule = |path: &str| {
            let a = act(Kind::Read, path);
            place.narrowed(&a, Rule::proposed(&a, &place.folder))
        };
        for (path, pattern) in [
            ("/h/Documents/a.md", "Documents/**"),
            ("notes/x/a.md", "notes/x/**"),
            ("/h/a.md", "a.md"),
            ("/h/.ssh/config", ".ssh/config"),
            ("/etc/hosts", "/etc/**"),
        ] {
            let rule = rule(path);
            assert_eq!(rule.pattern, pattern, "{path}");
            assert!(rule.matches(path, &place.folder), "{path}");
        }
        let a = act(Kind::Run, "cat  .ssh/config");
        let run = place.narrowed(&a, Rule::proposed(&a, &place.folder));
        assert_eq!(run.pattern, "cat .ssh/config");
        assert!(!rule("/h/Documents/a.md").matches("/h/.ssh/id", &place.folder));
    }

    #[test]
    fn cooees_own_folders_are_guarded_but_a_persona_reads_its_own_part() {
        let place = Place {
            folder: "/h".into(),
            loose: true,
            private: vec!["/c/cooee".into(), "/d/cooee".into()],
            own: Some("/c/cooee/agents/ada".into()),
            ..Place::default()
        };
        for (kind, subject, guarded) in [
            (Kind::Read, "/c/cooee/config.toml", true),
            (Kind::Read, "/C/Cooee/config.toml", true),
            (Kind::Read, "../c/cooee/config.toml", true),
            (Kind::Read, "/c/cooee/agents/ada/skills/a.md", false),
            (Kind::Edit, "/c/cooee/agents/ada/rules.toml", true),
            (Kind::Read, "/c/cooee-notes/a.md", false),
            (Kind::Run, "cp x '/d/cooee/cooee.db'", true),
            (Kind::Run, "x --config=/c/cooee/config.toml", true),
            (Kind::Run, "cat /c/other", false),
        ] {
            assert_eq!(place.guards(&act(kind, subject)), guarded, "{subject}");
        }
        let scratch = Place {
            folder: "/d/cooee/scratch/t1".into(),
            ..place
        };
        assert!(!scratch.guards(&act(Kind::Edit, "a.md")));
        assert!(scratch.guards(&act(Kind::Edit, "../t2/a.md")));
    }
}
