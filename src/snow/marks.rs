//! What else bares the ground: a car that stood for long or slides on its roof or side, a
//! helicopter low over it, explosions and fires. All read from the game's memory and never
//! written.

use std::collections::HashMap;

use super::super::{rd, rd_all};
use super::wind::{Gust, strength};
use super::{Line, RVA_SLOTS, RVA_SLOTS_PER, RVA_WHEELS, WHEEL_SLOT, Whose, high, stay};

const RVA_VEHICLES: usize = 0xABB_F820; // the table of the entities of the vehicle kind
const RVA_ALL_VEHICLES: usize = 0xABB_E8C8; // -> the first one, and at +8 their size
const RVA_BLASTS: usize = 0x764_5500; // 32 pointers to explosions
const RVA_BLAST_KINDS: usize = 0x99A_B9A0; // their kinds; +8 how many (u16)
const RVA_BLAST_OTHER: usize = 0x99A_BA00; // that of any other
/// How far an explosion reaches (m) whose size is not to be had.
const REACH: f32 = 5.0;
/// Two pools of fires: their entries, the bits of those in use, how many, and how large.
const FIRES: [(usize, usize, usize, usize, u32, usize); 2] =
    [(0xAB8_3ED0, 0xAB8_3ED8, 0xAB8_3EF0, 0x250, 0x80, 0), (0xAB8_3F00, 0xAB8_3F08, 0xAB8_3F20, 0x130, 0x800, 1)];
/// Under a vehicle that came over the snow lies what lay there before. One that stood where it was
/// first seen came before the snow, and the ground under it is bare, if it is no car at a red light:
/// that is known once there was nobody at its wheel so many times, asked this often (ms), else after
/// STOOD.
const STOOD: u64 = 45_000;
const EMPTY: u8 = 2;
const ASKS: u64 = 400;
/// Of so many vehicles it is kept that they came over the snow, those that drove last.
const CAME: usize = 1000;
/// Asked again this much later (ms) where the ground under it was not to be had.
const AGAIN: u64 = 15_000;
/// The snow is gone from this part of an explosion's reach, and between these (m).
const MELTED: f32 = 0.35;
const MELTED_FROM: f32 = 0.5;
const MELTED_TO: f32 = 3.5;
/// How far from the camera explosions, fires and helicopters count (m), and how often fires are
/// looked for (ms).
pub(super) const FAR: f32 = 200.0;
const LOOK: u64 = 500;

/// The slot of a vehicle's engine: how many propellers (+0xEC), and where they are (+0xF0),
/// each with its speed (+0x34) and the most it has (+0x70).
const SLOT_ENGINE: usize = 0x12;
const HELICOPTER: u8 = 5;
/// Helicopters, and what else has no wheels, are looked for this often (ms); of the others those
/// this near the camera (m) are told of.
const FINDS: u64 = 2000;
const CLOSE_BY: f32 = 15.0;
/// The same for the player's own, as his camera is farther behind a long one.
const HIS: f32 = 30.0;
/// No vehicle's box is wider than this (m); a helicopter's is if its rotor is in it, and then so much
/// of it is taken, which has its body and its tail plane in it.
const WIDEST: f32 = 5.0;
const BODY: f32 = 3.2;
/// The wind of helicopters is worked out this often (ms).
const GUST: u64 = 25;
/// The ground it last knew counts for a helicopter this far from there (m).
const KNOWN: f32 = 80.0;
const UNSEEN: f32 = 6.0;
/// The game looks down from the rotor, so what it finds is no farther from there than this (m), to the side
/// and down; nor is it much higher than the helicopter's middle.
const ASIDE: f32 = 60.0;
const DOWN: std::ops::Range<f32> = -4.0..150.0;
/// A lamp, a wall or a tree passed over is no ground: another height than before, by more than this (m),
/// counts once it was there for so long (ms).
const ANOTHER: f32 = 1.5;
const LASTS: u64 = 150;
/// It is still under the helicopter if it is no older than this (ms).
const STILL: u64 = 100;
/// The ground's height is kept for squares of this size (m).
const PATCH: f32 = 4.0;
/// A car on its roof or side: its up points no higher than this; it slides when it is this
/// near the ground and rises or falls no faster than this (m, m/s).
const OVER: f32 = 0.35;
const TOUCHES: f32 = 0.7;
const LEVEL: f32 = 1.5;

pub(super) type Box3 = [[f32; 4]; 2];

struct Slide {
    sides: Box3,
    /// Where it touched at the last look: the middle, and its height.
    last: Option<([f32; 2], f32, u64)>,
}

pub(super) struct Heli {
    entity: usize,
    engine: usize,
    /// The ground below it as last known by what stood there, and as the game last found it.
    ground: Option<[f32; 3]>,
    found: Option<[f32; 3]>,
    /// The height it goes by, since when (ms) the game finds another one, and that.
    level: Option<(f32, Option<(u64, f32)>)>,
}

struct Vehicle {
    /// Which one it is, as another may have its set of wheels next.
    id: Option<u32>,
    since: u64,
    seen: u64,
    /// Whether it stands where it was first seen, and never rolled while the snow lay.
    before: bool,
    /// Of one first seen standing: how often nobody was at its wheel, and when to look again.
    empty: u8,
    asked: u64,
    /// The ground under it, once it stood for long.
    under: Option<Line>,
    /// Who left it here.
    whose: Whose,
}

/// The ground under a vehicle as it goes: while snow falls it is covered from then on, as what is old in
/// the pictures.
fn left(l: Line, snowing: bool, now: u64) -> Line {
    Line { at: now.saturating_sub(if snowing { stay(l.whose) / 2 } else { 0 }).max(1), ..l }
}

#[derive(Default)]
pub(super) struct Marks {
    vehicles: HashMap<usize, Vehicle>,
    /// Those that rolled while the snow lay, by which one they are, and when last: such a one may be out of
    /// sight for a while and stand there again.
    came: HashMap<u32, u64>,
    /// The explosions seen, with when they began, and the fires with when they were drawn.
    blasts: HashMap<usize, u32>,
    fires: HashMap<(usize, u32), u64>,
    next: u64,
    slides: HashMap<usize, Slide>,
    pub(super) helis: HashMap<usize, Heli>,
    next_helis: u64,
    next_find: u64,
    ground: HashMap<[i32; 2], f32>,
    /// For the tests: of the helicopter whose rotor turns fastest that, how high it is over the ground by
    /// what stood there and by what the game found, and how long ago it did (ms).
    #[cfg(test)]
    heli: (f32, Option<f32>, Option<f32>, Option<u64>),
}

fn place_of(entity: usize) -> Option<[f32; 3]> {
    Some(super::feet::place(rd::<[f32; 4]>(entity + 0x70)?)).filter(|p| p.iter().all(|v| v.is_finite()))
}

