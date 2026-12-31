//! A small world in made-up memory, for tests: vehicles, the player and a camera, looked at by the real code tick by
//! tick as in the game, and the snow on them and on the ground as the pass finds it in the small picture.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use super::super::roof::made::{Game, forget};
use super::super::{Comes, FALLING, GROUND, REAL, There, WAITS, on_the_road, there};
use super::roads::made::{Street, network};
use super::*;

const BASE: usize = 0x7F_0000_0000;
/// The parts of the vehicles by number, their pools, sets of wheels, seats, hooks and wheels, and themselves.
const NUMBERS: usize = 0x1000_0000;
const POOLS: usize = 0x1100_0000;
const SETS: usize = 0x1200_0000;
const SEATS: usize = 0x1300_0000;
const HOOKS: usize = 0x1400_0000;
const CARS: usize = 0x2000_0000;
/// The same of the people: only what they are in counts.
const PEOPLE_NUMBERS: usize = 0x4000_0000;
const PEOPLE_POOLS: usize = 0x4100_0000;
const STATES: usize = 0x4300_0000;
const HIM: usize = 0x5000_0000;
const RENDERER: usize = 0x6000_0000;
const PARTS_EACH: usize = 0x60;
const ROWS: usize = 32;
const SLOT_SEATS: usize = 0x40;
const SLOT_HOOK: usize = 0x2D;
const SLOT_STATE: usize = 0x47;
const NOBODY: u32 = 0x1_FFFF;

thread_local! {
    /// The small picture made last, once a test looks at them.
    static MADE: RefCell<Option<Vec<u16>>> = const { RefCell::new(None) };
    /// The same of the large one.
    static LARGE: RefCell<Option<Vec<u64>>> = const { RefCell::new(None) };
}

/// In place of the game's maker of textures.
pub(super) fn made<T>(picture: &[T]) -> usize {
    if size_of::<T>() == 8 {
        return LARGE.with_borrow_mut(|m| {
            let Some(m) = m else { return 0 };
            // SAFETY: eight bytes each.
            *m = unsafe { std::slice::from_raw_parts(picture.as_ptr().cast::<u64>(), picture.len()) }.to_vec();
            2
        });
    }
    MADE.with_borrow_mut(|m| {
        let Some(m) = m.as_mut().filter(|_| size_of::<T>() == 2) else { return 0 };
        // SAFETY: two bytes each.
        *m = unsafe { std::slice::from_raw_parts(picture.as_ptr().cast::<u16>(), picture.len()) }.to_vec();
        1
    })
}

/// A car that faces east.
#[derive(Clone, Copy)]
struct Car {
    at: [f32; 2],
    speed: f32,
    driven: bool,
    pulls: Option<usize>,
    /// What the game keeps it for.
    kept: u32,
    /// How often its place in the game's lists was given, to it and to those before it.
    given: u32,
    /// It has two wheels, one behind the other, so wide (m).
    two: Option<f32>,
    /// The game says of none of its wheels that there is ground under it, and nothing new of where they are; and it is so high over the
    /// road (m).
    groundless: Option<f32>,
}

struct World {
    /// The real time and the snow's (ms): that stands behind the game's menu.
    ms: f64,
    snow: f64,
    menu: bool,
    begun: Instant,
    cam: [f32; 3],
    /// How high the ground is.
    ground: f32,
    cars: Vec<Car>,
    /// Which one the player is in, or was in last.
    his: Option<(usize, bool)>,
    to: Choices,
    lies: bool,
    /// The game loads: it is to lie, but the game has no cover of the ground yet.
    loads: bool,
    tracks: Tracks,
    /// What the thread for worn streets does; `None`: there is none.
    streets: Option<ruts::Laid>,
    /// What the game's rays find.
    game: Game,
    /// How long the last look took (ms).
    took: f32,
}

impl World {
    /// Cars that stand there, the first of them far off from the rest: so the game was loaded long ago as he comes to
    /// those.
    fn new(cars: &[[f32; 2]]) -> World {
        let begun = Instant::now();
        forget();
        REAL.set(Some(begun));
        MADE.set(Some(Vec::new()));
        for (kind, numbers, pools) in [([RVA_SLOTS_PER, RVA_SLOTS, RVA_WHEELS], NUMBERS, POOLS), ([0xABB_EECC, 0xABB_EED8, 0xABB_EEE8], PEOPLE_NUMBERS, PEOPLE_POOLS)] {
            there(BASE + kind[0], PARTS_EACH as u32);
            there(BASE + kind[1], numbers);
            there(BASE + kind[2], pools);
            (0..ROWS * PARTS_EACH).for_each(|i| there(numbers + i * 2, 0xFFFFu16));
        }
        [RVA_ROWS, 0xABB_EEC8].into_iter().for_each(|at| there(BASE + at, ROWS as u32));
        for (at, pool) in [(POOLS + WHEEL_SLOT * 0x10, SETS), (POOLS + SLOT_SEATS * 0x10, SEATS), (POOLS + SLOT_HOOK * 0x10, HOOKS), (PEOPLE_POOLS + SLOT_STATE * 0x10, STATES)] {
            there(at, [pool, 0x1000usize]);
        }
        // The kind of the vehicles: the same tables, and which part has the seats.
        let kind = BASE + 0xABB_F820;
        there(kind + 0x14, PARTS_EACH as u32);
        there(kind + 0x20, NUMBERS);
        there(kind + 0x30, POOLS);
        there(kind + 0x4A, 0xFFu8);
        there(kind + 0x77, SLOT_SEATS as u8);
        there(BASE + RVA_SNOWREND, RENDERER);
        network(BASE, &[], 0.0);
        let mut tracks = Tracks::new();
        (tracks.hooked, tracks.made) = (true, 1);
        // No thread for the large picture.
        let far = Far { on: false, offs: 0, base: BASE, length: 0, largest: 3, cam: [0.0; 2], going: [0.0; 2], known: None, now: 0, when: None, old: Old::default(), ruts: false, laid: false, waits: false };
        tracks.shared = Some(Arc::new(Shared { roads: Mutex::default(), laid: AtomicBool::new(false), again: AtomicBool::new(false), streets: Mutex::default(), lines: Mutex::default(), cars: Mutex::default(), far: Mutex::new(far) }));
        // As the menu has it at first.
        let to = Choices { shown: true, length: 3, stay: 0, stay_snowing: 1, yours: 0, yours_snowing: 0, bare: 1, around: Some([[1, 4], [1, 2]]), bubble: 1, feet: false, hands: true, marks: true, wind: 0.0, cars: true, lies: 1.0, fell: 0.0, snowing: false, water: false, never_bare: false, ruts: None, roofs: false };
        let cars = cars.iter().map(|at| some(*at, 0.0, false)).collect();
        let mut w = World { ms: 1.0e5, snow: 1.0e5, menu: false, begun, cam: [-500.0, 0.0, 3.0], ground: 0.0, cars, his: None, to, lies: true, loads: false, tracks, streets: None, game: Game::default(), took: 0.0 };
        w.run(15.0);
        w
    }

