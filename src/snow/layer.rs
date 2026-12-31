//! What wheels left as part of the ground: points on the grid of the pictures, kept only where something is.
//!
//! A line that has lain there for some seconds goes over into it ([`Store::settle`]): it is drawn there as the pictures have
//! it at that moment, and is no line any more. So nothing of a track is ever taken away piece by piece, and hours of traffic
//! on a road cost what some minutes do. Each point has a time of its own, which goes on as that of a line does ([`Life`]): it
//! is as it was rolled, then an old track, then the snow closes in on it. What comes over it makes it new again.

use super::worn::{GONE_AT, Life, Time, WORN, WORN_FROM, WORN_TILL, late_at};
use super::*;

/// Points on the side of a plot, blocks of 4 x 4 of them across it, and how long it is (m).
const SIDE: usize = 64;
const ACROSS: usize = SIDE / 4;
const SPAN: f32 = SIDE as f32 * STEP;
/// No block, or none of the points of one.
const NONE: u16 = u16::MAX;
/// Ages are kept in so many ms.
const TICK: f64 = 64.0;
/// So many steps are all of the depth. There is room for more: where a track comes bit by bit, a point may be deeper than one
/// of its age that was as deep as can be.
const DEPTH: f32 = 160.0;
/// What comes over a point makes it as new as it is itself where it is as deep, less so where it is not, and not at all where it
/// is no deeper than the first part of that.
const MATTERS: [f32; 2] = [0.45, 0.9];
/// The same where it took more than one part in this of the snow, as long as that is not covered again.
const COVERS: f32 = 1.7;
/// Beside the bubble time stands still for a point once so much of it is over as should be so far out (m): up to the first it
/// goes over from a new track to an old one, from the second to the last to none. Else the bubble's edge would be seen in all
/// tracks across it, and later where it was.
const ZONE: [f32; 3] = [2.5, 8.5, 12.0];
/// What lies over an old track and is less deep is as old as it looks once it is so much less deep.
const GOES_OVER_BY: f32 = 0.1;
/// So much is kept of it at most (bytes), and as far as the pictures may reach from the camera (m) half as much again: the plots
/// farthest off go first.
const MOST: usize = 64 << 20;
const PICTURES: f32 = LENGTHS[LENGTHS.len() - 1].0 as f32 * STEP * (0.5 + AHEAD + LOOSE);
/// So many roads over each other keep their tracks at a place: a plot has one height for each of its blocks, and what
/// lies on another level is in the next one of the same square.
const FLOORS: usize = 3;

/// How a point looks by how much of its time is over.
#[derive(Clone, Copy)]
struct Look {
    /// So much of its depth is left, and so much cover is there again ([`COVERED_AGAIN`]).
    left: f32,
    covered: f32,
}

/// The same in so many steps for the time a track is as it was rolled, and for the time it is an old one.
const LOOKS: usize = 512;
static ALL_LOOKS: LazyLock<Vec<Look>> = LazyLock::new(|| (0..=LOOKS * 2).map(|i| Look::of(i as f64 / LOOKS as f64)).collect());

impl Look {
    fn of(used: f64) -> Look {
        let late = late_at(used, true);
        // As an old track it is as deep as the line of a car's wheel. To that it goes evenly, or it would be seen where the edge
        // of the bubble was as time began to go by; and at last there is no more of it than is not seen, however wide it is by then.
        let (filled, worn) = (late.powf(FILLS), WORN.powf(FILLS));
        let as_worn = 1.0 - worn * (1.0 - SEEN / deepest(HALF));
        let left = if late <= WORN { 1.0 - (1.0 - as_worn) * late / WORN } else { as_worn + (SEEN * 0.9 - as_worn) * (filled - worn) / (1.0 - worn) };
        let covered = if late > 0.0 { COVERED_AGAIN[0] + (COVERED_AGAIN[1] - COVERED_AGAIN[0]) * late } else { 0.0 };
        Look { left, covered }
    }

    fn at(used: f64) -> Look {
        ALL_LOOKS[((used * LOOKS as f64) as usize).min(LOOKS * 2)]
    }

    /// The cover a point has with the snow that came since, by the pattern of the ground (its place in points).
    fn again(&self, v: u8, at: [i64; 2]) -> u8 {
        if self.covered == 0.0 {
            return v;
        }
        let by = self.covered + COVERED_BY * grain_at(at[0], at[1] + 1);
        let by = if by < COVERED_AGAIN[2] { by } else { 1.0 };
        v.max((by.clamp(0.0, 1.0) * 255.0) as u8)
    }

    /// How much of its time is over at a point with so much of its depth left, as long as it is no older than an old track is
    /// when it begins to be one.
    fn when(left: f32) -> f64 {
        0.5 + (WORN_FROM - 0.5) * f64::from((1.0 - left) / (1.0 - ALL_LOOKS[LOOKS].left)).clamp(0.0, 1.0)
    }

    /// How deep a point is now (of 255), and how many steps that is with this look.
    fn deep(&self, steps: u8) -> u8 {
        (f32::from(steps) * self.left * (255.0 / DEPTH) + 0.5).min(255.0) as u8
    }

    fn steps(&self, deep: u8) -> u8 {
        (f32::from(deep) / self.left * (DEPTH / 255.0) + 0.5).min(255.0) as u8
    }
}

