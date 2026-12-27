use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

use shed_skills::Listing;

use super::{Error, Fetch, Folder, Git, Limit, Name, Skill};
use crate::agents::Home;

const MOVED: &str = "the bot's skills changed meanwhile: try again";

/// A persona's skills, to read: only [`change`] and [`stock`] give a folder to write.
#[derive(Debug)]
pub struct Shelf(Folder);

impl Shelf {
    /// [`Folder::list`].
    pub fn list(&self) -> Result<Listing, Error> {
        self.0.list()
    }

    /// [`Folder::read`].
    pub fn read(&self, name: &Name) -> Result<Skill, Error> {
        self.0.read(name)
    }

    /// [`Folder::check`].
    pub fn check(&self, skill: &Skill, replaces: Option<&Name>) -> Result<String, Error> {
        self.0.check(skill, replaces)
    }

    /// [`Folder::limit`].
    #[must_use]
    pub fn limit(&self) -> Limit {
        self.0.limit()
    }
}

fn at(home: &Home) -> Folder {
    Folder::at(home.path().join("skills"), Limit::Short)
}

/// The persona's skills, held to [`Limit::Short`] (120 characters).
#[must_use]
pub fn folder(home: &Home) -> Shelf {
    Shelf(at(home))
}

fn io_at(path: &Path) -> impl FnOnce(io::Error) -> Error + '_ {
    move |source| Error::Io {
        path: path.to_owned(),
        source,
    }
}

/// Changes the skills in `home` by `f`, the agent held ([`Home::hold`]) meanwhile, so `f` never waits on a network.
pub fn change<T>(home: &Home, f: impl FnOnce(&Folder) -> Result<T, Error>) -> Result<T, Error> {
    let _held = home.hold().map_err(io_at(home.path()))?;
    f(&at(home))
}

/// [`change`]s the skills in `home` by a library's `f`, run first on a copy beside `fetch`'s scratch folder: the agent is held only once all that `f` fetches is here.
pub fn stock<T>(
    home: &Home,
    fetch: &Fetch<'_>,
    f: impl Fn(&Folder, &Fetch<'_>) -> Result<T, Error>,
) -> Result<T, Error> {
    let own = crate::random(8).map_err(io_at(fetch.work))?;
    let own = fetch.work.with_extension(crate::hex(&own));
    let heard = Heard {
        git: fetch.git,
        said: Mutex::default(),
    };
    let work = own.join("git");
    let copied = copy(&at(home), &own.join("skills"));
    let tried = copied.map(|to| {
        let git = &heard;
        f(&to, &Fetch { git, work: &work }).ok()
    });
    let done = tried.and_then(|_| {
        let git = &Again {
            heard: &heard,
            missed: AtomicBool::new(false),
        };
        let done = change(home, |folder| f(folder, &Fetch { git, work: &work }));
        if done.is_err() && git.missed.load(Ordering::Relaxed) {
            return Err(io_at(home.path())(io::Error::other(MOVED)));
        }
        done
    });
    fs::remove_dir_all(&own).ok();
    done
}

fn beside(folder: &Path) -> PathBuf {
    folder.with_extension("lock")
}

fn copy(from: &Folder, to: &Path) -> Result<Folder, Error> {
    fs::create_dir_all(to).map_err(io_at(to))?;
    if let Ok(lock) = fs::read(beside(from.path())) {
        fs::write(beside(to), lock).map_err(io_at(to))?;
    }
    for s in fs::read_dir(from.path()).into_iter().flatten().flatten() {
        let text = fs::read(s.path().join("SKILL.md")).unwrap_or_default();
        let s = to.join(s.file_name());
        fs::create_dir(&s).map_err(io_at(&s))?;
        fs::write(s.join("SKILL.md"), text).map_err(io_at(&s))?;
    }
    Ok(Folder::at(to, from.limit()))
}

#[derive(Default)]
struct Said {
    fetched: Vec<String>,
    all: HashMap<(Vec<String>, Vec<String>), Result<String, String>>,
}

impl Said {
    fn key(&mut self, args: &[&str]) -> (Vec<String>, Vec<String>) {
        let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
        match args.first().map(String::as_str) {
            Some("init") => self.fetched.clear(),
            Some("fetch") => self.fetched.clone_from(&args),
            _ => {}
        }
        (self.fetched.clone(), args)
    }
}

struct Heard<'a> {
    git: &'a dyn Git,
    said: Mutex<Said>,
}

impl Heard<'_> {
    fn said(&self) -> std::sync::MutexGuard<'_, Said> {
        self.said.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Git for Heard<'_> {
    fn git(&self, dir: &Path, args: &[&str]) -> io::Result<String> {
        let key = self.said().key(args);
        let said = self.git.git(dir, args).map_err(|e| e.to_string());
        self.said().all.insert(key, said.clone());
        said.map_err(io::Error::other)
    }
}

struct Again<'a> {
    heard: &'a Heard<'a>,
    missed: AtomicBool,
}

impl Git for Again<'_> {
    fn git(&self, _: &Path, args: &[&str]) -> io::Result<String> {
        let mut said = self.heard.said();
        let key = said.key(args);
        let had = said.all.get(&key).cloned();
        let had = had.unwrap_or_else(|| {
            self.missed.store(true, Ordering::Relaxed);
            Err(MOVED.to_owned())
        });
        had.map_err(io::Error::other)
    }
}

#[cfg(test)]
mod tests;
