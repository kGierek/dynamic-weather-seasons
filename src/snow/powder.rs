//! Snow off a car made of the flakes that fall from the sky, for what the game has no effect of its own
//! ([`super::shed`]): powder close over its roof and boot and in the wake behind it, of very small ones, very many and
//! soon gone; and the lumps of what falls off all at once.
//!
//! Each kind of the game's table that falls does so in a box of its own, and where that is and how large the game
//! works out anew in each frame: in front of the camera. For three kinds no weather asks for ([`BEYOND`]) we say in
//! each frame that it is at a car. A flake is made anywhere in there, hangs in the air while the car drives on,
//! sinks, goes with the wind, and is gone where it lands. One made inside the car is gone at once, and so is one
//! under a roof: the game has a picture from above of all that is below its boxes. So nothing flies in a tunnel. One
//! that is left behind the box comes in again at its front.
//!
//! The same kinds are our snow's farther off ([`super::flakes`]), so all of this is for dry weather: while snow
//! falls the air is full of flakes as it is. And for the game hail falls then, but none of it comes: so all that
//! draws flakes runs as it does in the last seconds of our snow.
//!
//! The worker makes the kinds into flakes while none of them falls ([`Kinds`]). All else is done on the game's own
//! thread: how many come ([`keep`]), that they are drawn ([`comes`]), and where ([`goes`]). What is not there as it
//! is known to be ends it, and the log says so.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use super::drops::{RECORD, flake_of, glows_by};
use super::flakes::{self, BEYOND, DEPTH, DEPTH_COPY, HERE, KEY_LEN, KEY_VALUE, KIND_LEN, KINDS, LIKE_OURS, LONGEST, MOST_ALL, MOST_KEYS, Mem, NEAR_COPY, OWN_DEPTH, OWN_NEAR, OWN_RISE, RATE, RISE_COPY, RVA_FALLS, RVA_KINDS, RVA_KINDS_COUNT, RVA_SIZES, SNOW, SNOW_NAME, Words, come, keep_ours, listed, only};
use super::shed::{Falling, LEAST, Losing, losing, pose};
use super::showers::{BOX, FALLS, FRAME_LEN, HARD, LIVES, MIDDLE, PART, RVA_AXES, RVA_FRAME, RVA_LIST, RVA_LIST_COUNT, SIZES};
use super::{FALLING, FLAGS, RVA_DRAWPASS, rd, ticks, wr};

/// What a kind of flakes is like: how large (from, to, in cm), how long one is there (s), how fast it sinks (m/s),
/// and how much of the wind it goes with.
struct Looks {
    size: [f32; 2],
    lives: [f32; 2],
    sinks: [f32; 2],
    wind: f32,
}
/// Of each of [`BEYOND`]: powder close over the roof and the boot, powder in the wake, and lumps.
const LOOKS: [Looks; BEYOND.len()] = [
    Looks { size: [0.5, 1.5], lives: [0.15, 0.45], sinks: [0.2, 1.0], wind: 0.5 },
    Looks { size: [0.5, 1.8], lives: [0.25, 0.8], sinks: [0.4, 1.6], wind: 0.6 },
    Looks { size: [0.4, 2.0], lives: [1.0, 1.8], sinks: [1.4, 3.8], wind: 0.3 },
];
const OVER: usize = 0;
const WAKE: usize = 1;
const LUMPS: usize = 2;

/// So much powder comes over it and behind it in a second for each m/s of a car on the way, and no more than so much:
/// the faster it goes the sooner one is behind it. And with all the snow of a car so many lumps fall, in so long (s).
/// All that is for a car of 1.9 x 4.7 m, and for others by how large they are, within these.
const EACH: [f32; 2] = [700.0, 300.0];
const MOST: [f32; 2] = [14_000.0, 6_000.0];
const ALL_OF_IT: f32 = 2800.0;
const FALLS_IN: f32 = 0.25;
const USUAL_CAR: f32 = 1.9 * 4.7;
const LARGER: [f32; 2] = [0.4, 2.5];
/// Powder comes in gusts: so much there is of it at least between them.
const CALM: f32 = 0.35;
/// The game makes whole ones in each frame, so none come until there are so many of them, and no more than that.
const AT_LEAST: f32 = 8.0;
const AT_MOST: f32 = 2000.0;
/// So many thousands a second a kind of ours has in the table: more than ever come, as only a part of them do.
const RATE_OF: f32 = 130.0;
/// How much comes changes no faster than this (of all of it in a second).
const EASES: f32 = 2.5;

/// The box over a car, against its own: so much of its width, and of its length from the back; how far below the top of the
/// roof it begins, how far over it it ends, and how far behind the car (m).
const ACROSS: f32 = 0.85;
const TO_THE_GLASS: f32 = 0.68;
const CLOSE: [f32; 2] = [0.08, 0.2];
const BEHIND_IT: f32 = 0.3;
/// That of the wake: from so much of its length on, from the middle of its height to so far over its roof (m), and as far
/// behind it as it goes in so long (s), but from the first to the second (m).
const FROM_THE_BOOT: f32 = 0.28;
const OVER_IT: f32 = 0.1;
const LEAVES: f32 = 0.12;
const LONG: [f32; 2] = [0.8, 2.6];
/// And that of the lumps: how much larger to each side, over it and below it, down to the ground (m). While they still come and
/// the car slides on it is made longer up to this (m).
const ASIDE: f32 = 0.5;
const ABOVE: f32 = 0.45;
const BELOW: f32 = 0.4;
const LONGEST_BOX: f32 = 9.0;
/// A car that leans more than that (1: upright) loses nothing to the wind.
const UPRIGHT: f32 = 0.4;
/// Nothing comes off one farther than this (m) from where the game's own box begins. That is at the camera, and some way
/// before one that goes fast. The game's picture from above is no larger than that box, 27 m deep.
const NEAR: f32 = 40.0;

/// What of it may be seen ([`may`]): the powder, and the lumps. What the script said is good for so long (ms).
pub(super) const TRAIL: u8 = 1;
pub(super) const FALLEN: u8 = 2;
const FRESH: u64 = 1000;
/// What fell off counts for so long (ms).
const JUST: u64 = 400;

/// What the game's function for a record is asked for: how long since the last frame (s), which kind it is of now (-1:
/// none any more), whether it begins, how hard it falls, and what part of that comes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Asks {
    pub passed: f32,
    pub kind: i32,
    pub begins: bool,
    pub hard: f32,
    pub part: f32,
}
pub(super) type Keeps<'a> = &'a dyn Fn(Asks, *mut usize);

/// What the worker, the script and the game's thread tell each other.
struct Told {
    /// The kinds are flakes of ours now, and some may come.
    ready: AtomicBool,
    /// What may be seen, how much of it against the usual (the bits), and when the script said so (ms).
    may: AtomicU8,
    much: AtomicU32,
    at: AtomicU64,
    /// What fell off at once, and when.
    fell: Mutex<Vec<(u64, Falling)>>,
    /// The game's records of the three kinds. 0: there is none.
    records: [AtomicUsize; BEYOND.len()],
    /// The hail there is, of which none comes, is for ours; and so is the pass that draws it.
    hail: AtomicBool,
    pass: AtomicBool,
    /// Something was not as known: all of it is over. What that is, and what else the log is to have.
    over: AtomicBool,
    news: Mutex<Option<String>>,
    air: Mutex<Air>,
}

impl Told {
    const fn new() -> Told {
        Told {
            ready: AtomicBool::new(false),
            may: AtomicU8::new(0),
            much: AtomicU32::new(0),
            at: AtomicU64::new(0),
            fell: Mutex::new(Vec::new()),
            records: [const { AtomicUsize::new(0) }; BEYOND.len()],
            hail: AtomicBool::new(false),
            pass: AtomicBool::new(false),
            over: AtomicBool::new(false),
            news: Mutex::new(None),
            air: Mutex::new(Air::new()),
        }
    }