/// How time goes by ([`Life`]), out of the bubble and in it.
struct Clock {
    fresh: [f64; 2],
    /// How much of a track's time goes by with each ms as it is fresh, and as it is an old one.
    by: [[f64; 2]; 2],
}

impl Clock {
    fn new(life: &Life) -> Clock {
        let by = [0, 1].map(|i| [life.fresh.0[i], life.worn[i]].map(|v| 1.0 / v.max(1) as f64));
        Clock { fresh: life.fresh.0.map(|v| v as f64), by }
    }

    /// How much of its time is over at this age.
    fn at(&self, age: i16) -> f64 {
        let age = f64::from(age) * TICK;
        if age <= self.fresh[0] { age * self.by[0][0] } else { 1.0 + (age - self.fresh[0]) * self.by[0][1] }
    }

    /// The same so many ms later, out of the bubble or in it (`still`).
    fn after(&self, age: i16, ms: i64, still: bool) -> f64 {
        self.on(self.at(age), ms as f64, still)
    }

    fn on(&self, used: f64, ms: f64, still: bool) -> f64 {
        let (fresh, by) = (self.fresh[usize::from(still)], self.by[usize::from(still)]);
        let left = (1.0 - used) * fresh;
        if ms <= left { used + ms * by[0] } else { used.max(1.0) + (ms - left.max(0.0)) * by[1] }
    }

    /// The age at which so much of it is over.
    fn age(&self, used: f64) -> i16 {
        let ms = if used <= 1.0 { used * self.fresh[0] } else { self.fresh[0] + (used - 1.0) / self.by[0][1] };
        ((ms / TICK).clamp(-30_000.0, 30_000.0) + 32_768.5) as i32 as i16 ^ i16::MIN
    }
}

/// How much of its time is over at least where it stands still, so far (m) out of the bubble.
fn stands_from(off: f32) -> f64 {
    let part = |from: f32, till: f32| f64::from((off - from) / (till - from));
    if off < 0.0 {
        f64::MIN
    } else if off < ZONE[0] {
        0.5 + (WORN_FROM - 0.5) * part(0.0, ZONE[0])
    } else if off < ZONE[1] {
        WORN_FROM + (WORN_TILL - WORN_FROM) * part(ZONE[0], ZONE[1])
    } else if off < ZONE[2] {
        WORN_TILL + (GONE_AT - WORN_TILL) * part(ZONE[1], ZONE[2])
    } else {
        f64::MAX
    }
}

/// How far (m) a place is out of the bubble. (The camera moves about some m: that is as good as nothing.)
fn out_of(bubble: &Bubble, p: [f32; 2]) -> f32 {
    if bubble.far > 0.0 { (p[0] - bubble.cam[0]).hypot(p[1] - bubble.cam[1]) - bubble.far - ROOM * 0.5 } else { f32::MAX }
}

/// Where the edge of the bubble is for the points of a block: how far each is out of it, and how long ago (ms) it went over it.
struct Edge {
    now: [f32; 16],
    crossed: [f32; 16],
}

impl Edge {
    /// By the block's middle; `before`: the bubble as it was so many ms ago, from where it went on evenly.
    fn new(bubble: &Bubble, before: Option<(&Bubble, f32)>, middle: [f32; 2]) -> Edge {
        let off = |b: &Bubble| -> [f32; 16] { std::array::from_fn(|k| out_of(b, [middle[0] + (k % 4) as f32 * STEP - 1.5 * STEP, middle[1] + (k / 4) as f32 * STEP - 1.5 * STEP])) };
        let (now, mut crossed) = (off(bubble), [0.0; 16]);
        if let Some((b, ms)) = before {
            let had = off(b);
            for k in (0..16).filter(|k| (had[*k] < 0.0) != (now[*k] < 0.0)) {
                crossed[k] = ms * (now[k] / (now[k] - had[k])).clamp(0.0, 1.0);
            }
        }
        Edge { now, crossed }
    }

    /// It is the same for all of them.
    fn flat(off: f32) -> Edge {
        Edge { now: [off; 16], crossed: [0.0; 16] }
    }
}

/// What a point has of cover and of its first pass ([`first_of`]) once one with so much cover (5 bits) came over it.
pub(super) fn passed((cover, first): (u8, u16), c: u16, pass: u16, never_bare: bool) -> (u8, u16) {
    let (was, its) = (first >> 11, first & 0x7FF);
    if never_bare || same_pass(its.into(), pass.into()) {
        (cover, first_of(c.min(was), if c < was { pass } else { its }))
    } else if c < was {
        (less(cover, of_red(was)), first_of(c, pass))
    } else {
        (less(cover, of_red(c)), first)
    }
}

/// The points of a block, from the south-west corner on to the east and then north.
#[derive(Clone, Copy)]
struct Points {
    /// How long ago each was rolled ([`TICK`]), as of the block's `when` and by the time out of the bubble.
    age: [i16; 16],
    /// How the tyre lay ([`Lies::at`]): what a point says of it, and over that how many wheels went before.
    tread: [u16; 16],
    /// Its first pass, and the cover the second one left.
    first: [u16; 16],
    cover: [u8; 16],
    /// How deep it was pressed ([`DEPTH`]).
    deep: [u8; 16],
}
const UNROLLED: Points = Points { age: [i16::MAX; 16], tread: [u16::MAX; 16], first: [NO_FIRST; 16], cover: [255; 16], deep: [0; 16] };

