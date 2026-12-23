//! The birds' species and moods, shared by the renderer, the rows and the API.

use serde::{Deserialize, Serialize};

/// Species identifiers for Cooee's procedural 3D birds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BirdSpecies {
    Galah,
    Budgie,
    Cockatoo,
    Wren,
    Kookaburra,
    Magpie,
    Rosella,
    Lorikeet,
}

/// Live activity state rendered by a persona's 3D bird and row status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BirdMood {
    Idle,
    Thinking,
    Working,
    Speaking,
    NeedsYou,
    Sleeping,
}

impl BirdSpecies {
    /// The species a persona's id picks when its avatar names none, in the legacy app's order, so a persona keeps
    /// the bird it had there.
    const STABLE: [Self; 5] = [
        Self::Galah,
        Self::Cockatoo,
        Self::Budgie,
        Self::Wren,
        Self::Kookaburra,
    ];

    /// The species `name` saves as (`galah`, `fairy-wren` is the wren).
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "galah" => Self::Galah,
            "budgie" => Self::Budgie,
            "cockatoo" => Self::Cockatoo,
            "wren" | "fairy-wren" => Self::Wren,
            "kookaburra" => Self::Kookaburra,
            "magpie" => Self::Magpie,
            "rosella" => Self::Rosella,
            "lorikeet" => Self::Lorikeet,
            _ => return None,
        })
    }
}

/// A persona's bird: its species and one of four colourways (the legacy app's `BirdLook(avatar:id:)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PersonaBird {
    /// The species.
    pub species: BirdSpecies,
    /// The colourway, `0..4`.
    pub colorway: u8,
}

impl PersonaBird {
    /// Colourways per species.
    pub const COLORWAYS: u8 = 4;
    const PREFIX: &str = "bird-";

    /// The bird `avatar` names (`bird-<species>-<colourway>` or `bird-<species>`), else the one `id` always gets;
    /// Chief (`chief`) is a galah whatever it names.
    #[must_use]
    pub fn of(avatar: Option<&str>, id: &str) -> Self {
        let hash = fnv1a(id);
        let n = u64::try_from(BirdSpecies::STABLE.len()).unwrap_or(1);
        let stable = Self {
            species: BirdSpecies::STABLE
                .get(usize::try_from(hash % n).unwrap_or(0))
                .copied()
                .unwrap_or(BirdSpecies::Galah),
            colorway: u8::try_from((hash >> 8) % u64::from(Self::COLORWAYS)).unwrap_or(0),
        };
        let picked = avatar.and_then(|a| Self::named(a, stable.colorway));
        if id == "chief" {
            return Self {
                species: BirdSpecies::Galah,
                colorway: picked.map_or(0, |p| p.colorway),
            };
        }
        picked.unwrap_or(stable)
    }

    fn named(avatar: &str, otherwise: u8) -> Option<Self> {
        let name = avatar.strip_prefix(Self::PREFIX)?;
        if let Some((species, n)) = name.rsplit_once('-')
            && let (Some(species), Ok(colorway)) = (BirdSpecies::named(species), n.parse::<u8>())
            && colorway < Self::COLORWAYS
        {
            return Some(Self { species, colorway });
        }
        BirdSpecies::named(name).map(|species| Self {
            species,
            colorway: otherwise,
        })
    }
}

/// FNV-1a, as the legacy app's `Seed.hash`: the same bird on every device.
fn fnv1a(seed: &str) -> u64 {
    seed.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_avatar_names_its_bird_and_chief_stays_a_galah() {
        let picked = PersonaBird::of(Some("bird-wren-2"), "ada");
        assert_eq!((picked.species, picked.colorway), (BirdSpecies::Wren, 2));
        let fairy = PersonaBird::of(Some("bird-fairy-wren"), "ada");
        assert_eq!(fairy.species, BirdSpecies::Wren);
        let chief = PersonaBird::of(Some("bird-budgie-3"), "chief");
        assert_eq!((chief.species, chief.colorway), (BirdSpecies::Galah, 3));
    }

    #[test]
    fn no_avatar_gets_the_same_bird_for_the_same_id() {
        let a = PersonaBird::of(None, "analyst");
        assert_eq!(a, PersonaBird::of(Some("https://x/y.png"), "analyst"));
        assert!(a.colorway < PersonaBird::COLORWAYS);
        assert_eq!(fnv1a(""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a("a"), 0xaf63_dc4c_8601_ec8c);
    }
}
