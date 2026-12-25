//! Snow seen to fly off a car while the wind of the drive takes it ([`super::tracks`] says
//! which cars lose some, and how fast).
//!
//! The cloud is one of the game's own effects, a fine white spray, made thin. It is started at a
//! place with the game's script natives, through ViceHook and from its script only, moved along
//! with the car each frame, and stopped when the car has no snow left, stands, is gone or far, the
//! option is off, or the game loads or plays a cutscene. The game answers 0 for an effect it does
//! not have, and leaves one alone that is no more: neither is a crash.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use super::{BASE, OURS, rd, rd_all, ticks, wr};
use crate::vh::Api;

/// How thick it is by the menu (%; the first is off).
const THICK: [u16; 5] = [0, 5, 10, 15, 20];

/// The effect: joaat of its name; its size, and how thick it is with all of the menu's 100 %.
const SPRAY: u64 = 0xC488_1C2F;
const SIZE: f32 = 0.2;
const ALPHA: f32 = 0.6;
/// What drives it (joaat of the name), and what that is from the least snow lost to the most.
const DRIVEN: [(u64, f32, f32); 8] = [
    (0x0F38_05B5, 0.5, 0.5),
    (0xD27A_C355, 0.3, 0.3),
    (0x96BE_ECA0, 0.6, 1.0),
    (0x89A8_58E5, 0.3, 1.0),
    (0xBCA9_72D6, 0.3, 1.0),
    (0xF997_622B, 0.3, 1.0),
    (0xE3FD_54C5, 0.2, 0.8),
    (0x6CE0_A51A, 0.2, 0.8),
];
/// How thick it is changes all that is in the air at once, so it goes no faster than this (of all
/// of it in a second): else it flickers with each small change of the car's speed.
const EASES: f32 = 0.6;

/// The cars with a cloud at most, those with a second one from the hood, and how near (m).
pub(super) const MOST_CARS: usize = 6;
const WITH_HOOD: usize = 2;
pub(super) const REACH: f32 = 60.0;
/// What the worker said is good for this long (ms).
const FRESH: u64 = 700;
/// Weaker than this none is started; one that runs ends at half of it.
const LEAST: f32 = 0.12;
/// Nor from a car with less than the first part of all the snow there can be: one with less looks
/// bare. From the second on there is enough for all of the cloud.
const SOME: f32 = 0.06;
const ENOUGH: f32 = 0.3;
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
    /// How much of its snow it still has (0 to 1).
    pub left: f32,
}

/// The worker's last word, and when it was said.
static TOLD: Mutex<(u64, Vec<Losing>)> = Mutex::new((0, Vec::new()));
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

// ------------------------------------------------------------------ the script's side

const USE_ASSET: u64 = 0x3DCB_22ED_5EF2_4F80; // (asset)
const HAS_ASSET: u64 = 0x6EC7_0A29_9A44_8D0D; // (asset)
const START_AT: u64 = 0x98DF_1D7A_C33C_D18C; // (name, place, turn, scale, 3 flips, 0, 0)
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
}

