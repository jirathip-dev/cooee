use crate::life::{ActKind, Ambient, BirdAct, BirdMove, Personality, WINDOW};
use crate::moves::BallMove;
use crate::{BirdFrame, BirdLook, BirdPose, SHADER_SPECIES};

/// Layout in visible points. The surrounding transparent square stays intact during movement.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BirdPortrait {
    /// Position in the fallback sheet, four paints per shader species.
    pub index: u8,
    /// Side of the shader square for a unit-height resting silhouette.
    pub scale: f32,
    /// Top of the shader square relative to the top of that silhouette.
    pub top: f32,
    /// An sRGB accent with a light (day) or dark (night) foreground.
    pub accent: u32,
    /// The owner's bubble in this bird's chat: dark text on it by day, white by night.
    pub bubble: u32,
}

impl BirdLook {
    fn bubble(self, dark: bool) -> u32 {
        let (day, night) = match self.kind() {
            1 => (0x00f2_db62, 0x006f_5f1b),
            2 => (0x007c_c96f, 0x0037_6b32),
            3 => (0x007f_b0f8, 0x0023_5c9f),
            4 => (0x00c9_a27f, 0x0073_503a),
            _ => (0x00f0_8490, 0x009e_3a4a),
        };
        if dark { night } else { day }
    }

    /// Resting alpha bounds measured at 176 px. Tall crests need less magnification.
    #[must_use]
    pub fn portrait(self, dark: bool) -> BirdPortrait {
        let kind = self.kind();
        let paint = if SHADER_SPECIES.contains(&self.species) {
            self.colorway()
        } else {
            0
        };
        let top = match kind {
            1 => 35.,
            2 => 50.,
            3 => 52.,
            4 => 46.,
            _ => 54.,
        };
        let feet = if matches!(paint, 0 | 3) { 11. } else { 12. };
        let height = 176. - top - feet;
        let index = kind * Self::COLORWAYS + paint;
        let (night, day) = ACCENTS
            .get(usize::from(index))
            .copied()
            .unwrap_or(ACCENTS[0]);
        BirdPortrait {
            index,
            scale: 176. / height,
            top: -top / height,
            accent: if dark { night } else { day },
            bubble: self.bubble(dark),
        }
    }
}

const ACCENTS: [(u32, u32); 20] = [
    (0x00f6_92a1, 0x00a0_3c56),
    (0x00ef_aa7c, 0x0090_4b27),
    (0x00bc_a2ea, 0x0071_509b),
    (0x009f_c6ae, 0x003e_7058),
    (0x00ee_d99b, 0x0081_601c),
    (0x00f3_cb51, 0x0087_6711),
    (0x00ff_aca4, 0x00a1_3d49),
    (0x00f3_7c57, 0x00ae_422d),
    (0x009a_da76, 0x0040_7329),
    (0x0078_c9f9, 0x0024_6791),
    (0x00f3_d964, 0x008a_5d15),
    (0x00b5_a0ec, 0x0065_4d97),
    (0x0079_b6ff, 0x0029_5da1),
    (0x0075_d7d0, 0x0015_716d),
    (0x00ff_7c63, 0x00ad_392d),
    (0x00ad_bcff, 0x0046_5ca7),
    (0x00d8_b998, 0x0077_4e32),
    (0x00f3_c26b, 0x008b_581b),
    (0x008f_beef, 0x0032_5e88),
    (0x00d2_a58e, 0x007a_4a38),
];

/// Explicit cues. Ending a wait or tool run alone never means a reply succeeded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BirdCue {
    #[default]
    Rest,
    Waiting,
    Ready,
    Peck,
    Land,
    Leave,
}

#[derive(Default)]
pub struct PortraitMotion {
    cue: BirdCue,
    movement: Option<BallMove>,
    acts: Vec<BirdAct>,
    window: Option<(BirdLook, f32)>,
}

impl PortraitMotion {
    fn transition(&mut self, cue: BirdCue, time: f32) {
        if self.cue == cue {
            return;
        }
        self.movement = match (cue, self.movement) {
            (BirdCue::Waiting, _) => Some(BallMove::Loading {
                since: time,
                arrived: None,
            }),
            (
                BirdCue::Ready,
                Some(BallMove::Loading {
                    since,
                    arrived: None,
                }),
            ) => Some(BallMove::Loading {
                since,
                arrived: Some(time),
            }),
            (BirdCue::Ready, _) => Some(BallMove::Enter { start: time }),
            (BirdCue::Land, _) => Some(BallMove::Landed { start: time }),
            (BirdCue::Leave, _) => Some(BallMove::Leave { start: time }),
            _ => None,
        };
        self.cue = cue;
    }

