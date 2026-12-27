use std::{
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash, Hasher},
    io,
    iter::once,
    path::Path,
};

use serde::{Deserialize, Serialize};

use crate::{
    action::{Action, Kind},
    agents::Home,
};

mod judge;
mod unmatched;

pub use cooee_proto::rules::*;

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
    /// The rules in `home`; with no file, the starter rules of a persona working in `folder`.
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
        let _held = home.hold()?;
        let mut doc = Self::doc(home, folder)?;
        let word = serde_json::json!(asks);
        doc.insert("asks", toml_edit::value(word.as_str().unwrap_or_default()));
        crate::write_inside(&home.path().join(FILE), doc.to_string().as_bytes())
    }

    /// Every rule, in the file's order.
    #[must_use]
    pub fn list(&self) -> &[Rule] {
        &self.rule
    }

    /// The answer to `a` in `folder`: deny over ask over allow, a command checked part by part or as a whole line; a deny or ask also catches a command wrapped in another (`env ..`, `sudo ..`, `sh -c '..'`, `$(..)`).
    #[must_use]
    pub fn decide(&self, a: &Action, folder: &Path, unmatched: Effect) -> Verdict {
        let parts = if a.kind == Kind::Run {
            commands(&a.subject)
        } else {
            vec![a.subject.clone()]
        };
        let named = a.place(folder);
        let rules = |effect: Effect| {
            let at = if effect == Effect::Allow {
                named.as_path()
            } else {
                folder
            };
            self.rule.iter().filter(move |r| {
                r.effect == effect
                    && r.kind == a.kind
                    && r.folder.as_ref().is_none_or(|f| at.starts_with(f))
            })
        };
        let reached = if a.kind == Kind::Run {
            reached(&a.subject)
        } else {
            Vec::new()
        };
        for effect in [Effect::Deny, Effect::Ask] {
            let caught = |r: &&Rule| match a.kind {
                Kind::Run => reached.iter().any(|c| r.reaches(c)),
                _ => r.matches(&a.subject, folder),
            };
            if let Some(r) = rules(effect).find(caught) {
                return Verdict {
                    effect,
                    rule: Some(r.clone()),
                };
            }
        }
        let hidden = hidden(&a.subject);
        let line = (spaced(&a.subject), exactly(&a.subject));
        let exact = |r: &Rule| r.pattern == line.0 || r.pattern == line.1;
        let whole = rules(Effect::Allow).find(|r| a.kind == Kind::Run && exact(r));
        let allowed: Option<Vec<&Rule>> = whole.map_or_else(
            || {
                let allows = |p: &String| rules(Effect::Allow).find(|r| r.matches(p, folder));
                parts.iter().map(allows).collect()
            },
            |r| Some(vec![r]),
        );
        let beyond = |r: &Rule| strays(&a.subject, folder) && !exact(r);
        match allowed.as_deref() {
            Some([first, ..]) if a.kind != Kind::Run || !(hidden || beyond(first)) => Verdict {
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
        let _held = home.hold()?;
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
        crate::write_inside(&home.path().join(FILE), doc.to_string().as_bytes())?;
        Ok(r)
    }

    /// Removes rule `id` from `home` (a persona working in `folder`) without touching the file's other lines.
    pub fn remove(home: &Home, folder: Option<&Path>, id: &str) -> io::Result<()> {
        let _held = home.hold()?;
        let mut doc = Self::doc(home, folder)?;
        let list = doc
            .get_mut("rule")
            .and_then(toml_edit::Item::as_array_of_tables_mut);
        let list = list.ok_or_else(|| refused(format!("no rule {id}")))?;
        let at = list
            .iter()
            .position(|t| t.get("id").and_then(toml_edit::Item::as_str) == Some(id));
        list.remove(at.ok_or_else(|| refused(format!("no rule {id}")))?);
        crate::write_inside(&home.path().join(FILE), doc.to_string().as_bytes())
    }

    fn doc(home: &Home, folder: Option<&Path>) -> io::Result<toml_edit::DocumentMut> {
        let bad = |e: &dyn std::fmt::Display| format!("rules.toml: {e}");
        let text = crate::disk::text(&home.path().join(FILE));
        if let Some(text) = text.map_err(|e| io::Error::new(e.kind(), bad(&e)))? {
            return text
                .parse()
                .map_err(|e: toml_edit::TomlError| refused(bad(&e)));
        }
        let mut doc = toml_edit::DocumentMut::new();
        for r in Self::starter(folder).rule {
            push(&mut doc, &r)?;
        }
        Ok(doc)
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

#[cfg(test)]
mod tests;
