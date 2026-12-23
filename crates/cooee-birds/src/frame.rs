//! One drawn moment of a bird (port of `BirdFrame` and `Calm` in `BirdPose.swift`).

use crate::catalog::BirdLook;
use crate::pose::BirdPose;
use crate::uniforms::{BirdData, BirdUniforms};

/// Everything the shader animates for one frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BirdFrame {
    pub pose: BirdPose,
    pub time: f32,
    pub from: BirdPose,
    pub weight: f32,
    pub poke: f32,
    pub talk: f32,
    pub blink: f32,
    pub pet: f32,
    pub flutter: f32,
    pub gaze: [f32; 2],
    pub mood: [f32; 4],
    pub peck: f32,
    pub stretch: f32,
    pub spin: f32,
    pub blur: f32,
    pub ball: f32,
    pub scale: f32,
    pub lift: f32,
    pub facing: f32,
    pub hatch: [f32; 4],
    pub shell: [f32; 2],
    pub mono: bool,
}

impl BirdFrame {
    /// The time a still (non-animated) bird is drawn at.
    pub const STILL_TIME: f32 = 1.6;

    /// A resting frame in `pose` at [`Self::STILL_TIME`].
    #[must_use]
    pub const fn new(pose: BirdPose) -> Self {
        Self {
            pose,
            time: Self::STILL_TIME,
            from: BirdPose::Idle,
            weight: 0.0,
            poke: 0.0,
            talk: 0.0,
            blink: 0.0,
            pet: 0.0,
            flutter: 0.0,
            gaze: [0.0; 2],
            mood: [0.0; 4],
            peck: 0.0,
            stretch: 0.0,
            spin: 0.0,
            blur: 0.0,
            ball: 0.0,
            scale: 1.0,
            lift: 0.0,
            facing: 0.0,
            hatch: [0.0; 4],
            shell: [0.0; 2],
            mono: false,
        }
    }

    /// The same frame at another time.
    #[must_use]
    pub const fn at(mut self, time: f32) -> Self {
        self.time = time;
        self
    }

    /// Packs the frame for the bird shader at `pixels` resolution.
    #[must_use]
    pub(crate) fn uniforms(&self, bird: BirdLook, dark: bool, pixels: [f32; 2]) -> BirdUniforms {
        let c = bird.colors();
        let data = BirdData {
            body_and_seed: [c.body[0], c.body[1], c.body[2], 0.0],
            crest_and_kind: [c.crest[0], c.crest[1], c.crest[2], f32::from(bird.kind())],
            beak_and_pose: [c.beak[0], c.beak[1], c.beak[2], self.pose.raw()],
            wing_and_flags: [
                c.wing[0],
                c.wing[1],
                c.wing[2],
                if self.mono { 1.0 } else { 0.0 },
            ],
            pos_and_scale: [
                0.0,
                0.55 * (1.0 - self.scale) + self.lift,
                0.0,
                self.scale.max(0.001),
            ],
            motion: [
                self.poke,
                self.talk,
                c.yaw + (0.55 - c.yaw) * self.facing,
                self.blink,
            ],
            gaze: [self.gaze[0], self.gaze[1], 0.0, self.spin],
            feel: [self.from.raw(), self.weight, self.pet, self.flutter],
            moves: [self.peck, self.stretch, self.blur, self.ball],
            mood: self.mood,
            hatch: self.hatch,
            shell: [self.shell[0], self.shell[1], 0.0, 0.0],
        };
        BirdUniforms {
            resolution: pixels,
            time: self.time,
            grain: BirdUniforms::GRAIN,
            camera: BirdUniforms::CAMERA,
            target: [0.0, 0.60, 0.0, if dark { 1.0 } else { 0.0 }],
            bird: data,
        }
    }
}

/// Live touch animation state (poke jab/perk and petting lean) applied to a single-bird frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BirdTouchState {
    poked: f32,
    pet: Option<(f32, Option<f32>)>,
}

impl Default for BirdTouchState {
    fn default() -> Self {
        Self {
            poked: f32::NEG_INFINITY,
            pet: None,
        }
    }
}

