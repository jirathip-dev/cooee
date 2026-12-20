//! Ball arrival/departure, loading spin and landing hop (port of `BirdMoves.swift`).

use crate::curve::{bird_curve::bump, eased};
use crate::frame::BirdFrame;
use crate::hatch::Hatch;
use std::f32::consts::{PI, TAU};

/// A critically damped spring.
pub mod spring {
    /// Position `time` after release from `start` at `speed`.
    #[must_use]
    pub fn settle(time: f32, start: f32, speed: f32, stiffness: f32) -> f32 {
        (start + (speed + stiffness * start) * time) * (-stiffness * time).exp()
    }

    /// Velocity `time` after release.
    #[must_use]
    pub(crate) fn speed(time: f32, start: f32, speed: f32, stiffness: f32) -> f32 {
        (-stiffness * time).exp() * (speed - stiffness * time * (speed + stiffness * start))
    }
}

/// How far a ball has opened into a bird.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Opening {
    pub progress: f32,
    pub rate: f32,
}

impl Opening {
    pub(crate) const STIFFNESS: f32 = 11.0;
    pub(crate) const KICK: f32 = 7.0;

    /// The spring-driven opening `time` after it starts.
    #[must_use]
    pub fn enter(time: f32) -> Self {
        let time = time.max(0.0);
        Self {
            progress: 1.0 - spring::settle(time, 1.0, -Self::KICK, Self::STIFFNESS),
            rate: -spring::speed(time, 1.0, -Self::KICK, Self::STIFFNESS),
        }
    }

    /// How much of a ball the bird still is.
    #[must_use]
    pub fn ball(&self) -> f32 {
        1.0 - eased(((self.progress - 0.35) / 0.62).clamp(0.0, 1.0))
    }

    /// Its size, overshooting slightly as it opens.
    #[must_use]
    pub fn scale(&self) -> f32 {
        self.progress * (2.4 - 1.4 * self.progress)
    }
}

/// A one-off stage move that takes over the bird's ambient life while it runs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BallMove {
    Enter { start: f32 },
    Loading { since: f32, arrived: Option<f32> },
    Leave { start: f32 },
    Landed { start: f32 },
    Hatch { start: f32 },
}

struct Plan {
    start: f32,
    target: f32,
    stiffness: f32,
}

impl BallMove {
    pub const TURNS: f32 = 1.5 * TAU;
    pub(crate) const LOOP_SPEED: f32 = TAU / (2.0 / 3.0);
    pub(crate) const SHUTTER: f32 = 1.0 / 120.0;
    pub(crate) const LEAVE_SECONDS: f32 = 0.5;
    pub(crate) const OPEN_GAP: f32 = 2.6;
    pub(crate) const HOP_AIR: f32 = 5.0 / 12.0;

    /// Whether the move is over at `time`.
    #[must_use]
    pub fn done(&self, time: f32) -> bool {
        match *self {
            Self::Enter { start } => time - start > 1.0,
            Self::Loading { since, arrived } => {
                arrived.is_some_and(|a| time - since > plan(a - since).start + 1.0)
            }
            Self::Leave { .. } => false,
            Self::Landed { start } => time - start > 14.0 / 12.0,
            Self::Hatch { start } => time - start > Hatch::SECONDS,
        }
    }

    /// Writes the move into a frame.
    pub fn apply(&self, time: f32, frame: &mut BirdFrame) {
        match *self {
            Self::Enter { start } => enter(time - start, frame),
            Self::Loading { since, arrived } => {
                loading(time - since, arrived.map(|a| a - since), frame);
            }
            Self::Leave { start } => leave((time - start).min(Self::LEAVE_SECONDS), frame),
            Self::Landed { start } => landed(time - start, frame),
            Self::Hatch { start } => Hatch::apply(time - start, frame),
        }
    }
}

fn enter(time: f32, frame: &mut BirdFrame) {
    let opening = Opening::enter(time);
    frame.spin = -BallMove::TURNS * (1.0 - opening.progress);
    frame.blur = BallMove::TURNS * opening.rate * BallMove::SHUTTER;
    frame.ball = opening.ball();
    frame.scale = opening.scale();
    frame.flutter = frame.flutter.max(bump(time, 0.3, 0.36));
    frame.blink = frame.blink.max(bump(time, 0.42, 0.17));
}