fn ptr(at: usize) -> Option<usize> {
    rd::<usize>(at).filter(|&p| p > 0x10000)
}

/// Which vehicle has a set of wheels.
fn id_of(set: usize) -> Option<u32> {
    rd::<u32>((ptr(set + 8)? & !0xF) + 0x9C)
}

/// The vehicle of a wheels' set.
pub(super) fn entity_of(set: usize) -> Option<usize> {
    Some(ptr(set + 8)? & !0xF)
}

/// The vehicle of a wheels' set, and its box about its own middle.
fn sides_of(base: usize, set: usize) -> Option<(usize, Box3)> {
    let entity = entity_of(set)?;
    Some((entity, box_if(base, entity, fits)?))
}

/// The box of any vehicle about its own middle; of a helicopter without its rotor.
pub(super) fn box_of(base: usize, entity: usize) -> Option<Box3> {
    if flies(entity) { box_if(base, entity, |b| fits(without_rotor(b))) } else { box_if(base, entity, fits) }
}

fn flies(entity: usize) -> bool {
    rd::<u8>(entity + 0xFA) == Some(HELICOPTER)
}

/// A box that can be a vehicle's.
fn fits(b: Box3) -> Option<Box3> {
    let long = [b[1][0] - b[0][0], b[1][1] - b[0][1]];
    (long[0] > 0.5 && long[0] < WIDEST && long[1] > 1.0 && long[1] < 25.0).then_some(b)
}

/// A box too wide without what is far off its middle to both sides.
fn without_rotor([mut lo, mut hi]: Box3) -> Box3 {
    if hi[0] - lo[0] >= WIDEST {
        let mid = (lo[0] + hi[0]) * 0.5;
        (lo[0], hi[0]) = (mid - BODY * 0.5, mid + BODY * 0.5);
    }
    [lo, hi]
}

/// The first of a vehicle's two boxes that is `good`.
fn box_if(base: usize, entity: usize, good: impl Fn(Box3) -> Option<Box3>) -> Option<Box3> {
    let id = rd::<u32>(entity + 0x9C)?;
    if rd::<u8>(entity + 0x30)? != 2 || id >> 17 & 31 != 2 {
        return None;
    }
    let own = || {
        let table = base + RVA_VEHICLES;
        let slot = usize::from(rd::<u8>(table + 0x4A)?);
        let i = rd::<u16>(ptr(table + 0x20)? + ((id & 0x1FFFF) as usize * rd::<u32>(table + 0x14)? as usize + slot) * 2)?;
        let [first, size] = rd::<[usize; 2]>(ptr(table + 0x30)? + slot * 0x10)?;
        (slot != 0xFF && i != 0xFFFF && size < 1 << 20).then(|| rd::<Box3>(first + usize::from(i) * size + 0x20))?.and_then(&good)
    };
    own().or_else(|| rd::<Box3>(ptr(entity + 0x20)? + 0x30).and_then(&good))
}

fn ground_under(base: usize, set: usize, ground: f32) -> Option<Line> {
    let (entity, mut sides) = sides_of(base, set)?;
    let [right, ahead, up, at] = rd::<[[f32; 4]; 4]>(entity + 0x40)?;
    let at = super::feet::place(at);
    about_wheels(&mut sides, &super::on_ground(set), right, ahead, at);
    under(sides, right, ahead, up, at, ground)
}

/// Of a box what is about its wheels: the arm of a digger is no roof, nor is a long nose.
fn about_wheels(sides: &mut Box3, wheels: &[[f32; 2]], right: [f32; 4], ahead: [f32; 4], at: [f32; 3]) {
    if wheels.len() < 3 {
        return;
    }
    for (k, axis, more) in [(0, right, BESIDE), (1, ahead, BEYOND)] {
        let off = |w: &[f32; 2]| (w[0] - at[0]) * axis[0] + (w[1] - at[1]) * axis[1];
        let [lo, hi] = [wheels.iter().map(off).fold(f32::MAX, f32::min) - more, wheels.iter().map(off).fold(f32::MIN, f32::max) + more];
        if lo < sides[1][k] && hi > sides[0][k] {
            (sides[0][k], sides[1][k]) = (sides[0][k].max(lo), sides[1][k].min(hi));
        }
    }
}

/// A box no wider than this (m) is a bike's: it keeps no snow off but where it stands, so it has
/// a strip as narrow as this to each side.
const BIKE: f32 = 1.1;
const BIKE_HALF: f32 = 0.1;

/// The bare ground under a vehicle ends so far inside its box (m): what looks out from under it on snow all about
/// is seen as a stain.
const INSIDE: f32 = 0.5;
/// A body reaches so far beside its wheels' middles and beyond them (m), or farther.
const BESIDE: f32 = 0.15;
const BEYOND: f32 = 0.8;

/// The line that bares a box's ground: along its length, as wide as it is, less a little.
/// `ground`: how high its wheels stand.
fn under(sides: [[f32; 4]; 2], right: [f32; 4], ahead: [f32; 4], up: [f32; 4], at: [f32; 3], ground: f32) -> Option<Line> {
    if up[2] < 0.8 {
        return None;
    }
    let wide = sides[1][0] - sides[0][0];
    let half = if wide < BIKE { BIKE_HALF } else { (wide * 0.5 - INSIDE).clamp(0.2, 1.4) };
    let mid = (sides[0][0] + sides[1][0]) * 0.5;
    let to = |y: f32| [at[0] + right[0] * mid + ahead[0] * y, at[1] + right[1] * mid + ahead[1] * y];
    let (back, front) = (sides[0][1] + half + INSIDE, sides[1][1] - half - INSIDE);
    let ends = [back.min(front), front.max(back)];
    let l = Line { a: to(ends[0]), b: to(ends[1]), at: 0, half, z: ends.map(|y| high(ground + ahead[2] * y)), whose: Whose::Others, pressed: false, pass: 0, tread: [0; 2] };
    l.a.iter().chain(&l.b).all(|v| v.is_finite()).then_some(l)
}

/// Where a box touches the ground, turned as `m` says and at `at`: the middle of its lowest
/// corners, their height, and how far they reach to the sides of a way `d` (m).
fn touching(sides: Box3, m: [[f32; 4]; 3], at: [f32; 3], d: [f32; 2]) -> ([f32; 2], f32, f32) {
    let corners: [[f32; 3]; 8] = std::array::from_fn(|i| {
        // The body is rounder than its box.
        let p: [f32; 3] = std::array::from_fn(|k| sides[i >> k & 1][k] * if k == 2 { 1.0 } else { 0.85 });
        std::array::from_fn(|k| at[k] + m[0][k] * p[0] + m[1][k] * p[1] + m[2][k] * p[2])
    });
    let low = corners.iter().map(|c| c[2]).fold(f32::MAX, f32::min);
    let down: Vec<&[f32; 3]> = corners.iter().filter(|c| c[2] < low + 0.3).collect();
    let mid: [f32; 2] = std::array::from_fn(|k| down.iter().map(|c| c[k]).sum::<f32>() / down.len() as f32);
    let wide = down.iter().map(|c| ((c[0] - mid[0]) * d[1] - (c[1] - mid[1]) * d[0]).abs()).fold(0.0, f32::max);
    (mid, low, wide)
}

