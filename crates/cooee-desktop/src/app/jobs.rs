use crate::app::Desk;
use crate::features::groups::look;
use crate::features::home::state::Row;
use crate::shared::birds::Job;
use cooee_birds::{BirdCue, BirdLook};
use cooee_proto::BirdMood;
use std::collections::HashSet;

const HEADER: u32 = 224;
const PINNED: u32 = 240;
const ROW: u32 = 192;

pub(crate) fn row_key(row: &Row) -> String {
    if row.lane.mood() == BirdMood::Idle {
        still_key(row.bird)
    } else {
        format!("row:active:{}", row.thread)
    }
}

pub(crate) fn still_key(look: BirdLook) -> String {
    format!("row:idle:{}", look.portrait(false).index)
}

pub(crate) fn home_look() -> BirdLook {
    BirdLook::of(Some("galah"), "chief")
}

impl Desk {
    pub(crate) fn bird_jobs(&self) -> Vec<Job> {
        let mut jobs = Vec::new();
        if let Some(wait) = &self.portrait.opening {
            jobs.push(Job {
                key: "header".into(),
                look: wait.bird,
                mood: BirdMood::Idle,
                side: HEADER,
                cue: if wait.failed.is_some() {
                    BirdCue::Rest
                } else {
                    BirdCue::Waiting
                },
            });
        } else if let Some(chat) = &self.chat.open {
            if let Some(now) = self.activity() {
                jobs.push(Job {
                    key: "activity".into(),
                    look: now.bird,
                    side: 112,
                    cue: now.cue,
                    mood: now.mood,
                });
            }
            jobs.push(Job {
                key: "header".into(),
                look: chat.bird,
                mood: chat.mood(),
                side: HEADER,
                cue: BirdCue::Ready,
            });
        }
        self.home_jobs(&mut jobs);
        jobs
    }

    fn home_jobs(&self, jobs: &mut Vec<Job>) {
        if self.link.is_some() && self.home.data.is_none() && self.home.problem.is_none() {
            jobs.push(Job {
                key: "home-load".into(),
                look: home_look(),
                mood: BirdMood::Idle,
                side: 160,
                cue: BirdCue::Waiting,
            });
        }
        for p in &self.home.sidebar.pinned {
            jobs.push(Job {
                key: format!("pin:{}", p.id),
                look: p.bird,
                mood: p.lane.mood(),
                side: PINNED,
                cue: BirdCue::Rest,
            });
        }
        let mut idle = HashSet::new();
        let rows = &self.home.sidebar.rows;
        let members = rows.iter().flat_map(|r| &r.members);
        let seats = self.home.bots.iter().chain(members).map(look);
        for look in self.sheet_birds().into_iter().chain(seats) {
            let key = still_key(look);
            if idle.insert(key.clone()) {
                jobs.push(Job {
                    key,
                    look,
                    mood: BirdMood::Idle,
                    side: ROW,
                    cue: BirdCue::Rest,
                });
            }
        }
        for r in rows.iter().filter(|r| r.members.is_empty()) {
            let key = row_key(r);
            if r.lane.mood() == BirdMood::Idle && !idle.insert(key.clone()) {
                continue;
            }
            jobs.push(Job {
                key,
                look: r.bird,
                mood: r.lane.mood(),
                side: ROW,
                cue: BirdCue::Rest,
            });
        }
    }
}
