//! What hits the snow: shots, pellets and blows, and what falls on it or slides over it, as bodies, thrown things and debris. For each of
//! these the game has an effect and a mark by the material that is hit. It does not know of the snow on that: so earth flies up from white
//! ground, and what stays is a mark in earth. But it has materials of snow as well, with entries of their own in the same tables, and takes
//! these wherever snow of its own lies. The same is done here for this snow: where it lies on what is hit, the game's function has the number of the
//! game's snow in place of the material's for that call ([`my_hit`], [`my_contact`]), and does the rest by itself. That number is in what the
//! function is called with, which is its caller's own, and is put back. Nothing that others share is changed for it.
//!
//! Where snow lies is asked as for wheels ([`super::spray::lies`]). It lies on nothing that leans more than it stays on, and none is looked for on
//! persons, vehicles and loose things, indoors, in water, and on what is a liquid, glass, a bush or leaves. All of that stays the game's.
//!
//! What the game has for its snow is partly made for other ground, too, and brown. So each effect that starts during such a call ([`my_effect`])
//! gets the colour that makes its brown parts white ([`super::rotor::Ours`]), has not the look of the ground below, and its drops leave no marks. Sparks and
//! blood keep their colour. Of the marks ([`my_mark`]) those are laid that the game has for snow alone, and of a shot no larger than one leaves in snow. What it
//! has for other ground as well is left out: that is made to be seen on earth. Which ones these are the worker finds in the game's tables ([`Hits::begin`]);
//! effects it did not find there are told to it as they start, and are white from the next time on.
//!
//! Where the game has no entry for snow nothing flies and no mark is laid.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::RangeInclusive;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use super::rotor::{self, Ours};
use super::shed::{NO_MARKS, RULE_NAME};
use super::skids::{Below, Code, put_in};
use super::spray::{self, SNOWS, listed, rules_of};
use super::tracks::Materials;
use super::{rd, rd_all};

/// Does all there is to be seen of one hit of a weapon. (what is known of the hit: [`AT`] and the others)
const RVA_HIT: usize = 0xB6_EC80;
/// Does it for two things that touch, for the one and then for the other. (how they move, what touches: [`SIDES`])
const RVA_CONTACT: usize = 0x540_CBD0;
/// Lays a mark on a surface. (what is laid: its name, and [`SIZE`]; the look of the ground) It gives the mark's number, 0 if there is none.
const RVA_MARK: usize = 0xF7_70D0;
/// Starts an effect that has all it needs. (the effect)
const RVA_EFFECT: usize = 0xB6_C9D0;
/// Which thing an instance of the game's physics is of, 0: none. (its number)
const RVA_THING: usize = 0x540_D1F0;
/// How deep a place is in water. (the place, where to put that: m)
pub(super) const RVA_DEEP: usize = 0x536_2640;
/// Gives an effect the look of a sample of the ground, or takes it off. (the effect, the sample's number or [`NO_LOOK`])
const RVA_LOOK: usize = 0x95_B8A0;
const NO_LOOK: u32 = 0xFFFF;

/// How the function of a hit is made, and how it finds what flies and which mark is laid: by the group of the weapon and the kind of the material, and where the
/// game's own snow comes in. With that what is asked here before it.
const HIT: [Code; 13] = [
    (RVA_HIT, 16, 2895, 0x08EF_6179_D340_2BE9),
    (0x335_BCB0, 0, 619, 0x2804_BDA4_D808_EC60),
    (0x558_59F0, 0, 82, 0xADF6_B56C_497B_9297),
    (0x405_B650, 0, 108, 0x2080_D9CC_5734_9CDF),
    (0xA9_EE50, 0, 178, 0x43C1_98CD_C236_3B4B),
    (0xA9_EF10, 0, 102, 0x7E4D_8968_49BD_8C89),
    (0x20A_C060, 0, 60, 0x8127_8C18_E01B_7566),
    (0x20A_BFE0, 0, 127, 0x59A2_3A0B_EB13_B7B7),
    (0x4DD_7660, 0, 36, 0x886A_0293_3A3D_6B5F),
    (0x4DD_7690, 0, 108, 0x318A_2FF0_51DB_6620),
    (0x155_42E0, 0, 109, 0x45B1_613F_C2E1_30DD),
    (RVA_THING, 0, 50, 0xCDB9_F02E_44B0_9E83),
    (RVA_DEEP, 0, 75, 0xAE7B_5A1B_5D7C_40C0),
];
/// The same for two things that touch.
const CONTACT: [Code; 10] = [
    (RVA_CONTACT, 16, 909, 0x665B_1610_9F4D_DF5B),
    (0x540_CA30, 0, 183, 0x5A6A_FBC8_370F_07C1),
    (0x540_CAF0, 0, 220, 0x545F_2E60_7A1E_C351),
    (0x540_CFB0, 0, 576, 0x6A57_DC75_BAEB_788A),
    (0x8B_E9B0, 0, 1186, 0xE365_42D8_D1C6_2EA4),
    (0x540_D3A0, 0, 254, 0x835F_1355_05AA_ED89),
    (0x540_D4A0, 0, 108, 0x1E53_F2AE_7DD5_E079),
    (0x155_42E0, 0, 109, 0x45B1_613F_C2E1_30DD),
    (RVA_THING, 0, 50, 0xCDB9_F02E_44B0_9E83),
    (RVA_DEEP, 0, 75, 0xAE7B_5A1B_5D7C_40C0),
];
/// How a mark is laid, and what a hit and a contact have laid.
const MARK: [Code; 4] = [
    (RVA_MARK, 16, 8265, 0xE4FE_9FFF_3151_12DC),
    (0x177_62D0, 0, 563, 0x89B8_7218_1597_2E0C),
    (0x177_6510, 0, 2520, 0x3473_F5B3_D281_3AEF),
    (0x8C_16F0, 0, 1500, 0xF841_58C7_DBC4_F387),
];
/// How an effect starts, how it has the look of the ground, and which one a hit starts.
const EFFECT: [Code; 4] = [
    (RVA_EFFECT, 16, 357, 0x37AA_840D_A1AE_02BA),
    (RVA_LOOK, 0, 81, 0x3CAD_CDDE_687D_6F5A),
    (0x132_5BF0, 0, 487, 0xF299_9ED7_ED37_C670),
    (0x132_58C0, 0, 181, 0x8CAF_3F74_D5B8_120C),
];

/// What the game knows of a hit: where it is, which way the surface faces there, what was hit ([`KIND_OF`]), the instance of the physics that is of, the
/// number of the material, and whether it is in water.
const AT: usize = 0x00;
const FACES: usize = 0x20;
const WHAT: usize = 0x74;
const INSTANCE: usize = 0x80;
const MATERIAL: usize = 0x88;
const IN_WATER: usize = 0xBE;
/// And of two things that touch, for each: its instance, the number of its material, and where and which way its surface faces there.
struct Side {
    instance: usize,
    material: usize,
    at: usize,
    faces: usize,
}
const SIDES: [Side; 2] = [Side { instance: 0x70, material: 0x90, at: 0x10, faces: 0x30 }, Side { instance: 0x78, material: 0x98, at: 0x00, faces: 0x20 }];
/// The number of a thing has its kind in these bits; none has all of the lower ones set. In the thing itself the kind, and the number of the interior it is in
/// (below 0: none).
const KIND_OF: (u32, u32) = (17, 31);
const NOTHING: u32 = 0x1_FFFF;
const KIND: usize = 0x30;
pub(super) const INTERIOR: usize = 0xA0;
/// The kinds that are no ground: vehicles, persons and loose things.
const LOOSE: RangeInclusive<u8> = 2..=4;
/// The instances of the physics: each place has one and how often another was there. One with this bit belongs to an interior.
const RVA_INSTANCES: usize = 0xABB_F348;
const INSTANCES: usize = 0x28;
const FLAGS: usize = 0x154;
const OF_INTERIOR: u8 = 2;
/// How wide and how high a mark is, in what is laid (m).
const SIZE: usize = 0x80;

/// Snow lies on what faces up at least so much (1: all the way): it stays on what leans no more than 60 degrees.
pub(super) const UP: f32 = 0.5;
/// A shot leaves no larger mark in the snow than this (m): a hole of 4 to 8 cm with the rim that fades out around it.
const WIDEST: f32 = 0.10;

/// The kinds of materials ([`super::tracks::MATERIAL_KIND`]) that keep what is their own under snow: bushes and leaves, glass, puddles and liquids.
const KEEP: [RangeInclusive<u32>; 4] = [61..=61, 70..=70, 133..=135, 149..=154];
/// The game's records of the kinds (how many: +8). One with this bit is a liquid: the game never takes snow to lie on it.
const RVA_KINDS: usize = 0x9DC_3C98;
const KIND_FLAGS: usize = 0x28;
const LIQUID: u32 = 1 << 11;
/// Ice; and long grass, whose marks of hits are a measure for how large those on snow are.
const ICE: u32 = 23;
const GRASS: u32 = 55;

