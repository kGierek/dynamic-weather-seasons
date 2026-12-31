//! What has to be known before a passing vehicle gets an effect that is only for the eye: whether the police is after the player, whether a mission is
//! on, and whether the vehicle is ordinary traffic. It is read from memory the way the game's own functions for its scripts read it. None of these is
//! called, no lock is taken and nothing is written, so the worker may ask at any time. `None` is "not known", as while a game loads: then the effect
//! has to stay away.

use std::ops::RangeInclusive;
use std::sync::OnceLock;
use std::sync::atomic::Ordering;

use super::skids::{Code, known};
use super::{BASE, rd};

/// The code all of this goes by. With any other nothing is read, as the addresses are not known then.
const CODE: [Code; 14] = [
    // What GET_PLAYER_WANTED_LEVEL calls; how many stars there are (0 to 6); a person's id, and the part with his stars by that; what PLAYER_PED_ID calls.
    (0x53_C100, 16, 56, 0xABDA_1E1F_1B17_5725),
    (0x9B_1490, 16, 114, 0x003C_53BD_FC95_FE81),
    (0x53_C150, 0, 19, 0x1C2B_0B93_335B_2C1B),
    (0x4F6_8B80, 0, 75, 0xCE25_9EAC_01B4_D773),
    (0x517_2940, 0, 35, 0xD2B2_2DF1_BBF6_5CFF),
    // SET_MISSION_FLAG, and what that calls: nothing else sets the flag, the game itself only clears it as it sets up.
    (0x3E9_0DF0, 16, 60, 0x3A93_4EC5_D5F0_67C9),
    (0x3E9_5DE0, 0, 15, 0xA92A_D163_EF26_242C),
    // How it is set what an entity is kept for, also for a new vehicle; what the game says there as it makes traffic.
    (0xCB_6F80, 16, 211, 0x9BE0_7821_3D64_0CBF),
    (0xF3_DEB0, 16, 127, 0x8C26_6CA3_10BA_79F5),
    (0x310_BD64, 0, 32, 0x93D6_1462_2218_A122),
    // Who drives a vehicle, as GET_DRIVER_OF_VEHICLE asks it, with the part that has the seats; what IS_PED_A_PLAYER goes by.
    (0x4EB_3750, 0, 37, 0x965C_DDF1_7054_0186),
    (0x4EB_3780, 0, 101, 0xDDD2_9E16_15A1_B14C),
    (0x4EB_37F0, 0, 105, 0xEFB4_E0E3_9C8B_F417),
    (0x4E5_2860, 0, 66, 0xB7C3_6D34_A53F_B643),
];

/// -> the person the player is now, and -> the pool of all people.
const RVA_PLAYER: usize = 0xAB5_6E38;
const RVA_POOL: usize = 0xABB_6918;
/// The table of the parts that people have, and those of all kinds of entities, one after the other.
const RVA_PEOPLE: usize = 0xABB_EEB8;
const RVA_KINDS: usize = 0xABB_F3B0;
const KIND_SIZE: usize = 0x238;
/// In such a table: how many parts one entity may have, -> the numbers of them all, and -> where the parts of each sort begin and how large they are. And
/// which sort the seats are.
const PARTS: usize = 0x14;
const NUMBERS: usize = 0x20;
const POOLS: usize = 0x30;
const SEATS: usize = 0x77;
/// The number of a part that an entity does not have.
const NO_PART: u16 = 0xFFFF;

/// Of an entity: its kind, its id (which one of its kind it is in the lowest 17 bits, and the kind again above them), and what the game keeps it for.
const KIND: usize = 0x30;
const ID: usize = 0x9C;
const KEPT_FOR: usize = 0xE8;
const VEHICLE: usize = 2;
const PERSON: usize = 3;
const NOBODY: u32 = 0x1_FFFF;
/// The game made it by how dense the traffic is to be, or a script let it go; and a script has it, or it is the player (IS_ENTITY_A_MISSION_ENTITY).
const AS_TRAFFIC: u32 = 5;
const A_SCRIPTS: RangeInclusive<u32> = 6..=7;

/// The part of a person that has his stars, where it says whose it is, and how many stars he has.
const LAW: usize = 0x4A;
const WHOSE: usize = 0x08;
const STARS: usize = 0x5F2C;
const MOST_STARS: i32 = 6;
/// The part that only a player has.
const PLAYERS: usize = 0x33;
/// In the seats: which one is at the wheel, and who sits in each.
const DRIVES: usize = 0x40;
const SITS: usize = 0x84;
const MOST_SEATS: usize = 16;