/// Where the snow melted: a middle and some smaller spots about it, so it is no circle.
fn melted(at: [f32; 2], z: f32, r: f32, when: u64, seed: u32) -> Vec<Line> {
    let spot = |p: [f32; 2], half: f32| Line { a: p, b: p, at: when, half: -half, z: [high(z); 2], whose: Whose::Nobody, pressed: false, pass: 0, tread: [0; 2] };
    let mut out = vec![spot(at, r * 0.75)];
    let mut n = seed | 1;
    for i in 0..7 {
        n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let (turn, far) = (i as f32 * 0.9 + (n >> 24) as f32 / 400.0, 0.55 + (n >> 16 & 0xFF) as f32 / 700.0);
        out.push(spot([at[0] + turn.cos() * r * far, at[1] + turn.sin() * r * far], r * (0.25 + (n >> 8 & 0xFF) as f32 / 1200.0)));
    }
    out
}

impl Heli {
    /// The ground's height to go by, where the game finds it at `z`.
    fn level(&mut self, z: f32, now: u64) -> f32 {
        let same = |a: f32| (a - z).abs() < ANOTHER;
        let is = match self.level {
            Some((was, other)) if !same(was) => match other.filter(|o| same(o.1)) {
                Some((since, _)) if now.saturating_sub(since) >= LASTS => (z, None),
                Some((since, _)) => (was, Some((since, z))),
                None => (was, Some((now, z))),
            },
            _ => (z, None),
        };
        self.level = Some(is);
        is.0
    }
}

impl Marks {
    pub(super) fn clear(&mut self) {
        self.vehicles.clear();
        self.came.clear();
        self.fires.clear();
        self.slides.clear();
        self.helis.clear();
        self.next_find = 0;
    }

    /// The ground is this high here.
    pub(super) fn at_ground(&mut self, p: [f32; 3]) {
        if self.ground.len() > 40_000 {
            self.ground.clear();
        }
        self.ground.insert([p[0], p[1]].map(|v| (v / PATCH).floor() as i32), p[2]);
    }

    /// The ground's height about here, as far as it is known: the nearest to `z`.
    fn ground_near(&self, p: [f32; 2], z: f32, squares: i32) -> Option<f32> {
        let at = p.map(|v| (v / PATCH).floor() as i32);
        let all = (-squares..=squares).flat_map(|x| (-squares..=squares).map(move |y| [at[0] + x, at[1] + y]));
        all.filter_map(|c| self.ground.get(&c).copied()).min_by(|a, b| (a - z).abs().total_cmp(&(b - z).abs()))
    }

    /// A vehicle with no wheel on the ground: the line its roof or side drew.
    pub(super) fn slide(&mut self, base: usize, set: usize, now: u64, whose: Whose) -> Option<Line> {
        let entity = ptr(set + 8)? & !0xF;
        let m = rd::<[[f32; 4]; 4]>(entity + 0x40)?;
        if !m[2][2].is_finite() || m[2][2] > OVER {
            self.slides.remove(&set);
            return None;
        }
        if !self.slides.contains_key(&set) {
            let sides = sides_of(base, set)?.1;
            self.slides.insert(set, Slide { sides, last: None });
        }
        let (at, turned) = (super::feet::place(m[3]), [m[0], m[1], m[2]]);
        let s = self.slides.get(&set)?;
        let (sides, last) = (s.sides, s.last);
        let (mid, low, _) = touching(sides, turned, at, [1.0, 0.0]);
        let Some((from, was, when)) = last else {
            self.slides.get_mut(&set)?.last = Some((mid, low, now));
            return None;
        };
        let took = now.saturating_sub(when) as f32 / 1000.0;
        if took < 0.04 {
            return None;
        }
        self.slides.get_mut(&set)?.last = Some((mid, low, now));
        let by = [mid[0] - from[0], mid[1] - from[1]];
        let far = by[0].hypot(by[1]);
        let down = self.ground_near(mid, low, 2).map_or((low - was).abs() / took < LEVEL * 0.3, |z| (low - z).abs() < TOUCHES);
        if took > 0.5 || !(0.03..8.0).contains(&far) || !down || (low - was).abs() / took > LEVEL {
            return None;
        }
        let (_, _, wide) = touching(sides, turned, at, [by[0] / far, by[1] / far]);
        Some(Line { a: from, b: mid, at: now, half: wide.clamp(0.12, 1.3), z: [high(was), high(low)], whose, pressed: false, pass: 0, tread: [0; 2] })
    }

    /// The wind of the helicopters low over the ground. `below`: what the game itself just found under the
    /// rotor of a vehicle (by its number), and how long ago (ms): it knows any ground, and roofs.
    pub(super) fn blow(&mut self, reach: f32, now: u64, below: impl Fn(u32) -> Option<([f32; 3], u64)>) -> Vec<Gust> {
        let mut out = Vec::new();
        if reach <= 0.0 || now < self.next_helis {
            return out;
        }
        let passed = (now + GUST - self.next_helis).min(200) as f32 / 1000.0;
        self.next_helis = now + GUST;
        #[cfg(test)]
        {
            self.heli = Default::default();
        }
        let mut helis = std::mem::take(&mut self.helis);
        for h in helis.values_mut() {
            let mut one = || {
                let [count, _] = rd::<[u32; 2]>(h.engine + 0xEC)?;
                let all = ptr(h.engine + 0xF0).filter(|_| (1..=8).contains(&count))?;
                let turns = (0..count as usize)
                    .filter_map(|i| Some(rd::<f32>(all + i * 0x120 + 0x34)? / rd::<f32>(all + i * 0x120 + 0x70).filter(|m| *m > 0.0)?))
                    .fold(0.0f32, f32::max)
                    .min(1.0);
                let at = place_of(h.entity)?;
                let off = |p: &[f32; 3]| (p[0] - at[0]).hypot(p[1] - at[1]);
                if let Some(z) = self.ground_near([at[0], at[1]], at[2], 3) {
                    h.ground = Some([at[0], at[1], z]);
                }
                let game = rd::<u32>(h.entity + 0x9C).and_then(&below).filter(|(p, _)| off(p) < ASIDE && DOWN.contains(&(at[2] - p[2])));
                #[cfg(test)]
                if turns >= self.heli.0 {
                    let known = h.ground.filter(|g| off(g) < KNOWN).map(|g| at[2] - g[2]);
                    self.heli = (turns, known, game.map(|g| at[2] - g.0[2]), game.map(|g| g.1));
                }
                let (mid, high) = match game {
                    Some((p, old)) => {
                        let z = h.level(p[2], now);
                        h.found = Some([p[0], p[1], z]);
                        // The wind goes along the rotor's axis, so there; it may have flown on since.
                        (if old < STILL { [p[0], p[1]] } else { [at[0], at[1]] }, at[2] - z)
                    }
                    None => {
                        h.level = None;
                        let near = [h.ground, h.found].into_iter().flatten().filter(|g| off(g) < KNOWN).min_by(|a, b| off(a).total_cmp(&off(b)));
                        let high = at[2] - near?[2];
                        // Lower than any ground known here: over ground not seen yet.
                        ([at[0], at[1]], if high < -1.0 { UNSEEN } else { high })
                    }
                };
                out.extend(Some(Gust { mid, by: h.entity, z: at[2] - high, wind: strength(turns, high, reach), passed, now }).filter(Gust::blows));
                Some(())
            };
            one();
        }
        self.helis = helis;
        out
    }

