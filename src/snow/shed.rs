//! Snow seen to come off a car: the powder the wind of the drive tears off its roof and boot
//! ([`super::tracks`] says which cars lose some, and how fast), and what falls off all at once as it hits
//! something or turns over ([`falls_off`]).
//!
//! The powder is one of the game's own effects. The maker's games before this one have some for just that, and
//! for snow the wind takes off a roof or a tree, and this one still calls its effects as they did. So those that may
//! do are asked for by their names, each once and far under the ground, and the best the game has is taken
//! ([`EFFECTS`]). Dust does as well: it is made white as that below a helicopter is ([`super::rotor`]). Where the
//! game has none of them the powder is of its smallest flakes ([`super::powder`]). Of flakes are the lumps in what falls
//! off all at once, too.
//!
//! An effect is started at a place with the game's script natives, through ViceHook and from its script only,
//! moved along with the car each frame, and stopped when the car has no snow left, stands, is gone or far, the
//! option is off, or the game loads or plays a cutscene. The game answers 0 for an effect it does
//! not have, and leaves one alone that is no more: neither is a crash.
//!
//! One of them is dust that lies in puffs where its source is. So it is not used as it is: many small sources move
//! about along the edges the wind tears the snow off ([`band`]), and what comes of them lives shorter ([`rotor::flows`]).
//! That is what is used where the game has it.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use super::{BASE, OURS, powder, rd, rd_all, rotor, ticks, wr};
use crate::sky::joaat;
use crate::vh::Api;

/// How much of it there is by the menu (%; the first is off), and which of them is what all numbers are for.
const THICK: [u16; 7] = [0, 2, 3, 5, 10, 15, 20];
const USUAL: f32 = 15.0;

/// One of the game's effects: its name, how large it is at a car, how thick it is with the menu's usual, and
/// whether it is of dust.
struct Effect {
    name: &'static str,
    size: f32,
    thick: f32,
}

const fn snow(name: &'static str, size: f32, thick: f32) -> Effect {
    Effect { name, size, thick }
}

const fn dust(name: &'static str, size: f32, thick: f32) -> Effect {
    Effect { name, size, thick }
}

/// Those that may do for the powder, the best first: snow off a car, off a roof, below a door and along the ground,
/// what wheels and feet throw up of it; the powder of a fire extinguisher; and dust, at last what a helicopter whirls
/// up ([`WHIRLED`]).
const EFFECTS: [Effect; 28] = [
    snow("veh_roof_snow", 1.0, 0.75),
    snow("ent_amb_snow_roof_drifts", 0.4, 0.75),
    snow("ent_amb_door_snow_drifts", 1.0, 0.75),
    snow("ent_anim_door_snow_drifts", 1.0, 0.75),
    snow("ent_anim_snow_drifts", 0.5, 0.75),
    snow("ent_amb_wind_snow_drifts", 0.25, 0.75),
    snow("ent_amb_snow_mountain_drifts_close", 0.2, 0.75),
    snow("ent_amb_wind_snow_ground", 0.2, 0.75),
    snow("wheel_spray_snow", 0.7, 0.7),
    snow("wheel_fric_snow", 0.7, 0.7),
    snow("wheel_disp_snow", 0.7, 0.7),
    snow("wheel_fric_snow_loose", 0.7, 0.7),
    snow("wheel_spin_snow", 0.7, 0.7),
    snow("mtl_disturb_snow_loose", 0.5, 0.7),
    snow("ped_grd_disturb_snow_loose", 0.6, 0.7),
    snow("ped_grd_disturb_snow", 0.6, 0.7),
    snow("scrape_snow", 0.8, 0.7),
    snow("veh_train_grd_disturb_dust_snow", 0.2, 0.6),
    snow("weap_extinguisher", 0.3, 0.4),
    dust("wheel_fric_hard_dusty", 0.5, 0.6),
    dust("wheel_disp_lod_dust_light", 0.3, 0.6),
    dust("mtl_disturb_dust", 0.3, 0.6),
    dust("proj_disturb_dust", 0.3, 0.6),
    dust("wheel_fric_sand", 0.5, 0.6),
    dust("wheel_fric_sand_dry", 0.5, 0.6),
    dust(WHIRLED[0], 0.06, 0.6),
    dust(WHIRLED[1], 0.06, 0.6),
    dust(WHIRLED[2], 0.06, 0.6),
];
/// Their names are not known, but where the game has them ([`rotor::whirled`]).
const WHIRLED: [&str; 3] = ["a helicopter's, of any ground", "a helicopter's, of sand", "a helicopter's, of earth"];
/// And for the cloud of what falls off all at once. These end by themselves.
const AT_ONCE: [Effect; 7] = [
    snow("ent_col_falling_snow", 1.0, 0.75),
    snow("ent_dst_snow", 1.0, 0.75),
    snow("ent_dst_snow_tombs", 1.0, 0.75),
    snow("ped_snow_splash", 1.5, 0.75),
    snow("exp_grd_snowball", 1.5, 0.75),
    snow("exp_mtl_snow", 0.7, 0.75),
    snow("bang_snow", 2.0, 0.75),
];

/// One of them the game has: which it is, its name, and where its rule is (0: not known).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Found {
    of: usize,
    name: u32,
    rule: usize,
    /// Many small sources of it along a car's edges ([`band`]), not one or two as the game has it.
    band: bool,
}
/// The one that is used so.
const BAND: &str = "mtl_disturb_dust";

/// What drives an effect (joaat of the name), and what that is from the least snow lost to the most. One that does
/// not know of a name leaves it.
const DRIVEN: [(u64, f32, f32); 10] = [
    (0x0F38_05B5, 0.5, 0.5),
    (0xD27A_C355, 0.3, 0.3),
    (0x96BE_ECA0, 0.6, 1.0),
    (0x89A8_58E5, 0.3, 1.0),
    (0xBCA9_72D6, 0.3, 1.0),
    (0xF997_622B, 0.3, 1.0),
    (0xE3FD_54C5, 0.2, 0.8),
    (0x6CE0_A51A, 0.2, 0.8),
    (0xFF1C_4627, 0.5, 1.0), // "strength"
    (0x3536_9828, 0.5, 1.0), // "wind"
];
/// How thick it is changes all that is in the air at once, so it goes no faster than this (of all
/// of it in a second): else it flickers with each small change of the car's speed.
const EASES: f32 = 0.6;

/// The cars with powder at most, those from whose boot some comes, too, and how near (m).
pub(super) const MOST_CARS: usize = 6;
const WITH_BOOT: usize = 2;
pub(super) const REACH: f32 = 60.0;
/// What the worker said is good for this long (ms).
const FRESH: u64 = 700;
/// Weaker than this none is started; one that runs ends at half of it.
pub(super) const LEAST: f32 = 0.12;
/// Nor while less than this part of all the snow there can be lies on cars that stand.
const SOME: f32 = 0.06;
/// As its snow goes the sources of a car's band end one after the other, each over so much of that.
const ENDS_OVER: f32 = 0.35;
/// How strong it is where the wind only just takes some: weaker than this nobody sees it.
const WEAKEST: f32 = 0.45;
/// An effect that could not be started this often is not tried again.
const TRIES: u32 = 4;
/// Nor one that so many times was no more, though nobody stopped it.
const ENDS: u32 = 20;
const AGAIN: u64 = 1000;

/// A car that loses snow: its box, its speed (m/s, east and north), and how fast the snow goes
/// (0 to 1, the most there is).
#[derive(Clone, Copy, Debug)]
pub(super) struct Losing {
    pub entity: usize,
    pub id: u32,
    pub sides: [[f32; 4]; 2],
    pub speed: [f32; 2],
    pub loses: f32,
    /// How much of its top is still seen white (0 to 1).
    pub left: f32,
}

/// Snow that falls off a vehicle all at once, as it hits something, turns over or brakes hard.
#[derive(Clone, Copy, Debug)]
pub(super) struct Falling {
    pub entity: usize,
    pub id: u32,
    pub sides: [[f32; 4]; 2],
    /// How much falls, of all the snow it can have (0 to 1).
    pub much: f32,
}

/// The worker's last word, and when it was said.
static TOLD: Mutex<(u64, Vec<Losing>)> = Mutex::new((0, Vec::new()));
/// What fell off all at once, and when. That is over after this long (ms).
static FELL: Mutex<Vec<(u64, Falling)>> = Mutex::new(Vec::new());
const JUST: u64 = 400;
/// How much snow lies on cars that stand (0 to 1).
static LIES: AtomicU32 = AtomicU32::new(0);

// ------------------------------------------------------------------ the worker's side

pub(super) fn lies(much: f32) {
    LIES.store(much.to_bits(), Ordering::Relaxed);
}

/// The cars that lose snow now, the nearest first.
pub(super) fn tell(cars: Vec<Losing>, now: u64) {
    *TOLD.lock().unwrap_or_else(|e| e.into_inner()) = (now, cars);
}

/// So much snow falls off a vehicle now, all at once ([`ticks`]). The coats tell of it bit by bit, as it comes off.
pub(super) fn falls_off(of: Falling, now: u64) {
    let mut all = FELL.lock().unwrap_or_else(|e| e.into_inner());
    all.retain(|f| now.saturating_sub(f.0) < JUST);
    if all.len() < MOST_CARS && of.much > 0.0 {
        all.push((now, of));
    }
}

/// How much of it there is to be, by the menu's choice (of the usual, 0: none).
pub(super) fn much() -> f32 {
    let menu = usize::from(crate::settings::value(crate::settings::POWDER));
    f32::from(THICK[menu.min(THICK.len() - 1)]) / USUAL
}

/// The cars that lose snow, as last said, if that is not old; and how strong it is off each. None while the
/// worker just writes.
pub(super) fn losing(now: u64) -> Option<Vec<(Losing, f32)>> {
    let lies = f32::from_bits(LIES.load(Ordering::Relaxed)).clamp(0.0, 1.0);
    let told = TOLD.try_lock().ok()?;
    let fresh = now.saturating_sub(told.0) < FRESH && lies >= SOME;
    Some(told.1.iter().filter(|_| fresh).map(|l| Losing { left: l.left * lies, ..*l }).map(|l| (l, strength(l.loses, l.left))).collect())
}

// ------------------------------------------------------------------ the script's side

