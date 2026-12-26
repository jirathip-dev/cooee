use std::{fs, str::FromStr};

use serde::Serialize;
use shed_skills::Commit;

use super::{Error, Fetch, Folder, Limit, Name, Skill, flaw, gate};

const RECORD: &str = "source.json";

/// A skills.sh or GitHub link to one skill: its repo, the ref it names and where in the repo the skill is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    repo: String,
    at: String,
    to: Within,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Within {
    Repo,
    Folder(String),
    File(String),
    Named(Name),
}

/// A skill fetched from a link at one commit: shown to the owner in full, saved only on approval.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Fetched {
    /// The skill as its `SKILL.md` says.
    #[serde(flatten)]
    pub skill: Skill,
    /// The repo's git url.
    pub url: String,
    /// The commit it was read at.
    pub commit: String,
    /// The `SKILL.md`'s path in the repo.
    pub path: String,
    /// The file's web page at that commit.
    pub source: String,
}

#[derive(Serialize)]
struct Record<'a> {
    url: &'a str,
    commit: &'a str,
    path: &'a str,
}

fn plain(part: &str) -> bool {
    !part.is_empty()
        && !part.starts_with(['-', '.'])
        && part
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
}

fn path_of(parts: &[&str]) -> Option<String> {
    parts
        .iter()
        .all(|p| !p.is_empty() && *p != "." && *p != ".." && !p.starts_with('-'))
        .then(|| parts.join("/"))
}

impl FromStr for Link {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Error> {
        let s = s.trim();
        let bad = |why: &str| Error::Fetch {
            url: s.to_owned(),
            why: why.to_owned(),
        };
        let not_one = || bad("That is not a skills.sh or GitHub link to a skill.");
        let rest = s
            .strip_prefix("https://")
            .ok_or_else(|| bad("The link must start with https://."))?;
        let rest = rest.split(['?', '#']).next().unwrap_or_default();
        let parts: Vec<&str> = rest.trim_end_matches('/').split('/').collect();
        let (host, owner, repo, more) = match parts.as_slice() {
            [host, owner, repo, more @ ..] => {
                (host.trim_start_matches("www."), *owner, *repo, more)
            }
            _ => return Err(not_one()),
        };
        let repo = repo.strip_suffix(".git").unwrap_or(repo);
        if !plain(owner) || !plain(repo) {
            return Err(not_one());
        }
        let (at, to) = match (host, more) {
            ("skills.sh" | "github.com", []) => ("HEAD", Within::Repo),
            ("skills.sh", [name]) => ("HEAD", Within::Named(name.parse()?)),
            ("github.com", [kind @ ("tree" | "blob"), at, path @ ..]) => {
                let ok_ref = !at.starts_with('-')
                    && at
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b));
                let path = path_of(path).filter(|_| ok_ref).ok_or_else(not_one)?;
                let to = if *kind == "tree" {
                    Within::Folder(path)
                } else if path.rsplit('/').next() == Some("SKILL.md") {
                    Within::File(path)
                } else {
                    return Err(bad("A link to a file must be to a SKILL.md."));
                };
                (*at, to)
            }
            _ => return Err(not_one()),
        };
        Ok(Self {
            repo: format!("{owner}/{repo}"),
            at: at.to_owned(),
            to,
        })
    }
}

fn unreachable(git: &str, want: &str) -> String {
    let says = |part: &str| git.contains(part);
    if says("could not read Username") || says("not found") {
        return "There is no public repository at that link.".to_owned();
    }
    if says("couldn't find remote ref") {
        return format!("The repository has no branch or tag {want}.");
    }
    format!("GitHub didn’t answer: {git}")
}

impl Within {
    fn pick(&self, files: &str) -> Result<String, String> {
        let skills: Vec<&str> = files
            .split('\0')
            .filter(|f| f.rsplit('/').next() == Some("SKILL.md"))
            .collect();
        let found = match self {
            Self::File(p) => skills.iter().find(|f| **f == p.as_str()),
            Self::Folder(p) if p.is_empty() => skills.iter().find(|f| **f == "SKILL.md"),
            Self::Folder(p) => skills.iter().find(|f| **f == format!("{p}/SKILL.md")),
            Self::Named(n) => skills
                .iter()
                .filter(|f| f.rsplit('/').nth(1) == Some(n.as_ref()))
                .min_by_key(|f| f.len()),
            Self::Repo if skills.len() > 1 => {
                return Err(format!(
                    "There are {} skills there. Use the link to one skill’s folder.",
                    skills.len()
                ));
            }
            Self::Repo => skills.first(),
        };
        found
            .map(|f| (*f).to_owned())
            .ok_or_else(|| "There is no skill at that link.".to_owned())
    }
}

impl Link {
    /// The repo's git url.
    #[must_use]
    pub fn url(&self) -> String {
        format!("https://github.com/{}", self.repo)
    }

    /// The skill at the link's ref, or at `pin` when given, through `fetch`'s git and scratch folder; run nothing it holds.
    pub fn fetch(
        &self,
        fetch: &Fetch<'_>,
        pin: Option<&Commit>,
        limit: Limit,
    ) -> Result<Fetched, Error> {
        let url = self.url();
        let work = fetch.work;
        fs::remove_dir_all(work).ok();
        fs::create_dir_all(work).map_err(|source| Error::Io {
            path: work.to_owned(),
            source,
        })?;
        let got = self.read(fetch, pin);
        fs::remove_dir_all(work).ok();
        let (commit, path, text) = got.map_err(|why| Error::Fetch {
            url: url.clone(),
            why,
        })?;
        let folder = path.rsplit('/').nth(1);
        let name = folder
            .or_else(|| self.repo.rsplit('/').next())
            .unwrap_or_default();
        let name: Name = name.parse()?;
        gate(&text).map_err(|at| Error::Gated {
            name: name.clone(),
            at,
        })?;
        let skill = Skill::parse(name, &text, limit).map_err(|why| Error::Fetch {
            url: url.clone(),
            why: flaw(&why),
        })?;
        Ok(Fetched {
            skill,
            source: format!("{url}/blob/{commit}/{path}"),
            url,
            commit,
            path,
        })
    }