    /// Puts all where it is.
    fn put(&self) {
        for (n, c) in self.cars.iter().enumerate() {
            let (car, set, row) = (CARS + n * 0x1_0000, SETS + n * 0x1000, NUMBERS + n * PARTS_EACH * 2);
            there(car + 0x30, 2u8);
            there(car + 0x20, car + 0x8000);
            there(car + 0x8030, [[-0.95f32, -2.3, -0.5, 0.0], [0.95, 2.3, 1.0, 0.0]]);
            there(car + 0x9C, c.given << 22 | 2 << 17 | n as u32);
            there(car + 0xE8, c.kept << 18);
            there(car + 0xFA, 1u8);
            there(car + 0x40, [[0.0f32, -1.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [c.at[0], c.at[1], self.ground + 0.5 + c.groundless.unwrap_or(0.0), 0.0]]);
            there(set + 8, car | 1);
            there(set + 0x90, [0u32, if c.two.is_some() { 2 } else { 4 }]);
            there(set + 0x98, set + 0x100);
            let places = if c.two.is_some() { [[0.55f32, 0.0f32], [-0.55, 0.0], [0.0; 2], [0.0; 2]] } else { [[1.4, 0.8], [1.4, -0.8], [-1.35, 0.8], [-1.35, -0.8]] };
            for (k, [x, y]) in places.into_iter().enumerate() {
                let wheel = car + 0x1_0000 / 2 + 0x1000 + k * 0x1800;
                there(set + 0x100 + k * 8, wheel);
                there(wheel + 0xA0, [u32::from(c.groundless.is_none()), 0, 0, 0]);
                if c.groundless.is_none() {
                    there(wheel + 0xB0, [c.at[0] + x, c.at[1] + y, self.ground]);
                }
                there(wheel + 0x1298, c.two.unwrap_or(0.25));
            }
            [WHEEL_SLOT, SLOT_SEATS].into_iter().for_each(|slot| there(row + slot * 2, n as u16));
            there(row + SLOT_HOOK * 2, if c.pulls.is_some() { n as u16 } else { 0xFFFF });
            let (seats, hook) = (SEATS + n * 0x1000, HOOKS + n * 0x1000);
            there(seats + 0x40, 0u8);
            there(seats + 0x84, if c.driven { c.given << 22 | 3 << 17 | 1 + n as u32 } else { NOBODY });
            there(hook + 0x88, hook + 0x90);
            there(hook + 0x90 + 0x108, c.pulls.map_or(0, |p| CARS + p * 0x1_0000));
            self.person(1 + n, c.given, c.driven.then_some((n, true)));
        }
        self.person(0, 7, self.his);
        there(BASE + 0xAB5_6E38, HIM);
        there(RENDERER + 0x2E0, self.cam);
    }

    /// A person, how often his place in the lists was given, and which vehicle he is in (`true`) or was in last.
    fn person(&self, n: usize, given: u32, of: Option<(usize, bool)>) {
        let (person, state) = (HIM + n * 0x1000, STATES + n * 0x1000);
        there(PEOPLE_NUMBERS + (n * PARTS_EACH + SLOT_STATE) * 2, if of.is_some() || n == 0 { n as u16 } else { 0xFFFF });
        there(person + 0x30, 3u8);
        there(person + 0x9C, given << 22 | 3 << 17 | n as u32);
        there(state + 8, person | 1);
        there(state + 0x10, if of.is_some_and(|o| o.1) { 0x20usize } else { 0 });
        there(state + 0x898, of.map_or(0, |o| CARS + o.0 * 0x1_0000));
    }

    /// The snow's time as the system counts, in steps.
    fn now(&self) -> u64 {
        ((self.snow / 15.625).floor() * 15.625) as u64
    }

    /// Goes on for so long (s).
    fn run(&mut self, s: f32) {
        let end = self.ms + f64::from(s) * 1000.0;
        while self.ms < end {
            self.tick();
        }
    }

    /// One look at all of it.
    fn tick(&mut self) {
        let passed = self.tracks.rest() as f64 + 0.6;
        self.ms += passed;
        if !self.menu {
            self.snow += passed;
            self.cars.iter_mut().for_each(|c| c.at[0] += c.speed * passed as f32 / 1000.0);
        }
        self.put();
        self.game.frame();
        REAL.set(Some(self.begun + Duration::from_micros((self.ms * 1000.0) as u64)));
        if self.lies {
            let from = Instant::now();
            self.tracks.tick(BASE, self.to, self.now());
            self.took = from.elapsed().as_secs_f32() * 1000.0;
        } else if self.loads {
            self.tracks.none_lies();
            self.tracks.let_go(BASE, self.now());
            self.tracks.prepares(BASE, &self.to, self.now());
        } else {
            self.tracks.none_lies();
            self.tracks.stop(BASE, self.now());
            self.tracks.let_go(BASE, self.now());
        }
        if let Some(laid) = &mut self.streets {
            lay_out(self.tracks.shared.as_ref().unwrap(), laid, &mut 0);
        }
        self.tracks.old = Old::default(); // no frames are counted here
    }

    /// The snow comes, as the worker has it, once the game has its cover of the ground; the large picture is made in so long (ms) after
    /// the vehicles are known. How many looks it takes, and how long (ms), until it is shown.
    fn snow_comes(&mut self, picture: f64) -> (u32, f64) {
        self.snow_comes_in(picture, false).0
    }

    /// The same, `loaded`: in a world that was just loaded. And after how long (ms) the ground is seen.
    fn snow_comes_in(&mut self, picture: f64, loaded: bool) -> ((u32, f64), f64) {
        self.tracks.pause();
        (self.lies, self.to.shown) = (true, false);
        let (mut is, from, mut known, mut ground) = (Comes::Not, self.ms, None, None);
        for looks in 0.. {
            let [near, all] = [false, true].map(|far| self.tracks.ready(far));
            is = is.next(There { built: true, loaded: loaded && self.tracks.lies(), known: near, all }, self.ms as u64);
            ground = ground.or(is.ground().then_some(self.ms - from));
            if is == Comes::Shown {
                self.to.shown = true;
                return ((looks, self.ms - from), ground.unwrap());
            }
            self.tick();
            let mut far = held(&self.tracks.shared.as_ref().unwrap().far);
            if far.known.is_some() && self.ms - *known.get_or_insert(self.ms) >= picture {
                (far.now, far.when) = (1, Some(super::super::instant()));
            }
        }
        unreachable!()
    }

    /// A street along the way he drives, with a lane each way whose middles are 2.7 m south and north of it, and room to park.
    fn street(&self) {
        network(BASE, &[Street { from: [-700.0, 0.0], to: [400.0, 0.0], lanes: [1, 1], width: 5.4, single: false, traffic: 0 }], 0.0);
    }

    /// He drives up to there from the west, at 25 m/s.
    fn comes(&mut self, to: [f32; 2]) {
        self.cam = [to[0] - 100.0, to[1], 3.0];
        for _ in 0..40 {
            self.run(0.1);
            self.cam[0] += 2.5;
        }
        self.run(2.0);
    }

    /// The point of the small picture at a place.
    fn point(&self, p: [f32; 2]) -> [usize; 2] {
        let from = held(&TILE).from;
        [(p[0] - from[0]) / STEP, (from[1] + NEAR_SPAN - p[1]) / STEP].map(|v| v as usize)
    }

    /// How much snow is on a car (0 to 1): by its number and its record.
    fn on(&self, n: usize) -> f32 {
        self.on_at(self.cars[n].at)
    }

    /// The number at this place.
    fn number(&self, p: [f32; 2]) -> Option<u16> {
        let [x, y] = self.point(p).map(|v| v / 4 * 4);
        match MADE.with_borrow(|m| m.as_ref().unwrap()[y * NEAR_SIDE + x]) & 31 {
            31 | 15 => None,
            n => Some(n % 16),
        }
    }

    /// How much snow is on the one whose number is at this place.
    fn on_at(&self, p: [f32; 2]) -> f32 {
        let Some(number) = self.number(p) else { return 1.0 };
        MADE.with_borrow(|m| {
            let fine = m.as_ref().unwrap();
            let word = |i: usize| fine[(usize::from(number) * coats::BLOCKS + i / 2) * 4 + i % 2];
            (1.0 - f32::from(word(2)) / 65535.0).max(f32::from(word(1) >> 5 & 63) / 63.0)
        })
    }

    /// How much of the snow is left on the ground there (0 to 1), pressed down or not.
    fn ground(&self, p: [f32; 2]) -> f32 {
        MADE.with_borrow(|m| {
            let [x, y] = self.point(p);
            f32::from(m.as_ref().unwrap()[y * NEAR_SIDE + x] >> 11) / 31.0
        })
    }

    /// How often the large picture was begun again.
    fn far_begun(&self) -> u32 {
        held(&self.tracks.shared.as_ref().unwrap().far).offs
    }

    /// Whether there is a hollow with thin snow below a car, and whether all its snow is on it.
    fn both(&self, n: usize) -> [bool; 2] {
        [self.ground(self.cars[n].at) < 0.55, self.on(n) > 0.9]
    }
}

/// The other tests go by what these say at first.
impl Drop for World {
    fn drop(&mut self) {
        (REAL.set(None), MADE.set(None));
        forget();
        STAY_NOW.iter().for_each(|s| s.store(STAYS[0], Ordering::Relaxed));
        held(&TILE).tex = 0;
    }
}

const PARKED: [[f32; 2]; 5] = [[-560.0, 0.0], [12.0, 6.0], [-16.0, -6.0], [28.0, 5.0], [38.0, -5.0]];

/// While snow lies the game's marks of tyres are kept off it, with tracks in it or without. Once none does they are the game's.
#[test]
fn marks_of_tyres_go_by_the_snow() {
    let laid = || [[3.0, 0.0], [400.0, 0.0]].map(crate::snow::native::skids::tests::laid_at);
    let mut w = World::new(&PARKED);
    w.comes([0.0, 0.0]);
    assert_eq!(laid(), [0.0; 2]);
    w.lies = false;
    w.run(1.0);
    assert_eq!(laid(), [1.0; 2]);
    (w.lies, w.to.length) = (true, 0);
    w.run(1.0);
    assert_eq!(laid(), [0.0; 2]);
}

/// He comes by the road to where cars are parked: they were there before the snow.
#[test]
fn what_is_parked_has_all_its_snow_and_bare_ground() {
    let mut w = World::new(&PARKED);
    w.comes([0.0, 0.0]);
    (1..5).for_each(|n| assert_eq!(w.both(n), [true; 2], "{n}"));
}

/// So it is in the largest bubble, however near cars are to leave tracks only.
#[test]
fn a_large_bubble_takes_no_parked_car_for_new() {
    let mut w = World::new(&PARKED);
    (w.to.bubble, w.to.around) = (0, Some([[3, 4], [3, 2]]));
    for x in (-300..=0).step_by(3) {
        w.cam = [x as f32, 0.0, 3.0];
        w.run(0.1);
    }
    w.run(2.0);
    (1..5).for_each(|n| assert_eq!(w.both(n), [true; 2], "{n}"));
}

/// It snowed for an hour, and that is over: one that waits with somebody at its wheel has nothing of it.
#[test]
fn one_that_waits_has_no_snow_of_long_ago() {
    let mut w = World::new(&[[-560.0, 0.0], [12.0, 6.0]]);
    let after = |from: f32, s: u32, flags: i32| (0..s).fold(from, |f, _| on_the_road(f, 1.0, flags));
    (w.cars[1].driven, w.to.fell) = (true, after(after(0.0, 3600, GROUND | FALLING), 90, GROUND));
    w.comes([0.0, 0.0]);
    assert!(w.both(1) == [false; 2] && w.on(1) < 0.01, "{}", w.on(1));
}

/// A parked car blows up: the ground melts, and so does the snow on it, but not on the next one.
#[test]
fn a_car_that_blows_up_has_no_snow_left() {
    let mut w = World::new(&PARKED);
    w.comes([0.0, 0.0]);
    let (blast, [x, y]) = (0x6100_0000usize, w.cars[1].at);
    there(blast, [0u32; 2]);
    there(blast + 0x60, [x, y, 0.8]);
    [0x10EC, 0x10F4].into_iter().for_each(|at| there(blast + at, 1.0f32));
    there(blast + 0x111C, 0i32);
    there(blast + 0x1A68, 1u32);
    // Its kind is not in the table: it goes by the game's fallback.
    there(BASE + 0x99A_B9A0 + 8, 0u16);
    there(BASE + 0x99A_BA00 + 0x20, [7.0f32; 2]);
    there(BASE + 0x764_5500, [0usize; 32]);
    there(BASE + 0x764_5500, blast);
    w.run(1.0);
    assert!(w.ground([x, y + 1.5]) < 0.4 && w.on(1) < 0.01 && w.both(2) == [true; 2], "{}", w.on(1));
}

/// A grenade melts the ground a few metres about it. A flash, which hardly hurts, leaves a spot, though it reaches farther.
#[test]
fn a_flash_leaves_a_small_spot() {
    for (kind, far, near) in [(0u32, true, true), (1, false, true)] {
        there(BASE + 0x764_5500, [0usize; 32]);
        let mut w = World::new(&PARKED);
        w.comes([0.0, 0.0]);
        let (blast, kinds) = (0x6100_0000usize, 0x6200_0000usize);
        there(blast, [kind, 0]);
        there(blast + 0x60, [0.0f32, 0.0, 0.1]);
        [0x10EC, 0x10F4].into_iter().for_each(|at| there(blast + at, 1.0f32));
        there(blast + 0x111C, 0i32);
        there(blast + 0x1A68, 1u32);
        there(BASE + 0x99A_B9A0, kinds);
        there(BASE + 0x99A_B9A0 + 8, 2u16);
        for (n, (hurts, reach, minor)) in [(60.0f32, 7.0f32, 0u8), (2.0, 12.0, 1)].into_iter().enumerate() {
            there(kinds + n * 0xC0 + 0x04, hurts);
            there(kinds + n * 0xC0 + 0x20, [reach; 2]);
            there(kinds + n * 0xC0 + 0x84, minor);
        }
        there(BASE + 0x764_5500, blast);
        w.run(1.0);
        assert_eq!((w.ground([1.4, 0.0]) < 0.4, w.ground([0.1, 0.1]) < 0.4), (far, near), "{kind}");
    }
}

/// Nothing is left of the tracks from before a night or a load, near or far, though what stands there has the night's
/// snow, and one that is made then stays.
#[test]
fn a_night_and_a_load_leave_no_tracks_of_before() {
    for slept in [true, false] {
        let mut w = World::new(&[[-560.0, 0.0], [-30.0, 0.0]]);
        w.cam = [0.0, -8.0, 3.0];
        w.cars[1].speed = 10.0;
        w.run(4.5);
        w.cars[1].speed = 0.0;
        w.run(1.0);
        let track = [w.cars[1].at[0] - 10.0, 0.8];
        assert!(w.ground(track) < 0.8, "{}", w.ground(track));
        let offs = w.far_begun();
        // It is told of for some seconds.
        for _ in 0..8 {
            super::stands_anew(slept);
            w.run(0.5);
        }
        assert!(w.ground(track) > 0.97, "{slept}: {}", w.ground(track));
        w.cars[1].speed = 10.0;
        w.run(2.0);
        super::stands_anew(false);
        w.run(0.5);
        assert!(w.ground([track[0] + 20.0, 0.8]) < 0.8, "{slept}");
        assert_eq!(w.far_begun(), offs + 1);
    }
}

/// After a night all that is parked has both, and what somebody waits in still has neither.
#[test]
fn the_snow_of_a_night_is_not_on_who_waits() {
    let mut w = World::new(&PARKED);
    w.cars[2].driven = true;
    w.comes([0.0, 0.0]);
    super::stands_anew(true);
    w.run(60.0);
    (1..5).for_each(|n| assert_eq!(w.both(n), [n != 2; 2], "{n}"));
}

/// Behind the game's menu a car keeps the snow it had, however fast it was, and gets none.
#[test]
fn behind_the_menu_the_snow_on_cars_stays_as_it_is() {
    let mut w = World::new(&[[-560.0, 0.0], [-80.0, 0.0], [-10.0, 6.0]]);
    w.comes([-90.0, -5.0]);
    w.cars[1].speed = 22.0;
    w.run(3.0);
    w.cam = [w.cars[1].at[0], -8.0, 3.0];
    w.run(0.2);
    let was = w.on(1);
    assert!((0.4..0.95).contains(&was), "{was}");
    w.menu = true;
    w.run(20.0);
    w.menu = false;
    w.run(0.05);
    assert!((w.on(1) - was).abs() < 0.03, "{was} {}", w.on(1));
}

/// With no bubble tracks are for another time as snow begins to fall, but as old as before.
#[test]
fn tracks_do_not_go_at_once_as_snow_begins_to_fall() {
    let mut w = World::new(&[[-560.0, 0.0], [-30.0, 0.0]]);
    (w.cam, w.to.around, w.to.stay) = ([0.0, -8.0, 3.0], None, 2);
    w.cars[1].speed = 10.0;
    w.run(4.0);
    w.cars[1].speed = 0.0;
    w.run(20.0);
    let track = [w.cars[1].at[0] - 10.0, 0.8];
    let was = w.ground(track);
    assert!(was < 0.8, "{was}");
    for snowing in [true, false] {
        w.to.snowing = snowing;
        w.run(0.5);
        assert!((w.ground(track) - was).abs() < 0.1, "{was} {}", w.ground(track));
    }
}

/// The snow goes off and comes back, as for a mission with a weather of its own: what stands about him has what it had.
#[test]
fn as_the_snow_comes_back_parked_cars_have_both() {
    let mut w = World::new(&PARKED);
    w.comes([0.0, 0.0]);
    w.lies = false;
    w.run(5.0);
    w.lies = true;
    w.run(3.0);
    (1..5).for_each(|n| assert_eq!(w.both(n), [true; 2], "{n}"));
}

/// He is all at once at another place, as for a mission, by taxi or as somebody else.
#[test]
fn where_he_is_put_parked_cars_have_both() {
    let mut w = World::new(&PARKED);
    w.cam = [0.0, 0.0, 3.0];
    w.run(3.0);
    (1..5).for_each(|n| assert_eq!(w.both(n), [true; 2], "{n}"));
}

/// He comes down from the air: vehicles are looked at only from 60 m above them on.
#[test]
fn as_he_comes_down_parked_cars_have_both() {
    let mut w = World::new(&PARKED);
    for x in 0..50 {
        w.cam = [-500.0 + 10.0 * x as f32, 0.0, 120.0];
        w.run(0.1);
    }
    for z in 0..110 {
        w.cam = [0.0, 0.0, 120.0 - z as f32];
        w.run(0.1);
    }
    w.run(2.0);
    (1..5).for_each(|n| assert_eq!(w.both(n), [true; 2], "{n}"));
}

/// A street is worn from the first picture on that is shown, also as the snow comes back while he is elsewhere; and the option takes that away
/// and brings it back.
#[test]
fn streets_are_worn_from_the_first_picture_on() {
    let mut w = World::new(&[]);
    w.streets = Some(ruts::Laid::default());
    network(BASE, &[Street { from: [-700.0, 0.0], to: [400.0, 0.0], lanes: [1, 1], width: 3.6, single: false, traffic: 10 }], 0.0);
    // Both ruts of a lane, which are not just where most wheels go, and what is beside it.
    let worn = |w: &World, x: f32| [-1.8 - 0.77, -1.8 + 0.77, -4.8].map(|y| (-5..=5).any(|k| w.ground([x, y + k as f32 * 0.1]) < 0.45));
    let noon = Some((20_000 * 24 * 3600 + 12 * 3600, 0.0, true));
    for (x, ruts) in [(0.0, noon), (-400.0, noon), (-400.0, None), (120.0, noon)] {
        w.lies = false;
        w.run(3.0);
        (w.cam, w.to.ruts) = ([x, 2.0, 3.0], ruts);
        let (_, took) = w.snow_comes(300.0);
        assert!(took < 1500.0, "{x} {took}");
        for off in [-30.0, 0.0, 25.0] {
            assert_eq!(worn(&w, x + off), [ruts.is_some(), ruts.is_some(), false], "{x} {off} {}", ruts.is_some());
        }
    }
    let at = w.cam[0];
    w.to.ruts = None;
    w.run(2.5);
    assert_eq!(worn(&w, at), [false; 3]);
    w.to.ruts = noon;
    w.run(2.5);
    assert_eq!(worn(&w, at), [true, true, false]);
    // As he goes on they are there before he is.
    for _ in 0..60 {
        w.cam[0] -= 3.0;
        w.run(0.1);
        assert_eq!(worn(&w, w.cam[0] - 45.0), [true, true, false], "{}", w.cam[0]);
    }
    // A minute after the snow is gone nothing of it is kept, and it is there again with the first picture of the next snow.
    let kept = |w: &World| held(&w.tracks.shared.as_ref().unwrap().lines).ruts.bytes();
    w.lies = false;
    w.run(50.0);
    assert!(kept(&w) > 0);
    w.run(20.0);
    assert_eq!(kept(&w), 0);
    let (_, took) = w.snow_comes(300.0);
    assert!(took < 1500.0 && worn(&w, w.cam[0]) == [true, true, false], "{took}");
}

/// No snow lies below a roof from the first picture on, also where streets are not worn; and the option takes that away and brings it back.
#[test]
fn below_a_roof_there_is_no_snow() {
    let mut w = World::new(&[]);
    w.streets = Some(ruts::Laid::default());
    network(BASE, &[], 0.0);
    paths::made::meshes(BASE, &ruts::made::station([60.0, 60.0], 0.0));
    (w.cam, w.to.roofs, w.lies) = ([52.0, 48.0, 3.0], true, false);
    w.run(3.0);
    let (_, took) = w.snow_comes(300.0);
    let none = |w: &World| [[60.0, 60.0], [58.0, 57.5], [60.0, 67.0], [48.0, 60.0]].map(|p| w.ground(p) < 0.05);
    assert!(took < 1500.0 && none(&w) == [true, true, false, false], "{took} {:?}", none(&w));
    for (on, is) in [(false, [false; 4]), (true, [true, true, false, false])] {
        w.to.roofs = on;
        w.run(2.5);
        assert_eq!(none(&w), is, "{on}");
    }
}

/// The hooks for wheels are told only of those blocks of the small picture that changed. By that they know what all of it says, whatever happened.
#[test]
fn what_wheels_go_by_is_what_the_small_picture_says() {
    use crate::snow::native::skids::{Told, tests};
    let _one = tests::alone();
    let mut w = World::new(&[[-20.0, -1.9], [12.0, 1.9], [30.0, 6.0], [58.0, 60.0]]);
    w.streets = Some(ruts::Laid::default());
    let street = |from: [f32; 2], to: [f32; 2]| Street { from, to, lanes: [1, 1], width: 3.8, single: false, traffic: 9 };
    network(BASE, &[street([-500.0, 0.0], [500.0, 0.0]), street([40.0, -400.0], [40.0, 400.0])], 0.0);
    paths::made::meshes(BASE, &[ruts::made::station([60.0, 60.0], 0.0), paths::made::along([-120.0, 9.0], [30.0, 9.0], 3.0, 0.0, 5)].concat());
    let noon = 20_000 * 24 * 3600 + 12 * 3600;
    (w.cam, w.to.ruts, w.to.roofs, w.his) = ([0.0, 2.0, 3.0], Some((noon, 0.0, true)), true, Some((0, true)));
    w.run(3.0);
    let (mut many, mut in_blocks) = (Vec::new(), 0);
    for step in 0..90u32 {
        let r = |k: u32| chance(step, k, 77);
        // At last the small picture goes to the game in blocks, as with little memory.
        w.tracks.coarse = step >= 70;
        match step % 9 {
            0 => w.cam = [r(0) * 70.0, r(1) * 70.0, 3.0],
            1 => (0..4).for_each(|n| w.cars[n].speed = r(n as u32) * 15.0),
            3 => w.to.ruts = Some((noon + (r(0) * 40_000.0) as i64, (r(1) * 1.4).max(0.0), r(2) < 0.6)),
            5 => w.to.roofs = r(0) < 0.4,
            7 => (w.to.snowing, w.to.fell, w.to.never_bare) = (r(0) < 0.0, r(1).abs(), r(2) < 0.0),
            _ => w.cam = [w.cars[0].at[0] + r(0) * 6.0, w.cars[0].at[1] + r(1) * 6.0, 3.0],
        }
        for _ in 0..3 + step % 4 {
            w.cam[0] += r(5) * 4.0;
            w.run(0.12);
        }
        let s = w.tracks.sheet.as_mut().unwrap();
        let from = s.from.map(|v| (v / STEP).round() as i64);
        let mut others = std::mem::take(&mut s.others);
        many.push(others.iter().filter(|o| **o).count());
        // What is due is told now, and then all of it by another one, which knows of nothing before.
        let gone = |i: usize| s.told_there(i);
        w.tracks.skids.tell(u64::MAX / 2 + u64::from(step) * 1000, from, &s.marked, &mut others, gone);
        let known = tests::map();
        Told::default().tell(0, from, &s.marked, &mut vec![true; others.len()], gone);
        let all = tests::map();
        assert!(!others.contains(&true) && known == all, "{step}: {} points", known.iter().zip(&all).filter(|(a, b)| a != b).count());
        assert!(step < 2 || all.iter().filter(|v| **v != [0; 3]).count() > 5000 && (s.fine.is_empty() || all.iter().any(|v| v[2] == 255)), "{step}");
        s.others = others;
        in_blocks += usize::from(s.fine.is_empty());
        w.tracks.skids.none();
    }
    many.sort_unstable();
    assert!(many[45] < 5000 && many[89] > 10_000 && in_blocks > 5, "{many:?} {in_blocks}");
}

/// The large picture goes on with the streets beyond it, wherever he is, for as long as they are to be worn.
#[test]
fn far_streets_are_in_the_large_picture() {
    let mut w = World::new(&[]);
    w.streets = Some(ruts::Laid::default());
    let street = |from: [f32; 2], to: [f32; 2]| Street { from, to, lanes: [1, 1], width: 3.6, single: false, traffic: 10 };
    network(BASE, &[street([-900.0, 0.0], [900.0, 0.0]), street([300.0, -900.0], [300.0, 900.0])], 0.0);
    LARGE.set(Some(Vec::new()));
    let noon = Some((20_000 * 24 * 3600 + 12 * 3600, 0.0, true));
    (w.cam, w.to.ruts, w.to.length) = ([0.0, 2.0, 3.0], noon, 1);
    let mut large = Large::default();
    // How much is said to be missing on the way from one place to another, north to south.
    let mut across = |w: &mut World, x: f32| {
        for _ in 0..12 {
            w.run(0.1);
            large.last = None;
            large.round(w.tracks.shared.as_ref().unwrap());
            held(&w.tracks.shared.as_ref().unwrap().far).old = Old::default(); // no frames are counted here
        }
        let (packed, s) = (LARGE.with_borrow(|m| m.clone().unwrap()), large.sheet.as_ref().unwrap());
        assert!(s.banded && s.beyond.is_some() && packed.len() == s.packed.len() && held(&w.tracks.shared.as_ref().unwrap().far).now == 2);
        let (row, out) = (s.side / 4, (x - s.mid()[0]) / s.span());
        assert!((0.45..4.0).contains(&out), "{out}");
        let bx = ((0.4375 + (out - 0.4375) / (out + 0.0625) / 16.0 + 0.5) * row as f32) as usize;
        (0..row).filter(|by| packed[by * row + bx] as u32 >> 16 != packed[by * row + bx] as u32 & 0xFFFF).count()
    };
    let near = across(&mut w, 200.0);
    assert!((4..60).contains(&near), "{near}");
    // On the street that crosses it is dark all the way, and beyond that as before.
    assert!(across(&mut w, 450.0) >= 2);
    for _ in 0..60 {
        w.cam[0] -= 5.0;
        w.run(0.1);
    }
    let there = across(&mut w, -100.0);
    assert!((4..60).contains(&there), "{there}");
    w.to.ruts = None;
    assert_eq!(across(&mut w, -100.0), 0);
    w.to.ruts = noon;
    assert!(across(&mut w, -100.0) > 3);
    LARGE.set(None);
}

/// After a jump to another place the streets beyond the picture are there as soon as the roads about are known, not little by little.
#[test]
fn far_streets_are_there_at_once_elsewhere() {
    let mut w = World::new(&[]);
    w.streets = Some(ruts::Laid::default());
    let street = |from: [f32; 2], to: [f32; 2]| Street { from, to, lanes: [1, 1], width: 3.6, single: false, traffic: 10 };
    network(BASE, &[street([-900.0, 0.0], [900.0, 0.0]), street([5000.0, 300.0], [6800.0, 300.0])], 0.0);
    LARGE.set(Some(Vec::new()));
    (w.cam, w.to.ruts, w.to.length) = ([0.0, 2.0, 3.0], Some((20_000 * 24 * 3600 + 12 * 3600, 0.0, true)), 1);
    let mut large = Large::default();
    // How far streets are shown in each picture, in so many looks.
    let mut goes_on = |w: &mut World, looks: usize| -> Vec<f32> {
        (0..looks).filter_map(|_| {
            w.run(0.1);
            super::super::TIME.store(w.now(), Ordering::Release);
            large.last = None;
            large.round(w.tracks.shared.as_ref().unwrap());
            let mut f = held(&w.tracks.shared.as_ref().unwrap().far);
            f.old = Old::default(); // no frames are counted here
            large.last?;
            f.when = Some(super::super::instant());
            large.shown.as_ref().map(|s| s.1)
        }).collect()
    };
    assert_eq!(goes_on(&mut w, 30).last(), Some(&1024.0));
    // The first picture there comes before the roads are laid out.
    w.cam = [5900.0, 302.0, 3.0];
    let laid = w.streets.take();
    assert_eq!(goes_on(&mut w, 3).last(), Some(&0.0));
    w.streets = laid;
    let far = goes_on(&mut w, 30);
    assert!(far.last().is_some_and(|far| *far > 1000.0) && far.iter().all(|far| !(1.0..1000.0).contains(far)), "{far:?}");
    LARGE.set(None);
    super::super::TIME.store(0, Ordering::Release);
}

/// Where it takes long to lay the worn streets out, the snow on the ground and on vehicles is still shown at once, soon after the first pictures
/// are made without them.
#[test]
fn snow_comes_at_once_though_worn_streets_take_long() {
    let mut w = World::new(&PARKED);
    network(BASE, &[Street { from: [-700.0, 0.0], to: [400.0, 0.0], lanes: [1, 1], width: 5.4, single: false, traffic: 10 }], 0.0);
    (w.cam, w.lies, w.to.ruts) = ([0.0, 0.0, 3.0], false, Some((20_000 * 24 * 3600 + 12 * 3600, 0.0, true)));
    w.run(1.0);
    // Nothing lays them out here.
    let (_, took) = w.snow_comes(300.0);
    assert!(w.tracks.ready(true) && (RUTS_WAIT as f64..RUTS_WAIT as f64 + 500.0).contains(&took), "{took}");
}

/// In a world that was just loaded the ground is white from the first picture on, and the vehicles close by follow at once, however long the large
/// picture takes to say of those farther off which have less: parked ones with all their snow, and what drives with none.
#[test]
fn in_a_world_just_loaded_the_ground_waits_for_nothing() {
    let mut w = World::new(&PARKED);
    w.street();
    (w.cam, w.lies, w.loads) = ([0.0, 0.0, 3.0], false, true);
    w.run(0.5);
    held(&w.tracks.shared.as_ref().unwrap().far).now = 1;
    w.loads = false;
    let ((_, took), ground) = w.snow_comes_in(900.0, true);
    assert!(ground == 0.0 && took < 135.0 && !w.tracks.ready(true), "{ground} {took}");
    (1..5).for_each(|n| assert_eq!(w.both(n), [true; 2], "{n}"));
}

/// While the game loads the streets about the player are laid out already, and the large picture can be made with them, before any camera is known. So once
/// the game has its cover of the ground nobody waits for them.
#[test]
fn streets_are_laid_out_while_the_game_loads() {
    let mut w = World::new(&PARKED);
    network(BASE, &[Street { from: [-700.0, 0.0], to: [400.0, 0.0], lanes: [1, 1], width: 5.4, single: false, traffic: 10 }], 0.0);
    (w.cam, w.lies, w.to.ruts) = ([0.0; 3], false, Some((20_000 * 24 * 3600 + 12 * 3600, 0.0, true)));
    w.run(1.0);
    w.streets = Some(ruts::Laid::default());
    // No player yet, one who is nowhere, and where he is.
    let of = |w: &World, what: fn(&Far) -> bool| what(&held(&w.tracks.shared.as_ref().unwrap().far));
    w.loads = true;
    there(HIM + 0x70, [0.0f32; 4]);
    w.run(0.2);
    assert!(!of(&w, |f| f.on));
    there(HIM + 0x70, [5.0f32, 0.0, 1.0, 0.0]);
    w.run(0.4);
    assert!(of(&w, |f| f.on && f.ruts && !f.waits && f.cam == [5.0, 0.0] && f.known.is_none()) && !w.tracks.ready(false));
    assert!(held(&w.tracks.shared.as_ref().unwrap().lines).ruts.around([0.0; 2], 20.0).len() > 2);
    (w.cam, w.loads) = ([5.0, 0.0, 3.0], false);
    let (_, took) = w.snow_comes(40.0);
    assert!(took < 40.0 + 135.0, "{took}");
    // Snow that is not to lie any more while the game still loads leaves nothing running.
    (w.lies, w.loads) = (false, false);
    w.run(0.1);
    w.loads = true;
    w.run(0.3);
    assert!(of(&w, |f| f.on));
    w.loads = false;
    w.run(0.1);
    assert!(!of(&w, |f| f.on));
}

/// While the game loads, its roads come after what has none was laid out already. The first picture waits for the streets near by then, too, so these do not
/// give way to the game's own threads, nor do those he comes to later on, as all does that is far off.
#[test]
fn what_is_near_gives_way_to_nothing() {
    let mut w = World::new(&[]);
    network(BASE, &[], 0.0);
    paths::made::meshes(BASE, &[]);
    (w.cam, w.lies, w.loads, w.to.ruts) = ([5.0, 0.0, 3.0], false, true, Some((20_000 * 24 * 3600 + 12 * 3600, 0.0, true)));
    w.streets = Some(ruts::Laid::default());
    let gave_way = |w: &World, near: f32| w.streets.as_ref().unwrap().gave_way([w.cam[0], w.cam[1]], near);
    let there = |w: &World| held(&w.tracks.shared.as_ref().unwrap().lines).ruts.around([w.cam[0] - 10.0, -10.0], 20.0).len();
    w.run(1.0);
    assert_eq!((gave_way(&w, 100.0), there(&w)), ([false; 2], 0));
    network(BASE, &[Street { from: [-1400.0, 0.0], to: [400.0, 0.0], lanes: [1, 1], width: 5.4, single: false, traffic: 10 }], 0.0);
    w.run(1.0);
    assert!(there(&w) > 2 && gave_way(&w, 100.0) == [false; 2] && gave_way(&w, 300.0)[0], "{:?}", [60.0, 100.0, 300.0].map(|near| gave_way(&w, near)));
    // Later on he comes to where nothing was laid out yet.
    (w.lies, w.loads) = (true, false);
    w.run(3.0);
    while w.cam[0] > -900.0 {
        w.cam[0] -= 15.0;
        w.run(0.5);
    }
    assert!(there(&w) > 2 && gave_way(&w, 300.0)[0]);
    // At once somewhere else, as after a trip.
    w.cam[0] = 250.0;
    w.run(3.0);
    assert!(there(&w) > 2 && gave_way(&w, 100.0) == [false; 2] && gave_way(&w, 300.0)[0], "{:?}", [60.0, 100.0, 300.0].map(|near| gave_way(&w, near)));
}

/// How long a look at all of it takes while he drives through a town in the morning, without worn streets, with them, and with a petrol station in every
/// fourth of its blocks and awnings along the houses of all.
#[test]
#[ignore = "takes a while"]
fn time_of_worn_streets() {
    let town: Vec<Street> = (0..24).flat_map(|i| {
        let at = i as f32 * 40.0 - 460.0;
        let (lanes, traffic) = if i % 4 == 0 { ([2, 2], 10) } else { ([1, 1], 4) };
        [([-480.0, at], [480.0, at]), ([at, -480.0], [at, 480.0])].map(|(from, to)| Street { from, to, lanes, width: 3.6, single: false, traffic })
    }).collect();
    let beside = (5..19).flat_map(|i| [-7.6, 7.6].map(|by| i as f32 * 40.0 - 460.0 + by));
    let walks: Vec<_> = beside.flat_map(|at| [paths::made::along([-260.0, at], [260.0, at], 2.8, 0.0, 5), paths::made::along([at, -260.0], [at, 260.0], 2.8, 0.0, 5)]).flatten().collect();
    let blocks = (5..18).flat_map(|i| (5..18).map(move |k| [i, k])).filter(|[i, k]| i % 8 != 4 && k % 8 != 4);
    let yards = blocks.flat_map(|[i, k]| {
        let at = [i, k].map(|v| v as f32 * 40.0 - 440.0);
        let awning = |p: [f32; 2]| Some((p[1] - at[1] + 9.0).abs() < 1.0);
        // (All of a polygon is in one cell of the mesh.)
        let all = if (i + k) % 4 == 0 { ruts::made::station(at, 0.0) } else { ruts::made::squares([at.map(|v| v - 10.0), at.map(|v| v + 10.0)], 1.0, 0.0, awning) };
        all.into_iter().filter(|(_, c)| c.iter().all(|p| paths::cell_of([p[0], p[1]]) == paths::cell_of([c[0][0], c[0][1]])))
    });
    let roofed: Vec<_> = walks.iter().cloned().chain(yards).collect();
    for (worn, below) in [(false, false), (true, false), (true, true)] {
        let mut w = World::new(&PARKED);
        w.streets = Some(ruts::Laid::default());
        network(BASE, &town, 0.0);
        paths::made::meshes(BASE, if below { &roofed } else { &walks });
        w.to.roofs = below;
        w.cam = [-120.0, -21.0, 3.0];
        w.to.ruts = worn.then_some((20_000 * 24 * 3600 + 5 * 3600, 0.0, true));
        w.run(2.0);
        let mut took = Vec::new();
        while w.cam[0] < 120.0 {
            let ms = w.ms;
            w.tick();
            took.push(w.took);
            let passed = (w.ms - ms) as f32 / 1000.0;
            w.cam[0] += passed * 30.0;
            // The game's clock goes thirty times as fast.
            w.to.ruts.iter_mut().for_each(|r| r.0 = 20_000 * 24 * 3600 + 5 * 3600 + (w.ms * 0.03) as i64);
        }
        took.sort_by(f32::total_cmp);
        println!("worn {worn}, roofs {below}: {} looks, {:.2} ms in the mean, half {:.2}, one in 100 {:.2}, at most {:.2} ms", took.len(), took.iter().sum::<f32>() / took.len() as f32, took[took.len() / 2], took[took.len() * 99 / 100], took[took.len() - 1]);
    }
}

/// A car that is parked, waits or drives.
fn some(at: [f32; 2], speed: f32, driven: bool) -> Car {
    Car { at, speed, driven, pulls: None, kept: 5, given: 7, two: None, groundless: None }
}

/// As the snow comes, after a load or later on, all of it is seen from one look on: what is parked near and far has all its snow in that
/// one and in all after it, and what waits on its lane, has somebody in it, drives by or is his has none in any.
#[test]
fn what_is_parked_is_white_from_the_same_look_on_as_the_ground() {
    /// So long after the game had its cover (ms), beside what the large picture takes: all vehicles are looked at each time for a tenth of a
    /// second, as one that goes shows that by then.
    const TAKES: f64 = 135.0;
    for loads in [true, false] {
        for picture in [0.0, 280.0] {
            let mut w = World::new(&PARKED);
            w.street();
            // On its lane, with somebody in it, on its way with a driver and, farther off, with none who is known, and his.
            w.cars.extend([some([20.0, -2.6], 0.0, false), some([-30.0, 2.0], 0.0, true), some([-45.0, -2.7], 8.0, true), some([-70.0, 12.0], 8.0, false), some([6.0, 9.0], 0.0, false)]);
            (w.his, w.cam) = (Some((9, false)), [0.0, 0.0, 3.0]);
            w.lies = false;
            w.run(3.0);
            if loads {
                super::stands_anew(false);
            }
            let (looks, took) = w.snow_comes(picture);
            assert!(looks >= 7 && took < picture + TAKES, "{picture}: {looks} looks, {took} ms");
            for i in 0..400 {
                let is: Vec<f32> = (1..10).map(|n| w.on(n)).collect();
                assert!(is[..4].iter().all(|v| *v > 0.95), "{loads} {picture} {i}: parked {is:?}");
                assert!(is[4..].iter().all(|v| *v < 0.05), "{loads} {picture} {i}: came {is:?}");
                if i == 0 {
                    (1..5).for_each(|n| assert_eq!(w.both(n), [true; 2], "{loads} {picture} {n}"));
                }
                w.tick();
            }
        }
    }
}

/// His own has a number as it stands with all its snow, too, and the same snow as he sets off. Others that stand have none.
#[test]
fn his_own_has_a_number_as_it_stands() {
    let mut w = World::new(&[[-560.0, 0.0], [6.0, 3.0], [14.0, 3.0]]);
    (w.his, w.cam) = (Some((1, false)), [0.0, 0.0, 3.0]);
    super::stands_anew(true);
    w.run(5.0);
    assert!(w.both(1) == [true; 2] && w.both(2) == [true; 2]);
    assert!(w.number(w.cars[1].at).is_some() && w.number(w.cars[2].at).is_none());
    (w.his, w.cars[1].speed) = (Some((1, true)), 0.5);
    for _ in 0..100 {
        w.tick();
        assert!(w.number(w.cars[1].at).is_some() && w.on(1) > 0.95);
    }
}

/// It does not wait for ever: without a large picture it is shown so long after the game had its cover. And not longer than
/// till a roof is known above what stands close by.
#[test]
fn the_ground_does_not_wait_for_ever() {
    let mut w = World::new(&PARKED);
    w.cam = [0.0, 0.0, 3.0];
    let (_, took) = w.snow_comes(1.0e9);
    assert!((WAITS as f64..WAITS as f64 + 40.0).contains(&took), "{took}");
    let mut w = World::new(&PARKED);
    w.game.roofs = vec![[[20.0, 0.0], [34.0, 10.0]]];
    w.game.takes = 6;
    w.cam = [0.0, 0.0, 3.0];
    w.tracks.stop(BASE, w.now());
    let (looks, took) = w.snow_comes(0.0);
    assert!(looks > 6 && took < 500.0, "{looks} {took}");
    assert!((1..5).all(|n| (w.on(n) > 0.9) == (n != 3)));
    // The ground below it is drawn anew with the next picture for what is no nearer.
    w.run(0.15);
    (1..5).for_each(|n| assert_eq!(w.both(n), [n != 3; 2], "{n}"));
}

/// A car the game puts there while he looks, near or farther off: parked, it has all its snow in each picture from then on, and the hollow
/// below it as soon as it is found. One that waits on its lane has none as soon as that, and gets none as he comes up to it.
#[test]
fn a_car_that_appears_is_as_it_stays() {
    /// They are looked for this often (ms), and looked at then; the next picture has it.
    const FOUND: f32 = 0.135;
    for x in [12.0f32, 30.0, 47.0] {
        let mut w = World::new(&PARKED[..1]);
        w.street();
        w.cam = [0.0, -9.0, 3.0];
        w.run(20.0);
        w.cars.extend([some([x, -5.0], 0.0, false), some([x, 2.9], 0.0, false), some([x + 9.0, -2.5], 0.0, false)]);
        w.tick();
        assert!(w.on(1) > 0.95 && w.on(2) > 0.95);
        w.run(FOUND);
        for i in 0..600 {
            assert!(w.both(1) == [true; 2] && w.both(2) == [true; 2] && w.both(3) == [false; 2] && w.on(3) < 0.05, "{x} {i}: {:?} {:?} {:?}", w.both(1), w.both(2), w.both(3));
            w.cam[0] += if w.cam[0] < x { 0.2 } else { 0.0 };
            w.tick();
        }
    }
    // Far off it is known by the large picture only.
    let mut w = World::new(&PARKED[..1]);
    w.street();
    w.cam = [0.0, -9.0, 3.0];
    w.run(20.0);
    w.cars.extend([some([170.0, -5.0], 0.0, false), some([160.0, -2.5], 0.0, false)]);
    w.run(FOUND);
    let snow = |w: &World, n: usize| w.tracks.coats.snow_on(SETS + n * 0x1000);
    assert_eq!([snow(&w, 1), snow(&w, 2)], [Some(1.0), Some(0.0)]);
    let far = held(&w.tracks.shared.as_ref().unwrap().cars)[0].iter().filter(|c| c.off([160.0, -2.5]) < 1.0).count();
    assert_eq!(far, 1);
}

/// He drives down a street, and the game puts cars there and takes them away all the time, near and far, each in the place of another one in
/// its lists: in no picture is one that is parked without its snow, and none that waits or drives has any once it is found.
#[test]
fn no_car_changes_as_he_drives_by() {
    const FOUND: f64 = 135.0;
    let mut w = World::new(&PARKED[..1]);
    w.street();
    (w.cam, w.to.around) = ([-600.0, -2.0, 3.0], Some([[3, 4], [1, 2]]));
    w.run(1.0);
    let mut seed = 7u32;
    let mut any = |n: u32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) % n
    };
    // What each is, 0: parked, and since when it is there (ms).
    let mut is: Vec<(u32, f64)> = vec![(0, 0.0)];
    let mut seen = [0; 4];
    while w.cam[0] < 200.0 {
        let gone = |c: &Car| !(-60.0..170.0).contains(&(c.at[0] - w.cam[0]));
        let n = (1..w.cars.len()).find(|&n| gone(&w.cars[n])).unwrap_or(w.cars.len());
        if n < 30 && any(4) == 0 {
            // At the kerb, in a yard, on its lane, or on its way there: far off nobody is known to be in it.
            let (kind, ahead) = ([0, 0, 0, 1, 2][any(5) as usize], 12.0 + any(140) as f32);
            let y = [[-5.3, 5.2, -14.0, 11.0][any(4) as usize], -2.9 + any(5) as f32 * 0.1, -2.7][kind as usize];
            let at = [w.cam[0] + ahead, y];
            if w.cars.iter().enumerate().all(|(k, c)| k == n || (c.at[0] - at[0]).abs() > 7.0 || (c.at[1] - at[1]).abs() > 2.2) {
                let given = w.cars.get(n).map_or(7, |c| c.given + 1);
                let car = Car { given, ..some(at, if kind == 2 { 6.0 } else { 0.0 }, kind == 2 && ahead < 60.0) };
                if n < w.cars.len() {
                    (w.cars[n], is[n]) = (car, (kind, w.ms));
                } else {
                    (w.cars.push(car), is.push((kind, w.ms)));
                }
            }
        }
        // One that is driven has its driver as he comes near.
        (1..w.cars.len()).for_each(|n| w.cars[n].driven |= is[n].0 == 2 && w.cars[n].at[0] - w.cam[0] < 60.0);
        w.cam[0] += 14.0 * (w.tracks.rest() as f32 + 0.6) / 1000.0;
        w.tick();
        for n in 1..w.cars.len() {
            let ([x, y], (kind, since)) = (w.cars[n].at, is[n]);
            // As far as the small picture is used.
            if (x - w.cam[0]).hypot(y - w.cam[1]) > NEAR_END || kind != 0 && w.ms - since < FOUND {
                continue;
            }
            let on = w.on(n);
            assert!(if kind == 0 { on > 0.95 } else { on < 0.05 }, "{n} of kind {kind} at {x} {y}, there for {} ms, from {}: {on}", w.ms - since, w.cam[0]);
            seen[kind as usize] += 1;
        }
    }
    assert!(seen[0] > 10_000 && seen[1] > 2000 && seen[2] > 1000, "{seen:?}");
}

