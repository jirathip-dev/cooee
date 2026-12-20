//! A stage of live birds: poses, touches, moves and moods over time (port of `StageScene.swift`).

use crate::catalog::BirdLook;
use crate::curve::{PoseBlend, bird_curve, drift, eased, notice};
use crate::frame::BirdFrame;
use crate::life::{ActKind, Ambient, BirdAct, BirdMove, Personality};
use crate::moves::BallMove;
use crate::pose::{BirdPose, LaneState};
use serde::{Deserialize, Serialize};

/// How a bird is coming or going.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BirdArrival {
    #[default]
    Here,
    Arriving,
    Hatching,
    Loading,
    Leaving,
}

/// A touch on a live bird: a tap pokes it; a press and stroke pets it, `Pet` carrying the stroke's speed 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BirdTouch {
    Poke,
    PetBegan,
    Pet(f32),
    PetEnded,
    Hatch(crate::hatch::HatchBeat),
}

/// What the app tells the stage about one bird.
#[derive(Debug, Clone, PartialEq)]
pub struct StagedBird {
    pub id: String,
    pub look: BirdLook,
    pub state: LaneState,
    /// Where a needs-you card sits, for the bird to glance at.
    pub needs_at: Option<[f32; 2]>,
    /// An explicit pose, overriding the state's.
    pub pose: Option<BirdPose>,
    pub talk: f32,
    pub arrival: BirdArrival,
    pub pecking: bool,
}

impl StagedBird {
    /// A resting bird in `state`.
    #[must_use]
    pub fn new(id: impl Into<String>, look: BirdLook, state: LaneState) -> Self {
        Self {
            id: id.into(),
            look,
            state,
            needs_at: None,
            pose: None,
            talk: 0.0,
            arrival: BirdArrival::Here,
            pecking: false,
        }
    }

    /// The pose it shows.
    #[must_use]
    pub fn shown(&self) -> BirdPose {
        self.pose.unwrap_or_else(|| self.state.into())
    }
}

#[derive(Debug, Clone)]
struct Live {
    staged: StagedBird,
    blend: PoseBlend,
    seed: u64,
    poked: f32,
    done: Option<f32>,
    noticed: Option<[f32; 2]>,
    noticed_at: f32,
    pet: Option<(f32, Option<f32>)>,
    talk: (f32, f32),
    moving: Option<BallMove>,
    pecked: f32,
    began: bool,
}

fn is_look(kind: ActKind) -> bool {
    matches!(kind, ActKind::Move(BirdMove::Glance | BirdMove::HeadTurn))
}

impl Live {
    fn acts(&self, time: f32, drift: f32) -> Vec<BirdAct> {
        let acts = Ambient::around(
            time,
            &Personality::of(self.staged.look.species),
            self.seed,
            drift,
        );
        if self.noticed.is_some() {
            return acts.into_iter().filter(|a| !is_look(a.kind)).collect();
        }
        let (LaneState::Needs, Some(card)) = (self.staged.state, self.staged.needs_at) else {
            return acts;
        };
        acts.into_iter()
            .map(|a| {
                if is_look(a.kind) {
                    BirdAct { target: card, ..a }
                } else {
                    a
                }
            })
            .collect()
    }
}

/// The live stage.
#[derive(Debug, Clone)]
pub struct StageScene {
    live: Vec<Live>,
}

impl StageScene {
    /// A stage for `birds`, each with its own seeded life.
    #[must_use]
    pub fn new(birds: &[StagedBird], seed: u64) -> Self {
        let live = (0_u64..)
            .zip(birds)
            .map(|(index, bird)| Live {
                staged: bird.clone(),
                blend: PoseBlend::new(bird.shown()),
                seed: seed.wrapping_add(index.wrapping_mul(0x9E37_79B9)),
                poked: f32::NEG_INFINITY,
                done: None,
                noticed: None,
                noticed_at: f32::NEG_INFINITY,
                pet: None,
                talk: (0.0, 0.0),
                moving: None,
                pecked: f32::NEG_INFINITY,
                began: false,
            })
            .collect();
        Self { live }
    }

    /// Bird ids in stage order.
    #[must_use]
    pub fn ids(&self) -> Vec<&str> {
        self.live.iter().map(|l| l.staged.id.as_str()).collect()
    }

    fn index(&self, id: &str) -> Option<usize> {
        self.live.iter().position(|l| l.staged.id == id)
    }

    /// Takes the app's latest view of each bird at `time`.
    pub fn update(&mut self, birds: &[StagedBird], time: f32) {
        for bird in birds {
            let Some(live) = self.index(&bird.id).and_then(|i| self.live.get_mut(i)) else {
                continue;
            };
            let old = &live.staged;
            if BirdPose::from(bird.state) == BirdPose::Done
                && BirdPose::from(old.state) != BirdPose::Done
            {
                live.done = Some(time);
            }
            if old.pecking != bird.pecking {
                live.pecked = time;
            }
            live.moving = next_move(live.moving, old, bird, time, !live.began);
            live.began = true;
            live.staged = bird.clone();
            live.blend.turn(bird.shown(), time);
            let (level, at) = live.talk;
            let k = ((time - at) * 12.0).clamp(0.0, 1.0);
            live.talk = (level + (bird.talk - level) * k, time);
        }
    }

