//! What wheels throw up in the snow. The game has an effect for that by the material of the ground below each wheel: clods,
//! sand and dust, whose drops leave marks where they land. It does not know of the snow on that ground, so all of it is brown
//! on white. But it has materials of snow as well, and effects of wheels on them. So while a wheel stands in the snow the
//! game is told that the material below it is snow ([`my_wheel`]), and does the rest by itself: what is thrown up, how much
//! of it by how fast the wheel rolls and slips, and what its tyre takes along. This is done for each wheel in what the game's
//! function is called with, on the thread that calls it. Nothing that others share is changed for it.
//!
//! How much snow lies at the wheel, and whether its vehicle is in an interior, is asked as for the marks of tyres
//! ([`super::skids::below`]). Farther off than that is known the streets count as bare where traffic wears them down to the ground. Where anything is seen of the ground, indoors, in water and on top of a vehicle or a thing all
//! stays the game's. A wheel in the snow throws up nothing where the game has no material of snow, or where its effects are
//! not built as they are known here.
//!
//! On roads less snow lies than beside them, and where traffic wears them less of that is loose ([`super::skids::loose`]). So less flies there ([`amount`]):
//! the game is told that the wheel slips and rolls less than it does, by which it goes for how much that is, and the worker has what flies fainter as well
//! ([`Thrown::faint`]).
//!
//! Most of what these effects are made of is as brown as sand. The worker makes it white as it does the powder off cars
//! ([`Thrown`], [`super::rotor::Ours`]), and has their drops leave no marks.
//!
//! What a vehicle throws up whose wheels are too far off for that is another effect, by the ground below the snow as well. The
//! function that begins it knows no place of a wheel: so there is none while snow lies ([`Thrown::far`]).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use super::rotor::{self, Ours};
use super::shed::{RULE_NAME, effect_by, no_marks};
use super::skids::{Below, Code, below, is_told, loose, put_in};
use super::tracks::Materials;
use super::{rd, rd_all, wr};
use crate::settings::{self, FROM_WHEELS, SNOW_FROM_WHEELS};

/// Does all there is to be seen of one wheel for one frame: what it throws up, its marks, what its tyre takes along and what
/// it splashes onto its own vehicle. (what is known of the wheel: [`AT`] and the others)
const RVA_WHEEL: usize = 0x339_F3A0;
/// How it begins and where it reads that; where it has the kind of the ground by the number of the material, and where the
/// game's own snow comes in; where the look of the ground goes by the same number; and how the effect of a wheel is put in
/// the game's list.
const CODE: [Code; 6] = [
    (RVA_WHEEL, 16, 293, 0xA5E0_51B6_D03B_C536),
    (0x339_F530, 0, 175, 0x373A_673B_5ABD_9839),
    (0x33A_0134, 0, 175, 0x4777_4193_75EF_C9BE),
    (0x33A_0239, 0, 95, 0x4851_753D_0B3F_FB5F),
    (0x547_D33B, 0, 62, 0xB892_656A_5CBB_65FC),
    (0x95B_045, 0, 59, 0xEC6E_5878_6F86_C8AB),
];
/// In what it is called with: where it is kept which places of the vehicle's body have a splash of the ground (0: none is put
/// there), how deep the wheel is in water (m), whether the vehicle is in an interior, the vehicle, person or thing the wheel
/// stands on (0: the ground), where it touches that, and the number of the material there.
const SPLASHES: usize = 0x18;
const WATER: usize = 0x94;
const INSIDE: usize = 0x137;
const ON: usize = 0x140;
const AT: usize = 0x160;
const MATERIAL: usize = 0x1C8;
/// And the wheel itself; how fast it slips and how fast it rolls: from how much on it throws something up, and how much that is, goes by these. Where the
/// function reads both, and the code there.
const ITSELF: usize = 0;
const SLIPS: usize = 0x1E0;
const ROLLS: usize = 0x1E4;
const READS: [(usize, [u8; 8]); 2] = [(0x339_F4F9, [0xC5, 0xFA, 0x10, 0x8E, 0xE4, 0x01, 0, 0]), (0x339_F520, [0xC5, 0xFA, 0x10, 0x86, 0xE0, 0x01, 0, 0])];
/// On a road as much flies up as in so much of the deep snow beside it.
const ON_ROADS: f32 = 0.3;
/// For hardly any the wheel slips and rolls by the first part of what it does, and what flies is as strong as the second; for more it is more, up to all.
/// That goes from the one to the other by no more than the third in each look.
const LEAST: [f32; 2] = [0.1, 0.15];
const FADES: f32 = 0.08;

/// The kinds of ground that are snow to the game's effects ([`super::tracks::MATERIAL_KIND`]), the best first: pressed snow, which
/// it takes wherever snow of its own lies, loose snow, and slush.
pub(super) const SNOWS: [u32; 3] = [25, 24, 26];

/// The game's lists for wheels, each of names in order and where each is (how many: +8): the kinds of tyres, what a tyre does
/// on a kind of ground, the effects of that, and what a tyre can take along.
const RVA_TYRES: usize = 0x9E2_DB68;
const RVA_ROWS: usize = 0x9E2_DB80;
const RVA_EFFECTS: usize = 0x9E2_DBB0;
pub(super) const RVA_TAKEN: usize = 0x99A_43C8;
/// A kind of tyre has a list for each of six states, of the kinds of ground and the name of what it does there: rolling and on
/// its rim; the same on wet ground, which any ground is that a tyre takes something along from; and the same in water. Where
/// such a list is (+8), and how many there are in it (+0x10).
const STATES: usize = 6;
const OUT_OF_WATER: usize = 4;
const STATE: usize = 0x18;
/// The name of the effects, in what a tyre does. And where the names are in those: what it throws up as it slips (the second is
/// for some vehicles instead), as it rolls (the same), as it burns, as it drips, as it spins, and as its spring gives.
const ITS_EFFECTS: usize = 4;
const NAMES: [usize; 8] = [0x04, 0x28, 0x48, 0x60, 0x6C, 0x9C, 0xBC, 0xD4];
/// And what a vehicle far off throws up as a whole (0: nothing). The next number says from how far on.
const FAR: usize = 0x64;
/// The name of snow among what a tyre can take along. The first number there is the kind of ground its effects are of then.
pub(super) const SNOW_TAKEN: u32 = 0xEFB6_EFF6;

/// The game's packs of effects: a bit for each of 256 that is there, behind these a bit for each that is not to be used yet,
/// and where each pack is. In a pack its list of effects: their names in order, how many, and where their rules are.
const RVA_PACKS: usize = 0x7BB_BC00;
const RVA_PACK: usize = 0x7BB_C050;
const PACKED: usize = 0x28;
const PACKED_NAMES: usize = 0x20;
const PACKED_MANY: usize = 0x28;
const PACKED_RULES: usize = 0x30;
/// In a rule: with this bit the particles have the look of the ground, taken from what lies below the snow.
const LIKE_GROUND: (usize, u8) = (0x55, 0x02);
/// In the game's list of effects that go on, the second number of a wheel's is the wheel, and the third what it is for, up to
/// this.
const LAST_USE: u64 = 10;

/// The effects are looked at this often (ms), one that is as it is to be again after so long, and what the game does not have
/// yet is looked for after so long again, and an effect of it after twice as long each time, up to the last.
const LOOKS: u64 = 20;
const AGAIN: u64 = 500;
const LATER: u64 = 2000;
const LATEST: u64 = 60_000;
/// How many wheels there were is logged at most so often (ms).
const SAYS: u64 = 60_000;