/// Whether the code is the one known. It is compared once.
fn is_known(base: usize) -> bool {
    #[cfg(test)]
    if let Some(is) = tests::KNOWN.get() {
        return is;
    }
    static SAME: OnceLock<bool> = OnceLock::new();
    let compare = || {
        let same = known(base, &CODE);
        if !same {
            tracing::warn!("snow: it is not known whether a mission is on or the police is after the player, nor which vehicles are traffic: other code");
        }
        same
    };
    base != 0 && *SAME.get_or_init(compare)
}

fn ptr(at: usize) -> Option<usize> {
    rd::<usize>(at).filter(|&p| p > 0x1_0000)
}

/// Which one of its kind an entity is, if it is of this kind and still there.
fn which(entity: usize, kind: usize) -> Option<usize> {
    let id = rd::<u32>(entity + ID).filter(|id| *id as usize >> 17 & 31 == kind && id & NOBODY != NOBODY)?;
    (usize::from(rd::<u8>(entity + KIND)?) == kind).then_some((id & NOBODY) as usize)
}

fn kept_for(entity: usize) -> Option<u32> {
    rd::<u32>(entity + KEPT_FOR).map(|v| v >> 18 & 0xF)
}

/// The number of a part of this sort that the `n`th entity of a table has.
fn number(table: usize, n: usize, sort: usize) -> Option<u16> {
    let parts = rd::<u32>(table + PARTS).filter(|parts| (sort as u32 + 1..=4096).contains(parts))?;
    rd(ptr(table + NUMBERS)? + (n * parts as usize + sort) * 2)
}

/// Where the part with this number is.
fn part(table: usize, sort: usize, number: u16) -> Option<usize> {
    let [first, size] = rd::<[usize; 2]>(ptr(table + POOLS)? + sort * 0x10)?;
    (number != NO_PART && first > 0x1_0000 && (1..1 << 20).contains(&size)).then(|| first + usize::from(number) * size)
}

/// Whether the police is after the player: he has a star. GET_PLAYER_WANTED_LEVEL also gives 0 while the pursuit is marked as over. That mark is not looked at
/// here: the stars count until they are gone.
pub(super) fn police_after_him(base: usize) -> Option<bool> {
    if !is_known(base) {
        return None;
    }
    let (he, table) = (ptr(base + RVA_PLAYER)?, base + RVA_PEOPLE);
    let law = part(table, LAW, number(table, which(he, PERSON)?, LAW)?)?;
    let stars = rd::<i32>(law + STARS).filter(|stars| (0..=MOST_STARS).contains(stars))?;
    (rd::<usize>(law + WHOSE)? & !0xF == he).then_some(stars > 0)
}