    /// Now and then: the helicopters about, whose wind it may be, and of the other vehicles without
    /// wheels those close to the camera, and the player's (0: he has none). Each with whether it is a
    /// helicopter.
    pub(super) fn find(&mut self, base: usize, cam: [f32; 3], own: usize, now: u64) -> Vec<(usize, bool)> {
        if now < self.next_find {
            return Vec::new();
        }
        self.next_find = now + FINDS;
        self.look_about(base, cam, own).unwrap_or_default()
    }

    fn look_about(&mut self, base: usize, cam: [f32; 3], own: usize) -> Option<Vec<(usize, bool)>> {
        let (per, slots, pools) = (rd::<u32>(base + RVA_SLOTS_PER)? as usize, ptr(base + RVA_SLOTS)?, ptr(base + RVA_WHEELS)?);
        let all = rd::<[usize; 2]>(rd::<usize>(base + RVA_ALL_VEHICLES)?)?;
        let ([first, size], [sets, set]) = (rd::<[usize; 2]>(pools + SLOT_ENGINE * 0x10)?, rd::<[usize; 2]>(pools + WHEEL_SLOT * 0x10)?);
        let each = all[1] & 0xFFFF_FFFF;
        if !(WHEEL_SLOT + 1..=4096).contains(&per) || each == 0 || [each, size, set].iter().any(|s| *s > 1 << 20) {
            return None;
        }
        let mut rows = super::rows_of(base).min(4096);
        let mut slot = vec![0xFFFFu16; rows * per];
        while rows >= 32 && !rd_all(slots, &mut slot[..rows * per]) {
            rows /= 2;
        }
        let mut found = Vec::new();
        for (n, parts) in slot[..rows * per].chunks_exact(per).enumerate().filter(|(_, parts)| parts.iter().any(|p| *p != 0xFFFF)) {
            let entity = all[0] + n * each;
            let is = || rd::<u8>(entity + 0x30) == Some(2) && rd::<u32>(entity + 0x9C).is_some_and(|id| id as usize & 0x1FFFF == n);
            let Some(p) = place_of(entity) else { continue };
            let off = (p[0] - cam[0]).hypot(p[1] - cam[1]);
            let (engine, wheels) = (parts[SLOT_ENGINE], parts[WHEEL_SLOT]);
            if engine != 0xFFFF && off < FAR && flies(entity) && is() {
                found.push((entity, true));
                let engine = first + usize::from(engine) * size;
                self.helis.entry(entity).or_insert(Heli { entity, engine, ground: None, found: None, level: None }).engine = engine;
            } else if off.hypot(p[2] - cam[2]) < if entity == own { HIS } else { CLOSE_BY } && !flies(entity) && is() {
                // It may have a set with none in it.
                let rolls = wheels != 0xFFFF && rd::<u32>(sets + usize::from(wheels) * set + 0x94) != Some(0);
                found.extend((!rolls).then_some((entity, false)));
            }
        }
        self.helis.retain(|e, _| found.contains(&(*e, true)));
        Some(found)
    }