static ORIG: AtomicUsize = AtomicUsize::new(0);
static HOOKED: AtomicBool = AtomicBool::new(false);
/// Whether [`READS`] is as it is known: else as much is thrown up wherever snow lies.
static GOES_BY_IT: AtomicBool = AtomicBool::new(false);
/// How much each of the wheels last looked at is to throw up: which it is, and behind that the part (of 255). Its place goes by which it is ([`place_of`]).
const WHEELS: usize = 1024;
static MUCH: [AtomicU64; WHEELS] = [const { AtomicU64::new(0) }; WHEELS];

fn place_of(wheel: usize) -> usize {
    ((wheel as u64 >> 4).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 54) as usize % WHEELS
}

/// This wheel is to throw up so much; none: whatever the game has it throw up.
fn note(wheel: usize, much: Option<f32>) {
    let (at, is) = (&MUCH[place_of(wheel)], (wheel as u64) << 8);
    match much {
        Some(much) => at.store(is | (much * 255.0) as u64, Ordering::Relaxed),
        None if at.load(Ordering::Relaxed) & !0xFF == is => at.store(0, Ordering::Relaxed),
        None => (),
    }
}

/// How much this wheel is to throw up, as it was noted last.
fn noted(wheel: u64) -> Option<f32> {
    let is = MUCH[place_of(wheel as usize)].load(Ordering::Relaxed);
    (is >> 8 == wheel && wheel != 0).then(|| (is & 0xFF) as f32 / 255.0)
}

/// Whether this wheel was out of the snow as it was looked at last.
fn is_out(wheel: u64) -> bool {
    wheel != 0 && MUCH[place_of(wheel as usize)].load(Ordering::Relaxed) == 0
}

/// The number of the game's material of snow, from when the worker has its effects ready.
static SNOW: AtomicU64 = AtomicU64::new(NONE);
const NONE: u64 = u64::MAX;
/// How many times a wheel was in the snow, where something is seen of the ground, and indoors.
static MANY: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// A bit for each of the game's materials that is of a street, and which bits of a material's number say which one it is. And whether traffic bares
/// streets, or only presses the snow there.
static STREETS: [AtomicU64; 64] = [const { AtomicU64::new(0) }; 64];
static ITS_BITS: AtomicU64 = AtomicU64::new(0);
static BARES: AtomicBool = AtomicBool::new(false);
/// The kinds of ground streets are made of ([`super::tracks::MATERIAL_KIND`]): concrete, tarmac and other stone.
const PAVED: std::ops::RangeInclusive<u32> = 2..=11;

/// Whether this material is one of a street.
fn is_street(number: u64) -> bool {
    let n = number & ITS_BITS.load(Ordering::Relaxed);
    STREETS.get((n / 64) as usize).is_some_and(|bits| bits.load(Ordering::Relaxed) >> (n % 64) & 1 != 0)
}

/// Notes which materials these are; `bares`: whether traffic wears the snow down to the ground.
fn note_streets(all: &Materials, bares: bool) {
    BARES.store(bares, Ordering::Relaxed);
    let is = |n: u64| n < u64::from(all.many) && all.kind(n).is_some_and(|k| PAVED.contains(&k));
    for (i, bits) in STREETS.iter().enumerate() {
        bits.store((0..64).filter(|b| is(i as u64 * 64 + b)).fold(0, |all, b| all | 1 << b), Ordering::Relaxed);
    }
    ITS_BITS.store(all.bits(), Ordering::Relaxed);
}

/// What is to be seen of the snow where something touches ground of this material. `inside`: whether none lies there whatever there is about it, as in
/// an interior; asked only where that matters.
pub(super) fn lies(at: [f32; 3], material: u64, inside: impl FnOnce() -> bool) -> Below {
    let is = below(at, inside);
    if is.is_white() && !is_told(at) && BARES.load(Ordering::Relaxed) && is_street(material) { Below::Snow(1.0) } else { is }
}

/// Whether a wheel is to throw up snow. `at`: where it touches the ground, which is of this material.
fn in_snow(at: [f32; 3], material: u64, inside: impl FnOnce() -> bool) -> bool {
    let is = lies(at, material, inside);
    let which = match is {
        Below::Bare => return false,
        Below::Snow(_) => usize::from(!is.is_white()),
        Below::Indoors => 2,
    };
    MANY[which].fetch_add(1, Ordering::Relaxed);
    is.is_white()
}

/// How much snow a wheel is to throw up where it touches the ground of this material: of what it does in deep snow, and by what is chosen for all.
fn amount(at: [f32; 3], material: u64) -> f32 {
    let chosen = FROM_WHEELS[usize::from(settings::value(SNOW_FROM_WHEELS)).min(FROM_WHEELS.len() - 1)];
    (chosen * if is_street(material) { ON_ROADS } else { 1.0 } * loose(at)).min(1.0)
}

/// So much of what something is for so much snow: this for hardly any.
fn part(least: f32, much: f32) -> f32 {
    least + (1.0 - least) * much
}

/// In place of the game's. No lock is taken here and nothing is allocated: its threads come here for each wheel.
unsafe extern "C" fn my_wheel(of: usize) {
    // SAFETY: the original has the same signature, and is called with what came. That is the caller's own, whole and
    // writable, and has its values again once the original is done.
    unsafe {
        let orig: unsafe extern "C" fn(usize) = std::mem::transmute(ORIG.load(Ordering::Acquire));
        let on_ground = *((of + ON) as *const usize) == 0 && *((of + WATER) as *const f32) <= 0.0;
        let (wheel, at, material) = (*((of + ITSELF) as *const usize), *((of + AT) as *const [f32; 3]), (of + MATERIAL) as *mut u64);
        if !on_ground || !in_snow(at, *material, || *((of + INSIDE) as *const u8) != 0) {
            note(wheel, None);
            return orig(of);
        }
        let (snow, much) = (SNOW.load(Ordering::Acquire), amount(at, *material));
        if snow == NONE || much <= 0.0 {
            return;
        }
        note(wheel, Some(much));
        let splashes = (of + SPLASHES) as *mut usize;
        let was = (*material, *splashes);
        // The splashes go by what the wheel itself has of the ground, not by this number: so none is put there.
        (*material, *splashes) = (snow, 0);
        let fast = [SLIPS, ROLLS].map(|at| (of + at) as *mut f32);
        let had = fast.map(|v| *v);
        if GOES_BY_IT.load(Ordering::Relaxed) {
            fast.into_iter().zip(had).for_each(|(v, had)| *v = had * part(LEAST[0], much));
        }
        orig(of);
        (*material, *splashes) = was;
        fast.into_iter().zip(had).for_each(|(v, had)| *v = had);
    }
}

/// Puts the hook in, at the start: it holds the game up for a moment.
pub(super) fn hook(base: usize) {
    // SAFETY: of the same signature, and a part of this library, which stays.
    let done = unsafe { put_in(base, &CODE, my_wheel as *const () as usize, &ORIG) };
    HOOKED.store(done.is_ok(), Ordering::Release);
    let read = READS.map(|(at, _)| rd::<[u8; 8]>(base + at));
    GOES_BY_IT.store(read == READS.map(|r| Some(r.1)), Ordering::Release);
    match done {
        Ok(()) if GOES_BY_IT.load(Ordering::Acquire) => tracing::info!("snow: wheels in the snow throw up snow, less on roads"),
        Ok(()) => tracing::warn!("snow: wheels in the snow throw up as much of it everywhere: {read:02x?}"),
        Err(e) => tracing::warn!("snow: wheels in the snow throw up what is below it: {e}"),
    }
}

// ------------------------------------------------------------------ the worker's side

