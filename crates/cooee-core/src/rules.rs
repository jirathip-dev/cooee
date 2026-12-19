//! A persona's access rules (`rules.toml`): what each answers, how an action is matched part by part, the starter
//! rules, the permission mode an unmatched action falls to and the harness request a three-button card keeps.

use std::{
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash, Hasher},
    io,
    iter::once,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{
    action::{Action, Kind},
    agents::Home,
};

mod approve;
mod asks;
mod judge;
mod rule;
#[cfg(test)]
mod tests;

pub use approve::{Request, approval, harness_option};
pub use asks::Asks;
use rule::{commands, hidden, reached, spaced};

/// What a rule answers; the strictest matching one wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effect {
    Allow,
    Ask,
    Deny,
}

/// One rule: an effect on the actions of a kind whose subject matches a pattern, in a folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    /// Its id, as a note's.
    #[serde(default)]
    pub id: String,
    /// What it answers.
    pub effect: Effect,
    /// The kind of action it is about.
    pub kind: Kind,
    /// A path glob, command words with a last `*`, a host glob, a `server/tool` glob or a title glob, by kind.
    pub pattern: String,
    /// It applies in this folder and inside it; none: in any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<PathBuf>,
    /// `card`, `settings` or `starter`.
    #[serde(default)]
    pub by: String,
    /// When it was made, in Unix milliseconds.
    #[serde(default)]
    pub at: u64,
}

/// The answer to one action, and the rule that gave it (none: the persona's policy).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    /// The answer.
    pub effect: Effect,
    /// The rule that decided it.
    pub rule: Option<Rule>,
}

/// A harness's permission request: shed's id, the harness's one-time options and the rule Always allow saves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asked {
    /// Shed's request id.
    pub id: String,
    /// The harness's allow-once option id.
    pub allow: String,
    /// The harness's reject-once option id.
    pub deny: String,
    /// What Always allow saves.
    pub rule: Rule,
}

/// A persona's rules.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Rules {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    asks: Option<Asks>,
    #[serde(default)]
    rule: Vec<Rule>,
}

const FILE: &str = "rules.toml";

fn refused(why: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, why.into())
}