/// 4 x 4 points of the ground, or just the height beside some: that is needed a little farther out.
#[derive(Clone, Copy)]
struct Block {
    /// The time its ages are of.
    when: i64,
    /// The least and the greatest of them.
    ages: [i16; 2],
    /// How high it lies, as [`height_key`] has it.
    z: u16,
    points: u16,
    /// For which of its points time goes by as it does in the bubble (a bit for each).
    still: u16,
}
const ALL_STILL: u16 = u16::MAX;

impl Block {
    fn used(&self, clock: &Clock, age: i16, still: bool, now: i64) -> f64 {
        clock.after(age, now - self.when, still)
    }

    fn is_still(&self, point: usize) -> bool {
        self.still >> point & 1 != 0
    }

    fn is_gone(&self, points: Option<&Points>, clock: &Clock, now: i64) -> bool {
        self.used(clock, self.ages[0], self.still == ALL_STILL, now) >= GONE_AT
            && (self.still == 0 || points.is_none_or(|p| (0..16).all(|k| p.deep[k] == 0 || !self.is_still(k) || self.used(clock, p.age[k], true, now) >= GONE_AT)))
    }

    /// When some of it looks another way than at a time before, as [`Life::turns`] says.
    fn turns(&self, clock: &Clock, since: u64, slack: u64) -> u64 {
        let i = usize::from(self.still == ALL_STILL);
        let [new, old] = self.ages.map(|age| clock.after(age, since as i64 - self.when, i != 0));
        let ([fresh, worn], ms) = ([clock.fresh[i], 1.0 / clock.by[i][1]], since as f64);
        // It changes in steps while some of it does, and else begins to once the newest or the oldest is so far.
        let step = |stays: f64| ms + (stays / 12.0 - slack as f64).max(1.0);
        let starts = |used: f64| if used < 0.5 { ms + (0.5 - used) * fresh } else if (WORN_FROM..WORN_TILL).contains(&used) { ms + ((1.0 - used).max(0.0) * fresh + (WORN_TILL - used.max(1.0)) * worn).max(1.0) } else { f64::MAX };
        let first = if new < WORN_FROM && old >= 0.5 { step(fresh) } else { f64::MAX };
        let last = if new < GONE_AT && old >= WORN_TILL { step(worn).min(ms + ((GONE_AT - old) * worn).max(1.0)) } else { f64::MAX };
        let when = first.min(last).min(starts(new)).min(starts(old));
        if when < 1.0e18 { when as u64 } else { u64::MAX }
    }
}

/// A square of the ground.
#[derive(Clone)]
pub(super) struct Plot {
    /// Which one: counted from the middle of the map, east and north.
    at: [i32; 2],
    index: [u16; ACROSS * ACROSS],
    blocks: Vec<Block>,
    points: Vec<Points>,
    /// Whether time goes by for some of it, and whether it stands still for some.
    has: [bool; 2],
}

/// Adds one to those that need not grow much more: some hundred plots have room for few.
fn push<T>(all: &mut Vec<T>, one: T) -> u16 {
    if all.len() == all.capacity() {
        all.reserve_exact((all.len() / 4).max(8));
    }
    all.push(one);
    (all.len() - 1) as u16
}

/// What a line leaves on a block: how high it lies there and whether it is that line's own height or beside it, how much of
/// its time is over in the block's middle, and the points, if it pressed any, each with how much of its time is.
struct Left {
    z: u16,
    own: bool,
    used: f64,
    points: Option<[(Point, f64); 16]>,
}

impl Plot {
    fn new(at: [i32; 2]) -> Plot {
        Plot { at, index: [NONE; ACROSS * ACROSS], blocks: Vec::new(), points: Vec::new(), has: [false; 2] }
    }

    fn bytes(&self) -> usize {
        size_of::<Plot>() + 32 + self.blocks.capacity() * size_of::<Block>() + self.points.capacity() * size_of::<Points>()
    }

    /// How far the nearest and the farthest place of it are from there (m).
    fn off(&self, from: [f32; 2]) -> [f32; 2] {
        let by = [0, 1].map(|i| (self.at[i] as f32 + 0.5) * SPAN - from[i]).map(f32::abs);
        [by.map(|v| (v - SPAN * 0.5).max(0.0)), by.map(|v| v + SPAN * 0.5)].map(|v| v[0].hypot(v[1]))
    }

    /// The middle of a block (m).
    fn middle(&self, block: usize) -> [f32; 2] {
        let at = [block % ACROSS, block / ACROSS];
        [0, 1].map(|i| self.at[i] as f32 * SPAN + (at[i] as f32 + 0.5) * STEP * 4.0)
    }

    fn is_gone(&self, block: &Block, clock: &Clock, now: i64) -> bool {
        block.is_gone(self.points.get(usize::from(block.points)), clock, now)
    }

    fn sees(&mut self) {
        self.has = [self.blocks.iter().any(|b| b.still != ALL_STILL), self.blocks.iter().any(|b| b.still != 0)];
    }

