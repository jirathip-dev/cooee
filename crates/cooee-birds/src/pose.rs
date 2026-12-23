//! Shader poses and the states that pick them (port of `BirdPose.swift`'s `BirdPose`).

use cooee_proto::BirdMood;
use serde::{Deserialize, Serialize};

/// The pose the shader animates (`beakAndPose.w`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BirdPose {
    Idle = 0,
    Working = 1,
    Needs = 2,
    Done = 3,
    Fail = 4,
    Thinking = 5,
    Listening = 6,
    Speaking = 7,
}

impl BirdPose {
    /// Every pose, in shader order.
    pub const ALL: [Self; 8] = [
        Self::Idle,
        Self::Working,
        Self::Needs,
        Self::Done,
        Self::Fail,
        Self::Thinking,
        Self::Listening,
        Self::Speaking,
    ];

    /// The shader's float code for this pose.
    #[must_use]
    pub fn raw(self) -> f32 {
        match self {
            Self::Idle => 0.0,
            Self::Working => 1.0,
            Self::Needs => 2.0,
            Self::Done => 3.0,
            Self::Fail => 4.0,
            Self::Thinking => 5.0,
            Self::Listening => 6.0,
            Self::Speaking => 7.0,
        }
    }
}

/// A lane's run state, as the legacy rows reported it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaneState {
    Idle,
    Working,
    Needs,
    Done,
    Merged,
    Fail,
}

impl From<LaneState> for BirdPose {
    fn from(state: LaneState) -> Self {
        match state {
            LaneState::Idle => Self::Idle,
            LaneState::Working => Self::Working,
            LaneState::Needs => Self::Needs,
            LaneState::Done | LaneState::Merged => Self::Done,
            LaneState::Fail => Self::Fail,
        }
    }
}

impl From<BirdMood> for BirdPose {
    /// `Sleeping` has no pose of its own: it rests idle and [`mood_drift`] makes it sleepy.
    fn from(mood: BirdMood) -> Self {
        match mood {
            BirdMood::Idle | BirdMood::Sleeping => Self::Idle,
            BirdMood::Thinking => Self::Thinking,
            BirdMood::Working => Self::Working,
            BirdMood::Speaking => Self::Speaking,
            BirdMood::NeedsYou => Self::Needs,
        }
    }
}

/// The drift (`mood.x`, -1 sleepy to 1 perky) a mood forces, if any.
#[must_use]
pub(crate) const fn mood_drift(mood: BirdMood) -> Option<f32> {
    match mood {
        BirdMood::Sleeping => Some(-1.0),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_and_moods_pick_the_reference_poses() {
        assert_eq!(BirdPose::from(LaneState::Merged), BirdPose::Done);
        assert_eq!(BirdPose::from(BirdMood::NeedsYou), BirdPose::Needs);
        assert_eq!(BirdPose::from(BirdMood::Sleeping), BirdPose::Idle);
        assert_eq!(mood_drift(BirdMood::Sleeping), Some(-1.0));
        assert_eq!(mood_drift(BirdMood::Working), None);
        let raws: Vec<_> = BirdPose::ALL.iter().map(|p| p.raw()).collect();
        assert_eq!(raws, [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0]);
    }
}
