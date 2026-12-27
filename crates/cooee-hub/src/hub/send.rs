use std::fs;

use cooee_core::{Body, Item, Kind, Queued, Via, agents};

use super::{Hub, HubError, live::Live, lock, now, refused};

mod deliver;
mod unsure;

pub(super) use unsure::{PROOF_WAIT, Proof, given, turn_in, turn_of};

/// A file sent with a message: its name on the phone and its bytes.
pub struct Upload {
    /// The name it had (only its safe characters are kept).
    pub name: String,
    /// Its bytes.
    pub data: Vec<u8>,
}

impl Hub {
    /// Sends the owner's message with its `files`, sent `via` voice or typed: once per `random_id` (a retry of a stored send returns it again).
    pub fn send(
        &self,
        id: &str,
        text: &str,
        random_id: &str,
        files: &[Upload],
        via: Option<Via>,
    ) -> Result<Item, HubError> {
        let live = self.live(id)?;
        if lock(&live).meta.kind == Kind::Room {
            return self.room_send(&live, text, random_id, files);
        }
        if let Some(item) = self.mentioned(&live, text, random_id, files)? {
            return Ok(item);
        }
        self.send_after(id, text, random_id, files, "", via)
    }

    pub(super) fn send_after(
        &self,
        id: &str,
        text: &str,
        random_id: &str,
        files: &[Upload],
        before: &str,
        via: Option<Via>,
    ) -> Result<Item, HubError> {
        self.send_made(id, random_id, before, |l| {
            l.not_first(random_id)?;
            Ok(Queued {
                via,
                ..self.take(l, text, random_id, files)?
            })
        })
    }

    pub(super) fn send_made(
        &self,
        id: &str,
        random_id: &str,
        before: &str,
        make: impl FnOnce(&Live) -> Result<Queued, HubError>,
    ) -> Result<Item, HubError> {
        let live = self.live(id)?;
        let mut l = Self::first_settled(&live, random_id);
        if let Some(item) = Self::sent(&l, random_id) {
            return Ok(item);
        }
        super::queue::on_its_way(&l, random_id)?;
        l.not_yours()?;
        let q = make(&l)?;
        l.sending.push(q.random_id.clone());
        drop(l);
        self.deliver(&live, q, before)
    }

    pub(super) fn sent(live: &Live, random_id: &str) -> Option<Item> {
        let mine = |i: &&Item| matches!(&i.body, Body::You { random_id: r, .. } if r == random_id);
        live.chat.items.iter().rev().find(mine).cloned()
    }

    pub(super) fn take(
        &self,
        live: &Live,
        text: &str,
        random_id: &str,
        files: &[Upload],
    ) -> Result<Queued, HubError> {
        Self::sendable(live, text, !files.is_empty())?;
        Ok(Queued {
            text: text.to_owned(),
            random_id: random_id.to_owned(),
            files: self.keep(&live.meta.id, files)?,
            ..Queued::default()
        })
    }

    pub(super) fn sendable(live: &Live, text: &str, files: bool) -> Result<(), HubError> {
        if live.meta.closed || (text.trim().is_empty() && !files) {
            return Err(HubError::Refused(
                "the thread is closed or the message empty".to_owned(),
            ));
        }
        Ok(())
    }

    pub(super) fn keep(&self, id: &str, files: &[Upload]) -> Result<Vec<String>, HubError> {
        let dir = self.files.join(id);
        fs::create_dir_all(&dir).map_err(|e| refused(&dir, &e))?;
        let stamp = now();
        let mut names = Vec::new();
        for (i, f) in files.iter().enumerate() {
            let base = f.name.rsplit(['/', '\\']).next().unwrap_or_default();
            let safe: String = base
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || "._-".contains(c) {
                        c
                    } else {
                        '_'
                    }
                })
                .take(80)
                .collect();
            let name = format!("{stamp}-{i}-{}", safe.trim_start_matches('.'));
            let path = dir.join(&name);
            cooee_core::write_private(&path, &f.data).map_err(|e| refused(&path, &e))?;
            names.push(name);
        }
        Ok(names)
    }

    fn compose(&self, l: &Live, q: &Queued, before: &str) -> String {
        let spoken = (q.via == Some(Via::Voice)).then(|| {
            agents::find(self.config_dir(), &self.data, &l.meta.profile)
                .ok()
                .and_then(|a| a.spoken)
                .unwrap_or_else(|| agents::SPOKEN.to_owned())
        });
        let text = match spoken.filter(|s| !s.trim().is_empty()) {
            Some(s) => format!("{}\n\n{}", s.trim_end(), q.text),
            None => q.text.clone(),
        };
        if before.trim().is_empty() {
            text
        } else {
            format!("{}\n\n{text}", before.trim_end())
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt as _};

    use super::Upload;
    use crate::hub::tests::{hub, scratch};

    #[test]
    fn an_upload_is_kept_owner_only() {
        let dir = scratch("upload-private");
        let hub = hub(&dir);
        let up = Upload {
            name: "../a b.txt".to_owned(),
            data: b"hi".to_vec(),
        };
        let names = hub.keep("t1", &[up]).unwrap();
        let path = hub.files.join("t1").join(&names[0]);
        assert_eq!(fs::read(&path).unwrap(), b"hi");
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "{mode:o}");
        fs::remove_dir_all(&dir).ok();
    }
}
