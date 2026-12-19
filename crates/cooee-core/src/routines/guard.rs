use serde::{Deserialize, Serialize};

/// At most this many agent turns of one routine a local day: 1 to 144 (six an hour, the most an event routine can run).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub struct Cap(pub(crate) u32);

impl Cap {
    /// The cap until the owner sets a default.
    pub const DEFAULT: Self = Self(24);

    /// `BAD_CAP: a cap is 1 to 144 runs a day` for anything else.
    pub fn parse(text: &str) -> Result<Self, String> {
        let n = text.trim().parse::<u32>().map_err(|_| bad())?;
        Self::try_from(n)
    }

    /// The number.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

fn bad() -> String {
    "BAD_CAP: a cap is 1 to 144 runs a day".to_owned()
}

impl TryFrom<u32> for Cap {
    type Error = String;

    fn try_from(n: u32) -> Result<Self, String> {
        if (1..=144).contains(&n) {
            Ok(Self(n))
        } else {
            Err(bad())
        }
    }
}

impl From<Cap> for u32 {
    fn from(c: Cap) -> Self {
        c.0
    }
}
