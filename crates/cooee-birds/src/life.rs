//! Ambient idle life: blinks, glances, head turns, hops (port of `BirdLife.swift`).

mod ambient;

pub use ambient::{Ambient, WINDOW};

use crate::curve::bird_curve::{bump, hold};
use crate::frame::BirdFrame;
use cooee_proto::BirdSpecies;

/// An ambient move a resting bird makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BirdMove {
    Glance,
    HeadTurn,
    WeightShift,
    Flutter,
    Hop,
    Laugh,
}

impl BirdMove {
    /// Its reference name; weighted picks iterate moves sorted by it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Glance => "glance",
            Self::HeadTurn => "headTurn",
            Self::WeightShift => "weightShift",
            Self::Flutter => "flutter",
            Self::Hop => "hop",
            Self::Laugh => "laugh",
        }
    }

    /// Applies the move `time` seconds in.
    pub fn apply(self, time: f32, length: f32, target: [f32; 2], frame: &mut BirdFrame) {
        match self {
            Self::Glance => {
                let k = hold(time, 0.2, (length - 0.4).max(0.0));
                frame.gaze = [frame.gaze[0] + target[0] * k, frame.gaze[1] + target[1] * k];
            }
            Self::HeadTurn => {
                let k = hold(time, 0.6, (length - 1.2).max(0.0));
                frame.gaze = [frame.gaze[0] + target[0] * k, frame.gaze[1] + target[1] * k];
            }
            Self::WeightShift => {
                frame.mood[1] += target[0] * hold(time, 0.5, (length - 1.0).max(0.0));
            }
            Self::Flutter => frame.flutter = frame.flutter.max(bump(time, 0.0, 0.9)),
            Self::Hop => {
                let twice = if target[1] > 0.5 {
                    bump(time, length * 1.2, length)
                } else {
                    0.0
                };
                frame.mood[2] += target[0] * (bump(time, 0.0, length) + twice);
            }
            Self::Laugh => {
                frame.mood[3] = frame.mood[3].max(hold(time, 0.15, (length - 0.3).max(0.0)));
            }
        }
    }
}

/// A species' temperament: how often and how far it moves.
#[derive(Debug, Clone, PartialEq)]
pub struct Personality {
    pub gap: (f32, f32),
    pub blink_gap: (f32, f32),
    /// Move weights, sorted by [`BirdMove::name`].
    pub weights: Vec<(BirdMove, f32)>,
    pub reach: f32,
    pub pace: f32,
}

impl Personality {
    fn make(
        gap: (f32, f32),
        blink_gap: (f32, f32),
        weights: &[(BirdMove, f32)],
        reach: f32,
        pace: f32,
    ) -> Self {
        let mut weights = weights.to_vec();
        weights.sort_by_key(|(m, _)| m.name());
        Self {
            gap,
            blink_gap,
            weights,
            reach,
            pace,
        }
    }

    /// The default temperament (the budgie's).
    #[must_use]
    pub(crate) fn standard() -> Self {
        use BirdMove::{Flutter, Glance, HeadTurn, Hop, WeightShift};
        let weights = [
            (Glance, 2.0),
            (HeadTurn, 2.0),
            (WeightShift, 2.0),
            (Flutter, 1.0),
            (Hop, 0.5),
        ];
        Self::make((3.0, 9.0), (2.5, 6.0), &weights, 1.0, 1.0)
    }

    /// A species' temperament. Species without a reference temperament get [`Self::standard`].
    #[must_use]
    pub fn of(species: BirdSpecies) -> Self {
        use BirdMove::{Flutter, Glance, HeadTurn, Hop, Laugh, WeightShift};
        match species {
            BirdSpecies::Kookaburra => Self::make(
                (1.6, 5.0),
                (2.0, 5.0),
                &[
                    (Glance, 2.0),
                    (HeadTurn, 1.5),
                    (WeightShift, 3.0),
                    (Flutter, 2.0),
                    (Hop, 1.0),
                    (Laugh, 1.6),
                ],
                1.0,
                1.15,
            ),
            BirdSpecies::Galah => Self::make(
                (2.5, 7.0),
                (2.5, 6.0),
                &[
                    (Glance, 1.0),
                    (HeadTurn, 3.0),
                    (WeightShift, 2.5),
                    (Flutter, 1.5),
                    (Hop, 1.5),
                ],
                1.45,
                0.9,
            ),
            BirdSpecies::Cockatoo => Self::make(
                (1.2, 3.6),
                (2.0, 5.0),
                &[
                    (Glance, 3.0),
                    (HeadTurn, 1.0),
                    (WeightShift, 1.0),
                    (Flutter, 3.0),
                    (Hop, 2.5),
                ],
                1.1,
                1.6,
            ),
            BirdSpecies::Wren => Self::make(
                (6.0, 14.0),
                (3.5, 8.0),
                &[
                    (Glance, 3.0),
                    (HeadTurn, 2.5),
                    (WeightShift, 0.4),
                    (Flutter, 0.3),
                    (Hop, 0.2),
                ],
                0.7,
                0.7,
            ),
            _ => Self::standard(),
        }
    }
}

/// A seeded splitmix64 stream, so a bird's life replays identically.
#[derive(Debug, Clone)]
pub struct Seeded {
    state: u64,
}

impl Seeded {
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// A float in `0..1` with 24 bits of precision.
    pub fn unit(&mut self) -> f32 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.state;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        u24_to_f32((mixed ^ (mixed >> 31)) >> 40) / 16_777_216.0
    }

    /// A float in a closed range.
    pub fn pick(&mut self, range: (f32, f32)) -> f32 {
        range.0 + self.unit() * (range.1 - range.0)
    }

    /// -1 or 1.
    pub fn side(&mut self) -> f32 {
        self.coin(0.5) * 2.0 - 1.0
    }

    /// 1 with `chance`, else 0.
    pub(crate) fn coin(&mut self, chance: f32) -> f32 {
        if self.unit() < chance { 1.0 } else { 0.0 }
    }
}

fn u24_to_f32(value: u64) -> f32 {
    let lo = f32::from(u16::try_from(value & 0xffff).unwrap_or(0));
    let hi = f32::from(u8::try_from((value >> 16) & 0xff).unwrap_or(0));
    hi * 65_536.0 + lo
}

/// What an act does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActKind {
    Blink,
    DoubleBlink,
    Move(BirdMove),
}

/// One scheduled ambient act.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BirdAct {
    pub kind: ActKind,
    pub start: f32,
    pub length: f32,
    pub target: [f32; 2],
}

impl BirdAct {
    /// When the act (and its settle) is over.
    #[must_use]
    pub fn ends(&self) -> f32 {
        let twice = self.kind == ActKind::Move(BirdMove::Hop) && self.target[1] > 0.5;
        self.start + self.length * if twice { 2.2 } else { 1.0 } + 0.3
    }

    /// Applies the act `time` seconds after it starts.
    pub fn apply(&self, time: f32, frame: &mut BirdFrame) {
        match self.kind {
            ActKind::Blink => frame.blink = frame.blink.max(bump(time, 0.0, self.length)),
            ActKind::DoubleBlink => {
                let second = bump(time, self.length + 0.1, self.length);
                frame.blink = frame.blink.max(bump(time, 0.0, self.length)).max(second);
            }
            ActKind::Move(m) => m.apply(time, self.length, self.target, frame),
        }
    }
}
