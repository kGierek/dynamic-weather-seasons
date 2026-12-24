//! What kind of snow falls: light or heavy snow, sleet or a blizzard.
//!
//! The game's table of what can fall has all of these, but none of its weathers asks for them, and what
//! does fall as snow is hail ([`super::flakes`]). So a kind is what tells it from that: how large its
//! flakes are, how fast they fall and how many come. The first two are near the game's own numbers for
//! "snow_light_drop", "snow_heavy_drop", "blizzard2_drop", "ground_blizzard_drop" and "sleet_drop", for
//! each against the hail's flakes of 0.7 to 3.7 cm that fall with 7 to 10 m/s. How many come is the same
//! for all of the game's own, and the flakes of its "blizzard_drop" (1.2 cm) are hardly seen. Those two
//! are what the name says instead.
//!
//! By itself the kind goes with the weather ([`by_weather`]): the harder that is, the more snow.

/// One of them, against the game's hail.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Kind {
    /// How many times as wide and as high a flake is.
    pub(super) size: [f32; 2],
    /// How fast one falls (from, to, in m/s); None: as hail does.
    pub(super) fall: Option<[f32; 2]>,
    /// How many times as many come.
    pub(super) many: f32,
}

impl Kind {
    pub(super) const OWN: Kind = Kind { size: [1.0; 2], fall: None, many: 1.0 };

    const fn new(size: [f32; 2], fall: [f32; 2], many: f32) -> Kind {
        Kind { size, fall: Some(fall), many }
    }
}

impl Default for Kind {
    fn default() -> Kind {
        Kind::OWN
    }
}

/// As the menu has them after the first, which leaves it to the weather.
pub(crate) const LIGHT: u8 = 1;
pub(crate) const HEAVY: u8 = 2;
pub(crate) const BLIZZARD: u8 = 3;
pub(crate) const BLIZZARD_2: u8 = 4;
const KINDS: [Kind; 6] = [
    Kind::new([0.75, 0.75], [4.5, 6.0], 0.4),
    Kind::new([0.95, 0.95], [5.0, 6.5], 1.0),
    Kind::new([0.75, 0.75], [7.0, 10.0], 2.0),
    Kind::new([1.1, 1.2], [7.0, 10.0], 2.0),
    Kind::new([1.7, 1.7], [5.0, 6.0], 0.5),
    Kind::new([0.65, 3.2], [8.0, 10.0], 0.9),
];

/// The kind for a choice in the menu, with what the weather would bring.
pub(super) fn of(choice: u8, weather: u8) -> Kind {
    let which = if choice == 0 { weather.max(LIGHT) } else { choice };
    KINDS[usize::from(which - 1).min(KINDS.len() - 1)]
}

/// The one for that choice, or of those the weather can bring, that needs the most room.
pub(super) fn most(choice: u8) -> Kind {
    if choice == 0 { of(BLIZZARD, 0) } else { of(choice, 0) }
}

/// What a kind of weather brings, by its name's hash, and whether it is one of the wet ones.
pub(crate) fn by_weather(kind: u32, wet: bool) -> u8 {
    match kind {
        0x995C_7F44 => LIGHT,                                // drizzle
        0x7C1C_4A13 | 0xB677_829F | 0x606D_FA69 => BLIZZARD, // thunderstorm, thunder, thunderlightning
        0x6515_D1FA | 0x320D_0951 => BLIZZARD_2,             // tropicalstorm, hurricane
        _ if wet => HEAVY,
        _ => LIGHT,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{CHOICES, SNOW_TYPE};
    use crate::sky::joaat;

    /// The menu has all of them after "auto", and each number of these is another.
    #[test]
    fn the_menu_has_all_of_them() {
        let menu = &CHOICES[SNOW_TYPE];
        assert_eq!((menu.choices.len(), menu.choices[0], menu.default), (KINDS.len() + 1, "auto", 0));
        assert_eq!([LIGHT, HEAVY, BLIZZARD, BLIZZARD_2].map(|k| menu.choices[usize::from(k)]), ["light snow", "heavy snow", "blizzard", "blizzard 2"]);
        for (i, k) in KINDS.iter().enumerate() {
            assert!(KINDS[..i].iter().all(|o| o != k) && of(i as u8 + 1, HEAVY) == *k);
            let [from, to] = k.fall.unwrap();
            assert!(from < to && (1.0..=12.0).contains(&from) && k.size.iter().all(|s| (0.5..4.0).contains(s)) && (0.25..=2.0).contains(&k.many));
        }
        // A number no menu has is the last.
        assert_eq!((of(200, 0), of(0, 0), of(0, BLIZZARD)), (KINDS[5], KINDS[0], KINDS[2]));
        // The list is asked for by the one that needs most.
        assert!((1..=4).all(|w| most(0).many >= of(0, w).many) && most(2) == of(2, 0));
    }

    /// Drizzle a light snow, rain a heavy one, storms a blizzard.
    #[test]
    fn auto_goes_with_the_weather() {
        let by = |name: &str, wet: bool| by_weather(joaat(name), wet);
        assert_eq!(["rain", "heavyrain", "shower", "drizzle"].map(|n| by(n, true)), [HEAVY, HEAVY, HEAVY, LIGHT]);
        assert_eq!(["thunder", "thunderstorm", "thunderlightning"].map(|n| by(n, true)), [BLIZZARD; 3]);
        assert_eq!(["tropicalstorm", "hurricane"].map(|n| by(n, true)), [BLIZZARD_2; 2]);
        assert_eq!((by("sunny", false), by("overcast", false), by("hail", true)), (LIGHT, LIGHT, HEAVY));
    }
}