    /// Whether any flakes of ours may be in the air.
    fn flies(&self) -> bool {
        self.records.iter().any(|r| r.load(Ordering::Acquire) != 0)
    }

    /// What may be seen now, and how much of it.
    fn now(&self, now: u64) -> (u8, f32) {
        let on = self.ready.load(Ordering::Acquire) && !self.over.load(Ordering::Acquire) && now.saturating_sub(self.at.load(Ordering::Acquire)) < FRESH;
        if on { (self.may.load(Ordering::Acquire), f32::from_bits(self.much.load(Ordering::Acquire))) } else { (0, 0.0) }
    }

    /// From the game's thread, where nothing is to be waited for.
    fn says(&self, what: String) {
        if let Ok(mut news) = self.news.try_lock() {
            news.get_or_insert(what);
        }
    }

    fn ends(&self, why: &str) {
        if !self.over.swap(true, Ordering::AcqRel) {
            self.says(format!("{why} is not as known; no more of them come off cars"));
        }
    }
}

static TOLD: Told = Told::new();

// ------------------------------------------------------------------ the script's side

/// What of it may be seen in this frame, and how much against the usual.
pub(super) fn may(what: u8, much: f32, now: u64) {
    TOLD.may.store(what, Ordering::Release);
    TOLD.much.store(much.to_bits(), Ordering::Release);
    TOLD.at.store(now, Ordering::Release);
}

/// So much snow falls off a vehicle now, all at once.
pub(super) fn falls_off(of: Falling, now: u64) {
    let mut all = TOLD.fell.lock().unwrap_or_else(|e| e.into_inner());
    all.retain(|f| now.saturating_sub(f.0) < JUST);
    all.push((now, of));
}

// ------------------------------------------------------------------ the worker's side

/// Makes three of the game's kinds into flakes that come off cars, and puts the game's own numbers back.
#[derive(Default)]
pub(super) struct Kinds {
    /// Where ours is in the table and in the shaders' copy (of which kind, where in there), what the game had there, and ours.
    table: Vec<(usize, [u32; 2])>,
    copy: Vec<((usize, usize), [u32; 2])>,
    /// Where both are: others with each world.
    world: [usize; 2],
    said: Option<&'static str>,
    ran: bool,
}

impl Kinds {
    /// At each look. `on`: snow lies on cars and none falls, nor rain. `glow`: how much flakes glow
    /// ([`super::drops`]). `world`: what the shaders' copy is kept by. Whether flakes of ours are to be drawn.
    pub(super) fn look(&mut self, base: usize, on: bool, (glow, world): (f32, usize), m: &Mem, words: Words) -> bool {
        self.see(base, &TOLD, on, (glow, world), m, words)
    }

    /// While snow falls, or none lies any more.
    pub(super) fn let_go(&mut self, base: usize, m: &Mem, words: Words) {
        self.back(base, &TOLD, m, words);
    }

    fn see(&mut self, base: usize, told: &Told, on: bool, (glow, world): (f32, usize), m: &Mem, words: Words) -> bool {
        if let Some(news) = told.news.lock().unwrap_or_else(|e| e.into_inner()).take() {
            if told.over.load(Ordering::Acquire) { tracing::warn!("snow off cars: flakes: {news}") } else { tracing::info!("snow off cars: flakes: {news}") }
        }
        if !on || told.over.load(Ordering::Acquire) {
            self.back(base, told, m, words);
            return told.flies();
        }
        let is = self.same(base, told, (glow, world), m, words);
        told.ready.store(is.is_ok(), Ordering::Release);
        let why = is.err();
        if why.is_some() && self.said != why {
            tracing::warn!("snow off cars: no flakes come off while {} is not as known", why.unwrap_or_default());
        } else if why.is_none() && !std::mem::replace(&mut self.ran, true) {
            tracing::info!("snow off cars: flakes of the game's kinds {:?} can come off", BEYOND.map(|k| k.0));
        }
        self.said = why;
        told.flies()
    }

    /// Makes them what they are to be. While some of a kind fall only their glow changes.
    fn same(&mut self, base: usize, told: &Told, (glow, world): (f32, usize), m: &Mem, words: Words) -> Result<(), &'static str> {
        let table = m.ptr(base + RVA_KINDS).filter(|_| m.word(base + RVA_KINDS_COUNT) == Some(KINDS)).ok_or("the table")?;
        if self.world != [table, world] {
            // Made anew: all is the game's own there.
            (self.table, self.copy, self.world) = (Vec::new(), Vec::new(), [table, world]);
        }
        let first = table + SNOW * KIND_LEN;
        let hail = words(SNOW, &[]).filter(|_| m.word(first) == Some(SNOW_NAME)).ok_or("the hail")?;
        // For how long one is there the shaders have from the table.
        let lives = |at: usize| m.word(first + LIVES + at);
        if [lives(0), lives(4)] != [Some(hail[SHORTEST / 4]), Some(hail[LONGEST.0 / 4])] {
            return Err("how long hail is there");
        }
        let flake = flake_of(&hail, glow).ok_or("what hail does")?;
        for (i, ((kind, name), looks)) in BEYOND.into_iter().zip(&LOOKS).enumerate() {
            let at = table + kind * KIND_LEN;
            if m.word(at) != Some(name) {
                return Err("the kind's name");
            }
            let (rate, sizes) = (only(at + RATE, m).ok_or("how many come")?, values(at + SIZES, m).ok_or("how large they are")?);
            // The names of its pictures, as the game has loaded the hail's, and what else it reads there in each frame.
            let mut to: Vec<(usize, u32)> = Vec::new();
            for o in LIKE_OURS.into_iter().flat_map(|o| o.step_by(4)) {
                to.push((at + o, m.word(first + o).ok_or("the hail")?));
            }
            to.extend([(at + DEPTH, OWN_DEPTH.to_bits()), (rate, RATE_OF.to_bits())]);
            to.extend(sizes.iter().flat_map(|size| [0, 1, 2, 3].map(|o| (size + o * 4, looks.size[o / 2].to_bits()))));
            let mut want = flake;
            for (o, v) in [(DEPTH_COPY, OWN_DEPTH), (NEAR_COPY, OWN_NEAR), (RISE_COPY, OWN_RISE), (SHORTEST, looks.lives[0]), (LONGEST.0, looks.lives[1])] {
                want[o / 4] = v.to_bits();
            }
            let is = words(kind, &[]).ok_or("the shaders' numbers")?;
            to.retain(|(at, v)| m.word(*at) != Some(*v));
            let copy: Vec<(usize, u32)> = (0..RECORD / 4).filter(|i| is[*i] != want[*i]).map(|i| (i * 4, want[i])).collect();
            if to.is_empty() && copy.is_empty() {
                continue;
            }
            let glows = to.is_empty() && copy.iter().all(|(o, _)| glows_by(*o));
            if told.records[i].load(Ordering::Acquire) != 0 && !glows {
                return Err("what falls already"); // others' numbers are in there: once ours are down
            }
            for (at, v) in to {
                let is = m.word(at).ok_or("the table")?;
                keep_own(&mut self.table, at, is, v);
                if !(m.write)(at, v) {
                    return Err("the table");
                }
            }
            for (o, v) in &copy {
                keep_own(&mut self.copy, (kind, *o), is[o / 4], *v);
            }
            if !copy.is_empty() && words(kind, &copy) != Some(want) {
                return Err("the shaders' numbers");
            }
        }
        Ok(())
    }

    /// The game's own numbers again where ours still are, once the last are down. Of a kind our snow has by then all but the
    /// size is the snow's.
    fn back(&mut self, base: usize, told: &Told, m: &Mem, words: Words) {
        told.ready.store(false, Ordering::Release);
        if told.flies() || self.table.is_empty() && self.copy.is_empty() {
            return;
        }
        let (table, copy) = (std::mem::take(&mut self.table), std::mem::take(&mut self.copy));
        if m.ptr(base + RVA_KINDS) != Some(self.world[0]) {
            return; // it is gone, and ours with it
        }
        let snows = flakes::falls_beyond();
        for (i, (kind, _)) in BEYOND.iter().enumerate() {
            let entry = self.world[0] + kind * KIND_LEN;
            let (its, sizes) = (snows >> i & 1 != 0, values(entry + SIZES, m).unwrap_or_default());
            let size = |at: usize| sizes.iter().any(|s| (*s..*s + 16).contains(&at));
            let of_it = |at: usize| (entry..entry + KIND_LEN).contains(&at) || only(entry + RATE, m) == Some(at) || size(at);
            for (at, [own, ours]) in table.iter().filter(|(at, _)| if its { size(*at) } else { of_it(*at) }) {
                if m.word(*at) == Some(*ours) {
                    (m.write)(*at, *own);
                }
            }
            if its {
                continue;
            }
            let Some(is) = words(*kind, &[]) else { continue };
            let own: Vec<(usize, u32)> = copy.iter().filter(|((k, o), [_, ours])| k == kind && is[o / 4] == *ours).map(|((_, o), [own, _])| (*o, *own)).collect();
            if !own.is_empty() {
                words(*kind, &own);
            }
        }
    }
}