/// One taken for parked from afar, as it waits beside the road with a driver the game has only later: its snow goes bit by bit in front of
/// him, and not from one picture to the next.
#[test]
fn a_driver_who_is_known_late_loses_it_bit_by_bit() {
    let mut w = World::new(&PARKED[..1]);
    w.street();
    w.cam = [-150.0, -9.0, 3.0];
    w.cars.push(some([12.0, -6.0], 0.0, false));
    for _ in 0..61 {
        w.run(0.1);
        w.cam[0] += 2.0;
    }
    assert!(w.on(1) > 0.95);
    w.cars[1].driven = true;
    let (mut was, mut most, mut took) = (1.0f32, 0.0f32, 0);
    while was > 0.02 && took < 1000 {
        w.tick();
        (most, was, took) = (most.max(was - w.on(1)), w.on(1), took + 1);
    }
    assert!(most < 0.12 && (120..400).contains(&took), "{most} in {took} looks");
    w.run(2.0);
    assert_eq!(w.both(1), [false; 2]);
}

/// Where he parked once and drove off, another's car is as all others are.
#[test]
fn where_his_stood_once_a_parked_car_has_both() {
    let mut w = World::new(&[[-560.0, 0.0], [12.0, 6.0], [-900.0, 0.0]]);
    (w.his, w.cars[1].at) = (Some((1, true)), [-388.0, 6.0]);
    w.cam = [-400.0, 0.0, 3.0];
    w.cars[1].speed = 20.0;
    for _ in 0..200 {
        w.cam[0] += 2.0;
        w.run(0.1);
    }
    let there = w.cars[1].at;
    w.cars[1].speed = 0.0;
    w.run(3.0);
    w.his = Some((1, false));
    w.run(3.0);
    w.his = Some((1, true));
    w.cars[1].speed = 20.0;
    for _ in 0..200 {
        w.cam[0] += 2.0;
        w.run(0.1);
    }
    w.cars[2].at = there;
    w.comes([there[0] - 12.0, 0.0]);
    assert_eq!(w.both(2), [true; 2]);
}

