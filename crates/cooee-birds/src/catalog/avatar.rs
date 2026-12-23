//! A persona's bird from its `avatar` and id (port of `CooeeCore/Bird.swift`'s `BirdLook(avatar:id:)` and `Seed.hash`):
//! the bird `avatar` names (`bird-<species>-<colourway>`, or `bird-<species>` with the id's colourway), else the one
//! the id always gets; Chief is a galah whatever it names.

use cooee_proto::BirdSpecies;

use super::{BirdLook, SHADER_SPECIES};

/// What an `avatar` naming a bird starts with.
const PREFIX: &str = "bird-";

/// The FNV-1a hash of `seed` (legacy `Seed.hash`): the same on every device and every run.
#[must_use]
fn seed_hash(seed: &str) -> u64 {
    seed.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

impl BirdLook {
    /// The bird of persona `id` whose avatar is `avatar`.
    #[must_use]
    pub fn of(avatar: Option<&str>, id: &str) -> Self {
        let hash = seed_hash(id);
        let count = u64::try_from(SHADER_SPECIES.len()).unwrap_or(1);
        let species = usize::try_from(hash % count)
            .ok()
            .and_then(|i| SHADER_SPECIES.get(i).copied())
            .unwrap_or(BirdSpecies::Galah);
        let colorway = u8::try_from((hash >> 8) % u64::from(Self::COLORWAYS)).unwrap_or(0);
        let picked = avatar.and_then(|a| named(a, colorway));
        if id == "chief" {
            return Self::new(BirdSpecies::Galah, picked.map_or(0, |p| p.colorway()));
        }
        picked.unwrap_or_else(|| Self::new(species, colorway))
    }

    /// What a persona card saves for it: `bird-<species>-<colourway>`.
    #[must_use]
    pub fn avatar(&self) -> String {
        format!("{PREFIX}{}-{}", key(self.species), self.colorway())
    }
}

/// The bird `avatar` names, `colorway` when it names only the species; `None` when it names no bird.
fn named(avatar: &str, colorway: u8) -> Option<BirdLook> {
    let name = avatar.strip_prefix(PREFIX)?;
    if let Some((species, number)) = name.rsplit_once('-')
        && let (Some(species), Ok(number)) = (species_of(species), number.parse::<u8>())
        && number < BirdLook::COLORWAYS
    {
        return Some(BirdLook::new(species, number));
    }
    let species = if name == "fairy-wren" {
        Some(BirdSpecies::Wren)
    } else {
        species_of(name)
    };
    species.map(|s| BirdLook::new(s, colorway))
}

/// The species an avatar may name (the ones with a 3D shape), by its key.
fn species_of(key_: &str) -> Option<BirdSpecies> {
    SHADER_SPECIES.into_iter().find(|s| key(*s) == key_)
}

const fn key(species: BirdSpecies) -> &'static str {
    match species {
        BirdSpecies::Galah => "galah",
        BirdSpecies::Budgie => "budgie",
        BirdSpecies::Cockatoo => "cockatoo",
        BirdSpecies::Wren => "wren",
        BirdSpecies::Kookaburra => "kookaburra",
        BirdSpecies::Magpie => "magpie",
        BirdSpecies::Rosella => "rosella",
        BirdSpecies::Lorikeet => "lorikeet",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hash_is_fnv_1a() {
        assert_eq!(seed_hash(""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(seed_hash("a"), 0xaf63_dc4c_8601_ec8c);
    }

    #[test]
    fn an_avatar_names_a_bird_and_its_colourway() {
        let look = BirdLook::of(Some("bird-wren-2"), "ada");
        assert_eq!((look.species, look.colorway()), (BirdSpecies::Wren, 2));
        assert_eq!(look.avatar(), "bird-wren-2");
        let renamed = BirdLook::of(Some("bird-fairy-wren"), "ada");
        assert_eq!(renamed.species, BirdSpecies::Wren);
        assert_eq!(renamed.colorway(), BirdLook::of(None, "ada").colorway());
    }

    #[test]
    fn no_bird_named_falls_back_to_the_ids_stable_one() {
        let stable = BirdLook::of(None, "researcher");
        assert_eq!(BirdLook::of(Some("https://x/a.png"), "researcher"), stable);
        assert_eq!(
            BirdLook::of(Some("bird-wren-9"), "researcher").species,
            BirdSpecies::Wren
        );
        assert_eq!(BirdLook::of(Some("bird-magpie-1"), "researcher"), stable);
        assert_eq!(BirdLook::of(None, "researcher"), stable);
    }

    #[test]
    fn chief_is_always_a_galah_keeping_the_picked_colourway() {
        assert_eq!(
            BirdLook::of(None, "chief"),
            BirdLook::new(BirdSpecies::Galah, 0)
        );
        let picked = BirdLook::of(Some("bird-budgie-3"), "chief");
        assert_eq!(picked, BirdLook::new(BirdSpecies::Galah, 3));
    }
}
