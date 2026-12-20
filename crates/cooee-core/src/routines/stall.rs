use serde::{Deserialize, Serialize};

/// Failed runs in a row that pause a routine (#897).
pub(crate) const FAILS: u8 = 3;

/// Runs in a row whose results went unread that pause a routine (#897).
pub(crate) const UNREAD: u8 = 5;

/// Why a routine paused itself (#897).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stall {
    Failing,
    Unread,
}

/// A routine's runs in a row that failed, and whose results went unread (#897).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Streak {
    /// Failed runs in a row.
    pub failed: u8,
    /// Runs in a row whose results went unread.
    pub unread: u8,
}

impl Streak {
    /// Counts a run that failed or not: [`Stall::Failing`] at [`FAILS`] in a row.
    pub fn ran(&mut self, failed: bool) -> Option<Stall> {
        self.failed = if failed {
            self.failed.saturating_add(1)
        } else {
            0
        };
        (self.failed >= FAILS).then_some(Stall::Failing)
    }

    /// Counts whether the last run's result went unread, before the next run: [`Stall::Unread`] at [`UNREAD`] in a row.
    pub fn read(&mut self, unread: bool) -> Option<Stall> {
        self.unread = if unread {
            self.unread.saturating_add(1)
        } else {
            0
        };
        (self.unread >= UNREAD).then_some(Stall::Unread)
    }

    /// Whether nothing is counted.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_failures_in_a_row_stall_and_a_success_between_starts_over() {
        let mut s = Streak::default();
        assert_eq!((s.ran(true), s.ran(true), s.ran(false)), (None, None, None));
        assert_eq!((s.ran(true), s.ran(true)), (None, None));
        assert_eq!(s.ran(true), Some(Stall::Failing));
    }

    #[test]
    fn five_unread_results_in_a_row_stall_and_a_read_one_starts_over() {
        let mut s = Streak::default();
        for _ in 0..4 {
            assert_eq!(s.read(true), None);
        }
        assert_eq!(s.read(false), None);
        for _ in 0..4 {
            assert_eq!(s.read(true), None);
        }
        assert_eq!(s.read(true), Some(Stall::Unread));
    }
}
