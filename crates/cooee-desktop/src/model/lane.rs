//! A thread's state as the rows and birds read it (legacy `LaneState(api:)`), and the rows' short times.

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

/// A row's time: `now` under a minute, then `12m`, `3h`, `2d`, `5w`.
#[must_use]
pub fn ago(at_ms: u64, now_ms: u64) -> String {
    let secs = now_ms.saturating_sub(at_ms) / 1000;
    match secs {
        0..60 => "now".to_owned(),
        60..3600 => format!("{}m", secs / 60),
        3600..86_400 => format!("{}h", secs / 3600),
        86_400..604_800 => format!("{}d", secs / 86_400),
        _ => format!("{}w", secs / 604_800),
    }
}

/// A turn's running time: `42s`, `1m 12s`, `1h 3m`.
#[must_use]
pub fn elapsed(secs: u64) -> String {
    match secs {
        0..60 => format!("{secs}s"),
        60..3600 => format!("{}m {}s", secs / 60, secs % 60),
        _ => format!("{}h {}m", secs / 3600, secs % 3600 / 60),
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

    #[test]
    fn times_read_short() {
        assert_eq!(ago(1_000, 30_000), "now");
        assert_eq!(ago(0, 12 * 60_000), "12m");
        assert_eq!(ago(0, 3 * 3_600_000), "3h");
        assert_eq!(ago(5_000, 0), "now");
        assert_eq!(elapsed(72), "1m 12s");
        assert_eq!(elapsed(3_780), "1h 3m");
    }
}