    /// The ground under the vehicles that stand now.
    pub(super) fn under(&self) -> impl Iterator<Item = Line> + '_ {
        self.vehicles.values().filter_map(|v| v.under)
    }

    /// A vehicle looked at, by its wheels' set, whether it rolled, how high they stand, whose it is now, and whether
    /// nobody is at its wheel. A line to draw now (not kept), or to keep, as it drove away.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn vehicle(&mut self, base: usize, set: usize, rolled: bool, ground: f32, snowing: bool, now: u64, whose: Whose, empty: impl FnOnce() -> bool) -> Option<Line> {
        let came = &mut self.came;
        let v = self.vehicles.entry(set).or_insert_with(|| {
            let id = id_of(set);
            Vehicle { id, since: now, seen: now, before: id.is_none_or(|id| !came.contains_key(&id)), empty: 0, asked: now, under: None, whose }
        });
        v.seen = now;
        if rolled {
            // The player's if he left it here, and if he is the one who drives away.
            let by = std::mem::replace(&mut v.whose, whose).max(whose);
            (v.since, v.before) = (now, false);
            if let Some(id) = v.id {
                came.insert(id, now);
                if came.len() > CAME * 2 {
                    let mut when: Vec<u64> = came.values().copied().collect();
                    let from = *when.select_nth_unstable(CAME).1;
                    came.retain(|_, at| *at >= from);
                }
            }
            return v.under.take().map(|l| left(Line { whose: by, ..l }, snowing, now));
        }
        let stood = now.saturating_sub(v.since) >= STOOD;
        if v.before && v.under.is_none() && !stood && now.saturating_sub(v.asked) >= ASKS {
            v.asked = now;
            v.empty = if empty() { v.empty + 1 } else { 0 };
        }
        // One that was there before it was seen, with nobody in it, is parked, and was before the snow.
        let parked = v.before && v.empty >= EMPTY;
        if v.under.is_some() || !(parked || stood && v.before) {
            return None;
        }
        v.under = ground_under(base, set, ground);
        if v.under.is_none() {
            v.since = now.saturating_sub(STOOD - AGAIN); // not now
            (v.empty, v.asked) = (0, now + AGAIN);
        }
        v.under
    }

    /// It is at another place all at once (`jumped`), or another one may have its set of wheels now,
    /// as the game gives the one let go of last out first: what stands there is first seen there. Gives
    /// the ground under the one before: that never drove off, so it is as white again as all about it.
    pub(super) fn elsewhere(&mut self, set: usize, jumped: bool) -> Option<Line> {
        if !jumped && self.vehicles.get(&set)?.id == id_of(set) {
            return None;
        }
        self.vehicles.remove(&set)?.under
    }

    /// Without the vehicles gone from here: the ground under them, and whether it is to be kept. It is if
    /// the vehicle is still about, no more than `reach` from the camera, but not on its wheels, as something
    /// lifted it or blew it up. Else the game took it away, or will while he is far off, and puts another one
    /// there or none by the time he is back: then nothing is to tell of it.
    pub(super) fn gone(&mut self, cam: [f32; 3], reach: f32, snowing: bool, now: u64) -> Vec<(Line, bool)> {
        let mut out = Vec::new();
        self.vehicles.retain(|&set, v| {
            let there = now.saturating_sub(v.seen) < 2000;
            if let Some(l) = v.under.filter(|_| !there) {
                let about = |p: [f32; 3]| (p[0] - cam[0]).hypot(p[1] - cam[1]) < reach;
                let keep = v.id.is_some() && v.id == id_of(set) && entity_of(set).and_then(place_of).is_some_and(about);
                out.push(if keep { (left(Line { whose: v.whose, ..l }, snowing, now), true) } else { (l, false) });
            }
            there
        });
        out
    }

    /// What new explosions and fires melted.
    pub(super) fn melt(&mut self, base: usize, cam: [f32; 3], now: u64) -> Vec<Line> {
        let mut out = Vec::new();
        let near = |p: &[f32; 3]| {
            p.iter().all(|v| v.is_finite()) && (p[0] - cam[0]).hypot(p[1] - cam[1]) < FAR && (p[2] - cam[2]).abs() < 40.0
        };
        let stay = stay(Whose::Nobody);
        let Some(blasts) = rd::<[usize; 32]>(base + RVA_BLASTS) else { return out };
        self.blasts.retain(|at, _| blasts.contains(at));
        for (i, &e) in blasts.iter().enumerate().filter(|(_, e)| **e > 0x10000) {
            let mut one = || {
                let (kind, began) = (rd::<u32>(e)?, rd::<u32>(e + 0x1A68)?);
                if self.blasts.get(&e) == Some(&began) {
                    return None;
                }
                let at = rd::<[f32; 3]>(e + 0x60)?;
                // A kind that is not in the table has the game's own fallback.
                let known = kind < u32::from(rd::<u16>(base + RVA_BLAST_KINDS + 8)?);
                let of = if known { ptr(base + RVA_BLAST_KINDS)? + kind as usize * 0xC0 } else { base + RVA_BLAST_OTHER };
                let (size, by) = (rd::<[f32; 2]>(of + 0x20)?, [rd::<f32>(e + 0x10EC)?, rd::<f32>(e + 0x10F4)?]);
                let whole = by[0] * by[1] * size[0].max(size[1]);
                let reach = if (0.1..100.0).contains(&whole) { whole } else { REACH };
                // Still the same one, read whole.
                if rd::<usize>(base + RVA_BLASTS + i * 8)? != e {
                    return None;
                }
                let wait = rd::<i32>(e + 0x111C)?;
                // One with a delay goes off later.
                if wait > 0 || !near(&at) {
                    return None;
                }
                self.blasts.insert(e, began);
                let r = (reach * MELTED).clamp(MELTED_FROM, MELTED_TO);
                // It goes off a little over the ground. High over it nothing melts: else that would be a
                // road above the one below, and take the tracks away there.
                let z = match self.ground_near([at[0], at[1]], at[2], 1) {
                    Some(z) if at[2] - z >= 2.5 => return None,
                    Some(z) if at[2] - z >= -0.5 => z,
                    _ => at[2],
                };
                out.extend(melted([at[0], at[1]], z, r, now, began));
                Some(())
            };
            one();
        }
        if now < self.next {
            return out;
        }
        self.next = now + LOOK;
        self.fires.retain(|_, at| now.saturating_sub(*at) < stay * 2);
        for (all, used, count, size, most, pool) in FIRES {
            let mut one = || {
                if rd::<u32>(base + count)? != most {
                    return None;
                }
                let (all, used) = (ptr(base + all)?, ptr(base + used)?);
                for word in 0..most / 32 {
                    let bits = rd::<u32>(used + word as usize * 4)?;
                    for n in (0..32).filter(|n| bits >> n & 1 != 0).map(|n| word * 32 + n) {
                        let f = all + n as usize * size;
                        // Burning, on the ground and not on a thing.
                        if rd::<u32>(f + 0x124)? & 1 == 0 || ![6, 10].contains(&rd::<i32>(f + 0xC4)?) || rd::<u32>(f + 0x90)? & 0x1FFFF != 0x1FFFF {
                            continue;
                        }
                        let (at, r) = (rd::<[f32; 3]>(f + 0x20)?, rd::<f32>(f + 0xD8)?);
                        let drawn = self.fires.get(&(pool, n)).copied();
                        if !near(&at) || !(0.05..20.0).contains(&r) || drawn.is_some_and(|d| now.saturating_sub(d) < stay / 3) {
                            continue;
                        }
                        self.fires.insert((pool, n), now);
                        out.push(Line { a: [at[0], at[1]], b: [at[0], at[1]], at: now, half: (r * 0.8).clamp(0.3, 2.0), z: [high(at[2]); 2], whose: Whose::Nobody, pressed: false, pass: 0, tread: [0; 2] });
                    }
                }
                Some(())
            };
            one();
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Whose::{Others, Player};

    #[test]
    fn the_ground_under_a_car_is_its_own() {
        // 1.9 by 4.6 m, facing west.
        let sides = [[-0.95, -2.2, -0.5, 0.0], [0.95, 2.4, 1.0, 0.0]];
        let l = under(sides, [0.0, 1.0, 0.0, 0.0], [-1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [100.0, 50.0, 3.0], 2.5).unwrap();
        assert_eq!(l.z, [40; 2]);
        assert!((l.half - 0.45).abs() < 0.01);
        let ends = [l.a[0].min(l.b[0]) - l.half, l.a[0].max(l.b[0]) + l.half];
        assert!((ends[0] - 98.1).abs() < 0.01 && (ends[1] - 101.7).abs() < 0.01, "{ends:?}");
        assert!((l.a[1] - 50.0).abs() < 0.01 && (l.b[1] - 50.0).abs() < 0.01);
        assert!(under(sides, [0.0; 4], [0.0; 4], [0.0, 0.0, 0.2, 0.0], [0.0; 3], 0.0).is_none()); // on its side
    }

    /// A digger's box is as long as its arm: only what is about its wheels is bare. A car's is about as before.
    #[test]
    fn an_arm_keeps_no_snow_off() {
        let (right, ahead, at) = ([0.0, -1.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0], [100.0, 50.0, 3.0]);
        let wheels = |x: f32, y: f32| [[-x, y], [x, y], [-x, -y], [x, -y]].map(|w| [100.0 + w[1], 50.0 - w[0]]);
        let about = |mut sides: Box3, w: &[[f32; 2]]| { about_wheels(&mut sides, w, right, ahead, at); sides };
        let digger = about([[-1.7, -3.0, 0.0, 0.0], [1.7, 9.0, 4.0, 0.0]], &wheels(1.3, 2.0));
        assert!((digger[0][1] + 2.8).abs() < 0.01 && (digger[1][1] - 2.8).abs() < 0.01 && (digger[1][0] - 1.45).abs() < 0.01, "{digger:?}");
        let car = [[-0.95, -2.2, -0.5, 0.0], [0.95, 2.4, 1.0, 0.0]];
        let is = about(car, &wheels(0.78, 1.35));
        assert!((is[1][0] - 0.93).abs() < 0.01 && (is[1][1] - 2.15).abs() < 0.01);
        assert_eq!((about(car, &[]), about(car, &wheels(0.78, 1.35)[..2])), (car, car));
    }

    /// Helicopters are found with wheels and without, from afar; of all others only what has no wheels
    /// and is close by, or the player's a little farther off. That does not ask for their wind.
    #[test]
    fn vehicles_without_wheels_are_found() {
        use super::super::super::there;
        use super::super::RVA_ROWS;
        let (base, slots, pools, all, sets) = (0x1_4000_0000usize, 0x2000_0000usize, 0x3000_0000usize, 0x4000_0000usize, 0x6000_0000usize);
        let (per, rows, each) = (0x33usize, 40usize, 0x200usize);
        there(base + RVA_SLOTS_PER, per as u32);
        there(base + RVA_ROWS, rows as u32);
        there(base + RVA_SLOTS, slots);
        there(base + RVA_WHEELS, pools);
        there(base + RVA_ALL_VEHICLES, all - 0x100);
        there(all - 0x100, [all, 7 << 32 | each]);
        there(pools + SLOT_ENGINE * 0x10, [0x5000_0000usize, 0x100]);
        there(pools + WHEEL_SLOT * 0x10, [sets, 0x100]);
        (0..rows * per).for_each(|i| there(slots + i * 2, 0xFFFFu16));
        // Which one, what kind, how far from the camera, whether it has an engine, and how many wheels.
        let put = |n: usize, kind: u8, far: f32, engine: bool, wheels: Option<u32>| {
            let entity = all + n * each;
            there(entity + 0x30, 2u8);
            there(entity + 0x70, [100.0 + far, 200.0, 3.0, 0.0]);
            there(entity + 0x9C, (3 << 22 | 2 << 17 | n) as u32);
            there(entity + 0xFA, kind);
            there(slots + (n * per + 5) * 2, n as u16);
            there(slots + (n * per + SLOT_ENGINE) * 2, if engine { n as u16 } else { 0xFFFF });
            if let Some(many) = wheels {
                there(slots + (n * per + WHEEL_SLOT) * 2, n as u16);
                there(sets + n * 0x100 + 0x94, many);
            }
            entity
        };
        let near = [put(1, HELICOPTER, 150.0, true, None), put(2, HELICOPTER, 12.0, true, Some(3)), put(5, 7, 9.0, true, None), put(6, 7, 11.0, false, Some(0)), put(7, 7, 25.0, true, None)];
        // A helicopter too far off, a car, boats farther off, and one that is another's by now.
        (put(3, HELICOPTER, 230.0, true, None), put(4, 1, 5.0, true, Some(4)), put(8, 7, 25.0, true, None), put(9, 7, 5.0, true, None));
        there(all + 9 * each + 0x9C, 3u32 << 22 | 2 << 17 | 10);
        let (mut m, cam) = (Marks::default(), [100.0, 200.0, 8.0]);
        let mut found = m.find(base, cam, near[4], 10_000);
        found.sort_unstable();
        assert_eq!(found, [(near[0], true), (near[1], true), (near[2], false), (near[3], false), (near[4], false)]);
        assert_eq!((m.helis.len(), m.helis[&near[1]].engine), (2, 0x5000_0200));
        // Not again at once; nor is a jet ski he only sees there his.
        assert!(m.find(base, cam, 0, 11_000).is_empty());
        assert_eq!(m.find(base, cam, 0, 12_000).len(), 4);
        m.clear();
        assert_eq!(m.find(base, cam, 0, 12_100).len(), 4);
    }

    /// A helicopter at `at` whose rotor turns as fast as it can, and its number.
    fn flying(at: [f32; 3], n: u32) -> (Marks, u32) {
        use super::super::super::there;
        let (entity, engine, rotor, id) = (0x7600_0000 + n as usize * 0x1000, 0x7700_0000usize, 0x7710_0000usize, 5 << 22 | 2 << 17 | n);
        there(engine + 0xEC, [1u32, 0]);
        there(engine + 0xF0, rotor);
        there(rotor + 0x34, 30.0f32);
        there(rotor + 0x70, 30.0f32);
        there(entity + 0x70, [at[0], at[1], at[2], 0.0]);
        there(entity + 0x9C, id);
        let mut m = Marks::default();
        m.helis.insert(entity, Heli { entity, engine, ground: None, found: None, level: None });
        (m, id)
    }

    /// Where nothing stood yet, as over a wood, the wind is where the game found the ground, and as high over
    /// it as it is; so over a roof with a street beside it.
    #[test]
    fn the_wind_goes_by_what_the_game_finds_below() {
        let (mut m, id) = flying([100.0, 200.0, 30.0], 1);
        assert!(m.blow(12.0, 10_000, |_| None).is_empty() && m.heli == (1.0, None, None, None));
        // A wood, never seen before, on a slope the helicopter leans against.
        let g = m.blow(12.0, 10_100, |of| (of == id).then_some(([101.5, 199.0, 26.0], 0)))[0];
        assert_eq!((g.mid, g.z, g.wind), ([101.5, 199.0], 26.0, strength(1.0, 4.0, 12.0)));
        assert_eq!(m.heli, (1.0, None, Some(4.0), Some(0)));
        // A street is known here, 25 m below; what is under the rotor is a roof.
        let (mut m, id) = flying([100.0, 200.0, 30.0], 2);
        m.at_ground([101.0, 201.0, 5.0]);
        assert!(m.blow(12.0, 10_000, |_| None).is_empty() && m.heli == (1.0, Some(25.0), None, None));
        let g = m.blow(12.0, 10_100, |of| (of == id).then_some(([100.0, 200.0, 26.5], 20)))[0];
        assert_eq!((g.z, g.wind, m.heli), (26.5, strength(1.0, 3.5, 12.0), (1.0, Some(25.0), Some(3.5), Some(20))));
        // Beside the roof, a moment later: the wind does not reach down there.
        let blows = [10_200, 10_300, 10_400].map(|now| m.blow(12.0, now, |_| Some(([100.0, 200.0, 5.0], 0))).len());
        assert_eq!(blows, [1, 1, 0]);
    }

    /// Without a look of the game's that is fresh it is as before: by what stood there, else by where the game
    /// found the ground last, if that is not far.
    #[test]
    fn without_it_the_wind_goes_by_what_is_known() {
        let (mut m, _) = flying([100.0, 200.0, 10.0], 3);
        let blow = |m: &mut Marks, now: u64| m.blow(12.0, now, |_| None).first().map(|g| (g.mid, g.z));
        m.at_ground([101.0, 201.0, 5.0]);
        assert_eq!(blow(&mut m, 10_000), Some(([100.0, 200.0], 5.0)));
        // Of no use: too far off, over it, or a hole.
        for no in [[180.0, 200.0, 5.0], [100.0, 200.0, 15.0], [100.0, 200.0, -170.0], [f32::NAN; 3]] {
            m.next_helis = 0;
            assert_eq!(m.blow(12.0, 10_100, |_| Some((no, 0)))[0].z, 5.0, "{no:?}");
        }
        // It was found a moment ago, and the helicopter is no longer there.
        let g = m.blow(12.0, 10_200, |_| Some(([90.0, 200.0, 6.0], 400)))[0];
        assert_eq!((g.mid, g.z), ([100.0, 200.0], 6.0));
        // On a field nothing ever stood on, some way on.
        let (mut m, _) = flying([100.0, 200.0, 10.0], 4);
        m.blow(12.0, 10_000, |_| Some(([100.0, 200.0, 6.0], 0)));
        for (x, z) in [(150.0, Some(6.0)), (190.0, None)] {
            super::super::super::there(0x7600_4000 + 0x70, [x, 200.0f32, 10.0, 0.0]);
            m.next_helis = 0;
            assert_eq!(blow(&mut m, 11_000).map(|g| g.1), z);
        }
    }

    /// A lamp passed over does not take the wind up with it, but a roof does once it is there for a moment.
    #[test]
    fn a_lamp_is_no_ground() {
        let mut h = Heli { entity: 0, engine: 0, ground: None, found: None, level: None };
        let mut z = |now: u64, is: f32| h.level(is, now);
        assert_eq!([z(0, 5.0), z(25, 5.3), z(50, 11.0), z(75, 11.2), z(100, 5.5), z(125, 6.8)], [5.0, 5.3, 5.3, 5.3, 5.5, 6.8]);
        let roof: Vec<f32> = (0..10).map(|i| z(200 + i * 25, 20.0 + i as f32 * 0.1)).collect();
        assert!(roof[..6].iter().all(|v| *v == 6.8) && roof[6..] == [20.6, 20.7, 20.8, 20.9], "{roof:?}");
        assert_eq!([z(500, 5.0), z(600, 5.0), z(650, 5.0)], [20.9, 20.9, 5.0]);
    }

    /// A helicopter's box without its rotor has its body and its tail plane; no other's is changed.
    #[test]
    fn a_helicopters_box_is_that_of_its_body() {
        let of = |wide: [f32; 2]| [[wide[0], -7.0, -1.5, 0.0], [wide[1], 5.5, 2.0, 0.0]];
        let [lo, hi] = without_rotor(of([-5.5, 5.7])).map(|v| v[0]);
        assert!((lo + 1.5).abs() < 1e-5 && (hi - 1.7).abs() < 1e-5);
        assert_eq!(without_rotor(of([-1.4, 1.4])), of([-1.4, 1.4]));
        assert!(fits(of([-5.5, 5.5])).is_none() && fits(without_rotor(of([-5.5, 5.5]))).is_some() && fits(of([-1.4, 1.4])).is_some());
    }

    #[test]
    fn a_blast_melts_about_as_far_as_asked() {
        for seed in 0..50 {
            let l = melted([10.0, 20.0], 1.0, 3.0, 5, seed * 7919);
            let far = l.iter().map(|l| (l.a[0] - 10.0).hypot(l.a[1] - 20.0) + l.half.abs()).fold(0.0, f32::max);
            assert!((2.3..4.3).contains(&far), "{far}");
        }
    }

    #[test]
    fn only_a_vehicle_that_stood_leaves_its_ground() {
        let mut m = Marks::default();
        assert!(m.vehicle(0, 1, false, 0.0, false, 1000, Others, || false).is_none());
        m.vehicles.get_mut(&1).unwrap().under = Some(Line { a: [0.0; 2], b: [1.0, 0.0], at: 0, half: 0.8, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] });
        assert_eq!(m.under().count(), 1);
        assert!(m.vehicle(0, 1, false, 0.0, false, 1100, Others, || false).is_none());
        assert_eq!(m.vehicle(0, 1, true, 0.0, false, 1200, Others, || false).unwrap().at, 1200);
        assert!(m.vehicle(0, 1, true, 0.0, false, 1300, Others, || false).is_none() && m.under().count() == 0);
        assert!(m.gone([0.0; 3], 200.0, false, 9000).is_empty() && m.vehicles.is_empty());
    }

    /// The ground under a car is his who left it there, or the player's if he drives it away.
    #[test]
    fn the_ground_under_a_car_is_his_who_left_it_there() {
        let under = Some(Line { a: [0.0; 2], b: [1.0, 0.0], at: 0, half: 0.8, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] });
        for (came, goes, whose) in [(Others, Others, Others), (Player, Player, Player), (Player, Others, Player), (Others, Player, Player)] {
            let stood = || {
                let mut m = Marks::default();
                m.vehicle(0, 1, true, 0.0, false, 1000, came, || false);
                m.vehicles.get_mut(&1).unwrap().under = under;
                m
            };
            let mut m = stood();
            assert!(m.vehicle(0, 1, false, 0.0, false, 1100, goes, || false).is_none());
            assert_eq!(m.vehicle(0, 1, true, 0.0, false, 1200, goes, || false).unwrap().whose, whose);
            assert_eq!(m.vehicles[&1].whose, goes);
        }
    }

    /// A parked car something lifted off its wheels leaves the ground under it bare. One the game took away, or
    /// has far off yet, takes it along: he drives round the block, and other cars stand there.
    #[test]
    fn a_car_the_game_takes_away_leaves_nothing() {
        use super::super::super::there;
        let (set, entity) = (0x7400_0000usize, 0x7401_0000usize);
        let l = Line { a: [0.0; 2], b: [1.0, 0.0], at: 0, half: 0.8, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] };
        for (id, at, kept) in [(78u32, [90.0f32, 20.0, 6.0, 0.0], true), (78, [260.0, 20.0, 6.0, 0.0], false), (79, [90.0, 20.0, 6.0, 0.0], false), (78, [f32::NAN; 4], false)] {
            there(set + 8, entity);
            there(entity + 0x9C, 78u32);
            let mut m = Marks::default();
            m.vehicle(0, set, false, 0.0, false, 1000, Player, || false);
            m.vehicles.get_mut(&set).unwrap().under = Some(l);
            assert!(m.gone([10.0, 20.0, 5.0], 200.0, false, 2900).is_empty() && m.under().count() == 1);
            there(entity + 0x9C, id);
            there(entity + 0x70, at);
            let gone = m.gone([10.0, 20.0, 5.0], 200.0, false, 9000);
            assert_eq!(gone.iter().map(|(l, kept)| (l.at, l.whose, *kept)).collect::<Vec<_>>(), [if kept { (9000, Player, true) } else { (0, Others, false) }]);
            assert!(m.vehicles.is_empty());
        }
    }

    /// What it leaves is covered from when it goes, if snow falls, and in half the time a track
    /// takes. In dry weather it stays as long as a track.
    #[test]
    fn the_ground_of_a_car_is_covered_once_it_is_gone() {
        let l = Line { a: [0.0; 2], b: [1.0, 0.0], at: 0, half: 0.8, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] };
        let now = 10_000_000;
        assert_eq!([true, false].map(|snowing| now - left(l, snowing, now).at), [stay(Others) / 2, 0]);
        assert_eq!(left(l, true, 5).at, 1);
    }

    /// Under one that came over the snow the ground is never bare, however long it stands and snows, and
    /// however long nobody saw it. Under one that was there before it is.
    #[test]
    fn a_car_that_came_over_the_snow_leaves_nothing() {
        use super::super::super::there;
        let mut m = Marks::default();
        m.vehicle(0, 1, true, 0.0, true, 1000, Player, || false);
        (1..=6000).for_each(|i| assert!(m.vehicle(0, 1, false, 0.0, true, 1000 + i * 100, Player, || true).is_none()));
        assert!(m.vehicles[&1].asked == 1000 && m.vehicle(0, 1, true, 0.0, true, 700_000, Player, || true).is_none());
        // One that was there before is parked once nobody is at its wheel, twice in a row; that is
        // not asked of one that came.
        let looks = |set: usize, came: bool, empty: &dyn Fn(u64) -> bool| {
            let (mut m, asked) = (Marks::default(), std::cell::Cell::new(0));
            m.vehicle(0, set, came, 0.0, false, 1000, Others, || true);
            let parked = (1..=50).find(|i| {
                let now = 1000 + i * 100;
                m.vehicle(0, set, false, 0.0, false, now, Others, || { asked.set(asked.get() + 1); empty(now) });
                // Without the game its ground is not to be had: it is to be asked again later.
                m.vehicles[&set].asked > now
            });
            (parked, asked.get())
        };
        assert_eq!(looks(3, false, &|_| true), (Some(8), 2));
        assert_eq!(looks(3, false, &|now| now > 2000), (Some(16), 4));
        assert_eq!((looks(3, false, &|_| false), looks(3, true, &|_| true)), ((None, 12), (None, 0)));
        // One seen again after it was gone for long is known by its number, until the snow is another.
        let (set, entity) = (0x7300_0000usize, 0x7301_0000usize);
        there(set + 8, entity);
        there(entity + 0x9C, 77u32);
        m.vehicle(0, set, true, 0.0, false, 710_000, Player, || true);
        for (now, came) in [(900_000, true), (1_000_000, false)] {
            m.gone([0.0; 3], 200.0, false, now);
            assert!(m.vehicles.is_empty());
            if !came {
                m.clear();
            }
            m.vehicle(0, set, false, 0.0, false, now, Others, || true);
            assert_eq!(m.vehicles[&set].before, !came);
        }
        // Not of all there ever were: of those that drove last.
        for n in 0..5000u32 {
            there(entity + 0x9C, 100 + n);
            m.vehicles.remove(&set);
            m.vehicle(0, set, true, 0.0, false, 2_000_000 + u64::from(n), Others, || true);
        }
        assert!((CAME..=2 * CAME).contains(&m.came.len()) && (0..CAME as u32).all(|n| m.came.contains_key(&(5099 - n))), "{}", m.came.len());
        // Put elsewhere, or another one with its wheels: what was under the first goes.
        let l = Line { a: [0.0; 2], b: [1.0, 0.0], at: 0, half: 0.8, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] };
        m.vehicle(0, 1, false, 0.0, false, 3_000_000, Others, || false);
        assert!(m.vehicles[&1].before && m.elsewhere(1, false).is_none() && m.vehicles.contains_key(&1)); // the same one still
        let v = m.vehicles.get_mut(&1).unwrap();
        (v.id, v.under) = (Some(5), Some(l));
        assert_eq!(m.elsewhere(1, false).unwrap().at, 0);
        assert!(!m.vehicles.contains_key(&1) && m.elsewhere(1, true).is_none());
    }

    #[test]
    fn a_car_touches_with_its_roof_or_side() {
        let sides = [[-1.0, -2.0, -0.4, 0.0], [1.0, 2.0, 1.0, 0.0]];
        // On its roof, facing north: its right points west, its up down.
        let roof = [[-1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, -1.0, 0.0]];
        let (mid, low, wide) = touching(sides, roof, [10.0, 20.0, 5.0], [0.0, 1.0]);
        assert!((mid[0] - 10.0).abs() < 0.01 && (mid[1] - 20.0).abs() < 0.01 && (low - 4.0).abs() < 0.01 && (wide - 0.85).abs() < 0.01);
        assert!((touching(sides, roof, [0.0; 3], [1.0, 0.0]).2 - 1.7).abs() < 0.01);
        // On its right side.
        let side = [[0.0, 0.0, -1.0, 0.0], [0.0, 1.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0]];
        let (mid, low, wide) = touching(sides, side, [0.0; 3], [0.0, 1.0]);
        assert!((mid[0] - 0.3).abs() < 0.01 && (low + 0.85).abs() < 0.01 && (wide - 0.7).abs() < 0.01);
    }

    #[test]
    fn the_ground_is_known_where_something_stood() {
        let mut m = Marks::default();
        m.at_ground([10.0, 10.0, 3.0]);
        m.at_ground([13.0, 10.0, 9.0]); // a bridge beside it
        assert_eq!(m.ground_near([11.0, 10.0], 4.0, 2), Some(3.0));
        assert_eq!(m.ground_near([11.0, 10.0], 8.0, 2), Some(9.0));
        assert_eq!(m.ground_near([90.0, 10.0], 4.0, 2), None);
    }
}