/// In the shaders' copy: how long one is there at the least (s). The most is [`LONGEST`].
const SHORTEST: usize = 0x20;

/// Where all values of such a list are; None: it has none of its own.
fn values(list: usize, m: &Mem) -> Option<Vec<usize>> {
    let many = m.word(list + 8)? as u16 as usize;
    let keys = m.ptr(list).filter(|_| (1..=MOST_KEYS).contains(&many))?;
    Some((0..many).map(|i| keys + i * KEY_LEN + KEY_VALUE).collect())
}

/// Notes what was there before ours, once.
fn keep_own<T: PartialEq>(all: &mut Vec<(T, [u32; 2])>, at: T, is: u32, ours: u32) {
    match all.iter_mut().find(|k| k.0 == at) {
        // Somebody else's by now, unless it still is ours from before.
        Some((_, k)) => *k = [if is == k[1] { k[0] } else { is }, ours],
        None => all.push((at, [is, ours])),
    }
}

// ------------------------------------------------------------------ where it is

/// A box: its middle, how wide, deep and high it is, and where those point.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Spot {
    middle: [f32; 3],
    sides: [f32; 3],
    axes: [[f32; 3]; 3],
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|i| a[i] * b[i]).sum()
}

impl Spot {
    const NONE: Spot = Spot { middle: [0.0; 3], sides: [0.0; 3], axes: [[0.0; 3]; 3] };

    /// From here to there along these axes about a place.
    fn of((axes, at): ([[f32; 3]; 3], [f32; 3]), ends: [[f32; 2]; 3]) -> Spot {
        let mid = ends.map(|[a, b]| (a + b) * 0.5);
        let middle = std::array::from_fn(|k| at[k] + (0..3).map(|i| axes[i][k] * mid[i]).sum::<f32>());
        Spot { middle, sides: ends.map(|[a, b]| b - a), axes }
    }

    /// Close over the roof and the boot of a car that stands so.
    fn over([lo, hi]: [[f32; 4]; 2], pose: ([[f32; 3]; 3], [f32; 3])) -> Spot {
        let (mid, half) = ((lo[0] + hi[0]) * 0.5, (hi[0] - lo[0]) * 0.5 * ACROSS);
        Spot::of(pose, [[mid - half, mid + half], [lo[1] - BEHIND_IT, lo[1] + (hi[1] - lo[1]) * TO_THE_GLASS], [hi[2] - CLOSE[0], hi[2] + CLOSE[1]]])
    }

    /// The wake of one that goes so fast.
    fn wake([lo, hi]: [[f32; 4]; 2], speed: [f32; 2], pose: ([[f32; 3]; 3], [f32; 3])) -> Spot {
        let long = (speed[0].hypot(speed[1]) * LEAVES).clamp(LONG[0], LONG[1]);
        let up = (lo[2] + hi[2]) * 0.5;
        Spot::of(pose, [[lo[0], hi[0]], [lo[1] - long, lo[1] + (hi[1] - lo[1]) * FROM_THE_BOOT], [up, hi[2] + OVER_IT]])
    }

    /// All about one, however it lies, from the ground up.
    fn about([lo, hi]: [[f32; 4]; 2], pose: ([[f32; 3]; 3], [f32; 3])) -> Spot {
        let its = Spot::of(pose, [0, 1, 2].map(|i| [lo[i], hi[i]])).along(level(pose.0));
        let more = [ASIDE * 2.0, ASIDE * 2.0, ABOVE + BELOW];
        let [x, y, z] = its.middle;
        Spot { middle: [x, y, z + (ABOVE - BELOW) * 0.5], sides: std::array::from_fn(|i| its.sides[i] + more[i]), ..its }
    }

    /// One along other axes that is as long along each as what fills this one: its corners stick out.
    fn along(&self, axes: [[f32; 3]; 3]) -> Spot {
        let sides = axes.map(|a| (0..3).map(|i| (dot(a, self.axes[i]) * self.sides[i]).powi(2)).sum::<f32>().sqrt());
        Spot { sides, axes, ..*self }
    }

    /// The least one along its own axes that has another one, too. As it is, where that would be too long.
    fn with(&self, other: &Spot) -> Spot {
        let to = other.along(self.axes);
        let by = std::array::from_fn(|k| to.middle[k] - self.middle[k]);
        let ends = std::array::from_fn(|i| {
            let (off, a, b) = (dot(self.axes[i], by), self.sides[i] * 0.5, to.sides[i] * 0.5);
            [(-a).min(off - b), a.max(off + b)]
        });
        let all = Spot::of((self.axes, self.middle), ends);
        if all.sides.iter().all(|s| *s < LONGEST_BOX) { all } else { *self }
    }

    fn is_good(&self) -> bool {
        self.middle.iter().all(|v| v.abs() < 2.0e4) && self.sides.iter().all(|s| (0.1..60.0).contains(s))
    }
}

/// The way a vehicle faces, or its roof where it stands on its nose, on level ground.
fn level(axes: [[f32; 3]; 3]) -> [[f32; 3]; 3] {
    let long = |a: [f32; 3]| a[0].hypot(a[1]);
    let a = if long(axes[1]) > 0.4 { axes[1] } else { axes[2] };
    let [x, y] = [a[0], a[1]].map(|v| v / long(a).max(1.0e-3));
    [[y, -x, 0.0], [x, y, 0.0], [0.0, 0.0, 1.0]]
}

/// How many times as large as a usual car one is, from above.
fn large([lo, hi]: [[f32; 4]; 2]) -> f32 {
    ((hi[0] - lo[0]) * (hi[1] - lo[1]) / USUAL_CAR).clamp(LARGER[0], LARGER[1])
}

/// How much powder comes at a moment (s), against the most of it.
fn gust(t: f32) -> f32 {
    CALM + (1.0 - CALM) * ((t * 7.3).sin() * (t * 2.9 + 1.0).sin()).abs().sqrt()
}

// ------------------------------------------------------------------ how much of it

/// What is made as one of the kinds.
#[derive(Clone, Copy, Debug)]
struct Wisp {
    /// So many flakes are still to come. How long ago the last were made (s), and how many are in this frame.
    owed: f32,
    since: f32,
    makes: f32,
    spot: Spot,
    /// What was put in for the last frame.
    put: [f32; 6],
}

impl Wisp {
    const NONE: Wisp = Wisp { owed: 0.0, since: f32::MAX, makes: 0.0, spot: Spot::NONE, put: [0.0; 6] };

    /// So many come in this frame, if they are enough.
    fn comes(&mut self, n: f32) {
        if n >= AT_LEAST {
            self.makes = n.min(AT_MOST).floor();
            (self.owed, self.since) = (self.owed - self.makes, 0.0);
        }
    }
}