const USE_ASSET: u64 = 0x3DCB_22ED_5EF2_4F80; // (asset)
const START_AT: u64 = 0x98DF_1D7A_C33C_D18C; // (name, place, turn, scale, 3 flips, 0, 0)
const ONCE_AT: u64 = 0xAEF2_62DA_D70A_4BA1; // the same for one that ends by itself: no handle
const SET_PLACE: u64 = 0x36B0_17C4_2C5B_56A0; // (handle, place, turn)
const SET_EVOLUTION: u64 = 0x4F05_327F_C98B_0C76; // (handle, name, 0 to 1)
const SET_SCALE: u64 = 0x672F_6C48_E561_E3F2; // (handle, scale)
const SET_ALPHA: u64 = 0xDCB0_8FAB_7787_9189; // (handle, 0 to 1)
const SET_COLOUR: u64 = 0x9E39_EF33_DC67_8603; // (handle, red, green, blue)
const STOP: u64 = 0xF774_ECC4_DD68_F0C5; // (handle)
const EXISTS: u64 = 0x9E17_70D5_622A_500A; // (handle)
const REMOVE_NEAR: u64 = 0x359D_C497_784A_6FA1; // (place, how far): all there, at once
const THIS_THREAD: u64 = 0x9410_969F_AAAD_A3CB;
const CUTSCENE: u64 = 0x5729_0336_25ED_A6F2;
const LOADING: u64 = 0x6F9A_64F3_8E2B_40A7;
const FADED_OUT: u64 = 0x20D0_07B8_0AB8_D37F;
const NEEDED: [u64; 14] =
    [USE_ASSET, START_AT, SET_PLACE, SET_EVOLUTION, SET_SCALE, SET_ALPHA, SET_COLOUR, STOP, EXISTS, REMOVE_NEAR, THIS_THREAD, CUTSCENE, LOADING, FADED_OUT];
/// joaat of "core": the asset that is always loaded. The start wants one to be named.
const CORE: u64 = 0xC27B_FEA1;
/// How a native is called: 8 bytes a value, a place or turn is two of them.
trait Natives {
    fn ask(&self, id: u64, cells: &[u64]) -> u64;
    fn has(&self, id: u64) -> bool;
}

impl Natives for Api {
    fn ask(&self, id: u64, cells: &[u64]) -> u64 {
        self.native(id, cells)
    }
    fn has(&self, id: u64) -> bool {
        self.has_native(id)
    }
}

fn f(v: f32) -> u64 {
    u64::from(v.to_bits())
}

/// The fourth float must be 0: the game takes squares of the map from it.
fn vec3(v: [f32; 3]) -> [u64; 2] {
    [f(v[0]) | f(v[1]) << 32, f(v[2])]
}

/// Where a cloud is, the way it goes (radians), its size, and how strong it is to be.
#[derive(Clone, Copy, Debug)]
struct Cloud {
    entity: usize,
    id: u32,
    spot: usize,
    at: [f32; 3],
    turn: f32,
    scale: f32,
    strong: f32,
    /// How thick it is of what the effect is: a gust.
    gust: f32,
}

struct Runs {
    entity: usize,
    id: u32,
    spot: usize,
    /// Which effect it is.
    of: Found,
    handle: u64,
    /// How strong it is now, and what it was told last (that, thickness, size).
    strong: f32,
    told: [f32; 3],
    /// When it was last looked whether it is still there, and whether that was in this frame.
    seen: u64,
    new: bool,
    /// The game's script it was started in, and where it is.
    owner: u32,
    at: [f32; 3],
}

/// The game stops an effect only for the script it was started in, and ours runs in one of the
/// game's, not always the same (VISE takes the first of a frame that can own something). One
/// that is to stop while ours is in another is sent far under the ground instead, where nobody
/// sees it, and stopped when ours is in its script again, or removed there after a while.
struct Away {
    handle: u64,
    owner: u32,
    at: [f32; 3],
    since: u64,
    /// It is no more, but the game still has it in its list, which has 128 places for all
    /// scripts: only its own script takes it off that, by a stop or as it ends.
    removed: bool,
}

/// How far under the ground (m), how long it is waited for its script (ms), and so many are to
/// be there at most before a new one is started.
const DEEP: f32 = 300.0;
const WAITS: u64 = 5_000;
const AWAY: usize = 24;
/// So many there are at most, those sent away with them.
const TOGETHER: usize = 40;
/// Whether each is still there is looked so often (ms).
const LOOKS: u64 = 500;

/// The game's list of effects started by scripts: how many places it has, and the list (each place
/// 0x20 long, at +0x18 what stands there). Its effects: the number each place in the pool is at,
/// and the pool.
pub(super) const RVA_STARTED: [usize; 2] = [0x7BB_CC58, 0x7BB_CC60];
pub(super) const RVA_NUMBERS: usize = 0xA92_EA20;
pub(super) const RVA_POOL: usize = 0xA92_EA38;
pub(super) const EFFECT_SIZE: usize = 0x10A0;
const PLACES: usize = 512;
/// What a script's own have as their second word.
const BY_SCRIPT: u64 = 0x1000_0000;
/// The name of an effect, in its rule. In the effect: with this bit its drops leave no marks where
/// they hit. Effects its drops start get the bit from it.
pub(super) const RULE_NAME: usize = 0x230;
pub(super) const NO_MARKS: (usize, u8) = (0x3BD, 0x40);
/// In the rule: 1 if all near such an effect is in its water (the byte after it says how), and is
/// wet from then on: the car it comes off, people beside the road.
const SOAKS: usize = 0x211;

fn ptr(at: usize) -> Option<usize> {
    rd::<usize>(at).filter(|&p| p > 0x10000)
}

/// The effect with this number, if that still is the one: its place in the pool, and how often another was there.
pub(super) fn effect_by(base: usize, id: u32) -> Option<usize> {
    let (place, number) = (id as usize & 0xFFFF, (id >> 16) as u16);
    if place >= PLACES || number == 0 || rd::<u16>(ptr(base + RVA_NUMBERS)? + place * 2)? != number {
        return None;
    }
    Some(ptr(base + RVA_POOL)? + place * EFFECT_SIZE)
}

/// The effect a handle stands for, if it is ours of that name.
fn effect_of(base: usize, handle: i32, name: u32) -> Option<usize> {
    let many = rd::<u32>(base + RVA_STARTED[0]).filter(|&n| n <= 4096)? as usize;
    // All places in one read: the game waits for the script meanwhile.
    let mut list = vec![[0u64; 4]; many];
    if !rd_all(ptr(base + RVA_STARTED[1])?, &mut list) {
        return None;
    }
    let id = list.iter().map(|place| place[3] as usize).filter(|&there| there > 0x10000).find_map(|there| {
        let [_, by, is, id] = rd::<[u64; 4]>(there)?;
        (by == BY_SCRIPT && is == i64::from(handle) as u64).then_some(id as u32)
    })?;
    let effect = effect_by(base, id)?;
    (rd::<u32>(ptr(effect)? + RULE_NAME)? == name).then_some(effect)
}

/// Snow in the air is to leave no wet marks.
/// From the script, right after the start and each time it is looked whether it is still there.
pub(super) fn no_marks(effect: usize) -> bool {
    let at = effect + NO_MARKS.0;
    let Some(was) = rd::<u8>(at) else { return false };
    was & NO_MARKS.1 != 0 || wr::<u8>(at, was | NO_MARKS.1)
}

/// Nor is anything wet from it, as long as ours run: the rule is that of all of them. Which it is, and its
/// name, if it was told so now.
fn no_water(effect: usize) -> Option<(usize, u32)> {
    let rule = rd::<usize>(effect)?;
    let ([soaks, how], name) = (rd::<[u8; 2]>(rule + SOAKS)?, rd::<u32>(rule + RULE_NAME)?);
    (soaks == 1 && how <= 12 && wr::<u8>(rule + SOAKS, 0)).then_some((rule, name))
}

/// After the last of ours: as the game has it.
fn water_again((rule, name): (usize, u32)) {
    if rd::<u32>(rule + RULE_NAME) == Some(name) && rd::<u8>(rule + SOAKS) == Some(0) {
        wr::<u8>(rule + SOAKS, 1);
    }
}

#[derive(Default)]
struct Shed {
    /// A native is not there: no effect can be had.
    over: bool,
    checked: bool,
    /// How many were asked for, which of [`EFFECTS`] and of [`AT_ONCE`] the game has, and what those are like.
    asked: usize,
    found: [Vec<Found>; 2],
    like: [Vec<String>; 2],
    /// Which it is now (None: the flakes), once that is known.
    look: Option<Option<Found>>,
    /// How often it did not start, how often it ended by itself, and when it is tried again.
    failed: u32,
    ended: u32,
    next: u64,
    /// Whether the log told that this one runs.
    said: bool,
    /// The last frame, and the last with one of them.
    then: u64,
    last: u64,
    runs: Vec<Runs>,
    away: Vec<Away>,
    sent: u32,
    seen: u64,
    /// The rules that were told to wet nothing. And which effects are of dust that is white now, and how.
    dry: Vec<(usize, u32)>,
    white: Vec<(u32, rotor::Ours)>,
    /// What was changed in the rule of the one that runs, as long as it does, and how its particles come and go then.
    paced: Vec<rotor::Pace>,
    flow: Option<rotor::Flow>,
    /// How many frames there were, and how long one takes on the whole (s).
    frames: u32,
    takes: f32,
    /// The vehicle that had the last cloud of what fell off all at once, and when.
    cloud: Option<(u32, u64)>,
}

static SHED: Mutex<Option<Shed>> = Mutex::new(None);

/// Where the snow leaves a car: along its length from the back, and up from its floor.
const SPOTS: [[f32; 2]; 2] = [[0.45, 0.97], [0.1, 0.75]];
/// So long after the last of it all white dust is down (ms).
const DOWN: u64 = 4000;
/// With less than this there is no cloud of what falls off all at once, and with more only one in so long (ms).
const A_CLOUD: f32 = 0.1;
const ANOTHER: u64 = 800;

/// How large an effect is at a car, for how wide that is.
fn wide([lo, hi]: [[f32; 4]; 2]) -> f32 {
    ((hi[0] - lo[0]) / 1.9).clamp(0.5, 1.4)
}

