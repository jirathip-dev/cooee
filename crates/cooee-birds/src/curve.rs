//! Easing curves, pose blending, mood drift and noticing (port of `BirdPose.swift`).

use crate::frame::BirdFrame;
use crate::pose::BirdPose;

/// Shared animation curves.
pub mod bird_curve {
    use std::f32::consts::PI;

    /// A half-sine bump from `start` lasting `length`.
    #[must_use]
    pub(crate) fn bump(time: f32, start: f32, length: f32) -> f32 {
        let phase = (time - start) / length;
        if phase <= 0.0 || phase >= 1.0 {
            0.0
        } else {
            (phase * PI).sin()
        }
    }

    /// Eases up over `rise`, holds for `stay`, eases down over `rise`.
    #[must_use]
    pub fn hold(time: f32, rise: f32, stay: f32) -> f32 {
        let rising = (time / rise).clamp(0.0, 1.0);
        let down = ((time - rise - stay) / rise).clamp(0.0, 1.0);
        rising * rising * (3.0 - 2.0 * rising) * (1.0 - down * down * (3.0 - 2.0 * down))
    }

    /// A poke's jab and damped wobble, `time` seconds after it.
    #[must_use]
    pub(crate) fn poke(time: f32) -> f32 {
        if !time.is_finite() || time < 0.0 {
            return 0.0;
        }
        if time < 0.08 {
            return time / 0.08;
        }
        let settle = time - 0.08;
        ((-settle * 6.0).exp() * (settle * 2.0 * PI * 2.5).cos()).max(-0.4)
    }
}

/// A quarter-second cross-fade between two poses that can reverse mid-way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PoseBlend {
    pose: BirdPose,
    from: BirdPose,
    start: f32,
    start_weight: f32,
}

impl PoseBlend {
    /// Cross-fade length.
    pub(crate) const SECONDS: f32 = 0.25;

    /// A blend resting in `pose`.
    #[must_use]
    pub const fn new(pose: BirdPose) -> Self {
        Self {
            pose,
            from: pose,
            start: f32::NEG_INFINITY,
            start_weight: 0.0,
        }
    }

    /// The pose being turned to.
    #[must_use]
    pub const fn pose(&self) -> BirdPose {
        self.pose
    }

    /// The weight still on the `from` pose at `time`.
    #[must_use]
    pub(crate) fn weight(&self, time: f32) -> f32 {
        (self.start_weight - (time - self.start) / Self::SECONDS).max(0.0)
    }

    /// Starts turning to `next` at `time`.
    pub fn turn(&mut self, next: BirdPose, time: f32) {
        if next == self.pose {
            return;
        }
        let leaving = eased(self.weight(time));
        let shown = 1.0 - leaving;
        if next == self.from || shown >= leaving {
            self.start_weight = uneased(shown);
            self.from = self.pose;
        } else {
            self.start_weight = uneased(leaving);
        }
        (self.pose, self.start) = (next, time);
    }

    /// Writes the blend into a frame.
    pub fn apply(&self, time: f32, frame: &mut BirdFrame) {
        frame.pose = self.pose;
        frame.from = self.from;
        frame.weight = self.weight(time);
    }
}

/// Smoothstep easing of a 0–1 share.
#[must_use]
pub(crate) fn eased(weight: f32) -> f32 {
    weight * weight * (3.0 - 2.0 * weight)
}

fn uneased(share: f32) -> f32 {
    0.5 - ((1.0 - 2.0 * share.clamp(0.0, 1.0)).asin() / 3.0).sin()
}

/// Mood drift: sleepy late at night, perky after a reply lands.
pub mod drift {
    use crate::pose::BirdPose;

    /// How long a finished bird stays perky.
    pub(crate) const PERK_SECONDS: f32 = 600.0;

    /// Local wall-clock hour as a float.
    #[must_use]
    pub fn hour(hour: u32, minute: u32) -> f32 {
        f32::from(u16::try_from(hour).unwrap_or(12))
            + f32::from(u16::try_from(minute).unwrap_or(0)) / 60.0
    }