/// What is pulled has as little as what pulls it, though nobody sits in it.
#[test]
fn a_trailer_at_a_red_light_has_neither() {
    let mut w = World::new(&[[-560.0, 0.0], [12.0, 6.0], [4.0, 6.0]]);
    (w.cars[1].driven, w.cars[1].pulls) = (true, Some(2));
    w.comes([0.0, 0.0]);
    [1, 2].into_iter().for_each(|n| assert_eq!(w.both(n), [false; 2], "{n}"));
}

/// One that came over the snow has the night's as soon as he wakes, also if the game puts it in its place anew just before or
/// after the sleep is known, and if the camera is elsewhere at first.
#[test]
fn after_a_sleep_what_had_come_has_its_snow_at_once() {
    for (moved, before, aside) in [(0.0, 0.0, false), (3.0, 0.0, false), (3.0, 0.03, false), (3.0, 0.06, true), (-9.0, 0.1, false), (0.6, 0.05, false), (3.0, -0.1, false), (0.6, -0.3, true)] {
        let what = format!("{moved} m, {before} s before, {aside}");
        let mut w = World::new(&[[-560.0, 0.0], [12.0, 6.0]]);
        w.cars[1].kept = 7;
        // The camera is put there: a script's car came over the snow.
        w.cam = [0.0, 0.0, 3.0];
        w.run(23.0);
        assert_eq!(w.both(1), [false; 2], "{what}");
        w.cam[0] = if aside { -45.0 } else { 0.0 };
        if before >= 0.0 {
            w.cars[1].at[0] += moved;
            w.run(before);
        }
        super::stands_anew(true);
        if before < 0.0 {
            w.run(-before);
            w.cars[1].at[0] += moved;
        }
        w.run(0.6);
        assert!(w.on(1) > 0.9, "{what}: {}", w.on(1));
        w.run(4.0);
        w.cam[0] = 0.0;
        w.run(1.5);
        assert_eq!(w.both(1), [true; 2], "{what}");
    }
}

