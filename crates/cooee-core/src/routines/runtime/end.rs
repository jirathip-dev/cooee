//! Ending routines: an agent's `stop_routine`, the owner's answer to a keep-running card, and a routine's trigger and end in words.

use super::{Host, Runner};
use crate::{
    Body,
    routines::{Edit, End, Ended, Paused, Routine},
};

impl<H: Host> Runner<H> {
    /// `stop_routine` by thread `id`'s agent (`token`: its MCP token): routine `routine` ends now, when this chat made it; its chat gets the `Ended routine` line.
    pub fn stop(
        &self,
        (id, token): (&str, &str),
        routine: &str,
        now: u64,
    ) -> Result<String, String> {
        let from = self.hub.token_of(id, token)?;
        let r = self.change(|b| {
            let r = b.routines.iter_mut().find(|r| r.id == routine);
            let r = r.ok_or_else(|| format!("NO_ROUTINE: no routine {routine}"))?;
            if r.made_in != from.id {
                return Err(format!(
                    "NOT_YOURS: routine {routine} was made in another chat"
                ));
            }
            r.paused = Some(Paused::Ended(Ended {
                at: now,
                by: End::StopRoutine,
            }));
            Ok(r.clone())
        })?;
        let text = format!("Ended routine {}", r.name);
        self.hub.say(id, Body::Note { text: text.clone() })?;
        Ok(format!(
            "{text}. The owner can resume or delete it in Settings › routines."
        ))
    }

    /// The owner's answer to a routine's keep-running card (#897): `keep` resumes routine `id` and starts its counts over; else it ends now.
    pub fn keep(&self, id: &str, keep: bool, now: u64) -> Result<String, String> {
        if keep {
            let e = Edit {
                paused: Some(false),
                ..Edit::default()
            };
            self.edit(id, e, now)?;
            return Ok("kept running".to_owned());
        }
        self.change(|b| {
            let r = b.routines.iter_mut().find(|r| r.id == id);
            let r = r.ok_or_else(|| format!("no routine {id}"))?;
            r.paused = Some(Paused::Ended(Ended {
                at: now,
                by: End::Owner,
            }));
            Ok("stopped".to_owned())
        })
    }

    /// Routine `r`'s trigger in words, with its end.
    #[must_use]
    pub fn when(&self, r: &Routine, now: u64) -> String {
        let until = r.until(self.offset(now));
        if until.is_empty() {
            r.when()
        } else {
            format!("{} · {until}", r.when())
        }
    }
}
