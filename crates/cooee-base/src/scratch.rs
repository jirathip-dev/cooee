use std::{cell::RefCell, fs, path::PathBuf};

struct Owned(RefCell<Vec<PathBuf>>);

impl Drop for Owned {
    fn drop(&mut self) {
        for p in self.0.get_mut().drain(..) {
            fs::remove_dir_all(&p).or_else(|_| fs::remove_file(&p)).ok();
        }
    }
}

thread_local!(static OWNED: Owned = const { Owned(RefCell::new(Vec::new())) });

#[must_use]
pub(crate) fn owned(path: PathBuf) -> PathBuf {
    OWNED.with(|o| o.0.borrow_mut().push(path.clone()));
    path
}