/// The game's lists for hits, each of names in order and where each is (how many: +8): the groups of weapons, what a group does on a kind of ground, the marks
/// and the effects of that.
const RVA_GROUPS: usize = 0x9E4_95E8;
const RVA_ROWS: usize = 0x9E4_9630;
const RVA_MARKS: usize = 0x9E4_9618;
const RVA_BURSTS: usize = 0x9E4_9600;
/// A group has a list of kinds and the name of what it does there (how many: +8). In that the name of another one, which some shots have instead, and a list of
/// entries, one of which is picked (how many: +8).
const GROUP_KINDS: usize = 0x10;
const OTHER_ROW: usize = 0;
const ENTRIES: usize = 0x08;
/// What follows is made of numbers of 4 bytes each. An entry has the name of its mark, how many times as large that is, and the names of its effects.
type Entry = [u32; 8];
const ENTRY_MARK: usize = 0;
const ENTRY_SCALE: usize = 1;
const ENTRY_BURSTS: [usize; 2] = [4, 6];
/// A mark has a name, and another for shots that come in flat. With this bit it is as wide as high, something between two numbers and as many times
/// as large as the entry says; else both have two numbers of their own.
type Mark = [u32; 21];
const MARK_NAMES: [usize; 2] = [0, 1];
const MARK_ROUND: (usize, u32) = (7, 1 << 16);
const MARK_WIDE: [usize; 2] = [8, 9];
const MARK_SIDES: [usize; 4] = [10, 11, 12, 13];
/// The effects have a name on dry and on wet ground and in water, two of each.
type Burst = [u32; 6];
/// The game's lists for contacts: for a kind of material the kinds it can touch and the name of what that does (how many: +8), and what that is, one of so many
/// (+8): the names of its effects, and that of its mark.
const RVA_TOUCHING: usize = 0x99A_3160;
const RVA_TOUCHED: usize = 0x99A_3178;
const TOUCHING_KINDS: usize = 0x08;
type Touch = [u32; 49];
const TOUCH_BURSTS: RangeInclusive<usize> = 5..=10;
const TOUCH_MARK: usize = 20;

/// The worker looks this often (ms); what the game does not have yet is looked for after so long again, and its effects after twice as long each time,
/// up to the last. How many hits there were is logged at most so often (ms).
const LOOKS: u64 = 250;
const LATER: u64 = 2000;
const LATEST: u64 = 60_000;
const SAYS: u64 = 60_000;

static ORIG: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
/// Whether hits and contacts are looked at, and whether what starts in the snow gets its colour.
static HOOKED: AtomicBool = AtomicBool::new(false);
static COLOURS: AtomicBool = AtomicBool::new(false);
/// Where the functions that are asked and the list of instances are in the running program.
static THING: AtomicUsize = AtomicUsize::new(0);
static DEEP: AtomicUsize = AtomicUsize::new(0);
static LOOK: AtomicUsize = AtomicUsize::new(0);
static LIST: AtomicUsize = AtomicUsize::new(0);

/// The number of the game's material of snow, from when the worker has all of it ready; which bits of a number say which material it is; and a bit for each of
/// them that snow can lie on.
static SNOW: AtomicU64 = AtomicU64::new(NONE);
const NONE: u64 = u64::MAX;
static ITS_BITS: AtomicU64 = AtomicU64::new(0);
static TAKES: [AtomicU64; 64] = [const { AtomicU64::new(0) }; 64];

/// An effect and the colour each of it has in the snow (red 0: its own).
struct White {
    rule: AtomicUsize,
    name: AtomicU32,
    tint: [AtomicU32; 3],
}
static WHITES: [White; 256] = [const { White { rule: AtomicUsize::new(0), name: AtomicU32::new(0), tint: [const { AtomicU32::new(0) }; 3] } }; 256];
/// Effects that started in the snow and are not among these.
static NEW: [AtomicUsize; 16] = [const { AtomicUsize::new(0) }; 16];
/// The marks the game has for its snow, by their names, each with [`LAID`] if it has it for no other ground.
static MARKS: [AtomicU64; 256] = [const { AtomicU64::new(0) }; 256];
const LAID: u64 = 1 << 32;

/// How many hits and contacts were in the snow, and hits where the ground is seen; how many effects started for these, and how many marks were
/// laid and left out; and how many effects started for feet ([`super::steps`]).
static MANY: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];
const HITS: usize = 0;
const CONTACTS: usize = 1;
const BARE: usize = 2;
const EFFECTS: usize = 3;
const MARKS_LAID: usize = 4;
const LEFT_OUT: usize = 5;
pub(super) const STEPS: usize = 6;

fn count(what: usize) {
    MANY[what].fetch_add(1, Ordering::Relaxed);
}

/// The threads that are in the game's function for something in the snow now, each with what that is in the upper half ([`HITS`], [`CONTACTS`], [`STEPS`]) and its own
/// number in the lower; and how many these are.
static AT_IT: [AtomicU64; 64] = [const { AtomicU64::new(0) }; 64];
static HOW_MANY: AtomicU32 = AtomicU32::new(0);

#[cfg(not(test))]
fn thread() -> u64 {
    // SAFETY: no conditions.
    u64::from(unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() })
}

#[cfg(test)]
use tests::thread;

/// This thread is at something in the snow from now on. What to say once it is done.
pub(super) fn begins(what: usize) -> Option<usize> {
    let me = (what as u64) << 32 | thread();
    let at = AT_IT.iter().position(|t| t.compare_exchange(0, me, Ordering::AcqRel, Ordering::Relaxed).is_ok())?;
    HOW_MANY.fetch_add(1, Ordering::AcqRel);
    Some(at)
}

pub(super) fn is_done(at: Option<usize>) {
    if let Some(at) = at {
        HOW_MANY.fetch_sub(1, Ordering::AcqRel);
        AT_IT[at].store(0, Ordering::Release);
    }
}

/// What this thread is at in the snow.
pub(super) fn is_at() -> Option<usize> {
    if HOW_MANY.load(Ordering::Acquire) == 0 {
        return None;
    }
    let me = thread();
    AT_IT.iter().map(|t| t.load(Ordering::Acquire)).find(|t| *t & 0xFFFF_FFFF == me).map(|t| (t >> 32) as usize)
}

/// Whether snow can lie on this material.
fn takes(material: u64) -> bool {
    let n = material & ITS_BITS.load(Ordering::Relaxed);
    TAKES.get((n / 64) as usize).is_some_and(|bits| bits.load(Ordering::Relaxed) >> (n % 64) & 1 != 0)
}

/// A number of a material with that of the game's snow in it, and all else it says as it was. None before the worker has found that.
pub(super) fn as_snow(material: u64) -> Option<u64> {
    let snow = SNOW.load(Ordering::Acquire);
    (snow != NONE).then(|| material & !ITS_BITS.load(Ordering::Relaxed) | snow)
}

/// Whether what starts in the snow gets its colour there.
pub(super) fn makes_white() -> bool {
    COLOURS.load(Ordering::Acquire)
}

/// How many effects started for feet in the snow.
pub(super) fn of_steps() -> u64 {
    MANY[STEPS].load(Ordering::Relaxed)
}

/// What the number of a material is where it lies under snow, by which way its surface `faces`: the one of the game's snow, with all else the number says as it
/// was. None where no snow is seen on it. `is_ground` is asked only where snow would be. And what is seen there.
fn in_snow(at: [f32; 3], faces: [f32; 3], material: u64, is_ground: impl FnOnce() -> bool) -> (Option<u64>, Below) {
    let Some(snow) = as_snow(material).filter(|_| faces[2] >= UP && takes(material)) else {
        return (None, Below::Bare);
    };
    let is = spray::lies(at, material, || !is_ground());
    (is.is_white().then_some(snow), is)
}

/// Whether an instance of the physics is one of the ground or of what stands on it for good, and not in an interior. One of nothing counts as the game has it.
///
/// # Safety
/// [`hook`] found what is asked here as it is known.
unsafe fn is_ground(instance: u32) -> bool {
    // SAFETY: a function that takes such a number, and only reads; it gives a thing that is there, or 0. The list is there as long as the game runs, and has a place
    // for each number.
    unsafe {
        let list = *((*(LIST.load(Ordering::Acquire) as *const usize) + INSTANCES) as *const usize);
        let place = list + (instance & 0xFFFF) as usize * 16;
        let its = if *((place + 8) as *const u16) == (instance >> 16) as u16 { *(place as *const usize) } else { 0 };
        if its != 0 && *((its + FLAGS) as *const u8) & OF_INTERIOR != 0 {
            return false;
        }
        let thing: unsafe extern "C" fn(u32) -> usize = std::mem::transmute(THING.load(Ordering::Acquire));
        stays(thing(instance))
    }
}

/// Whether something is ground or stands on it for good, and is in no interior. 0 is nothing the game knows, and counts as the ground.
///
/// # Safety
/// It is there, or 0.
pub(super) unsafe fn stays(of: usize) -> bool {
    // SAFETY: everything that is there has these.
    unsafe { of == 0 || !LOOSE.contains(&*((of + KIND) as *const u8)) && *((of + INTERIOR) as *const i16) < 0 }
}

/// Whether a place is in water. It is where the game has it, as its function takes that.
///
/// # Safety
/// As [`is_ground`]; and four numbers are at `at`, which is divisible by 16.
pub(super) unsafe fn in_water(at: usize) -> bool {
    let mut deep = 0.0f32;
    // SAFETY: a function that takes both, and only writes the second.
    unsafe {
        let is_deep: unsafe extern "C" fn(usize, *mut f32) = std::mem::transmute(DEEP.load(Ordering::Acquire));
        is_deep(at, &raw mut deep);
    }
    deep > 0.0
}

