use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

use cooee_core::api::Listing;

use super::{Hub, HubError, Seed, lock, outside, refused};

fn dirs(dir: &Path, hidden: bool) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| hidden || !e.file_name().to_string_lossy().starts_with('.'))
        .map(|e| e.path())
        .collect();
    out.sort();
    out
}

fn in_home(path: Option<&Path>) -> Result<(PathBuf, PathBuf), HubError> {
    let home = cooee_core::env_var("HOME").map_or_else(PathBuf::new, PathBuf::from);
    let real = home.canonicalize().unwrap_or_default();
    let path = path.unwrap_or(&home);
    match path.canonicalize() {
        Ok(p) if p.is_dir() && p.starts_with(&real) && real.has_root() => {
            let rest = p.strip_prefix(&real).unwrap_or(&p);
            let p = if rest.as_os_str().is_empty() {
                home.clone()
            } else {
                home.join(rest)
            };
            Ok((p, home))
        }
        _ => Err(HubError::Refused(format!(
            "{} is not a folder in your home folder",
            path.display()
        ))),
    }
}

pub(super) struct State {
    pub(super) roots: Mutex<Vec<PathBuf>>,
}

impl State {
    pub(super) fn open(seed: &Seed<'_>) -> Self {
        Self {
            roots: Mutex::new(seed.config.roots.clone()),
        }
    }
}

impl Hub {
    pub(super) fn place(&self, folder: &Path) -> Result<PathBuf, HubError> {
        if folder.as_os_str().is_empty() {
            return Ok(PathBuf::new());
        }
        if cooee_core::env_var("HOME").is_some_and(|h| Path::new(&h) == folder) {
            return folder.canonicalize().map_err(|_| outside(folder));
        }
        self.allowed(folder).ok_or_else(|| outside(folder))
    }

    pub(super) fn allowed(&self, folder: &Path) -> Option<PathBuf> {
        let folder = folder.canonicalize().ok()?;
        let inside = |root: &PathBuf| root.canonicalize().is_ok_and(|r| folder.starts_with(r));
        lock(&self.areas.folders.roots)
            .iter()
            .any(inside)
            .then_some(folder)
    }

    fn in_root(&self, folder: &Path) -> Option<PathBuf> {
        let real = folder.canonicalize().ok().filter(|p| p.is_dir())?;
        lock(&self.areas.folders.roots).iter().find_map(|root| {
            let rest = real.strip_prefix(root.canonicalize().ok()?).ok()?;
            Some(if rest.as_os_str().is_empty() {
                root.clone()
            } else {
                root.join(rest)
            })
        })
    }

    /// Settings › Folders and the persona's folder browser: the folders inside `path` (default the home folder; hidden ones if `hidden`), and the roots.
    pub fn browse(&self, path: Option<&Path>, hidden: bool) -> Result<Listing, HubError> {
        let (path, home) = match path.and_then(|p| self.in_root(p)) {
            Some(p) => (p, in_home(None)?.1),
            None => in_home(path)?,
        };
        let names = dirs(&path, hidden).into_iter().filter_map(|d| {
            let name = d.file_name()?.to_string_lossy();
            Some(name.into_owned())
        });
        let roots = lock(&self.areas.folders.roots).clone();
        Ok(Listing {
            dirs: names.collect(),
            path,
            home,
            folders: roots.iter().flat_map(|r| dirs(r, false)).collect(),
            roots,
        })
    }

    /// Adds folder `path` (inside the home folder) to the config file's roots as they are now, or removes it (as listed), and allows what the file then holds.
    pub fn set_root(&self, path: &Path, add: bool) -> Result<Vec<PathBuf>, HubError> {
        let mut roots = lock(&self.areas.folders.roots);
        let added = add.then(|| in_home(Some(path))).transpose()?;
        let Some(config) = &self.config else {
            return Err(HubError::Refused(
                "there is no config file to save roots in".to_owned(),
            ));
        };
        let changed = cooee_core::change_roots(config, |now| match added {
            Some((path, _)) if !now.contains(&path) => now.push(path),
            Some(_) => {}
            None => now.retain(|r| r != path),
        });
        *roots = changed.map_err(|e| refused(config, &e))?;
        Ok(roots.clone())
    }

    /// Makes folder `name` inside `parent` (a root or inside one); returns its path.
    pub fn new_folder(&self, parent: &Path, name: &str) -> Result<PathBuf, HubError> {
        let mut parts = Path::new(name).components();
        let plain = matches!(parts.next(), Some(std::path::Component::Normal(_)))
            && parts.next().is_none()
            && !name.contains('/')
            && !name.starts_with('.');
        if !plain {
            return Err(HubError::Refused(format!("{name:?} is not a folder name")));
        }
        if self.allowed(parent).is_none() {
            return Err(outside(parent));
        }
        let path = parent.join(name);
        fs::create_dir(&path).map_err(|e| refused(&path, &e))?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use cooee_core::{Config, Providers, Shed};

    use super::{super::tests::scratch, *};

    #[test]
    fn two_servers_removing_a_folder_each_never_bring_one_back() {
        let dir = scratch("roots");
        let path = dir.join("config.toml");
        fs::write(&path, "roots = [\"/a\", \"/b\", \"/c\"]\n").unwrap();
        let open = |data: &str| {
            Hub::open(Seed {
                shed: Shed::new(Some(&dir.join("no-shed-dir"))),
                providers: Providers::default(),
                data: &dir.join(data),
                config: &Config::load(&path).unwrap(),
            })
            .unwrap()
        };
        let (one, two) = (open("one"), open("two"));
        assert_eq!(one.set_root(Path::new("/a"), false).unwrap().len(), 2);
        let left = two.set_root(Path::new("/b"), false).unwrap();
        assert_eq!(left, [PathBuf::from("/c")]);
        assert_eq!(Config::load(&path).unwrap().roots, left);
        assert_eq!(two.browse(None, false).unwrap().roots, left);
    }
}
