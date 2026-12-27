use std::{fmt::Write as _, path::Path};

use super::{Skill, folder};
use crate::agents::{self, Agent, Home};

const READ: &str = "Your skills (read one with cooee's skill tool):";
const CHANGED: &str = "[Your skills changed. This list takes the place of any earlier one, and one you read before may \
say something else now: read it again before you use it.]";
const GONE: &str = "[Your skills changed: you have none now.]";

/// What a bot is told of its skills.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Known {
    /// Changes with any name, description or text of them; empty with no skill.
    pub mark: String,
    list: String,
}

impl Known {
    /// What a session last told `mark` is told now; none when nothing changed since.
    #[must_use]
    pub fn news(&self, mark: &str) -> Option<String> {
        if self.mark == mark {
            return None;
        }
        if self.list.is_empty() {
            return Some(GONE.to_owned());
        }
        Some(format!("{CHANGED}\n{}", self.list))
    }
}

fn all(home: &Home) -> Vec<Skill> {
    let folder = folder(home);
    let listed = folder.list().map_or_default(|l| l.skills);
    let read = listed.into_iter().map(|e| folder.read(&e.name));
    read.filter_map(Result::ok).collect()
}

fn list(skills: &[Skill]) -> String {
    let mut out = String::new();
    for s in skills {
        write!(out, "\n- {}: {}", s.name(), s.description()).ok();
    }
    if out.is_empty() {
        out
    } else {
        format!("{READ}{out}")
    }
}

/// The skills in `home` as a bot reads them: each name and when to use it, never its text.
#[must_use]
pub fn listed(home: &Home) -> String {
    list(&all(home))
}

/// What `a` is told of its skills in config folder `config`; nothing for one that is lent.
#[must_use]
pub fn known(a: &Agent, config: Option<&Path>) -> Known {
    let config = config.filter(|_| !a.lent);
    let home = config.and_then(|c| agents::home(c, &a.id).ok());
    let skills = home.as_ref().map_or_default(all);
    let files: Vec<String> = skills.iter().map(Skill::file).collect();
    let mark = if files.is_empty() {
        String::new()
    } else {
        cooee_base::sha256(files.join("\0").as_bytes())
    };
    Known {
        mark,
        list: list(&skills),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{super::change, *};

    #[test]
    fn a_new_changed_or_removed_skill_is_news_once() {
        let dir = crate::scratch::owned(
            std::env::temp_dir().join(format!("cooee-known-{}", std::process::id())),
        );
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(dir.join("agents/scout")).unwrap();
        fs::write(dir.join("agents/scout/agent.toml"), "").unwrap();
        let scout = Agent {
            id: "scout".to_owned(),
            ..Agent::default()
        };
        let now = || known(&scout, Some(&dir));
        let home = agents::home(&dir, "scout").unwrap();
        let save = |body: &str| {
            let packing = Skill::new("packing".parse().unwrap(), "For trips.", body).unwrap();
            let had = folder(&home).read(packing.name()).is_ok();
            let had = had.then_some(packing.name());
            change(&home, |skills| skills.save(&packing, had)).unwrap();
        };
        assert_eq!(now().news(""), None);
        save("Pack socks.");
        let first = now();
        let told = first.news("").unwrap();
        assert!(told.contains("\n- packing: For trips."), "{told}");
        assert!(!told.contains("socks"), "{told}");
        assert_eq!(now().news(&first.mark), None);
        save("Pack a hat.");
        assert!(now().news(&first.mark).is_some(), "its text changed");
        let lent = Agent {
            lent: true,
            ..scout.clone()
        };
        assert_eq!(known(&lent, Some(&dir)), Known::default());
        change(&home, |skills| skills.remove(&"packing".parse().unwrap())).unwrap();
        assert_eq!(now().news(&first.mark).as_deref(), Some(GONE));
        assert_eq!(now().mark, "");
        fs::remove_dir_all(&dir).ok();
    }
}