/// In place of the game's. No lock is taken in these four and nothing is allocated: its threads come here.
unsafe extern "C" fn my_hit(hit: usize) -> usize {
    // SAFETY: the original has the same signature, and is called with what came. That is the caller's own, whole and writable, and has its values again once the
    // original is done.
    unsafe {
        let orig: unsafe extern "C" fn(usize) -> usize = std::mem::transmute(ORIG[0].load(Ordering::Acquire));
        let (what, material) = (*((hit + WHAT) as *const u32), (hit + MATERIAL) as *mut u64);
        // The game's own snow has it hit something, too.
        let hits = what & NOTHING != NOTHING && !LOOSE.contains(&((what >> KIND_OF.0 & KIND_OF.1) as u8)) && *((hit + IN_WATER) as *const u8) == 0;
        if !hits {
            return orig(hit);
        }
        let was = *material;
        let [at, faces] = [AT, FACES].map(|v| *((hit + v) as *const [f32; 3]));
        let (to, is) = in_snow(at, faces, was, || is_ground(*((hit + INSTANCE) as *const u32)) && !in_water(hit + AT));
        let Some(to) = to else {
            if matches!(is, Below::Snow(_)) {
                count(BARE);
            }
            return orig(hit);
        };
        count(HITS);
        *material = to;
        let mine = begins(HITS);
        let out = orig(hit);
        is_done(mine);
        *material = was;
        out
    }
}

/// In place of the game's: a side that is snow has its material.
unsafe extern "C" fn my_contact(how: usize, what: usize) -> usize {
    // SAFETY: as in [`my_hit`].
    unsafe {
        let orig: unsafe extern "C" fn(usize, usize) -> usize = std::mem::transmute(ORIG[1].load(Ordering::Acquire));
        let materials = SIDES.each_ref().map(|s| (what + s.material) as *mut u64);
        let were = materials.map(|m| *m);
        let to = SIDES.each_ref().map(|s| {
            let [at, faces] = [s.at, s.faces].map(|v| *((what + v) as *const [f32; 3]));
            in_snow(at, faces, *((what + s.material) as *const u64), || is_ground(*((what + s.instance) as *const u32)) && !in_water(what + s.at)).0
        });
        if to == [None; 2] {
            return orig(how, what);
        }
        count(CONTACTS);
        (0..2).for_each(|i| *materials[i] = to[i].unwrap_or(were[i]));
        let mine = begins(CONTACTS);
        let out = orig(how, what);
        is_done(mine);
        (0..2).for_each(|i| *materials[i] = were[i]);
        out
    }
}

/// In place of the game's: of what is in the snow only marks of snow are laid, and those of a shot no larger than one leaves there.
unsafe extern "C" fn my_mark(what: usize, look: usize) -> usize {
    // SAFETY: as in [`my_hit`].
    unsafe {
        let orig: unsafe extern "C" fn(usize, usize) -> usize = std::mem::transmute(ORIG[2].load(Ordering::Acquire));
        let Some(of) = is_at() else { return orig(what, look) };
        let name = u64::from(*(what as *const u32));
        let is = MARKS.iter().map(|m| m.load(Ordering::Acquire)).find(|m| *m != 0 && *m & 0xFFFF_FFFF == name);
        if is.is_some_and(|m| m & LAID == 0) {
            count(LEFT_OUT);
            return 0;
        }
        count(MARKS_LAID);
        let size = (what + SIZE) as *mut [f32; 2];
        let was = *size;
        let wide = was[0].max(was[1]);
        if of == HITS && wide > WIDEST {
            *size = was.map(|v| v * WIDEST / wide);
        }
        let out = orig(what, look);
        *size = was;
        out
    }
}

/// In place of the game's: what starts in the snow is white, looks like no ground, and its drops leave no marks.
unsafe extern "C" fn my_effect(effect: usize) -> usize {
    // SAFETY: as in [`my_hit`]. The effect is whole and has its rule, and nobody else knows of it before it starts.
    unsafe {
        let orig: unsafe extern "C" fn(usize) -> usize = std::mem::transmute(ORIG[3].load(Ordering::Acquire));
        if let Some(of) = is_at() {
            count(if of == STEPS { STEPS } else { EFFECTS });
            let rule = *(effect as *const usize);
            let name = *((rule + RULE_NAME) as *const u32);
            match WHITES.iter().find(|w| w.rule.load(Ordering::Acquire) == rule && w.name.load(Ordering::Relaxed) == name) {
                Some(w) => {
                    let tint = w.tint.each_ref().map(|v| f32::from_bits(v.load(Ordering::Relaxed)));
                    if tint[0] > 0.0 {
                        *((effect + rotor::TINT) as *mut [f32; 3]) = tint;
                    }
                }
                None => is_new(rule),
            }
            *((effect + NO_MARKS.0) as *mut u8) |= NO_MARKS.1;
            let look: unsafe extern "C" fn(usize, u32) = std::mem::transmute(LOOK.load(Ordering::Acquire));
            look(effect, NO_LOOK);
        }
        orig(effect)
    }
}

/// Tells the worker of an effect, if there is room for it.
fn is_new(rule: usize) {
    if !NEW.iter().any(|n| n.load(Ordering::Relaxed) == rule) {
        _ = NEW.iter().any(|n| n.compare_exchange(0, rule, Ordering::AcqRel, Ordering::Relaxed).is_ok());
    }
}

/// Puts the hooks in, at the start: it holds the game up for a moment.
pub(super) fn hook(base: usize) {
    [(&THING, RVA_THING), (&DEEP, RVA_DEEP), (&LOOK, RVA_LOOK), (&LIST, RVA_INSTANCES)].iter().for_each(|(to, at)| to.store(base + at, Ordering::Release));
    let mine = [my_hit as *const () as usize, my_contact as *const () as usize, my_mark as *const () as usize, my_effect as *const () as usize];
    let code: [&[Code]; 4] = [&HIT, &CONTACT, &MARK, &EFFECT];
    // SAFETY: each of the same signature, and a part of this library, which stays.
    let done: [Result<(), String>; 4] = std::array::from_fn(|i| unsafe { put_in(base, code[i], mine[i], &ORIG[i]) });
    HOOKED.store(done[0].is_ok() || done[1].is_ok(), Ordering::Release);
    COLOURS.store(done[3].is_ok(), Ordering::Release);
    const WITHOUT: [&str; 4] = [
        "shots at the snow hit what is below it",
        "what falls on the snow falls on what is below it",
        "what hits the snow leaves all marks the game has for that",
        "what flies up from a hit in the snow has the game's own colours",
    ];
    if done.iter().all(Result::is_ok) {
        tracing::info!("snow: what hits the snow throws up snow");
    }
    done.iter().zip(WITHOUT).filter_map(|(done, what)| Some((done.as_ref().err()?, what))).for_each(|(e, what)| tracing::warn!("snow: {what}: {e}"));
}

// ------------------------------------------------------------------ the worker's side

fn ptr(at: usize) -> Option<usize> {
    rd::<usize>(at).filter(|&p| p > 0x10000)
}

/// All of a list where `at` says it is, and behind that (+8) how many there are.
pub(super) fn all_of<T: Copy>(at: usize, none: T) -> Vec<T> {
    let mut all = vec![none; usize::from(rd::<u16>(at + 8).unwrap_or(0))];
    if ptr(at).is_some_and(|from| rd_all(from, &mut all)) { all } else { Vec::new() }
}

/// How large a mark is, from and to (m), where an entry says that.
type Large = Option<[f32; 2]>;

/// What one of the game's entries has where such kinds meet: of a hit twice the kind of what is hit, of a contact those of both. Its effects and its marks, by
/// their names.
#[derive(Clone, Debug, PartialEq)]
struct Has {
    kinds: [u32; 2],
    effects: Vec<u32>,
    marks: Vec<(u32, Large)>,
}

impl Has {
    fn is_on(&self, kind: u32) -> bool {
        self.kinds.contains(&kind)
    }

    /// Whether it is for snow or ice.
    fn is_white(&self) -> bool {
        SNOWS.iter().chain(&[ICE]).any(|k| self.is_on(*k))
    }
}

/// The names among these, each once.
fn names(of: impl IntoIterator<Item = u32>) -> Vec<u32> {
    of.into_iter().filter(|n| *n != 0).collect::<BTreeSet<_>>().into_iter().collect()
}

/// How large a mark is, from and to, if it is as many times as large.
fn how_large(mark: &Mark, scale: f32) -> [f32; 2] {
    let of = |i: usize| f32::from_bits(mark[i]);
    if mark[MARK_ROUND.0] & MARK_ROUND.1 != 0 {
        return MARK_WIDE.map(|i| of(i) * scale);
    }
    let [wide, wider, high, higher] = MARK_SIDES.map(of);
    [wide.min(high), wider.max(higher)]
}

/// All the game has for hits, group by group.
fn hits(base: usize) -> Vec<Vec<Has>> {
    let rows: HashMap<u32, usize> = listed(base, RVA_ROWS).into_iter().collect();
    let marks: HashMap<u32, Mark> = listed(base, RVA_MARKS).into_iter().filter_map(|(name, at)| Some((name, rd(at)?))).collect();
    let bursts: HashMap<u32, Burst> = listed(base, RVA_BURSTS).into_iter().filter_map(|(name, at)| Some((name, rd(at)?))).collect();
    let entry = |kind: u32, of: &Entry| Has {
        kinds: [kind; 2],
        effects: names(ENTRY_BURSTS.iter().filter_map(|i| bursts.get(&of[*i])).flatten().copied()),
        marks: marks.get(&of[ENTRY_MARK]).map_or(Vec::new(), |m| {
            let size = Some(how_large(m, f32::from_bits(of[ENTRY_SCALE])));
            names(MARK_NAMES.map(|i| m[i])).into_iter().map(|n| (n, size)).collect()
        }),
    };
    let row = |kind: u32, name: u32| {
        let first = rows.get(&name).copied();
        let other = first.and_then(|r| rows.get(&rd::<u32>(r + OTHER_ROW)?).copied());
        first.into_iter().chain(other).flat_map(|r| all_of::<Entry>(r + ENTRIES, [0; 8])).map(|e| entry(kind, &e)).collect::<Vec<_>>()
    };
    let group = |at: usize| all_of::<[u32; 2]>(at + GROUP_KINDS, [0; 2]).into_iter().flat_map(|[kind, name]| row(kind, name)).collect();
    listed(base, RVA_GROUPS).into_iter().map(|(_, at)| group(at)).collect()
}