/// Below a canopy no snow lands: what stands there has none and no bare ground below it, from the first look at it on as far
/// as that can be, and nothing is left there as it goes. Beside it, or with only a lamp above, all is as elsewhere.
#[test]
fn below_a_roof_a_parked_car_has_neither() {
    let mut w = World::new(&PARKED);
    w.game.roofs = vec![[[20.0, 0.0], [34.0, 10.0]], [[-17.5, -10.0], [-16.5, 0.0]]];
    w.game.takes = 2;
    w.cam = [-70.0, 0.0, 3.0];
    let mut had = 0.0f32;
    for _ in 0..60 {
        w.run(0.1);
        w.cam[0] += 1.2;
        had = had.max(if (w.cam[0] - 28.0).abs() < 45.0 { w.on(3) } else { 0.0 });
    }
    w.run(2.0);
    (1..5).for_each(|n| assert_eq!(w.both(n), [n != 3; 2], "{n}"));
    assert!(had < 0.1, "{had}");
    // After a night, too, and if it is his.
    super::stands_anew(true);
    w.his = Some((3, false));
    w.run(20.0);
    (1..5).for_each(|n| assert_eq!(w.both(n), [n != 3; 2], "{n}"));
    let was = w.cars[3].at;
    w.cars[3].speed = 6.0;
    w.run(2.0);
    assert!(w.ground(was) > 0.9, "{}", w.ground(was));
}