    /// All ages of a block are of now, by the times that hold from here on (`to`), and time stands still for those of its
    /// points that are in the bubble, or beside it and as far as they go there ([`stands_from`]).
    fn turn(&mut self, i: usize, was: &Clock, to: &Clock, edge: &Edge, now: i64) {
        let b = self.blocks[i];
        let turned = |age: i16, still: bool, k: usize| {
            let used = b.used(was, age, still, now);
            let (from, crossed) = (stands_from(edge.now[k]), edge.crossed[k] as i64);
            let stands = used >= from;
            let used = match (still, stands) {
                // It went on a little too long since the last look.
                (false, true) if from > 0.0 => b.used(was, age, false, now - HOLDS as i64).max(from).min(used),
                (false, true) => b.used(was, age, false, now - crossed),
                (true, false) => was.on(used, crossed as f64, false),
                _ => used,
            };
            (to.age(used.min(GONE_AT)), stands)
        };
        let (own, all) = turned(b.ages[0], b.still == ALL_STILL, 5);
        let (mut ages, mut still) = ([own, i16::MIN], if all { ALL_STILL } else { 0 });
        if let Some(p) = self.points.get_mut(usize::from(b.points)) {
            for k in (0..16).filter(|k| p.deep[*k] > 0) {
                let (age, stands) = turned(p.age[k], b.is_still(k), k);
                p.age[k] = age;
                ages = [ages[0].min(age), ages[1].max(age)];
                still = still & !(1 << k) | u16::from(stands) << k;
            }
        }
        self.blocks[i] = Block { when: now, ages: [ages[0], ages[1].max(ages[0])], still, ..b };
    }

    /// What a line left on a block, so far out of the bubble. `ground`: the place of its first point.
    fn add(&mut self, at: usize, ground: [i64; 2], new: &Left, clock: &Clock, off: f32, now: i64) {
        let from = stands_from(off);
        let anew = Block { when: now, ages: [clock.age(new.used); 2], z: new.z, points: NONE, still: if new.used >= from { ALL_STILL } else { 0 } };
        let mut i = usize::from(self.index[at]);
        match self.blocks.get(i).copied() {
            None => {
                self.index[at] = push(&mut self.blocks, anew);
                i = self.blocks.len() - 1;
            }
            Some(b) if lies_over(new.z.into(), b.z.into()) || self.is_gone(&b, clock, now) => {
                if let Some(p) = self.points.get_mut(usize::from(b.points)) {
                    *p = UNROLLED;
                }
                self.blocks[i] = Block { points: b.points, ..anew };
            }
            Some(b) if lies_over(b.z.into(), new.z.into()) => return,
            Some(b) => {
                if b.when != now {
                    self.turn(i, clock, clock, &Edge::flat(off), now);
                }
                let b = &mut self.blocks[i];
                if new.own && anew.ages[0] <= b.ages[0] {
                    b.z = new.z;
                }
                b.ages[0] = b.ages[0].min(anew.ages[0]);
            }
        }
        let Some(points) = &new.points else { return };
        if self.blocks[i].points == NONE {
            self.blocks[i].points = push(&mut self.points, UNROLLED);
        }
        let b = &mut self.blocks[i];
        let p = &mut self.points[usize::from(b.points)];
        // Most of them are as old as the one before.
        let (mut last, mut its_age) = ((i16::MIN, false, 0.0, Look::at(0.0)), (f64::NAN, 0, Look::at(0.0)));
        let mut look_of = |used: f64| {
            if used != its_age.0 {
                // (It looks as deep as it does by the age it is kept with.)
                let age = clock.age(used);
                its_age = (used, age, Look::at(clock.at(age)));
            }
            (its_age.1, its_age.2)
        };
        for (k, ((_, press, first, tread, ..), its)) in points.iter().enumerate().filter(|(_, (p, _))| p.1 < 255) {
            let (deep, its, still) = (255 - press, *its, b.is_still(k));
            let mut to = (deep, its, (255, *first), *tread);
            if p.deep[k] > 0 {
                // As both look now.
                if (last.0, last.1) != (p.age[k], still) {
                    let had = clock.after(p.age[k], now - b.when, still);
                    last = (p.age[k], still, had, Look::at(had));
                }
                let (had, look) = (last.2, last.3);
                if had < GONE_AT {
                    let was = look.deep(p.deep[k]);
                    // How deep each would be as new.
                    let all = [(its, f32::from(deep) / Look::at(its).left), (had, f32::from(p.deep[k]) * (255.0 / DEPTH))];
                    let (newer, older) = if its <= had { (all[0], all[1]) } else { (all[1], all[0]) };
                    // As new as the newer one of them, the more so the less it is the shallower one.
                    let part = (newer.1 / older.1.max(1.0) - MATTERS[0]) / (MATTERS[1] - MATTERS[0]);
                    let place = [ground[0] + k as i64 % 4, ground[1] + k as i64 / 4];
                    let marks = (look.again(p.cover[k], place), first_of(red_of(look.again(of_red(p.first[k] >> 11), place)), p.first[k] & 0x7FF));
                    let marks = passed(marks, first >> 11, first & 0x7FF, false);
                    // And as new where it takes of the snow: that is not covered again as if it was older.
                    let takes = 1.0 - f32::from(if its <= had { *first } else { p.first[k] } >> 11) / 31.0;
                    let part = part.max(takes * COVERS * ((0.6 - newer.0) * 10.0).clamp(0.0, 1.0) as f32).clamp(0.0, 1.0);
                    let evenly = older.0 + (newer.0 - older.0) * f64::from(part);
                    // A new one that is shallower than an old one: it is to be as deep as the old one is once it is old, too. So it
                    // is as far from new to old as it looks.
                    let now = was.max(deep);
                    let used = if older.0 >= WORN_TILL || newer.0 >= WORN_FROM || older.0 <= 0.5 {
                        evenly
                    } else {
                        let left = f32::from(now) / newer.1.max(older.1);
                        if left < ALL_LOOKS[LOOKS].left + 0.005 {
                            evenly.max(WORN_FROM)
                        } else {
                            // (Bit by bit: beside one that is all new its time would go by some seconds apart.)
                            let new = evenly.min(0.5);
                            new + (Look::when(left) - new) * f64::from((1.0 - left) / GOES_OVER_BY).clamp(0.0, 1.0)
                        }
                    };
                    to = (now, used, passed(marks, first >> 11, first & 0x7FF, false), lay_of(p.tread[k], 255 - was).min(*tread));
                }
            }
            let (age, look) = look_of(to.1);
            p.age[k] = age;
            p.deep[k] = look.steps(to.0).max(1);
            (p.cover[k], p.first[k]) = to.2;
            p.tread[k] = if to.3 == SMOOTH { u16::MAX } else { (to.3 >> 24 << 11) as u16 | to.3 as u16 & 0x7FF };
            b.still = b.still & !(1 << k) | u16::from(to.1 >= from) << k;
        }
        let ages = || p.age.iter().zip(p.deep).filter(|(_, deep)| *deep > 0).map(|(age, _)| *age);
        b.ages = [ages().fold(b.ages[0], i16::min), ages().fold(b.ages[0], i16::max)];
    }