/// All it has for contacts.
fn contacts(base: usize) -> Vec<Has> {
    let of = |t: Touch| (names(TOUCH_BURSTS.map(|i| t[i])), names([t[TOUCH_MARK]]).into_iter().map(|n| (n, None)).collect::<Vec<(u32, Large)>>());
    let all_of_one = |at: usize| all_of::<Touch>(at, [0; 49]).into_iter().map(of).collect();
    let touched: HashMap<u32, Vec<_>> = listed(base, RVA_TOUCHED).into_iter().map(|(name, at)| (name, all_of_one(at))).collect();
    let mut all = Vec::new();
    for (kind, at) in listed(base, RVA_TOUCHING) {
        for [other, name] in all_of::<[u32; 2]>(at + TOUCHING_KINDS, [0; 2]) {
            all.extend(touched.get(&name).into_iter().flatten().map(|(effects, marks)| Has { kinds: [kind, other], effects: effects.clone(), marks: marks.clone() }));
        }
    }
    all
}

/// The marks of these on a kind of snow, by their names: how large they are, and whether the game has them for no other ground. (What it has for ice, too, is
/// no mark in earth.)
fn marks_on(all: &[&Has], kind: u32) -> BTreeMap<u32, (Large, bool)> {
    let elsewhere: BTreeSet<u32> = all.iter().filter(|h| !h.is_white()).flat_map(|h| h.marks.iter().map(|m| m.0)).collect();
    let mut found = BTreeMap::new();
    for (name, size) in all.iter().filter(|h| h.is_on(kind)).flat_map(|h| &h.marks) {
        let (is, _): &mut (Large, bool) = found.entry(*name).or_insert((None, !elsewhere.contains(name)));
        *is = from_and_to([*is, *size]);
    }
    found
}

/// The least and the most of these sizes.
fn from_and_to(of: impl IntoIterator<Item = Large>) -> Large {
    of.into_iter().flatten().reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])])
}

/// Notes which materials snow can lie on, and which bits of a number say which one it is. How many these are.
fn note_takes(base: usize, all: &Materials) -> usize {
    let flags: HashMap<u32, u32> = listed(base, RVA_KINDS).into_iter().filter_map(|(kind, at)| Some((kind, rd(at + KIND_FLAGS)?))).collect();
    let can = |kind: u32| flags.get(&kind).is_some_and(|f| f & LIQUID == 0) && !KEEP.iter().any(|k| k.contains(&kind));
    let is = |n: u64| n < u64::from(all.many) && all.kind(n).is_some_and(can);
    ITS_BITS.store(all.bits(), Ordering::Relaxed);
    let mut many = 0;
    for (i, to) in TAKES.iter().enumerate() {
        let bits = (0..64).filter(|b| is(i as u64 * 64 + b)).fold(0u64, |all, b| all | 1 << b);
        to.store(bits, Ordering::Relaxed);
        many += bits.count_ones() as usize;
    }
    many
}

/// The rule of an effect of what hits the snow.
struct Rule {
    at: usize,
    name: u32,
    ours: Ours,
    white: usize,
}

/// What the worker keeps of what hits the snow.
#[derive(Default)]
pub(super) struct Hits {
    next: u64,
    /// Whether all is ready, or cannot be; and when to look again.
    ready: bool,
    over: bool,
    later: u64,
    rules: Vec<Rule>,
    /// Effects the game does not have yet, and how long to wait before they are looked for once more (ms).
    missing: BTreeSet<u32>,
    waits: u64,
    /// When the hits were logged last, and how many there were by then.
    said: u64,
    were: [u64; 6],
}

impl Hits {
    /// Often, while snow lies on the ground.
    pub(super) fn look(&mut self, base: usize, now: u64) {
        if now < self.next || !HOOKED.load(Ordering::Acquire) {
            return;
        }
        self.next = now + LOOKS;
        if !self.ready && !self.over && now >= self.later {
            self.later = now + LATER;
            self.begin(base);
        } else if self.ready && !self.missing.is_empty() && now >= self.later {
            self.waits = (self.waits * 2).clamp(LATER, LATEST);
            self.later = now + self.waits;
            self.find_missing(base);
        }
        if self.ready {
            self.take_new(base);
        }
        self.says(now);
    }

    /// Finds the game's snow and what it has for hits there. From then on these are told of it.
    fn begin(&mut self, base: usize) {
        let Some(all) = Materials::of(base) else { return };
        let (groups, touch) = (hits(base), contacts(base));
        if groups.is_empty() {
            return; // not there yet
        }
        // The first kind of snow there is a material of, of those with an entry if any has one.
        let entry = |kind: u32| groups.iter().flatten().any(|h| h.is_on(kind));
        let of = |kind: u32| Some((spray::one_of(&all, kind)?, kind));
        let Some((number, kind)) = SNOWS.into_iter().filter(|k| entry(*k)).find_map(of).or_else(|| SNOWS.into_iter().find_map(of)) else {
            self.over = true;
            return tracing::warn!("snow: what hits the snow hits what is below it: none of {} materials is snow", all.many);
        };
        let takes = note_takes(base, &all);
        let both: Vec<&Has> = groups.iter().flatten().chain(&touch).collect();
        let marks = marks_on(&both, kind);
        for (at, (name, (_, only))) in MARKS.iter().zip(&marks) {
            at.store(u64::from(*name) | if *only { LAID } else { 0 }, Ordering::Release);
        }
        let of_hits = names(groups.iter().flatten().filter(|h| h.is_on(kind)).flat_map(|h| h.effects.iter().copied()));
        let of_contacts = names(touch.iter().filter(|h| h.is_on(kind)).flat_map(|h| h.effects.iter().copied()));
        // Those of hits come first, if there are more than there is room for.
        let effects: Vec<u32> = of_hits.iter().chain(of_contacts.iter().filter(|n| !of_hits.contains(n))).copied().collect();
        let found = rules_of(base, effects.iter().copied());
        self.missing = effects.iter().filter(|n| !found.contains_key(n)).copied().collect();
        for (name, at) in effects.iter().filter_map(|n| Some((*n, *found.get(n)?))) {
            self.add(base, at, name);
        }
        self.ready = true;
        SNOW.store(number, Ordering::Release);
        self.found(base, (number, kind, all.many, takes), &groups, &touch, (&of_hits, &marks));
    }

    /// Whether all is ready: from then on what starts in the snow is seen to.
    pub(super) fn is_ready(&self) -> bool {
        self.ready
    }

    /// Has these effects be white in the snow, too: those that are there (where they were `found`) at once, the others once they are. What each is like, for the log.
    pub(super) fn takes_in(&mut self, base: usize, names: &[u32], found: &HashMap<u32, usize>) -> Vec<String> {
        for name in names {
            match found.get(name) {
                Some(&at) if self.has(at, *name) => (),
                Some(&at) => _ = self.add(base, at, *name),
                None => _ = self.missing.insert(*name),
            }
        }
        names.iter().map(|n| self.like(base, *n)).collect()
    }

    /// What an effect is like, for the log.
    fn like(&self, base: usize, name: u32) -> String {
        match self.rules.iter().find(|r| r.name == name) {
            Some(r) => format!("{name:08x} {} parts made white{}", r.white, rotor::like(base, r.at)),
            None => format!("{name:08x} not there"),
        }
    }

    /// Logs what the game has for hits in the snow.
    fn found(&self, base: usize, (number, kind, many, takes): (u64, u32, u32, usize), groups: &[Vec<Has>], touch: &[Has], (effects, marks): (&[u32], &BTreeMap<u32, (Large, bool)>)) {
        let having = |f: fn(&Has) -> bool| groups.iter().filter(|g| g.iter().any(|h| h.is_on(kind) && f(h))).count();
        let [flies, stays] = [having(|h| !h.effects.is_empty()), having(|h| !h.marks.is_empty())];
        let mark = |(n, (size, only)): (&u32, &(Large, bool))| {
            let size = size.map_or(String::new(), |[least, most]| format!(" {least:.2} to {most:.2} m"));
            format!("{n:08x}{size}{}", if *only { "" } else { " left out, on other ground too" })
        };
        let all = |of: Vec<String>| if of.is_empty() { "none".to_owned() } else { of.join("; ") };
        let on_grass = from_and_to(groups.iter().flatten().filter(|h| h.is_on(GRASS)).flat_map(|h| h.marks.iter().map(|m| m.1)));
        tracing::info!(
            "snow: what hits the snow hits material {number} of {many} (kind {kind}); {takes} materials can lie under it; of {} groups of weapons {flies} have an effect \
             there and {stays} a mark, and so have {} of {} contacts; effects of hits: {}; marks: {}; marks of hits on grass: {on_grass:.2?} m",
            groups.len(),
            touch.iter().filter(|h| h.is_on(kind)).count(),
            touch.len(),
            all(effects.iter().take(32).map(|n| self.like(base, *n)).collect()),
            all(marks.iter().map(mark).collect()),
        );
    }