/// How a vehicle stands in this frame, if it still is the same one: its right, ahead and up, and its place.
pub(super) fn pose(entity: usize, id: u32) -> Option<([[f32; 3]; 3], [f32; 3])> {
    let [right, ahead, up, at] = (rd::<u32>(entity + 0x9C)? == id).then(|| rd::<[[f32; 4]; 4]>(entity + 0x40))??;
    let (axes, at) = ([right, ahead, up].map(|a| [a[0], a[1], a[2]]), super::tracks::place(at));
    axes.as_flattened().iter().chain(&at).all(|v| v.is_finite()).then_some((axes, at))
}

/// A place on a car, so far along its length from the back and up from its floor.
fn on_it([lo, hi]: [[f32; 4]; 2], [y, z]: [f32; 2], (m, at): ([[f32; 3]; 3], [f32; 3])) -> [f32; 3] {
    let by = [(lo[0] + hi[0]) * 0.5, lo[1] + (hi[1] - lo[1]) * y, lo[2] + (hi[2] - lo[2]) * z];
    std::array::from_fn(|i| at[i] + (0..3).map(|k| m[k][i] * by[k]).sum::<f32>())
}

/// The clouds of a car now standing as `m` says (right, ahead, up) at `at`. They blow to its back.
fn clouds(l: &Losing, (m, at): ([[f32; 3]; 3], [f32; 3]), strong: f32) -> Option<[Cloud; 2]> {
    let fast = l.speed[0].hypot(l.speed[1]);
    if m[2][2] < 0.4 || fast.is_nan() || fast < 1.0 {
        return None; // on its side, or about to stand
    }
    let turn = l.speed[0].atan2(-l.speed[1]);
    let clouds =
        [0, 1].map(|spot| Cloud { entity: l.entity, id: l.id, spot, at: on_it(l.sides, SPOTS[spot], (m, at)), turn, scale: wide(l.sides), strong, gust: 1.0 });
    clouds.iter().all(Cloud::is_good).then_some(clouds)
}

/// A source of the band: how far aside of the middle it is and how far to either side of that it goes (of half the car's
/// width), where its edge is (of the length from the back, of the height), how far behind that it may be (m), how large and
/// how thick it is, and how what comes from it rises and then falls with the way behind the edge (m on 1 m, on 1 m squared).
struct Source {
    aside: [f32; 2],
    edge: [f32; 2],
    behind: [f32; 2],
    size: f32,
    thick: f32,
    rises: [f32; 2],
}

const fn roof(aside: f32, to: f32, size: f32, thick: f32) -> Source {
    Source { aside: [aside, to], edge: [0.33, 0.95], behind: [0.0, 0.1], size, thick, rises: [0.14, 0.12] }
}

const fn boot(aside: f32, to: f32, size: f32, thick: f32) -> Source {
    Source { aside: [aside, to], edge: [0.03, 0.735], behind: [0.0, 0.1], size, thick, rises: [0.06, 0.1] }
}

/// Along the rear edge of the roof, that of the boot lid, and one each for what sinks behind the car and what comes over the
/// windscreen. Fewer of them, each on more of the width, for the next car and for those beyond it.
const NEAREST: [Source; 11] = [
    roof(-0.62, 0.23, 0.5, 0.62),
    roof(-0.31, 0.23, 0.75, 0.5),
    roof(0.0, 0.23, 0.45, 0.7),
    roof(0.31, 0.23, 0.8, 0.45),
    roof(0.62, 0.23, 0.6, 0.58),
    boot(-0.65, 0.32, 0.55, 0.55),
    boot(-0.22, 0.32, 0.8, 0.42),
    boot(0.22, 0.32, 0.5, 0.6),
    boot(0.65, 0.32, 0.7, 0.48),
    Source { aside: [0.0, 0.7], edge: [0.0, 0.6], behind: [0.3, 1.2], size: 1.05, thick: 0.24, rises: [-0.08, 0.03] },
    Source { aside: [0.0, 0.7], edge: [0.66, 0.76], behind: [0.0, 0.5], size: 0.7, thick: 0.22, rises: [0.32, 0.0] },
];
const NEXT: [Source; 5] = [roof(-0.52, 0.39, 0.5, 0.62), roof(0.0, 0.39, 0.75, 0.5), roof(0.52, 0.39, 0.6, 0.6), boot(-0.43, 0.65, 0.55, 0.55), boot(0.43, 0.65, 0.8, 0.45)];
const BEYOND: [Source; 2] = [roof(-0.39, 0.58, 0.55, 0.62), roof(0.39, 0.58, 0.75, 0.5)];
/// All of them for [`MOST_CARS`], and never more.
const SOURCES: usize = NEAREST.len() + NEXT.len() + (MOST_CARS - 2) * BEYOND.len();
/// A vehicle this high for its length has its rear edge right at the back: from the first on a little, from the second on all.
const TALL: [f32; 2] = [0.31, 0.39];
/// How long a particle of the band is to live (s), and how many are to come from a source in a second. At 10 m/s it is gone
/// 3 m behind the car then, at 35 m/s after 8 m.
const LIVES: (f32, f32) = (0.27, 70.0);
/// A particle is hardly seen at first: so a source is before its edge by the way the car goes meanwhile, but no more (m).
const BEFORE: f32 = 1.9;
/// How thick each of them is is meant for frames that take so long (s).
const USUAL_FRAME: f32 = 1.0 / 60.0;
/// The way of the car between two particles that is still filled (m).
const APART: f32 = 1.6;

/// How large what comes of a source is with such a way of the car from one frame to the next (m): it is to reach the next.
fn fills_up(step: f32) -> f32 {
    1.0 + 0.45 * step.min(1.2)
}

/// How many particles come from a source in a second: they come by the metre, and its way is that of the car and its jumps
/// from each frame to the next, so more come the more frames there are.
fn comes(s: &Source, half: f32, fast: f32, takes: f32, flow: rotor::Flow) -> f32 {
    let step = fast * takes;
    // How far two numbers of the same chance are apart, as the root of the mean square, for all of 1; then of its square.
    const TWO: f32 = 0.41;
    let along = [TWO * way_filled(fast, step, flow), TWO * (s.behind[1] - s.behind[0]), 0.13 * (fast / 8.0).min(1.0)];
    let (aside, up) = (TWO * 0.9 * s.aside[1] * half, TWO * 0.8 * (0.045 + 0.15 * (s.behind[0] + s.behind[1]) * 0.5));
    let way = (step * step + along.iter().map(|v| v * v).sum::<f32>() + aside * aside + up * up).sqrt() / takes;
    (flow.rate - flow.metre * rotor::USUAL_SPEED).max(0.0) + flow.metre * way
}

/// The part of the car's way a source jumps about in (m), so that no gap is left.
fn way_filled(fast: f32, step: f32, flow: rotor::Flow) -> f32 {
    (fast / flow.rate.clamp(20.0, 200.0)).max(step).min(APART)
}