    /// Without the blocks whose time is over.
    fn prune(&mut self, clock: &Clock, now: i64) {
        let (blocks, points) = (std::mem::take(&mut self.blocks), std::mem::take(&mut self.points));
        for i in &mut self.index {
            let of = blocks.get(usize::from(*i)).map(|b| (b, points.get(usize::from(b.points))));
            let Some((b, its)) = of.filter(|(b, its)| !b.is_gone(*its, clock, now)) else {
                *i = NONE;
                continue;
            };
            let its = its.map_or(NONE, |p| push(&mut self.points, *p));
            *i = push(&mut self.blocks, Block { points: its, ..*b });
        }
        self.sees();
    }
}

/// How a tyre lay on a point as the pictures have it, that is pressed so far ([`Lies::at`]).
fn lay_of(tread: u16, press: u8) -> u32 {
    if tread == u16::MAX { SMOOTH } else { u32::from(tread >> 11) << 24 | u32::from(press) << 16 | u32::from(tread & 0x7FF) }
}

/// The blocks of these plots in a part of a picture (its columns and rows of blocks, the first and the last): with their
/// points and their place in it. `from`: the picture's south-west corner in blocks of the ground; `row`: how many it has across.
fn within<'a>(plots: &'a [Arc<Plot>], from: [i64; 2], row: usize, part: [usize; 4]) -> impl Iterator<Item = (&'a Block, Option<&'a Points>, [usize; 2])> {
    let (north, [left, right, top, bottom], last) = (from[1] + row as i64 - 1, part.map(|v| v as i64), ACROSS as i64 - 1);
    plots.iter().flat_map(move |p| {
        let at = p.at.map(|v| i64::from(v) * ACROSS as i64);
        let (x0, x1) = ((left + from[0] - at[0]).max(0), (right + from[0] - at[0]).min(last));
        // Its rows go north, the picture's south.
        let (y0, y1) = ((north - bottom - at[1]).max(0), (north - top - at[1]).min(last));
        (y0..=y1).flat_map(move |y| (x0..=x1).map(move |x| [x, y])).filter_map(move |[x, y]| {
            let b = p.blocks.get(usize::from(p.index[(y * ACROSS as i64 + x) as usize]))?;
            Some((b, p.points.get(usize::from(b.points)), [(x + at[0] - from[0]) as usize, (north - y - at[1]) as usize]))
        })
    })
}

impl Sheet {
    /// Its south-west corner in blocks of the ground.
    fn corner(&self) -> [i64; 2] {
        self.from.map(|v| (v / (STEP * 4.0)).round() as i64)
    }