fn ptr(at: usize) -> Option<usize> {
    rd::<usize>(at).filter(|&p| p > 0x10000)
}

/// One of the game's lists: names, and where each is.
pub(super) fn listed(base: usize, list: usize) -> Vec<(u32, usize)> {
    let mut all = vec![[0u64; 2]; usize::from(rd::<u16>(base + list + 8).unwrap_or(0))];
    let whole = ptr(base + list).is_some_and(|at| rd_all(at, &mut all));
    all.iter().filter(|e| whole && e[1] > 0x10000).map(|e| (e[0] as u32, e[1] as usize)).collect()
}

/// An effect wheels have in the snow: whether they have it on no other ground, and for which states and which of [`NAMES`].
#[derive(Debug, Default, PartialEq)]
struct Has {
    only: bool,
    uses: BTreeSet<(usize, usize)>,
}

/// The effects wheels have on ground of these kinds, by their names.
fn had_on(base: usize, kinds: &[u32]) -> BTreeMap<u32, Has> {
    let names = |at: usize| NAMES.map(|n| rd::<u32>(at + n).unwrap_or(0));
    let effects: HashMap<u32, [u32; NAMES.len()]> = listed(base, RVA_EFFECTS).into_iter().map(|(name, at)| (name, names(at))).collect();
    let rows: HashMap<u32, u32> = listed(base, RVA_ROWS).into_iter().filter_map(|(name, at)| Some((name, rd(at + ITS_EFFECTS)?))).collect();
    let (mut there, mut elsewhere) = (BTreeMap::<u32, Has>::new(), HashSet::new());
    for (state, of) in listed(base, RVA_TYRES).into_iter().flat_map(|(_, tyre)| (0..STATES).map(move |s| (s, tyre + s * STATE + 8))) {
        let mut all = vec![[0u32; 2]; usize::from(rd::<u16>(of + 8).unwrap_or(0)).min(1024)];
        if !ptr(of).is_some_and(|at| rd_all(at, &mut all)) {
            continue;
        }
        for (kind, names) in all.iter().filter_map(|[kind, row]| Some((kind, effects.get(rows.get(row)?)?))) {
            for (which, name) in names.iter().enumerate().filter(|(_, n)| **n != 0) {
                if !kinds.contains(kind) {
                    elsewhere.insert(*name);
                } else if state < OUT_OF_WATER {
                    there.entry(*name).or_default().uses.insert((state, which));
                }
            }
        }
    }
    there.iter_mut().for_each(|(name, has)| has.only = !elsewhere.contains(name));
    there
}

/// Where the rules of these effects are, by their names, as far as the game has them.
pub(super) fn rules_of(base: usize, names: impl Iterator<Item = u32> + Clone) -> HashMap<u32, usize> {
    let mut found = HashMap::new();
    let Some([there, not_yet]) = rd::<[[u64; 4]; 2]>(base + RVA_PACKS) else { return found };
    for pack in (0..256).filter(|i| there[i / 64] & !not_yet[i / 64] & 1 << (i % 64) != 0) {
        let Some(list) = ptr(base + RVA_PACK + pack * 8).and_then(|p| ptr(p + PACKED)) else { continue };
        let mut its = vec![0u32; usize::from(rd::<u16>(list + PACKED_MANY).unwrap_or(0))];
        let (Some(at), Some(rules)) = (ptr(list + PACKED_NAMES), ptr(list + PACKED_RULES)) else { continue };
        if !rd_all(at, &mut its) {
            continue;
        }
        for name in names.clone() {
            let rule = its.iter().position(|n| *n == name).and_then(|i| ptr(rules + i * 8));
            if let Some(rule) = rule.filter(|r| rd(r + RULE_NAME) == Some(name)) {
                found.entry(name).or_insert(rule);
            }
        }
    }
    found
}

/// Has vehicles far off throw up nothing. The names of what a tyre does, where that is, and what they threw up.
fn none_far_off(base: usize) -> Vec<(u32, usize, u32)> {
    let its = |(name, at): (u32, usize)| Some((name, at, rd::<u32>(at + FAR).filter(|what| *what != 0)?));
    listed(base, RVA_EFFECTS).into_iter().filter_map(its).filter(|(_, at, _)| wr(at + FAR, 0u32)).collect()
}

/// The number of the first material of this kind.
pub(super) fn one_of(all: &Materials, kind: u32) -> Option<u64> {
    (0..u64::from(all.many.min(4096))).find(|n| all.kind(*n) == Some(kind))
}

/// The number of a material of the first of [`SNOWS`] that there is one of, and its kind.
fn snow_of(all: &Materials) -> Option<(u64, u32)> {
    SNOWS.into_iter().find_map(|kind| Some((one_of(all, kind)?, kind)))
}

/// The rule of an effect wheels have in the snow: how it is made white and how many of its parts are, whether wheels have it
/// on no other ground, and whether it had the look of the ground and has it no more.
struct Rule {
    at: usize,
    name: u32,
    ours: Ours,
    white: usize,
    only: bool,
    was_like_ground: bool,
}

impl Rule {
    /// Has the rule as it is to be in the snow.
    fn make(base: usize, at: usize, name: u32, only: bool) -> Rule {
        let ours = Ours::by(base, at);
        // That is seen only of an effect with a colour of its own. The look of the ground is every such effect's: it stays
        // where wheels have this one on other ground, too.
        let white = ours.prepare(base);
        let flags = at + LIKE_GROUND.0;
        let was_like_ground = only && rd::<u8>(flags).is_some_and(|f| f & LIKE_GROUND.1 != 0 && wr(flags, f & !LIKE_GROUND.1));
        Rule { at, name, ours, white, only, was_like_ground }
    }

    /// As the game has it again, if it still is the same.
    fn back(&self, base: usize) {
        if rd::<u32>(self.at + RULE_NAME) != Some(self.name) {
            return;
        }
        self.ours.back(base);
        let flags = self.at + LIKE_GROUND.0;
        if let Some(f) = rd::<u8>(flags).filter(|f| self.was_like_ground && f & LIKE_GROUND.1 == 0) {
            wr(flags, f | LIKE_GROUND.1);
        }
    }

    /// Makes an effect of it white and has it leave no marks: one that wheels have on other ground, too, only where snow lies.
    /// Whether that is done. Not yet while the game still puts the effect together, as it writes the same bits then.
    fn put_on(&self, effect: usize) -> bool {
        let lies = || rd::<[f32; 3]>(effect + rotor::PLACE).is_some_and(|at| below(at, || false).is_white());
        let (snow, is) = (self.only || lies(), rd::<[f32; 3]>(effect + rotor::TINT));
        match self.ours.tint() {
            Some(tint) if snow && is != Some(tint) => _ = wr(effect + rotor::TINT, tint),
            Some(tint) if !snow && is == Some(tint) => _ = wr(effect + rotor::TINT, rotor::PLAIN),
            _ => (),
        }
        rd::<u8>(effect + rotor::STATE).is_some_and(|s| s > 0) && (!snow || no_marks(effect))
    }
}

/// Has an effect be as strong as goes with how much its wheel is to throw up ([`noted`]), or nearer to that by no more than so much; `is`: how strong it was
/// made last. Once the wheel is out of the snow it ends as it is if wheels have it in the snow `only`; else it goes on there as the game has it, as the smoke of a
/// tyre that spins. How strong it is now; none if the game has given it another strength.
fn faint(effect: usize, wheel: u64, is: f32, most: f32, only: bool) -> Option<f32> {
    let now = rd::<f32>(effect + rotor::STRENGTH).filter(|now| *now == is)?;
    let wants = noted(wheel).map_or(if !only && is_out(wheel) { 1.0 } else { now }, |much| part(LEAST[1], much));
    let to = now + (wants - now).clamp(-most, most);
    if to != now && !wr(effect + rotor::STRENGTH, to) { Some(now) } else { Some(to) }
}