/// All there is of it now.
struct Air {
    /// The car the powder is off, how strong that is and is to be (0 to 1), and how upright it stands. And how long none is
    /// looked for, as that one was too far off (s).
    car: Option<Losing>,
    strong: f32,
    to: f32,
    up: f32,
    rests: f32,
    /// The vehicle that lost all of its snow last, and how many lumps come in a second.
    fell: Option<(usize, u32)>,
    fast: f32,
    time: f32,
    wisps: [Wisp; LOOKS.len()],
    /// The log has had how it is.
    said: bool,
}

impl Air {
    const fn new() -> Air {
        Air { car: None, strong: 0.0, to: 0.0, up: 1.0, rests: 0.0, fell: None, fast: 0.0, time: 0.0, wisps: [Wisp::NONE; LOOKS.len()], said: false }
    }

    /// Whether any of a kind is in the air, or about to be.
    fn flies(&self, i: usize) -> bool {
        let w = &self.wisps[i];
        w.makes > 0.0 || w.owed >= AT_LEAST || w.since <= LOOKS[i].lives[1] || i != LUMPS && self.strong > 0.0
    }

    /// `passed` seconds later: how many flakes come in this frame. `may`: what may be seen, and how much of it. `cars`: those
    /// that lose snow and how strong it is off each, if that is known now. `fell`: what fell off at once.
    fn goes_on(&mut self, passed: f32, (what, much): (u8, f32), cars: Option<&[(Losing, f32)]>, fell: &[Falling]) {
        self.time = (self.time + passed) % 1000.0;
        self.rests = (self.rests - passed).max(0.0);
        for w in &mut self.wisps {
            (w.since, w.makes) = (w.since + passed, 0.0);
            if what == 0 {
                w.owed = 0.0;
            }
        }
        if what & TRAIL == 0 {
            (self.strong, self.to) = (0.0, 0.0);
        } else if let Some(cars) = cars {
            let down = self.strong == 0.0 && [OVER, WAKE].iter().all(|i| !self.flies(*i));
            if self.car.is_none() || down {
                self.car = cars.iter().find(|c| c.1 >= LEAST && self.rests == 0.0).map(|c| c.0);
                self.up = 1.0;
            }
            let now = self.car.and_then(|c| cars.iter().find(|(l, _)| (l.entity, l.id) == (c.entity, c.id)));
            self.car = now.map(|c| c.0).or(self.car);
            self.to = now.map_or(0.0, |c| c.1);
        }
        let to = if self.up > UPRIGHT && self.to >= LEAST { self.to } else { 0.0 };
        self.strong += (to - self.strong).clamp(-EASES * passed, EASES * passed);
        if let Some(c) = self.car {
            let speed = c.speed[0].hypot(c.speed[1]);
            for i in [OVER, WAKE] {
                let fast = (speed * EACH[i]).min(MOST[i]) * large(c.sides) * self.strong * much * gust(self.time + i as f32);
                let w = &mut self.wisps[i];
                w.owed = (w.owed + fast * passed).min(AT_MOST);
                w.comes(w.owed);
            }
        }
        for f in fell.iter().filter(|_| what & FALLEN != 0) {
            let w = &mut self.wisps[LUMPS];
            let same = self.fell == Some((f.entity, f.id)) && w.since < 1.0;
            let free = w.owed < AT_LEAST && w.since > LOOKS[LUMPS].lives[1] * 0.6;
            let Some(pose) = pose(f.entity, f.id).filter(|_| same || free) else { continue };
            let spot = Spot::about(f.sides, pose);
            w.spot = if same { w.spot.with(&spot) } else { spot };
            w.owed = if same { w.owed } else { 0.0 } + f.much.clamp(0.0, 1.0) * ALL_OF_IT * large(f.sides) * much;
            (self.fell, self.fast) = (Some((f.entity, f.id)), w.owed / FALLS_IN);
        }
        let w = &mut self.wisps[LUMPS];
        w.comes((self.fast * passed).min(w.owed));
    }
}

// ------------------------------------------------------------------ the game's thread

/// Longer than the game keeps any record of which nothing comes any more (s).
const OVER_NOW: f32 = 60.0;

/// Whether that is one of our records: nobody else is to change it.
pub(super) fn is_its(record: usize) -> bool {
    record != 0 && TOLD.records.iter().any(|r| r.load(Ordering::Acquire) == record)
}

/// In each frame that has hail, right after the game kept its record of that: ours are kept in the same way, as long as
/// any of theirs is in the air.
pub(super) fn keep(base: usize, passed: f32, keeps: Keeps) {
    if TOLD.ready.load(Ordering::Acquire) || TOLD.flies() {
        let now = ticks();
        kept(base, &TOLD, (passed, now), losing(now).as_deref(), keeps, &HERE);
    }
}

fn kept(base: usize, told: &Told, (passed, now): (f32, u64), cars: Option<&[(Losing, f32)]>, keeps: Keeps, m: &Mem) {
    let Ok(mut air) = told.air.try_lock() else { return };
    let air = &mut *air;
    let fell = told.fell.try_lock().map(|mut all| std::mem::take(&mut *all)).unwrap_or_default();
    let fell: Vec<Falling> = fell.into_iter().filter(|f| now.saturating_sub(f.0) < JUST).map(|f| f.1).collect();
    let passed = if passed.is_finite() { passed.clamp(0.0, 0.1) } else { 0.0 };
    if passed > 0.0 {
        air.goes_on(passed, told.now(now), cars, &fell);
    } else {
        air.wisps.iter_mut().for_each(|w| w.makes = 0.0); // the game stands still
    }
    let table = m.ptr(base + RVA_KINDS).filter(|_| m.word(base + RVA_KINDS_COUNT) == Some(KINDS));
    let part = |i: usize| {
        // So many thousands in a second times this the game makes. In a table made anew that is another number.
        let ours = air.wisps[i].makes > 0.0 && table.and_then(|t| come(t + BEYOND[i].0 * KIND_LEN, 1.0, m)) == Some(RATE_OF);
        if ours { ((air.wisps[i].makes + 0.5) / (RATE_OF * 1000.0 * passed)).min(1.0) } else { 0.0 }
    };
    let parts: [f32; LOOKS.len()] = std::array::from_fn(part);
    // Our snow has these kinds by now.
    let snows = flakes::falls_beyond();
    let kind = |i: usize| if air.flies(i) && snows >> i & 1 == 0 { BEYOND[i].0 as i32 } else { -1 };
    let one = |kind: i32, begins: u8, record: *mut usize| {
        let i = told.records.iter().position(|r| r.as_ptr() == record).unwrap_or(LUMPS);
        // One of which none is left is gone at once, and not kept for as long as rain would be there.
        let (passed, part) = if kind < 0 { (OVER_NOW, 0.0) } else { (passed, parts[i]) };
        keeps(Asks { passed, kind, begins: begins != 0, hard: 1.0, part }, record);
    };
    keep_ours(base, &told.records, kind, one, m);
}

/// In each frame, right before the game puts its numbers where the thread that draws takes them: as long as snow comes off
/// anything it has a record of hail, of which none comes, and the pass that draws it is on.
pub(super) fn comes(base: usize) {
    if (TOLD.ready.load(Ordering::Acquire) || TOLD.flies() || TOLD.hail.load(Ordering::Acquire))
        && let Some(keeps) = flakes::keeper()
    {
        let now = ticks();
        let wants = TOLD.now(now).0 & TRAIL != 0 && losing(now).is_some_and(|cars| cars.iter().any(|c| c.1 >= LEAST));
        let fell = || TOLD.fell.try_lock().is_ok_and(|all| all.iter().any(|f| now.saturating_sub(f.0) < JUST));
        hails(base, &TOLD, wants || TOLD.now(now).0 & FALLEN != 0 && fell(), &keeps, &HERE);
    }
}