/// Whether a mission is on, or whatever else a script sets the flag for.
pub(super) fn on_a_mission(base: usize) -> Option<bool> {
    if !is_known(base) {
        return None;
    }
    match rd::<u8>(base + crate::hooks::WEATHER.globals.on_mission_flag)? {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

/// Whether a vehicle is ordinary traffic: the game keeps it for that, and at its wheel is somebody who is no player and no script's. One with nobody at
/// its wheel is not: far from the camera the game leaves the drivers out. Boats and aircraft may be. Whether the player rides along is not looked at.
pub(super) fn is_traffic(vehicle: usize) -> Option<bool> {
    traffic(BASE.load(Ordering::Acquire), vehicle)
}

fn traffic(base: usize, vehicle: usize) -> Option<bool> {
    if !is_known(base) {
        return None;
    }
    let n = which(vehicle, VEHICLE)?;
    if kept_for(vehicle)? != AS_TRAFFIC {
        return Some(false);
    }
    let Some(driver) = driver(base, n)? else { return Some(false) };
    let is_player = number(base + RVA_PEOPLE, which(driver, PERSON)?, PLAYERS)? != NO_PART;
    Some(!is_player && !A_SCRIPTS.contains(&kept_for(driver)?))
}

/// Who is at the wheel of the `n`th vehicle, if somebody is.
fn driver(base: usize, n: usize) -> Option<Option<usize>> {
    let table = base + RVA_KINDS + VEHICLE * KIND_SIZE;
    let sort = rd::<u8>(table + SEATS).filter(|&sort| sort != 0xFF)?.into();
    let seats = match number(table, n, sort)? {
        // A trailer.
        NO_PART => return Some(None),
        number => part(table, sort, number)?,
    };
    let drives = usize::from(rd::<u8>(seats + DRIVES)?);
    if drives >= MOST_SEATS {
        return Some(None);
    }
    let who = rd::<u32>(seats + SITS + drives * 4)?;
    if who == NOBODY {
        return Some(None);
    }
    // The pool: where the first one is, how large each is, and what is in each place now. Each who comes to a place gets another number there, so one that is
    // gone is told from the next.
    let [first, size, _, _, _, now, used] = rd::<[usize; 7]>(ptr(base + RVA_POOL)?)?;
    let (at, used) = ((who & NOBODY) as usize, used as u32);
    let now = rd::<u32>(now + at * 4)?;
    let is_there = now & used == used && now & 0x7FE_0000 == who & !NOBODY;
    Some(is_there.then(|| first + at * size as u32 as usize))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::super::there;
    use super::*;

    thread_local! {
        /// Whether the code is taken as known, or not, in the test that runs now; else it is compared.
        pub(super) static KNOWN: Cell<Option<bool>> = const { Cell::new(None) };
    }

    /// Where the game is and what it has: its people with what they have, and its vehicles with theirs.
    const GAME: usize = 0x1_4000_0000;
    const POOL: usize = 0x2000_0000;
    const PEOPLE: usize = 0x2100_0000;
    const PERSON_SIZE: usize = 0x1000;
    const GIVEN: usize = 0x2200_0000;
    const CARS: usize = 0x2300_0000;
    const NUMBERS_OF: [usize; 2] = [0x2400_0000, 0x2500_0000];
    const POOLS_OF: [usize; 2] = [0x2600_0000, 0x2700_0000];
    const EACH: [usize; 2] = [0x50, 0x60];
    const STARS_OF: usize = 0x2800_0000;
    const SEATS_OF: usize = 0x2900_0000;
    /// The sort of the seats; the player, somebody else, and the car that one drives.
    const SEATS_ARE: usize = 0x28;
    const PLAYER: usize = 5;
    const DRIVER: usize = 12;
    const CAR: usize = 9;

    fn person(n: usize) -> usize {
        PEOPLE + n * PERSON_SIZE
    }

    fn car() -> usize {
        CARS + CAR * 0x2000
    }

    /// The `n`th entity of a kind has the part of this sort with this number.
    fn has(kind: usize, n: usize, sort: usize, number: u16) {
        there(NUMBERS_OF[kind - 2] + (n * EACH[kind - 2] + sort) * 2, number);
    }

    fn kept(entity: usize, what: u32) {
        // The four bits above are what it was kept for before, and those below are others.
        there(entity + 0xE8, 3u32 << 22 | what << 18 | 0x3_0F81);
    }

    fn at_the_wheel(who: u32) {
        there(SEATS_OF + 2 * 0x200 + 0x84 + 4, who);
    }

    /// The player has no stars. Somebody else drives a car that is traffic, whose wheel is at the second of its seats.
    fn world() {
        KNOWN.set(Some(true));
        there(GAME + 0xAB5_6E38, person(PLAYER));
        there(GAME + 0xABB_6918, POOL);
        there(POOL, [PEOPLE, PERSON_SIZE | 64 << 32, 0, 0, 0, GIVEN, 0x800_0000]);
        for (kind, table) in [(2, GAME + 0xABB_F820), (3, GAME + 0xABB_EEB8)] {
            there(table + 0x14, EACH[kind - 2] as u32);
            there(table + 0x20, NUMBERS_OF[kind - 2]);
            there(table + 0x30, POOLS_OF[kind - 2]);
        }
        there(GAME + 0xABB_F820 + 0x77, SEATS_ARE as u8);
        there(POOLS_OF[1] + 0x4A * 0x10, [STARS_OF, 0xD000]);
        there(POOLS_OF[0] + SEATS_ARE * 0x10, [SEATS_OF, 0x200]);
        for (n, given) in [(PLAYER, 7u32), (DRIVER, 3)] {
            there(person(n) + 0x30, 3u8);
            there(person(n) + 0x9C, given << 22 | 3 << 17 | n as u32);
            there(GIVEN + n * 4, 0x800_0000 | given << 17 | n as u32);
            has(3, n, 0x33, if n == PLAYER { 0 } else { 0xFFFF });
            has(3, n, 0x4A, if n == PLAYER { 1 } else { 0xFFFF });
        }
        kept(person(PLAYER), 6);
        kept(person(DRIVER), 5);
        there(STARS_OF + 0xD000 + 8, person(PLAYER) | 1);
        there(STARS_OF + 0xD000 + 0x5F2C, 0i32);
        there(car() + 0x30, 2u8);
        there(car() + 0x9C, 3u32 << 22 | 2 << 17 | CAR as u32);
        kept(car(), 5);
        has(2, CAR, SEATS_ARE, 2);
        there(SEATS_OF + 2 * 0x200 + 0x40, 1u8);
        there(SEATS_OF + 2 * 0x200 + 0x84, [NOBODY; 16]);
        at_the_wheel(3 << 17 | DRIVER as u32);
    }

    #[test]
    fn the_police_is_after_the_player_as_long_as_he_has_a_star() {
        world();
        let stars = |n: i32| {
            there(STARS_OF + 0xD000 + 0x5F2C, n);
            police_after_him(GAME)
        };
        assert_eq!([0, 1, 3, 6, 0].map(stars), [Some(false), Some(true), Some(true), Some(true), Some(false)]);
        // No number of stars.
        assert_eq!([-1, 7, i32::MAX].map(stars), [None; 3]);
        // The part is another person's, he has none, and there is no player.
        assert_eq!(stars(2), Some(true));
        there(STARS_OF + 0xD000 + 8, person(DRIVER) | 1);
        assert_eq!(police_after_him(GAME), None);
        there(STARS_OF + 0xD000 + 8, person(PLAYER) | 1);
        has(3, PLAYER, 0x4A, 0xFFFF);
        assert_eq!(police_after_him(GAME), None);
        has(3, PLAYER, 0x4A, 1);
        for nobody in [0, 0x3000_0000, car()] {
            there(GAME + 0xAB5_6E38, nobody);
            assert_eq!(police_after_him(GAME), None);
        }
        there(GAME + 0xAB5_6E38, person(PLAYER));
        assert_eq!(police_after_him(GAME), Some(true));
    }

    #[test]
    fn a_mission_is_on_as_long_as_its_flag_is_set() {
        world();
        assert_eq!(on_a_mission(0x7_0000_0000), None);
        let flag = |v: u8| {
            there(GAME + 0x9E4_0E38, v);
            on_a_mission(GAME)
        };
        assert_eq!([0, 1, 0, 2, 0xFF].map(flag), [Some(false), Some(true), Some(false), None, None]);
    }

    #[test]
    fn traffic_is_what_neither_a_script_nor_a_player_has() {
        world();
        let is = || traffic(GAME, car());
        assert_eq!(is(), Some(true));
        // Whatever else it is kept for.
        for what in (0..16).filter(|what| *what != 5) {
            kept(car(), what);
            assert_eq!(is(), Some(false), "{what}");
        }
        kept(car(), 5);
        // A script has only the driver.
        let drives = [4, 5, 6, 7].map(|what| {
            kept(person(DRIVER), what);
            is()
        });
        assert_eq!(drives, [Some(true), Some(true), Some(false), Some(false)]);
        // The player drives, whatever he is kept for.
        kept(person(DRIVER), 5);
        kept(person(PLAYER), 5);
        at_the_wheel(7 << 17 | PLAYER as u32);
        assert_eq!(is(), Some(false));
        // Nobody; one who is gone, whose place in the pool another one has; and that one.
        let who = [NOBODY, 2 << 17 | DRIVER as u32, 3 << 17 | DRIVER as u32].map(|who| {
            at_the_wheel(who);
            is()
        });
        assert_eq!(who, [Some(false), Some(false), Some(true)]);
        // The place in the pool is empty.
        there(GIVEN + DRIVER * 4, 3u32 << 17 | DRIVER as u32);
        assert_eq!(is(), Some(false));
    }

    #[test]
    fn a_vehicle_without_a_wheel_to_sit_at_is_no_traffic() {
        world();
        let seat = |n: u8| {
            there(SEATS_OF + 2 * 0x200 + 0x40, n);
            traffic(GAME, car())
        };
        // The one with the driver, one that is empty, and none.
        assert_eq!([1, 0, 16, 0xFF].map(seat), [Some(true), Some(false), Some(false), Some(false)]);
        // A trailer.
        has(2, CAR, SEATS_ARE, 0xFFFF);
        assert_eq!(seat(1), Some(false));
        // The game took it away; and what is there is no vehicle at all.
        has(2, CAR, SEATS_ARE, 2);
        there(car() + 0x9C, 2u32 << 17 | NOBODY);
        assert_eq!(seat(1), None);
        assert_eq!([person(DRIVER), 0, 0x3000_0000].map(|v| traffic(GAME, v)), [None; 3]);
    }

    #[test]
    fn with_other_code_nothing_is_known() {
        world();
        there(GAME + 0x9E4_0E38, 1u8);
        let all = || [police_after_him(GAME), on_a_mission(GAME), traffic(GAME, car())];
        assert_eq!(all(), [Some(false), Some(true), Some(true)]);
        KNOWN.set(Some(false));
        assert_eq!(all(), [None; 3]);
        // It is compared, and nothing of it is there.
        KNOWN.set(None);
        assert_eq!(all(), [None; 3]);
    }
}