    fn read(
        &self,
        fetch: &Fetch<'_>,
        pin: Option<&Commit>,
    ) -> Result<(String, String, String), String> {
        let git = |args: &[&str]| fetch.git.git(fetch.work, args).map_err(|e| e.to_string());
        let want = pin.map_or(self.at.as_str(), AsRef::as_ref);
        git(&["init", "--quiet"])?;
        git(&["fetch", "--quiet", "--depth", "1", &self.url(), want])
            .map_err(|e| unreachable(&e, want))?;
        let commit = git(&["rev-parse", "FETCH_HEAD"])?.trim().to_owned();
        if let Some(p) = pin.filter(|p| p.as_ref() != commit) {
            return Err(format!("answered {commit} for pinned commit {p}"));
        }
        let files = git(&["ls-tree", "-r", "-z", "--name-only", "FETCH_HEAD"])?;
        let path = self.to.pick(&files)?;
        let text = git(&["show", &format!("FETCH_HEAD:{path}")])?;
        Ok((commit, path, text))
    }
}

impl Fetched {
    /// Saves it in `folder` as a new skill with its source, commit and path in `source.json` beside it; nothing updates it.
    pub fn save(&self, folder: &Folder) -> Result<(), Error> {
        folder.save(&self.skill, None)?;
        let path = folder.path().join(self.skill.name().as_ref()).join(RECORD);
        let record = Record {
            url: &self.url,
            commit: &self.commit,
            path: &self.path,
        };
        let text = serde_json::to_string_pretty(&record).unwrap_or_default() + "\n";
        fs::write(&path, text).map_err(|source| {
            folder.remove(self.skill.name()).ok();
            Error::Io { path, source }
        })
    }
}

#[cfg(test)]
mod saving;

#[cfg(test)]
mod tests {
    use super::*;

    fn link(s: &str) -> Result<Link, String> {
        s.parse().map_err(|e: Error| e.to_string())
    }

    #[test]
    fn each_link_shape_names_its_repo_ref_and_place() {
        let at = |repo: &str, at: &str, to| {
            Ok(Link {
                repo: repo.into(),
                at: at.into(),
                to,
            })
        };
        assert_eq!(
            link("https://skills.sh/acme/kit/pdf-tools"),
            at(
                "acme/kit",
                "HEAD",
                Within::Named("pdf-tools".parse().unwrap())
            )
        );
        assert_eq!(
            link("https://github.com/acme/kit.git/"),
            at("acme/kit", "HEAD", Within::Repo)
        );
        assert_eq!(
            link("https://github.com/acme/kit/tree/main/skills/pdf?x=1"),
            at("acme/kit", "main", Within::Folder("skills/pdf".into()))
        );
        assert_eq!(
            link("https://www.github.com/acme/kit/blob/v2/pdf/SKILL.md"),
            at("acme/kit", "v2", Within::File("pdf/SKILL.md".into()))
        );
        assert_eq!(
            link("https://github.com/acme/kit/tree/main"),
            at("acme/kit", "main", Within::Folder(String::new()))
        );
        assert_eq!(
            link("https://github.com/acme/kit/pulls"),
            Err(
                "https://github.com/acme/kit/pulls: That is not a skills.sh or GitHub link to a skill."
                    .into()
            )
        );
        for refused in [
            "http://github.com/acme/kit",
            "https://gitlab.com/acme/kit",
            "https://github.com/-acme/kit",
            "https://github.com/acme/kit/tree/--upload-pack=x/a",
            "https://github.com/acme/kit/tree/main/../x",
            "https://github.com/acme/kit/blob/main/README.md",
            "https://github.com/acme/kit/issues/1",
        ] {
            assert!(link(refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn a_repo_with_many_skills_asks_for_one_and_a_name_finds_its_folder() {
        let files = "README.md\0skills/a/SKILL.md\0skills/b/SKILL.md\0x/skills/b/SKILL.md";
        assert_eq!(
            Within::Repo.pick(files),
            Err("There are 3 skills there. Use the link to one skill’s folder.".into())
        );
        let b = Within::Named("b".parse().unwrap());
        assert_eq!(b.pick(files), Ok("skills/b/SKILL.md".into()));
        assert_eq!(
            Within::Folder("skills/c".into()).pick(files),
            Err("There is no skill at that link.".into())
        );
        assert_eq!(Within::Repo.pick("SKILL.md\0a.txt"), Ok("SKILL.md".into()));
    }

    #[test]
    fn a_repository_git_cannot_read_is_said_in_plain_words() {
        let private =
            "fatal: could not read Username for 'https://github.com': terminal prompts disabled";
        assert_eq!(
            unreachable(private, "HEAD"),
            "There is no public repository at that link."
        );
        assert_eq!(
            unreachable("fatal: couldn't find remote ref v9", "v9"),
            "The repository has no branch or tag v9."
        );
        assert_eq!(
            unreachable("fatal: Could not resolve host: github.com", "HEAD"),
            "GitHub didn’t answer: fatal: Could not resolve host: github.com"
        );
    }
}