/// He drives up to one that stands with all its snow, right against it, waits, and drives off: in no picture is any of its
/// snow gone. Nor does one of the traffic that has nothing on it get any.
#[test]
fn who_drives_up_to_a_car_takes_no_snow_off_it() {
    for driven in [false, true] {
        let mut w = World::new(&[[-560.0, 0.0], [12.0, 6.0], [-40.0, 6.3]]);
        w.cars[1].driven = driven;
        w.his = Some((2, true));
        w.comes([0.0, 0.0]);
        w.cars[2].at = [-10.0, 6.3];
        // Up to there, or for a second.
        let goes = |w: &mut World, speed: f32, to: f32| {
            w.cars[2].speed = speed;
            for i in 0.. {
                if if speed == 0.0 { i == 20 } else { (w.cars[2].at[0] - to) * speed >= 0.0 } {
                    break;
                }
                w.run(0.05);
                let [x, y] = w.cars[1].at;
                for (along, aside) in [-1.7f32, -1.2, -0.6, 0.0, 1.5].into_iter().flat_map(|a| [(a, -0.4f32), (a, 0.4)]) {
                    let is = w.on_at([x + along, y + aside]);
                    assert!(if driven { is < 0.05 } else { is > 0.95 }, "{driven}, {speed} m/s, {i}: {is} at {along} {aside}");
                }
            }
        };
        // The boxes are 4.6 m long: at the end they are half a metre into each other.
        goes(&mut w, 8.0, 6.5);
        goes(&mut w, 5.0, 7.7);
        goes(&mut w, 0.0, 0.0);
        goes(&mut w, -4.0, 0.0);
        assert!(w.on(2) < 0.05);
    }
}