    /// Gets an effect ready: its brown parts go by the colour it has in the snow. It takes the place of one that is gone by now, if there is any: the game drops what
    /// it has loaded and loads it again somewhere else, so there would be no place left at last. How many of its parts are white.
    fn add(&mut self, base: usize, at: usize, name: u32) -> usize {
        let is_gone = |r: &Rule| r.at == at || rd::<u32>(r.at + RULE_NAME) != Some(r.name);
        let place = self.rules.iter().position(is_gone).unwrap_or(self.rules.len());
        let ours = Ours::of_earth(base, at);
        let (white, tint) = (ours.prepare(base), ours.tint().unwrap_or_default());
        if let Some(to) = WHITES.get(place) {
            to.rule.store(0, Ordering::Release);
            to.name.store(name, Ordering::Relaxed);
            to.tint.iter().zip(tint).for_each(|(to, v)| to.store(v.to_bits(), Ordering::Relaxed));
            to.rule.store(at, Ordering::Release);
        }
        let rule = Rule { at, name, ours, white };
        match self.rules.get_mut(place) {
            Some(was) => *was = rule,
            None => self.rules.push(rule),
        }
        white
    }

    fn has(&self, at: usize, name: u32) -> bool {
        self.rules.iter().any(|r| (r.at, r.name) == (at, name))
    }

    /// Gets those ready that came since they were looked for last.
    fn find_missing(&mut self, base: usize) {
        let found = rules_of(base, self.missing.iter().copied());
        for (name, at) in found {
            self.missing.remove(&name);
            if !self.has(at, name) {
                self.add(base, at, name);
            }
        }
    }

    /// Gets those ready that started in the snow and are in no entry for it.
    fn take_new(&mut self, base: usize) {
        for at in NEW.iter().map(|n| n.swap(0, Ordering::AcqRel)).filter(|at| *at != 0) {
            let Some(name) = rd::<u32>(at + RULE_NAME).filter(|name| !self.has(at, *name)) else { continue };
            self.missing.remove(&name);
            let white = self.add(base, at, name);
            tracing::info!("snow: another effect started in the snow: {name:08x}, {white} parts made white");
        }
    }

    /// No snow lies: all is as the game has it again.
    pub(super) fn let_go(&mut self, base: usize) {
        if !self.ready && !self.over && self.later == 0 {
            return;
        }
        SNOW.store(NONE, Ordering::Release);
        WHITES.iter().for_each(|w| w.rule.store(0, Ordering::Release));
        MARKS.iter().for_each(|m| m.store(0, Ordering::Release));
        NEW.iter().for_each(|n| n.store(0, Ordering::Release));
        self.rules.drain(..).filter(|r| rd::<u32>(r.at + RULE_NAME) == Some(r.name)).for_each(|r| r.ours.back(base));
        *self = Hits { said: self.said, were: self.were, ..Hits::default() };
    }