    /// Draws what the ground has, within the clip, below all that is drawn after it. `pack`: the blocks it changes are packed
    /// at once. Whether there are any.
    pub(super) fn lie(&mut self, plots: &[Arc<Plot>], pack: bool) -> bool {
        let life = self.life(Whose::Others);
        if plots.is_empty() || life.worn[0] == 0 {
            return false;
        }
        let (side, row, now, slack, corner, clock) = (self.side, self.side / 4, self.now as i64, self.round() / 2, self.corner(), Clock::new(&life));
        let ((size, across), on, near, mut any) = (self.piece(), self.bubble.far > 0.0, !self.press.is_empty(), false);
        for (b, points, [bx, by]) in within(plots, corner, row, self.clip.map(|v| v / 4)) {
            let (some, still) = (b.still != 0 && b.still != ALL_STILL, b.still != 0);
            let used = b.ages.map(|age| b.used(&clock, age, still, now));
            if used[0] >= GONE_AT && b.is_gone(points, &clock, now) {
                continue;
            }
            let block = by * row + bx;
            let at = if still { 0 } else { (b.when - (f64::from(b.ages[0]) * TICK) as i64).max(0) };
            let (key, had) = (height_key(0.0, at as u64) & !0xFFFF | u64::from(b.z), self.height[block]);
            let turns = b.turns(&clock, self.now, slack);
            let piece = by * 4 / size * across + bx * 4 / size;
            self.dues[piece] = self.dues[piece].min(if on { self.now } else { turns });
            if on {
                self.looks[piece] = self.looks[piece].min(turns);
            }
            let mut changed = false;
            match self.on_another(block, key) {
                Some(false) => continue,
                Some(true) => {
                    self.clear(block, None);
                    (self.height[block], changed) = (key, true);
                }
                None if key > had => {
                    changed = green(key) != green(had);
                    self.height[block] = key;
                }
                None => (),
            }
            // Mostly all of its points look the same way.
            let flat = |from: f64, till: f64| used[0] >= from && used[1] <= till;
            let all = (!some && (used[0] == used[1] || flat(f64::MIN, 0.5) || flat(WORN_FROM, WORN_TILL))).then(|| Look::at(used[0]));
            for (k, p) in points.into_iter().flat_map(|p| (0..16).filter(|k| p.deep[*k] > 0).map(move |k| (k, p))) {
                let look = match all {
                    Some(look) => look,
                    None => match b.used(&clock, p.age[k], b.is_still(k), now) {
                        GONE_AT.. => continue,
                        used => Look::at(used),
                    },
                };
                let i = (by * 4 + 3 - k / 4) * side + bx * 4 + k % 4;
                let had = self.point(i);
                let (mut to, first) = (had, p.first[k]);
                let place = [(corner[0] + bx as i64) * 4 + (k % 4) as i64, (corner[1] + (row - 1 - by) as i64) * 4 + (k / 4) as i64];
                let deep = look.deep(p.deep[k]);
                let press = 255 - if near { deep } else { (f32::from(deep) * fades_afar(look.left)) as u8 };
                to.1 = to.1.min(press);
                if press < 255 {
                    to.3 = to.3.min(lay_of(p.tread[k], press));
                }
                // What is bare has steeper sides far off ([`Sheet::sides`]).
                let covers = |c: u8| look.again(if near { c } else { cover_at((f32::from(c) / 255.0 - EDGE) * SOFT / STEEP) }, place);
                (to.0, to.2) = passed((to.0, to.2), red_of(covers(of_red(first >> 11))), first & 0x7FF, self.never_bare);
                if !self.never_bare && p.cover[k] < 255 {
                    to.0 = less(to.0, covers(p.cover[k]));
                }
                if to != had {
                    self.set(i, to);
                    changed = true;
                }
            }
            if changed {
                (self.marked[block], any) = (true, true);
                if pack {
                    self.pack_block(bx, by);
                }
            }
        }
        self.any |= any;
        any
    }

    /// Of a part of so many pieces across from this one on: which have something of these plots that looks another way by now
    /// than as they were drawn last, and how much there is in each, in lines that take as long to draw.
    pub(super) fn plots_turn(&self, plots: &[Arc<Plot>], first: [usize; 2], mut tell: impl FnMut(usize, bool, usize)) {
        let life = self.life(Whose::Others);
        if plots.is_empty() || life.worn[0] == 0 {
            return;
        }
        let clock = Clock::new(&life);
        let ((size, across), slack, mut all) = (self.piece(), self.round() / 2, [(false, 0usize); PIECES * PIECES]);
        let part = [first[0], first[0] + PIECES, first[1], first[1] + PIECES].map(|v| v * size / 4);
        for (b, _, [bx, by]) in within(plots, self.corner(), self.side / 4, [part[0], part[1] - 1, part[2], part[3] - 1]) {
            let at = [bx * 4 / size, by * 4 / size];
            let (turned, many) = &mut all[(at[1] - first[1]) * PIECES + at[0] - first[0]];
            *turned = *turned || b.turns(&clock, self.drawn[at[1] * across + at[0]], slack) <= self.now;
            *many += 1;
        }
        all.iter().enumerate().filter(|(_, (_, many))| *many > 0).for_each(|(i, (turned, many))| tell(i, *turned, many.div_ceil(64)));
    }
}

/// All of it.
#[derive(Default)]
pub(super) struct Layer {
    /// Of each level ([`FLOORS`]), as they came.
    plots: [HashMap<[i32; 2], Arc<Plot>>; FLOORS],
    /// How much it was at the last look (bytes).
    pub(super) bytes: usize,
    /// Where a line is drawn on its way there.
    on: Option<Box<Sheet>>,
    /// Where the bubble was when that was last looked at, and when.
    was: Option<(Bubble, u64)>,
}

impl Layer {
    /// Draws what a wheel rolled into it, which is an old line from then on or a new one: so much of its time is over at
    /// both its ends (0: it was rolled now; from 1 on it is an old track, and from 2 on none).
    pub(super) fn draw(&mut self, l: &Line, used: [f64; 2], bubble: &Bubble, now: u64) {
        let parts = ((l.a[0] - l.b[0]).hypot(l.a[1] - l.b[1]) / LONG - 0.01).ceil().max(1.0) as usize;
        let come = f32::from(l.tread[1].wrapping_sub(l.tread[0]) as i16);
        for i in 0..parts {
            let ends = [i, i + 1].map(|i| i as f32 / parts as f32);
            let at = |t: f32| if t == 1.0 { l.b } else { [0, 1].map(|n| l.a[n] + (l.b[n] - l.a[n]) * t) };
            let z = ends.map(|t| l.z[0] + (f32::from(l.z[1] - l.z[0]) * t) as i16);
            let tread = ends.map(|t| l.tread[0].wrapping_add_signed((come * t) as i16));
            let part = Line { a: at(ends[0]), b: at(ends[1]), z, tread, ..*l };
            self.draw_part(&part, ends.map(|t| used[0] + (used[1] - used[0]) * f64::from(t)), bubble, now);
        }
    }