    /// Apply the existing rig to the current frame. Calling with the same cue never restarts a move.
    pub fn apply(&mut self, look: BirdLook, cue: BirdCue, frame: &mut BirdFrame) {
        let time = frame.time;
        self.transition(cue, time);
        if self.movement.is_some_and(|m| m.done(time)) {
            self.movement = None;
        }
        if let Some(m) = self.movement {
            m.apply(time, frame);
        } else if cue == BirdCue::Peck {
            frame.peck = 1.;
            frame.facing = 1.;
        } else if frame.pose == BirdPose::Idle {
            let window = (look, (time / WINDOW).floor());
            if self.window != Some(window) {
                let seed = u64::from(look.portrait(false).index) + 17;
                self.acts =
                    Ambient::around(time, &Personality::of(look.species), seed, frame.mood[0]);
                self.acts.retain(|act| {
                    matches!(
                        act.kind,
                        ActKind::Blink
                            | ActKind::DoubleBlink
                            | ActKind::Move(BirdMove::Glance | BirdMove::HeadTurn)
                    )
                });
                self.window = Some(window);
            }
            Ambient::apply(&self.acts, time, frame);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cooee_proto::BirdSpecies;

    fn at(motion: &mut PortraitMotion, cue: BirdCue, secs: f32) -> BirdFrame {
        let mut frame = BirdFrame::new(BirdPose::Idle).at(secs);
        motion.apply(BirdLook::new(BirdSpecies::Galah, 0), cue, &mut frame);
        frame
    }

    #[test]
    fn waiting_keeps_the_same_spin_and_ready_only_opens_once() {
        let mut m = PortraitMotion::default();
        let start = at(&mut m, BirdCue::Waiting, 3.);
        let wait = at(&mut m, BirdCue::Waiting, 5.);
        assert!(start.ball > 0.99 && wait.spin > 10.);
        let ready = at(&mut m, BirdCue::Ready, 5.);
        assert!((wait.spin - ready.spin).abs() < 0.001);
        assert!(at(&mut m, BirdCue::Ready, 7.).ball < 0.001);
        assert!(at(&mut m, BirdCue::Ready, 8.).spin.abs() < 0.001);
        assert!(at(&mut m, BirdCue::Leave, 9.).scale > 0.9);
        assert!(at(&mut m, BirdCue::Leave, 9.6).scale < 0.01);
    }

    #[test]
    fn stop_or_failure_does_not_land_and_success_lands_once() {
        let mut m = PortraitMotion::default();
        assert!(at(&mut m, BirdCue::Peck, 2.).peck > 0.9);
        assert!(at(&mut m, BirdCue::Rest, 2.2).lift.abs() < 0.001);
        at(&mut m, BirdCue::Land, 3.);
        assert!(at(&mut m, BirdCue::Land, 3.2).lift > 0.1);
        assert!(at(&mut m, BirdCue::Land, 5.).lift.abs() < 0.001);
    }

    #[test]
    fn all_colorways_have_consistent_bounds_and_accessible_accents() {
        for (kind, species) in SHADER_SPECIES.iter().enumerate() {
            for paint in 0..4 {
                let look = BirdLook::new(*species, paint);
                let day = look.portrait(false);
                assert_eq!(usize::from(day.index), kind * 4 + usize::from(paint));
                assert!(day.top < 0. && day.scale + day.top > 1.);
                let luminance = |rgb: u32| {
                    let [_, r, g, b] = rgb.to_be_bytes();
                    let f = |n| ((f64::from(n) / 255. + 0.055) / 1.055).powf(2.4);
                    0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b)
                };
                assert!(1.05 / (luminance(day.accent) + 0.05) >= 4.5);
                assert!((luminance(day.bubble) + 0.05) / (luminance(0x0014_1414) + 0.05) >= 4.5);
                assert!(1.05 / (luminance(look.portrait(true).bubble) + 0.05) >= 4.5);
                assert!(
                    (luminance(look.portrait(true).accent) + 0.05)
                        / (luminance(0x0014_1414) + 0.05)
                        >= 4.5
                );
            }
        }
    }
}
