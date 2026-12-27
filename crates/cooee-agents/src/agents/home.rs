use std::{
    collections::HashMap,
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError, Weak},
};

/// The folder in `agents` that archived agents are moved to.
pub const ARCHIVE: &str = ".archive";

const NAME_MAX: usize = 255;

type Folders = HashMap<(u64, u64), Weak<fs::File>>;

static FOLDERS: Mutex<Option<Folders>> = Mutex::new(None);

fn shared(folder: fs::File) -> io::Result<Arc<fs::File>> {
    let own = folder.metadata()?;
    let mut all = FOLDERS.lock().unwrap_or_else(PoisonError::into_inner);
    let all = all.get_or_insert_default();
    all.retain(|_, f| f.strong_count() > 0);
    let at = all.entry((own.dev(), own.ino())).or_default();
    if let Some(open) = at.upgrade() {
        return Ok(open);
    }
    let folder = Arc::new(folder);
    *at = Arc::downgrade(&folder);
    Ok(folder)
}

/// An owner agent's folder: only [`home`] makes one, and it stays that folder's when another takes its id.
#[derive(Debug, Clone)]
pub struct Home {
    path: PathBuf,
    folder: Arc<fs::File>,
}

impl Home {
    /// The folder.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Holds the agent's lock ([`hold`]) for a change to its files; `NotFound` when this folder was archived, deleted or replaced by another of its id meanwhile.
    pub fn hold(&self) -> io::Result<fs::File> {
        let lock = crate::locked_inside(&lock_beside(&self.path))?;
        self.held(lock)
    }

    pub(crate) fn try_hold(&self) -> io::Result<fs::File> {
        let lock = crate::try_locked_inside(&lock_beside(&self.path))?;
        self.held(lock)
    }

    /// Whether this folder was deleted or replaced for good: it is at neither its own place nor its archived one, and nothing holds the agent to move it back.
    #[must_use]
    pub fn gone(&self) -> bool {
        let Ok(_held) = crate::try_locked_inside(&lock_beside(&self.path)) else {
            return false;
        };
        let id = self.path.file_name().unwrap_or_default();
        let archived = self.path.with_file_name(ARCHIVE).join(id);
        [&self.path, &archived]
            .into_iter()
            .all(|at| self.stands(at).is_ok_and(|here| !here))
    }

    fn stands(&self, at: &Path) -> io::Result<bool> {
        let own = self.folder.metadata()?;
        match fs::metadata(at) {
            Ok(now) => Ok((now.dev(), now.ino()) == (own.dev(), own.ino())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }

    fn held(&self, lock: fs::File) -> io::Result<fs::File> {
        if self.stands(&self.path)? && self.path.join("agent.toml").is_file() {
            return Ok(lock);
        }
        let id = self.path.file_name().unwrap_or_default().display();
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("agent {id} was archived, deleted or replaced meanwhile"),
        ))
    }
}

/// Whether `a` is an avatar: an image (`https://…` or `data:image/…`) or a sprite id.
#[must_use]
pub fn avatar(a: &str) -> bool {
    a.starts_with("https://") || a.starts_with("data:image/") || is_id(a)
}

/// Whether `id` is lowercase letters, digits and `-`, not empty.
#[must_use]
pub fn is_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

#[must_use]
pub(crate) fn slug(label: &str) -> String {
    let mut name = String::new();
    for c in label.trim().to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            name.push(c);
        } else if !name.is_empty() && !name.ends_with('-') {
            name.push('-');
        }
    }
    name.trim_end_matches('-').to_owned()
}

#[must_use]
pub fn whole(p: &Path, base: &Path) -> PathBuf {
    match (p.strip_prefix("~"), crate::env_var("HOME")) {
        (Ok(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => base.join(p),
    }
}
pub(super) fn dir(config: &Path, id: &str) -> PathBuf {
    config.join("agents").join(id)
}

/// Whether anything is at agent `id`'s folder: an agent, or a file, a half-made folder or a link to nothing that no list shows.
#[must_use]
pub fn taken(config: &Path, id: &str) -> bool {
    let there = fs::symlink_metadata(dir(config, id));
    there.map_or_else(|e| e.kind() != io::ErrorKind::NotFound, |_| true)
}

fn no_agent(id: &str) -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, format!("no agent {id}"))
}