    fn draw_part(&mut self, l: &Line, used: [f64; 2], bubble: &Bubble, now: u64) {
        /// By this clock no time is before all time.
        const LATER: u64 = 1 << 40;
        let life = bubble.life(Whose::Others);
        let clock = Clock::new(&life);
        if life.worn[0] == 0 || !l.is_rolled() || used.iter().all(|used| *used >= GONE_AT) {
            return;
        }
        let s = self.on.get_or_insert_with(|| Box::new(Sheet::new([0.0; 2], SIDE, 0.0, 0, 0)));
        (s.now, s.stays, s.never_bare) = (now + LATER, Stays([life.fresh.0[0]; 3]), false);
        s.bubble = Bubble { worn: life.worn[0], ..Bubble::default() };
        let from = [0, 1].map(|i| ((l.a[i].min(l.b[i]) - l.reach()) / (STEP * 4.0)).floor() as i64);
        s.from = from.map(|v| v as f32 * STEP * 4.0);
        let l = Line { whose: Whose::Others, at: s.now, ..*l }.timed(used.map(|used| Time { inside: false, at: s.now as i64 - life.over(used, false) }));
        let Some([cols, rows, bared_cols, bared_rows]) = s.mark(&l, None) else { return };
        // How much of its time is over at a place (m).
        let d = [l.b[0] - l.a[0], l.b[1] - l.a[1]];
        let over = 1.0 / (d[0] * d[0] + d[1] * d[1]).max(1e-9);
        let used_at = |p: [f32; 2]| {
            let t = (((p[0] - l.a[0]) * d[0] + (p[1] - l.a[1]) * d[1]) * over).clamp(0.0, 1.0);
            used[0] + (used[1] - used[0]) * f64::from(t)
        };
        // The blocks it reaches, those of a plot together.
        let north = from[1] + ACROSS as i64 - 1;
        let (lo, hi) = ([from[0] + cols[0] as i64, north - rows[1] as i64], [from[0] + cols[1] as i64, north - rows[0] as i64]);
        let whole = ACROSS as i64;
        for plot in (lo[1].div_euclid(whole)..=hi[1].div_euclid(whole)).flat_map(|y| (lo[0].div_euclid(whole)..=hi[0].div_euclid(whole)).map(move |x| [x, y])) {
            let its = |i: usize| lo[i].max(plot[i] * whole)..=hi[i].min(plot[i] * whole + whole - 1);
            let blocks = its(1).flat_map(|y| its(0).map(move |x| [x, y])).filter(|b| s.height[((north - b[1]) * whole + b[0] - from[0]) as usize] != 0);
            let at = plot.map(|v| v as i32);
            let mut on = [false; FLOORS];
            for b in blocks {
                let (bx, by) = ((b[0] - from[0]) as usize, (north - b[1]) as usize);
                let (key, ground) = (s.height[by * ACROSS + bx], b.map(|v| v * 4));
                // (Beside where it pressed the snow it only says how high it lies.)
                let pressed = (bared_cols[0]..=bared_cols[1]).contains(&bx) && (bared_rows[0]..=bared_rows[1]).contains(&by);
                let row = |k: usize| (by * 4 + 3 - k) * SIDE + bx * 4;
                let points = (pressed && (0..4).any(|k| s.press[row(k)..row(k) + 4] != [255; 4])).then(|| {
                    std::array::from_fn(|k| {
                        let p = s.point(row(k / 4) + k % 4);
                        let place = [ground[0] + k as i64 % 4, ground[1] + k as i64 / 4].map(|v| (v as f32 + 0.5) * STEP);
                        (p, if p.1 == 255 || used[0] == used[1] { used[0] } else { used_at(place) })
                    })
                });
                let block = ((b[1] - plot[1] * whole) * whole + b[0] - plot[0] * whole) as usize;
                let floor = Self::floor(&self.plots, &at, block, key & 0xFFFF, &clock, now as i64);
                let to = Arc::make_mut(self.plots[floor].entry(at).or_insert_with(|| Arc::new(Plot::new(at))));
                on[floor] = true;
                let its = if used[0] == used[1] { used[0] } else { used_at(ground.map(|v| (v as f32 + 2.0) * STEP)) };
                let new = Left { z: key as u16, own: key >> 16 != 0, used: its, points };
                to.add(block, ground, &new, &clock, out_of(bubble, to.middle(block)), now as i64);
            }
            for (plots, _) in self.plots.iter_mut().zip(on).filter(|(_, on)| *on) {
                plots.get_mut(&at).into_iter().for_each(|p| Arc::make_mut(p).sees());
            }
        }
        for by in rows[0]..=rows[1] {
            s.height[by * ACROSS + cols[0]..=by * ACROSS + cols[1]].fill(0);
            s.marked[by * ACROSS + cols[0]..=by * ACROSS + cols[1]].fill(false);
        }
        for y in bared_rows[0] * 4..bared_rows[1] * 4 + 4 {
            let all = y * SIDE + bared_cols[0] * 4..y * SIDE + bared_cols[1] * 4 + 4;
            s.cover[all.clone()].fill(255);
            s.first[all.clone()].fill(NO_FIRST);
            s.press[all.clone()].fill(255);
            s.tread[all].fill(SMOOTH);
        }
    }