/// What the worker keeps of the effects of wheels in the snow.
#[derive(Default)]
pub(super) struct Thrown {
    next: u64,
    /// Whether the rules are as they are to be in the snow, or cannot be; and when to try again.
    ready: bool,
    over: bool,
    later: u64,
    /// Whether traffic bares the streets, as it was noted last ([`note_streets`]).
    bares: Option<bool>,
    rules: Vec<Rule>,
    /// Effects the game does not have yet, and whether wheels have them on no other ground; and how long to wait before they are looked
    /// for once more (ms): longer each time.
    missing: Vec<(u32, bool)>,
    waits: u64,
    /// What vehicles far off throw up without snow ([`none_far_off`]).
    far: Vec<(u32, usize, u32)>,
    list: Vec<[u64; 4]>,
    /// The effects of wheels in the game's list, by their numbers, and when to look at each again.
    seen: HashMap<u32, u64>,
    /// How strong each is of those that are of ours, none where the game itself has it otherwise; and whether wheels have it in the snow only.
    faint: HashMap<u32, (Option<f32>, bool)>,
    /// When the wheels were logged last, and how many there were by then.
    said: u64,
    were: [u64; 3],
}

impl Thrown {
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
        // (Without tracks none is worn, whatever is chosen for that.)
        let bares = settings::value(settings::TRACKS) != 0 && settings::value(settings::RUTS) > 1;
        if self.ready && self.bares != Some(bares) && let Some(all) = Materials::of(base) {
            note_streets(&all, bares);
            self.bares = Some(bares);
        }
        self.go_on(base, now);
        self.says(now);
    }

    /// Finds the game's snow and the effects wheels have there, and gets these ready. From then on wheels are told of it.
    fn begin(&mut self, base: usize) {
        let Some(all) = Materials::of(base) else { return };
        let found = if rotor::known(base) { snow_of(&all).ok_or("none is snow") } else { Err("the effects are not built as they are known") };
        let (number, kind) = match found {
            Ok(found) => found,
            Err(why) => {
                self.over = true;
                return tracing::warn!("snow: wheels in the snow throw up nothing ({} materials): {why}", all.many);
            }
        };
        // A tyre takes some of the snow along, and has the effects of the kind of ground that says from then on.
        let taken = listed(base, RVA_TAKEN).iter().find(|t| t.0 == SNOW_TAKEN).and_then(|t| rd::<u32>(t.1));
        let kinds: Vec<u32> = SNOWS.into_iter().chain(taken).collect();
        let has = had_on(base, &kinds);
        let rules = rules_of(base, has.keys().copied());
        let mut says = Vec::new();
        for (name, h) in &has {
            let uses: Vec<String> = h.uses.iter().map(|(state, which)| format!("{state}:{:02x}", NAMES[*which])).collect();
            let what = rules.get(name).map_or("not there".to_owned(), |at| {
                let like = rotor::like(base, *at);
                let rule = Rule::make(base, *at, *name, h.only);
                let ground = if rule.was_like_ground { ", no longer like the ground" } else { "" };
                let is = format!("{} parts made white{ground}{}{like}", rule.white, if h.only { "" } else { ", on other ground too" });
                self.rules.push(rule);
                is
            });
            if !rules.contains_key(name) {
                self.missing.push((*name, h.only));
            }
            says.push(format!("{name:08x} for {}: {what}", uses.join(" ")));
        }
        self.ready = true;
        self.far = none_far_off(base);
        SNOW.store(number, Ordering::Release);
        let says = if says.is_empty() { "none".to_owned() } else { says.join("; ") };
        tracing::info!("snow: wheels in the snow are on material {number} of {} (kind {kind}, taken along as {taken:?}); {} of vehicles far off left out; effects: {says}", all.many, self.far.len());
    }

    /// Gets those ready that came since they were looked for last.
    fn find_missing(&mut self, base: usize) {
        let found = rules_of(base, self.missing.iter().map(|m| m.0));
        for (name, only) in std::mem::take(&mut self.missing) {
            let Some(at) = found.get(&name) else {
                self.missing.push((name, only));
                continue;
            };
            let rule = Rule::make(base, *at, name, only);
            tracing::info!("snow: an effect of wheels in the snow came later: {name:08x}, {} parts made white", rule.white);
            self.rules.push(rule);
            // There may be some of it by now that were taken for another one's.
            self.seen.clear();
        }
    }

    /// Looks through the effects of wheels there are now.
    fn go_on(&mut self, base: usize, now: u64) {
        if self.rules.is_empty() {
            return;
        }
        let mut there = HashSet::new();
        for of in rotor::that_go_on(base, &mut self.list).iter().filter(|of| rotor::of_vehicle(of) && of[1] > 0x10000 && of[2] <= LAST_USE) {
            let Some(id) = rotor::number_of(of) else { continue };
            there.insert(id);
            if let Some((is, only)) = self.faint.get_mut(&id).filter(|is| is.0.is_some()) {
                *is = is.zip(effect_by(base, id)).and_then(|(is, effect)| faint(effect, of[1], is, FADES, *only));
            }
            if self.seen.get(&id).is_some_and(|t| now < *t) {
                continue;
            }
            let Some((effect, rule)) = effect_by(base, id).and_then(|e| Some((e, rd::<usize>(e)?))) else { continue };
            match self.rules.iter().find(|r| r.at == rule) {
                Some(r) if r.put_on(effect) => {
                    self.seen.insert(id, now + AGAIN);
                    self.faint.entry(id).or_insert_with(|| (faint(effect, of[1], 1.0, 1.0, r.only), r.only));
                }
                Some(_) => (),
                // With this number it never has another rule.
                None => _ = self.seen.insert(id, u64::MAX),
            }
        }
        self.seen.retain(|id, _| there.contains(id));
        self.faint.retain(|id, _| there.contains(id));
    }

    /// No snow lies: all is as the game has it again.
    pub(super) fn let_go(&mut self, base: usize) {
        if !self.ready && self.later == 0 {
            return;
        }
        SNOW.store(NONE, Ordering::Release);
        for of in rotor::that_go_on(base, &mut self.list).iter().filter(|of| rotor::of_vehicle(of) && of[2] <= LAST_USE) {
            let Some((id, effect)) = rotor::number_of(of).and_then(|id| Some((id, effect_by(base, id)?))) else { continue };
            if self.faint.remove(&id).and_then(|is| is.0).is_some_and(|is| is != 1.0 && rd::<f32>(effect + rotor::STRENGTH) == Some(is)) {
                wr(effect + rotor::STRENGTH, 1.0f32);
            }
            let tint = rd::<usize>(effect).and_then(|at| self.rules.iter().find(|r| r.at == at)?.ours.tint());
            if tint.is_some() && rd::<[f32; 3]>(effect + rotor::TINT) == tint {
                wr(effect + rotor::TINT, rotor::PLAIN);
            }
        }
        self.rules.drain(..).for_each(|r| r.back(base));
        if !self.far.is_empty() {
            let there: HashMap<u32, usize> = listed(base, RVA_EFFECTS).into_iter().collect();
            for (_, at, what) in self.far.drain(..).filter(|(name, at, _)| there.get(name) == Some(at) && rd::<u32>(at + FAR) == Some(0)) {
                wr(at + FAR, what);
            }
        }
        self.seen.clear();
        self.faint.clear();
        self.missing.clear();
        (self.ready, self.later, self.next, self.waits, self.bares) = (false, 0, 0, 0, None);
    }

    /// Logs now and then how many wheels there were, if there were any.
    fn says(&mut self, now: u64) {
        let many = MANY.each_ref().map(|m| m.load(Ordering::Relaxed));
        if many == self.were || self.said != 0 && now < self.said + SAYS {
            return;
        }
        let [snow, bare, inside] = [0, 1, 2].map(|i| many[i] - self.were[i]);
        tracing::info!("snow: wheels, once a frame each: {snow} in the snow, {bare} where the ground is seen, {inside} indoors");
        (self.said, self.were) = (now.max(1), many);
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::sync::Mutex;

    use super::super::mem::WRITES;
    use super::super::rotor::tests::{BASE, BROWN, Game, KNOWN, its, vehicle};
    use super::super::rotor::{PLACE, PLAIN, SHARE, TINT};
    use super::super::shed::NO_MARKS;
    use super::super::skids::{Told, known};
    use super::super::skids::tests::{alone, told, told_loose};
    use super::super::there;
    use super::super::tracks::{MATERIAL_KIND, RVA_MATERIALS};
    use super::*;

    /// What the game's function was called with: the material and where the splashes are kept.
    static CALLED: Mutex<Vec<(u64, usize)>> = Mutex::new(Vec::new());
    unsafe extern "C" fn games(of: usize) {
        // SAFETY: the wheel of the test below.
        CALLED.lock().unwrap().push(unsafe { (*((of + MATERIAL) as *const u64), *((of + SPLASHES) as *const usize)) });
    }

    /// The hook itself, with what the game knows of a wheel: only one that stands on the ground, outdoors and with whole snow
    /// there is on the game's snow, and only while the game's function runs.
    #[test]
    fn a_wheel_in_the_snow_is_on_the_games_snow() {
        let _one = alone();
        ORIG.store(games as *const () as usize, Ordering::Release);
        SNOW.store(46, Ordering::Release);
        #[repr(align(16))]
        struct Bytes([u8; 0x200]);
        let mut wheel = Bytes([0x55; 0x200]);
        let mut goes = |x: f32, indoors: bool, water: f32, on: usize| {
            wheel.0[AT..AT + 12].copy_from_slice([x, 0.0, 5.0].map(f32::to_ne_bytes).as_flattened());
            wheel.0[INSIDE] = u8::from(indoors);
            wheel.0[WATER..WATER + 4].copy_from_slice(&water.to_ne_bytes());
            wheel.0[ON..ON + 8].copy_from_slice(&on.to_ne_bytes());
            wheel.0[MATERIAL..MATERIAL + 8].copy_from_slice(&7u64.to_ne_bytes());
            wheel.0[SPLASHES..SPLASHES + 8].copy_from_slice(&0x1234_5670usize.to_ne_bytes());
            let was = wheel.0;
            // SAFETY: as the game calls it: a wheel that is whole.
            unsafe { my_wheel(wheel.0.as_mut_ptr() as usize) };
            assert!(wheel.0 == was, "all is as it came afterwards");
            std::mem::take(&mut *CALLED.lock().unwrap())
        };
        const OWN: [(u64, usize); 1] = [(7, 0x1234_5670)];
        let mut t = Told::default();
        // No snow lies.
        t.none();
        assert_eq!(goes(20.0, false, 0.0, 0), OWN);
        // Bare to the west of 0, and from there on over 1 m less and less.
        told(&mut t, 1000, [0.0, 0.0], |x, _| (1.0 - x).clamp(0.0, 1.0));
        assert_eq!(goes(20.0, false, 0.0, 0), [(46, 0)]);
        // In the hollow of a wheel, and where the ground is just seen; in a tunnel, in water, on a car.
        assert_eq!([goes(-20.0, false, 0.0, 0), goes(0.6, false, 0.0, 0)].concat(), [OWN; 2].concat());
        assert_eq!([goes(20.0, true, 0.0, 0), goes(20.0, false, 0.1, 0), goes(20.0, false, 0.0, 0x9_0000)].concat(), [OWN; 3].concat());
        // Wherever snow lies while nothing says where it is gone.
        t.all();
        assert_eq!([goes(-20.0, false, 0.0, 0), goes(5000.0, false, 0.0, 0)].concat(), [(46, 0); 2]);
        // Farther off than the picture goes a street is bare, if traffic bares them; other ground is not, nor is a street that is in it.
        told(&mut t, 2000, [0.0, 0.0], |_, _| 0.0);
        let g = Game::new();
        materials(&g, &[14, 14, 14, 14, 14, 14, 14, 3]);
        note_streets(&Materials::of(BASE).unwrap(), true);
        assert_eq!([goes(300.0, false, 0.0, 0), goes(20.0, false, 0.0, 0)], [OWN.to_vec(), vec![(46, 0)]]);
        note_streets(&Materials::of(BASE).unwrap(), false);
        assert_eq!(goes(300.0, false, 0.0, 0), [(46, 0)]);
        materials(&g, &[3, 14, 14, 14, 14, 14, 14, 14]);
        note_streets(&Materials::of(BASE).unwrap(), true);
        assert_eq!(goes(300.0, false, 0.0, 0), [(46, 0)]);
        note_streets(&Materials::of(BASE).unwrap(), false);
        t.all();
        // The game has none: nothing is thrown up in the snow, and all else is as ever.
        SNOW.store(NONE, Ordering::Release);
        assert!(goes(20.0, false, 0.0, 0).is_empty());
        assert_eq!(goes(20.0, true, 0.0, 0), OWN);
        t.none();
        assert_eq!(goes(20.0, false, 0.0, 0), OWN);
    }

    /// How fast the wheel slipped and rolled as the game's function was called.
    static FAST: Mutex<Vec<[f32; 2]>> = Mutex::new(Vec::new());
    unsafe extern "C" fn goes_by(of: usize) {
        // SAFETY: the wheel of the test below.
        FAST.lock().unwrap().push([SLIPS, ROLLS].map(|at| unsafe { *((of + at) as *const f32) }));
    }

    /// On a road, and the less of the snow lies loose, the less the wheel slips and rolls for what it throws up, and only for that; and by what is chosen.
    #[test]
    fn less_flies_on_roads_and_in_slush() {
        let (_one, _settings) = (alone(), settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner()));
        settings::reset();
        let g = Game::new();
        materials(&g, &[14, 3]);
        note_streets(&Materials::of(BASE).unwrap(), true);
        ORIG.store(goes_by as *const () as usize, Ordering::Release);
        SNOW.store(46, Ordering::Release);
        GOES_BY_IT.store(true, Ordering::Release);
        const WHEEL: usize = 0x1234_5670;
        #[repr(align(16))]
        struct Bytes([u8; 0x200]);
        let mut wheel = Bytes([0; 0x200]);
        let mut goes = |x: f32, road: bool| {
            wheel.0[ITSELF..ITSELF + 8].copy_from_slice(&WHEEL.to_ne_bytes());
            wheel.0[MATERIAL..MATERIAL + 8].copy_from_slice(&u64::from(road).to_ne_bytes());
            wheel.0[AT..AT + 12].copy_from_slice([x, 0.0, 5.0].map(f32::to_ne_bytes).as_flattened());
            for (at, v) in [(SLIPS, 8.0f32), (ROLLS, 20.0)] {
                wheel.0[at..at + 4].copy_from_slice(&v.to_ne_bytes());
            }
            let was = wheel.0;
            // SAFETY: as the game calls it: a wheel that is whole.
            unsafe { my_wheel(wheel.0.as_mut_ptr() as usize) };
            assert!(wheel.0 == was, "all is as it came afterwards");
            (FAST.lock().unwrap().pop(), noted(WHEEL as u64))
        };
        let mut t = Told::default();
        // Untouched to the east, all of it slush to the west, bare farther on.
        told_loose(&mut t, 1000, [0.0, 0.0], |x, _| if x < -30.0 { [1.0, 1.0, 0.0] } else { [0.0, (0.5 - x / 10.0).clamp(0.0, 1.0), 0.0] });
        let is = |(fast, much): (Option<[f32; 2]>, Option<f32>), to: f32| {
            let fast = fast.unwrap();
            assert!((much.unwrap() - to).abs() < 0.01 && (fast[0] - 8.0 * part(LEAST[0], to)).abs() < 0.05 && (fast[1] / fast[0] - 2.5).abs() < 1.0e-3, "{fast:?} {much:?} {to}");
        };
        is(goes(20.0, false), 1.0);
        is(goes(20.0, true), ON_ROADS);
        is(goes(0.0, false), 0.5);
        is(goes(0.0, true), ON_ROADS * 0.5);
        // Where the ground is seen, and on a road too far off to be told of, it is as the game has it.
        assert_eq!([goes(-40.0, false), goes(-40.0, true), goes(500.0, true)], [(Some([8.0, 20.0]), None); 3]);
        is(goes(500.0, false), 1.0);
        for (chosen, deep, road) in [(1, 0.25, ON_ROADS * 0.25), (2, 0.5, ON_ROADS * 0.5), (6, 1.0, ON_ROADS * 2.0), (7, 1.0, ON_ROADS * 3.0)] {
            settings::choose(SNOW_FROM_WHEELS, chosen);
            is(goes(20.0, false), deep);
            is(goes(20.0, true), road);
        }
        settings::choose(SNOW_FROM_WHEELS, 0);
        assert_eq!([goes(20.0, false).0, goes(20.0, true).0], [None; 2], "nothing at all");
        settings::reset();
        GOES_BY_IT.store(false, Ordering::Release);
        assert_eq!(goes(20.0, true).0, Some([8.0, 20.0]));
        SNOW.store(NONE, Ordering::Release);
        note_streets(&Materials::of(BASE).unwrap(), false);
        t.none();
    }

    /// The hook goes in only where the program is the known one, whoever has a jump at its start.
    #[test]
    fn it_knows_the_function() {
        assert!(!known(BASE, &CODE), "nothing is there");
        for first in [0x41u8, 0xE9, 0xCC] {
            for (at, from, many, _) in CODE {
                (0..from + many).for_each(|i| there(BASE + at + i, 0x90u8));
            }
            there(BASE + RVA_WHEEL, first);
            assert!(!known(BASE, &CODE), "other code");
        }
        // Without it nothing is looked for either.
        HOOKED.store(false, Ordering::Release);
        let mut t = Thrown::default();
        t.look(BASE, 1000);
        assert!(!t.ready && t.later == 0);
        t.let_go(BASE);
    }

    /// As the game numbers them.
    const LOOSE: u32 = 24;
    const PRESSED: u32 = 25;
    const SLUSH: u32 = 26;

    /// The game's materials, each with its kind.
    pub(in super::super) fn materials(g: &Game, kinds: &[u32]) {
        const SIZE: usize = 0x90;
        let (table, first) = (g.room(), g.room());
        there(BASE + RVA_MATERIALS, table);
        there(table + 0x10, 0xFFFFu64);
        there(table + 0x18, [kinds.len() as u32, SIZE as u32]);
        there(table + 0x20, first);
        kinds.iter().enumerate().for_each(|(i, k)| there(first + i * SIZE + MATERIAL_KIND, *k));
    }

    #[test]
    fn the_games_snow_is_one_of_its_materials() {
        let g = Game::new();
        let of = |kinds: &[u32]| {
            materials(&g, kinds);
            snow_of(&Materials::of(BASE).unwrap())
        };
        assert_eq!(of(&[2, 14, SLUSH, 5, LOOSE, PRESSED, PRESSED]), Some((5, PRESSED)));
        assert_eq!([of(&[2, 14, SLUSH, 5, LOOSE]), of(&[2, 14, SLUSH, 5])], [Some((4, LOOSE)), Some((2, SLUSH))]);
        assert_eq!([of(&[2, 14]), of(&[])], [None; 2]);
        // A wheel's own number has more in it than the place.
        materials(&g, &[2, PRESSED]);
        let all = Materials::of(BASE).unwrap();
        assert_eq!([0x0004_0000_0000_0001, 2].map(|n| all.kind(n)), [Some(PRESSED), None]);
    }

    pub(in super::super) fn list(g: &Game, at: usize, of: &[(u32, usize)]) {
        let to = g.room();
        there(BASE + at, to);
        there(BASE + at + 8, of.len() as u16);
        of.iter().enumerate().for_each(|(i, (name, at))| there(to + i * 16, [u64::from(*name), *at as u64]));
    }

    /// The game's lists for one kind of tyre: in which state it has which effects on which kind of ground.
    fn lists(g: &Game, of: &[(usize, u32, [u32; NAMES.len()])]) {
        let tyre = g.room();
        let (mut rows, mut effects) = (Vec::new(), Vec::new());
        for state in 0..STATES {
            let (at, its) = (g.room(), of.iter().enumerate().filter(|(_, o)| o.0 == state));
            for (i, (n, (_, kind, names))) in its.clone().enumerate() {
                let (n, [row, effect]) = (n as u32, [(); 2].map(|_| g.room()));
                there(at + i * 8, [*kind, 0x100 + n]);
                there(row, [0x900u32, 0x200 + n, 0]);
                rows.push((0x100 + n, row));
                NAMES.iter().zip(names).for_each(|(at, name)| there(effect + at, *name));
                effects.push((0x200 + n, effect));
            }
            there(tyre + state * STATE + 8, at);
            there(tyre + state * STATE + 0x10, its.count() as u16);
        }
        list(g, RVA_TYRES, &[(0x77, tyre)]);
        list(g, RVA_ROWS, &rows);
        list(g, RVA_EFFECTS, &effects);
    }

    /// The effects the game has, in two packs of it.
    pub(in super::super) fn packs(g: &Game, of: &[(u32, usize)]) {
        there(BASE + RVA_PACKS, [[0b101u64, 0, 1, 0], [0b100, 0, 0, 0]]);
        for (pack, of) in [(0, &of[..of.len() / 2]), (128, &of[of.len() / 2..]), (2, &[(0, 0)][..])] {
            let [at, list, names, rules] = [(); 4].map(|_| g.room());
            there(BASE + RVA_PACK + pack * 8, at);
            there(at + PACKED, list);
            there(list + PACKED_NAMES, names);
            there(list + PACKED_MANY, of.len() as u16);
            there(list + PACKED_RULES, rules);
            of.iter().enumerate().for_each(|(i, (name, rule))| (there(names + i * 4, *name), there(rules + i * 8, *rule)).0);
        }
    }

    const SLIPS_ON_SNOW: u32 = 0x26DA_B374;
    const SINKS: u32 = 0xDE3F_4FC5;
    const DUST: u32 = 0x55;
    const SAND: u32 = 0x66;

    #[test]
    fn the_lists_say_what_wheels_have_in_the_snow() {
        let g = Game::new();
        assert!(had_on(BASE, &SNOWS).is_empty() && rules_of(BASE, [SLIPS_ON_SNOW].into_iter()).is_empty(), "nothing is there");
        lists(&g, &[
            (0, 14, [SAND, 0, DUST, 0, 0, 0, 0, 0]),
            (2, PRESSED, [SLIPS_ON_SNOW, 0, SINKS, 0, 0, 0, 0, 0]),
            (3, LOOSE, [SLIPS_ON_SNOW, 0, 0, DUST, 0, 0, 0, 0]),
            // In water it has something else.
            (4, PRESSED, [0x99, 0, 0, 0, 0, 0, 0, 0]),
        ]);
        let has = had_on(BASE, &SNOWS);
        assert_eq!(has.keys().copied().collect::<Vec<_>>(), [DUST, SLIPS_ON_SNOW, SINKS]);
        assert_eq!(has[&SLIPS_ON_SNOW], Has { only: true, uses: [(2, 0), (3, 0)].into() });
        assert_eq!(has[&DUST], Has { only: false, uses: [(3, 3)].into() });
        assert_eq!(had_on(BASE, &[14]).keys().copied().collect::<Vec<_>>(), [DUST, SAND]);
        // The rules are found in any pack that can be used, if they are what the names say.
        let rules = [SLIPS_ON_SNOW, SINKS, DUST].map(|n| (n, g.rule(n, [1.0; 4], &[]).0));
        packs(&g, &[rules[0], rules[1], rules[2], (SAND, rules[0].1)]);
        assert_eq!(rules_of(BASE, [SINKS, DUST, SAND, 0x99].into_iter()), [rules[1], rules[2]].into());
    }

    /// What wheels throw up in the snow is white, leaves no marks and does not look like the ground below, from the first of it on;
    /// what they have on other ground, too, only where snow lies. Once the snow is gone all is as it was.
    #[test]
    fn what_they_throw_up_is_white() {
        let _one = alone();
        (WRITES.set(true), KNOWN.set(true));
        HOOKED.store(true, Ordering::Release);
        let g = Game::new();
        materials(&g, &[14, PRESSED]);
        // What they have on loose snow as well is still of snow alone.
        let wet = [(2, PRESSED, [SLIPS_ON_SNOW, 0, DUST, 0, 0, 0, 0, 0]), (2, LOOSE, [SLIPS_ON_SNOW, 0, 0, 0, 0, 0, 0, 0])];
        lists(&g, &[(0, 14, [SAND, 0, DUST, 0, 0, 0, 0, 0]), wet[0], wet[1]]);
        list(&g, RVA_TAKEN, &[]);
        let names = [SLIPS_ON_SNOW, DUST, SAND];
        let all = names.map(|n| g.rule(n, [1.0; 4], &[its(BROWN, 2.0), its([0.91, 0.98, 1.0], 0.06)]));
        packs(&g, &[0, 1, 2].map(|i| (names[i], all[i].0)));
        all.iter().for_each(|r| there(r.0 + LIKE_GROUND.0, 0x13u8));
        // Far off there is something else, but not on each kind of ground.
        let rows: Vec<usize> = listed(BASE, RVA_EFFECTS).into_iter().map(|e| e.1).collect();
        rows.iter().zip([0x1234u32, 0, 0x5678]).for_each(|(at, what)| there(at + FAR, [what, 0x42C8_0000]));
        let far = || rows.iter().map(|at| rd::<[u32; 2]>(at + FAR).unwrap()[0]).collect::<Vec<_>>();
        let flags = || all.each_ref().map(|r| rd::<u8>(r.0 + LIKE_GROUND.0).unwrap());
        let shares = || all.each_ref().map(|r| rd::<f32>(r.1[0] + SHARE).unwrap() > 0.5);
        let (mut told_, mut t) = (Told::default(), Thrown::default());
        // Bare to the west of 0.
        told(&mut told_, 1000, [0.0, 0.0], |x, _| f32::from(x < 0.0));
        t.look(BASE, 1000);
        assert_eq!((SNOW.load(Ordering::Acquire), flags(), shares(), far()), (1, [0x11, 0x13, 0x13], [true, true, false], vec![0; 3]));
        // Of two wheels, the one in the snow and the other on bare ground; of a script; and of something else of the vehicle.
        let at = [[10.0, 0.0, 3.0], [-10.0, 0.0, 3.0]];
        let new = |of: [u64; 3], which: usize, state: u8, at: [f32; 3]| {
            let effect = g.effect(of, all[which].0, state, at).1;
            there(effect + NO_MARKS.0, 0x80u8);
            effect
        };
        let [slips, dust, bare] = [new([vehicle(9), 0x60_0000, 0], 0, 0, at[0]), new([vehicle(9), 0x60_0000, 1], 1, 1, at[0]), new([vehicle(9), 0x61_0000, 1], 1, 1, at[1])];
        let others = [new([vehicle(9), 0x61_0000, 0], 2, 1, at[1]), new([3, 0x1000_0000, 5], 0, 1, at[0]), new([vehicle(9), 0, 0xC7], 0, 1, at[0])];
        let is = |e: usize| (rd::<[f32; 3]>(e + TINT).unwrap() != PLAIN, rd::<u8>(e + NO_MARKS.0).unwrap());
        t.look(BASE, 1020);
        assert_eq!([slips, dust, bare].map(is), [(true, 0x80), (true, 0xC0), (false, 0x80)], "the game still puts the first together");
        there(slips + rotor::STATE, 1u8);
        t.look(BASE, 1040);
        assert_eq!((is(slips), others.map(is)), ((true, 0xC0), [(false, 0x80); 3]));
        let tint = rd::<[f32; 3]>(slips + TINT).unwrap();
        assert!((0..3).all(|i| (0.85..0.95).contains(&(BROWN[i] * tint[i]))), "{tint:?}");
        // The wheel goes on to bare ground.
        there(dust + PLACE, at[1]);
        t.look(BASE, 1040 + AGAIN);
        assert_eq!([slips, dust].map(is), [(true, 0xC0), (false, 0xC0)]);
        // No snow lies any more.
        t.let_go(BASE);
        assert_eq!((SNOW.load(Ordering::Acquire), flags(), shares(), is(slips).0, far()), (NONE, [0x13; 3], [false; 3], false, vec![0x1234, 0, 0x5678]));
        // Snow again: all anew.
        t.look(BASE, 9000);
        assert_eq!((SNOW.load(Ordering::Acquire), flags(), is(slips)), (1, [0x11, 0x13, 0x13], (true, 0xC0)));
        t.let_go(BASE);
        (WRITES.set(false), KNOWN.set(false));
        told_.none();
        HOOKED.store(false, Ordering::Release);
    }

    /// What flies is as faint as its wheel is to throw up little, from its first look on, and goes over from the one to the other bit by bit; what the game
    /// itself has fainter is left alone.
    #[test]
    fn it_is_fainter_where_less_is_to_fly() {
        let _one = alone();
        (WRITES.set(true), KNOWN.set(true));
        HOOKED.store(true, Ordering::Release);
        let g = Game::new();
        materials(&g, &[14, PRESSED]);
        // The second one wheels have on another kind of ground, too.
        lists(&g, &[(2, PRESSED, [SLIPS_ON_SNOW, 0, 0, 0, SAND, 0, 0, 0]), (2, 3, [0, 0, 0, 0, SAND, 0, 0, 0])]);
        list(&g, RVA_TAKEN, &[]);
        let [rule, both] = [SLIPS_ON_SNOW, SAND].map(|name| g.rule(name, [1.0; 4], &[its(BROWN, 2.0)]));
        packs(&g, &[(SLIPS_ON_SNOW, rule.0), (SAND, both.0)]);
        let (mut told_, mut t) = (Told::default(), Thrown::default());
        told(&mut told_, 1000, [0.0, 0.0], |_, _| 0.0);
        t.look(BASE, 1000);
        assert_eq!(t.rules.iter().map(|r| (r.name, r.only)).collect::<BTreeMap<_, _>>(), BTreeMap::from([(SLIPS_ON_SNOW, true), (SAND, false)]));
        let wheel = |i: usize| 0x60_0000 + i * 0x12A0;
        for (i, much) in [Some(1.0), Some(0.0), None, Some(0.4)].into_iter().enumerate() {
            note(wheel(i), much);
        }
        let all: [usize; 4] = std::array::from_fn(|i| {
            let effect = g.effect([vehicle(9), wheel(i) as u64, 0], rule.0, 1, [i as f32, 0.0, 3.0]).1;
            there(effect + rotor::STRENGTH, if i == 3 { 0.5f32 } else { 1.0 });
            there(effect + NO_MARKS.0, 0x80u8);
            effect
        });
        let near = |to: [f32; 4]| all.map(|e| rd::<f32>(e + rotor::STRENGTH).unwrap()).iter().zip(to).all(|(a, b)| (a - b).abs() < 1.0e-3);
        t.look(BASE, 1020);
        assert!(near([1.0, LEAST[1], 1.0, 0.5]));
        // It drives on to where nobody drove, and another one off the road.
        note(wheel(1), Some(1.0));
        note(wheel(2), Some(0.0));
        let mut had = LEAST[1];
        for i in 0..20 {
            t.look(BASE, 1040 + i * LOOKS);
            let now = rd::<f32>(all[1] + rotor::STRENGTH).unwrap();
            assert!((0.0..FADES + 0.001).contains(&(now - had)));
            had = now;
        }
        assert!(near([1.0, 1.0, LEAST[1], 0.5]));
        // Out of the snow what still flies ends as faint as it is; but what the wheel has there, too, goes on as strong as ever, bit by bit.
        let smoke = g.effect([vehicle(9), wheel(2) as u64, 4], both.0, 1, [2.0, 0.0, 3.0]).1;
        there(smoke + rotor::STRENGTH, 1.0f32);
        there(smoke + NO_MARKS.0, 0x80u8);
        let strong = || rd::<f32>(smoke + rotor::STRENGTH).unwrap();
        t.look(BASE, 1040 + 20 * LOOKS);
        assert!((strong() - LEAST[1]).abs() < 1.0e-3);
        note(wheel(2), None);
        t.look(BASE, 1040 + 21 * LOOKS);
        assert!(near([1.0, 1.0, LEAST[1], 0.5]) && (strong() - LEAST[1] - FADES).abs() < 1.0e-3);
        (22..40).for_each(|i| t.look(BASE, 1040 + i * LOOKS));
        assert!(near([1.0, 1.0, LEAST[1], 0.5]) && strong() == 1.0);
        // With another wheel in its place nothing is known of it.
        note(wheel(2), Some(0.0));
        (40..60).for_each(|i| t.look(BASE, 1040 + i * LOOKS));
        MUCH[place_of(wheel(2))].store(0x99 << 8, Ordering::Relaxed);
        (60..80).for_each(|i| t.look(BASE, 1040 + i * LOOKS));
        assert!((strong() - LEAST[1]).abs() < 1.0e-3);
        MUCH[place_of(wheel(2))].store(0, Ordering::Relaxed);
        t.let_go(BASE);
        assert!(near([1.0, 1.0, 1.0, 0.5]));
        (0..4).for_each(|i| note(wheel(i), None));
        assert!((0..4).all(|i| noted(wheel(i) as u64).is_none()));
        (WRITES.set(false), KNOWN.set(false));
        told_.none();
        HOOKED.store(false, Ordering::Release);
    }

    /// Far off a street counts as bare only while the pictures have it so: not without tracks, nor where its snow is pressed at the most.
    #[test]
    fn streets_far_off_are_bare_as_they_are_drawn() {
        use crate::settings::{RUTS, TRACKS, choose, reset};
        let (_one, _settings) = (alone(), crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner()));
        reset();
        KNOWN.set(true);
        HOOKED.store(true, Ordering::Release);
        let g = Game::new();
        materials(&g, &[14, PRESSED, 3]);
        lists(&g, &[]);
        list(&g, RVA_TAKEN, &[]);
        packs(&g, &[]);
        let (mut t, mut now) = (Thrown::default(), 1000);
        let mut is = |tracks: u8, ruts: u8| {
            choose(TRACKS, tracks);
            choose(RUTS, ruts);
            now += LOOKS;
            t.look(BASE, now);
            assert!(is_street(2) && !is_street(0));
            BARES.load(Ordering::Relaxed)
        };
        assert_eq!([(2, 2), (0, 2), (2, 1), (4, 2), (2, 0)].map(|(tracks, ruts)| is(tracks, ruts)), [true, false, false, true, false]);
        t.let_go(BASE);
        reset();
        KNOWN.set(false);
        HOOKED.store(false, Ordering::Release);
    }

    /// An effect the game loads later is white from then on, too: it is looked for less and less often till then.
    #[test]
    fn an_effect_that_comes_later_is_white() {
        let _one = alone();
        (WRITES.set(true), KNOWN.set(true));
        HOOKED.store(true, Ordering::Release);
        let g = Game::new();
        materials(&g, &[14, PRESSED]);
        lists(&g, &[(0, PRESSED, [SLIPS_ON_SNOW, 0, DUST, 0, 0, 0, 0, 0])]);
        list(&g, RVA_TAKEN, &[]);
        let [slips, dust] = [SLIPS_ON_SNOW, DUST].map(|n| g.rule(n, [1.0; 4], &[its(BROWN, 2.0)]));
        let share = |r: &(usize, Vec<usize>)| rd::<f32>(r.1[0] + SHARE).unwrap() > 0.5;
        packs(&g, &[(SLIPS_ON_SNOW, slips.0), (SAND, slips.0)]);
        let mut t = Thrown::default();
        t.look(BASE, 1000);
        assert_eq!((t.missing.as_slice(), share(&slips), share(&dust)), (&[(DUST, true)][..], true, false));
        // Not before it is looked for again.
        let mut looks = Vec::new();
        for now in (1020..400_000).step_by(20) {
            let was = t.later;
            t.look(BASE, now);
            looks.extend((t.later != was).then_some(now));
        }
        assert!(looks.len() < 12 && looks.windows(2).all(|w| w[1] - w[0] >= LATER) && t.missing.len() == 1, "{looks:?}");
        packs(&g, &[(SLIPS_ON_SNOW, slips.0), (DUST, dust.0)]);
        t.look(BASE, 400_000 + LATEST);
        assert!(t.missing.is_empty() && share(&dust));
        t.let_go(BASE);
        assert!(!share(&slips) && !share(&dust));
        (WRITES.set(false), KNOWN.set(false));
        HOOKED.store(false, Ordering::Release);
    }

    /// Without a material of snow, or with other code than the one known, wheels throw up nothing in the snow, and no rule is
    /// changed.
    #[test]
    fn without_the_games_snow_nothing_is_changed() {
        let _one = alone();
        HOOKED.store(true, Ordering::Release);
        let g = Game::new();
        for (known, kinds, over) in [(true, None, false), (true, Some(&[14, 2][..]), true), (false, Some(&[14, PRESSED][..]), true)] {
            KNOWN.set(known);
            kinds.into_iter().for_each(|k| materials(&g, k));
            let mut t = Thrown::default();
            (0..3).for_each(|i| t.look(BASE, 1000 + i * LATER));
            assert!(SNOW.load(Ordering::Acquire) == NONE && !t.ready && t.over == over && t.rules.is_empty());
            t.let_go(BASE);
        }
        KNOWN.set(false);
        HOOKED.store(false, Ordering::Release);
    }
}