/// Something from 0 to 1 that is always the same for the same three.
fn chance(id: u32, spot: usize, n: u32) -> f32 {
    let mut v = (u64::from(id) << 32 | u64::from(n)) ^ (spot as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    for by in [0xBF58_476D_1CE4_E5B9u64, 0x94D0_49BB_1331_11EB] {
        v = (v ^ v >> 30).wrapping_mul(by);
    }
    ((v ^ v >> 31) >> 40) as f32 / (1u32 << 24) as f32
}

/// Something between -1 and 1 that goes up and down unevenly, so fast (radians a second), another way for each source.
fn sways(id: u32, spot: usize, fast: [f32; 3], now: u64) -> f32 {
    let t = (now % 1_000_000) as f64 / 1000.0;
    let one = |i: usize| {
        let at = |k: usize| chance(id, spot * 8 + i * 2 + k, fast[0].to_bits());
        (t * f64::from(fast[i] * (0.8 + 0.4 * at(0))) + f64::from(at(1)) * std::f64::consts::TAU).sin() as f32
    };
    0.5 * one(0) + 0.33 * one(1) + 0.17 * one(2)
}

/// When it is: the time, how many frames there were, how long one takes (s), and how the particles come and go.
#[derive(Clone, Copy)]
struct Moment {
    now: u64,
    frame: u32,
    takes: f32,
    flow: rotor::Flow,
}

/// The sources of the band of a car that stands as `m` says at `at`. A particle stays where it comes: so each source is at
/// another place in each frame, along its edge and back by a part of what the car goes until the next particle, and what
/// comes of all of them is an uneven band. Each of them has its own gusts.
fn band(l: &Losing, (m, at): ([[f32; 3]; 3], [f32; 3]), strong: f32, sources: &[Source], of: Moment) -> Option<Vec<Cloud>> {
    let fast = l.speed[0].hypot(l.speed[1]);
    if m[2][2] < 0.4 || fast.is_nan() || fast < 1.0 || !fast.is_finite() {
        return None; // on its side, or about to stand
    }
    let way = [l.speed[0] / fast, l.speed[1] / fast];
    if way[0] * m[1][0] + way[1] * m[1][1] < 0.0 {
        return None; // it goes back
    }
    let [lo, hi] = l.sides;
    let [half, long, high] = std::array::from_fn(|i| (hi[i] - lo[i]) * if i == 0 { 0.5 } else { 1.0 });
    let tall = ((high / long - TALL[0]) / (TALL[1] - TALL[0])).clamp(0.0, 1.0);
    let takes = of.takes.clamp(0.005, 0.1);
    let step = fast * takes;
    let fills = way_filled(fast, step, of.flow);
    let before = (1.15 * of.flow.seen * of.flow.life * fast).min(BEFORE);
    let big = wide(l.sides) * fills_up(step);
    // Of more particles each is thinner. Where they live as long as in the game all of it is.
    let thin = 0.8 * (45.0 / of.flow.rate.max(1.0)).sqrt().min(1.2) / (1.0 + 0.25 * (fast * USUAL_FRAME).min(1.2)) * (LIVES.0 * 1.5 / of.flow.life.max(0.05)).clamp(0.4, 1.0);
    // What covers the picture is their number times their size: with any number of frames as much as with the usual.
    let covers = |s: &Source, takes: f32| comes(s, half, fast, takes, of.flow) * fills_up(fast * takes).powi(2);
    let turn = l.speed[0].atan2(-l.speed[1]);
    let one = |(spot, s): (usize, &Source)| {
        let any = |k: u32| chance(l.id, spot, of.frame.wrapping_mul(8).wrapping_add(k));
        let sway = |k: usize, fast: [f32; 3]| sways(l.id, spot + 16 * k, fast, of.now);
        // The sources share the way between two particles, so that no two leave theirs at the same place.
        let part = (f64::from(of.frame) * 0.381_966 + spot as f64 * 0.618_034 + 0.4 * f64::from(any(1))).fract() as f32;
        let back = s.behind[0] + (s.behind[1] - s.behind[0]) * any(0) + fills * part + 0.3 * (fast / 8.0).min(1.0) * any(2).powi(2);
        let aside = s.aside[0] + s.aside[1] * (0.9 * sway(1, [7.0, 15.0, 27.0]) + 0.9 * (any(3) - 0.5)).clamp(-1.1, 1.1);
        let up = s.rises[0] * back - s.rises[1] * back * back + (0.6 * sway(2, [9.0, 17.0, 31.0]) + 0.8 * (any(4) - 0.5)) * (0.045 + 0.15 * back.min(1.5));
        // On a tall one roof and boot lid have their edges at the back, the second where its window ends.
        let rear = s.edge[0] + (if s.edge[0] < 0.5 { 0.03f32.min(s.edge[0]) } else { s.edge[0] } - s.edge[0]) * tall;
        let edge = [(lo[0] + hi[0]) * 0.5 + half * aside, lo[1] + long * rear, (lo[2] + high * s.edge[1] + up).max(lo[2] + 0.1)];
        let on: [f32; 3] = std::array::from_fn(|i| at[i] + (0..3).map(|k| m[k][i] * edge[k]).sum::<f32>());
        let even = (covers(s, USUAL_FRAME) / covers(s, takes)).clamp(0.2, 4.0);
        let gust = (0.6 + 0.75 * sway(0, [2.3, 5.9, 11.0])).clamp(0.12, 1.2);
        Cloud {
            entity: l.entity,
            id: l.id,
            spot,
            at: [on[0] + way[0] * (before - back), on[1] + way[1] * (before - back), on[2]],
            turn,
            scale: s.size * big,
            strong: strong * stays(l.id, spot, l.left),
            gust: s.thick * thin * even * gust,
        }
    };
    let all: Vec<Cloud> = sources.iter().enumerate().map(one).collect();
    all.iter().all(Cloud::is_good).then_some(all)
}

/// How strong a car's cloud is by how fast its snow goes and how much of its top is still white: as long as snow is seen
/// on it, some is seen to fly off, less and less, and it ends as the snow does. In the band as many of the sources end
/// with it ([`stays`]), so all of that together is about as much as there is white.
fn strength(loses: f32, has: f32) -> f32 {
    has.clamp(0.0, 1.0).sqrt() * (WEAKEST + (1.0 - WEAKEST) * loses.clamp(0.0, 1.0))
}

/// How much of a source is there (0 to 1) with so much of the car's top still white. Which ones end first is another order
/// for each car.
fn stays(id: u32, spot: usize, has: f32) -> f32 {
    let last = (spot as f32 * 0.618_034 + chance(id, 0, 0)).fract();
    let v = ((has.clamp(0.0, 1.0).sqrt() * (1.0 + ENDS_OVER) - last) / ENDS_OVER).clamp(0.0, 1.0);
    v * v * (3.0 - 2.0 * v)
}

/// The clouds there are to be: of the cars told of, if that is not old. None while the worker
/// just writes. `of`: those of the band.
fn wanted(now: u64, much: f32, of: Option<Moment>) -> Option<Vec<Cloud>> {
    let cars = if much > 0.0 { losing(now)? } else { Vec::new() };
    let mut to = Vec::new();
    for (i, (l, strong)) in cars.iter().take(MOST_CARS).enumerate() {
        // Its place as it is this frame, if it still is the same car.
        if let Some(of) = of {
            let sources: &[Source] = match i { 0 => &NEAREST, 1 => &NEXT, _ => &BEYOND };
            to.extend(pose(l.entity, l.id).and_then(|pose| band(l, pose, *strong, sources, of)).unwrap_or_default());
        } else if let Some(c) = pose(l.entity, l.id).and_then(|pose| clouds(l, pose, *strong)) {
            to.extend_from_slice(&c[..if i < WITH_BOOT { 2 } else { 1 }]);
        }
    }
    to.truncate(SOURCES);
    Some(to)
}

/// Which of those found it is to be: the band, or without its effect the best. None: the flakes.
fn pick(found: &[Found]) -> Option<Found> {
    let band = found.iter().find(|f| EFFECTS[f.of].name == BAND).map(|f| Found { band: true, ..*f });
    band.or_else(|| found.first().copied())
}

/// From the script, each frame.
pub(crate) fn frame(api: &Api) {
    if BASE.load(Ordering::Acquire) == 0 || !OURS.load(Ordering::Acquire) {
        return;
    }
    let Ok(mut shed) = SHED.try_lock() else { return };
    let shed = shed.get_or_insert_default();
    let (now, on) = (ticks(), crate::settings::value(crate::settings::SNOW_CARS) != 0);
    let much = if on { much() } else { 0.0 };
    let of = shed.moment(now);
    if let Some(to) = wanted(now, much, of) {
        let fell = FELL.try_lock().map(|mut all| std::mem::take(&mut *all)).unwrap_or_default();
        let lies = f32::from_bits(LIES.load(Ordering::Relaxed)).clamp(0.0, 1.0);
        let fell = fell.into_iter().filter(|f| much > 0.0 && now.saturating_sub(f.0) < JUST);
        let fell: Vec<Falling> = fell.map(|(_, f)| Falling { much: f.much.min(1.0) * lies, ..f }).collect();
        powder::may(shed.step(api, &to, &fell, much, now), much, now);
    }
    shed.ends(now);
}

impl Shed {
    /// For the band, if it is that now.
    fn moment(&mut self, now: u64) -> Option<Moment> {
        self.frames = self.frames.wrapping_add(1);
        let passed = now.saturating_sub(self.then).clamp(4, 100) as f32 / 1000.0;
        self.takes = if self.takes > 0.0 { self.takes + (passed - self.takes) * 0.08 } else { passed };
        let band = pick(&self.found[0]).is_some_and(|f| f.band);
        band.then(|| Moment { now, frame: self.frames, takes: self.takes, flow: self.flow.unwrap_or(rotor::Flow { life: LIVES.0, rate: LIVES.1, ..rotor::MEASURED }) })
    }

    /// What of the flakes may be seen now ([`powder::TRAIL`], [`powder::FALLEN`]).
    fn flakes(&self, much: f32) -> u8 {
        let trail = self.over || self.look == Some(None);
        if much > 0.0 { powder::FALLEN | if trail { powder::TRAIL } else { 0 } } else { 0 }
    }

    /// `fell`: what falls off all at once from now on. `much`: how much there is of all of it. What of the
    /// flakes may be seen.
    fn step(&mut self, n: &impl Natives, to: &[Cloud], fell: &[Falling], much: f32, now: u64) -> u8 {
        let passed = now.saturating_sub(std::mem::replace(&mut self.then, now)).min(100) as f32 / 1000.0;
        // Without snow on the way off no native is called at all.
        if to.is_empty() && fell.is_empty() && self.runs.is_empty() && self.away.is_empty() {
            return self.flakes(much);
        }
        if !std::mem::replace(&mut self.checked, true)
            && let Some(id) = NEEDED.iter().find(|&&id| !n.has(id))
        {
            self.over = true;
            tracing::warn!("snow off cars: the native {id:#018x} is not there; the flakes are all there is to see");
        }
        if self.over {
            fell.iter().for_each(|f| powder::falls_off(*f, now));
            return self.flakes(much);
        }
        let quiet = [CUTSCENE, LOADING, FADED_OUT].iter().any(|&id| n.ask(id, &[]) as u8 != 0);
        let here = n.ask(THIS_THREAD, &[]) as u32;
        if here == 0 {
            return if quiet { 0 } else { self.flakes(much) }; // not in a script of the game's: it would have nobody to own the effect
        }
        self.clear_away(n, here, now);
        if quiet {
            self.stop_all(n, here, now);
            return 0;
        }
        fell.iter().for_each(|f| self.falls(n, f, now));
        let base = BASE.load(Ordering::Acquire);
        // All that may do are asked for before, one a frame.
        if self.asked < EFFECTS.len() + AT_ONCE.len() {
            if let Some(c) = to.first() {
                self.asks(n, base, c.at);
            }
            return self.flakes(much);
        }
        let look = pick(&self.found[0]);
        if self.look.replace(look) != Some(look) {
            (self.failed, self.ended, self.said) = (0, 0, false);
            let name = look.map_or("flakes".to_owned(), |l| format!("{}{}", EFFECTS[l.of].name, if l.band { " in a band" } else { "" }));
            tracing::info!("snow off cars: {name}, of {} the game has", self.found[0].len());
        }
        // Those that are not wanted any more, and those the game ended itself.
        if now.saturating_sub(self.seen) >= LOOKS {
            self.seen = now;
        }
        for mut r in std::mem::take(&mut self.runs) {
            let looks = now.saturating_sub(r.seen) >= LOOKS;
            let there = look == Some(r.of) && to.iter().any(|c| c.is(&r) && c.strong >= LEAST * 0.5);
            let gone = there && looks && n.ask(EXISTS, &[r.handle]) as u8 == 0;
            // A script that ends takes its own with it: that is not for the effect.
            self.ended += u32::from(gone && r.owner == here);
            if there && !gone {
                if looks {
                    (r.seen, r.new) = (now, true);
                }
                self.runs.push(r);
            } else {
                self.let_go(n, r, here, now); // also lets go of it in the game's list
            }
        }
        let Some(of) = look else { return self.flakes(much) };
        let e = &EFFECTS[of.of];
        if self.ended >= ENDS * if of.band { NEAREST.len() as u32 } else { 1 } {
            self.stop_all(n, here, now);
            self.give_up(of, "ends by itself each time");
            return self.flakes(much);
        }
        let (size, thick) = (if of.band { 1.0 } else { e.size }, (e.thick * much).min(1.0));
        for i in 0..self.runs.len() {
            let r = &mut self.runs[i];
            let Some(c) = to.iter().find(|c| c.is(r)) else { continue };
            let (at, turn) = (vec3(c.at), vec3([0.0, 0.0, c.turn]));
            n.ask(SET_PLACE, &[r.handle, at[0], at[1], turn[0], turn[1]]);
            r.at = c.at;
            r.strong += (c.strong - r.strong).clamp(-EASES * passed, EASES * passed);
            r.tell(n, (thick * c.gust).min(1.0), size * c.scale);
            let handle = r.handle as i32;
            if std::mem::take(&mut r.new) {
                self.made_snow(base, handle, of);
            }
        }
        // One new cloud a frame.
        let Some(c) = to.iter().find(|c| c.strong >= LEAST && !self.runs.iter().any(|r| c.is(r))) else { return self.flakes(much) };
        if now < self.next || self.away.len() >= AWAY || self.runs.len() + self.away.len() >= TOGETHER {
            return self.flakes(much);
        }
        let (at, turn, scale) = (vec3(c.at), vec3([0.0, 0.0, c.turn]), size * c.scale);
        if self.runs.is_empty() {
            self.paced.drain(..).for_each(|p| p.back());
            self.flow = of.band.then(|| {
                let (flow, done, said) = rotor::flows(base, of.rule, of.name, LIVES);
                if !self.said {
                    tracing::info!("snow off cars: {} by its rule: {said}. Of a source in the band: {flow:?}, {} values changed", e.name, done.len());
                }
                self.paced = done;
                flow
            });
        }
        n.ask(USE_ASSET, &[CORE]);
        let handle = n.ask(START_AT, &[of.name.into(), at[0], at[1], turn[0], turn[1], f(scale), 0, 0, 0, 0, 0]) as i32;
        if handle <= 0 {
            // Too many effects at once.
            self.failed += 1;
            self.next = now + AGAIN;
            if self.failed >= TRIES && self.runs.is_empty() {
                self.give_up(of, "does not start");
            }
            return self.flakes(much);
        }
        // It comes little by little, too.
        let mut r = Runs { entity: c.entity, id: c.id, spot: c.spot, of, handle: handle as u64, strong: 0.0, told: [f32::NAN; 3], seen: now, new: false, owner: here, at: c.at };
        r.tell(n, (thick * c.gust).min(1.0), scale);
        self.failed = 0;
        self.runs.push(r);
        let (clean, white) = self.made_snow(base, handle, of);
        if !std::mem::replace(&mut self.said, true) {
            tracing::info!(
                "snow off cars: {} runs (leaves no marks {clean}, wets nothing {}, {white} parts of dust white, strength {:.2}, thick {thick:.2}, size {scale:.2}, at {:.1} {:.1} {:.1})",
                e.name, !self.dry.is_empty(), c.strong, c.at[0], c.at[1], c.at[2]
            );
        }
        self.flakes(much)
    }

    /// Whether the game has the next of them. It is started far under the ground, looked at, and stopped at once.
    fn asks(&mut self, n: &impl Natives, base: usize, at: [f32; 3]) {
        let i = self.asked;
        self.asked += 1;
        let (kind, of) = if i < EFFECTS.len() { (0, i) } else { (1, i - EFFECTS.len()) };
        let e = if kind == 0 { &EFFECTS[of] } else { &AT_ONCE[of] };
        let name = match WHIRLED.iter().position(|w| *w == e.name) {
            Some(ground) => rotor::whirled(base, ground),
            None => Some(joaat(e.name)),
        };
        let at = vec3([at[0], at[1], at[2] - DEEP]);
        if let Some(name) = name.filter(|_| kind == 0 || n.has(ONCE_AT)) {
            n.ask(USE_ASSET, &[CORE]);
            let handle = n.ask(START_AT, &[name.into(), at[0], at[1], 0, 0, f(e.size), 0, 0, 0, 0, 0]) as i32;
            if handle > 0 {
                let rule = effect_of(base, handle, name).and_then(ptr);
                self.found[kind].push(Found { of, name, rule: rule.unwrap_or(0), band: false });
                let like = rule.map_or(String::new(), |r| rotor::like(base, r));
                self.like[kind].push(format!("{} {}{like}", self.found[kind].len(), e.name));
                n.ask(STOP, &[handle as u64]);
            }
        }
        if self.asked == EFFECTS.len() + AT_ONCE.len() {
            let [these, at_once] = std::mem::take(&mut self.like).map(|all| if all.is_empty() { "none".to_owned() } else { all.join("; ") });
            tracing::info!("snow off cars: of {} effects that may do the game has: {these}. Of {} for all at once: {at_once}", EFFECTS.len(), AT_ONCE.len());
        }
    }

    /// What falls off a vehicle all at once: lumps, and one cloud of it, however often it is told of meanwhile.
    fn falls(&mut self, n: &impl Natives, of: &Falling, now: u64) {
        powder::falls_off(*of, now);
        let another = self.cloud.is_none_or(|(id, at)| id != of.id || now.saturating_sub(at) >= ANOTHER);
        if let Some(is) = self.found[1].first().filter(|_| another && of.much >= A_CLOUD)
            && let Some(pose) = pose(of.entity, of.id)
        {
            self.cloud = Some((of.id, now));
            let (at, size) = (vec3(on_it(of.sides, [0.5, 0.9], pose)), AT_ONCE[is.of].size * wide(of.sides) * (0.5 + 0.5 * of.much));
            n.ask(USE_ASSET, &[CORE]);
            n.ask(ONCE_AT, &[is.name.into(), at[0], at[1], 0, 0, f(size), 0, 0, 0, 0, 0]);
        }
    }

    /// One that just started, or still runs, leaves no marks and wets nothing, and what is brown of it is white. Whether the
    /// first is so, and how many parts of it are white.
    fn made_snow(&mut self, base: usize, handle: i32, of: Found) -> (bool, usize) {
        let Some(effect) = effect_of(base, handle, of.name) else { return (false, 0) };
        self.dry.extend(no_water(effect));
        // Those named for snow, too: the game has them for wheels, and most of what they are made of is as brown as a road's
        // dust. What is white already is left as it is ([`rotor::Ours`]).
        if self.white.iter().all(|w| w.0 != of.name) {
            self.white.push((of.name, rotor::Ours::of(base, effect)));
        }
        let white = self.white.iter().find(|w| w.0 == of.name).map_or(0, |w| w.1.whiten(base, effect));
        (no_marks(effect), white)
    }

    /// With none of them left all is the game's again: its water wets, and once ours is down its dust is brown.
    fn ends(&mut self, now: u64) {
        if !self.runs.is_empty() {
            self.last = now;
            return;
        }
        self.dry.drain(..).for_each(water_again);
        self.paced.drain(..).for_each(|p| p.back());
        if now.saturating_sub(self.last) > DOWN {
            self.white.drain(..).for_each(|w| w.1.back(BASE.load(Ordering::Acquire)));
        }
    }

    /// The next best is taken then.
    fn give_up(&mut self, of: Found, why: &str) {
        self.found[0].retain(|f| f.name != of.name);
        tracing::warn!("snow off cars: {} {why}: not that one", EFFECTS[of.of].name);
    }

    fn stop_all(&mut self, n: &impl Natives, here: u32, now: u64) {
        for r in std::mem::take(&mut self.runs) {
            self.let_go(n, r, here, now);
        }
    }

    /// Stops one; `here`: the game's script ours is in now.
    fn let_go(&mut self, n: &impl Natives, r: Runs, here: u32, now: u64) {
        if r.owner == here {
            n.ask(STOP, &[r.handle]);
            return;
        }
        let at = [r.at[0], r.at[1], r.at[2] - DEEP];
        let (to, turn) = (vec3(at), vec3([0.0; 3]));
        n.ask(SET_PLACE, &[r.handle, to[0], to[1], turn[0], turn[1]]);
        n.ask(SET_ALPHA, &[r.handle, f(0.0)]);
        self.away.push(Away { handle: r.handle, owner: r.owner, at, since: now, removed: false });
        self.sent += 1;
        if self.sent == 1 {
            tracing::info!("snow off cars: started in the game's script {}, to stop in {here}: sent away first", r.owner);
        }
    }

    /// Those sent away: stopped if ours is in their script, removed if it does not come back
    /// soon, and forgotten only when the game has, too.
    fn clear_away(&mut self, n: &impl Natives, here: u32, now: u64) {
        let look = now.saturating_sub(self.seen) >= LOOKS;
        self.away.retain_mut(|a| {
            if a.owner == here {
                n.ask(STOP, &[a.handle]);
                return false;
            }
            if !a.removed && now.saturating_sub(a.since) >= WAITS {
                let at = vec3(a.at);
                n.ask(REMOVE_NEAR, &[at[0], at[1], f(2.0)]);
                a.removed = true;
            }
            !(look && n.ask(EXISTS, &[a.handle]) as u8 == 0)
        });
    }
}

impl Cloud {
    fn is_good(&self) -> bool {
        self.at[0].abs() < 2.0e4 && self.at[1].abs() < 2.0e4 && (-500.0..5000.0).contains(&self.at[2]) && [self.turn, self.scale, self.gust].iter().all(|v| v.is_finite())
    }

    fn is(&self, r: &Runs) -> bool {
        (self.entity, self.id, self.spot) == (r.entity, r.id, r.spot)
    }
}

impl Runs {
    /// Tells it how thick and large it is to be, and what drives it, if that is not what it was told. In the band all that
    /// goes on changing a little: there only what can be seen is told.
    fn tell(&mut self, n: &impl Natives, thick: f32, scale: f32) {
        let to = [self.strong, self.strong * thick, scale];
        let least = if self.of.band { [0.05, 0.004, 0.04] } else { [0.001; 3] };
        let first = self.told[0].is_nan();
        let [drives, thick, size] = std::array::from_fn(|i| first || (self.told[i] - to[i]).abs() >= least[i]);
        if first {
            n.ask(SET_COLOUR, &[self.handle, f(1.0), f(1.0), f(1.0)]);
        }
        if size {
            self.told[2] = to[2];
            n.ask(SET_SCALE, &[self.handle, f(to[2])]);
        }
        if thick {
            self.told[1] = to[1];
            n.ask(SET_ALPHA, &[self.handle, f(to[1])]);
        }
        if drives {
            self.told[0] = to[0];
            for (name, least, most) in DRIVEN {
                n.ask(SET_EVOLUTION, &[self.handle, name, f(least + (most - least) * self.strong)]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    use super::super::there;

    const NO: [Falling; 0] = [];

    #[derive(Default)]
    struct Game {
        calls: RefCell<Vec<(u64, Vec<u64>)>>,
        has_not: RefCell<bool>,
        /// The names of the only effects it has, if that is to be so.
        only: RefCell<Option<Vec<&'static str>>>,
        cutscene: RefCell<bool>,
        lost: RefCell<Vec<u64>>,
        /// The game's script ours is in, less 1.
        script: RefCell<u64>,
    }
    impl Natives for Game {
        fn ask(&self, id: u64, cells: &[u64]) -> u64 {
            self.calls.borrow_mut().push((id, cells.to_vec()));
            match id {
                THIS_THREAD => 1 + *self.script.borrow(),
                CUTSCENE => u64::from(*self.cutscene.borrow()),
                EXISTS => u64::from(!self.lost.borrow().contains(&cells[0])),
                START_AT if *self.has_not.borrow() => 0,
                START_AT if self.only.borrow().as_ref().is_some_and(|only| only.iter().all(|n| u64::from(joaat(n)) != cells[0])) => 0,
                START_AT => 100 + self.count(START_AT) as u64,
                _ => 0,
            }
        }
        fn has(&self, _: u64) -> bool {
            true
        }
    }
    impl Game {
        fn count(&self, id: u64) -> usize {
            self.calls.borrow().iter().filter(|c| c.0 == id).count()
        }
        fn last(&self, id: u64) -> Vec<u64> {
            self.calls.borrow().iter().rev().find(|c| c.0 == id).unwrap().1.clone()
        }
    }

    fn found(of: usize) -> Found {
        Found { of, name: joaat(EFFECTS[of].name), rule: 0, band: false }
    }

    /// One that has asked for all of them already: the game has the first.
    fn asked() -> Shed {
        Shed { asked: EFFECTS.len() + AT_ONCE.len(), found: [vec![found(0)], Vec::new()], ..Shed::default() }
    }

    fn cloud(id: u32, strong: f32) -> Cloud {
        Cloud { entity: 5, id, spot: 0, at: [1.5, -2.0, 3.0], turn: 0.5, scale: 0.5, strong, gust: 1.0 }
    }

    /// Ours is found by its handle among all that the game's scripts have started, and nobody else's is taken for it.
    #[test]
    fn a_handle_leads_to_its_effect() {
        let spray = joaat("water_cannon_spray");
        let (base, list, things, numbers, pool, rules) = (0x1_4000_0000usize, 0x2000_0000usize, 0x2010_0000usize, 0x2020_0000usize, 0x2030_0000usize, 0x2040_0000usize);
        there(base + RVA_STARTED[0], 8u32);
        there(base + RVA_STARTED[1], list);
        there(base + RVA_NUMBERS, numbers);
        there(base + RVA_POOL, pool);
        there(rules + RULE_NAME, spray);
        there(rules + 0x1000 + RULE_NAME, 0xE785_1995u32);
        (0..8).for_each(|i| there(list + i * 0x20, [0x1_FFFFu64, 0, 0, 0]));
        // Where, who started it, its handle, its place in the pool, the number there now and the one it had, its rule.
        let all = [(1, 0xC7, 101, 3, 7u16, 7u64, 0), (2, BY_SCRIPT, 102, 4, 7, 7, 0x1000), (5, BY_SCRIPT, 103, 5, 9, 9, 0), (6, BY_SCRIPT, 104, 6, 9, 8, 0)];
        for (i, by, handle, place, now, had, rule) in all {
            let of = [0x1_FFFFu64, by, handle];
            there(list + i * 0x20, [of[0], of[1], of[2], (things + i * 0x40) as u64]);
            there(things + i * 0x40, [of[0], of[1], of[2], 1 << 32 | had << 16 | place as u64]);
            there(numbers + place * 2, now);
            there(pool + place * EFFECT_SIZE, rules + rule);
        }
        // Not a script's, another effect, ours, and one whose place has another by now.
        assert_eq!([101, 102, 103, 104, 105].map(|handle| effect_of(base, handle, spray)), [None, None, Some(pool + 5 * EFFECT_SIZE), None, None]);
        // The list goes on where the game has let go of it.
        there(list + 5 * 0x20 + 0x18, 0u64);
        assert_eq!(effect_of(base, 103, spray), None);
    }

    #[test]
    fn a_cloud_starts_follows_and_ends() {
        let (g, mut s) = (Game::default(), asked());
        s.step(&g, &[], &NO, 0.1, 0);
        assert!(g.calls.borrow().is_empty());
        s.step(&g, &[cloud(1, 0.5)], &NO, 0.1, 10_000);
        let start = g.last(START_AT);
        assert_eq!((start.len(), start[0], g.count(USE_ASSET)), (11, joaat(EFFECTS[0].name).into(), 1));
        assert_eq!([start[1] as u32, (start[1] >> 32) as u32, start[2] as u32].map(f32::from_bits), [1.5, -2.0, 3.0]);
        assert_eq!((start[2] >> 32, start[4] >> 32, f32::from_bits(start[4] as u32)), (0, 0, 0.5));
        s.step(&g, &[cloud(1, 0.5)], &NO, 0.1, 10_030);
        assert_eq!((g.count(START_AT), g.last(SET_PLACE)[0]), (1, 101));
        // Another car in the same place in memory: the old one ends, a new one starts.
        s.step(&g, &[cloud(2, 0.5)], &NO, 0.1, 10_060);
        assert_eq!((g.last(STOP), g.count(START_AT), s.runs.len()), (vec![101], 2, 1));
        // The game ended it: it is started again.
        g.lost.borrow_mut().push(102);
        s.step(&g, &[cloud(2, 0.5)], &NO, 0.1, 11_000);
        assert_eq!((g.count(STOP), g.count(START_AT)), (2, 3));
        // In a cutscene all end, and none starts.
        *g.cutscene.borrow_mut() = true;
        s.step(&g, &[cloud(2, 0.5)], &NO, 0.1, 11_030);
        s.step(&g, &[cloud(2, 0.5)], &NO, 0.1, 11_060);
        assert_eq!((g.last(STOP), g.count(START_AT), s.runs.len()), (vec![103], 3, 0));
        *g.cutscene.borrow_mut() = false;
        s.step(&g, &[cloud(2, 0.05)], &NO, 0.1, 11_090);
        assert_eq!(g.count(START_AT), 3); // too weak
    }

    /// The game stops nothing for a script that did not start it: seen on parked cars as smoke
    /// that never ended.
    #[test]
    fn a_cloud_ends_also_when_ours_is_in_another_script_by_then() {
        let (g, mut s) = (Game::default(), asked());
        s.step(&g, &[cloud(1, 0.5)], &NO, 0.1, 10_000);
        assert_eq!((s.runs[0].handle, s.runs[0].owner), (101, 1));
        // The car stands: nothing is to be seen of it from that frame on.
        *g.script.borrow_mut() = 1;
        s.step(&g, &[], &NO, 0.1, 10_030);
        assert_eq!((g.count(STOP), s.runs.len(), s.away.len()), (0, 0, 1));
        let to = g.last(SET_PLACE);
        assert_eq!((to[0], f32::from_bits(to[1] as u32), f32::from_bits(to[2] as u32)), (101, 1.5, 3.0 - DEEP));
        assert_eq!(g.last(SET_ALPHA), [101, 0]);
        // Back in its script it is stopped.
        s.step(&g, &[], &NO, 0.1, 10_060);
        assert_eq!(g.count(STOP), 0);
        *g.script.borrow_mut() = 0;
        s.step(&g, &[], &NO, 0.1, 10_090);
        assert_eq!((g.last(STOP), s.away.len(), g.count(REMOVE_NEAR)), (vec![101], 0, 0));
        // If ours does not come back to it, it is removed where it is, far down, and only once.
        s.step(&g, &[cloud(1, 0.5)], &NO, 0.1, 20_000);
        *g.script.borrow_mut() = 7;
        (0..400).for_each(|i| _ = s.step(&g, &[], &NO, 0.1, 20_030 + i * 30));
        let at = g.last(REMOVE_NEAR);
        assert_eq!((g.count(STOP), g.count(REMOVE_NEAR), s.away.len()), (1, 1, 1));
        assert_eq!([at[0] as u32, (at[0] >> 32) as u32, at[1] as u32, at[2] as u32].map(f32::from_bits), [1.5, -2.0, 3.0 - DEEP, 2.0]);
        // Its place in the game's list it has until its script stops it, or ends.
        *g.script.borrow_mut() = 0;
        s.step(&g, &[], &NO, 0.1, 33_000);
        assert_eq!((g.last(STOP), g.count(STOP), s.away.len()), (vec![102], 2, 0));
        s.step(&g, &[cloud(1, 0.5)], &NO, 0.1, 34_000);
        *g.script.borrow_mut() = 7;
        s.step(&g, &[], &NO, 0.1, 34_030);
        g.lost.borrow_mut().push(103);
        s.step(&g, &[], &NO, 0.1, 35_000);
        assert_eq!((g.count(STOP), s.away.len()), (2, 0));
        // With nothing left to do the game is not asked anything.
        let calls = g.calls.borrow().len();
        s.step(&g, &[], &NO, 0.1, 40_000);
        assert_eq!(g.calls.borrow().len(), calls);
    }

    /// However often a script of the game's ends, and its effects with it, the effect is not
    /// given up for that.
    #[test]
    fn scripts_that_end_do_not_use_an_effect_up() {
        let (g, mut s) = (Game::default(), asked());
        for i in 0..u64::from(ENDS) * 2 {
            *g.script.borrow_mut() = i;
            s.step(&g, &[cloud(1, 0.5)], &NO, 0.1, 10_000 + i * 1000);
            assert_eq!((s.runs.len(), s.ended, s.over), (1, 0, false));
            g.lost.borrow_mut().push(s.runs[0].handle);
        }
        assert!(s.away.len() <= 1);
    }

    #[test]
    fn one_that_does_not_start_is_given_up() {
        let (g, mut s) = (Game::default(), asked());
        *g.has_not.borrow_mut() = true;
        let flakes: Vec<u8> = (0..400).map(|i| s.step(&g, &[cloud(1, 0.5)], &NO, 0.1, 10_000 + i * 30)).collect();
        assert_eq!((s.found[0].len(), s.runs.len(), g.count(START_AT)), (0, 0, TRIES as usize));
        // The powder is of flakes then.
        assert_eq!([flakes[0], flakes[399]], [powder::FALLEN, powder::FALLEN | powder::TRAIL]);
    }

    /// The speed a car is seen to have is never quite even. What is in the air all changes at once,
    /// so that must not be seen: it comes, and goes on, little by little.
    #[test]
    fn it_does_not_flicker() {
        let (g, mut s) = (Game::default(), asked());
        let (mut had, thick) = (0.0, EFFECTS[0].thick * 0.1);
        for i in 0..600u64 {
            let strong = 0.6 + if i / 6 % 2 == 0 { 0.2 } else { -0.2 };
            s.step(&g, &[cloud(1, strong)], &NO, 0.1, 10_000 + i * 16);
            let alpha = f32::from_bits(g.last(SET_ALPHA)[1] as u32);
            assert!((alpha - had).abs() < 0.003 && alpha <= thick, "{i}: {had} {alpha}");
            had = alpha;
        }
        assert!(had > 0.39 * thick && g.count(START_AT) == 1);
        // As large all the time.
        assert!(g.calls.borrow().iter().filter(|c| c.0 == SET_SCALE).all(|c| f32::from_bits(c.1[1] as u32) == 0.5));
        assert_eq!([1, 2, 3].map(|i| f32::from_bits(g.last(SET_COLOUR)[i] as u32)), [1.0; 3]);
        s.step(&g, &[cloud(1, 0.6)], &NO, 0.1, 19_590);
        // What the menu says is there at once.
        s.step(&g, &[cloud(1, 0.6)], &NO, 0.05, 19_600);
        let of = |id: u64| f32::from_bits(g.last(id)[1] as u32);
        assert!(of(SET_ALPHA) < thick * 0.5 && of(SET_SCALE) == 0.5);
    }

    #[test]
    fn the_menu_says_what_is_meant() {
        use crate::settings as set;
        let said = |i: usize| set::CHOICES[i].choices.to_vec();
        assert_eq!(said(set::POWDER)[0], "off");
        assert_eq!(said(set::POWDER)[1..].to_vec(), THICK[1..].iter().map(|p| format!("{p}%")).collect::<Vec<_>>());
        // 5% is the default and the middle one, and all of an older file are still there.
        assert_eq!((THICK[usize::from(set::CHOICES[set::POWDER].default)], THICK[THICK.len() / 2]), (5, 5));
        assert!(["off", "5%", "10%", "15%", "20%"].iter().all(|old| set::CHOICES[set::POWDER].choices.contains(old)));
    }

    /// As long as snow is seen on a car that drives, some flies off, and none from a bare one.
    #[test]
    fn it_flies_off_as_long_as_there_is_snow() {
        assert!(strength(0.05, 1.0) > LEAST * 3.0 && strength(1.0, 1.0) == 1.0 && strength(0.3, 0.12) > LEAST);
        assert_eq!(strength(1.0, 0.0), 0.0);
        assert!((0..100).all(|i| strength(0.5, i as f32 / 100.0) <= strength(0.5, (i + 1) as f32 / 100.0)));
    }

    #[test]
    fn a_cloud_is_on_the_roof_and_goes_as_the_car() {
        let l = Losing { entity: 1, id: 1, sides: [[-1.0, -2.5, -0.5, 0.0], [1.0, 2.5, 1.0, 0.0]], speed: [10.0, 0.0], loses: 0.5, left: 1.0 };
        // It faces east.
        let (m, at) = ([[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]], [100.0, 200.0, 10.0]);
        let [roof, boot] = clouds(&l, (m, at), 0.7).unwrap();
        assert!((roof.at[0] - 99.75).abs() < 0.01 && (roof.at[1] - 200.0).abs() < 0.01 && (10.9..11.0).contains(&roof.at[2]));
        assert!((97.5..98.5).contains(&boot.at[0]) && boot.at[2] < roof.at[2]);
        // Turned by it, north becomes the way back.
        assert!((-roof.turn.sin() + 1.0).abs() < 1e-3 && roof.turn.cos().abs() < 1e-3);
        assert!(clouds(&l, ([m[0], m[1], [0.0, 0.0, -1.0]], [0.0; 3]), 0.7).is_none());
        assert!(clouds(&Losing { speed: [f32::NAN, 0.0], ..l }, (m, [0.0; 3]), 0.7).is_none());
        assert!(clouds(&l, (m, [f32::NAN, 0.0, 0.0]), 0.7).is_none());
    }

    /// Each of them is asked for once, one a frame and far under the ground, and stopped at once. Then the best is taken.
    #[test]
    fn the_best_the_game_has_is_taken() {
        // The helicopter's have no names here.
        let (all, rounds) = (EFFECTS.len() + AT_ONCE.len() - WHIRLED.len(), (EFFECTS.len() + AT_ONCE.len()) as u64);
        let has = |only: &[&'static str], frames: u64| {
            let (g, mut s) = (Game::default(), Shed::default());
            *g.only.borrow_mut() = Some(only.to_vec());
            let flakes: Vec<u8> = (0..frames).map(|i| s.step(&g, &[cloud(1, 0.5)], &NO, 1.0, 600_000 + i * 16)).collect();
            (g, s, flakes)
        };
        let (g, s, _) = has(&["wheel_fric_hard_dusty", "ent_col_falling_snow", "ent_amb_snow_roof_drifts"], rounds);
        assert_eq!((g.count(START_AT), g.count(STOP), s.runs.len()), (all, 3, 0));
        assert!(g.calls.borrow().iter().filter(|c| c.0 == START_AT).all(|c| f32::from_bits(c.1[2] as u32) == 3.0 - DEEP));
        assert_eq!(s.found.each_ref().map(Vec::len), [2, 1]);
        let (g, s, flakes) = has(&["wheel_fric_hard_dusty", "ent_col_falling_snow", "ent_amb_snow_roof_drifts"], rounds + 5);
        assert_eq!((g.last(START_AT)[0], s.runs.len(), flakes.last()), (joaat("ent_amb_snow_roof_drifts").into(), 1, Some(&powder::FALLEN)));
        assert!(s.like.iter().all(Vec::is_empty));
        // None of them: flakes. Nothing is started any more, and nobody asks again.
        let (g, s, flakes) = has(&[], rounds + 50);
        assert_eq!((g.count(START_AT), s.runs.len(), flakes.last()), (all, 0, Some(&(powder::FALLEN | powder::TRAIL))));
    }

    /// The band is used where the game has the effect for it, else the best it has.
    #[test]
    fn the_band_is_used_where_it_can_be() {
        let dust = EFFECTS.iter().position(|e| e.name == BAND).unwrap();
        let pick = |found: &[Found]| pick(found).map(|f| (f.of, f.band));
        assert_eq!([pick(&[found(0), found(dust)]), pick(&[found(4), found(9)]), pick(&[])], [Some((dust, true)), Some((4, false)), None]);
    }

    fn drives(speed: [f32; 2]) -> Losing {
        Losing { entity: 1, id: 7, sides: [[-0.95, -2.4, -0.5, 0.0], [0.95, 2.4, 0.85, 0.0]], speed, loses: 0.5, left: 1.0 }
    }
    const NORTH: ([[f32; 3]; 3], [f32; 3]) = ([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], [100.0, 200.0, 10.0]);
    fn moment(frame: u32, takes: f32) -> Moment {
        Moment { now: 50_000 + (frame as f32 * takes * 1000.0) as u64, frame, takes, flow: rotor::Flow { life: LIVES.0, rate: LIVES.1, metre: 4.6, seen: 0.17, sure: true } }
    }

    /// Where its particles come covers the edges' width and the way the car goes, close behind the edges, and never at even
    /// distances. The same frame gives the same.
    #[test]
    fn the_band_is_wide_and_uneven() {
        for (fast, takes) in [(10.0, 0.033), (10.0, 0.01), (20.0, 0.016), (35.0, 0.033), (35.0, 0.01)] {
            let l = drives([0.0, fast]);
            let before = 1.15 * 0.17 * LIVES.0 * fast;
            let (mut aside, mut along) = (Vec::new(), Vec::new());
            for i in 0..400u32 {
                let all = band(&l, NORTH, 0.7, &NEAREST, moment(i, takes)).unwrap();
                assert_eq!(all.len(), NEAREST.len());
                for c in &all {
                    // Behind the roof's front, no farther than its edge allows, and not below the car.
                    let (x, y, z) = (c.at[0] - 100.0, c.at[1] - 200.0 - before, c.at[2] - 10.0);
                    assert!(x.abs() < 1.05 && (-2.4 - 3.2..2.4).contains(&y) && (-0.4..1.35).contains(&z), "{fast} {} {x} {y} {z}", c.spot);
                    assert!((0.01..0.9).contains(&c.gust) && (0.4..2.6).contains(&c.scale) && c.turn.cos() < -0.99);
                }
                let roof = &all[2];
                aside.extend(all[..5].iter().map(|c| c.at[0] - 100.0));
                along.push(roof.at[1] + fast * takes * i as f32);
            }
            let (least, most) = (aside.iter().copied().fold(9.0, f32::min), aside.iter().copied().fold(-9.0, f32::max));
            assert!(least < -0.65 && most > 0.65, "{least} {most}");
            along.sort_by(f32::total_cmp);
            let gaps: Vec<f32> = along.windows(2).map(|w| w[1] - w[0]).collect();
            let mean = gaps.iter().sum::<f32>() / gaps.len() as f32;
            let off = (gaps.iter().map(|g| (g - mean).powi(2)).sum::<f32>() / gaps.len() as f32).sqrt();
            assert!(off > 0.2 * mean, "{fast} {takes}: {mean} {off}");
        }
        let two = [0, 1].map(|_| band(&drives([3.0, 20.0]), NORTH, 0.7, &NEAREST, moment(77, 0.016)).unwrap());
        assert!(two[0].iter().zip(&two[1]).all(|(a, b)| (a.at, a.scale, a.gust) == (b.at, b.scale, b.gust)));
    }

    /// All of a car's band together, its thickness and how many sources there are, is about as much as there is white on its
    /// top: it gets less with that all the way, without a step, and ends with it.
    #[test]
    fn the_band_goes_with_the_snow_that_is_seen() {
        for id in [7u32, 8, 1234, 99_999] {
            for sources in [&NEAREST[..], &NEXT, &BEYOND] {
                let all = |has: f32| {
                    let c = band(&Losing { id, left: has, ..drives([0.0, 15.0]) }, NORTH, strength(0.5, has), sources, moment(3, 0.016)).unwrap();
                    (c.iter().zip(sources).map(|(c, s)| c.strong * s.thick).sum::<f32>(), c.iter().filter(|c| c.strong >= LEAST).count())
                };
                let (full, many) = all(1.0);
                assert_eq!((all(0.0), many), ((0.0, 0), sources.len()));
                let part: Vec<f32> = (0..=200).map(|i| all(i as f32 / 200.0).0 / full).collect();
                assert!(part.windows(2).all(|w| w[0] <= w[1] && w[1] - w[0] < 0.04), "{part:?}");
                if sources.len() > 2 {
                    assert!((0.03..0.2).contains(&part[20]) && (0.12..0.42).contains(&part[50]) && (0.35..0.72).contains(&part[100]), "{id}: {} {} {}", part[20], part[50], part[100]);
                }
            }
        }
    }

    /// As many particles come from a source as its way in the game's rule makes of it, and what they cover is the same with
    /// any number of frames a second.
    #[test]
    fn the_band_is_as_thick_with_any_number_of_frames() {
        for fast in [8.0f32, 15.0, 30.0] {
            let of = |takes: f32| {
                let (many, flow) = ((6.0 / takes) as u32, moment(0, takes).flow);
                let frames: Vec<Vec<Cloud>> = (0..many).map(|i| band(&drives([0.0, fast]), NORTH, 1.0, &NEAREST, moment(i, takes)).unwrap()).collect();
                let one = |n: usize| {
                    // Each is moved on by the car's way, too.
                    let way: f32 = frames.windows(2).map(|w| {
                        let d = [0, 1, 2].map(|k| w[1][n].at[k] - w[0][n].at[k] + if k == 1 { fast * takes } else { 0.0 });
                        d[0].hypot(d[1]).hypot(d[2])
                    }).sum::<f32>() / (many - 1) as f32 / takes;
                    let (is, said) = (flow.metre * way + flow.rate - flow.metre * rotor::USUAL_SPEED, comes(&NEAREST[n], 0.95, fast, takes, flow));
                    assert!((0.8..1.25).contains(&(said / is)), "{fast} {takes} {n}: {said} for {is}");
                    is * frames.iter().map(|c| c[n].gust * c[n].scale.powi(2)).sum::<f32>() / many as f32
                };
                (0..NEAREST.len()).map(one).sum::<f32>()
            };
            let all = [1.0 / 30.0, 1.0 / 60.0, 1.0 / 90.0, 1.0 / 144.0].map(of);
            println!("{fast} m/s: {all:?}");
            assert!(all.iter().all(|v| (0.8..1.25).contains(&(v / all[1]))), "{fast}: {all:?}");
        }
    }

    /// On a van the snow leaves the roof at the back, on a saloon before the rear window.
    #[test]
    fn the_roof_ends_where_the_vehicle_is_as_high() {
        let of = |high: f32| {
            let l = Losing { sides: [[-1.0, -2.5, 0.0, 0.0], [1.0, 2.5, high, 0.0]], ..drives([0.0, 5.0]) };
            (0..100).map(|i| band(&l, NORTH, 0.7, &NEAREST[..1], moment(i, 0.01)).unwrap()[0].at[1] - 200.0).sum::<f32>() / 100.0
        };
        assert!((-1.3..-0.6).contains(&of(1.4)) && of(2.2) < -2.1, "{} {}", of(1.4), of(2.2));
    }

    #[test]
    fn the_band_ends_with_the_drive_and_has_bounds() {
        let of = |l: &Losing, pose| band(l, pose, 0.7, &NEAREST, moment(3, 0.016));
        for speed in [[0.0, 0.0], [0.5, 0.5], [f32::NAN, 9.0], [f32::INFINITY, 0.0], [0.0, -9.0]] {
            assert!(of(&drives(speed), NORTH).is_none(), "{speed:?}");
        }
        // Boxes that cannot be: nothing, or places that can be.
        for v in [0.0, -1.0, 1.0e9, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let l = Losing { sides: [[v; 4], [0.0; 4]], ..drives([0.0, 20.0]) };
            assert!(of(&l, NORTH).is_none_or(|all| all.iter().all(Cloud::is_good)));
        }
        assert!(of(&drives([0.0, 20.0]), (NORTH.0, [f32::NAN; 3])).is_none());
        for flow in [0.0, f32::NAN, 1.0e9] {
            let of = Moment { takes: flow, flow: rotor::Flow { life: flow, rate: flow, metre: flow, seen: flow, sure: true }, ..moment(1, 0.01) };
            assert!(band(&drives([0.0, 20.0]), NORTH, 0.7, &NEAREST, of).is_none_or(|all| all.iter().all(Cloud::is_good)));
        }
        // However many cars there are.
        for i in 0..MOST_CARS + 4 {
            let entity = 0x9_0000 + i * 0x1000;
            there(entity + 0x9C, i as u32);
            there(entity + 0x40, [[1.0f32, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [100.0, 200.0, 10.0, 0.0]]);
        }
        let cars = (0..MOST_CARS + 4).map(|i| Losing { entity: 0x9_0000 + i * 0x1000, id: i as u32, ..drives([0.0, 20.0]) }).collect();
        lies(1.0);
        tell(cars, 1_000);
        let all = wanted(1_010, 1.0, Some(moment(1, 0.016))).unwrap();
        tell(Vec::new(), 0);
        assert_eq!((all.len(), SOURCES), (SOURCES, 24));
        // One starts a frame, and those of another script's count as well.
        let (g, mut s) = (Game::default(), Shed { found: [vec![found(21)], Vec::new()], ..asked() });
        assert_eq!(EFFECTS[21].name, BAND);
        for i in 0..200u64 {
            *g.script.borrow_mut() = i / 40;
            s.step(&g, if i % 80 < 60 { &all } else { &[] }, &NO, 1.0, 10_000 + i * 16);
            assert!(s.runs.len() <= SOURCES && s.runs.len() + s.away.len() <= TOGETHER);
        }
    }

    /// How often the game is asked for something is bounded: a place for each source, and little more.
    #[test]
    fn the_band_does_not_ask_much() {
        let (g, mut s) = (Game::default(), Shed { found: [vec![found(21)], Vec::new()], ..asked() });
        let step = |s: &mut Shed, i: u32| {
            let of = moment(i, 0.016);
            s.step(&g, &band(&drives([0.0, 20.0]), NORTH, 0.7, &NEAREST, of).unwrap(), &NO, 1.0, of.now);
        };
        (0..200).for_each(|i| step(&mut s, i));
        assert_eq!((s.runs.len(), g.count(START_AT)), (NEAREST.len(), NEAREST.len()));
        let was = g.calls.borrow().len();
        (200..300).for_each(|i| step(&mut s, i));
        let each = (g.calls.borrow().len() - was) as f32 / 100.0;
        assert!((15.0..30.0).contains(&each), "{each}");
        let thick = f32::from_bits(g.last(SET_ALPHA)[1] as u32);
        assert!((0.01..0.6).contains(&thick), "{thick}");
    }

    /// The names are ones the maker's games have, written as there; none is asked for twice.
    #[test]
    fn the_names_are_all_different() {
        let names: std::collections::HashSet<u32> = EFFECTS.iter().chain(&AT_ONCE).map(|e| joaat(e.name)).collect();
        assert_eq!(names.len(), EFFECTS.len() + AT_ONCE.len());
        assert!(EFFECTS.iter().chain(&AT_ONCE).all(|e| e.size > 0.0 && (0.0..=1.0).contains(&e.thick) && (WHIRLED.contains(&e.name) || e.name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'))));
        assert_eq!((joaat("strength"), joaat("wind"), joaat("speed")), (0xFF1C_4627, 0x3536_9828, 0xF997_622B));
    }

    /// What falls off all at once is one cloud by itself, where the car is then.
    #[test]
    fn all_at_once_there_is_one_cloud() {
        let (g, mut s) = (Game::default(), Shed { found: [vec![found(0)], vec![Found { of: 1, name: joaat(AT_ONCE[1].name), ..found(0) }]], ..asked() });
        there(0x7000 + 0x9C, 5u32);
        there(0x7000 + 0x40, [[1.0f32, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [100.0, 200.0, 10.0, 0.0]]);
        let of = Falling { entity: 0x7000, id: 5, sides: [[-0.95, -2.5, -0.5, 0.0], [0.95, 2.5, 1.0, 0.0]], much: 1.0 };
        assert_eq!(s.step(&g, &[], &[of], 1.0, 10_000), powder::FALLEN);
        let once = g.last(ONCE_AT);
        assert_eq!((once.len(), once[0], g.count(START_AT)), (11, joaat(AT_ONCE[1].name).into(), 0));
        assert_eq!([once[1] as u32, (once[1] >> 32) as u32].map(f32::from_bits), [100.0, 200.0]);
        // One for all that comes off it in a moment, none for a little, nor of a car that is another by now.
        s.step(&g, &[], &[of, Falling { id: 6, ..of }], 1.0, 10_030);
        s.step(&g, &[], &[Falling { much: 0.05, ..of }], 1.0, 12_000);
        assert_eq!(g.count(ONCE_AT), 1);
        s.step(&g, &[], &[of], 1.0, 12_030);
        // Nor in a cutscene.
        *g.cutscene.borrow_mut() = true;
        assert_eq!((s.step(&g, &[], &[of], 1.0, 14_000), g.count(ONCE_AT)), (0, 2));
        // Told of twice in a moment it is there once for each, and nothing of long ago.
        FELL.lock().unwrap().clear();
        (falls_off(of, 1_000), falls_off(Falling { much: 0.0, ..of }, 1_000), falls_off(of, 1_100));
        assert_eq!(FELL.lock().unwrap().len(), 2);
        falls_off(of, 5_000);
        assert_eq!(std::mem::take(&mut *FELL.lock().unwrap()).len(), 1);
    }
}