    /// In which of the plots of a square what lies so high in this block goes: with what is on the same level, or where
    /// nothing is yet or no more. Where all have something else the first one's gives way, or that keeps its place
    /// ([`Plot::add`]).
    fn floor(plots: &[HashMap<[i32; 2], Arc<Plot>>; FLOORS], at: &[i32; 2], block: usize, z: u64, clock: &Clock, now: i64) -> usize {
        let there = |floor: &HashMap<_, Arc<Plot>>| {
            let p = floor.get(at)?;
            let b = p.blocks.get(usize::from(p.index[block]))?;
            (!p.is_gone(b, clock, now)).then_some(u64::from(b.z))
        };
        let mut free = None;
        for (i, floor) in plots.iter().enumerate() {
            match there(floor) {
                Some(had) if lies_over(z, had) || lies_over(had, z) => (),
                Some(_) => return i,
                None => free = free.or(Some(i)),
            }
        }
        free.unwrap_or(0)
    }

    /// The bubble is there now, and all stays as long as it says; `was`: as it was till now.
    pub(super) fn hold(&mut self, was: &Life, bubble: &Bubble, now: u64) {
        let life = bubble.life(Whose::Others);
        if life.worn[0] == 0 {
            return self.plots.iter_mut().for_each(HashMap::clear);
        }
        let before = self.was.replace((*bubble, now)).filter(|(b, then)| b.far == bubble.far && now.saturating_sub(*then) <= HOLDS * 4);
        let (others, now, clocks) = (life != *was, now as i64, [Clock::new(was), Clock::new(&life)]);
        for p in self.plots.iter_mut().flat_map(HashMap::values_mut) {
            let [near, far] = p.off(bubble.cam).map(|off| if bubble.far > 0.0 { off - bubble.far - ROOM * 0.5 } else { f32::MAX });
            // Those the edge does not come to are all in it or all out of it, as they were.
            let stays = match p.has {
                [_, false] => near >= ZONE[2],
                [false, true] => far < 0.0,
                _ => false,
            };
            if stays && !others {
                continue;
            }
            let p = Arc::make_mut(p);
            for at in 0..ACROSS * ACROSS {
                let i = usize::from(p.index[at]);
                let Some(still) = p.blocks.get(i).map(|b| b.still) else { continue };
                let (middle, half) = (p.middle(at), STEP * 3.0);
                let off = out_of(bubble, middle);
                if others || !(off < -half && still == ALL_STILL || off >= ZONE[2] + half && still == 0) {
                    let edge = Edge::new(bubble, before.as_ref().map(|(b, then)| (b, (now - *then as i64) as f32)), middle);
                    p.turn(i, &clocks[0], &clocks[1], &edge, now);
                }
            }
            p.sees();
        }
    }

    /// Without what is over; of too much, the plots farthest from the camera go.
    pub(super) fn prune(&mut self, life: &Life, cam: [f32; 2], now: u64) {
        if life.worn[0] == 0 {
            return;
        }
        let (now, clock) = (now as i64, Clock::new(life));
        self.plots.iter_mut().for_each(|floor| floor.retain(|_, p| {
            let (all, over) = (p.blocks.len(), p.blocks.iter().filter(|b| p.is_gone(b, &clock, now)).count());
            if over > 0 && over < all {
                Arc::make_mut(p).prune(&clock, now);
            }
            over < all
        }));
        self.bytes = self.plots.iter().flat_map(HashMap::values).map(|p| p.bytes()).sum();
        if self.bytes > MOST {
            let mut far: Vec<(f32, [i32; 2])> = self.plots.iter().flat_map(HashMap::values).map(|p| (p.off(cam)[0], p.at)).collect();
            far.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
            for (off, at) in far {
                if self.bytes <= if off > PICTURES { MOST / 10 * 9 } else { MOST / 2 * 3 } {
                    break;
                }
                self.bytes -= self.plots.iter_mut().filter_map(|floor| floor.remove(&at)).map(|p| p.bytes()).sum::<usize>();
            }
        }
    }

    /// The plots on a square of the ground from its south-west corner (m), and up to SLACK m beside it.
    pub(super) fn around(&self, from: [f32; 2], span: f32) -> Vec<Arc<Plot>> {
        let [lo, hi] = [-SLACK, span + SLACK].map(|by| from.map(|v| ((v + by) / SPAN).floor() as i32));
        let is_in = |at: &[i32; 2]| (0..2).all(|i| (lo[i]..=hi[i]).contains(&at[i]));
        let of = |plots: &HashMap<[i32; 2], Arc<Plot>>| -> Vec<Arc<Plot>> {
            if (hi[0] - lo[0] + 1) as usize * (hi[1] - lo[1] + 1) as usize > plots.len() {
                return plots.values().filter(|p| is_in(&p.at)).cloned().collect();
            }
            (lo[1]..=hi[1]).flat_map(|y| (lo[0]..=hi[0]).map(move |x| [x, y])).filter_map(|at| plots.get(&at).cloned()).collect()
        };
        self.plots.iter().flat_map(of).collect()
    }

    #[cfg(test)]
    pub(super) fn plots(&self) -> usize {
        self.plots.iter().map(HashMap::len).sum()
    }
}
