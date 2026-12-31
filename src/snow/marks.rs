//! What else marks the snow: a car that stood there before it came, or lies and slides on its roof or side, a
//! helicopter low over it, explosions and fires. All read from the game's memory and never
//! written.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use super::super::{rd, rd_all};
use super::coats::Since;
use super::super::roof::{Above, Roofs};
use super::player::Used;
use super::roads::Lanes;
use super::wind::{Gust, strength};
use super::{BLAST, Bubble, Line, ONE_LOAD, RVA_SLOTS, RVA_SLOTS_PER, RVA_WHEELS, SPOT, STOOD, WHEEL_SLOT, Whose, high, seed_of, stay};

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
/// Under a vehicle that came over the snow lies what lay there before, and on it is only what fell since. One that stands as
/// it is first seen was there before the snow: the ground under it is bare, and all its snow is on it, from that look on and
/// however far off it is, so that neither comes while it is seen. But so stands one at a red light or a pump, and one whose
/// driver is in the shop. What shows that at once counts at once: that somebody sits in it or is about who came in it
/// ([`super::player::Drivers`]), and that it stands on a lane as traffic does ([`super::roads::Lanes::waits`]). Far off the
/// game leaves the drivers out: one it has only later came in it, too, and its snow goes then. That nobody is at its wheel is
/// asked once the camera is this near to it (m), so many times and this often (ms).
const TOLD_FROM: f32 = 40.0;
const EMPTY: i8 = 2;
const ASKS: u64 = 400;
/// One that drives off with nobody at its wheel was pushed if it is this near to the camera (m); farther off its driver
/// is one the game left out. And none does before it is so far (m) from where it stood: as it comes near, the game goes
/// over to another way to move it, and it settles.
const PUSHED: f32 = 30.0;
const SETTLES: f32 = 0.25;
/// Of so many vehicles it is kept that they came over the snow, those that drove last.
const CAME: usize = 1000;
/// One first seen no farther than this (m) from where one stood that came over the snow is that one: the game may give
/// what the player parked another number, or take it away and put it there again.
const SAME: f32 = 1.0;
/// So often he went to sleep or loaded a game: what stands there then was put there anew, wherever it is.
pub(crate) static ANEW: AtomicU32 = AtomicU32::new(0);
/// And so often he slept.
pub(crate) static SLEPT: AtomicU32 = AtomicU32::new(0);
/// The file with where he slept, for the next start: a game that is loaded there is as after a night.
pub(crate) static BEDS: OnceLock<PathBuf> = OnceLock::new();
/// So many of those places are kept; a game is loaded at one if he is this near to it (m); and what comes about so long
/// (ms) after a sleep or such a load was there all the night.
const PLACES: usize = 32;
const BY_THE_BED: f32 = 60.0;
const WAKES: u64 = 10_000;
/// He is put elsewhere if the camera is this much farther on (m) at the next look: what stands there did so before, as
/// what he drives up to. So it is with all as the snow comes back.
const PUT: f32 = 40.0;
/// Nobody sees from this far above (m) what comes: vehicles are looked at only from 60 m on.
const ABOVE: f32 = 50.0;
/// The file with where he left what he drove, the last first, for the next start: as a game is loaded, what others parked
/// was there before the snow, but not his. So many are kept, and it is one of them if it stands this near to there (m).
/// He left it, or waits in it, once it stood for so long (ms).
pub(crate) static PARKED: OnceLock<PathBuf> = OnceLock::new();
const LEFT: usize = 100;
const HERE: f32 = 2.0;
/// What the game keeps a vehicle for, in these four bits: its own traffic and what it parks have the lower numbers, the
/// player's own car is one of those it never takes away, and the last is a script's.
const KEPT_FOR: usize = 0xE8;
const FOR_GOOD: u32 = 6;
const A_SCRIPTS: u32 = 7;
const RESTS: u64 = 1500;
/// What the log says of one below a roof, and how often it is looked at whether that is known (ms).
const BELOW: &str = "it stands under a roof";
const LOOKS_UP: u64 = 50;
/// What turns out to have come over the snow has none on it at once if that is so soon (ms) after it was first seen: a roof
/// above it is known some frames later. So it is till the snow is shown at all, and so long (ms) after a load or a sleep. Else
/// its snow goes bit by bit, which takes no longer than this (ms). What drove from the first is left to [`super::coats`]:
/// that is seen so soon (ms).
const AT_ONCE: u64 = 300;
const DARK: u64 = 2000;
const GOES: u64 = 4000;
const DROVE: u64 = 400;
/// One that stood for so long (ms) sets off, and does not only go on.
const SETS_OFF: u64 = 1000;
/// What is said of one that is taken for traffic by the lane it stands on.
const ON_A_LANE: &str = "it waits on a lane";
/// Half the width of a vehicle whose box is not to be had (m).
const HALF_WIDE: f32 = 0.95;
/// So near to the camera (m) a roof above one is to be known before the snow is shown.
const IN_VIEW: f32 = 40.0;
/// Of so many vehicles the log says what they were taken for: that they came, that they stood there, whether the lane was
/// right of those it was said by, and that they drive off with their snow. And of so many that drove, near and far off, what
/// the game says of them.
const SAID: [u8; 4] = [24, 24, 16, 12];
const SAID_DROVE: u8 = 8;
/// Asked again this much later (ms) where the ground under it was not to be had. One the game is just making has its box so
/// soon (ms).
const AGAIN: u64 = 15_000;
const MADE_BY: u64 = 2000;
/// The snow is gone from this part of an explosion's reach, and between these (m).
const MELTED: f32 = 0.35;
const MELTED_FROM: f32 = 0.5;
const MELTED_TO: f32 = 3.5;
/// What a kind of explosion has: how much it hurts in its middle, how far it reaches (m, two of them), how hard it pushes, and
/// whether it is a minor one to the game. The first kind is a grenade's.
const KIND: usize = 0xC0;
const KIND_HURTS: usize = 0x04;
const KIND_REACHES: usize = 0x20;
const KIND_PUSHES: usize = 0x38;
const KIND_MINOR: usize = 0x84;
/// What hurts less than this part of a grenade, or as a minor one less than all of it, is a flash, smoke or a flare: it blows
/// the snow away only where it lies (m), however far it is seen and heard.
const WEAK: f32 = 0.4;
const MELTED_WEAK: f32 = 0.6;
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

/// Such a car lies on the snow with this part of the width it has there, as its body is rounder than its box, with half of it
/// no more and no less than this (m). It is told of again once it moved so far (m) or turned by so much.
const LIES_ON: f32 = 0.75;
const LIES_WIDE: [f32; 2] = [0.12, 1.0];
const MOVES: f32 = 0.1;
const TURNS: f32 = 0.06;
/// A fire melts this part of its own size, as far as this at most (m), and takes so long for it (ms). It is told of again
/// once it is so much farther (m).
const BURNS: [f32; 2] = [0.5, 0.9];
const BURNS_FOR: u64 = 25_000;
const BURNS_ON: f32 = 0.08;

struct Slide {
    sides: Box3,
    /// Where it touched at the last look: the middle, and its height.
    last: Option<([f32; 2], f32, u64)>,
    /// Where that was as it was told of last and which way its length lay there, and the way it went last.
    told: Option<[[f32; 2]; 2]>,
    way: Option<[f32; 2]>,
}

/// Where a fire burns and since when, when it was told of last, and how far it had melted the snow by then (m).
#[derive(Clone, Copy, Default)]
struct Fire {
    at: [f32; 2],
    since: u64,
    told: u64,
    far: f32,
}

impl Fire {
    /// How far it melts now, if that is to be told, for a fire of this size (m) and what stays so long (ms).
    fn melts(&mut self, size: f32, stay: u64, now: u64) -> Option<f32> {
        let far = (size * BURNS[0]).clamp(0.15, BURNS[1]) * (now.saturating_sub(self.since) as f32 / BURNS_FOR as f32).clamp(0.2, 1.0);
        if far < self.far + BURNS_ON && now.saturating_sub(self.told) < stay / 3 {
            return None;
        }
        (self.told, self.far) = (now, far.max(self.far));
        Some(self.far)
    }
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
    /// It was looked at from near, and stood there before the snow.
    stood: bool,
    /// Where it stood as it was first seen.
    place: Option<[f32; 3]>,
    /// At which look at the people ([`super::player::Drivers::looks`]) it was asked last who came in it.
    looks: u32,
    /// Of one first seen standing: how often in a row nobody was at its wheel, or somebody (less than 0), and when that
    /// was asked last.
    empty: i8,
    asked: u64,
    /// The ground under it, once it stood for long.
    under: Option<Line>,
    /// Who left it here.
    whose: Whose,
    /// It stood here all the night, or was first seen as a game was loaded.
    night: bool,
    loaded: bool,
    /// What is above it, and when that is looked at next (ms).
    above: Above,
    looks_up: u64,
    /// When it was first seen, and whether it had come there over the snow by then: it has no more snow on it than fell
    /// since. What it did later does not count. If that was found out only later, till when its snow goes (0: it was not).
    first: u64,
    came: bool,
    late: u64,
    /// It was not looked at yet since it is there, or since the night.
    fresh: bool,
    /// It was first seen in the bubble; and it was taken for traffic by its lane alone, which is not yet said of in the log.
    near: bool,
    lane: bool,
    /// It rolled as soon as it was seen: once it is off its first place it came over the snow, and did not only settle.
    rolls: bool,
    /// Of his: whether it is kept that it stands here, and that he got out.
    kept: [bool; 2],
}

/// What a vehicle was found out to have done: it came there over the snow, and at once or bit by bit it has none.
type Turned = (usize, bool);

impl Vehicle {
    /// It came over the snow after all: neither is its snow on it nor the ground under it bare. `dark`: till then (ms)
    /// nobody sees anything yet. What was bare goes to `whole`.
    fn came_after_all(&mut self, set: usize, now: u64, dark: u64, turned: &mut Vec<Turned>, whole: &mut Vec<Line>) {
        let at_once = now.saturating_sub(self.first) < AT_ONCE || now < dark;
        (self.before, self.stood, self.empty) = (false, false, 0);
        (self.came, self.late) = if at_once { (true, 0) } else { (false, now + GOES) };
        whole.extend(self.under.take());
        turned.push((set, at_once));
    }
}

/// The ground under a vehicle as it goes: while snow falls it is covered from then on, as what is old in
/// the pictures.
fn left(l: Line, snowing: bool, now: u64) -> Line {
    Line { at: now.saturating_sub(if snowing { stay(l.whose) / 2 } else { 0 }).max(1), ..l }
}

fn apart(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt()
}

/// The places a file has, one in each line, no more than `most`.
fn places<const N: usize>(text: &str, most: usize) -> Vec<[f32; N]> {
    let one = |l: &str| {
        let v: Vec<f32> = l.split_whitespace().map(|v| v.parse().ok().filter(|v: &f32| v.is_finite())).collect::<Option<_>>()?;
        v.try_into().ok()
    };
    text.lines().filter_map(one).take(most).collect()
}

fn read<const N: usize>(file: Option<&Path>, most: usize) -> Vec<[f32; N]> {
    file.and_then(crate::place::kept).map_or(Vec::new(), |t| places(&t, most))
}

fn text<const N: usize>(all: impl Iterator<Item = [f32; N]>) -> String {
    all.map(|p| p.map(|v| format!("{v:.1}")).join(" ") + "\n").collect()
}

/// Where he slept, the last first.
#[derive(Default)]
struct Beds {
    all: Vec<[f32; 2]>,
    read: bool,
}

impl Beds {
    /// Reads the file the first time.
    fn look(&mut self, file: Option<&Path>) {
        if !std::mem::replace(&mut self.read, true) {
            self.all = read(file, PLACES);
        }
    }

    fn near(&self, p: [f32; 2]) -> bool {
        self.all.iter().any(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < BY_THE_BED)
    }

    /// He slept here.
    fn slept(&mut self, p: [f32; 2], file: Option<&Path>) {
        if !p.iter().all(|v| v.is_finite()) || self.all.first().is_some_and(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < 5.0) {
            return;
        }
        self.all.retain(|q| (q[0] - p[0]).hypot(q[1] - p[1]) >= 20.0);
        self.all.insert(0, p);
        self.all.truncate(PLACES);
        static LAST: AtomicU32 = AtomicU32::new(0);
        if let Some(file) = file {
            let all = text(self.all.iter().copied());
            crate::place::keep(file, &LAST, "snow tracks: where he slept", move |_| all);
        }
    }
}

/// Where he left what he drove, the last first, and whether that counts: what stood there as he slept did so all the
/// night, but the game that is loaded next may be from before that.
#[derive(Default)]
struct Parked {
    all: Vec<([f32; 3], bool)>,
    read: bool,
    /// He slept, and no game was loaded since: where his others stand they did so all the night.
    slept: bool,
    /// Where he waits in one: only the last of these is kept.
    waits: Option<[f32; 3]>,
}

impl Parked {
    fn look(&mut self, file: Option<&Path>) {
        if !std::mem::replace(&mut self.read, true) {
            self.all = read(file, LEFT).into_iter().map(|p| (p, true)).collect();
        }
    }

    fn count(&mut self, all: bool) {
        self.slept = !all;
        self.all.iter_mut().for_each(|p| p.1 = all);
    }

    fn holds(&self, p: [f32; 3]) -> bool {
        self.all.iter().any(|(q, counts)| *counts && apart(*q, p) < HERE)
    }

    /// It drove off from here: what stands here next is another one. In a game that is loaded it may stand here again.
    fn leaves(&mut self, p: [f32; 3]) {
        self.all.iter_mut().filter(|(q, _)| apart(*q, p) < HERE).for_each(|q| q.1 = false);
    }

    /// One of his stands here, and he is in it (`waits`) or got out.
    fn stands(&mut self, p: [f32; 3], waits: bool, file: Option<&Path>) {
        let was = std::mem::replace(&mut self.waits, waits.then_some(p));
        self.all.retain(|(q, _)| Some(*q) != was && apart(*q, p) >= HERE);
        self.all.insert(0, (p, true));
        self.all.truncate(LEFT);
        static LAST: AtomicU32 = AtomicU32::new(0);
        if let Some(file) = file {
            let all = text(self.all.iter().map(|p| p.0));
            crate::place::keep(file, &LAST, "snow tracks: where he parked", move |_| all);
        }
    }
}