/// What has two wheels one behind the other leaves a narrow groove, others' and the player's own, wherever on the map and
/// however high that is. One with broad tyres leaves the track of a car's.
#[test]
fn a_bicycle_leaves_a_groove() {
    for (wide, his) in [(0.045, false), (0.045, true), (0.16, true), (0.36, true)] {
        let ([x, y], high) = ([-6841.2, 3741.9], 3.9);
        let mut w = World::new(&PARKED);
        (w.cam, w.ground) = ([x, y + 3.0, high + 3.0], high);
        (w.to.never_bare, w.cars[1]) = (true, Car { kept: if his { 7 } else { 5 }, two: Some(wide), ..some([x - 8.0, y], 5.0, !his) });
        w.his = his.then_some((1, true));
        w.run(3.0);
        assert_eq!(held(&TILE).grooves, wide < 0.3, "{wide} {his}");
        let s = w.tracks.sheet.as_ref().unwrap();
        for off in (-60..=40).map(|i| i as f32 * 0.1) {
            let [px, py] = w.point([x + off, y]);
            let about = |of: &dyn Fn(usize) -> bool| (py - 1..=py + 1).any(|py| of(py * NEAR_SIDE + px));
            let (groove, pressed) = (about(&|i| s.groove.get(i).is_some_and(|g| *g != NO_GROOVE)), about(&|i| s.press[i] < 60));
            assert_eq!((groove, pressed), (wide < 0.3, wide > 0.3), "{wide} {his} {off}");
        }
    }
}

/// A car that goes east at 10 m/s, on its lane if there is a street, and came 40 m in 4 s to -5 m; the camera is so far east of the middle:
/// the made-up world with it, and which one it is. That has run for longer than any track stays.
fn one_that_drives(cam: f32, street: bool) -> (World, usize) {
    let mut w = World::new(&PARKED);
    if street {
        w.street();
    }
    (w.snow, w.to.never_bare, w.cam) = (w.snow + 2.0e6, true, [cam, -8.0, 3.0]);
    w.run(1.0);
    w.cars.push(some([-45.0, -2.7], 10.0, true));
    w.run(4.0);
    let n = w.cars.len() - 1;
    (w, n)
}

/// Nothing of a track is to be seen that is no deeper than this ([`SEEN`]).
const UNSEEN: u8 = 86;

/// How deep its wheels on both sides left the snow, on each 0.5 m from the first place to the second, once the camera is there.
fn its_track(w: &mut World, [from, to]: [f32; 2]) -> [Vec<u8>; 2] {
    w.cam[0] = (from + to) * 0.5;
    w.run(1.0);
    let s = w.tracks.sheet.as_ref().unwrap();
    [-1.9, -3.5].map(|y| {
        let deep = |x: f32| {
            let [x, y] = w.point([x, y]);
            (y - 1..=y + 1).map(|y| 255 - s.press[y * NEAR_SIDE + x]).max().unwrap()
        };
        (0..((to - from) * 2.0) as usize).map(|i| deep(from + i as f32 * 0.5)).collect()
    })
}

/// Near the camera and far off the game may say of none of a car's wheels for some seconds what is under them, while it drives on: it
/// leaves its track there all the same. One in the air and one on no road leave none.
#[test]
fn a_car_leaves_its_track_where_nothing_is_said_of_the_ground() {
    for (cam, high, road) in [(-70.0, 0.0, true), (0.0, 0.0, true), (-70.0, 3.0, true), (0.0, 3.0, true), (0.0, 0.0, false)] {
        let (mut w, n) = one_that_drives(cam, road);
        w.cars[n].groundless = Some(high);
        w.run(3.0);
        w.cars[n].groundless = None;
        w.run(3.0);
        let goes_on = high == 0.0 && road;
        let why = w.tracks.loose.all();
        assert_eq!(why.iter().filter(|l| l.contains("begins") && l.contains("no ground, or it was too far off, for 3.")).count(), usize::from(!goes_on), "{cam} {high} {road}: {why:?}");
        assert_eq!(w.tracks.made_up.by_body > 25.0, goes_on);
        for deep in its_track(&mut w, [-15.0, 45.0]) {
            // It lost the ground at -5 m and had it again at 25 m.
            assert!(deep[26..76].iter().all(|d| if goes_on { *d > 185 } else { *d == 0 }), "{cam} {high} {road}: {deep:?}");
        }
    }
}

/// Where the game puts a car on the road as it drives, or takes one away, nobody finds the place: the track comes and goes over so
/// many metres that nowhere it begins or ends all at once. The log is told why, once the camera is there.
#[test]
fn a_car_put_on_the_road_or_taken_off_it_leaves_no_end_to_be_seen() {
    for (cam, goes) in [(-70.0, 24.0f32), (-15.0, 20.0)] {
        // From 97 m or 42 m off on, from a place out of reach.
        let (mut w, n) = one_that_drives(cam, true);
        w.cars[n].at[0] = -380.0;
        w.run(1.0);
        w.cars[n].at[0] = 25.0;
        w.run(3.5);
        let why = w.tracks.loose.all();
        assert!(why.iter().any(|l| l.contains("begins")), "{why:?}");
        for deep in its_track(&mut w, [15.0, 58.0]) {
            // Its last wheels were 1.35 m behind its middle.
            let first = deep.iter().position(|d| *d > 0).unwrap() as f32 * 0.5 + 15.0;
            assert!((23.0..25.5).contains(&first), "{cam}: {first} {deep:?}");
            let at = |m: f32| deep[((first - 15.0 + m) * 2.0) as usize];
            assert!(at(3.0) < 130 && at(goes * 0.5) < 175 && at(goes + 3.0) > 190, "{cam}: {deep:?}");
            assert!(deep.windows(2).all(|d| d[0].max(UNSEEN).abs_diff(d[1].max(UNSEEN)) < 12), "{cam}: {deep:?}");
        }
    }
    for cam in [-70.0, -30.0] {
        let (mut w, n) = one_that_drives(cam, true);
        w.cars.pop();
        super::super::there(NUMBERS + (n * PARTS_EACH + WHEEL_SLOT) * 2, 0xFFFFu16);
        w.run(1.0);
        let over = if cam == -70.0 { 24.0 } else { 13.0f32 };
        assert!(w.tracks.loose.all().iter().any(|l| l.contains("ends") && l.ends_with("its vehicle is gone")), "{:?}", w.tracks.loose.all());
        for deep in its_track(&mut w, [-40.0, 10.0]) {
            let last = deep.iter().rposition(|d| *d > 0).unwrap();
            assert!((70..75).contains(&last), "{cam}: {last} {deep:?}");
            let at = |m: f32| deep[last - (m * 2.0) as usize];
            assert!(at(2.0) < 130 && at(over * 0.4) < 190, "{cam}: {deep:?}");
            assert!(deep.windows(2).all(|d| d[0].max(UNSEEN).abs_diff(d[1].max(UNSEEN)) < 12), "{cam}: {deep:?}");
        }
        assert!(!w.tracks.loose.all().iter().any(|l| l.contains("ends")), "the log was told");
    }
}

/// The track of a car of others is beside its wheels far from the camera. One that waits stays where it is in the snow all the same as the camera comes near: it rolls
/// nowhere and faces the same way. As it came to a stop bit by bit it stands on its own track.
#[test]
fn one_that_waits_goes_nowhere_as_the_camera_comes_near() {
    STRAY.set(true);
    for n in 0..6 {
        let mut w = World::new(&[[-560.0, 0.0], [20.0, 0.0]]);
        w.tracks.ways = n;
        (w.cam, w.cars[1].driven) = ([0.0, 3.0, 3.0], true);
        w.run(1.0);
        let its = |w: &World| {
            let x = w.cars[1].at[0];
            let had = w.tracks.had.values().find(|h| h.wheels.first().is_some_and(|c| (c.1.at[0] - x).abs() < 9.0)).unwrap();
            let mut at: Vec<[f32; 2]> = had.wheels.iter().map(|(k, _)| w.tracks.wheels[k].at).map(|p| [p[0] - x, p[1]]).collect();
            at.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
            (had.way.unwrap().ahead, at, held(&w.tracks.shared.as_ref().unwrap().lines).around([x - 8.0, -8.0], 16.0).lines.len())
        };
        let mut most = 0.0f32;
        for speed in [vec![12.0; 40], (0..48).map(|i| 12.0 - i as f32 * 0.25).collect(), vec![0.0; 20]].concat() {
            w.cars[1].speed = speed;
            w.run(0.1);
            most = most.max((its(&w).1[1][1] - 0.8).abs());
        }
        // Its wheels are not read again and again while the game does not move it on.
        assert!(w.tracks.had.values().any(|h| h.strays > 0.0 && h.times > 0), "{n}");
        let (ahead, at, lines) = its(&w);
        assert!(most > 0.05 && ahead[0] > 0.99 && at.iter().zip([-0.8, 0.8, -0.8, 0.8]).all(|(p, y)| (p[1] - y).abs() < 0.08), "{n}: {most} {ahead:?} {at:?}");
        while w.cam[0] < w.cars[1].at[0] - 6.0 {
            w.cam[0] += 1.0;
            w.run(0.1);
        }
        let now = its(&w);
        assert!(now.0[0] > 0.99 && (&now.1, now.2) == (&at, lines), "{n}: {ahead:?} {at:?} {lines}, then {now:?}");
    }
    STRAY.set(false);
}

