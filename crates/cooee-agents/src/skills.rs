//! Skills (#496): the library (`shed-skills`), a persona's folder, the starter set and git fetches.

use std::{fmt::Write as _, fs, io, path::Path, process::Stdio};

pub use shed_skills::{
    Entry, Error, Fetch, Flaw, Folder, Git, Library, Limit, MAX, Name, Skill, Source, Update, gate,
};

use crate::{
    agents::Home,
    api::{FetchedSkill, SkillDraft, SkillEntry},
};

mod link;

pub use link::{Fetched, Link};

const INDEX: &str = include_str!("../../../skills/index.toml");

macro_rules! starter {
    ($($n:literal),*) => {
        [$(($n, include_str!(concat!("../../../skills/", $n, "/SKILL.md")))),*]
    };
}

const STARTER: [(&str, &str); 10] = starter!(
    "bills",
    "decide",
    "edit",
    "inbox",
    "meal-plan",
    "meeting-notes",
    "packing",
    "research",
    "travel",
    "weekly-review"
);

struct RunnerGit;

impl Git for RunnerGit {
    fn git(&self, dir: &Path, args: &[&str]) -> io::Result<String> {
        let out = crate::runner::command("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdin(Stdio::null())
            .output()?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                err.trim().to_owned(),
            ));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }
}

static GIT: RunnerGit = RunnerGit;

/// The persona's skills folder, held to [`Limit::Short`] (120 characters).
#[must_use]
pub fn folder(home: &Home) -> Folder {
    Folder::at(home.path().join("skills"), Limit::Short)
}

/// A git fetcher backed by [`crate::runner::command`], using `work` as its scratch folder.
#[must_use]
pub fn fetch(work: &Path) -> Fetch<'_> {
    Fetch { git: &GIT, work }
}

/// The skill library from `path`, else the built-in index and starter set.
pub fn library(path: Option<&Path>) -> Result<Library, Error> {
    let text = match path {
        Some(p) => fs::read_to_string(p).map_err(|source| Error::Io {
            path: p.to_owned(),
            source,
        })?,
        None => INDEX.to_owned(),
    };
    Library::parse(&text, &STARTER)
}

/// The built-in starter skills.
#[must_use]
pub fn starter() -> Vec<Skill> {
    STARTER
        .iter()
        .filter_map(|(n, t)| Skill::parse(n.parse().ok()?, t, Limit::Short).ok())
        .collect()
}

/// Converts a [`shed_skills::Error`] into an [`io::Error`].
#[must_use]
pub fn io_err(e: Error) -> io::Error {
    match e {
        Error::Io { source, .. } => source,
        other => io::Error::new(io::ErrorKind::InvalidInput, other.to_string()),
    }
}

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

/// `s` as the app edits it.
#[must_use]
pub fn draft(s: &Skill) -> SkillDraft {
    SkillDraft {
        name: s.name().to_string(),
        description: s.description().to_owned(),
        body: s.body().to_owned(),
    }
}

/// `e` as the list gives it.
#[must_use]
pub fn entry(e: Entry) -> SkillEntry {
    SkillEntry {
        name: e.name.to_string(),
        description: e.description,
    }
}

impl From<Fetched> for FetchedSkill {
    fn from(f: Fetched) -> Self {
        Self {
            skill: draft(&f.skill),
            url: f.url,
            commit: f.commit,
            path: f.path,
            source: f.source,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_starter_set_is_indexed_and_passes_its_own_rules() {
        let lib = library(None).unwrap();
        let first = lib
            .sources()
            .iter()
            .find(|s| s.pin == shed_skills::Pin::BuiltIn)
            .unwrap();
        let names: Vec<Name> = STARTER.iter().map(|(n, _)| n.parse().unwrap()).collect();
        assert_eq!(first.skills, names);
        for (n, t) in STARTER {
            assert_eq!(gate(t), Ok(()), "{n}");
            let name: Name = n.parse().unwrap();
            let s = Skill::parse(name, t, Limit::Short).unwrap();
            assert_ne!(s.description(), "");
            assert!(t.contains(&format!("name: {n}\n")), "{n}");
        }
    }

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