impl BirdTouchState {
    /// Records `touch` at stage time `time`.
    pub fn record(&mut self, touch: crate::scene::BirdTouch, time: f32) {
        use crate::scene::BirdTouch;
        match touch {
            BirdTouch::Poke => self.poked = time,
            BirdTouch::PetBegan => self.pet = Some((time, None)),
            BirdTouch::Pet(_) => {
                if self.pet.is_none() {
                    self.pet = Some((time, None));
                }
            }
            BirdTouch::PetEnded => {
                if let Some((_, ended @ None)) = &mut self.pet {
                    *ended = Some(time);
                }
            }
            BirdTouch::Hatch(_) => {}
        }
    }

    /// Writes the active poke/perk/pet curves at `time` into `frame`.
    pub fn apply(&self, time: f32, frame: &mut BirdFrame) {
        frame.poke = crate::curve::bird_curve::poke(time - self.poked);
        crate::curve::notice::perk(time - self.poked, frame);
        if let Some((began, ended)) = self.pet {
            let rise = 0.3;
            let held = crate::curve::bird_curve::hold(time - began, rise, f32::INFINITY);
            frame.pet = ended.map_or(held, |e| held * (1.0 - ((time - e) / rise).clamp(0.0, 1.0)));
        }
    }
}

/// How much a live bird moves: all of it, at a lower frame rate on Low Power, or only blinks and its mood face.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Calm {
    Full,
    LowPower,
    ReduceMotion,
}

#[cfg(test)]
impl Calm {
    /// Frames per second to draw at; nothing off screen.
    #[must_use]
    fn fps(self, visible: bool) -> u32 {
        match (visible, self) {
            (false, _) => 0,
            (true, Self::LowPower) => 15,
            (true, _) => 30,
        }
    }

    /// Strips motion from a frame under Reduce Motion.
    #[must_use]
    fn keep(self, frame: BirdFrame) -> BirdFrame {
        if self != Self::ReduceMotion {
            return frame;
        }
        let mut kept = BirdFrame::new(frame.pose);
        kept.from = frame.from;
        kept.weight = frame.weight;
        kept.mono = frame.mono;
        kept.blink = frame.blink;
        kept.mood = [frame.mood[0], 0.0, 0.0, 0.0];
        kept
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cooee_proto::BirdSpecies;

    #[test]
    fn reduce_motion_keeps_only_the_blink_and_the_mood_face() {
        let mut lively = BirdFrame::new(BirdPose::Done).at(7.3);
        (
            lively.from,
            lively.weight,
            lively.poke,
            lively.talk,
            lively.blink,
        ) = (BirdPose::Working, 0.4, 0.6, 0.2, 0.8);
        (lively.pet, lively.flutter, lively.gaze, lively.mood) =
            (0.5, 0.7, [0.4, 0.2], [0.6, 0.05, 0.02, 1.0]);
        let mut still = BirdFrame::new(BirdPose::Done);
        (still.from, still.weight, still.blink) = (BirdPose::Working, 0.4, 0.8);
        still.mood[0] = 0.6;
        assert_eq!(Calm::ReduceMotion.keep(lively), still);
        assert_eq!(Calm::Full.keep(lively), lively);
        assert_eq!(Calm::LowPower.keep(lively), lively);
        assert!(Calm::LowPower.fps(true) < Calm::Full.fps(true));
        assert_eq!((Calm::LowPower.fps(false), Calm::Full.fps(false)), (0, 0));
    }

    #[test]
    fn uniforms_carry_the_look_pose_and_facing() {
        let mut frame = BirdFrame::new(BirdPose::Needs);
        frame.facing = 1.0;
        frame.scale = 0.5;
        let look = BirdLook::new(BirdSpecies::Kookaburra, 1);
        let u = frame.uniforms(look, true, [64.0, 32.0]);
        assert_eq!(u.bird.crest_and_kind[3], 4.0);
        assert_eq!(u.bird.beak_and_pose[3], 2.0);
        assert!(
            (u.bird.motion[2] - 0.55).abs() < 1e-6,
            "facing turns the bird to the camera"
        );
        assert!((u.bird.pos_and_scale[1] - 0.275).abs() < 1e-6);
        assert_eq!((u.target[3], u.resolution), (1.0, [64.0, 32.0]));
    }
}