pub(super) fn lock_beside(folder: &Path) -> PathBuf {
    let id = folder.file_name().unwrap_or_default().as_encoded_bytes();
    if id.len() + ".lock".len() <= NAME_MAX {
        return folder.to_owned();
    }
    folder.with_file_name(format!(".{}", cooee_base::sha256(id)))
}

/// Holds agent `id`'s lock until the returned file is dropped, whether or not it has a folder: `agents/<id>.lock` (the id's hash for one too long for that), beside the folder, so it stays put when the folder is moved, deleted or made.
pub fn hold(config: &Path, id: &str) -> io::Result<fs::File> {
    if !is_id(id) {
        return Err(no_agent(id));
    }
    crate::locked(&lock_beside(&dir(config, id)))
}

/// Agent `id`'s folder.
pub fn home(config: &Path, id: &str) -> io::Result<Home> {
    let path = dir(config, id);
    if !is_id(id) {
        return Err(no_agent(id));
    }
    let folder = fs::File::open(&path).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => no_agent(id),
        _ => e,
    })?;
    if !path.join("agent.toml").is_file() {
        return Err(no_agent(id));
    }
    Ok(Home {
        path,
        folder: shared(folder)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_folder_is_open_once_however_many_homes_name_it() {
        let dir = crate::scratch::owned(
            std::env::temp_dir().join(format!("cooee-home-shared-{}", std::process::id())),
        );
        fs::remove_dir_all(&dir).ok();
        let bot = |at: &str| {
            fs::create_dir_all(dir.join(at)).unwrap();
            fs::write(dir.join(at).join("agent.toml"), "").unwrap();
        };
        bot("agents/ada");
        let homes: Vec<Home> = (0..300).map(|_| home(&dir, "ada").unwrap()).collect();
        assert!(
            homes
                .iter()
                .all(|h| Arc::ptr_eq(&h.folder, &homes[0].folder))
        );
        fs::rename(dir.join("agents/ada"), dir.join("away")).unwrap();
        bot("agents/ada");
        let other = home(&dir, "ada").unwrap();
        assert!(!Arc::ptr_eq(&other.folder, &homes[0].folder));
        assert_eq!(homes[0].hold().unwrap_err().kind(), io::ErrorKind::NotFound);
        drop(other.hold().unwrap());
    }

    #[test]
    fn a_home_is_gone_once_deleted_but_not_while_archived_or_held() {
        let dir = crate::scratch::owned(
            std::env::temp_dir().join(format!("cooee-home-gone-{}", std::process::id())),
        );
        fs::remove_dir_all(&dir).ok();
        let (at, archive) = (dir.join("agents/ada"), dir.join("agents").join(ARCHIVE));
        fs::create_dir_all(&at).unwrap();
        fs::create_dir_all(&archive).unwrap();
        fs::write(at.join("agent.toml"), "").unwrap();
        let h = home(&dir, "ada").unwrap();
        assert!(!h.gone());
        fs::rename(&at, archive.join("ada")).unwrap();
        assert!(!h.gone());
        fs::rename(archive.join("ada"), dir.join("away")).unwrap();
        let held = hold(&dir, "ada").unwrap();
        assert!(!h.gone());
        assert_eq!(h.try_hold().unwrap_err().kind(), io::ErrorKind::WouldBlock);
        drop(held);
        assert!(h.gone());
    }

    #[test]
    fn ids_are_lowercase_letters_digits_and_hyphens() {
        let long = ["a".repeat(64), "a".repeat(65), "a".repeat(255)];
        let short = ["a", "7", "-", "-a", "a-"];
        for id in short.into_iter().chain(long.iter().map(String::as_str)) {
            assert!(is_id(id), "{id}");
        }
        for id in ["", "A", "a_b", "a b", "a\n", "a.b", "../x", "é"] {
            assert!(!is_id(id), "{id:?}");
        }
    }
}