    /// Drift from -1 (sleepy) to 1 (perky).
    #[must_use]
    pub fn value(hour: f32, since_done: Option<f32>) -> f32 {
        let evening = smooth((hour - 22.0) / 1.5);
        let morning = 1.0 - smooth((hour - 5.0) / 1.5);
        let night = 0.85 * if hour >= 12.0 { evening } else { morning };
        let perk = since_done.map_or(0.0, |t| {
            if (0.0..PERK_SECONDS).contains(&t) {
                (-t / 180.0).exp() * (1.0 - t / PERK_SECONDS)
            } else {
                0.0
            }
        });
        (perk - night * (1.0 - perk)).clamp(-1.0, 1.0)
    }

    /// A bird that needs you or failed never looks sleepy or perky.
    #[must_use]
    pub(crate) fn gated(drift: f32, pose: BirdPose) -> f32 {
        if matches!(pose, BirdPose::Needs | BirdPose::Fail) {
            0.0
        } else {
            drift
        }
    }

    fn smooth(value: f32) -> f32 {
        let share = value.clamp(0.0, 1.0);
        share * share * (3.0 - 2.0 * share)
    }
}

/// Looking toward a nearby pointer and perking up when poked.
pub mod notice {
    use super::bird_curve;
    use crate::frame::BirdFrame;

    pub const LIMIT: [f32; 2] = [1.0, 0.7];
    pub(crate) const NEAR: f32 = 1.2;
    pub(crate) const PERK_SECONDS: f32 = 1.6;

    /// Gaze toward a stage point (unit half-size coordinates), fading out beyond reach.
    #[must_use]
    pub(crate) fn gaze(toward: Option<[f32; 2]>) -> [f32; 2] {
        let Some([x, y]) = toward else {
            return [0.0; 2];
        };
        let reach = (1.0 - ((x * x + y * y).sqrt() - NEAR).max(0.0) / 0.4).max(0.0);
        [
            (x * reach).clamp(-LIMIT[0], LIMIT[0]),
            (y * 1.1 * reach).clamp(-LIMIT[1], LIMIT[1]),
        ]
    }

    /// The perk after a poke, `time` seconds after it.
    pub(crate) fn perk(time: f32, frame: &mut BirdFrame) {
        if !(0.0..PERK_SECONDS).contains(&time) {
            return;
        }
        frame.mood[0] = frame.mood[0].max(bird_curve::hold(time, 0.08, 0.7));
        frame.mood[2] += 0.06 * bird_curve::bump(time, 0.0, 0.3);
        frame.flutter = frame.flutter.max(bird_curve::bump(time, 0.05, 0.9));
    }

    /// A flutter when a pointer first hovers.
    pub(crate) fn hover(time: f32, active: bool, frame: &mut BirdFrame) {
        if active {
            frame.flutter = frame.flutter.max(bird_curve::bump(time, 0.0, 0.5));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blend_fades_out_over_a_quarter_second_and_reverses_smoothly() {
        let mut blend = PoseBlend::new(BirdPose::Idle);
        blend.turn(BirdPose::Working, 1.0);
        assert!((blend.weight(1.0) - 1.0).abs() < 1e-5);
        assert!(blend.weight(1.0 + PoseBlend::SECONDS) <= 1e-5);
        blend.turn(BirdPose::Idle, 1.05);
        let shown = 1.0 - eased(blend.weight(1.05));
        assert!(
            shown > 0.75,
            "turning back keeps most of the old pose on screen: {shown}"
        );
    }

    #[test]
    fn the_mood_is_sleepy_late_at_night_and_perky_after_a_reply() {
        assert!((drift::hour(23, 30) - 23.5).abs() < 1e-6);
        assert!(drift::value(23.5, None) < -0.8);
        assert!(drift::value(14.0, None).abs() < f32::EPSILON);
        assert!(drift::value(14.0, Some(1.0)) > 0.9);
        assert!(drift::value(14.0, Some(drift::PERK_SECONDS)).abs() < f32::EPSILON);
        assert!(drift::gated(-0.9, BirdPose::Needs).abs() < f32::EPSILON);
    }

    #[test]
    fn noticing_stays_within_the_pose_limits() {
        assert_eq!(notice::gaze(Some([4.0, 4.0])), [0.0, 0.0]);
        let edge = notice::gaze(Some([1.1, -0.5]));
        assert!(edge[0] <= notice::LIMIT[0] && edge[1].abs() <= notice::LIMIT[1] && edge[0] > 0.9);
        assert!(
            bird_curve::poke(-1.0).abs() < f32::EPSILON
                && (bird_curve::poke(0.08) - 1.0).abs() < 1e-5
        );
    }
}