#[derive(Default)]
pub(super) struct Marks {
    /// The bubble as it is now: what a script has was put there just now if it is first seen in it.
    pub(super) bubble: Bubble,
    /// The wheels' set of what he is in or was in last, as the game itself has it; 0: none.
    pub(super) last: usize,
    beds: Beds,
    parked: Parked,
    slept: u32,
    /// Where the camera was at the last look.
    eye: Option<[f32; 3]>,
    /// Till then (ms) what is first seen was there all the night.
    wakes: u64,
    /// And till then as the game was loaded.
    loads: u64,
    vehicles: HashMap<usize, Vehicle>,
    /// Those that rolled while the snow lay, by which one they are, and when and where last: such a one may be out of
    /// sight for a while and stand there again. The places count until [`ANEW`] is another.
    came: HashMap<u32, (u64, Option<[f32; 3]>)>,
    /// And those that stood as they were first seen, with where, and whether that was looked at from near: they still do if
    /// the game took their wheels away for a while.
    stood: HashMap<u32, ([f32; 3], bool)>,
    /// He just slept ([`Marks::slept_now`]).
    slept_now: bool,
    /// Which of them stand below a roof: no snow lands there, neither on them nor about them, so they are as if they came.
    roofs: Roofs,
    /// Who of the people about came in which of them.
    drivers: super::player::Drivers,
    /// Those first seen without a wheel on the ground, by which one they are: looked at once ([`Marks::without_wheels`]).
    afar: HashSet<u32>,
    /// Till then (ms) he sees nothing yet, after a load or a sleep.
    dark: u64,
    /// The snow was not shown yet at the last look, and since when (ms) it is.
    unseen: bool,
    seen: Option<u64>,
    /// Those found out to have come over the snow since that was last asked, and the ground that is not bare any more.
    turned: Vec<Turned>,
    whole: Vec<Line>,
    /// No ground is to be bare, only who came over the snow is to be known.
    pub(super) only_who: bool,
    anew: u32,
    /// Where the player's own rolled last, and how often the log had a bare ground close to there.
    his: Option<[f32; 3]>,
    said: u8,
    told: bool,
    said_of: [u8; 4],
    said_drove: [u8; 2],
    said_people: bool,
    /// The explosions seen, with when they began, and of which kinds they were; and the fires with when they were drawn.
    blasts: HashMap<usize, u32>,
    said_kinds: HashSet<u32>,
    fires: HashMap<(usize, u32), Fire>,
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

/// What leans less than this stands upright (the upward part of its own up: 25 degrees).
const UPRIGHT: f32 = 0.9;

pub(super) fn place_of(entity: usize) -> Option<[f32; 3]> {
    Some(super::feet::place(rd::<[f32; 4]>(entity + 0x70)?)).filter(|p| p.iter().all(|v| v.is_finite()))
}

fn ptr(at: usize) -> Option<usize> {
    rd::<usize>(at).filter(|&p| p > 0x10000)
}

/// Which vehicle has a set of wheels.
fn id_of(set: usize) -> Option<u32> {
    rd::<u32>((ptr(set + 8)? & !0xF) + 0x9C)
}

/// What the game keeps an entity for.
fn kept_for(entity: usize) -> Option<u32> {
    rd::<u32>(entity + KEPT_FOR).map(|v| v >> 18 & 0xF)
}

/// Why a vehicle that stood there as it was first seen is one he drove there, if it is. `put`: a script put it there just now, as
/// the game was loaded or close to him, if it is a script's.
fn his(set: usize, last: usize, loaded: bool, put: bool, own: &Parked) -> Option<&'static str> {
    let entity = entity_of(set);
    match entity.and_then(kept_for) {
        _ if loaded && set == last => Some("he was in it last"),
        _ if entity.and_then(place_of).is_some_and(|p| own.holds(p)) => Some("he left it there"),
        Some(FOR_GOOD) if !own.slept => Some("the game keeps it for good"),
        Some(A_SCRIPTS) if loaded || put => Some("a script has it"),
        _ => None,
    }
}

/// Where a vehicle is, which way it faces, and half its width (m).
fn stands(base: usize, set: usize) -> Option<([f32; 3], [f32; 2], f32)> {
    let entity = entity_of(set)?;
    let (at, ahead) = (place_of(entity)?, rd::<[f32; 4]>(entity + 0x50)?);
    let long = ahead[0].hypot(ahead[1]);
    let half = box_of(base, entity).map_or(HALF_WIDE, |[lo, hi]| (hi[0] - lo[0]) * 0.5);
    (long > 0.1).then(|| (at, [ahead[0] / long, ahead[1] / long], half))
}

/// Where a vehicle that stands upright is and which way it faces, by its set of wheels.
pub(super) fn upright(set: usize) -> Option<([f32; 3], [f32; 2])> {
    let entity = entity_of(set)?;
    let [ahead, up] = rd::<[[f32; 4]; 2]>(entity + 0x50)?;
    let long = ahead[0].hypot(ahead[1]);
    (up[2] > UPRIGHT && long > 0.1).then(|| place_of(entity)).flatten().map(|at| (at, [ahead[0] / long, ahead[1] / long]))
}

/// Why one that is seen for the first time is on its way and did not stand there before the snow, if that shows by itself.
/// `sits`: somebody is at its wheel.
fn on_its_way(base: usize, set: usize, sits: bool, roads: &Lanes) -> Option<&'static str> {
    if sits {
        return Some("somebody sits in it");
    }
    let (at, faces, half) = stands(base, set)?;
    roads.waits(at, faces, half).map(|_| ON_A_LANE)
}

/// The vehicle of a wheels' set.
pub(super) fn entity_of(set: usize) -> Option<usize> {
    Some(ptr(set + 8)? & !0xF)
}

/// Which way a vehicle faces, half its length, and how far its top is over its place.
fn top_of(base: usize, set: usize) -> Option<([f32; 2], f32, f32)> {
    let entity = entity_of(set)?;
    let ([lo, hi], ahead) = (box_of(base, entity)?, rd::<[f32; 4]>(entity + 0x50)?);
    let long = ahead[0].hypot(ahead[1]);
    (long > 0.1).then(|| ([ahead[0] / long, ahead[1] / long], (hi[1] - lo[1]) * 0.5, hi[2]))
}

