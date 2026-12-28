//! A small world in made-up memory, for tests: vehicles, the player and a camera, looked at by the real code tick by
//! tick as in the game, and the snow on them and on the ground as the pass finds it in the small picture.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use super::super::roof::made::{Game, forget};
use super::super::{Comes, FALLING, GROUND, REAL, WAITS, on_the_road, there};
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
}

/// In place of the game's maker of textures.
pub(super) fn made<T>(picture: &[T]) -> usize {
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
    tracks: Tracks,
    /// What the game's rays find.
    game: Game,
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
        let far = Far { on: false, offs: 0, base: BASE, length: 0, largest: 3, cam: [0.0; 2], going: [0.0; 2], known: None, now: 0, when: None, old: Old::default() };
        tracks.shared = Some(Arc::new(Shared { lines: Mutex::default(), cars: Mutex::default(), far: Mutex::new(far) }));
        // As the menu has it at first.
        let to = Choices { shown: true, length: 3, stay: 0, stay_snowing: 1, yours: 0, yours_snowing: 0, bare: 1, around: Some([[1, 4], [1, 2]]), bubble: 1, feet: false, marks: true, wind: 0.0, cars: true, lies: 1.0, fell: 0.0, snowing: false, water: false, never_bare: false };
        let cars = cars.iter().map(|at| some(*at, 0.0, false)).collect();
        let mut w = World { ms: 1.0e5, snow: 1.0e5, menu: false, begun, cam: [-500.0, 0.0, 3.0], ground: 0.0, cars, his: None, to, lies: true, tracks, game: Game::default() };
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
            there(car + 0x40, [[0.0f32, -1.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [c.at[0], c.at[1], self.ground + 0.5, 0.0]]);
            there(set + 8, car | 1);
            there(set + 0x90, [0u32, if c.two.is_some() { 2 } else { 4 }]);
            there(set + 0x98, set + 0x100);
            let places = if c.two.is_some() { [[0.55f32, 0.0f32], [-0.55, 0.0], [0.0; 2], [0.0; 2]] } else { [[1.4, 0.8], [1.4, -0.8], [-1.35, 0.8], [-1.35, -0.8]] };
            for (k, [x, y]) in places.into_iter().enumerate() {
                let wheel = car + 0x1_0000 / 2 + 0x1000 + k * 0x1800;
                there(set + 0x100 + k * 8, wheel);
                there(wheel + 0xA0, [1u32, 0, 0, 0]);
                there(wheel + 0xB0, [c.at[0] + x, c.at[1] + y, self.ground]);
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
            self.tracks.tick(BASE, self.to, self.now());
        } else {
            self.tracks.none_lies();
            self.tracks.stop(BASE, self.now());
            self.tracks.let_go(BASE, self.now());
        }
        self.tracks.old = Old::default(); // no frames are counted here
    }

    /// The snow comes, as the worker has it, once the game has its cover of the ground; the large picture is made in so long (ms) after
    /// the vehicles are known. How many looks it takes, and how long (ms), until it is shown.
    fn snow_comes(&mut self, picture: f64) -> (u32, f64) {
        self.tracks.pause();
        (self.lies, self.to.shown) = (true, false);
        let (mut is, from, mut known) = (Comes::Not, self.ms, None);
        for looks in 0.. {
            is = is.next(true, self.tracks.ready(), self.ms as u64);
            if is == Comes::Shown {
                self.to.shown = true;
                return (looks, self.ms - from);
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
        network(BASE, &[Street { from: [-700.0, 0.0], to: [400.0, 0.0], lanes: [1, 1], width: 5.4, single: false }], 0.0);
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

/// A car that is parked, waits or drives.
fn some(at: [f32; 2], speed: f32, driven: bool) -> Car {
    Car { at, speed, driven, pulls: None, kept: 5, given: 7, two: None }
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
            if (x - w.cam[0]).hypot(y - w.cam[1]) > 50.0 || kind != 0 && w.ms - since < FOUND {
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
    for _ in 0..56 {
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
        (w.to.never_bare, w.cars[1]) = (true, Car { at: [x - 8.0, y], speed: 5.0, driven: !his, pulls: None, kept: if his { 7 } else { 5 }, given: 7, two: Some(wide) });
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
