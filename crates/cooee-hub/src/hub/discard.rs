use std::{collections::BTreeSet, fs, path::Path};

use cooee_core::{Calls as _, ShedError, shed_proto::ErrorCode};

use super::{Hub, away::machine, lock};

const KEPT: &str = "discarded";

impl Hub {
    pub(super) fn discard(&self, terminal: &str) {
        if !self.closed(terminal) {
            let mut kept = lock(&self.discarded);
            kept.insert(terminal.to_owned());
            self.save_kept(&kept);
        }
    }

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

    pub(super) fn discard_there(&self) {
        let there = lock(&self.discarded)
            .iter()
            .find(|t| machine(t).is_some())
            .cloned();
        let back = |t: &String| !self.shed.get(t).is_err_and(|e| not_yet(&e));
        if there.as_ref().is_some_and(back) {
            self.discard_kept();
        }
    }

    pub(super) fn discard_first(&self, terminal: &str) {
        let kept = lock(&self.discarded).contains(terminal);
        if kept {
            self.discard_kept();
        }
    }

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

pub(super) fn kept(data: &Path) -> BTreeSet<String> {
    let text = fs::read_to_string(data.join(KEPT)).unwrap_or_default();
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect()
}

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
