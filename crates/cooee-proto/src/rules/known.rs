mod build;
mod files;
mod find;
mod git;
mod line;
mod options;
mod scripts;
mod search;
mod sed;
mod text;
mod tools;
mod walk;

use std::path::Path;

use super::rule::outside;
use crate::action::Action;

/// Whether command `a` runs without asking in its space `folder`: it is a simple line, and every command in it is known to be safe and stays inside, or `saved` answers for that one, given its text and where it runs.
#[must_use]
pub fn runs_alone(a: &Action, folder: &Path, saved: walk::Saved<'_>) -> bool {
    let at = a.folder.as_deref().unwrap_or_default();
    !outside(at, folder) && walk::safe(&a.subject, folder, &folder.join(at), saved)
}