fn hails(base: usize, told: &Told, wants: bool, keeps: Keeps, m: &Mem) {
    // The game forgets all records at once with the memory they are in.
    for r in told.records.iter().filter(|r| !listed(base, r.load(Ordering::Acquire), m)) {
        r.store(0, Ordering::Release);
    }
    let some = wants || told.flies();
    if !some && !told.hail.load(Ordering::Acquire) {
        return;
    }
    let at = base + RVA_FALLS;
    let there = m.ptr(at);
    // The game's own hail, or snow: that is kept by whoever has it fall.
    let others = there.is_some_and(|r| m.word(r) != Some(SNOW as u32) || m.float(r + PART) != Some(0.0));
    let ask = |passed: f32, kind: i32| Asks { passed, kind, begins: kind >= 0 && there.is_none(), hard: 0.0, part: 0.0 };
    if some {
        if !others {
            keeps(ask(0.0, SNOW as i32), at as *mut usize);
        }
        told.hail.store(true, Ordering::Release);
        if rd::<u8>(base + RVA_DRAWPASS) == Some(0) && wr::<u8>(base + RVA_DRAWPASS, 1) {
            told.pass.store(true, Ordering::Release);
        }
        return;
    }
    told.hail.store(false, Ordering::Release);
    if there.is_some() && !others {
        keeps(ask(OVER_NOW, -1), at as *mut usize);
    }
    if told.pass.swap(false, Ordering::AcqRel) && FLAGS.load(Ordering::Acquire).max(0) & FALLING == 0 {
        wr::<u8>(base + RVA_DRAWPASS, 0);
    }
}

/// Right after that: in this frame the boxes of our kinds are at the cars.
pub(super) fn goes(base: usize) {
    if TOLD.flies() && flakes::falls_beyond() == 0 {
        put_in(base, &TOLD, &HERE);
    }
}

fn put_in(base: usize, told: &Told, m: &Mem) {
    let Ok(mut air) = told.air.try_lock() else { return };
    let records = told.records.each_ref().map(|r| r.load(Ordering::Acquire));
    if let Err(why) = air.put(base, records, told, m) {
        // None comes where the game would have it, in front of the camera.
        records.iter().filter(|r| **r != 0).for_each(|r| _ = (m.write)(r + PART, 0));
        told.ends(why);
    }
}

/// Three numbers, as the game has them side by side.
fn three(at: usize, m: &Mem) -> Option<[f32; 3]> {
    Some([m.float(at)?, m.float(at + 4)?, m.float(at + 8)?]).filter(|v| v.iter().all(|v| v.is_finite()))
}

fn put_three(at: usize, v: [f32; 3], m: &Mem) {
    v.iter().enumerate().for_each(|(i, v)| _ = (m.write)(at + i * 4, v.to_bits()));
}