    /// Logs now and then how many hits there were, if there were any.
    fn says(&mut self, now: u64) {
        let many = std::array::from_fn(|i| MANY[i].load(Ordering::Relaxed));
        if many == self.were || self.said != 0 && now < self.said + SAYS {
            return;
        }
        let [hits, contacts, bare, effects, laid, out] = std::array::from_fn(|i| many[i] - self.were[i]);
        tracing::info!(
            "snow: {hits} hits of weapons and {contacts} contacts were in the snow, {bare} hits where the ground is seen; in the snow {effects} effects started, \
             {laid} marks were laid and {out} left out"
        );
        (self.said, self.were) = (now.max(1), many);
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::sync::Mutex;

    use super::super::mem::WRITES;
    use super::super::rotor::tests::{BASE, BROWN, Game, KNOWN, its};
    use super::super::rotor::{PLAIN, SHARE, TINT};
    use super::super::skids::tests::{alone, told};
    use super::super::skids::{Told, known};
    use super::super::spray::tests::{list, materials, packs};
    use super::super::there;
    use super::*;

    pub(super) fn thread() -> u64 {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        thread_local!(static ME: u64 = NEXT.fetch_add(1, Ordering::Relaxed));
        ME.with(|me| *me)
    }

    #[repr(align(16))]
    pub(in super::super) struct Bytes<const N: usize>(pub [u8; N]);
    impl<const N: usize> Bytes<N> {
        pub(in super::super) fn new() -> Box<Self> {
            Box::new(Bytes([0; N]))
        }

        pub(in super::super) fn put<T: Copy>(&mut self, at: usize, v: T) {
            assert!(at + size_of::<T>() <= N);
            // SAFETY: that much room is there.
            unsafe { self.0.as_mut_ptr().add(at).cast::<T>().write_unaligned(v) };
        }

        pub(in super::super) fn get<T: Copy>(&self, at: usize) -> T {
            assert!(at + size_of::<T>() <= N);
            // SAFETY: that much is there, of what was put there.
            unsafe { self.0.as_ptr().add(at).cast::<T>().read_unaligned() }
        }

        pub(in super::super) fn at(&mut self) -> usize {
            self.0.as_mut_ptr() as usize
        }
    }

    /// The things of the game by the numbers of their instances ([`number`]).
    static THINGS: Mutex<Vec<usize>> = Mutex::new(Vec::new());
    unsafe extern "C" fn thing(instance: u32) -> usize {
        let all = THINGS.lock().unwrap();
        all.get(instance as usize & 0xFFFF).copied().filter(|_| instance >> 16 == 7).unwrap_or(0)
    }
    /// Water is to the east of 90 m.
    unsafe extern "C" fn deep(at: usize, to: *mut f32) {
        assert_eq!(at % 16, 0);
        // SAFETY: a place and room for a number.
        unsafe { *to = (*(at as *const f32) - 90.0).max(0.0) };
    }
    fn number(i: u32) -> u32 {
        7 << 16 | i
    }

    /// This is the game's material of snow, or it has none; and water is as above.
    pub(in super::super) fn snow_is(number: Option<u64>) {
        DEEP.store(deep as *const () as usize, Ordering::Release);
        ITS_BITS.store(0xFFFF, Ordering::Release);
        SNOW.store(number.unwrap_or(NONE), Ordering::Release);
    }

    /// A made-up world: things of a kind, in an interior or not (below 0), and whether the instance is an interior's.
    struct World {
        all: Vec<Box<Bytes<0x180>>>,
        _list: Vec<[usize; 2]>,
        _table: Box<[usize; 8]>,
        _head: Box<usize>,
    }
    impl World {
        fn new(of: &[(u8, i16, bool)]) -> World {
            let mut all: Vec<_> = of.iter().map(|(kind, interior, its)| {
                let mut b = Bytes::<0x180>::new();
                (b.put(KIND, *kind), b.put(INTERIOR, *interior), b.put(FLAGS, if *its { OF_INTERIOR } else { 0 }));
                b
            }).collect();
            let list: Vec<[usize; 2]> = all.iter_mut().map(|b| [b.at(), 7]).collect();
            let mut table = Box::new([0usize; 8]);
            table[INSTANCES / 8] = list.as_ptr() as usize;
            let head = Box::new(table.as_ptr() as usize);
            *THINGS.lock().unwrap() = list.iter().map(|b| b[0]).collect();
            LIST.store(&raw const *head as usize, Ordering::Release);
            THING.store(thing as *const () as usize, Ordering::Release);
            DEEP.store(deep as *const () as usize, Ordering::Release);
            World { all, _list: list, _table: table, _head: head }
        }

        /// What a hit has for the thing it hits.
        fn what(&self, i: u32) -> u32 {
            u32::from(self.all[i as usize].get::<u8>(KIND)) << KIND_OF.0 | i | 3 << 22
        }
    }

    const PRESSED: u32 = 25;
    const WATER: u32 = 150;
    const BUSH: u32 = 61;
    /// Concrete, grass, snow, water, a bush, tarmac.
    const OF: [u32; 6] = [2, GRASS, PRESSED, WATER, BUSH, 3];

    /// The game's materials, one of each of these kinds, and what it knows of the kinds.
    fn kinds(g: &Game) {
        materials(g, &OF);
        let its = |k: u32| {
            let at = g.room();
            there(at + KIND_FLAGS, if k == WATER { LIQUID | 1 } else { 1u32 });
            (k, at)
        };
        list(g, RVA_KINDS, &OF.map(its));
        assert_eq!(note_takes(BASE, &Materials::of(BASE).unwrap()), 4);
    }

    /// What the game's functions were called with: the materials, and what the thread was at.
    static CALLED: Mutex<Vec<(Vec<u64>, Option<usize>)>> = Mutex::new(Vec::new());
    unsafe extern "C" fn games_hit(hit: usize) -> usize {
        // SAFETY: the hit of the test below.
        CALLED.lock().unwrap().push((vec![unsafe { *((hit + MATERIAL) as *const u64) }], is_at()));
        11
    }
    unsafe extern "C" fn games_contact(how: usize, what: usize) -> usize {
        // SAFETY: as before.
        CALLED.lock().unwrap().push((SIDES.iter().map(|s| unsafe { *((what + s.material) as *const u64) }).collect(), is_at()));
        how
    }

    /// The numbers of a material have more in them: the room, and that it is wet.
    const MORE: u64 = 1 << 50 | 3 << 16;
    const UPWARDS: [f32; 3] = [0.0, 0.0, 1.0];

    /// Only ground and what stands on it for good is on the game's snow, outdoors, out of water and with whole snow there, and only while the game's function runs.
    #[test]
    fn a_hit_on_the_snow_is_one_on_the_games_snow() {
        let _one = alone();
        let w = World::new(&[(1, -1, false), (2, -1, false), (3, -1, false), (4, -1, false), (1, 5, false), (7, -1, true)]);
        let g = Game::new();
        kinds(&g);
        ORIG[0].store(games_hit as *const () as usize, Ordering::Release);
        SNOW.store(2, Ordering::Release);
        let mut hit = Bytes::<0xD0>::new();
        let mut goes_on = |x: f32, faces: [f32; 3], of: u32, material: u64, other: fn(&mut Bytes<0xD0>)| {
            hit.0.fill(0);
            (hit.put(AT, [x, 0.0, 5.0]), hit.put(FACES, faces), hit.put(WHAT, w.what(of)), hit.put(INSTANCE, number(of)), hit.put(MATERIAL, material));
            other(&mut hit);
            let was = hit.0;
            // SAFETY: as the game calls it: a hit that is whole.
            assert_eq!(unsafe { my_hit(hit.at()) }, 11);
            assert!(hit.0 == was, "all is as it came afterwards");
            let mut called = std::mem::take(&mut *CALLED.lock().unwrap());
            assert_eq!(called.len(), 1);
            let (materials, at) = called.remove(0);
            assert_eq!(at, (materials[0] != material).then_some(HITS));
            materials[0]
        };
        let mut goes = |x: f32, faces: [f32; 3], of: u32, material: u64| goes_on(x, faces, of, material, |_| ());
        let mut t = Told::default();
        // No snow lies.
        t.none();
        assert_eq!(goes(20.0, UPWARDS, 0, 1), 1);
        // Bare to the west of 0.
        told(&mut t, 1000, [0.0, 0.0], |x, _| f32::from(x < 0.0));
        assert_eq!([goes(20.0, UPWARDS, 0, 1), goes(20.0, UPWARDS, 0, MORE), goes(20.0, UPWARDS, 0, MORE | 5)], [2, MORE | 2, MORE | 2]);
        assert_eq!(goes(-20.0, UPWARDS, 0, 1), 1);
        // On a slope, but not on a wall and a ceiling.
        assert_eq!([[0.0, 0.8, 0.6], [0.0, 0.9, 0.4], [0.0, 0.0, -1.0], [0.0, 0.0, f32::NAN]].map(|f| goes(20.0, f, 0, 1)), [2, 1, 1, 1]);
        // A vehicle, a person, a loose thing; something in an interior, and an interior itself.
        assert_eq!([1, 2, 3, 4, 5].map(|of| goes(20.0, UPWARDS, of, 1)), [1; 5]);
        // In water; water, a bush, and what is no material of the game.
        assert_eq!([goes(100.0, UPWARDS, 0, 1), goes(20.0, UPWARDS, 0, 3), goes(20.0, UPWARDS, 0, 4), goes(20.0, UPWARDS, 0, 6)], [1, 3, 4, 6]);
        // The game says it is in water, and that it hit nothing.
        assert_eq!(goes_on(20.0, UPWARDS, 0, 1, |h| h.put(IN_WATER, 1u8)), 1);
        assert_eq!(goes_on(20.0, UPWARDS, 0, 1, |h| h.put(WHAT, NOTHING)), 1);
        // The game has no snow.
        SNOW.store(NONE, Ordering::Release);
        assert_eq!(goes_on(20.0, UPWARDS, 0, 1, |_| ()), 1);
        t.none();
        assert_eq!(HOW_MANY.load(Ordering::Acquire), 0);
    }

    /// Of two things that touch each has its own place and surface. A vehicle or a body stays what it is, and the ground below it is snow.
    #[test]
    fn what_falls_on_the_snow_touches_the_games_snow() {
        let _one = alone();
        let _w = World::new(&[(1, -1, false), (3, -1, false), (1, 5, false)]);
        let g = Game::new();
        kinds(&g);
        ORIG[1].store(games_contact as *const () as usize, Ordering::Release);
        SNOW.store(2, Ordering::Release);
        let mut t = Told::default();
        told(&mut t, 1000, [0.0, 0.0], |x, _| f32::from(x < 0.0));
        let mut what = Bytes::<0x270>::new();
        let mut goes = |x: f32, of: [u32; 2]| {
            for (s, of) in SIDES.iter().zip(of) {
                // The ground faces up, what falls on it down.
                let faces = if of == 1 { [0.0, 0.0, -1.0] } else { UPWARDS };
                let instance = if of == 9 { 0xFFFF_0000 } else { number(of) };
                (what.put(s.at, [x, 1.0, 5.0]), what.put(s.faces, faces), what.put(s.instance, instance), what.put(s.material, MORE | u64::from(of == 1)));
            }
            let was = what.0;
            // SAFETY: as the game calls it: what touches is whole.
            assert_eq!(unsafe { my_contact(5, what.at()) }, 5);
            assert!(what.0 == was, "all is as it came afterwards");
            let (materials, at) = CALLED.lock().unwrap().remove(0);
            assert_eq!(at, materials.contains(&(MORE | 2)).then_some(CONTACTS));
            materials.iter().map(|m| m & 0xFFFF).collect::<Vec<_>>()
        };
        assert_eq!([goes(20.0, [1, 0]), goes(20.0, [0, 1])], [[1, 2], [2, 1]]);
        // What is of no thing the game takes for ground.
        assert_eq!(goes(20.0, [1, 9]), [1, 2]);
        // Where the ground is bare, in water and indoors all is the game's.
        assert_eq!([goes(-20.0, [1, 0]), goes(100.0, [1, 0]), goes(20.0, [1, 2])], [[1, 0]; 3]);
        SNOW.store(NONE, Ordering::Release);
        assert_eq!(goes(20.0, [1, 0]), [1, 0]);
        t.none();
    }

    static SIZES: Mutex<Vec<[f32; 2]>> = Mutex::new(Vec::new());
    unsafe extern "C" fn games_mark(what: usize, look: usize) -> usize {
        // SAFETY: the mark of the test below.
        SIZES.lock().unwrap().push(unsafe { *((what + SIZE) as *const [f32; 2]) });
        look
    }

    /// In the snow a mark for other ground is left out, and that of a shot is no larger than one leaves there. Elsewhere all are the game's.
    #[test]
    fn only_marks_of_snow_are_laid_in_it() {
        let _one = alone();
        ORIG[2].store(games_mark as *const () as usize, Ordering::Release);
        (MARKS[0].store(0x77 | LAID, Ordering::Release), MARKS[1].store(0x88, Ordering::Release));
        let mut mark = Bytes::<0x130>::new();
        let mut goes = |name: u32, size: [f32; 2], at: Option<usize>| {
            (mark.put(0, name), mark.put(SIZE, size));
            let mine = at.map(begins);
            // SAFETY: as the game calls it.
            let out = unsafe { my_mark(mark.at(), 9) };
            mine.into_iter().for_each(is_done);
            assert_eq!(mark.get::<[f32; 2]>(SIZE), size, "as it came afterwards");
            let laid = std::mem::take(&mut *SIZES.lock().unwrap());
            assert_eq!(out, laid.len() * 9);
            laid
        };
        assert_eq!([goes(0x77, [0.4, 0.2], None), goes(0x88, [0.4, 0.2], None)], [[[0.4, 0.2]]; 2]);
        let small = goes(0x77, [0.4, 0.2], Some(HITS));
        assert!(small.len() == 1 && (small[0][0] - WIDEST).abs() < 1.0e-6 && (small[0][1] - WIDEST * 0.5).abs() < 1.0e-6, "{small:?}");
        assert_eq!(goes(0x77, [0.05, 0.06], Some(HITS)), [[0.05, 0.06]]);
        assert_eq!(goes(0x77, [0.4, 0.2], Some(CONTACTS)), [[0.4, 0.2]]);
        assert!(goes(0x88, [0.05, 0.05], Some(HITS)).is_empty() && goes(0x88, [0.4, 0.2], Some(CONTACTS)).is_empty());
        // One that is in no entry for snow is the game's, whatever its name is.
        assert_eq!([goes(0x99, [0.05, 0.05], Some(HITS)), goes(0, [0.05, 0.05], Some(HITS))], [[[0.05, 0.05]]; 2]);
        MARKS.iter().for_each(|m| m.store(0, Ordering::Release));
    }

    /// What an effect had as it started: its colour, whether its drops leave no marks, and whether its look was taken off.
    static STARTED: Mutex<Vec<([f32; 3], bool)>> = Mutex::new(Vec::new());
    static TAKEN_OFF: Mutex<Vec<(usize, u32)>> = Mutex::new(Vec::new());
    unsafe extern "C" fn games_effect(effect: usize) -> usize {
        // SAFETY: the effect of the test below.
        STARTED.lock().unwrap().push(unsafe { (*((effect + TINT) as *const [f32; 3]), *((effect + NO_MARKS.0) as *const u8) & NO_MARKS.1 != 0) });
        3
    }
    unsafe extern "C" fn games_look(effect: usize, look: u32) {
        TAKEN_OFF.lock().unwrap().push((effect, look));
    }

    #[test]
    fn what_starts_in_the_snow_is_white_from_the_first() {
        let _one = alone();
        ORIG[3].store(games_effect as *const () as usize, Ordering::Release);
        LOOK.store(games_look as *const () as usize, Ordering::Release);
        NEW.iter().for_each(|n| n.store(0, Ordering::Release));
        let mut rules = [(); 3].map(|_| Bytes::<0x240>::new());
        rules.iter_mut().zip([0x51u32, 0x52, 0x53]).for_each(|(r, name)| r.put(RULE_NAME, name));
        let at = rules.each_mut().map(|r| r.at());
        for (i, tint) in [(0, [3.0f32, 4.0, 5.0]), (1, [0.0; 3])] {
            WHITES[i].name.store(0x51 + i as u32, Ordering::Release);
            WHITES[i].tint.iter().zip(tint).for_each(|(to, v)| to.store(v.to_bits(), Ordering::Release));
            WHITES[i].rule.store(at[i], Ordering::Release);
        }
        let goes_at = |rule: usize, what: Option<usize>| {
            let mut effect = Bytes::<0xC60>::new();
            (effect.put(0, at[rule]), effect.put(TINT, PLAIN), effect.put(NO_MARKS.0, 0x21u8));
            let (mine, is_in) = (what.map(begins), what.is_some());
            // SAFETY: as the game calls it: an effect with its rule.
            assert_eq!(unsafe { my_effect(effect.at()) }, 3);
            mine.into_iter().for_each(is_done);
            assert_eq!(effect.get::<u8>(NO_MARKS.0) & 0x21, 0x21);
            let off = std::mem::take(&mut *TAKEN_OFF.lock().unwrap());
            assert_eq!(off, if is_in { vec![(effect.at(), 0xFFFF)] } else { Vec::new() });
            STARTED.lock().unwrap().remove(0)
        };
        let goes = |rule: usize, is_in: bool| goes_at(rule, is_in.then_some(HITS));
        assert_eq!([goes(0, false), goes(1, false), goes(2, false)], [(PLAIN, false); 3]);
        assert_eq!([goes(0, true), goes(1, true)], [([3.0, 4.0, 5.0], true), (PLAIN, true)]);
        assert!(NEW.iter().all(|n| n.load(Ordering::Acquire) == 0));
        // The same at a step, which is counted apart.
        let many = || [EFFECTS, STEPS].map(|i| MANY[i].load(Ordering::Relaxed));
        let were = many();
        assert_eq!([goes_at(0, Some(STEPS)), goes(0, true)], [([3.0, 4.0, 5.0], true); 2]);
        assert_eq!((many(), of_steps()), ([were[0] + 1, were[1] + 1], were[1] + 1));
        // One that is not known yet is told to the worker, once.
        assert_eq!([goes(2, true), goes(2, true)], [(PLAIN, true); 2]);
        assert_eq!(NEW.iter().map(|n| n.swap(0, Ordering::AcqRel)).filter(|n| *n != 0).collect::<Vec<_>>(), [at[2]]);
        // Another one where a known one was.
        rules[0].put(RULE_NAME, 0x99u32);
        assert_eq!(goes(0, true), (PLAIN, true));
        (NEW.iter().for_each(|n| n.store(0, Ordering::Release)), WHITES.iter().for_each(|w| w.rule.store(0, Ordering::Release)));
    }

    /// Other threads are at something else meanwhile.
    #[test]
    fn only_the_thread_that_is_at_it_is_meant() {
        let _one = alone();
        assert_eq!(is_at(), None);
        let mine = begins(CONTACTS);
        assert_eq!((is_at(), std::thread::spawn(is_at).join().unwrap()), (Some(CONTACTS), None));
        let others: Vec<_> = (0..4).map(|_| std::thread::spawn(|| {
            let mine = begins(HITS);
            let is = is_at();
            is_done(mine);
            (is, is_at())
        })).collect();
        others.into_iter().for_each(|o| assert_eq!(o.join().unwrap(), (Some(HITS), None)));
        assert_eq!(is_at(), Some(CONTACTS));
        is_done(mine);
        assert_eq!(is_at(), None);
        // With no place left all is as if there were no snow.
        let all: Vec<_> = AT_IT.iter().map(|_| begins(HITS)).collect();
        assert!(all.iter().all(Option::is_some) && begins(HITS).is_none());
        all.into_iter().for_each(is_done);
        assert_eq!((is_at(), HOW_MANY.load(Ordering::Acquire)), (None, 0));
    }

    /// A list as the game has them inside another thing: where it is, and behind that how many.
    fn inside<T: Copy>(g: &Game, at: usize, of: &[T]) {
        let to = g.room();
        there(at, to);
        there(at + 8, of.len() as u16);
        of.iter().enumerate().for_each(|(i, v)| there(to + i * size_of::<T>(), *v));
    }

    /// Something with a name in one of the game's lists.
    fn made<T: Copy>(g: &Game, v: T) -> usize {
        let at = g.room();
        there(at, v);
        at
    }

    fn mark(name: u32, round: Option<[f32; 2]>, sides: [f32; 4]) -> Mark {
        let mut m = [0; 21];
        m[0] = name;
        if let Some(wide) = round {
            m[MARK_ROUND.0] = MARK_ROUND.1;
            MARK_WIDE.iter().zip(wide).for_each(|(i, v)| m[*i] = v.to_bits());
        }
        MARK_SIDES.iter().zip(sides).for_each(|(i, v)| m[*i] = v.to_bits());
        m
    }

    fn entry(mark: u32, scale: f32, bursts: [u32; 2]) -> Entry {
        [mark, scale.to_bits(), 0, 0, bursts[0], 0, bursts[1], 0]
    }

    fn touch(burst: u32, mark: u32) -> Touch {
        let mut t = [0; 49];
        (t[5], t[10], t[TOUCH_MARK]) = (burst, burst, mark);
        t
    }

    const POWDER: u32 = 0x501;
    const DUST: u32 = 0x502;
    const EARTH: u32 = 0x503;
    const LATE: u32 = 0x504;
    const HOLE: u32 = 0x701;
    const DENT: u32 = 0x702;
    const CRATER: u32 = 0x703;
    const DROP: u32 = 0x704;

    /// Two groups of weapons, of which one has nothing for snow, and what a thing of one kind does to three others.
    fn tables(g: &Game) {
        let row = |of: &[Entry], other: u32| {
            let at = g.room();
            there(at + OTHER_ROW, other);
            inside(g, at + ENTRIES, of);
            at
        };
        let group = |of: &[[u32; 2]]| {
            let at = g.room();
            inside(g, at + GROUP_KINDS, of);
            at
        };
        list(g, RVA_GROUPS, &[(0x11, group(&[[PRESSED, 0x21], [GRASS, 0x22]])), (0x12, group(&[[GRASS, 0x22]]))]);
        let of_snow = row(&[entry(0x31, 0.5, [0x41, 0x43]), entry(0x32, 1.0, [0x41, 0])], 0x23);
        list(g, RVA_ROWS, &[(0x21, of_snow), (0x22, row(&[entry(0x33, 1.0, [0x42, 0])], 0)), (0x23, row(&[entry(0x34, 1.0, [0x44, 0])], 0))]);
        let round = |name: u32, wide: [f32; 2]| made(g, mark(name, Some(wide), [0.0; 4]));
        let dent = made(g, mark(DENT, None, [0.3, 0.4, 0.1, 0.2]));
        list(g, RVA_MARKS, &[(0x31, round(HOLE, [0.1, 0.2])), (0x32, dent), (0x33, round(CRATER, [0.2, 0.25])), (0x34, round(CRATER, [0.3, 0.3]))]);
        let burst = |names: [u32; 6]| made(g, names);
        list(g, RVA_BURSTS, &[
            (0x41, burst([POWDER, POWDER, 0, 0, 0, 0])),
            (0x42, burst([EARTH, DUST, 0, 0, 0, 0])),
            (0x43, burst([0, 0, DUST, 0, 0, 0])),
            (0x44, burst([LATE, 0, 0, 0, 0, 0])),
        ]);
        let of = g.room();
        inside(g, of + TOUCHING_KINDS, &[[PRESSED, 0x61], [GRASS, 0x62], [2, 0x63]]);
        list(g, RVA_TOUCHING, &[(89, of)]);
        let touches = |t: &[Touch]| {
            let at = g.room();
            inside(g, at, t);
            at
        };
        list(g, RVA_TOUCHED, &[(0x61, touches(&[touch(DUST, DROP), touch(0, DENT)])), (0x62, touches(&[touch(EARTH, DENT)])), (0x63, touches(&[]))]);
    }

    /// The worker with all ready for hits: of the game's materials ([`OF`]) number 2 is its snow.
    pub(in super::super) fn ready(g: &Game) -> Hits {
        (kinds(g), tables(g));
        HOOKED.store(true, Ordering::Release);
        let mut h = Hits::default();
        h.look(BASE, 1000);
        HOOKED.store(false, Ordering::Release);
        assert!(h.ready);
        h
    }

    /// Whether an effect with this rule gets a colour as it starts in the snow; none: it is not known.
    pub(in super::super) fn colours(at: usize) -> Option<bool> {
        WHITES.iter().find(|w| w.rule.load(Ordering::Acquire) == at).map(|w| f32::from_bits(w.tint[0].load(Ordering::Acquire)) > 0.0)
    }

    #[test]
    fn the_lists_say_what_there_is_for_snow() {
        let g = Game::new();
        assert!(hits(BASE).is_empty() && contacts(BASE).is_empty(), "nothing is there");
        tables(&g);
        let has = |kind: u32, effects: &[u32], mark: u32, size: [f32; 2]| Has { kinds: [kind; 2], effects: effects.to_vec(), marks: vec![(mark, Some(size))] };
        let grass = has(GRASS, &[DUST, EARTH], CRATER, [0.2, 0.25]);
        let snow = [has(PRESSED, &[POWDER, DUST], HOLE, [0.05, 0.1]), has(PRESSED, &[POWDER], DENT, [0.1, 0.4]), has(PRESSED, &[LATE], CRATER, [0.3, 0.3])];
        let all = hits(BASE);
        assert_eq!(all, [snow.into_iter().chain([grass.clone()]).collect::<Vec<_>>(), vec![grass]]);
        let touch = contacts(BASE);
        let is = |kind: u32, effects: &[u32], mark: u32| Has { kinds: [89, kind], effects: effects.to_vec(), marks: vec![(mark, None)] };
        assert_eq!(touch, [is(PRESSED, &[DUST], DROP), is(PRESSED, &[], DENT), is(GRASS, &[EARTH], DENT)]);
        // A mark is one of snow if no other ground has it, neither by a hit nor by a contact.
        let both: Vec<&Has> = all.iter().flatten().chain(&touch).collect();
        let marks: Vec<_> = marks_on(&both, PRESSED).into_iter().map(|(n, (size, only))| (n, size, only)).collect();
        assert_eq!(marks, [(HOLE, Some([0.05, 0.1]), true), (DENT, Some([0.1, 0.4]), false), (CRATER, Some([0.3, 0.3]), false), (DROP, None, true)]);
        assert!(marks_on(&both, 24).is_empty());
        // One that ice has as well is still none of other ground.
        let (hit, on) = (|kind: u32| Has { kinds: [kind; 2], effects: Vec::new(), marks: vec![(HOLE, None)] }, |all: [Has; 2]| marks_on(&all.each_ref(), PRESSED)[&HOLE].1);
        assert_eq!([ICE, 24, GRASS].map(|other| on([hit(PRESSED), hit(other)])), [true, true, false]);
    }

    /// The worker has the effects for snow ready before anything is told of the snow, finds those that come later, and gives all back.
    #[test]
    fn what_flies_up_is_white_while_snow_lies() {
        let _one = alone();
        (WRITES.set(true), KNOWN.set(true));
        let g = Game::new();
        kinds(&g);
        let mut h = Hits::default();
        HOOKED.store(false, Ordering::Release);
        h.look(BASE, 1000);
        assert_eq!(h.later, 0, "without a hook nothing is looked for");
        HOOKED.store(true, Ordering::Release);
        h.look(BASE, 1000);
        assert!(!h.ready && SNOW.load(Ordering::Acquire) == NONE, "the lists are not there yet");
        tables(&g);
        let rule = |name: u32, colour: [f32; 3]| (name, g.rule(name, [1.0; 4], &[its(colour, 0.5)]));
        let rules = [rule(POWDER, [0.95, 0.97, 1.0]), rule(DUST, BROWN), rule(EARTH, BROWN), rule(LATE, BROWN)];
        let at = |i: usize| (rules[i].0, rules[i].1.0);
        packs(&g, &[at(0), at(1), at(2)]);
        let shares = || [0, 1, 2, 3].map(|i| rd::<f32>(rules[i].1.1[0] + SHARE).unwrap() > 0.5);
        h.look(BASE, 1100);
        assert!(!h.ready, "not again so soon");
        h.look(BASE, 4000);
        assert!(h.ready && SNOW.load(Ordering::Acquire) == 2);
        assert_eq!((shares(), h.missing.iter().copied().collect::<Vec<_>>()), ([false, true, false, false], vec![LATE]));
        let tint = |rule: usize| WHITES.iter().find(|w| w.rule.load(Ordering::Acquire) == at(rule).1).map(|w| f32::from_bits(w.tint[0].load(Ordering::Acquire)) > 0.0);
        assert_eq!([0, 1, 2, 3].map(tint), [Some(false), Some(true), None, None]);
        let laid = |name: u32| MARKS.iter().map(|m| m.load(Ordering::Acquire)).find(|m| *m as u32 == name).map(|m| m & LAID != 0);
        assert_eq!([HOLE, DENT, CRATER, DROP, 0x99].map(laid), [Some(true), Some(false), Some(false), Some(true), None]);
        // One that comes later, and one that is in no entry for snow.
        packs(&g, &[at(0), at(1), at(2), at(3)]);
        is_new(at(2).1);
        h.look(BASE, 5000);
        assert_eq!((shares(), tint(2), tint(3)), ([false, true, true, false], Some(true), None));
        h.look(BASE, 9000);
        assert_eq!((shares(), tint(3), h.missing.len()), ([false, true, true, true], Some(true), 0));
        h.let_go(BASE);
        assert_eq!((shares(), SNOW.load(Ordering::Acquire)), ([false; 4], NONE));
        assert!(!h.ready && h.rules.is_empty() && [0, 1, 2, 3].map(tint) == [None; 4] && laid(HOLE).is_none());
        // And once more.
        h.look(BASE, 20_000);
        assert!(h.ready && shares() == [false, true, false, true]);
        h.let_go(BASE);
        HOOKED.store(false, Ordering::Release);
    }

    /// The game drops its effects and loads them again somewhere else, more often than there are places for them: each is white from the next look on, also where another
    /// one was before, and those that are still there keep their places.
    #[test]
    fn effects_that_are_loaded_again_and_again_are_white() {
        let _one = alone();
        (WRITES.set(true), KNOWN.set(true));
        let g = Game::new();
        (kinds(&g), tables(&g));
        HOOKED.store(true, Ordering::Release);
        let mut h = Hits::default();
        let stays = g.rule(DUST, [1.0; 4], &[its(BROWN, 0.5)]);
        packs(&g, &[(DUST, stays.0), (0x77, stays.0)]);
        h.look(BASE, 1000);
        assert!(h.ready);
        let is_white = |at: usize, name: u32| WHITES.iter().any(|w| w.rule.load(Ordering::Acquire) == at && w.name.load(Ordering::Acquire) == name && f32::from_bits(w.tint[0].load(Ordering::Acquire)) > 0.0);
        let of: Vec<usize> = (0..4).map(|_| g.rule(0x900, [1.0; 4], &[its(BROWN, 0.5)]).0).collect();
        for i in 0..WHITES.len() as u32 + 60 {
            // One place in memory after the other has it, each time as another one; what was there before is gone.
            let (at, name) = (of[i as usize % 4], 0x1000 + i);
            there(at + RULE_NAME, name);
            is_new(at);
            h.look(BASE, 1000 + u64::from(i + 1) * LOOKS);
            assert!(is_white(at, name) && is_white(stays.0, DUST), "{i}");
            assert!(h.rules.len() <= 8, "{}", h.rules.len());
        }
        h.let_go(BASE);
        HOOKED.store(false, Ordering::Release);
    }

    /// Earth gets the colour it needs itself, whatever flies with it: blood and sparks, which keep theirs.
    #[test]
    fn blood_and_sparks_keep_their_colour() {
        let _one = alone();
        (WRITES.set(true), KNOWN.set(true));
        let g = Game::new();
        let of = |name: u32, parts: &[[f32; 3]]| g.rule(name, [1.0; 4], &parts.iter().map(|c| its(*c, 0.5)).collect::<Vec<_>>());
        let ([alone, mixed], none) = ([of(0x1, &[BROWN]), of(0x2, &[[0.7, 0.0, 0.0], BROWN, [1.0, 0.55, 0.12]])], of(0x3, &[[0.7, 0.0, 0.0], [1.0, 0.55, 0.12]]));
        let [is, too, not] = [&alone, &mixed, &none].map(|r| Ours::of_earth(BASE, r.0));
        assert!(is.tint().is_some() && too.tint() == is.tint() && not.tint().is_none());
        assert_eq!([is.prepare(BASE), too.prepare(BASE), not.prepare(BASE)], [1, 1, 0]);
        assert_eq!(mixed.1.iter().map(|p| rd::<f32>(p + SHARE).unwrap() > 0.5).collect::<Vec<_>>(), [false, true, false]);
        [is, too].iter().for_each(|o| o.back(BASE));
        assert!(alone.1.iter().chain(&mixed.1).all(|p| rd::<f32>(p + SHARE) == Some(0.0)));
    }

    /// Without a material of snow all stays the game's; without an entry for it there is snow all the same, and nothing flies.
    #[test]
    fn without_snow_of_the_games_nothing_is_done() {
        let _one = alone();
        let g = Game::new();
        kinds(&g);
        tables(&g);
        HOOKED.store(true, Ordering::Release);
        materials(&g, &[2, GRASS]);
        let mut h = Hits::default();
        h.look(BASE, 1000);
        assert!(h.over && !h.ready && SNOW.load(Ordering::Acquire) == NONE);
        h.let_go(BASE);
        materials(&g, &[2, GRASS, 24]);
        h.look(BASE, 1000);
        assert!(h.ready && SNOW.load(Ordering::Acquire) == 2 && h.rules.is_empty() && MARKS[0].load(Ordering::Acquire) == 0);
        h.let_go(BASE);
        HOOKED.store(false, Ordering::Release);
    }

    /// The hooks go in only where the program is the known one, whoever has a jump at its start.
    #[test]
    fn it_knows_the_functions() {
        for code in [&HIT[..], &CONTACT[..], &MARK[..], &EFFECT[..]] {
            assert!(!known(BASE, code), "nothing is there");
            for (at, from, many, _) in code {
                (0..from + many).for_each(|i| there(BASE + at + i, 0x90u8));
            }
            for first in [0x41u8, 0x56, 0xE9] {
                there(BASE + code[0].0, first);
                assert!(!known(BASE, code), "other code");
            }
        }
    }
}
