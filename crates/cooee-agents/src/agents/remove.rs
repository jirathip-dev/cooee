use std::{
    fs, io,
    path::{Path, PathBuf},
};

use super::{CHIEF, Home, Role, parse, refused};

fn not_chief(h: &Home) -> io::Result<()> {
    let file = h.path().join("agent.toml");
    match parse(&file) {
        Ok(a) if a.role == Role::Chief => Err(refused(
            "Chief can't be deleted: rename it instead.".to_owned(),
        )),
        Err(why) if h.path().ends_with(CHIEF) => Err(refused(format!(
            "Chief can't be deleted, and {} doesn't say whether this is Chief: {why}",
            file.display()
        ))),
        _ => Ok(()),
    }
}

fn at(path: &Path, e: &io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("{}: {e}", path.display()))
}

fn emptiable(dir: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(dir).map_err(|e| at(dir, &e))?;
    if !meta.is_dir() {
        return Ok(());
    }
    if meta.permissions().readonly() {
        return Err(at(dir, &io::ErrorKind::PermissionDenied.into()));
    }
    let mut inside = fs::read_dir(dir).map_err(|e| at(dir, &e))?;
    inside.try_for_each(|e| emptiable(&e?.path()))
}

fn set_aside(folder: &Path) -> io::Result<PathBuf> {
    let own = crate::hex(&crate::random(16)?);
    let aside = folder.with_file_name(format!(".deleted-{own}"));
    if fs::symlink_metadata(&aside).is_ok() {
        return Err(at(&aside, &io::ErrorKind::AlreadyExists.into()));
    }
    fs::rename(folder, &aside).map_err(|e| at(folder, &e))?;
    Ok(aside)
}

/// Deletes an agent's whole folder `h`, never Chief's or one that took its id since, with what `first` drops: both go, or an error leaves both; the agent is held throughout, and its chats stay.
pub fn remove(h: &Home, first: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    let _held = h.hold()?;
    not_chief(h)?;
    emptiable(h.path())?;
    let aside = set_aside(h.path())?;
    if let Err(why) = first() {
        return Err(match fs::rename(&aside, h.path()) {
            Ok(()) => why,
            Err(e) => {
                let stuck = format!("{why}; its folder is left at {}: {e}", aside.display());
                io::Error::new(why.kind(), stuck)
            }
        });
    }
    if let Err(e) = fs::remove_dir_all(&aside) {
        crate::note!(
            "cooee: {}: deleted, but files are left: {e}",
            aside.display()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests;