    /// Drops finished moves.
    pub fn step(&mut self, time: f32) {
        for live in &mut self.live {
            if live.moving.is_some_and(|m| m.done(time)) {
                live.moving = None;
            }
        }
    }

    /// A pointer near the bird (stage half-size units), or `None` when it leaves.
    #[cfg(test)]
    pub(crate) fn notice(&mut self, point: Option<[f32; 2]>, id: &str, time: f32) {
        let Some(live) = self.index(id).and_then(|i| self.live.get_mut(i)) else {
            return;
        };
        if point.is_some() && live.noticed.is_none() {
            live.noticed_at = time;
        }
        live.noticed = point;
    }

    /// A poke or pet.
    pub fn touch(&mut self, touch: BirdTouch, id: &str, time: f32) {
        let Some(live) = self.index(id).and_then(|i| self.live.get_mut(i)) else {
            return;
        };
        match touch {
            BirdTouch::Poke => live.poked = time,
            BirdTouch::PetBegan => live.pet = Some((time, None)),
            BirdTouch::Pet(_) => {
                if live.pet.is_none() {
                    live.pet = Some((time, None));
                }
            }
            BirdTouch::PetEnded => {
                if let Some((_, ended @ None)) = &mut live.pet {
                    *ended = Some(time);
                }
            }
            BirdTouch::Hatch(_) => {}
        }
    }

    /// The bird's frame at `time`, `hour` being the local wall-clock hour for its mood.
    #[must_use]
    pub fn frame(&self, id: &str, time: f32, hour: f32) -> Option<BirdFrame> {
        let bird = self.live.get(self.index(id)?)?;
        let mut frame = BirdFrame::new(bird.blend.pose()).at(time);
        bird.blend.apply(time, &mut frame);
        frame.gaze = notice::gaze(bird.noticed);
        frame.mood[0] = drift::gated(drift::value(hour, bird.done.map(|d| time - d)), frame.pose);
        if bird.moving.is_none() {
            Ambient::apply(&bird.acts(time, frame.mood[0]), time, &mut frame);
            notice::hover(time - bird.noticed_at, bird.noticed.is_some(), &mut frame);
        }
        frame.poke = bird_curve::poke(time - bird.poked);
        notice::perk(time - bird.poked, &mut frame);
        frame.talk = bird.talk.0;
        frame.pet = petting(bird.pet, time);
        let ramp = eased(((time - bird.pecked) / PoseBlend::SECONDS).clamp(0.0, 1.0));
        frame.peck = if bird.staged.pecking {
            ramp
        } else if bird.moving.is_none() {
            1.0 - ramp
        } else {
            0.0
        };
        frame.facing = frame.peck;
        if let Some(m) = bird.moving {
            m.apply(time, &mut frame);
        }
        Some(frame)
    }
}

fn next_move(
    current: Option<BallMove>,
    old: &StagedBird,
    new: &StagedBird,
    time: f32,
    first: bool,
) -> Option<BallMove> {
    use BirdArrival::{Arriving, Hatching, Leaving, Loading};
    match (new.arrival, current) {
        (Leaving, Some(BallMove::Leave { .. })) | (Loading, Some(BallMove::Loading { .. })) => {
            current
        }
        (Leaving, _) => Some(BallMove::Leave { start: time }),
        (_, Some(BallMove::Leave { .. })) => Some(BallMove::Enter { start: time }),
        (Loading, _) => Some(BallMove::Loading {
            since: time,
            arrived: None,
        }),
        (
            _,
            Some(BallMove::Loading {
                since,
                arrived: None,
            }),
        ) => Some(BallMove::Loading {
            since,
            arrived: Some(time),
        }),
        (Arriving, _) if first => Some(BallMove::Enter { start: time }),
        (Hatching, _) if first => Some(BallMove::Hatch { start: time }),
        _ => {
            let busy = matches!(
                new.state,
                LaneState::Working | LaneState::Fail | LaneState::Needs
            );
            let replied = old.pecking && !new.pecking && !first && !busy;
            if replied {
                Some(BallMove::Landed { start: time })
            } else {
                current
            }
        }
    }
}

fn petting(pet: Option<(f32, Option<f32>)>, time: f32) -> f32 {
    let Some((began, ended)) = pet else {
        return 0.0;
    };
    let rise = 0.3;
    let held = bird_curve::hold(time - began, rise, f32::INFINITY);
    ended.map_or(held, |e| held * (1.0 - ((time - e) / rise).clamp(0.0, 1.0)))
}

#[cfg(test)]
mod tests;
