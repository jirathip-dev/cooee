use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use super::Logins;
use crate::{
    Calls as _,
    shed_proto::{Account, Drift},
};

pub(super) struct LoginFile {
    pub(super) path: PathBuf,
    written: Option<SystemTime>,
}

fn written(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}

impl LoginFile {
    fn at(path: PathBuf) -> Self {
        let written = written(&path);
        Self { path, written }
    }

    pub(super) fn only_it_changed(&self, now: &Account) -> bool {
        now.drift == Some(Drift::Drifted) && written(&self.path) != self.written
    }
}

impl Logins {
    pub(super) fn login_file(&self, provider: &str, account: &str) -> Option<LoginFile> {
        let kept = self.record(provider)?.credentials.as_ref()?;
        let all = self.shed.accounts(Some(provider)).ok()?;
        let folder = match all.into_iter().find(|a| a.name == account)?.folder {
            Some(folder) => folder,
            None => Path::new(&crate::env_var("HOME")?).join(&kept.default_dir),
        };
        Some(LoginFile::at(folder.join(&kept.file)))
    }
}
