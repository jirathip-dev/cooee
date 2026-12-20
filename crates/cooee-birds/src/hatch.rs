//! A new bird hatching from its egg (port of `BirdHatch.swift`).

use crate::curve::{bird_curve::bump, eased};
use crate::frame::BirdFrame;
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

/// A beat of a hatch, felt (haptics) and heard as it happens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HatchBeat {
    Wobble,
    Crack,
    Pop,
    Blink,
}

/// The hatch timeline.
pub struct Hatch;

const OUT: f32 = 1.95;
const SHAKE: f32 = 0.35;
const SINK: f32 = 2.2;

impl Hatch {
    pub(crate) const SECONDS: f32 = 2.5;
    pub(crate) const POP: f32 = 1.6;
    /// Each beat and the second it lands on.
    pub(crate) const BEATS: [(f32, HatchBeat); 8] = [
        (0.15, HatchBeat::Wobble),
        (0.45, HatchBeat::Wobble),
        (0.75, HatchBeat::Wobble),
        (1.0, HatchBeat::Crack),
        (1.2, HatchBeat::Crack),
        (1.4, HatchBeat::Crack),
        (Self::POP, HatchBeat::Pop),
        (2.3, HatchBeat::Blink),
    ];

    /// The beats landing in `(after, upto]` seconds, so a frame loop can fire each one once.
    #[cfg(test)]
    #[must_use]
    fn beats_between(after: f32, upto: f32) -> Vec<HatchBeat> {
        Self::BEATS
            .iter()
            .filter(|(at, _)| *at > after && *at <= upto)
            .map(|(_, b)| *b)
            .collect()
    }

    /// Writes the hatch `time` seconds in.
    pub fn apply(time: f32, frame: &mut BirdFrame) {
        let lid = eased(ramp(time, Self::POP, 0.45));
        let rise = ramp(time, Self::POP, OUT - Self::POP);
        let settle = eased(ramp(time, SINK, Self::SECONDS - SINK));
        frame.hatch = [1.0, wobble(time), cracked(time), lid];
        frame.shell = [ramp(time, OUT, SHAKE), settle];
        frame.scale = if time < Self::POP {
            0.6
        } else {
            0.6 + 0.4 * overshoot(rise)
        };
        frame.lift = if time < Self::POP {
            -0.05
        } else {
            (0.22 * eased(rise) - 0.05 * (1.0 - rise)) * (1.0 - settle)
        };
        let shaking = time - OUT;
        if shaking > 0.0 && shaking < SHAKE {
            frame.spin = 0.4 * (TAU * 7.0 * shaking).sin() * (1.0 - shaking / SHAKE);
        }
        frame.flutter = frame.flutter.max(bump(time, OUT, SHAKE));
        frame.blink = frame.blink.max(bump(time, 2.3, 0.17));
    }
}

fn wobble(time: f32) -> f32 {
    Hatch::BEATS
        .iter()
        .filter(|(_, b)| matches!(b, HatchBeat::Wobble | HatchBeat::Crack))
        .map(|&(at, beat)| {
            let since = time - at;
            if since <= 0.0 || since >= 0.3 {
                return 0.0;
            }
            let size = if beat == HatchBeat::Wobble {
                0.22
            } else {
                0.07
            };
            size * (TAU * since / 0.3).sin() * (1.0 - 0.5 * since / 0.3)
        })
        .sum()
}

fn cracked(time: f32) -> f32 {
    let (sum, count) = Hatch::BEATS
        .iter()
        .filter(|(_, b)| *b == HatchBeat::Crack)
        .fold((0.0, 0_u8), |(sum, count), (at, _)| {
            (sum + ramp(time, *at, 0.08), count + 1)
        });
    sum / f32::from(count.max(1))
}

fn ramp(time: f32, start: f32, length: f32) -> f32 {
    ((time - start) / length).clamp(0.0, 1.0)
}

fn overshoot(share: f32) -> f32 {
    1.0 + 2.7 * (share - 1.0).powi(3) + 1.7 * (share - 1.0).powi(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_beat_lands_on_time() {
        assert_eq!(Hatch::beats_between(0.0, 0.15), [HatchBeat::Wobble]);
        let first_six = Hatch::beats_between(0.0, 1.4);
        assert_eq!(first_six.len(), 6);
        assert_eq!(first_six[3..], [HatchBeat::Crack; 3]);
        assert_eq!(Hatch::beats_between(1.4, 1.6), [HatchBeat::Pop]);
        assert_eq!(Hatch::beats_between(1.6, 2.3), [HatchBeat::Blink]);
        assert_eq!(Hatch::beats_between(2.3, 9.0), []);
    }
}