/// However fast the camera goes and wherever to, the small picture has all that is in its reach, also if the next one is late, and what is written at its edges, words,
/// records, tiles and water, lies farther off.
#[test]
fn what_is_written_at_the_edges_is_out_of_reach() {
    const ROW: usize = NEAR_SIDE / 4;
    const BLOCK: f32 = STEP * 4.0;
    // From the picture's south-west corner (m): west and east, south and north.
    let words = [[0.0, NEAR_SPAN], [0.0, soles::ROWS as f32 * STEP]];
    let water = [[0.0, NEAR_SPAN], [water::ROWS.end, water::ROWS.start].map(|v| NEAR_SPAN - v as f32 * STEP)];
    let written: Vec<[[f32; 2]; 2]> = (0..ROW * ROW).filter(|i| coats::is_said(*i, ROW)).map(|i| [i % ROW, ROW - 1 - i / ROW].map(|v| [v as f32 * BLOCK, (v + 1) as f32 * BLOCK])).chain([words, water]).collect();
    let mut w = World::new(&PARKED[..1]);
    w.cam = [0.0, 0.0, 3.0];
    for fast in [4.0f32, 15.0, 27.0, 40.0, 60.0] {
        let mut late = f32::MAX;
        for way in 0..8 {
            let (sin, cos) = (way as f32 / 8.0 * std::f32::consts::TAU).sin_cos();
            let begun = w.ms;
            while w.ms < begun + 3000.0 {
                let ms = w.ms;
                w.tick();
                // (He turns round at once between two of these: by then it is known how he goes.)
                if w.ms > begun + 1300.0 {
                    let from = held(&TILE).from;
                    let [x, y] = [0, 1].map(|i| w.cam[i] - from[i]);
                    let off = |v: f32, [lo, hi]: [f32; 2]| (lo - v).max(v - hi).max(0.0);
                    let nearest = written.iter().map(|[across, up]| off(x, *across).hypot(off(y, *up))).fold(f32::MAX, f32::min);
                    let sides = [(NEAR_SPAN - x, cos), (x, -cos), (NEAR_SPAN - y, sin), (y, -sin)];
                    assert!(sides.iter().all(|(v, _)| *v >= NEAR_END) && nearest >= NEAR_END, "{fast} m/s, {way}: {x} {y}, {nearest} m from what is written");
                    late = sides.iter().filter(|(_, by)| *by > 0.01).map(|(v, by)| (v - NEAR_END) / (by * fast)).fold(late, f32::min);
                }
                let passed = (w.ms - ms) as f32 / 1000.0;
                (w.cam[0], w.cam[1]) = (w.cam[0] + cos * fast * passed, w.cam[1] + sin * fast * passed);
            }
        }
        assert!(late > 0.1, "{fast} m/s: {late} s");
    }
}

/// A crossing in a town, with all that marks the snow there, with every option for it at its least and its most, each by itself and all together, and at random: each picture is made, small and
/// large, and nothing that is told of a vehicle is no number.
#[test]
fn with_every_choice_the_pictures_are_made() {
    use crate::settings as s;
    let _one = (crate::snow::native::skids::tests::alone(), s::tests::ONE.lock().unwrap_or_else(|e| e.into_inner()));
    const ALL: [usize; 23] = [
        s::TRACKS, s::TRACKS_STAY, s::TRACKS_SNOWING, s::YOUR_TRACKS_STAY, s::YOUR_TRACKS_SNOWING, s::BARE_STAYS, s::BUBBLE, s::BUBBLE_RADIUS, s::BUBBLE_STAY, s::BUBBLE_RADIUS_SNOWING, s::BUBBLE_STAY_SNOWING,
        s::TRACKS_CARS, s::FOOTPRINTS, s::HAND_PRINTS, s::MARKS, s::HELI_HIGH, s::SNOW_CARS, s::DRY_SEA, s::NEVER_BARE, s::RUTS, s::DRY_ROOFS, s::SNOW_STRENGTH, s::SNOW_CITY,
    ];
    s::reset();
    let mut w = World::new(&[[-560.0, 0.0], [-20.0, -1.9], [12.0, 1.9], [30.0, 6.0], [44.0, 20.0], [58.0, 60.0]]);
    w.streets = Some(ruts::Laid::default());
    let street = |from: [f32; 2], to: [f32; 2], traffic: u8| Street { from, to, lanes: [1, 1], width: 3.8, single: false, traffic };
    network(BASE, &[street([-500.0, 0.0], [500.0, 0.0], 9), street([40.0, -400.0], [40.0, 400.0], 3)], 0.0);
    paths::made::meshes(BASE, &[ruts::made::station([60.0, 60.0], 0.0), paths::made::along([-120.0, 9.0], [30.0, 9.0], 3.0, 0.0, 5)].concat());
    (w.cam, w.his) = ([0.0, 2.0, 3.0], Some((1, true)));
    // What blows up, and nothing.
    let blast = 0x6100_0000usize;
    there(blast, [0u32; 2]);
    [0x10EC, 0x10F4].into_iter().for_each(|at| there(blast + at, 1.0f32));
    there(blast + 0x111C, 0i32);
    there(BASE + 0x99A_B9A0 + 8, 0u16);
    there(BASE + 0x99A_BA00 + 0x20, [7.0f32; 2]);
    let most = |i: usize| s::CHOICES[i].choices.len() as u8 - 1;
    let mut large = Large::default();
    let (mut made, mut far) = (0, 0);
    for n in 0..2 + ALL.len() * 2 + 30 {
        let r = |k: usize| (chance(n as u32, k as u32, 5) + 1.0) * 0.5;
        for (k, &i) in ALL.iter().enumerate() {
            let one = (n.wrapping_sub(2) / 2 == k).then(|| if n % 2 == 0 { 0 } else { most(i) });
            let to = match n {
                0 => 0,
                1 => most(i),
                _ if n < 2 + ALL.len() * 2 => one.unwrap_or(s::CHOICES[i].default),
                // (The largest picture takes long.)
                _ => ((r(k) * f32::from(most(i) + 1)) as u8).min(if i == s::TRACKS { 3 } else { most(i) }),
            };
            s::choose(i, to);
        }
        let on = |i: usize| s::value(i) != 0;
        w.to = Choices {
            shown: true, length: s::value(s::TRACKS), stay: s::value(s::TRACKS_STAY), stay_snowing: s::value(s::TRACKS_SNOWING), yours: s::value(s::YOUR_TRACKS_STAY), yours_snowing: s::value(s::YOUR_TRACKS_SNOWING),
            bare: s::value(s::BARE_STAYS), around: on(s::BUBBLE).then(|| [[s::BUBBLE_RADIUS, s::BUBBLE_STAY], [s::BUBBLE_RADIUS_SNOWING, s::BUBBLE_STAY_SNOWING]].map(|c| c.map(s::value))),
            bubble: s::value(s::TRACKS_CARS), feet: on(s::FOOTPRINTS), hands: on(s::HAND_PRINTS), marks: on(s::MARKS), wind: s::HELI_HIGHS[usize::from(s::value(s::HELI_HIGH))], cars: on(s::SNOW_CARS),
            lies: r(100), fell: r(101), snowing: r(102) < 0.5, water: on(s::DRY_SEA), never_bare: on(s::NEVER_BARE),
            ruts: on(s::RUTS).then(|| (20_000 * 24 * 3600 + (r(103) * 86_400.0) as i64, (r(104) * 1.5 - 0.5).max(0.0), s::value(s::RUTS) > 1)), roofs: on(s::DRY_ROOFS),
        };
        (1..6).for_each(|k| w.cars[k].speed = if r(110 + k) < 0.4 { 0.0 } else { r(120 + k) * 40.0 - 8.0 });
        if n % 6 == 0 {
            (1..6).for_each(|k| w.cars[k].at = [r(130 + k) * 90.0 - 45.0, r(140 + k) * 30.0 - 15.0]);
        }
        let at = [w.cam[0] + r(105) * 20.0 - 10.0, w.cam[1] + r(106) * 20.0 - 10.0, 0.1];
        there(blast + 0x60, at);
        there(blast + 0x1A68, n as u32 + 1);
        there(BASE + 0x764_5500, [if n % 3 == 0 { blast } else { 0 }, 0]);
        for _ in 0..3 {
            let shared = Arc::clone(w.tracks.shared.as_ref().unwrap());
            let blown = held(&shared.lines).blow(&wind::Gust { mid: [at[0], at[1]], by: 1, z: 0.0, wind: r(107), passed: 0.025, now: w.now() }, STAYS_LONGEST);
            if let Some(sheet) = &mut w.tracks.sheet {
                blown.iter().for_each(|b| _ = sheet.sweep(b, true));
            }
            (w.cam[0], w.cam[1]) = (w.cam[0] + r(108) * 8.0 - 4.0, w.cam[1] + r(109) * 8.0 - 4.0);
            w.run(0.12);
            let told = format!("{:?} {:?}", w.tracks.bared, w.tracks.coats.whole);
            assert!(!told.contains("NaN") && !told.contains("inf"), "{n}: {told}");
            assert!(tile_words(held(&TILE).from, 0.01)[..4].iter().all(|v| f32::from_bits(*v).is_finite()));
        }
        if w.to.length > 0 {
            let len = MADE.with_borrow(|m| m.as_ref().unwrap().len());
            assert!(w.tracks.sheet.is_some() && len == NEAR_SIDE * NEAR_SIDE, "{n}: {len}");
            made += 1;
        }
        if w.to.length > 0 && (n < 4 || n % 5 == 0) {
            LARGE.set(Some(Vec::new()));
            large.last = None;
            large.round(w.tracks.shared.as_ref().unwrap());
            held(&w.tracks.shared.as_ref().unwrap().far).old = Old::default(); // no frames are counted here
            let side = LENGTHS[usize::from(w.to.length) - 1].0;
            far += LARGE.with_borrow(|m| usize::from(m.as_ref().unwrap().len() == side * side / 16));
            LARGE.set(None);
        }
        (w.cam[0], w.cam[1]) = (w.cam[0].clamp(-60.0, 60.0), w.cam[1].clamp(-40.0, 40.0));
    }
    there(BASE + 0x764_5500, [0usize; 2]);
    s::reset();
    (NEVER_BARE.store(false, Ordering::Relaxed), worn::WORN_NOW.store(0, Ordering::Relaxed));
    STAY_NOW.iter().for_each(|s| s.store(STAYS[0], Ordering::Relaxed));
    assert!(made > 60 && far > 8, "{made} {far}");
}
