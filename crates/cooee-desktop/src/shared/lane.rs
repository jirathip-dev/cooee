use cooee_proto::BirdMood;

/// What a thread is doing, for its row's tone and its bird's mood.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lane {
    Working,
    Needs,
    Done,
    Fail,
    Idle,
}

impl Lane {
    /// The lane of the API's `state`: `working`/`connecting` work, `blocked` needs you, `error`/`unconnected` failed.
    #[must_use]
    pub fn of(state: &str) -> Self {
        match state {
            "working" | "connecting" => Self::Working,
            "blocked" => Self::Needs,
            "done" => Self::Done,
            "error" | "unconnected" => Self::Fail,
            _ => Self::Idle,
        }
    }

    /// How its bird acts: working works, needing you asks, the rest rest.
    #[must_use]
    pub const fn mood(self) -> BirdMood {
        match self {
            Self::Working => BirdMood::Working,
            Self::Needs => BirdMood::NeedsYou,
            Self::Done | Self::Fail | Self::Idle => BirdMood::Idle,
        }
    }

    /// Which of two lanes a persona's bird shows: needing you first, then working.
    #[must_use]
    pub const fn rank(self) -> u8 {
        match self {
            Self::Needs => 0,
            Self::Working => 1,
            Self::Fail => 2,
            Self::Done => 3,
            Self::Idle => 4,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_states_read_as_the_legacy_lanes() {
        assert_eq!(Lane::of("connecting"), Lane::Working);
        assert_eq!(Lane::of("blocked"), Lane::Needs);
        assert_eq!(Lane::of("unconnected"), Lane::Fail);
        assert_eq!(Lane::of("limited"), Lane::Idle);
        assert_eq!(Lane::of("blocked").mood(), BirdMood::NeedsYou);
        assert!(Lane::Needs.rank() < Lane::Working.rank());
    }
}