impl Rules {
    /// The rules in `home`; with no file, the starter rules of a persona working in `folder`. A file that can't be
    /// read (not UTF-8, no permission) or doesn't parse fails closed: no rules and [`Asks::All`], so every action
    /// asks, and the error is logged.
    #[must_use]
    pub fn load(home: &Home, folder: Option<&Path>) -> Self {
        let path = home.path().join(FILE);
        let closed = |why: &dyn std::fmt::Display| {
            crate::note!("cooee: {}: {why}, so every action asks", path.display());
            Self {
                asks: Some(Asks::All),
                rule: Vec::new(),
            }
        };
        match fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text)
                .unwrap_or_else(|e| closed(&format_args!("doesn't parse: {e}"))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Self::starter(folder),
            Err(e) => closed(&format_args!("can't be read: {e}")),
        }
    }

    fn starter(folder: Option<&Path>) -> Self {
        let folder = folder.map(|f| f.canonicalize().unwrap_or_else(|_| f.to_path_buf()));
        let folder = folder.as_deref();
        let rule = |(id, kind): (&str, Kind)| Rule {
            id: id.to_owned(),
            effect: Effect::Allow,
            kind,
            pattern: "**".to_owned(),
            folder: folder.map(Path::to_path_buf),
            by: "starter".to_owned(),
            at: 0,
        };
        let rule = folder.map_or_else(Vec::new, |_| {
            [("0a", Kind::Read), ("0b", Kind::Search)]
                .map(rule)
                .to_vec()
        });
        Self { asks: None, rule }
    }

    /// The persona's permission mode: the one set here, else what its old `policy` meant.
    #[must_use]
    pub fn asks(&self, policy: Option<&str>) -> Asks {
        self.asks.unwrap_or_else(|| Asks::of_policy(policy))
    }

    /// # Errors `io::Error` when the file setting the mode in `home` (a persona working in `folder`) can't be written.
    pub fn set_asks(home: &Home, folder: Option<&Path>, asks: Asks) -> io::Result<()> {
        let mut doc = Self::doc(home, folder)?;
        let word = serde_json::json!(asks);
        doc.insert("asks", toml_edit::value(word.as_str().unwrap_or_default()));
        crate::write_private(&home.path().join(FILE), doc.to_string().as_bytes())
    }

    /// Every rule, in the file's order.
    #[must_use]
    pub fn list(&self) -> &[Rule] {
        &self.rule
    }

    /// The answer to `a` in `folder`: deny over ask over allow, a command checked part by part or as a whole line; a
    /// deny or ask also catches a command wrapped in another (`env ..`, `sudo ..`, `sh -c '..'`, `$(..)`).
    #[must_use]
    pub fn decide(&self, a: &Action, folder: &Path, unmatched: Effect) -> Verdict {
        let parts = if a.kind == Kind::Run {
            commands(&a.subject)
        } else {
            vec![a.subject.clone()]
        };
        let hit = |effect: Effect, p: &str| {
            self.rule.iter().find(|r| {
                r.effect == effect
                    && r.kind == a.kind
                    && r.folder.as_ref().is_none_or(|f| folder.starts_with(f))
                    && r.matches(p, folder)
            })
        };
        let reached = if a.kind == Kind::Run {
            reached(&a.subject)
        } else {
            parts.clone()
        };
        for effect in [Effect::Deny, Effect::Ask] {
            if let Some(r) = reached.iter().find_map(|p| hit(effect, p)) {
                return Verdict {
                    effect,
                    rule: Some(r.clone()),
                };
            }
        }
        let hidden = hidden(&a.subject);
        let line = (parts.len() > 1).then(|| spaced(&a.subject));
        let whole = self.rule.iter().find(|r| {
            r.effect == Effect::Allow
                && r.kind == a.kind
                && r.folder.as_ref().is_none_or(|f| folder.starts_with(f))
                && line.as_ref() == Some(&r.pattern)
        });
        let allowed: Option<Vec<&Rule>> = whole.map_or_else(
            || parts.iter().map(|p| hit(Effect::Allow, p)).collect(),
            |r| Some(vec![r]),
        );
        match allowed.as_deref() {
            Some([first, ..]) if !(hidden && a.kind == Kind::Run) => Verdict {
                effect: Effect::Allow,
                rule: Some((*first).clone()),
            },
            _ => Verdict {
                effect: unmatched,
                rule: None,
            },
        }
    }

    /// Saves `r` in `home` (a persona working in `folder`, whose starter rules are written first) without touching the file's other lines; the same rule twice is the one already there.
    pub fn add(home: &Home, folder: Option<&Path>, mut r: Rule) -> io::Result<Rule> {
        let mut doc = Self::doc(home, folder)?;
        let same = |o: &Rule| {
            (o.effect, o.kind, &o.pattern, &o.folder) == (r.effect, r.kind, &r.pattern, &r.folder)
        };
        let rules: Self = toml::from_str(&doc.to_string()).unwrap_or_default();
        if let Some(o) = rules.rule.iter().find(|o| same(o)) {
            return Ok(o.clone());
        }
        let mut h = DefaultHasher::new();
        (&r.pattern, r.at).hash(&mut h);
        let hex = format!("{:016x}", h.finish());
        let fresh = (2..hex.len()).filter_map(|k| hex.get(..k));
        fresh
            .chain(once(hex.as_str()))
            .find(|c| rules.rule.iter().all(|o| o.id != *c))
            .unwrap_or(&hex)
            .clone_into(&mut r.id);
        push(&mut doc, &r)?;
        crate::write_private(&home.path().join(FILE), doc.to_string().as_bytes())?;
        Ok(r)
    }

    /// Removes rule `id` from `home` (a persona working in `folder`) without touching the file's other lines.
    pub fn remove(home: &Home, folder: Option<&Path>, id: &str) -> io::Result<()> {
        let mut doc = Self::doc(home, folder)?;
        let list = doc
            .get_mut("rule")
            .and_then(toml_edit::Item::as_array_of_tables_mut);
        let list = list.ok_or_else(|| refused(format!("no rule {id}")))?;
        let at = list
            .iter()
            .position(|t| t.get("id").and_then(toml_edit::Item::as_str) == Some(id));
        list.remove(at.ok_or_else(|| refused(format!("no rule {id}")))?);
        crate::write_private(&home.path().join(FILE), doc.to_string().as_bytes())
    }

    fn doc(home: &Home, folder: Option<&Path>) -> io::Result<toml_edit::DocumentMut> {
        match fs::read_to_string(home.path().join(FILE)) {
            Ok(text) => text
                .parse()
                .map_err(|e: toml_edit::TomlError| refused(format!("rules.toml: {e}"))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let mut doc = toml_edit::DocumentMut::new();
                for r in Self::starter(folder).rule {
                    push(&mut doc, &r)?;
                }
                Ok(doc)
            }
            Err(e) => Err(e),
        }
    }
}

fn push(doc: &mut toml_edit::DocumentMut, r: &Rule) -> io::Result<()> {
    let word = |v: serde_json::Value| v.as_str().map_or_else(String::new, str::to_owned);
    let mut t = toml_edit::Table::new();
    let mut set = |k: &str, v: toml_edit::Item| t.insert(k, v);
    set("id", toml_edit::value(r.id.as_str()));
    set(
        "effect",
        toml_edit::value(word(serde_json::json!(r.effect))),
    );
    set("kind", toml_edit::value(word(serde_json::json!(r.kind))));
    set("pattern", toml_edit::value(r.pattern.as_str()));
    if let Some(f) = &r.folder {
        set("folder", toml_edit::value(f.to_string_lossy().as_ref()));
    }
    set("by", toml_edit::value(r.by.as_str()));
    set(
        "at",
        toml_edit::value(i64::try_from(r.at).unwrap_or(i64::MAX)),
    );
    let list = doc
        .entry("rule")
        .or_insert(toml_edit::ArrayOfTables::new().into());
    list.as_array_of_tables_mut()
        .ok_or_else(|| refused("rules.toml: `rule` isn't a list of tables"))?
        .push(t);
    Ok(())
}

/// The host of `url`, as a rule matches it: no scheme, user, port or path (`\\` ends it, as in a browser), lowercase, no trailing dot.
pub(crate) fn host(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let at = rest.split(['/', '\\', '?', '#']).next().unwrap_or_default();
    let at = at.rsplit_once('@').map_or(at, |(_, h)| h);
    let at = match at.find(']') {
        Some(end) if at.starts_with('[') => &at[..=end],
        _ => at.split(':').next().unwrap_or_default(),
    };
    at.trim_end_matches('.').to_ascii_lowercase()
}