fn leave(time: f32, frame: &mut BirdFrame) {
    let opening = Opening::enter(0.6 * (1.0 - time / BallMove::LEAVE_SECONDS));
    frame.spin = BallMove::TURNS * (1.0 - opening.progress);
    frame.blur = BallMove::TURNS * opening.rate * 1.2 * BallMove::SHUTTER;
    frame.ball = opening.ball();
    frame.scale = if time >= BallMove::LEAVE_SECONDS {
        0.0
    } else {
        opening.scale()
    };
}

fn landed(time: f32, frame: &mut BirdFrame) {
    let air = BallMove::HOP_AIR;
    frame.facing = 1.0 - eased((time * 1.5).clamp(0.0, 1.0));
    let squash = 0.2 * (-(time - air) * 5.0).exp() * ((time - air) * TAU * 1.8).sin();
    frame.stretch = if time < air {
        -0.06 * (PI * time / air).sin()
    } else {
        squash
    };
    frame.lift = if time < air {
        0.12 * (PI * time / air).sin()
    } else {
        0.0
    };
    frame.flutter = frame.flutter.max(bump(time, 0.35, 0.65));
}

fn plan(arrived: f32) -> Plan {
    let speed = BallMove::LOOP_SPEED;
    let target = ((speed * arrived + 1.6) / TAU).ceil() * TAU;
    let start = arrived.max((target - BallMove::OPEN_GAP) / speed);
    Plan {
        start,
        target,
        stiffness: 2.0 * speed / (target - speed * start),
    }
}

fn loading(time: f32, arrived: Option<f32>, frame: &mut BirdFrame) {
    let speed = BallMove::LOOP_SPEED;
    let breath = 0.06 * (speed * time).sin();
    let Some(plan) = arrived.map(plan).filter(|p| time >= p.start) else {
        (frame.spin, frame.blur, frame.ball, frame.scale) =
            (speed * time, speed * BallMove::SHUTTER, 1.0, 1.0 + breath);
        return;
    };
    let start = speed * plan.start - plan.target;
    let since = time - plan.start;
    let left = spring::settle(since, start, speed, plan.stiffness);
    let progress = 1.0 - left / start;
    frame.spin = plan.target + left;
    frame.blur = spring::speed(since, start, speed, plan.stiffness) * BallMove::SHUTTER;
    frame.ball = Opening {
        progress,
        rate: 0.0,
    }
    .ball();
    frame.scale = 1.0 + breath * (1.0 - progress) + 0.1 * progress * (1.0 - progress);
    frame.flutter = frame.flutter.max(bump(since, 0.3, 0.36));
    frame.blink = frame.blink.max(bump(since, 0.42, 0.17));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pose::BirdPose;

    fn at(m: BallMove, time: f32) -> BirdFrame {
        let mut frame = BirdFrame::new(BirdPose::Idle);
        m.apply(time, &mut frame);
        frame
    }

    #[test]
    fn a_ball_spins_open_into_a_bird_and_spins_shut_to_leave() {
        let enter = BallMove::Enter { start: 0.0 };
        let first = at(enter, 0.0);
        assert!((first.ball - 1.0).abs() < 1e-5 && first.scale.abs() < 1e-5 && first.spin < -9.0);
        let open = at(enter, 1.0);
        assert!(open.ball < 0.01 && (open.scale - 1.0).abs() < 0.02 && open.spin.abs() < 0.1);
        assert!(enter.done(1.01) && !enter.done(0.9));
        let gone = at(BallMove::Leave { start: 0.0 }, 0.6);
        assert!(gone.scale.abs() < f32::EPSILON && gone.ball > 0.99);
    }

    #[test]
    fn loading_spins_until_it_arrives_then_lands_facing_forward() {
        let spinning = at(
            BallMove::Loading {
                since: 0.0,
                arrived: None,
            },
            1.0,
        );
        assert!(
            (spinning.ball - 1.0).abs() < f32::EPSILON
                && (spinning.spin - BallMove::LOOP_SPEED).abs() < 1e-4
        );
        let arrived = BallMove::Loading {
            since: 0.0,
            arrived: Some(1.0),
        };
        let p = plan(1.0);
        assert!(p.target % TAU < 1e-3 && p.start >= 1.0);
        let opened = at(arrived, p.start + 1.0);
        assert!(opened.ball < 0.05 && (opened.spin - p.target).abs() < 0.3);
        assert!(arrived.done(p.start + 1.01) && !arrived.done(p.start + 0.9));
        let landing = BallMove::Landed { start: 0.0 };
        assert!(
            at(landing, 0.2).lift > 0.05 && (at(landing, 0.0).facing - 1.0).abs() < f32::EPSILON
        );
        assert!(landing.done(1.2) && !landing.done(1.1));
    }
}