impl Air {
    fn put(&mut self, base: usize, records: [usize; LOOKS.len()], told: &Told, m: &Mem) -> Result<(), &'static str> {
        let frame = m.ptr(base + RVA_FRAME).ok_or("where a frame's numbers are")?;
        let table = m.ptr(base + RVA_KINDS).ok_or("the table")?;
        let [Some(right), Some(ahead), Some(up)] = RVA_AXES.map(|at| three(base + at, m)) else { return Err("where the camera looks") };
        let its = [right, ahead, up];
        let square = |i: usize, k: usize| (dot(its[i], its[k]) - if i == k { 1.0 } else { 0.0 }).abs() < 0.02;
        if !(0..3).all(|i| (0..3).all(|k| square(i, k))) {
            return Err("where the camera looks");
        }
        if let Some(c) = self.car
            && let Some(pose) = pose(c.entity, c.id)
        {
            self.up = pose.0[2][2];
            self.wisps[OVER].spot = Spot::over(c.sides, pose);
            self.wisps[WAKE].spot = Spot::wake(c.sides, c.speed, pose);
        }
        // With nothing else in the air the boxes can lie as the car does, or level while lumps come down. There is one set
        // of axes for all.
        let alone = self.alone(base, records, m);
        let first = [(LUMPS, self.wisps[LUMPS].since < LOOKS[LUMPS].lives[0]), (OVER, self.car.is_some()), (LUMPS, true)].into_iter().find(|f| f.1 && records[f.0] != 0);
        let to = first.filter(|_| alone).map_or(its, |f| self.wisps[f.0].spot.axes);
        let mut far = false;
        for (i, w) in self.wisps.iter_mut().enumerate().filter(|(i, _)| records[*i] != 0) {
            if m.float(table + BEYOND[i].0 * KIND_LEN + DEPTH) != Some(OWN_DEPTH) {
                (m.write)(records[i] + PART, 0); // a world made anew: they are not ours there
                continue;
            }
            let at = frame + BEYOND[i].0 * FRAME_LEN;
            let (Some(middle), Some(sides)) = (three(at + MIDDLE, m), three(at + BOX, m)) else { return Err("a frame's box") };
            let is = [middle[0], middle[1], middle[2], sides[0], sides[1], sides[2]];
            let mut near = true;
            if is != w.put {
                // The game's own: as deep as the table says, and right before the camera.
                if (sides[1] / OWN_DEPTH - 1.0).abs() > 0.5 {
                    return Err("a frame's box");
                }
                let eyes: [f32; 3] = std::array::from_fn(|k| middle[k] - ahead[k] * sides[1] * 0.5 - w.spot.middle[k]);
                near = dot(eyes, eyes) < NEAR * NEAR;
            }
            let spot = w.spot.along(to);
            if !near || !spot.is_good() {
                (m.write)(records[i] + PART, 0);
                far |= i != LUMPS;
                continue;
            }
            put_three(at + MIDDLE, spot.middle, m);
            put_three(at + BOX, spot.sides, m);
            put_three(at + FALLS.start, [LOOKS[i].sinks[0], LOOKS[i].sinks[1], LOOKS[i].wind], m);
            w.put = [spot.middle[0], spot.middle[1], spot.middle[2], spot.sides[0], spot.sides[1], spot.sides[2]];
            if w.makes > 0.0 && !std::mem::replace(&mut self.said, true) {
                told.says(format!(
                    "{:.0} come now (kind {}) in a box of {:.1} x {:.1} x {:.1} m at {:.1} {:.1} {:.1}; the game had {:.1} x {:.1} x {:.1} m at {:.1} {:.1} {:.1}; alone {alone}, as large as {:?}",
                    w.makes, BEYOND[i].0, spot.sides[0], spot.sides[1], spot.sides[2], spot.middle[0], spot.middle[1], spot.middle[2],
                    is[3], is[4], is[5], is[0], is[1], is[2], [0, 4].map(|o| m.float(base + RVA_SIZES + o).unwrap_or(f32::NAN))
                ));
            }
        }
        if far {
            (self.car, self.strong, self.to, self.rests) = (None, 0.0, 0.0, 0.5);
        }
        if alone {
            RVA_AXES.iter().zip(to).for_each(|(at, axis)| put_three(base + at, axis, m));
            // How large the weather has its drops, of which there are none now.
            for at in [RVA_SIZES, RVA_SIZES + 4].map(|at| base + at) {
                if m.float(at).is_none_or(|v| !(0.3..3.0).contains(&v)) {
                    (m.write)(at, 1.0f32.to_bits());
                }
            }
        }
        Ok(())
    }

    /// Whether nothing else falls in this frame: all records are ours, or have nothing to come.
    fn alone(&self, base: usize, records: [usize; LOOKS.len()], m: &Mem) -> bool {
        let many = m.word(base + RVA_LIST_COUNT).unwrap_or(u32::MAX);
        let none = |r: usize| m.float(r + PART) == Some(0.0) || m.float(r + HARD) == Some(0.0);
        many <= MOST_ALL && (0..many as usize).all(|i| m.ptr(base + RVA_LIST + i * 8).is_some_and(|r| records.contains(&r) || none(r)))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;

    use super::super::drops::Record;
    use super::super::mem::WRITES;
    use super::super::there;
    use super::*;

    const AT: usize = 0x1_4000_0000;
    const TABLE: usize = 0x2_0000_0000;
    const KEYS: usize = 0x3_0000_0000;
    const FRAME: usize = 0x4_0000_0000;
    const RECORDS: usize = 0x5_0000_0000;
    const CAR: usize = 0x6000_0000;
    const RVA_ALL: usize = 0x9E6_FEC8;
    const RVA_ALL_COUNT: usize = 0x9E6_FFC8;
    const LEFT: usize = 0x28;
    /// Where the game has the lists' only keys, by the kind.
    const LISTS: [(usize, f32); 2] = [(RATE, 1.5), (SIZES, 2.0)];
    const SIDES: [[f32; 4]; 2] = [[-0.95, -2.35, -0.6, 0.0], [0.95, 2.35, 0.9, 0.0]];

    /// The game as far as it is read and written here.
    struct World {
        words: RefCell<HashMap<usize, u32>>,
        copies: RefCell<Vec<Record>>,
        made: Cell<usize>,
        told: Told,
        now: Cell<u64>,
        /// Where the camera is and how far it looks down (rad).
        eyes: Cell<[f32; 3]>,
        down: Cell<f32>,
        /// How many times as deep a frame's boxes are as the table says.
        odd: Cell<f32>,
    }

    impl World {
        fn new() -> World {
            let w = World { words: RefCell::default(), copies: RefCell::default(), made: Cell::new(0), told: Told::new(), now: Cell::new(50_000), eyes: Cell::new([100.0, 192.0, 12.5]), down: Cell::new(0.2), odd: Cell::new(1.0) };
            w.set(AT + RVA_ALL_COUNT, 0);
            w.set_ptr(AT + RVA_FALLS, 0);
            w.set_ptr(AT + RVA_FRAME, FRAME);
            [RVA_SIZES, RVA_SIZES + 4].iter().for_each(|o| w.put(AT + o, 0.0));
            there(AT + RVA_DRAWPASS, 0u8);
            WRITES.set(true);
            w.table();
            w
        }
        /// The table and the shaders' copy, as the game makes them.
        fn table(&self) {
            self.set(AT + RVA_KINDS_COUNT, KINDS);
            self.set_ptr(AT + RVA_KINDS, TABLE);
            *self.copies.borrow_mut() = (0..KINDS as usize).map(|k| std::array::from_fn(|i| (k * 0x1000 + i) as u32)).collect();
            for (kind, name) in BEYOND.into_iter().chain([(SNOW, SNOW_NAME)]) {
                let at = TABLE + kind * KIND_LEN;
                self.set(at, name);
                LIKE_OURS.into_iter().flat_map(|o| o.step_by(4)).for_each(|o| self.set(at + o, (kind << 16 | o) as u32));
                self.put(at + DEPTH, if kind == SNOW { OWN_DEPTH } else { 12.0 });
                [(LIVES, 3.0), (LIVES + 4, 6.0)].iter().for_each(|(o, v)| self.put(at + o, *v));
                for (o, v) in LISTS {
                    let (key, many) = (KEYS + kind * 0x1000 + o, 1 + usize::from(o == SIZES && kind == 1));
                    self.set_ptr(at + o, key);
                    self.set(at + o + 8, many as u32 | 9 << 16);
                    (0..8 * many).for_each(|i| self.put(key + i * 4, if i % 8 < 4 { i as f32 } else { v }));
                }
            }
            let hail = &mut self.copies.borrow_mut()[SNOW];
            for (o, v) in [(SHORTEST, 3.0f32), (LONGEST.0, 6.0), (0xFC, 0.15), (0x100, 0.3), (0x104, 0.36), (DEPTH_COPY, 27.0)] {
                hail[o / 4] = v.to_bits();
            }
            (hail[0xE4 / 4], hail[0]) = (0x18, 7);
        }
        fn set(&self, at: usize, v: u32) {
            self.words.borrow_mut().insert(at, v);
        }
        fn set_ptr(&self, at: usize, v: usize) {
            self.set(at, v as u32);
            self.set(at + 4, (v >> 32) as u32);
        }
        fn put(&self, at: usize, v: f32) {
            self.set(at, v.to_bits());
        }
        fn word(&self, at: usize) -> u32 {
            self.words.borrow().get(&at).copied().unwrap_or_else(|| panic!("nothing at {at:#x}"))
        }
        fn float(&self, at: usize) -> f32 {
            f32::from_bits(self.word(at))
        }
        fn ptr(&self, at: usize) -> usize {
            self.word(at) as usize | (self.word(at + 4) as usize) << 32
        }
        fn run<T>(&self, f: impl FnOnce(&Mem, Words) -> T) -> T {
            let write = |at: usize, v: u32| {
                assert!(self.words.borrow().contains_key(&at), "nothing at {at:#x}");
                self.set(at, v);
                true
            };
            f(&Mem { read: &|at| self.words.borrow().get(&at).copied(), write: &write, byte: &|_, _| false }, &|kind, put| {
                let copy = &mut self.copies.borrow_mut()[kind];
                put.iter().for_each(|(at, v)| copy[at / 4] = *v);
                Some(*copy)
            })
        }
        /// The worker's look.
        fn look(&self, k: &mut Kinds, on: bool, glow: f32) -> bool {
            self.run(|m, words| k.see(AT, &self.told, on, (glow, 7), m, words))
        }
        fn may(&self, what: u8, much: f32) {
            (self.told.may.store(what, Ordering::Release), self.told.much.store(much.to_bits(), Ordering::Release), self.told.at.store(self.now.get(), Ordering::Release));
        }
        /// A car that faces north and drives on so fast.
        fn car(&self, id: u32, at: [f32; 3], fast: f32) -> (Losing, f32) {
            there(CAR + 0x9C, id);
            there(CAR + 0x40, [[1.0f32, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [at[0], at[1], at[2], 0.0]]);
            (Losing { entity: CAR, id, sides: SIDES, speed: [0.0, fast], loses: 1.0, left: 1.0 }, 1.0)
        }
        /// The game's function that keeps a record: made with the first drops, gone 5 s after the last.
        fn keeps(&self, a: Asks, record: *mut usize) {
            let its = record as usize == AT + RVA_FALLS;
            // SAFETY: one of ours.
            let mut is = if its { self.ptr(AT + RVA_FALLS) } else { unsafe { *record } };
            let (all, n) = (|i: usize| AT + RVA_ALL + i * 8, self.word(AT + RVA_ALL_COUNT) as usize);
            assert!((0.0..=1.0).contains(&a.part), "{a:?}");
            if a.kind < 0 {
                assert!(is != 0, "asked for what is not there");
                self.put(is + PART, 0.0);
                self.put(is + LEFT, self.float(is + LEFT) - a.passed);
                if self.float(is + LEFT) < 0.0 {
                    let left: Vec<usize> = (0..n).map(|i| self.ptr(all(i))).filter(|r| *r != is).collect();
                    left.iter().enumerate().for_each(|(i, r)| self.set_ptr(all(i), *r));
                    self.set(AT + RVA_ALL_COUNT, left.len() as u32);
                    is = 0;
                }
            } else {
                assert_eq!(a.begins, is == 0);
                if is == 0 {
                    is = RECORDS + self.made.replace(self.made.get() + 1) * 0x40;
                    self.set_ptr(all(n), is);
                    self.set(AT + RVA_ALL_COUNT, n as u32 + 1);
                }
                self.set(is, a.kind as u32);
                [(PART, a.part), (HARD, a.hard), (LEFT, 5.0)].iter().for_each(|(o, v)| self.put(is + o, *v));
            }
            if its {
                self.set_ptr(AT + RVA_FALLS, is);
            } else {
                // SAFETY: as above.
                unsafe { *record = is };
            }
        }
        /// A frame of the game, so long after the last (ms): how many flakes of each of the three kinds it makes.
        fn frame(&self, ms: f32, cars: &[(Losing, f32)]) -> [u32; 3] {
            self.now.set(self.now.get() + ms as u64);
            let keeps = |a: Asks, record: *mut usize| self.keeps(a, record);
            if self.ptr(AT + RVA_FALLS) != 0 {
                // No weather asks for hail.
                self.keeps(Asks { passed: ms / 1000.0, kind: -1, begins: false, hard: 0.0, part: 0.0 }, (AT + RVA_FALLS) as *mut usize);
                self.run(|m, _| kept(AT, &self.told, (ms / 1000.0, self.now.get()), Some(cars), &keeps, m));
            }
            let fell = !self.told.fell.lock().unwrap().is_empty();
            let wants = self.told.now(self.now.get()).0 != 0 && (fell || cars.iter().any(|c| c.1 >= LEAST));
            self.run(|m, _| hails(AT, &self.told, wants, &keeps, m));
            // Its numbers for this frame.
            let (sin, cos) = (-self.down.get()).sin_cos();
            let axes = [[1.0, 0.0, 0.0], [0.0, cos, sin], [0.0, -sin, cos]];
            RVA_AXES.iter().zip(axes).for_each(|(at, axis)| (0..3).for_each(|i| self.put(AT + at + i * 4, axis[i])));
            for (kind, _) in BEYOND {
                let (at, deep) = (FRAME + kind * FRAME_LEN, self.float(TABLE + kind * KIND_LEN + DEPTH) * self.odd.get());
                (0..3).for_each(|i| self.put(at + MIDDLE + i * 4, self.eyes.get()[i] + axes[1][i] * deep * 0.5));
                [deep * 1.66, deep, deep * 0.93].iter().enumerate().for_each(|(i, v)| self.put(at + BOX + i * 4, *v));
                (0..3).for_each(|i| self.put(at + FALLS.start + i * 4, 9.0));
            }
            let n = self.word(AT + RVA_ALL_COUNT) as usize;
            self.set(AT + RVA_LIST_COUNT, n as u32);
            (0..n * 8).step_by(4).for_each(|o| self.set(AT + RVA_LIST + o, self.word(AT + RVA_ALL + o)));
            if self.told.flies() {
                self.run(|m, _| put_in(AT, &self.told, m));
            }
            // What makes them.
            let mut all = [0; 3];
            for at in (0..n).map(|i| self.ptr(AT + RVA_LIST + i * 8)) {
                let kind = self.word(at) as usize;
                let made = (ms * self.float(KEYS + kind * 0x1000 + RATE + 0x10) * self.float(at + PART)) as u32;
                match BEYOND.iter().position(|k| k.0 == kind) {
                    Some(i) => all[i] += made,
                    None => assert_eq!(made, 0),
                }
            }
            all
        }
        /// Where a kind's box is in this frame, and how large.
        fn box_of(&self, i: usize) -> [[f32; 3]; 2] {
            [MIDDLE, BOX].map(|o| std::array::from_fn(|k| self.float(FRAME + BEYOND[i].0 * FRAME_LEN + o + k * 4)))
        }
        fn own(&self) -> (Vec<(usize, u32)>, Vec<Record>) {
            let mut all: Vec<(usize, u32)> = self.words.borrow().iter().map(|(at, v)| (*at, *v)).filter(|w| (TABLE..FRAME).contains(&w.0)).collect();
            all.sort_unstable();
            (all, self.copies.borrow().clone())
        }
        fn records(&self) -> usize {
            self.word(AT + RVA_ALL_COUNT) as usize
        }
    }

    /// As many as they are to be, however many frames there are; at the car, wherever that is by then; and once its
    /// snow is off all is as the game had it.
    #[test]
    fn powder_comes_off_a_car_and_then_all_is_the_games_again() {
        for ms in [6.94f32, 16.7, 33.3] {
            let (w, mut k) = (World::new(), Kinds::default());
            let own = w.own();
            assert!(!w.look(&mut k, false, 1.0) && w.own() == own && !w.told.ready.load(Ordering::Acquire));
            assert!(!w.look(&mut k, true, 1.0) && w.told.ready.load(Ordering::Acquire));
            let (mut made, mut t, mut y) = ([0; 3], 0.0f32, 200.0);
            while t < 3.0 {
                (t, y) = (t + ms / 1000.0, y + 15.0 * ms / 1000.0);
                w.eyes.set([100.0, y - 7.0, 12.5]);
                w.may(TRAIL | FALLEN, 1.0);
                let car = w.car(5, [100.0, y, 10.0], 15.0);
                let is = w.frame(ms, &[car]);
                if t > 1.0 {
                    (0..3).for_each(|i| made[i] += is[i]);
                    // Close over the roof, and behind.
                    let ([over, size], [wake, _]) = (w.box_of(OVER), w.box_of(WAKE));
                    assert!((over[0] - 100.0).abs() < 0.01 && (over[2] - 10.96).abs() < 0.01 && size[2] < 0.3 && (y - 2.7..y).contains(&over[1]), "{over:?} {size:?}");
                    assert!(wake[1] < over[1] && wake[2] < over[2]);
                    assert_eq!(rd::<u8>(AT + RVA_DRAWPASS), Some(1));
                    // The boxes lie as the car does, not as the camera looks.
                    assert_eq!((w.float(AT + RVA_AXES[1] + 4), w.float(AT + RVA_AXES[2] + 8)), (1.0, 1.0));
                }
            }
            let much = |i: usize| (1000..3000).map(|n| gust(n as f32 / 1000.0 + i as f32)).sum::<f32>() / 1000.0 * EACH[i] * 15.0;
            for i in [OVER, WAKE] {
                assert!((made[i] as f32 / much(i) - 1.0).abs() < 0.06, "{ms} {i}: {} {}", made[i], much(i));
            }
            assert_eq!((made[LUMPS], w.records()), (0, 3)); // the hail is the third
            // Its snow is off: what is in the air comes down, then there is nothing of it left.
            (0..90).for_each(|_| _ = (w.may(TRAIL | FALLEN, 1.0), w.frame(16.7, &[])));
            assert_eq!((w.records(), w.told.flies(), rd::<u8>(AT + RVA_DRAWPASS)), (0, false, Some(0)));
            w.look(&mut k, false, 1.0);
            assert!(w.own() == own);
        }
    }

    /// What falls off at once stays where the car was, comes in a moment, and what comes right after adds to it.
    #[test]
    fn lumps_fall_where_the_car_was() {
        let (w, mut k) = (World::new(), Kinds::default());
        w.look(&mut k, true, 1.0);
        let fell = |w: &World, much: f32| w.told.fell.lock().unwrap().push((w.now.get(), Falling { entity: CAR, id: 5, sides: SIDES, much }));
        let (mut all, mut spots) = (0, Vec::new());
        for i in 0..150 {
            w.may(FALLEN, 1.0);
            w.car(5, [100.0, 200.0 + i as f32 * 0.1, 10.0], 6.0);
            if i == 10 {
                fell(&w, 0.5);
            }
            all += w.frame(16.7, &[])[LUMPS];
            if w.told.records[LUMPS].load(Ordering::Acquire) != 0 {
                spots.push(w.box_of(LUMPS));
            }
        }
        assert!((1300..=1405).contains(&all), "{all}");
        // All about it, down to the ground, and level however the camera looks.
        let [at, size] = spots[1];
        assert!((at[0] - 100.0).abs() < 0.01 && (201.0..201.5).contains(&at[1]) && at[2] - size[2] * 0.5 < 9.1 && size[0] > 2.8 && size[1] > 5.5, "{at:?} {size:?}");
        assert!(spots.iter().all(|s| *s == spots[0]) && spots.len() > 60);
        assert_eq!((w.records(), w.told.flies()), (0, false));
        // Twice in a moment, as the car slides on: one longer box, and all of both.
        let mut all = 0;
        for i in 0..150 {
            w.may(FALLEN, 1.0);
            w.car(5, [100.0, 300.0 + i as f32 * 0.1, 10.0], 6.0);
            w.eyes.set([100.0, 292.0, 12.5]);
            if i == 0 || i == 12 {
                fell(&w, 0.4);
            }
            all += w.frame(16.7, &[])[LUMPS];
        }
        assert!((2050..=2250).contains(&all), "{all}");
        // Nor in a cutscene, or with the option off.
        fell(&w, 1.0);
        w.may(0, 0.0);
        assert_eq!((0..30).map(|_| w.frame(16.7, &[])[LUMPS]).sum::<u32>(), 0);
        assert_eq!(w.records(), 0);
    }

    /// One too far off, one on its side, and none while nobody says that any may be seen.
    #[test]
    fn it_comes_only_where_it_can_be_seen() {
        let (w, mut k) = (World::new(), Kinds::default());
        w.look(&mut k, true, 1.0);
        let runs = |at: [f32; 3], up: f32| {
            let car = w.car(5, at, 15.0);
            there(CAR + 0x40, [[1.0f32, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, up, 0.0], [at[0], at[1], at[2], 0.0]]);
            (0..120).map(|_| (w.may(TRAIL, 1.0), w.frame(16.7, &[car])).1.iter().sum::<u32>()).sum::<u32>()
        };
        assert!(runs([100.0, 200.0, 10.0], 1.0) > 10_000);
        assert_eq!(runs([100.0, 260.0, 10.0], 1.0), 0);
        assert!(runs([100.0, 205.0, 10.0], 1.0) > 8_000);
        assert!(runs([100.0, 200.0, 10.0], -1.0) < 3000); // what is on the way as it turns over
        (0..120).for_each(|_| _ = w.frame(16.7, &[]));
        // The script says nothing any more.
        w.now.set(w.now.get() + FRESH + 1);
        let car = w.car(5, [100.0, 200.0, 10.0], 15.0);
        assert_eq!((0..60).map(|_| w.frame(16.7, &[car]).iter().sum::<u32>()).sum::<u32>(), 0);
    }

    /// With numbers that are not the ones known none comes, and it is over for good.
    #[test]
    fn what_is_not_as_known_ends_it() {
        let (w, mut k) = (World::new(), Kinds::default());
        w.look(&mut k, true, 1.0);
        let car = w.car(5, [100.0, 200.0, 10.0], 15.0);
        w.may(TRAIL, 1.0);
        (0..40).for_each(|_| _ = w.frame(16.7, &[car]));
        assert!(w.told.flies() && !w.told.over.load(Ordering::Acquire));
        w.odd.set(3.0);
        assert_eq!(w.frame(16.7, &[car]), [0; 3]);
        assert!(w.told.over.load(Ordering::Acquire) && w.told.news.lock().unwrap().is_some());
        (0..90).for_each(|_| _ = (w.may(TRAIL, 1.0), assert_eq!(w.frame(16.7, &[car]), [0; 3])));
        assert_eq!((w.records(), w.look(&mut k, true, 1.0), w.told.ready.load(Ordering::Acquire)), (0, false, false));
        // Another hail than the one known: nothing is written at all.
        let (w, mut k) = (World::new(), Kinds::default());
        w.copies.borrow_mut()[SNOW][0xE4 / 4] = 9;
        let own = w.own();
        assert!(!w.look(&mut k, true, 1.0) && w.own() == own && !w.told.ready.load(Ordering::Acquire));
    }

    /// The light goes as they fly. A new world has the game's own again: none comes until it is ours, too.
    #[test]
    fn they_glow_with_the_light_and_begin_anew_with_each_world() {
        let (w, mut k) = (World::new(), Kinds::default());
        w.look(&mut k, true, 1.0);
        let car = w.car(5, [100.0, 200.0, 10.0], 15.0);
        let runs = |n: usize| (0..n).map(|_| (w.may(TRAIL, 1.0), w.frame(16.7, &[car])).1.iter().sum::<u32>()).sum::<u32>();
        assert!(runs(40) > 1000 && w.look(&mut k, true, 6.0) && w.told.ready.load(Ordering::Acquire));
        assert!(BEYOND.iter().all(|k| f32::from_bits(w.copies.borrow()[k.0][0x98 / 4]) == 6.0));
        w.table();
        let own = w.own();
        assert_eq!(runs(20), 0);
        // While they still count as in the air nothing else is changed.
        w.look(&mut k, true, 1.0);
        assert!(w.own() == own);
        (0..120).for_each(|_| _ = w.frame(16.7, &[]));
        w.look(&mut k, true, 1.0);
        let made = runs(40);
        assert!(w.own() != own && made > 1000, "{made}");
        (0..120).for_each(|_| _ = w.frame(16.7, &[]));
        w.look(&mut k, false, 1.0);
        assert!(w.own() == own);
    }

    /// Beside something else that falls the camera's axes stay, and the boxes lie along them.
    #[test]
    fn the_axes_are_the_cars_only_where_nothing_else_falls() {
        let c = std::f32::consts::FRAC_1_SQRT_2;
        let turned = [[c, c, 0.0], [-c, c, 0.0], [0.0, 0.0, 1.0]];
        let its = Spot::over(SIDES, (turned, [0.0; 3]));
        assert!((its.along(turned).sides[1] - its.sides[1]).abs() < 1e-4 && its.along(level(turned)) == its.along(turned));
        let other = its.along([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
        assert!((other.sides[0] - other.sides[1]).abs() < 1e-3 && other.sides[1] < its.sides[1] && other.sides[2] == its.sides[2]);
        let (w, mut k) = (World::new(), Kinds::default());
        w.look(&mut k, true, 1.0);
        let car = w.car(5, [100.0, 200.0, 10.0], 15.0);
        (0..30).for_each(|_| _ = (w.may(TRAIL, 1.0), w.frame(16.7, &[car])));
        assert_eq!(w.float(AT + RVA_AXES[1] + 8), 0.0);
        assert_eq!(w.float(AT + RVA_SIZES), 1.0);
        // Some rain, by a record of the game's.
        let (rain, n) = (RECORDS + 0x4000, w.records());
        [(0, 0.0), (PART, 1.0), (HARD, 0.5), (LEFT, 5.0)].iter().for_each(|(o, v)| w.put(rain + o, *v));
        w.set(rain, BEYOND[OVER].0 as u32);
        w.put(rain + PART, 1.0e-6);
        w.set_ptr(AT + RVA_ALL + n * 8, rain);
        w.set(AT + RVA_ALL_COUNT, n as u32 + 1);
        w.may(TRAIL, 1.0);
        w.frame(16.7, &[car]);
        assert!(w.float(AT + RVA_AXES[1] + 8) < -0.1);
    }

    #[test]
    fn a_vehicle_on_its_nose_or_roof_has_a_level_box() {
        for axes in [[[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]], [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]], [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]]] {
            let is = Spot::about(SIDES, (axes, [5.0, 6.0, 7.0]));
            assert!(is.axes[2] == [0.0, 0.0, 1.0] && is.is_good() && is.sides.iter().all(|s| *s > 1.5), "{is:?}");
        }
        assert!(!Spot { middle: [f32::NAN; 3], ..Spot::NONE }.is_good());
        // A truck has more of it, a motorbike less.
        assert!(large([[-1.3, -4.0, 0.0, 0.0], [1.3, 4.0, 3.0, 0.0]]) > 2.0 && large([[-0.4, -1.0, 0.0, 0.0], [0.4, 1.0, 1.0, 0.0]]) == LARGER[0]);
        assert!((0..1000).map(|i| gust(i as f32 * 0.01)).all(|g| (CALM..=1.0).contains(&g)));
    }
}
