//! Closing the terminals cooee is done with. One shed can't close *yet* (a dropped link, shed restarting) is kept in
//! `data/discarded` and closed again on the next reattach, even after cooee restarts, so it can't keep running unseen.
//! One shed will never close (it refuses the call itself) is dropped with a note: retrying it would only fail again.
//! A terminal that is already gone counts as closed (`Calls::close` says so).

use std::{collections::BTreeSet, fs, path::Path};

use cooee_core::{Calls as _, ShedError, shed_proto::ErrorCode};

use super::{Hub, lock};

/// The kept terminals' file in the data folder, one name a line.
const KEPT: &str = "discarded";

impl Hub {
    /// Closes `terminal`, keeping it to retry when shed can't close it yet.
    pub(super) fn discard(&self, terminal: &str) {
        if !self.closed(terminal) {
            let mut kept = lock(&self.discarded);
            kept.insert(terminal.to_owned());
            self.save_kept(&kept);
        }
    }

    /// Tries each kept terminal again; the ones shed still can't close stay kept.
    pub(super) fn discard_kept(&self) {
        let tried = lock(&self.discarded).clone();
        if tried.is_empty() {
            return;
        }
        let done: BTreeSet<&String> = tried.iter().filter(|t| self.closed(t)).collect();
        let mut kept = lock(&self.discarded);
        kept.retain(|t| !done.contains(t));
        self.save_kept(&kept);
    }

    /// Whether cooee is done with `terminal`: shed closed it, or never will.
    fn closed(&self, terminal: &str) -> bool {
        match self.shed.close(terminal) {
            Ok(()) => true,
            Err(e) if not_yet(&e) => {
                cooee_core::note!("cooee: {terminal}: {e}: closing it again on the next reattach");
                false
            }
            Err(e) => {
                cooee_core::note!(
                    "cooee: {terminal}: {e}: shed won't close it, so cooee stops trying"
                );
                true
            }
        }
    }

    fn save_kept(&self, kept: &BTreeSet<String>) {
        let path = self.data.join(KEPT);
        let mut text = kept
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n");
        text.push('\n');
        if let Err(e) = cooee_core::write_private(&path, text.as_bytes()) {
            cooee_core::note!("cooee: {}: {e}", path.display());
        }
    }
}

/// The terminals an earlier run kept to close (see [`Hub::discard`]).
pub(super) fn kept(data: &Path) -> BTreeSet<String> {
    let text = fs::read_to_string(data.join(KEPT)).unwrap_or_default();
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Whether `e` can pass: shed unreachable or restarting, a machine link down, or the process not yet ended.
fn not_yet(e: &ShedError) -> bool {
    match e {
        ShedError::Io { .. } | ShedError::Version { .. } => true,
        ShedError::Rpc(_) => matches!(
            e.code(),
            Some(ErrorCode::Internal | ErrorCode::NoLink | ErrorCode::StillRunning)
        ),
        ShedError::Bad(_) => false,
    }
}

#[cfg(test)]
mod tests;