struct Runs {
    entity: usize,
    id: u32,
    spot: usize,
    handle: u64,
    /// How strong it is now, and what it was told last (that, thickness, size).
    strong: f32,
    told: [f32; 3],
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

/// The game's list of effects started by scripts: how many places it has, and the list (each place
/// 0x20 long, at +0x18 what stands there). Its effects: the number each place in the pool is at,
/// and the pool.
pub(super) const RVA_STARTED: [usize; 2] = [0x7BB_CC58, 0x7BB_CC60];
pub(super) const RVA_NUMBERS: usize = 0xA92_EA20;
pub(super) const RVA_POOL: usize = 0xA92_EA38;
pub(super) const EFFECT_SIZE: usize = 0x10A0;
const EFFECTS: usize = 512;
/// What a script's own have as their second word.
const BY_SCRIPT: u64 = 0x1000_0000;
/// The name of an effect, in its rule. In the effect: with this bit its drops leave no marks where
/// they hit. Effects its drops start get the bit from it.
pub(super) const RULE_NAME: usize = 0x230;
const NO_MARKS: (usize, u8) = (0x3BD, 0x40);
/// In the rule: 1 if all near such an effect is in its water (the byte after it says how), and is
/// wet from then on: the car it comes off, people beside the road.
const SOAKS: usize = 0x211;

fn ptr(at: usize) -> Option<usize> {
    rd::<usize>(at).filter(|&p| p > 0x10000)
}

/// The effect with this number, if that still is the one: its place in the pool, and how often another was there.
pub(super) fn effect_by(base: usize, id: u32) -> Option<usize> {
    let (place, number) = (id as usize & 0xFFFF, (id >> 16) as u16);
    if place >= EFFECTS || number == 0 || rd::<u16>(ptr(base + RVA_NUMBERS)? + place * 2)? != number {
        return None;
    }
    Some(ptr(base + RVA_POOL)? + place * EFFECT_SIZE)
}

/// The effect a handle stands for, if it is ours.
fn effect_of(base: usize, handle: i32) -> Option<usize> {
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
    (rd::<u32>(ptr(effect)? + RULE_NAME)? == SPRAY as u32).then_some(effect)
}

/// The spray is the game's for the water of a water cannon. Ours is to leave no wet marks.
/// From the script, right after the start and each time it is looked whether it is still there.
fn no_marks(effect: usize) -> bool {
    let at = effect + NO_MARKS.0;
    let Some(was) = rd::<u8>(at) else { return false };
    was & NO_MARKS.1 != 0 || wr::<u8>(at, was | NO_MARKS.1)
}

/// Nor is anything wet from it, as long as ours run: the rule is that of all of them. Which it is,
/// if it was told so now.
fn no_water(effect: usize) -> Option<usize> {
    let rule = rd::<usize>(effect)?;
    let [soaks, how] = rd::<[u8; 2]>(rule + SOAKS)?;
    (soaks == 1 && how <= 12 && wr::<u8>(rule + SOAKS, 0)).then_some(rule)
}

/// After the last of ours: as the game has it.
fn water_again(rule: usize) {
    if rd::<u32>(rule + RULE_NAME) == Some(SPRAY as u32) && rd::<u8>(rule + SOAKS) == Some(0) {
        wr::<u8>(rule + SOAKS, 1);
    }
}

#[derive(Default)]
struct Shed {
    over: bool,
    checked: bool,
    /// How often it did not start, how often it ended by itself, and when it is tried again.
    failed: u32,
    ended: u32,
    next: u64,
    /// Whether the log told that they run.
    said: bool,
    /// The last frame.
    then: u64,
    runs: Vec<Runs>,
    away: Vec<Away>,
    sent: u32,
    seen: u64,
    /// The rule that was told to wet nothing.
    dry: Option<usize>,
}

static SHED: Mutex<Option<Shed>> = Mutex::new(None);

/// Where the snow leaves a car: along its length from the back, and up from its floor.
const SPOTS: [[f32; 2]; 2] = [[0.45, 0.95], [0.8, 0.65]];

/// The clouds of a car now standing as `m` says (right, ahead, up) at `at`.
fn clouds(l: &Losing, m: [[f32; 4]; 3], at: [f32; 3], strong: f32) -> Option<[Cloud; 2]> {
    let [lo, hi] = l.sides;
    let fast = l.speed[0].hypot(l.speed[1]);
    if m[2][2] < 0.4 || fast.is_nan() || fast < 1.0 {
        return None; // on its side, or about to stand
    }
    let turn = (-l.speed[0]).atan2(l.speed[1]);
    let x = (lo[0] + hi[0]) * 0.5;
    let clouds = [0, 1].map(|spot| {
        let y = lo[1] + (hi[1] - lo[1]) * SPOTS[spot][0];
        let z = lo[2] + (hi[2] - lo[2]) * SPOTS[spot][1];
        let at = [0, 1, 2].map(|i| at[i] + m[0][i] * x + m[1][i] * y + m[2][i] * z);
        let scale = SIZE * ((hi[0] - lo[0]) / 1.9).clamp(0.5, 1.4);
        Cloud { entity: l.entity, id: l.id, spot, at, turn, scale, strong }
    });
    let good = |c: &Cloud| c.at[0].abs() < 2.0e4 && c.at[1].abs() < 2.0e4 && (-500.0..5000.0).contains(&c.at[2]) && c.turn.is_finite() && c.scale.is_finite();
    clouds.iter().all(good).then_some(clouds)
}

/// How strong a car's cloud is by how fast its snow goes and how much of all there can be it has: as
/// long as snow is seen on it, some is seen to fly off, and it ends as the snow does.
fn strength(loses: f32, has: f32) -> f32 {
    let enough = ((has - SOME) / (ENOUGH - SOME)).clamp(0.0, 1.0);
    enough * (WEAKEST + (1.0 - WEAKEST) * loses.clamp(0.0, 1.0))
}

/// The clouds there are to be: of the cars told of, if that is not old. None while the worker
/// just writes.
fn wanted(now: u64) -> Option<Vec<Cloud>> {
    let lies = f32::from_bits(LIES.load(Ordering::Relaxed)).clamp(0.0, 1.0);
    let on = [crate::settings::SNOW_CARS, crate::settings::POWDER].iter().all(|&i| crate::settings::value(i) != 0);
    if lies < SOME || !on {
        return Some(Vec::new());
    }
    let cars = {
        let told = TOLD.try_lock().ok()?;
        if now.saturating_sub(told.0) < FRESH { told.1.clone() } else { Vec::new() }
    };
    let mut to = Vec::new();
    for (i, l) in cars.iter().take(MOST_CARS).enumerate() {
        let strong = strength(l.loses, l.left * lies);
        // Its place as it is this frame, if it still is the same car.
        let pose = || (rd::<u32>(l.entity + 0x9C)? == l.id).then(|| rd::<[[f32; 4]; 4]>(l.entity + 0x40))?;
        if let Some([right, ahead, up, at]) = pose()
            && let Some(c) = clouds(l, [right, ahead, up], super::tracks::place(at), strong)
        {
            to.extend_from_slice(&c[..if i < WITH_HOOD { 2 } else { 1 }]);
        }
    }
    Some(to)
}

/// From the script, each frame.
pub(crate) fn frame(api: &Api) {
    if BASE.load(Ordering::Acquire) == 0 || !OURS.load(Ordering::Acquire) {
        return;
    }
    let Ok(mut shed) = SHED.try_lock() else { return };
    let shed = shed.get_or_insert_default();
    let (now, menu) = (ticks(), crate::settings::value(crate::settings::POWDER));
    if (!shed.over || !shed.away.is_empty())
        && let Some(to) = wanted(now)
    {
        shed.step(api, &to, menu, now);
    }
    if shed.runs.is_empty()
        && let Some(rule) = shed.dry.take()
    {
        water_again(rule);
    }
}

impl Shed {
    fn step(&mut self, n: &impl Natives, to: &[Cloud], menu: u8, now: u64) {
        let passed = now.saturating_sub(std::mem::replace(&mut self.then, now)).min(100) as f32 / 1000.0;
        // Without snow on the way off no native is called at all.
        if to.is_empty() && self.runs.is_empty() && self.away.is_empty() {
            return;
        }
        if !self.checked {
            self.checked = true;
            if let Some(id) = NEEDED.iter().find(|&&id| !n.has(id)) {
                self.over = true;
                tracing::warn!("snow off cars: the native {id:#018x} is not there; no snow is seen to fly off");
                return;
            }
        }
        let here = n.ask(THIS_THREAD, &[]) as u32;
        if here == 0 {
            return; // not in a script of the game's: it would have nobody to own the effect
        }
        self.clear_away(n, here, now);
        if self.over {
            return;
        }
        if [CUTSCENE, LOADING, FADED_OUT].iter().any(|&id| n.ask(id, &[]) as u8 != 0) {
            self.stop_all(n, here, now);
            return;
        }
        // Those that are not wanted any more, and those the game ended itself.
        let look = now.saturating_sub(self.seen) >= 500;
        if look {
            self.seen = now;
        }
        for r in std::mem::take(&mut self.runs) {
            let there = to.iter().any(|c| c.is(&r) && c.strong >= LEAST * 0.5);
            let gone = there && look && n.ask(EXISTS, &[r.handle]) as u8 == 0;
            // A script that ends takes its own with it: that is not for the effect.
            self.ended += u32::from(gone && r.owner == here);
            if there && !gone {
                self.runs.push(r);
            } else {
                self.let_go(n, r, here, now); // also lets go of it in the game's list
            }
        }
        if self.ended >= ENDS {
            self.stop_all(n, here, now);
            self.give_up("ends by itself each time");
            return;
        }
        let thick = ALPHA * f32::from(THICK[usize::from(menu).min(THICK.len() - 1)]) / 100.0;
        for r in &mut self.runs {
            let Some(c) = to.iter().find(|c| c.is(r)) else { continue };
            let (at, turn) = (vec3(c.at), vec3([0.0, 0.0, c.turn]));
            n.ask(SET_PLACE, &[r.handle, at[0], at[1], turn[0], turn[1]]);
            r.at = c.at;
            if look {
                let effect = effect_of(BASE.load(Ordering::Acquire), r.handle as i32);
                effect.map(no_marks);
                self.dry = effect.and_then(no_water).or(self.dry);
            }
            r.strong += (c.strong - r.strong).clamp(-EASES * passed, EASES * passed);
            r.tell(n, thick, c.scale);
        }
        // One new cloud a frame.
        let Some(c) = to.iter().find(|c| c.strong >= LEAST && !self.runs.iter().any(|r| c.is(r))) else { return };
        if now < self.next || self.away.len() >= AWAY {
            return;
        }
        n.ask(USE_ASSET, &[CORE]);
        let (at, turn, scale) = (vec3(c.at), vec3([0.0, 0.0, c.turn]), c.scale);
        let handle = n.ask(START_AT, &[SPRAY, at[0], at[1], turn[0], turn[1], f(scale), 0, 0, 0, 0, 0]) as i32;
        if handle <= 0 {
            // Too many effects at once, or not one the game has.
            self.failed += 1;
            self.next = now + AGAIN;
            if self.failed >= TRIES && self.runs.is_empty() {
                self.give_up("does not start");
            }
            return;
        }
        // It comes little by little, too.
        let mut r = Runs { entity: c.entity, id: c.id, spot: c.spot, handle: handle as u64, strong: 0.0, told: [f32::NAN; 3], owner: here, at: c.at };
        r.tell(n, thick, scale);
        let effect = effect_of(BASE.load(Ordering::Acquire), handle);
        let clean = effect.is_some_and(no_marks);
        self.dry = effect.and_then(no_water).or(self.dry);
        self.failed = 0;
        self.runs.push(r);
        if !std::mem::replace(&mut self.said, true) {
            let core = n.has(HAS_ASSET) && n.ask(HAS_ASSET, &[CORE]) as u8 != 0;
            tracing::info!("snow off cars: runs (core loaded {core}, leaves no marks {clean}, wets nothing {}, strength {:.2}, thick {thick:.2}, size {scale:.2}, at {:.1} {:.1} {:.1})", self.dry.is_some(), c.strong, c.at[0], c.at[1], c.at[2]);
        }
    }