/// How far a place is from another one, seen from above (m).
fn off(a: [f32; 3], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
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
    under(sides, right, ahead, up, at, ground, super::is_soft(&super::kinds_below(base, set)))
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

/// A box no wider than this (m) is a bike's: snow drifts in below it from all sides.
const BIKE: f32 = 1.1;

/// Snow drifts in below a vehicle from so far inside its box on (m; see [`super::drifted`]).
const INSIDE: f32 = 0.1;
/// A body reaches so far beside its wheels' middles and beyond them (m), or farther.
const BESIDE: f32 = 0.15;
const BEYOND: f32 = 0.8;

/// The line of the ground a box keeps the snow off: along its length, as wide as it is, less a little.
/// `ground`: how high its wheels stand; `soft`: whether they stand on grass or earth.
fn under(sides: [[f32; 4]; 2], right: [f32; 4], ahead: [f32; 4], up: [f32; 4], at: [f32; 3], ground: f32, soft: bool) -> Option<Line> {
    let wide = sides[1][0] - sides[0][0];
    if up[2] < 0.8 || wide < BIKE {
        return None;
    }
    let half = (wide * 0.5 - INSIDE).clamp(0.3, 1.5);
    let mid = (sides[0][0] + sides[1][0]) * 0.5;
    let to = |y: f32| [at[0] + right[0] * mid + ahead[0] * y, at[1] + right[1] * mid + ahead[1] * y];
    let (back, front) = (sides[0][1] + half + INSIDE, sides[1][1] - half - INSIDE);
    let ends = [back.min(front), front.max(back)];
    let l = Line { a: to(ends[0]), b: to(ends[1]), at: 0, half, z: ends.map(|y| high(ground + ahead[2] * y)), whose: Whose::Others, pressed: false, pass: 0, tread: [STOOD[usize::from(soft)], 0] };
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

/// What an explosion leaves that takes the snow so far about it (m): one line for all of it ([`super::blasts`]). A weak one leaves a spot in the
/// middle and some smaller ones about it, so it is no circle. Where they are goes by its place.
fn melted(at: [f32; 2], z: f32, r: f32, when: u64, weak: bool) -> Vec<Line> {
    let line = |p: [f32; 2], half: f32, what: u16| Line { a: p, b: p, at: when, half: -half, z: [high(z); 2], whose: Whose::Nobody, pressed: false, pass: 0, tread: [what, 0] };
    if !weak {
        return vec![line(at, r, BLAST)];
    }
    let mut out = vec![line(at, r * 0.75, SPOT)];
    let mut n = seed_of(at) | 1;
    for i in 0..7 {
        n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let (turn, far) = (i as f32 * 0.9 + (n >> 24) as f32 / 400.0, 0.55 + (n >> 16 & 0xFF) as f32 / 700.0);
        out.push(line([at[0] + turn.cos() * r * far, at[1] + turn.sin() * r * far], r * (0.25 + (n >> 8 & 0xFF) as f32 / 1200.0), SPOT));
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
        self.eye = None;
        self.vehicles.clear();
        self.came.clear();
        self.stood.clear();
        self.afar.clear();
        self.drivers.clear();
        self.turned.clear();
        self.whole.clear();
        self.his = None;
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
    pub(super) fn ground_near(&self, p: [f32; 2], z: f32, squares: i32) -> Option<f32> {
        let at = p.map(|v| (v / PATCH).floor() as i32);
        let all = (-squares..=squares).flat_map(|x| (-squares..=squares).map(move |y| [at[0] + x, at[1] + y]));
        all.filter_map(|c| self.ground.get(&c).copied()).min_by(|a, b| (a - z).abs().total_cmp(&(b - z).abs()))
    }

    /// A vehicle with no wheel on the ground: where its roof or side lies on the snow and presses it flat, or slides over it.
    pub(super) fn slide(&mut self, base: usize, set: usize, now: u64, whose: Whose) -> Option<Line> {
        let entity = ptr(set + 8)? & !0xF;
        let m = rd::<[[f32; 4]; 4]>(entity + 0x40)?;
        if !m[2][2].is_finite() || m[2][2] > OVER {
            self.slides.remove(&set);
            return None;
        }
        if !self.slides.contains_key(&set) {
            let sides = sides_of(base, set)?.1;
            self.slides.insert(set, Slide { sides, last: None, told: None, way: None });
        }
        let (at, turned) = (super::feet::place(m[3]), [m[0], m[1], m[2]]);
        // Its length lies on the ground, or its width where it stands on its nose.
        let flat = |v: [f32; 4]| Some(v[0].hypot(v[1])).filter(|l| *l > 0.5).map(|l| [v[0] / l, v[1] / l]);
        let along = flat(m[1]).or_else(|| flat(m[0]))?;
        let s = self.slides.get(&set)?;
        let (mid, low, wide) = touching(s.sides, turned, at, along);
        let long = touching(s.sides, turned, at, [along[1], -along[0]]).2;
        let (told, mut way) = (s.told, s.way);
        let (from, was, when) = match s.last {
            Some((_, _, when)) if now.saturating_sub(when) < 40 => return None,
            Some(last) => last,
            None => {
                self.slides.get_mut(&set)?.last = Some((mid, low, now));
                return None;
            }
        };
        let took = now.saturating_sub(when) as f32 / 1000.0;
        let by = [mid[0] - from[0], mid[1] - from[1]];
        let far = by[0].hypot(by[1]);
        if far >= 0.03 {
            way = Some([by[0] / far, by[1] / far]);
        }
        let down = self.ground_near(mid, low, 2).map_or((low - was).abs() / took < LEVEL * 0.3, |z| (low - z).abs() < TOUCHES);
        let lies = took <= 0.5 && far < 8.0 && down && (low - was).abs() / took <= LEVEL;
        let moved = told.is_none_or(|[p, d]| (mid[0] - p[0]).hypot(mid[1] - p[1]) >= MOVES || (d[0] * along[1] - d[1] * along[0]).abs() >= TURNS);
        let s = self.slides.get_mut(&set)?;
        (s.last, s.way) = (Some((mid, low, now)), way);
        if !lies || !moved {
            return None;
        }
        s.told = Some([mid, along]);
        let half = (wide * LIES_ON).clamp(LIES_WIDE[0], LIES_WIDE[1]);
        let to = |by: f32| [mid[0] + along[0] * by, mid[1] + along[1] * by];
        let end = (long - half).max(0.0);
        Some(Line::scrape(to(-end), to(end), [high(low); 2], half, way.unwrap_or(along), whose, now))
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

    /// The vehicles are looked at from there now; `shown`: he sees the snow. Whether he was put there, far from where he was.
    pub(super) fn eyes(&mut self, cam: [f32; 3], shown: bool, now: u64) -> bool {
        self.wake(now);
        if !shown {
            self.dark = self.dark.max(now + 1);
        } else if self.unseen {
            (self.dark, self.seen) = (now, Some(now));
        }
        self.unseen = !shown;
        self.roofs.news();
        let put = self.eye.replace(cam).is_none_or(|was| apart(was, cam) > PUT);
        if put {
            self.loads = self.loads.max(now + WAKES);
        }
        put
    }

    /// After a sleep all that stands there did so all the night, his own too; and so it is where he loads a game by a bed
    /// he slept in.
    fn wake(&mut self, now: u64) {
        let file = BEDS.get().map(PathBuf::as_path);
        let anew = ANEW.load(Ordering::Acquire);
        let slept = SLEPT.load(Ordering::Relaxed);
        let first = !self.beds.read;
        self.beds.look(file);
        self.parked.look(PARKED.get().map(PathBuf::as_path));
        if std::mem::replace(&mut self.anew, anew) == anew && !first {
            return;
        }
        let sleeps = std::mem::replace(&mut self.slept, slept) != slept && !first;
        // No number from before a load is that of the same vehicle.
        self.came.clear();
        self.stood.clear();
        self.afar.clear();
        self.his = None;
        self.parked.count(!sleeps);
        self.drivers.clear();
        self.said_people = false;
        if !sleeps {
            self.roofs.clear();
        }
        // A load is told of for a while: what is shown by then is seen.
        if sleeps || self.seen.is_none_or(|at| now.saturating_sub(at) > ONE_LOAD) {
            self.dark = now + DARK;
        }
        self.loads = if sleeps { 0 } else { now + WAKES };
        if sleeps {
            self.slept_now = true;
            self.beds.slept(self.bubble.cam, file);
            self.vehicles.values_mut().for_each(|v| v.night = true);
            for (set, v) in self.vehicles.iter_mut().filter(|(_, v)| v.under.is_none()) {
                (v.before, v.fresh, v.since, v.asked, v.empty, v.came) = (true, true, now, now, 0, false);
                (v.stood, v.late, v.first, v.place) = (false, 0, now, entity_of(*set).and_then(place_of));
                (v.above, v.looks_up) = (Above::Waits, 0);
            }
        }
        let by_the_bed = sleeps || self.beds.near(self.bubble.cam);
        if by_the_bed {
            self.wakes = now + WAKES;
        }
        if by_the_bed && !std::mem::replace(&mut self.told, true) {
            tracing::info!("snow tracks: he {}: the ground is bare under what stands about", if sleeps { "slept" } else { "loaded a game where he sleeps" });
        }
    }

    /// How somebody about came to the vehicle of a wheels' set. His own does not count: that is judged by itself, and is
    /// under snow once he slept, whoever was in it with him. `night`: so is what a story keeps, with nobody in it.
    fn used(&self, set: usize, night: bool) -> Option<Used> {
        let entity = entity_of(set).filter(|_| set != self.last)?;
        let is = self.drivers.used(entity, rd::<u32>(entity + 0x9C)?)?;
        let keeps = || matches!(kept_for(entity), Some(FOR_GOOD | A_SCRIPTS));
        Some(is).filter(|is| !(night && *is == Used::Came(false) && keeps()))
    }

    /// Whether it is not known yet of one close by if there is a roof above it.
    pub(super) fn waits(&self) -> bool {
        let close = |v: &Vehicle| v.place.is_some_and(|p| off(p, self.bubble.cam) < IN_VIEW);
        self.vehicles.values().any(|v| v.before && v.above == Above::Waits && close(v))
    }

    /// One that has no wheel on the ground as it is first seen, as far off the game may work that out for none: what shows at once
    /// that it is on its way counts for its snow as for any other ([`Self::vehicle`]). Of the ground below it nothing is said.
    pub(super) fn without_wheels(&mut self, base: usize, set: usize, roads: &Lanes, now: u64) {
        let Some(id) = id_of(set).filter(|id| set != self.last && !self.vehicles.contains_key(&set) && !self.came.contains_key(id)) else { return };
        if self.afar.len() > CAME * 2 {
            self.afar.clear();
        }
        if !self.afar.insert(id) {
            return;
        }
        let (sits, night) = (super::player::sits(base, set), now < self.wakes);
        if sits && self.used(set, night).is_none() {
            self.drivers.look_again(base, now);
        }
        let comes = match self.used(set, night) {
            Some(Used::Came(_)) => true,
            Some(Used::Taken) => false,
            None => on_its_way(base, set, sits, roads).is_some(),
        };
        if comes {
            self.came.insert(id, (now, entity_of(set).and_then(place_of)));
            self.turned.push((set, true));
        }
    }

    /// A vehicle looked at, by its wheels' set, whether it rolled, how high they stand, whose it is now, the lanes about, and
    /// whether nobody is at its wheel. A line to draw now (not kept), or to keep, as it drove away.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn vehicle(&mut self, base: usize, set: usize, rolled: bool, ground: f32, snowing: bool, now: u64, whose: Whose, roads: &Lanes, empty: impl FnOnce() -> bool) -> Option<Line> {
        self.wake(now);
        // Asked anew after each look at the people, and as it sets off.
        let sets_off = |v: &Vehicle| rolled && (v.before || now.saturating_sub(v.since) >= SETS_OFF);
        let known = self.vehicles.get(&set).map(|v| (sets_off(v), v.looks));
        // Before anything of a new one is seen.
        self.drivers.look(base, now, known.is_none_or(|k| k.0));
        let [people, vehicles] = self.drivers.many();
        if people >= 5 && !std::mem::replace(&mut self.said_people, true) {
            tracing::info!("snow tracks: {people} people are about, and have {vehicles} vehicles");
        }
        let (night, loaded, last, eye) = (now < self.wakes, now < self.loads, self.last, self.eye);
        // Which was his last, or is pulled by that.
        let his_last = if whose == Whose::Player { set } else { last };
        let (mut used, mut rolled) = (None, rolled);
        if known.is_none_or(|k| k.0 || k.1 != self.drivers.looks) {
            // The game may have put another one there meanwhile, with the same wheels' set: that did not roll.
            if let Some(v) = self.vehicles.get(&set) && v.id.zip(id_of(set)).is_some_and(|(was, is)| was != is) {
                let was = self.vehicles.remove(&set);
                self.whole.extend(was.and_then(|v| v.under));
                rolled = false;
            }
            used = self.used(set, self.vehicles.get(&set).map_or(night, |v| v.night));
        }
        let first = self.vehicles.get(&set).is_none_or(|v| v.fresh);
        let sits = first && super::player::sits(base, set);
        if sits && used.is_none() {
            // Whoever that is was not in it as the people were looked at, or was not there: if he was about without it, it stood there.
            self.drivers.look_again(base, now);
            used = self.used(set, self.vehicles.get(&set).map_or(night, |v| v.night));
        }
        let (came, his_own, bubble, stood_there) = (&mut self.came, &mut self.parked, self.bubble, &mut self.stood);
        let roofs = &mut self.roofs;
        let (looks, dark, turned, whole) = (self.drivers.looks, self.dark, &mut self.turned, &mut self.whole);
        let place = || entity_of(set).and_then(place_of);
        // What it was taken for, for bug reports: how far off, what the game keeps it for, why, and where it stands on the lanes.
        let (said, said_drove) = (&mut self.said_of, &mut self.said_drove);
        let mut says = |of: usize, first: u64, what: &str| {
            let far = place().map_or(-1.0, |p| off(p, bubble.cam));
            if said[of] < SAID[of] && far < 60.0 {
                said[of] += 1;
                let kept = entity_of(set).and_then(|e| rd::<u32>(e + KEPT_FOR)).unwrap_or_default();
                let lane = stands(base, set).and_then(|(at, faces, _)| roads.nearest(at, faces)).map_or_else(|| "on no lane".to_owned(), |on| on.says());
                tracing::info!("snow tracks: a vehicle {far:.0} m off, seen for {:.1} s, kept for {} ({kept:x}), {lane}: {what}", now.saturating_sub(first) as f32 / 1000.0, kept >> 18 & 0xF);
            }
        };
        let v = self.vehicles.entry(set).or_insert_with(|| {
            let (id, place) = (id_of(set), place());
            let by_id = id.is_some_and(|id| came.contains_key(&id));
            // One in the very place of one that came is that one.
            let known = by_id || place.is_some_and(|p| came.values().filter_map(|c| c.1).any(|c| apart(p, c) < SAME));
            let again = id.and_then(|id| stood_there.get(&id)).zip(place).filter(|(a, b)| apart(a.0, *b) < SAME).map(|(a, _)| a.1);
            let before = night || again.is_some() || !known;
            if !before && !by_id {
                turned.push((set, true)); // it may be known without its wheels, and he slept meanwhile
                came.extend(id.map(|id| (id, (now, place))));
            }
            let near = place.is_some_and(|p| bubble.holds([p[0], p[1]], false) && eye.is_none_or(|e| (e[2] - p[2]).abs() < ABOVE));
            Vehicle { first: now, came: !before, late: 0, fresh: true, near, lane: false, id, since: now, seen: now, before, stood: again == Some(true), place, looks, empty: 0, asked: now, under: None, whose, night, loaded, above: Above::Waits, looks_up: 0, rolls: false, kept: [false; 2] }
        });
        (v.seen, v.looks, v.fresh) = (now, looks, false);
        // It may not have had its number yet as it was first seen.
        v.id = v.id.or_else(|| id_of(set));
        if first && v.before {
            let (id, place, own) = (v.id, place(), whose == Whose::Player || set == last);
            let was = id.and_then(|id| stood_there.get(&id)).zip(place).map(|(a, b)| (apart(a.0, b) < SAME, a.1));
            let again = was.is_some_and(|w| w.0);
            // After a night his own is as all others are, whoever is in it and wherever it stands.
            let way = || used.is_none().then(|| on_its_way(base, set, sits, roads)).flatten().filter(|_| !(own && v.night));
            let why = match used {
                Some(Used::Came(_)) => Some("somebody about came in it"),
                _ if id.zip(place).is_some_and(|(id, p)| roofs.has(id, p)) => Some(BELOW),
                _ if again => None,
                _ if was == Some((false, true)) && !v.night => Some("it stood elsewhere before"),
                _ => way().or_else(|| if v.night { None } else { his(set, his_last, v.loaded, v.near, his_own) }),
            };
            if let Some(why) = why {
                says(0, now, &format!("came, as {why}"));
                (v.before, v.stood, v.came, v.lane) = (false, false, true, why == ON_A_LANE);
                if let Some(id) = id {
                    stood_there.remove(&id);
                    came.insert(id, (now, place));
                }
                turned.push((set, true));
            } else if !again && let Some((id, p)) = id.zip(place) {
                if stood_there.len() > CAME * 2 {
                    stood_there.clear();
                }
                stood_there.insert(id, (p, false));
            }
        }
        if v.late != 0 && now >= v.late {
            (v.came, v.late) = (true, 0);
        }
        if rolled {
            let (at, drives) = (place(), v.before && whose != Whose::Player);
            if v.before {
                // The game puts what a story or the player has in its place again as he wakes.
                if v.night && now < dark && (whose == Whose::Player || set == last || entity_of(set).and_then(kept_for).is_some_and(|k| k == FOR_GOOD || k == A_SCRIPTS)) && super::player::empty(base, set) {
                    (v.place, v.looks_up) = (at, 0);
                    whole.extend(v.under.take());
                    v.under = if self.only_who { None } else { ground_under(base, set, ground) };
                    return v.under;
                }
                if v.place.zip(at).is_some_and(|(a, b)| v.first != now && off(a, [b[0], b[1]]) < SETTLES) {
                    return None;
                }
                let near = at.is_none_or(|p| off(p, bubble.cam) < PUSHED);
                let stood = match used {
                    Some(Used::Came(_)) => false,
                    Some(Used::Taken) => true,
                    // He got into it, or it was looked at, stood there and is pushed, with nobody in it. Somebody at its wheel whom
                    // nobody saw get in was left out by the game.
                    None => whose == Whose::Player || (v.stood || v.under.is_some()) && near && empty(),
                };
                if stood && whose != Whose::Player {
                    says(3, v.first, if used.is_some() { "drives off with its snow, as somebody who was about got in" } else { "is moved with its snow, with nobody in it" });
                }
                if !stood && now.saturating_sub(v.first) >= DROVE {
                    says(0, v.first, if used.is_some() { "came, as somebody drives off in it" } else { "came, as it drives off and nobody got in" });
                    v.came_after_all(set, now, dark, turned, whole);
                } else if !stood {
                    whole.extend(v.under.take());
                    v.rolls = true;
                }
            }
            if v.rolls && v.place.zip(at).is_none_or(|(a, b)| off(a, [b[0], b[1]]) >= SETTLES) {
                (v.rolls, v.came) = (false, true);
                turned.push((set, true));
            }
            if drives && let Some((e, p)) = entity_of(set).zip(at) {
                let far = off(p, bubble.cam);
                let said = &mut said_drove[usize::from(far > 60.0)];
                if *said < SAID_DROVE {
                    *said += 1;
                    let (kept, who) = (rd::<u32>(e + KEPT_FOR).unwrap_or_default(), if used.is_some() { "somebody" } else { "nobody" });
                    tracing::info!("snow tracks: one that drives {far:.0} m off is kept for {} ({kept:x}), with {who} known to have it", kept >> 18 & 0xF);
                }
            }
            // The player's if he left it here, and if he is the one who drives away.
            let by = std::mem::replace(&mut v.whose, whose).max(whose);
            if v.kept[0] && let Some(p) = at {
                his_own.leaves(p);
            }
            (v.since, v.before, v.stood, v.night, v.kept) = (now, false, false, false, [false; 2]);
            if whose == Whose::Player {
                self.his = at.or(self.his);
            }
            if let Some(id) = v.id {
                stood_there.remove(&id);
                came.insert(id, (now, at));
                if came.len() > CAME * 2 {
                    let mut when: Vec<u64> = came.values().map(|c| c.0).collect();
                    let from = *when.select_nth_unstable(CAME).1;
                    came.retain(|_, c| c.0 >= from);
                }
            }
            return v.under.take().map(|l| left(Line { whose: by, ..l }, snowing, now));
        }
        if !v.before && whose == Whose::Player && set == last && !v.kept[1] && now.saturating_sub(v.since) >= RESTS && now.saturating_sub(v.asked) >= ASKS {
            v.asked = now;
            let out = empty();
            if (out || !v.kept[0]) && let Some(p) = place().filter(|_| his_own.read) {
                v.kept = [true, out];
                his_own.stands(p, !out, PARKED.get().map(PathBuf::as_path));
            }
            return None;
        }
        if v.before && now >= v.looks_up {
            v.above = v.id.zip(place()).map_or(Above::Nothing, |(id, p)| roofs.of(id, p, off(p, bubble.cam), TOLD_FROM, now, || top_of(base, set)));
            v.looks_up = if v.above == Above::Waits { now } else { now + LOOKS_UP };
        }
        // Whether it is known to have stood there, and not only taken to.
        let (mut why, mut known) = (None, !first);
        if v.before && v.above == Above::Roof {
            why = Some(BELOW);
        } else if v.before && matches!(used, Some(Used::Came(_))) {
            // His driver is about: he fills it up or is in the shop, or the game has him only now.
            why = Some("somebody about came in it");
        } else if v.lane && now.saturating_sub(v.asked) >= ASKS && place().is_some_and(|p| off(p, bubble.cam) <= TOLD_FROM) {
            v.lane = false;
            says(2, v.first, if empty() { "on the lane it was taken for traffic by, with nobody at its wheel" } else { "on the lane it was taken for traffic by, with somebody at its wheel" });
            return None;
        } else if !v.before || !first && (v.stood && v.under.is_some() || now.saturating_sub(v.asked) < ASKS) {
            return None;
        } else if !first {
            v.asked = now;
            let at = place();
            let again = v.id.and_then(|id| stood_there.get(&id)).zip(at).is_some_and(|(a, b)| a.1 && apart(a.0, b) < SAME);
            // His own came over the snow, whenever that was; not one that stood there as he got in.
            if !v.stood && !v.night && !again {
                why = his(set, his_last, v.loaded, v.near, his_own);
            }
            if why.is_none() {
                if at.is_some_and(|p| off(p, bubble.cam) > TOLD_FROM) {
                    v.empty = 0;
                    if v.under.is_some() || now.saturating_sub(v.first) > MADE_BY {
                        return None;
                    }
                    known = false;
                } else if v.above == Above::Waits {
                    return None;
                } else {
                    // Somebody seen to get in says that it stood there, as does that nobody is in it.
                    let stood = v.stood || whose == Whose::Player || self.drivers.took(set);
                    v.empty = if stood { EMPTY } else if empty() { v.empty.max(0) + 1 } else { v.empty.min(0) - 1 };
                    if v.empty <= -EMPTY {
                        why = Some("somebody sits in it");
                    } else if v.empty < EMPTY {
                        return None;
                    }
                }
            }
        }
        if let Some(why) = why {
            says(0, v.first, &format!("came{}, as {why}", if v.stood { " after all" } else { "" }));
            v.came_after_all(set, now, dark, turned, whole);
            if let Some(id) = v.id {
                stood_there.remove(&id);
                came.insert(id, (now, place()));
            }
            return None;
        }
        if known {
            if !v.stood {
                let kinds = super::kinds_below(base, set);
                says(1, v.first, &format!("stood there, on {} ground (kinds {kinds:?})", if super::is_soft(&kinds) { "soft" } else { "hard" }));
            }
            v.stood = true;
            if let Some((id, p)) = v.id.zip(place()) {
                if stood_there.len() > CAME * 2 {
                    stood_there.clear();
                }
                stood_there.insert(id, (p, true));
            }
            if v.under.is_some() {
                return None; // since the first look at it
            }
        }
        v.under = if self.only_who { None } else { ground_under(base, set, ground) };
        if v.under.is_none() {
            // Not now: a while later, or soon if it was only just seen.
            if known {
                (v.empty, v.asked) = (0, now + AGAIN);
            }
        } else if self.said < 5 && let Some(far) = self.his.zip(place()).map(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1])).filter(|d| *d < 8.0) {
            self.said += 1;
            tracing::info!(
                "snow tracks: bare ground under a vehicle {far:.1} m from where the player's stood: number {:x?}, seen for {:.1} s, {} came over the snow",
                v.id,
                now.saturating_sub(v.since) as f32 / 1000.0,
                came.len()
            );
        }
        v.under
    }

    /// Since when a vehicle is where it was first seen, by its wheels' set: the snow on it goes by the same as the ground
    /// below it. One that is not followed here now, as its wheels do not touch the ground, is known by its number.
    pub(super) fn since(&self, set: usize) -> Since {
        let came = || id_of(set).is_some_and(|id| self.came.contains_key(&id));
        match self.vehicles.get(&set) {
            Some(v) if v.before => Since::Stood,
            Some(v) if v.came => Since::Came,
            Some(v) if v.late == 0 => Since::Drove,
            None if came() => Since::Came,
            _ => Since::Open,
        }
    }

    /// One that is not looked at here goes, too far off or moved without its wheels on the ground: it does not stand there from before the snow, wherever it comes to a stop,
    /// and has no more snow on it than fell since, as its driver is one the game left out.
    pub(super) fn goes_far_off(&mut self, set: usize, now: u64) {
        if self.vehicles.contains_key(&set) {
            return;
        }
        let place = entity_of(set).and_then(place_of);
        if let Some(id) = id_of(set) && self.came.insert(id, (now, place)).is_none() {
            self.turned.push((set, true));
        }
    }

    /// Those found out since this was last asked to have come over the snow, though they were taken to have stood there:
    /// by their wheels' set, and whether their snow is to be gone at once.
    pub(super) fn turned(&mut self) -> Vec<Turned> {
        std::mem::take(&mut self.turned)
    }

    /// Whether he slept since this was last asked.
    pub(super) fn slept_now(&mut self) -> bool {
        std::mem::take(&mut self.slept_now)
    }

    /// It is at another place all at once (`jumped`), or another one may have its set of wheels now,
    /// as the game gives the one let go of last out first: what stands there is first seen there. Gives
    /// the ground under the one before: that never drove off, so it is as white again as all about it.
    pub(super) fn elsewhere(&mut self, set: usize, jumped: bool) -> Option<Line> {
        if !jumped && self.vehicles.get(&set)?.id == id_of(set) {
            return None;
        }
        let was = self.vehicles.remove(&set)?;
        // It was seen to be put there, with its snow.
        if let Some(id) = was.id.filter(|_| jumped) {
            self.stood.remove(&id);
        }
        was.under
    }

    /// Without the vehicles gone from here: the ground under them, and whether it is to be kept. It is if
    /// the vehicle was looked at from near and is still about, no more than `reach` from the camera, but not on its wheels, as
    /// something lifted it or blew it up. Else the game took it away, or will while he is far off, and puts another one
    /// there or none by the time he is back: then nothing is to tell of it.
    pub(super) fn gone(&mut self, cam: [f32; 3], reach: f32, snowing: bool, now: u64) -> Vec<(Line, bool)> {
        // Under what came after all the snow lies as if nothing had been bare.
        let mut out: Vec<(Line, bool)> = self.whole.drain(..).map(|l| (l, false)).collect();
        self.vehicles.retain(|&set, v| {
            let there = now.saturating_sub(v.seen) < 2000;
            if let Some(l) = v.under.filter(|_| !there) {
                let about = |p: [f32; 3]| (p[0] - cam[0]).hypot(p[1] - cam[1]) < reach;
                let keep = v.stood && v.id.is_some() && v.id == id_of(set) && entity_of(set).and_then(place_of).is_some_and(about);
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
                let of = if known { ptr(base + RVA_BLAST_KINDS)? + kind as usize * KIND } else { base + RVA_BLAST_OTHER };
                let (size, by) = (rd::<[f32; 2]>(of + KIND_REACHES)?, [rd::<f32>(e + 0x10EC)?, rd::<f32>(e + 0x10F4)?]);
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
                let (hurts, minor) = (rd::<f32>(of + KIND_HURTS), rd::<u8>(of + KIND_MINOR) == Some(1));
                let grenade = ptr(base + RVA_BLAST_KINDS).filter(|_| known).and_then(|first| rd::<f32>(first + KIND_HURTS));
                let weak = hurts.zip(grenade).is_some_and(|(hurts, grenade)| hurts < grenade * if minor { 1.0 } else { WEAK });
                let r = (reach * MELTED).clamp(MELTED_FROM, if weak { MELTED_WEAK } else { MELTED_TO });
                if self.said_kinds.insert(kind) {
                    let pushes = rd::<f32>(of + KIND_PUSHES).unwrap_or_default();
                    tracing::info!("snow: an explosion of kind {kind} (known: {known}) hurts {:.1}, a grenade {:.1}, pushes {pushes:.1}, minor: {minor}, reaches {:.1} / {:.1} m times {:.2}: {r:.1} m of snow gone", hurts.unwrap_or_default(), grenade.unwrap_or_default(), size[0], size[1], by[0] * by[1]);
                }
                // It goes off a little over the ground. High over it nothing melts: else that would be a
                // road above the one below, and take the tracks away there.
                let z = match self.ground_near([at[0], at[1]], at[2], 1) {
                    Some(z) if at[2] - z >= 2.5 => return None,
                    Some(z) if at[2] - z >= -0.5 => z,
                    _ => at[2],
                };
                out.extend(melted([at[0], at[1]], z, r, now, weak));
                Some(())
            };
            one();
        }
        if now < self.next {
            return out;
        }
        self.next = now + LOOK;
        self.fires.retain(|_, f| now.saturating_sub(f.told) < stay * 2);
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
                        if !near(&at) || !(0.05..20.0).contains(&r) {
                            continue;
                        }
                        let new = Fire { at: [at[0], at[1]], since: now, ..Fire::default() };
                        let f = self.fires.entry((pool, n)).or_insert(new);
                        // Another one may have its place in the list by now.
                        if off(at, f.at) > SAME {
                            *f = new;
                        }
                        let far = f.melts(r, stay, now);
                        out.extend(far.map(|far| Line { a: [at[0], at[1]], b: [at[0], at[1]], at: now, half: -far, z: [high(at[2]); 2], whose: Whose::Nobody, pressed: false, pass: 0, tread: [0; 2] }));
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
    use super::super::roads::made::{Street, network};
    use super::*;
    use Whose::{Others, Player};

    /// No road is known.
    fn on_no_road() -> &'static Lanes {
        Box::leak(Box::default())
    }

    #[test]
    fn the_ground_under_a_car_is_its_own() {
        // 1.9 by 4.6 m, facing west.
        let sides = [[-0.95, -2.2, -0.5, 0.0], [0.95, 2.4, 1.0, 0.0]];
        let l = under(sides, [0.0, 1.0, 0.0, 0.0], [-1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [100.0, 50.0, 3.0], 2.5, true).unwrap();
        assert_eq!((l.z, l.stood()), ([40; 2], Some(true)));
        assert!((l.half - 0.85).abs() < 0.01);
        let ends = [l.a[0].min(l.b[0]) - l.half, l.a[0].max(l.b[0]) + l.half];
        assert!((ends[0] - 97.7).abs() < 0.01 && (ends[1] - 102.1).abs() < 0.01, "{ends:?}");
        assert!((l.a[1] - 50.0).abs() < 0.01 && (l.b[1] - 50.0).abs() < 0.01);
        assert!(under(sides, [0.0; 4], [0.0; 4], [0.0, 0.0, 0.2, 0.0], [0.0; 3], 0.0, false).is_none()); // on its side
        // Below a bike snow lies as all about it.
        assert!(under([[-0.4, -1.0, -0.5, 0.0], [0.4, 1.0, 0.6, 0.0]], [0.0, 1.0, 0.0, 0.0], [-1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0; 3], 0.0, false).is_none());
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

    /// What takes the snow is one line, with the place it is told of for its middle; a weak one leaves spots about there, other ones at another place.
    #[test]
    fn a_blast_melts_about_as_far_as_asked() {
        let mut had = Vec::new();
        for i in 0..50 {
            let at = [10.0 + i as f32 * 0.7, 20.0];
            let all = melted(at, 1.0, 2.1, 5, false);
            assert!(all.len() == 1 && all[0].is_blast() && !all[0].is_spot() && (all[0].a, all[0].b, all[0].half, all[0].at) == (at, at, -2.1, 5));
            let spots = melted(at, 1.0, 0.6, 5, true);
            let far = spots.iter().map(|l| (l.a[0] - at[0]).hypot(l.a[1] - at[1]) + l.half.abs()).fold(0.0, f32::max);
            assert!((0.46..0.86).contains(&far) && spots.len() == 8 && spots.iter().all(|l| l.is_spot() && !l.is_blast() && l.half < 0.0), "{far}");
            assert!(spots == melted(at, 1.0, 0.6, 5, true));
            let about: Vec<[f32; 2]> = spots.iter().map(|l| [0, 1].map(|k| l.a[k] - at[k])).collect();
            assert!(had.iter().all(|h: &Vec<[f32; 2]>| h.iter().zip(&about).any(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]) > 0.02)), "{i}");
            had.push(about);
        }
    }

    #[test]
    fn only_a_vehicle_that_stood_leaves_its_ground() {
        let mut m = Marks::default();
        assert!(m.vehicle(0, 1, false, 0.0, false, 1000, Others, on_no_road(), || true).is_none());
        m.vehicles.get_mut(&1).unwrap().under = Some(Line { a: [0.0; 2], b: [1.0, 0.0], at: 0, half: 0.8, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] });
        assert_eq!(m.under().count(), 1);
        assert!(m.vehicle(0, 1, false, 0.0, false, 1100, Others, on_no_road(), || true).is_none());
        assert_eq!(m.vehicle(0, 1, true, 0.0, false, 1200, Others, on_no_road(), || true).unwrap().at, 1200);
        assert!(m.vehicle(0, 1, true, 0.0, false, 1300, Others, on_no_road(), || true).is_none() && m.under().count() == 0);
        assert!(m.gone([0.0; 3], 200.0, false, 9000).is_empty() && m.vehicles.is_empty());
    }

    /// The ground under a car is his who left it there, or the player's if he drives it away.
    #[test]
    fn the_ground_under_a_car_is_his_who_left_it_there() {
        let under = Some(Line { a: [0.0; 2], b: [1.0, 0.0], at: 0, half: 0.8, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] });
        for (came, goes, whose) in [(Others, Others, Others), (Player, Player, Player), (Player, Others, Player), (Others, Player, Player)] {
            let stood = || {
                let mut m = Marks::default();
                m.vehicle(0, 1, true, 0.0, false, 1000, came, on_no_road(), || false);
                m.vehicles.get_mut(&1).unwrap().under = under;
                m
            };
            let mut m = stood();
            assert!(m.vehicle(0, 1, false, 0.0, false, 1100, goes, on_no_road(), || false).is_none());
            assert_eq!(m.vehicle(0, 1, true, 0.0, false, 1200, goes, on_no_road(), || false).unwrap().whose, whose);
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
            m.vehicle(0, set, false, 0.0, false, 1000, Player, on_no_road(), || false);
            let v = m.vehicles.get_mut(&set).unwrap();
            (v.stood, v.under) = (true, Some(l));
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

    /// What stands there as it is first seen has bare ground under it, in the bubble and out of it, but not what a script puts
    /// there close by. After a sleep all has, his own that he drove there too, and where he loads a game by a bed he slept in.
    #[test]
    fn in_the_bubble_only_a_scripts_own_was_not_there_before() {
        use super::super::super::there;
        static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _one = ONE.lock();
        let (set, entity) = (0x7600_0000usize, 0x7601_0000usize);
        there(set + 8, entity);
        there(entity + 0x9C, 40u32);
        let bubble = Bubble { cam: [100.0, 200.0], far: 50.0, ..Bubble::default() };
        let at = |x: f32| there(entity + 0x70, [x, 200.0f32, 5.0, 0.0]);
        let first = |m: &mut Marks, now: u64| {
            m.vehicles.clear();
            m.vehicle(0, set, false, 0.0, false, now, Others, on_no_road(), || true);
            m.vehicles[&set].before
        };
        // Long after the game was loaded.
        let of = |bubble: Bubble| Marks { bubble, anew: ANEW.load(Ordering::Relaxed), slept: SLEPT.load(Ordering::Relaxed), beds: Beds { all: Vec::new(), read: true }, ..Marks::default() };
        for (x, kept, before) in [(110.0, 5, true), (149.0, 4, true), (151.0, 5, true), (110.0, A_SCRIPTS, false), (149.0, A_SCRIPTS, false), (151.0, A_SCRIPTS, true)] {
            (at(x), there(entity + KEPT_FOR, kept << 18));
            assert_eq!(first(&mut of(bubble), 1000), before, "{x} {kept}");
        }
        (at(151.0), there(entity + KEPT_FOR, 0u32));
        let mut m = of(bubble);
        assert!(first(&mut Marks::default(), 1000));
        // He drives there and gets out: nothing. He sleeps: it stood there all the night; what comes a moment later, too.
        at(110.0);
        m.vehicles.clear();
        m.vehicle(0, set, true, 0.0, false, 2000, Player, on_no_road(), || false);
        m.vehicle(0, set, false, 0.0, false, 3000, Player, on_no_road(), || true);
        assert!(!m.vehicles[&set].before);
        (ANEW.fetch_add(1, Ordering::Relaxed), SLEPT.fetch_add(1, Ordering::Relaxed));
        m.vehicle(0, set, false, 0.0, false, 4000, Player, on_no_road(), || true);
        assert!(m.vehicles[&set].before && m.beds.all == [[100.0, 200.0]]);
        assert!(m.since(set) != Since::Came && m.slept_now() && !m.slept_now());
        // Of his others, too: one the game keeps for good, out of the bubble.
        there(entity + KEPT_FOR, FOR_GOOD << 18);
        (at(190.0), first(&mut m, 4001 + WAKES));
        assert!(m.since(set) != Since::Came);
        (at(110.0), there(entity + KEPT_FOR, 0u32));
        // The same one seen again stood there all along, another one of a script's did not.
        assert!(first(&mut m, 5000) && first(&mut m, 4001 + WAKES));
        (there(entity + 0x9C, 42u32), there(entity + KEPT_FOR, A_SCRIPTS << 18));
        assert!(!first(&mut m, 4001 + WAKES));
        there(entity + KEPT_FOR, 0u32);
        // He drives off again.
        m.vehicle(0, set, true, 0.0, false, 20_000, Player, on_no_road(), || false);
        assert!(!m.vehicles[&set].before);
        // A new start by that bed, and one far from it.
        for (cam, before) in [([130.0, 200.0], true), ([100.0, 270.0], false)] {
            let mut m = Marks { beds: Beds { all: vec![[100.0, 200.0]], read: true }, ..of(Bubble { cam, far: 90.0, ..bubble }) };
            ANEW.fetch_add(1, Ordering::Relaxed);
            first(&mut m, 1000);
            assert_eq!(m.vehicles[&set].night, before, "{cam:?}");
        }
        // The file.
        let file = std::env::temp_dir().join(format!("dws-{}.beds", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let mut b = Beds::default();
        b.look(Some(&file));
        (0..40).for_each(|i| b.slept([i as f32 * 25.0, 1.5], None));
        b.slept([980.0, 1.5], Some(&file));
        assert!((0..200).any(|_| std::fs::read_to_string(&file).is_ok_and(|t| t.lines().count() == PLACES) || { std::thread::sleep(std::time::Duration::from_millis(10)); false }));
        let mut c = Beds::default();
        c.look(Some(&file));
        assert!(c.all == b.all && c.all[0] == [980.0, 1.5] && places::<2>("1\nx y\n1 NaN\n\n4 5 6\n1 2\n", 9) == [[1.0, 2.0]]);
        let _ = std::fs::remove_file(&file);
    }

    /// The files with his beds and where he parked, whole, cut off anywhere, with other bytes here and there, or full of anything: each line that is a place is one, all else is left out, and no
    /// more are kept than there is room for. What comes after that is kept as ever, and written so that it is read again.
    #[test]
    fn files_with_anything_in_them_are_read() {
        let file = std::env::temp_dir().join(format!("dws-{}.anything", std::process::id()));
        let mut n = 0x9E37_79B9_7F4A_7C15u64;
        let mut dice = |most: usize| {
            n ^= n << 13;
            n ^= n >> 7;
            n ^= n << 17;
            (n >> 16) as usize % most.max(1)
        };
        const WORDS: [&str; 20] = ["1", "-3585.4", "1e38", "-3.4e38", "1e39", "NaN", "inf", "-inf", "1e-45", "-0.0", "+7", "0x10", "1,5", ".", "-", "", "\0", "\u{FEFF}4.0", "99999999999999999999999999", "\t2"];
        const ENDS: [&str; 5] = [" ", "\n", "\r\n", "  ", "\n\n"];
        let mut whole = 0;
        for round in 0..1500 {
            let many = dice(140);
            let stood: Vec<[f32; 3]> = (0..many).map(|_| [0, 1, 2].map(|i| dice(80_000) as f32 * 0.1 - if i < 2 { 4000.0 } else { 50.0 })).collect();
            let mut bytes = text(stood.iter().copied()).into_bytes();
            match round % 5 {
                0 => {}
                1 => bytes.truncate(dice(bytes.len() + 1)),
                2 => (0..1 + dice(12)).for_each(|_| { let (at, to) = (dice(bytes.len()), dice(256) as u8); bytes.get_mut(at).into_iter().for_each(|b| *b = to) }),
                3 => bytes = (0..dice(4000)).map(|_| dice(256) as u8).collect(),
                _ => bytes = (0..dice(900)).flat_map(|_| [WORDS[dice(WORDS.len())], ENDS[dice(ENDS.len())]]).collect::<String>().into_bytes(),
            }
            std::fs::write(&file, &bytes).unwrap();
            let (mut b, mut p) = (Beds::default(), Parked::default());
            (b.look(Some(&file)), p.look(Some(&file)));
            assert!(b.all.len() <= PLACES && p.all.len() <= LEFT && b.all.iter().flatten().chain(p.all.iter().flat_map(|p| &p.0)).all(|v| v.is_finite()), "{round}");
            if round % 5 == 0 {
                let same = p.all.iter().zip(&stood).all(|(a, b)| apart(a.0, *b) < 0.2 && a.1);
                assert!(same && p.all.len() == many.min(LEFT) && b.all.is_empty(), "{round}");
                whole += 1;
            }
            // He sleeps and parks, and drives off again.
            let here = [dice(8000) as f32 - 4000.0, dice(8000) as f32 - 4000.0, 7.5];
            (b.slept([here[0], here[1]], None), p.stands(here, round % 2 == 0, None));
            assert!(b.near([here[0] + 1.0, here[1]]) && p.holds(here) && b.all.len() <= PLACES && p.all.len() <= LEFT, "{round}");
            let again = places::<3>(&text(p.all.iter().map(|p| p.0)), LEFT);
            assert!(again.len() == p.all.len() && again.iter().zip(&p.all).all(|(a, b)| (0..3).all(|i| (a[i] - b.0[i]).abs() <= 0.06 + b.0[i].abs() * 1e-6)), "{round}");
            p.leaves(here);
            assert!(!p.holds(here), "{round}");
        }
        assert_eq!(whole, 300);
        let _ = std::fs::remove_file(&file);
    }

    /// As a game is loaded away from a bed, what others parked gets bare ground, near or not, also if the tracks begin
    /// before they know of the load; his own does not: neither the one the game has as his last, nor any other he left.
    #[test]
    fn as_a_game_is_loaded_the_ground_is_bare_under_what_others_parked() {
        use super::super::super::there;
        let (set, entity) = (0x7700_0000usize, 0x7701_0000usize);
        there(set + 8, entity);
        there(entity + 0x9C, 41u32);
        there(entity + 0x70, [110.0f32, 200.0, 5.0, 0.0]);
        let bubble = Bubble { cam: [100.0, 200.0], far: 50.0, ..Bubble::default() };
        // Without the game no ground is found, so a vehicle that is to have one is asked again later.
        let bare = |m: &mut Marks, from: u64| {
            m.vehicles.clear();
            (0..10).for_each(|i| assert!(m.vehicle(0, set, false, 0.0, false, from + i * 500, Others, on_no_road(), || true).is_none()));
            m.vehicles[&set].asked > from + 5000
        };
        let start = |left: &[[f32; 3]], last: usize| Marks { bubble, last, parked: Parked { all: left.iter().map(|p| (*p, true)).collect(), read: true, ..Parked::default() }, ..Marks::default() };
        for (left, last, is) in [(&[][..], 0, true), (&[], set, false), (&[], set + 1, true), (&[[111.0, 200.5, 5.2]], 0, false), (&[[113.0, 200.0, 5.0]], 0, true), (&[[110.0, 200.0, 9.0]], 0, true)] {
            assert_eq!(bare(&mut start(left, last), 1000), is, "{left:?} {last:x}");
        }
        // By what the game keeps it for, with other bits about that.
        for kept in 0..16u32 {
            there(entity + KEPT_FOR, kept << 18 | 0xFFC3_0005);
            assert_eq!(bare(&mut start(&[], 0), 1000), !matches!(kept, 6 | 7), "{kept}");
        }
        // What has snow on its roof is what has bare ground under it: known at once, or as soon as the game says whose it is.
        let roof = |m: &Marks| m.since(set) != Since::Came;
        for (kept, last, is) in [(5u32, 0, true), (6, 0, false), (7, 0, false), (5, set, false)] {
            there(entity + KEPT_FOR, kept << 18);
            let mut m = start(&[], last);
            m.vehicle(0, set, false, 0.0, false, 1000, Others, on_no_road(), || true);
            assert!(roof(&m) == is && bare(&mut m, 1000) == is && roof(&m) == is, "{kept}");
            let mut m = Marks { only_who: true, ..start(&[], 0) };
            m.vehicle(0, set, false, 0.0, false, 1000, Others, on_no_road(), || true);
            m.last = last;
            bare(&mut m, 1000);
            assert_eq!(roof(&m), is, "{kept}");
            // He gets into one that stood there, much later: it keeps what it has.
            m.vehicles.get_mut(&set).unwrap().before = true;
            m.last = set;
            (0..10).for_each(|i| _ = m.vehicle(0, set, false, 0.0, false, 50_000 + i * 500, Others, on_no_road(), || true));
            assert_eq!(roof(&m), is, "{kept}");
        }
        there(entity + KEPT_FOR, 5u32 << 18);
        // One that is pushed keeps what it has on it. As it is seen again it is one that came.
        let mut m = start(&[], 0);
        assert!(bare(&mut m, 1000) && roof(&m));
        there(entity + 0x70, [112.0f32, 200.0, 5.0, 0.0]);
        m.vehicle(0, set, true, 0.0, false, 7000, Others, on_no_road(), || true);
        there(entity + 0x70, [110.0f32, 200.0, 5.0, 0.0]);
        assert!(roof(&m) && !bare(&mut m, 1001 + WAKES) && !roof(&m));
        // One that stood there is known again, if the game took its wheels away for a while; not at another place.
        let mut m = start(&[], 0);
        bare(&mut m, 1000);
        for (x, is) in [(110.0f32, true), (113.0, false)] {
            there(entity + 0x70, [x, 200.0, 5.0, 0.0]);
            assert!(bare(&mut m, 200_000) == is && roof(&m) == is, "{x}");
        }
        there(entity + 0x70, [110.0f32, 200.0, 5.0, 0.0]);
        // Later in the game another one that is there does, too.
        let mut m = start(&[], 0);
        assert!(bare(&mut m, 1000));
        there(entity + 0x9C, 42u32);
        assert!(bare(&mut m, 1001 + WAKES));
        there(entity + 0x9C, 41u32);
        // He drives there and gets out; that is kept once, and where he only waited is not.
        let mut m = Marks { last: set, ..start(&[], 0) };
        let mut now = 100_000;
        for (x, out) in [(110.0f32, false), (150.0, false), (190.0, true), (230.0, false)] {
            there(entity + 0x70, [x, 200.0, 5.0, 0.0]);
            m.vehicle(0, set, true, 0.0, false, now, Player, on_no_road(), || out);
            (1..20).for_each(|i| assert!(m.vehicle(0, set, false, 0.0, false, now + i * 500, Player, on_no_road(), || out).is_none()));
            now += 20_000;
        }
        assert_eq!(m.parked.all, [([230.0, 200.0, 5.0], true), ([190.0, 200.0, 5.0], true)]);
        // It counts at the next start, of which the game may have none as his last.
        let kept = places::<3>(&text(m.parked.all.iter().map(|p| p.0)), LEFT);
        for x in [190.0f32, 230.0, 150.0] {
            there(entity + 0x70, [x, 200.0, 5.0, 0.0]);
            let from = |x: f32| Marks { bubble: Bubble { cam: [x, 200.0], ..bubble }, ..start(&kept, 0) };
            assert_eq!(bare(&mut from(x), 1000), x == 150.0, "{x}");
            // From far off nobody is asked for: it is only taken to have stood there.
            assert!(!bare(&mut from(x + TOLD_FROM + 1.0), 1000));
        }
    }

    /// Under one that came over the snow the ground is never bare, however long it stands and snows, and
    /// however long nobody saw it. Under one that was there before it is.
    #[test]
    fn a_car_that_came_over_the_snow_leaves_nothing() {
        use super::super::super::there;
        let mut m = Marks::default();
        m.vehicle(0, 1, true, 0.0, true, 1000, Player, on_no_road(), || false);
        (1..=6000).for_each(|i| assert!(m.vehicle(0, 1, false, 0.0, true, 1000 + i * 100, Player, on_no_road(), || true).is_none()));
        assert!(m.vehicles[&1].asked == 1000 && m.vehicle(0, 1, true, 0.0, true, 700_000, Player, on_no_road(), || true).is_none());
        // One that was there before is parked once nobody is at its wheel, twice in a row; that is
        // not asked of one that came.
        let looks = |set: usize, came: bool, empty: &dyn Fn(u64) -> bool| {
            let (mut m, asked) = (Marks::default(), std::cell::Cell::new(0));
            m.vehicle(0, set, came, 0.0, false, 1000, Others, on_no_road(), || true);
            let parked = (1..=50).find(|i| {
                let now = 1000 + i * 100;
                m.vehicle(0, set, false, 0.0, false, now, Others, on_no_road(), || { asked.set(asked.get() + 1); empty(now) });
                // Without the game its ground is not to be had: it is to be asked again later.
                m.vehicles[&set].asked > now
            });
            (parked, asked.get())
        };
        assert_eq!(looks(3, false, &|_| true), (Some(8), 2));
        // Somebody sat in it as it was first seen: he came in it, and gets out later. One who got in and out at once did not.
        assert_eq!([looks(3, false, &|_| false), looks(3, false, &|now| now > 2000), looks(3, true, &|_| true)], [(None, 2), (None, 2), (None, 0)]);
        assert_eq!(looks(3, false, &|now| now != 1800), (Some(16), 4));
        // One seen again after it was gone for long is known by its number, until the snow is another.
        let (set, entity) = (0x7300_0000usize, 0x7301_0000usize);
        there(set + 8, entity);
        there(entity + 0x9C, 77u32);
        m.vehicle(0, set, true, 0.0, false, 710_000, Player, on_no_road(), || true);
        for (now, came) in [(900_000, true), (1_000_000, false)] {
            m.gone([0.0; 3], 200.0, false, now);
            assert!(m.vehicles.is_empty());
            if !came {
                m.clear();
            }
            m.vehicle(0, set, false, 0.0, false, now, Others, on_no_road(), || true);
            assert_eq!(m.vehicles[&set].before, !came);
        }
        // And by where it stands, if the game gives it another number or takes it away and puts it there again; but not one
        // beside it.
        let mut m2 = Marks::default();
        there(entity + 0x70, [10.0f32, 20.0, 5.0, 0.0]);
        there(entity + 0x9C, 90u32);
        m2.vehicle(0, set, true, 0.0, false, 1_100_000, Player, on_no_road(), || true);
        for (id, x, before) in [(91u32, 10.3f32, false), (92, 12.5, true), (90, 10.0, false)] {
            m2.vehicles.clear();
            there(entity + 0x70, [x, 20.0f32, 5.0, 0.0]);
            there(entity + 0x9C, id);
            m2.vehicle(0, set, false, 0.0, false, 1_200_000, Others, on_no_road(), || true);
            assert_eq!(m2.vehicles[&set].before, before, "{id}");
        }
        // One without a number at first has it once it rolls.
        let (mut m3, late) = (Marks::default(), 0x7500_0000usize);
        m3.vehicle(0, late, false, 0.0, false, 1000, Others, on_no_road(), || false);
        there(late + 8, entity);
        there(entity + 0x9C, 95u32);
        m3.vehicle(0, late, true, 0.0, false, 1100, Others, on_no_road(), || false);
        assert!(m3.came.contains_key(&95));
        // Not of all there ever were: of those that drove last.
        for n in 0..5000u32 {
            there(entity + 0x9C, 100 + n);
            m.vehicles.remove(&set);
            m.vehicle(0, set, true, 0.0, false, 2_000_000 + u64::from(n), Others, on_no_road(), || true);
        }
        assert!((CAME..=2 * CAME).contains(&m.came.len()) && (0..CAME as u32).all(|n| m.came.contains_key(&(5099 - n))), "{}", m.came.len());
        // Put elsewhere, or another one with its wheels: what was under the first goes.
        let l = Line { a: [0.0; 2], b: [1.0, 0.0], at: 0, half: 0.8, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] };
        m.vehicle(0, 1, false, 0.0, false, 3_000_000, Others, on_no_road(), || false);
        assert!(m.vehicles[&1].before && m.elsewhere(1, false).is_none() && m.vehicles.contains_key(&1)); // the same one still
        let v = m.vehicles.get_mut(&1).unwrap();
        (v.id, v.under) = (Some(5), Some(l));
        assert_eq!(m.elsewhere(1, false).unwrap().at, 0);
        assert!(!m.vehicles.contains_key(&1) && m.elsewhere(1, true).is_none());
    }

    /// The game's memory with cars and people in it, followed as the worker follows them.
    struct World {
        t: super::super::Tracks,
        now: u64,
        /// The real time as `now` was 0.
        begun: std::time::Instant,
        cam: [f32; 3],
        /// The bare ground kept as one drove off.
        left: Vec<Line>,
    }

    /// The other tests go by the real time.
    impl Drop for World {
        fn drop(&mut self) {
            super::super::super::REAL.set(None);
        }
    }

    const WORLD: usize = 0x9_4000_0000;
    const PER: usize = 0x50;
    const ROWS: usize = 16;
    /// The slot of the seats, and somebody's body.
    const SEATS_AT: usize = 0x28;
    const BODY_AT: usize = 0x14;
    const NOBODY: u32 = 0x1_FFFF;

    impl World {
        /// Long after a game was loaded, with this bubble (m).
        fn new(far: f32) -> World {
            use super::super::super::there;
            use super::super::{RVA_ROWS, feet};
            let [cars, people] = [0x9_0100_0000usize, 0x9_0200_0000];
            for (per, rows, slots, pools, at) in [
                (RVA_SLOTS_PER, RVA_ROWS, RVA_SLOTS, RVA_WHEELS, cars),
                (feet::RVA_SLOTS_PER, feet::RVA_ROWS, feet::RVA_SLOTS, feet::RVA_POOLS, people),
            ] {
                (there(WORLD + per, PER as u32), there(WORLD + rows, ROWS as u32));
                (there(WORLD + slots, at), there(WORLD + pools, at + 0x1_0000));
                there(at, [0xFFFFu16; ROWS * PER]);
                (0..PER).for_each(|slot| there(at + 0x1_0000 + slot * 0x10, [at + 0x10_0000 + slot * 0x2_0000, 0x2000usize]));
            }
            network(WORLD, &[], 0.0);
            // The kind's own table, with which slot has the seats; no box there.
            let kind = WORLD + RVA_VEHICLES;
            (there(kind + 0x14, PER as u32), there(kind + 0x20, cars), there(kind + 0x30, cars + 0x1_0000));
            (there(kind + 0x4A, 0xFFu8), there(kind + 0x77, SEATS_AT as u8));
            let mut t = super::super::Tracks::new();
            (t.reach, t.with_marks, t.with_cars, t.bubble.far) = (200.0, true, true, far);
            t.marks = Marks { anew: ANEW.load(Ordering::Relaxed), slept: SLEPT.load(Ordering::Relaxed), beds: Beds { all: Vec::new(), read: true }, parked: Parked { read: true, ..Parked::default() }, ..Marks::default() };
            let mut w = World { t, now: 1_000_000, begun: std::time::Instant::now(), cam: [0.0, 0.0, 6.0], left: Vec::new() };
            // The player is the first of the people, on foot.
            w.person(1, None);
            there(WORLD + 0xAB5_6E38, World::entity(3, 1));
            w
        }

        fn entity(kind: usize, n: usize) -> usize {
            0x9_2000_0000 + kind * 0x100_0000 + n * 0x1000
        }

        fn part(kind: usize, slot: usize, n: usize) -> usize {
            [0x9_0100_0000, 0x9_0200_0000][kind - 2] + 0x10_0000 + slot * 0x2_0000 + n * 0x2000
        }

        /// Gives the `n`th of a kind this part, or takes it away; where it is.
        fn has(kind: usize, slot: usize, n: usize, is: bool) -> usize {
            use super::super::super::there;
            let at = World::part(kind, slot, n);
            there([0x9_0100_0000, 0x9_0200_0000][kind - 2] + (n * PER + slot) * 2, if is { n as u16 } else { 0xFFFF });
            there(at + 8, [World::entity(kind, n) | 1, 0]);
            at
        }

        fn set(n: usize) -> usize {
            World::part(2, WHEEL_SLOT, n)
        }

        /// A car that faces east there, with nobody in it.
        fn car(&mut self, n: usize, x: f32, y: f32) {
            use super::super::super::there;
            let (entity, set) = (World::entity(2, n), World::has(2, WHEEL_SLOT, n, true));
            let wheels = |i: usize| 0x9_3000_0000 + (n * 4 + i) * 0x2000;
            (there(entity + 0x20, entity + 0x800), there(entity + 0x830, [[-0.95f32, -2.3, -0.5, 0.0], [0.95, 2.3, 1.0, 0.0]]));
            (there(entity + 0x30, 2u8), there(entity + 0xFA, 1u8), there(entity + KEPT_FOR, 5u32 << 18));
            there(entity + 0x9C, (7 << 22 | 2 << 17 | n) as u32);
            (there(set + 0x90, [0u32, 4]), there(set + 0x98, set + 0x100), there(set + 0x100, [0usize, 1, 2, 3].map(wheels)));
            let seats = World::has(2, SEATS_AT, n, true);
            (there(seats + 0x40, 0u8), there(seats + 0x84, [NOBODY; 16]));
            World::touches(n, true);
            self.put(n, x, y);
        }

        fn put(&mut self, n: usize, x: f32, y: f32) {
            use super::super::super::there;
            there(World::entity(2, n) + 0x40, [[0.0f32, -1.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [x, y, 5.5, 0.0]]);
            for (i, at) in [[1.35, 0.8], [1.35, -0.8], [-1.35, 0.8], [-1.35, -0.8]].into_iter().enumerate() {
                let wheel = 0x9_3000_0000 + (n * 4 + i) * 0x2000;
                there(wheel + 0xB0, [x + at[0], y + at[1], 5.0f32]);
            }
        }

        fn at(n: usize) -> [f32; 2] {
            rd::<[f32; 2]>(World::entity(2, n) + 0x70).unwrap()
        }

        /// Whether its wheels touch the ground, as the game has it.
        fn touches(n: usize, is: bool) {
            (0..4).for_each(|i| super::super::super::there(0x9_3000_0000 + (n * 4 + i) * 0x2000 + 0xA0, [u32::from(is), 0, 0, 0]));
        }

        /// The game takes a car's wheels away for a while, and gives them back.
        fn wheels(n: usize, are: bool) {
            super::super::super::there(World::has(2, WHEEL_SLOT, n, are) + 0x90, [0u32, if are { 4 } else { 0 }]);
        }

        /// Somebody is about; one who rides has a vehicle, which he is in, or was in last.
        fn person(&mut self, n: usize, rides: Option<(usize, bool)>) {
            use super::super::super::there;
            let entity = World::entity(3, n);
            (there(entity + 0x30, 3u8), there(entity + 0x70, [0.0f32, 0.0, 5.0, 0.0]), there(entity + 0x80, [0u32; 7]));
            there(entity + 0x9C, (7 << 22 | 3 << 17 | n) as u32);
            World::has(3, BODY_AT, n, true);
            let state = World::has(3, super::super::feet::SLOT_STATE, n, rides.is_some());
            let (car, inside) = rides.unwrap_or_default();
            there(state + 0x10, if inside { 0x8020u32 } else { 0x8000 });
            there(state + 0x898, if rides.is_some() { World::entity(2, car) } else { 0 });
            if rides.is_some() {
                self.wheel(car, inside.then_some(n));
            }
        }

        /// Who is at the wheel.
        fn wheel(&mut self, car: usize, who: Option<usize>) {
            super::super::super::there(World::part(2, SEATS_AT, car) + 0x84, who.map_or(NOBODY, |n| (7 << 22 | 3 << 17 | n) as u32));
        }

        /// He is not about any more. Whom he left at a wheel is not there either.
        fn no_person(n: usize) {
            [BODY_AT, super::super::feet::SLOT_STATE].into_iter().for_each(|slot| _ = World::has(3, slot, n, false));
        }

        fn run(&mut self, ms: u64) {
            for _ in 0..ms / 50 {
                self.now += 50;
                super::super::super::REAL.set(Some(self.begun + std::time::Duration::from_millis(self.now)));
                self.t.player.look(WORLD, self.now);
                let kept = self.t.follow(WORLD, self.cam, self.now);
                self.left.extend(kept.into_iter().filter(|l| l.pass == 0 && l.half > 0.3));
            }
        }

        /// It goes east, or west, so far (m) at this speed (m/s).
        fn drive(&mut self, n: usize, by: f32, speed: f32) {
            let [x, y] = World::at(n);
            let steps = (by.abs() / speed / 0.05).ceil() as usize;
            for i in 1..=steps {
                self.put(n, x + by * i as f32 / steps as f32, y);
                self.run(50);
            }
        }

        /// The camera goes there at this speed.
        fn goes(&mut self, to: [f32; 2], speed: f32) {
            let from = self.cam;
            let steps = ((to[0] - from[0]).hypot(to[1] - from[1]) / speed / 0.05).ceil() as usize;
            for i in 1..=steps {
                (0..2).for_each(|k| self.cam[k] = from[k] + (to[k] - from[k]) * i as f32 / steps as f32);
                self.run(50);
            }
        }

        /// How much snow is on it, and whether the ground under it is bare.
        fn is(&self, n: usize) -> (f32, bool) {
            let ([x, y], set) = (World::at(n), World::set(n));
            let bare = self.t.marks.under().any(|l| ((l.a[0] + l.b[0]) * 0.5 - x).hypot((l.a[1] + l.b[1]) * 0.5 - y) < 1.0);
            (self.t.coats.snow_on(set).unwrap_or(-1.0), bare)
        }

        /// A game is loaded, or he sleeps.
        fn anew(&mut self, by_the_bed: bool, slept: bool) {
            if by_the_bed {
                self.t.marks.beds.all = vec![[self.cam[0], self.cam[1]]];
            }
            super::super::stands_anew(slept);
        }
    }

    /// Both, and neither: what stood there before the snow has all of it on top and bare ground below.
    const BOTH: (f32, bool) = (1.0, true);
    const NEITHER: (f32, bool) = (0.0, false);

    /// He drives in, fills it up, walks about it and drives off.
    #[test]
    fn who_drives_to_a_pump_leaves_nothing() {
        let mut w = World::new(50.0);
        w.car(2, 120.0, 10.0);
        w.person(2, Some((2, true)));
        w.run(100);
        w.drive(2, -105.0, 9.0);
        w.run(3000);
        assert_eq!(w.is(2), NEITHER);
        w.person(2, Some((2, false)));
        w.run(60_000);
        assert_eq!(w.is(2), NEITHER);
        w.person(2, Some((2, true)));
        w.run(2000);
        w.drive(2, 40.0, 6.0);
        assert!(w.is(2) == NEITHER && w.left.is_empty());
    }

    /// What the pass shows of the snow (of 1) at a point of a small picture with these lines about a place.
    fn seen(lines: &[Line], mid: [f32; 2], now: u64) -> (super::super::Sheet, impl Fn(&super::super::Sheet, f32, f32) -> f32) {
        let mut s = super::super::Sheet::new(mid, super::super::NEAR_SIDE, 0.0, 600_000, now);
        s.draw_all(lines.iter().copied(), &[]);
        (s, |s, x, y| {
            let i = ((s.from[1] + s.span() - y) / super::super::STEP) as usize * s.side + ((x - s.from[0]) / super::super::STEP) as usize;
            let gone = super::super::DUG.saturating_sub(s.tread[i]) as f32 / super::super::DUG as f32;
            ((f32::from(s.cover[i]) / 255.0 - super::super::EDGE) / 0.16).clamp(0.0, 1.0) * (1.0 - gone)
        })
    }

    /// Below a car that stood there before the snow it gets thinner bit by bit from the outline on, in one place sooner than in
    /// the next, and some of it lies in the middle, too: more on a lawn than on a road.
    #[test]
    fn the_snow_thins_out_below_a_car() {
        use super::super::super::there;
        let mut middles = Vec::new();
        for kind in [4u32, 56] {
            let mut w = World::new(20.0);
            w.car(2, 20.0, 10.0);
            // The game's materials: what its wheels stand on is the third.
            (there(WORLD + 0xA9B_33C0, 0x7_1000_0000usize), there(0x7_1000_0000 + 0x10, 0xFFFFu64), there(0x7_1000_0000 + 0x18, [8u32, 0x90]), there(0x7_1000_0000 + 0x20, 0x7_2000_0000usize));
            there(0x7_2000_0000 + 3 * 0x90 + 0x40, kind);
            (0..4).for_each(|i| there(0x9_3000_0000 + (2 * 4 + i) * 0x2000 + 0x128, 0x5_0003u64));
            w.run(3000);
            assert_eq!(w.is(2), BOTH);
            let under: Vec<Line> = w.t.marks.under().collect();
            let (s, snow) = seen(&under, [20.0, 10.0], w.now);
            let step = super::super::STEP;
            // From its side to its middle: how much it changes from point to point, and how far in half of it is gone.
            let ways: Vec<Vec<f32>> = (0..26).map(|i| 18.5 + i as f32 * step).flat_map(|x| [-1.0f32, 1.0].map(|to| (0..9).map(|k| snow(&s, x, 10.0 + to * (1.0 - k as f32 * step))).collect())).collect();
            let steepest = ways.iter().map(|w| w.windows(2).map(|w| w[0] - w[1]).fold(0.0, f32::max)).sum::<f32>() / ways.len() as f32;
            let half: Vec<f32> = ways.iter().map(|w| w.iter().position(|v| *v < 0.75).unwrap_or(9) as f32 * step).collect();
            let (least, most) = (half.iter().fold(9.0f32, |a, b| a.min(*b)), half.iter().fold(0.0f32, |a, b| a.max(*b)));
            assert!(steepest < 0.45 && most - least >= 0.2 && ways.iter().all(|w| w[0] > 0.9), "{kind}: {steepest} {least} {most}");
            // Nothing of it is beyond the car.
            let out = |i: usize| ((s.from[0] + (i % s.side) as f32 * step - 20.0).abs() > 2.35) || ((s.from[1] + s.span() - (i / s.side) as f32 * step - 10.0).abs() > 1.0);
            assert!((0..s.cover.len()).all(|i| s.cover[i] == 255 && s.press[i] == 255 || !out(i)));
            let middle: Vec<f32> = (0..20).map(|i| snow(&s, 18.9 + i as f32 * step, 10.0)).collect();
            middles.push(middle.iter().sum::<f32>() / 20.0);
        }
        assert!((0.1..0.5).contains(&middles[0]) && (0.4..0.8).contains(&middles[1]) && middles[1] > middles[0] + 0.2, "{middles:?}");
    }

    /// One that came over the snow bares nothing, whatever happens to it: it is turned over and slides on its side, is set on
    /// its wheels again and left there. Where it lay the snow is pressed, and no farther than its own outline goes.
    #[test]
    fn one_that_is_turned_over_bares_nothing() {
        use super::super::super::there;
        let mut w = World::new(20.0);
        w.car(2, 60.0, 10.0);
        w.person(2, Some((2, true)));
        w.run(100);
        w.drive(2, -30.0, 12.0);
        World::touches(2, false);
        // On its right side it slides 5 m to the south.
        for i in 0..40 {
            let y = 10.0 - 5.0 * (1.0 - (1.0 - i as f32 / 40.0).powi(2));
            there(World::entity(2, 2) + 0x40, [[0.0f32, 0.0, -1.0, 0.0], [1.0, 0.0, 0.0, 0.0], [0.0, -1.0, 0.0, 0.0], [30.0, y, 5.81, 0.0]]);
            w.run(50);
        }
        w.run(5000);
        let (s, _) = seen(&w.left, [30.0, 8.0], w.now);
        assert!(s.cover.iter().all(|c| *c == 255), "no ground is bare");
        let step = super::super::STEP;
        let pressed: Vec<[f32; 2]> = (0..s.press.len()).filter(|&i| s.press[i] < 160).map(|i| [s.from[0] + (i % s.side) as f32 * step, s.from[1] + s.span() - (i / s.side) as f32 * step]).collect();
        assert!(pressed.len() > 800 && pressed.iter().all(|p| (p[0] - 30.0).abs() < 2.36 && (4.0..10.6).contains(&p[1])), "{}", pressed.len());
        // On its wheels again, and nobody in it.
        World::touches(2, true);
        w.put(2, 30.0, 5.0);
        w.person(2, Some((2, false)));
        w.run(60_000);
        World::no_person(2);
        w.run(60_000);
        assert_eq!(w.is(2), NEITHER);
    }

    /// A fire melts the snow bit by bit, and not far.
    #[test]
    fn a_fire_melts_slowly() {
        let mut f = Fire { since: 1000, ..Fire::default() };
        let all: Vec<(u64, f32)> = (0..200).map(|i| 1000 + i * 500).filter_map(|now| f.melts(1.6, 60_000, now).map(|far| (now, far))).collect();
        assert!(all[0].1 < 0.2 && all.windows(2).all(|w| w[1].1 - w[0].1 < 0.15 && w[1].1 >= w[0].1), "{all:?}");
        assert!(all.iter().find(|a| a.1 >= 0.75).is_some_and(|a| a.0 > 20_000) && all.last().unwrap().1 <= 0.8 && all.len() < 16, "{all:?}");
        assert!(Fire { since: 0, ..Fire::default() }.melts(20.0, 60_000, 90_000) == Some(BURNS[1]));
    }

    /// Near or far, in the bubble or out of it: what is parked has all its snow and bare ground below it from the first look on, and that
    /// stays so as he comes up to it.
    #[test]
    fn a_parked_car_has_both_from_the_first_look_on() {
        for x in [12.0f32, 38.0, 60.0, 150.0] {
            for far in [0.0, 50.0, 100.0] {
                let mut w = World::new(far);
                w.run(5000);
                w.car(2, x, 10.0);
                w.run(100);
                assert_eq!(w.is(2), BOTH, "{x} {far}");
                let from = w.now;
                for step in 0..200 {
                    w.cam[0] += ((x - 10.0) / 100.0).min(1.0) * if step < 100 { 1.0 } else { 0.0 };
                    w.run(50);
                    assert_eq!(w.is(2), BOTH, "{x} {far}, {} ms", w.now - from);
                }
            }
        }
    }

    /// A street through all of this, with a lane each way: its middle is 2.7 m north and south of the line, and there is room to park at
    /// the kerb.
    fn street() {
        network(WORLD, &[Street { from: [-300.0, 0.0], to: [300.0, 0.0], lanes: [1, 1], width: 5.4, single: false, traffic: 0 }], 5.0);
    }

    /// One that waits on its lane has neither from the first look on, though nobody is known to sit in it, near or far, and whether its wheels
    /// touch the ground or not. What is parked at the kerb beside it, or stands on the lane the wrong way round, has both.
    #[test]
    fn who_waits_on_a_lane_has_neither_near_or_far() {
        for (x, touches) in [(12.0f32, true), (60.0, true), (150.0, true), (150.0, false), (190.0, true)] {
            let mut w = World::new(100.0);
            street();
            w.run(5000);
            (w.car(2, x, -2.9), w.car(3, x, -4.4), w.car(4, x, 2.7));
            World::touches(2, touches);
            w.run(100);
            assert!(w.is(2) == NEITHER && w.is(3) == BOTH && w.is(4) == BOTH, "{x} {touches}: {:?} {:?} {:?}", w.is(2), w.is(3), w.is(4));
            World::touches(2, true);
            w.goes([x - 10.0, 0.0], 25.0);
            w.run(5000);
            assert!(w.is(2) == NEITHER && w.is(3) == BOTH && w.is(4) == BOTH, "{x} {touches}");
            w.drive(2, 30.0, 6.0);
            assert!(w.is(2) == NEITHER && w.left.is_empty());
        }
    }

    /// After a sleep, too, all that is parked is white and what waits on a lane is not; his own is, wherever he left it.
    #[test]
    fn after_a_night_who_waits_on_a_lane_has_neither() {
        let mut w = World::new(50.0);
        street();
        (w.car(2, 20.0, -2.9), w.car(3, 20.0, -4.4), w.car(4, 8.0, -2.7));
        w.person(1, Some((4, false)));
        w.run(3000);
        assert_eq!((w.is(2), w.is(3)), (NEITHER, BOTH));
        w.anew(false, true);
        w.run(1000);
        assert_eq!((w.is(2), w.is(3), w.is(4)), (NEITHER, BOTH, BOTH));
        w.run(10_000);
        assert_eq!((w.is(2), w.is(3), w.is(4)), (NEITHER, BOTH, BOTH));
    }

    /// One the game makes on its way, with nobody known to be in it, has nothing on it as soon as it is seen to go; one that settles where
    /// it was put stands there.
    #[test]
    fn who_drives_as_it_is_first_seen_has_neither() {
        for speed in [3.0f32, 9.0, 25.0] {
            let mut w = World::new(0.0);
            w.run(500);
            w.car(2, 60.0, 10.0);
            w.drive(2, speed * 0.3, speed);
            assert!(w.is(2) == NEITHER && w.left.is_empty(), "{speed}: {:?}", w.is(2));
        }
        let mut w = World::new(0.0);
        w.run(500);
        w.car(2, 60.0, 10.0);
        w.drive(2, 0.15, 1.0);
        w.run(500);
        assert_eq!(w.is(2), BOTH);
    }

    /// Far off nobody was known to be in it, and it stood on no lane, as in a yard: it was taken for parked. Once the game has its driver its
    /// snow goes bit by bit, wherever that is, also if that is soon after it was first seen.
    #[test]
    fn who_was_taken_for_parked_loses_its_snow_bit_by_bit() {
        for (x, after) in [(150.0f32, 6000), (70.0, 6000), (35.0, 6000), (35.0, 600), (20.0, 400)] {
            let mut w = World::new(100.0);
            w.run(3000);
            w.car(2, x, 10.0);
            w.run(after);
            assert_eq!(w.is(2), BOTH, "{x} {after}");
            w.person(2, Some((2, true)));
            let (mut was, from, mut step) = (1.0f32, w.now, 0.0f32);
            while was > 0.0 && w.now < from + 10_000 {
                w.run(50);
                (step, was) = (step.max(was - w.is(2).0), w.is(2).0);
            }
            assert!(step < 0.1 && (2000..=4500).contains(&(w.now - from)) && w.is(2) == NEITHER, "{x} {after}: {step} {}", w.now - from);
        }
    }

    /// One that is there all at once with its driver in it, near or far, in the bubble or not.
    #[test]
    fn who_sits_in_it_as_it_is_first_seen_came_in_it() {
        for x in [20.0f32, 60.0, 150.0] {
            for far in [0.0, 30.0, 80.0] {
                let mut w = World::new(far);
                w.car(2, x, 10.0);
                w.person(2, Some((2, true)));
                w.run(3000);
                assert_eq!(w.is(2), NEITHER, "{x} {far}");
                w.goes([x - 15.0, 0.0], 15.0);
                w.run(50_000);
                assert_eq!(w.is(2), NEITHER, "{x} {far}");
                w.drive(2, 30.0, 6.0);
                assert!(w.is(2) == NEITHER && w.left.is_empty(), "{x} {far}");
            }
        }
    }

    /// Far off the game leaves its driver out: he is there only once the camera is near. Or not even then, and it
    /// drives off, or waits at a light far away and goes on.
    #[test]
    fn a_driver_the_game_left_out_came_in_it() {
        for comes_at in [60.0f32, 45.0, 25.0] {
            let mut w = World::new(50.0);
            w.car(2, 150.0, 10.0);
            w.run(4000);
            w.goes([150.0 - comes_at, 0.0], 20.0);
            w.person(2, Some((2, true)));
            w.run(5000);
            assert_eq!(w.is(2), NEITHER, "{comes_at}");
            w.drive(2, 30.0, 6.0);
            assert!(w.is(2) == NEITHER && w.left.is_empty(), "{comes_at}");
        }
        for near in [100.0f32, 45.0] {
            let mut w = World::new(50.0);
            w.car(2, 150.0, 10.0);
            w.run(4000);
            w.goes([150.0 - near, 0.0], 20.0);
            w.run(2000);
            w.drive(2, 60.0, 6.0);
            assert!(w.is(2) == NEITHER && w.left.is_empty(), "{near}: {:?} {}", w.is(2), w.left.len());
        }
    }

    /// Its snow goes in front of him then: bit by bit, in some seconds. As a game is loaded it goes at once.
    #[test]
    fn the_snow_goes_bit_by_bit_if_he_may_see_it() {
        for (loads, most, long) in [(false, 0.1, 2000..=4500), (true, 1.0, 50..=600)] {
            let mut w = World::new(0.0);
            w.car(2, 25.0, 10.0);
            if loads {
                w.anew(false, false);
            }
            w.run(if loads { 1200 } else { 20_000 });
            assert_eq!(w.is(2), BOTH);
            w.person(2, Some((2, true)));
            let (mut was, from, mut step) = (1.0f32, w.now, 0.0f32);
            while was > 0.0 && w.now < from + 10_000 {
                w.run(50);
                let is = w.is(2).0;
                assert!(is <= was);
                (step, was) = (step.max(was - is), is);
            }
            assert!(step <= most && long.contains(&(w.now - from)) && w.is(2) == NEITHER, "{loads}: {step} {}", w.now - from);
        }
    }

    /// After a night too, by a load or a sleep: who sits in it came in it, also if the game has him a moment
    /// after the car. Those nobody has stood there.
    #[test]
    fn after_a_night_too_who_sits_in_it_came_in_it() {
        for slept in [false, true] {
            for late in [0u64, 1500, 4000, 9000] {
                let mut w = World::new(50.0);
                w.anew(true, slept);
                (w.car(2, 15.0, 10.0), w.car(3, 15.0, -10.0));
                if slept {
                    // They were there before: one came, one stood.
                    w.run(3000);
                    w.anew(true, true);
                }
                if late == 0 {
                    w.person(2, Some((2, true)));
                }
                w.run(late.max(2000));
                w.person(2, Some((2, true)));
                w.run(5000);
                assert_eq!((w.is(2), w.is(3)), (NEITHER, BOTH), "{slept} {late}");
                w.drive(2, 30.0, 6.0);
                assert!(w.is(2) == NEITHER && w.left.is_empty(), "{slept} {late}");
            }
        }
    }

    /// He walks off and the game takes him away, then the car's wheels for a while: nothing comes back.
    #[test]
    fn what_he_came_in_stays_that_when_he_is_gone() {
        let mut w = World::new(0.0);
        w.car(2, 20.0, 10.0);
        w.person(2, Some((2, true)));
        w.run(2000);
        w.person(2, Some((2, false)));
        w.run(5000);
        World::no_person(2);
        w.run(60_000);
        assert_eq!(w.is(2), NEITHER);
        World::wheels(2, false);
        w.run(10_000);
        assert!(w.t.marks.vehicles.is_empty());
        World::wheels(2, true);
        w.run(10_000);
        assert_eq!(w.is(2), NEITHER);
    }

    /// So it is if the game had taken its wheels away as he went to sleep: its snow was that of the night by then.
    #[test]
    fn a_night_without_its_wheels_changes_nothing() {
        let mut w = World::new(0.0);
        w.car(2, 20.0, 10.0);
        w.car(3, 20.0, -10.0);
        w.person(2, Some((2, false)));
        w.run(3000);
        assert_eq!((w.is(2), w.is(3)), (NEITHER, BOTH));
        World::wheels(2, false);
        w.run(3000);
        w.anew(true, true);
        w.run(100);
        World::wheels(2, true);
        w.run(5000);
        assert_eq!((w.is(2), w.is(3)), (NEITHER, BOTH));
    }

    /// Somebody who was about on foot gets into one that stood there and drives off: its snow goes with the drive,
    /// and the ground it stood on is bare. So does the player.
    #[test]
    fn who_gets_into_one_that_stood_there_leaves_its_ground() {
        for (who, rode) in [(3usize, false), (3, true), (1, false)] {
            let mut w = World::new(0.0);
            (w.car(2, 20.0, 10.0), w.car(4, 60.0, 30.0));
            w.person(who, rode.then_some((4, false)));
            w.run(5000);
            assert_eq!(w.is(2), BOTH);
            w.person(who, Some((2, true)));
            w.run(3000);
            assert_eq!(w.is(2), BOTH, "{who} {rode}");
            w.drive(2, 5.0, 3.0);
            let (snow, bare) = w.is(2);
            assert!(snow > 0.9 && !bare && w.left.len() == 1, "{who} {rode}: {snow} {bare} {}", w.left.len());
        }
        // Pushed away, with nobody in it.
        let mut w = World::new(0.0);
        w.car(2, 20.0, 10.0);
        w.run(3000);
        w.drive(2, 2.0, 2.0);
        assert!(w.is(2).0 == 1.0 && w.left.len() == 1);
    }

    /// Somebody who was about gets into one that stood there just as that is first seen: its snow and the ground below it
    /// are judged as one.
    #[test]
    fn who_gets_in_as_it_is_first_seen_took_one_with_both() {
        for late in [0u64, 50, 200, 400] {
            let mut w = World::new(0.0);
            (w.car(4, 60.0, 30.0), w.person(3, None));
            w.run(5000);
            w.car(2, 20.0, 10.0);
            w.run(late);
            w.person(3, Some((2, true)));
            w.run(10_000);
            assert_eq!(w.is(2), BOTH, "{late}");
        }
    }

    /// One goes farther off than the tracks are followed, stops there, and he comes to it: it did not stand there.
    #[test]
    fn one_that_drove_far_off_has_neither() {
        let mut w = World::new(0.0);
        w.car(2, 215.0, 10.0);
        w.run(2000);
        w.drive(2, 25.0, 8.0);
        w.run(3000);
        w.goes([225.0, 0.0], 25.0);
        w.run(5000);
        assert_eq!(w.is(2), NEITHER);
    }

    /// Far off the game may move traffic without wheels that touch the ground: one that waited there and goes on came over
    /// the snow, whenever its wheels touch it, and whether it is known from before or not.
    #[test]
    fn one_moved_without_its_wheels_came_over_the_snow() {
        for touches_after in [0u64, 1, 4] {
            for known in [false, true] {
                let mut w = World::new(50.0);
                w.car(2, 90.0, 10.0);
                if known {
                    w.run(500);
                    w.drive(2, 10.0, 8.0);
                    w.goes([-400.0, 0.0], 60.0);
                    w.run(5000);
                    w.goes([0.0, 0.0], 60.0);
                    assert!(w.t.marks.came.contains_key(&id_of(World::set(2)).unwrap()));
                }
                w.t.coats.clear();
                w.t.marks.vehicles.clear();
                World::touches(2, false);
                w.run(3000);
                (0..touches_after).for_each(|_| w.drive(2, -8.0, 8.0));
                World::touches(2, true);
                w.drive(2, -20.0, 8.0);
                w.run(3000);
                assert_eq!(w.is(2), NEITHER, "{touches_after} {known}");
            }
        }
    }

    /// Nobody was at its wheel as it was looked at, and nobody was seen to get in: with somebody there as it drives off the
    /// game had left him out. So it had if he was known before without it, but sat where the car is.
    #[test]
    fn a_driver_who_was_not_seen_to_get_in_came_in_it() {
        use super::super::super::there;
        for sits in [false, true] {
            let mut w = World::new(0.0);
            w.car(2, 20.0, 10.0);
            let seat = || there(World::entity(3, 4) + 0x70, [20.3f32, 10.4, 5.4, 0.0]);
            if sits {
                w.person(4, None);
                seat();
            }
            w.run(4000);
            assert_eq!(w.is(2), BOTH);
            if sits {
                w.person(4, Some((2, true)));
                seat();
                w.run(4000);
            } else {
                w.wheel(2, Some(9));
            }
            w.drive(2, 30.0, 6.0);
            assert!(w.is(2) == NEITHER && w.left.is_empty(), "{sits}: {:?}", w.is(2));
        }
    }

    /// What is kept of the snow on one that drove is lost: as it is known again it has not all of it, though it stands.
    #[test]
    fn one_that_drove_is_not_white_again() {
        let mut w = World::new(0.0);
        w.car(2, 20.0, 10.0);
        w.person(2, Some((2, true)));
        w.run(100);
        w.drive(2, 30.0, 8.0);
        w.run(500);
        w.t.coats.clear();
        w.run(3000);
        assert_eq!(w.is(2), NEITHER);
    }

    /// His own: clean as a game is loaded, and as all others after a night, whoever was in it with him.
    #[test]
    fn his_own_is_clean_after_a_load_and_white_after_a_night() {
        for with_somebody in [false, true] {
            let mut w = World::new(50.0);
            w.car(2, 8.0, 3.0);
            super::super::super::there(World::entity(2, 2) + KEPT_FOR, A_SCRIPTS << 18);
            w.person(1, Some((2, false)));
            if with_somebody {
                w.person(5, Some((2, false)));
            }
            w.anew(false, false);
            w.run(5000);
            assert_eq!(w.is(2), NEITHER, "{with_somebody}");
            w.anew(false, true);
            w.run(5000);
            assert_eq!(w.is(2), BOTH, "{with_somebody}");
        }
    }

    /// Another car has the place in memory of one that came, and its set of wheels, close to where that was.
    #[test]
    fn another_one_in_its_place_is_looked_at_anew() {
        let mut w = World::new(0.0);
        w.car(2, 20.0, 10.0);
        w.person(2, Some((2, true)));
        w.run(3000);
        World::no_person(2);
        w.wheel(2, None);
        super::super::super::there(World::entity(2, 2) + 0x9C, (8 << 22 | 2 << 17 | 2) as u32);
        w.put(2, 26.0, 12.0);
        w.run(5000);
        assert_eq!(w.is(2), BOTH);
    }

    /// What it pulls came with it. A trailer that stands there alone was there, though it has no seats.
    #[test]
    fn a_trailer_came_with_what_pulls_it() {
        use super::super::super::there;
        for pulled in [true, false] {
            let mut w = World::new(0.0);
            (w.car(2, 20.0, 10.0), w.car(3, 14.0, 10.0));
            World::has(2, SEATS_AT, 3, false);
            w.person(2, Some((2, true)));
            let hook = World::has(2, 0x2D, 2, pulled);
            (there(hook + 0x88, hook + 0x100), there(hook + 0x100 + 0x108, World::entity(2, 3)));
            w.run(60_000);
            assert_eq!((w.is(2), w.is(3)), (NEITHER, if pulled { NEITHER } else { BOTH }), "{pulled}");
        }
    }

    /// Whatever people and cars do: what has bare ground under it has all its snow on it, and all else that did not drive
    /// has neither; and only what stood there leaves its ground as it drives off.
    #[test]
    fn both_halves_of_it_go_together() {
        let mut seed = 1u32;
        let mut any = |n: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) % n
        };
        let mut were = [0; 2];
        for round in 0..16 {
            let mut w = World::new([0.0, 30.0, 60.0][round % 3]);
            let mut drove = [false; 8];
            (2..8).for_each(|n| w.car(n, 20.0 + any(140) as f32, n as f32 * 12.0));
            for _ in 0..24 {
                let n = 2 + any(6) as usize;
                match any(9) {
                    0 => w.person(n, Some((n, true))),
                    1 => w.person(n, Some((n, false))),
                    2 => {
                        World::no_person(n);
                        w.wheel(n, None);
                    }
                    3 => {
                        w.person(n, None);
                        w.wheel(n, None);
                    }
                    4 => {
                        let (was, left) = (w.is(n), w.left.len());
                        w.drive(n, 12.0, 6.0);
                        drove[n] = true;
                        assert!(w.left.len() - left <= usize::from(was == BOTH), "{round} {n} {was:?}");
                    }
                    5 => {
                        let [x, y] = World::at(n);
                        w.goes([x - 12.0, y], 25.0);
                    }
                    6 => {
                        w.anew(true, true);
                        drove = [false; 8];
                    }
                    7 => {
                        World::wheels(n, false);
                        w.run(3000);
                        World::wheels(n, true);
                    }
                    _ => {}
                }
                w.run(u64::from(any(4)) * 1000 + 200);
            }
            for n in 2..8 {
                let [x, y] = World::at(n);
                w.goes([x - 12.0, y], 40.0);
                w.run(8000);
                let (snow, bare) = w.is(n);
                assert!(if drove[n] { !bare } else { [BOTH, NEITHER].contains(&(snow, bare)) }, "{round} {n}: {snow} {bare}, drove: {}", drove[n]);
                were[usize::from(bare)] += 1;
            }
        }
        assert!(were[0] > 20 && were[1] > 10, "{were:?}");
    }

    /// One that stood there and only settles, as the game goes over to its nearer way to move it, stands there still.
    #[test]
    fn a_car_that_settles_does_not_drive_off() {
        let mut w = World::new(0.0);
        w.car(2, 20.0, 10.0);
        w.run(3000);
        w.put(2, 20.12, 10.0);
        w.run(3000);
        assert!(w.is(2) == BOTH && w.left.is_empty());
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
