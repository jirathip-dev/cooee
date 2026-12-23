use serde::{Deserialize, Deserializer, de::IgnoredAny};

/// A retired key's value (#1037): read whatever it holds and ignored; set when the file named it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Retired(bool);

impl<'de> Deserialize<'de> for Retired {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        IgnoredAny::deserialize(d).map(|_| Self(true))
    }
}

impl Retired {
    /// Whether the file named the key.
    #[must_use]
    pub const fn named(self) -> bool {
        self.0
    }
}