    fn give_up(&mut self, why: &str) {
        self.over = true;
        tracing::warn!("snow off cars: the effect {why}; no snow is seen to fly off");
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
        let look = now.saturating_sub(self.seen) >= 500;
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
    fn is(&self, r: &Runs) -> bool {
        (self.entity, self.id, self.spot) == (r.entity, r.id, r.spot)
    }
}

impl Runs {
    /// Tells it how thick and large it is to be, and what drives it, if that is not what it was told.
    fn tell(&mut self, n: &impl Natives, thick: f32, scale: f32) {
        let to = [self.strong, thick, scale];
        if self.told.iter().zip(to).all(|(was, is)| (was - is).abs() < 0.001) {
            return;
        }
        self.told = to;
        n.ask(SET_SCALE, &[self.handle, f(scale)]);
        n.ask(SET_ALPHA, &[self.handle, f(thick * self.strong)]);
        n.ask(SET_COLOUR, &[self.handle, f(1.0), f(1.0), f(1.0)]);
        for (name, least, most) in DRIVEN {
            n.ask(SET_EVOLUTION, &[self.handle, name, f(least + (most - least) * self.strong)]);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// One of the menu's choices, 10 %.
    const MENU: u8 = 2;

    #[derive(Default)]
    struct Game {
        calls: RefCell<Vec<(u64, Vec<u64>)>>,
        has_not: RefCell<bool>,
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

    fn cloud(id: u32, strong: f32) -> Cloud {
        Cloud { entity: 5, id, spot: 0, at: [1.5, -2.0, 3.0], turn: 0.5, scale: 0.5, strong }
    }

    /// Ours is found by its handle among all that the game's scripts have started, and nobody else's is taken for it.
    #[test]
    fn a_handle_leads_to_its_effect() {
        use super::super::there;
        let (base, list, things, numbers, pool, rules) = (0x1_4000_0000usize, 0x2000_0000usize, 0x2010_0000usize, 0x2020_0000usize, 0x2030_0000usize, 0x2040_0000usize);
        there(base + RVA_STARTED[0], 8u32);
        there(base + RVA_STARTED[1], list);
        there(base + RVA_NUMBERS, numbers);
        there(base + RVA_POOL, pool);
        there(rules + RULE_NAME, SPRAY as u32);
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
        assert_eq!([101, 102, 103, 104, 105].map(|handle| effect_of(base, handle)), [None, None, Some(pool + 5 * EFFECT_SIZE), None, None]);
        // The list goes on where the game has let go of it.
        there(list + 5 * 0x20 + 0x18, 0u64);
        assert_eq!(effect_of(base, 103), None);
    }

    #[test]
    fn a_cloud_starts_follows_and_ends() {
        let (g, mut s) = (Game::default(), Shed::default());
        s.step(&g, &[], MENU, 0);
        assert!(g.calls.borrow().is_empty());
        s.step(&g, &[cloud(1, 0.5)], MENU, 10_000);
        let start = g.last(START_AT);
        assert_eq!((start.len(), start[0], g.count(USE_ASSET)), (11, SPRAY, 1));
        assert_eq!([start[1] as u32, (start[1] >> 32) as u32, start[2] as u32].map(f32::from_bits), [1.5, -2.0, 3.0]);
        assert_eq!((start[2] >> 32, start[4] >> 32, f32::from_bits(start[4] as u32)), (0, 0, 0.5));
        s.step(&g, &[cloud(1, 0.5)], MENU, 10_030);
        assert_eq!((g.count(START_AT), g.last(SET_PLACE)[0]), (1, 101));
        // Another car in the same place in memory: the old one ends, a new one starts.
        s.step(&g, &[cloud(2, 0.5)], MENU, 10_060);
        assert_eq!((g.last(STOP), g.count(START_AT), s.runs.len()), (vec![101], 2, 1));
        // The game ended it: it is started again.
        g.lost.borrow_mut().push(102);
        s.step(&g, &[cloud(2, 0.5)], MENU, 11_000);
        assert_eq!((g.count(STOP), g.count(START_AT)), (2, 3));
        // In a cutscene all end, and none starts.
        *g.cutscene.borrow_mut() = true;
        s.step(&g, &[cloud(2, 0.5)], MENU, 11_030);
        s.step(&g, &[cloud(2, 0.5)], MENU, 11_060);
        assert_eq!((g.last(STOP), g.count(START_AT), s.runs.len()), (vec![103], 3, 0));
        *g.cutscene.borrow_mut() = false;
        s.step(&g, &[cloud(2, 0.05)], MENU, 11_090);
        assert_eq!(g.count(START_AT), 3); // too weak
    }

    /// The game stops nothing for a script that did not start it: seen on parked cars as smoke
    /// that never ended.
    #[test]
    fn a_cloud_ends_also_when_ours_is_in_another_script_by_then() {
        let (g, mut s) = (Game::default(), Shed::default());
        s.step(&g, &[cloud(1, 0.5)], MENU, 10_000);
        assert_eq!((s.runs[0].handle, s.runs[0].owner), (101, 1));
        // The car stands: nothing is to be seen of it from that frame on.
        *g.script.borrow_mut() = 1;
        s.step(&g, &[], MENU, 10_030);
        assert_eq!((g.count(STOP), s.runs.len(), s.away.len()), (0, 0, 1));
        let to = g.last(SET_PLACE);
        assert_eq!((to[0], f32::from_bits(to[1] as u32), f32::from_bits(to[2] as u32)), (101, 1.5, 3.0 - DEEP));
        assert_eq!(g.last(SET_ALPHA), [101, 0]);
        // Back in its script it is stopped.
        s.step(&g, &[], MENU, 10_060);
        assert_eq!(g.count(STOP), 0);
        *g.script.borrow_mut() = 0;
        s.step(&g, &[], MENU, 10_090);
        assert_eq!((g.last(STOP), s.away.len(), g.count(REMOVE_NEAR)), (vec![101], 0, 0));
        // If ours does not come back to it, it is removed where it is, far down, and only once.
        s.step(&g, &[cloud(1, 0.5)], MENU, 20_000);
        *g.script.borrow_mut() = 7;
        (0..400).for_each(|i| s.step(&g, &[], MENU, 20_030 + i * 30));
        let at = g.last(REMOVE_NEAR);
        assert_eq!((g.count(STOP), g.count(REMOVE_NEAR), s.away.len()), (1, 1, 1));
        assert_eq!([at[0] as u32, (at[0] >> 32) as u32, at[1] as u32, at[2] as u32].map(f32::from_bits), [1.5, -2.0, 3.0 - DEEP, 2.0]);
        // Its place in the game's list it has until its script stops it, or ends.
        *g.script.borrow_mut() = 0;
        s.step(&g, &[], MENU, 33_000);
        assert_eq!((g.last(STOP), g.count(STOP), s.away.len()), (vec![102], 2, 0));
        s.step(&g, &[cloud(1, 0.5)], MENU, 34_000);
        *g.script.borrow_mut() = 7;
        s.step(&g, &[], MENU, 34_030);
        g.lost.borrow_mut().push(103);
        s.step(&g, &[], MENU, 35_000);
        assert_eq!((g.count(STOP), s.away.len()), (2, 0));
        // With nothing left to do the game is not asked anything.
        let calls = g.calls.borrow().len();
        s.step(&g, &[], MENU, 40_000);
        assert_eq!(g.calls.borrow().len(), calls);
    }

    /// However often a script of the game's ends, and its effects with it, the effect is not
    /// given up for that.
    #[test]
    fn scripts_that_end_do_not_use_an_effect_up() {
        let (g, mut s) = (Game::default(), Shed::default());
        for i in 0..u64::from(ENDS) * 2 {
            *g.script.borrow_mut() = i;
            s.step(&g, &[cloud(1, 0.5)], MENU, 10_000 + i * 1000);
            assert_eq!((s.runs.len(), s.ended, s.over), (1, 0, false));
            g.lost.borrow_mut().push(s.runs[0].handle);
        }
        assert!(s.away.len() <= 1);
    }

    #[test]
    fn one_that_does_not_start_is_given_up() {
        let (g, mut s) = (Game::default(), Shed::default());
        *g.has_not.borrow_mut() = true;
        (0..400).for_each(|i| if !s.over { s.step(&g, &[cloud(1, 0.5)], MENU, 10_000 + i * 30) });
        assert_eq!((s.over, s.runs.len(), g.count(START_AT)), (true, 0, TRIES as usize));
    }

    /// The speed a car is seen to have is never quite even. What is in the air all changes at once,
    /// so that must not be seen: it comes, and goes on, little by little.
    #[test]
    fn it_does_not_flicker() {
        let (g, mut s) = (Game::default(), Shed::default());
        let mut had = 0.0;
        for i in 0..600u64 {
            let strong = 0.6 + if i / 6 % 2 == 0 { 0.2 } else { -0.2 };
            s.step(&g, &[cloud(1, strong)], MENU, 10_000 + i * 16);
            let alpha = f32::from_bits(g.last(SET_ALPHA)[1] as u32);
            assert!((alpha - had).abs() < 0.003 && alpha <= ALPHA * 0.1, "{i}: {had} {alpha}");
            had = alpha;
        }
        assert!(had > 0.39 * ALPHA * 0.1 && g.count(START_AT) == 1);
        // As large all the time.
        assert!(g.calls.borrow().iter().filter(|c| c.0 == SET_SCALE).all(|c| f32::from_bits(c.1[1] as u32) == 0.5));
        assert_eq!([1, 2, 3].map(|i| f32::from_bits(g.last(SET_COLOUR)[i] as u32)), [1.0; 3]);
        s.step(&g, &[cloud(1, 0.6)], MENU, 19_590);
        // What the menu says is there at once.
        s.step(&g, &[cloud(1, 0.6)], 1, 19_600);
        let of = |id: u64| f32::from_bits(g.last(id)[1] as u32);
        assert!(of(SET_ALPHA) < ALPHA * 0.05 && of(SET_SCALE) == 0.5);
    }

    #[test]
    fn the_menu_says_what_is_meant() {
        use crate::settings as set;
        let said = |i: usize| set::CHOICES[i].choices.to_vec();
        assert_eq!(said(set::POWDER)[0], "off");
        assert_eq!(said(set::POWDER)[1..].to_vec(), THICK[1..].iter().map(|p| format!("{p}%")).collect::<Vec<_>>());
        assert_eq!(set::CHOICES[set::POWDER].default, 0); // off
    }

    /// As long as snow is seen on a car that drives, some flies off, and none from a bare one.
    #[test]
    fn it_flies_off_as_long_as_there_is_snow() {
        assert!(strength(0.05, 1.0) > LEAST * 3.0 && strength(1.0, 1.0) == 1.0 && strength(0.3, 0.12) > LEAST);
        assert_eq!((strength(1.0, 0.05), strength(1.0, 0.0)), (0.0, 0.0));
        assert!((0..100).all(|i| strength(0.5, i as f32 / 100.0) <= strength(0.5, (i + 1) as f32 / 100.0)));
    }

    #[test]
    fn a_cloud_is_on_the_roof_and_goes_as_the_car() {
        let l = Losing { entity: 1, id: 1, sides: [[-1.0, -2.5, -0.5, 0.0], [1.0, 2.5, 1.0, 0.0]], speed: [10.0, 0.0], loses: 0.5, left: 1.0 };
        // It faces east.
        let m = [[0.0, -1.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];
        let [roof, hood] = clouds(&l, m, [100.0, 200.0, 10.0], 0.7).unwrap();
        assert!((roof.at[0] - 99.75).abs() < 0.01 && (roof.at[1] - 200.0).abs() < 0.01 && (10.8..11.0).contains(&roof.at[2]));
        assert!(hood.at[0] > 101.0 && hood.at[2] < roof.at[2]);
        // Turned by it, north becomes the way the car goes.
        assert!((-roof.turn.sin() - 1.0).abs() < 1e-3 && roof.turn.cos().abs() < 1e-3);
        assert!(clouds(&l, [m[0], m[1], [0.0, 0.0, -1.0, 0.0]], [0.0; 3], 0.7).is_none());
        assert!(clouds(&Losing { speed: [f32::NAN, 0.0], ..l }, m, [0.0; 3], 0.7).is_none());
        assert!(clouds(&l, m, [f32::NAN, 0.0, 0.0], 0.7).is_none());
    }
}
