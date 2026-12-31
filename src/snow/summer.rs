//! Winter takes some drivers by surprise: a few cars still have summer tyres as it begins, fewer on its second day, and hardly any after that. On snow such a tyre
//! holds very badly, and the game's drivers do not know of the snow: so they brake too late for it now and then, or get out of a bend. Nothing here makes them
//! do that, and in the lanes that traffic wore they drive as all others.
//!
//! Which cars these are goes by the car alone. The worker looks at those about ([`Summer::look`]) and names one of them at most; the hook for the wheels asks for it
//! ([`is_one`]) and says when that one slides ([`slides`]). Once it did its driver is careful from then on, and for some minutes no other one is named. Nor is one
//! on a mission, or while the police is after the player.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use super::rd;
use super::skids::VEHICLE;

/// The cars about are looked at this often (ms).
const LOOKS: u64 = 500;
const MINUTE: u64 = 60_000;
/// One of so many cars has summer tyres, on the first day of winter, on the second, and later: with few of them and with many, as the menu says.
const ONE_IN: [[f32; 3]; 2] = [[60.0, 150.0, 400.0], [15.0, 40.0, 100.0]];
/// No other one is named for so long (ms) after one slid, on the same days.
const PAUSES: [[u64; 3]; 2] = [[5 * MINUTE, 10 * MINUTE, 20 * MINUTE], [MINUTE, 2 * MINUTE, 4 * MINUTE]];
/// One is named while it goes at such a speed (m/s), so far from the camera (m): not right in front of it. Farther off than the last it is one no longer.
const SPEEDS: [f32; 2] = [4.0, 30.0];
const NEAR: [f32; 2] = [15.0, 90.0];
const FAR: f32 = 140.0;
/// A wheel slides that goes to its side at least so fast (m/s), and by this part of how fast it goes ahead; or that goes ahead so fast and turns by this part too slowly.
const ASIDE: [f32; 2] = [1.5, 0.25];
const BLOCKED: [f32; 2] = [4.0, -0.3];
/// A car slid if its wheels did in so many steps of the physics between two looks. That is over once they have not for so long (ms), or when it lasts too long: it is
/// stuck then.
const STEPS: u32 = 12;
const OVER: u64 = 1500;
const STUCK: u64 = 8000;
/// So many drivers who got careful are remembered.
const CAREFUL: usize = 16;
/// Of a set of wheels: how many, and the list of them. Of a wheel: where it touches the ground, and how fast it goes over it, to its side and ahead. Of a vehicle: its
/// model, its id and its kind (0: a car).
const COUNT: usize = 0x94;
const LIST: usize = 0x98;
const AT: usize = 0xB0;
const GOES: usize = 0xB90;
const MODEL: usize = 0x20;
const ID: usize = 0x9C;
const KIND: usize = 0xFA;

/// The one that has summer tyres; 0: none. And in how many steps one of its wheels slid since the last look.
static ONE: AtomicUsize = AtomicUsize::new(0);
static SLID: AtomicU32 = AtomicU32::new(0);

/// Whether this vehicle has summer tyres.
pub(super) fn is_one(vehicle: usize) -> bool {
    ONE.load(Ordering::Relaxed) == vehicle
}

/// A wheel of that one goes so fast to its side and ahead (m/s), and round by this part faster than that.
pub(super) fn slides(goes: [f32; 2], spins: f32) {
    let [aside, ahead] = goes.map(f32::abs);
    if aside > ASIDE[0] && aside > ahead * ASIDE[1] || ahead > BLOCKED[0] && spins * goes[1].signum() < BLOCKED[1] {
        SLID.fetch_add(1, Ordering::Relaxed);
    }
}

/// How it is now.
#[derive(Clone, Copy, Debug)]
pub(super) struct Now {
    /// The time (ms), and which day of winter it is, from 0 on.
    pub at: u64,
    pub day: i64,
    /// What the menu says: 0 for none, 1 for few and 2 for many of them. 0 also where it is not slippery.
    pub many: u8,
    pub cam: [f32; 3],
    /// The vehicle the player is in or drives, and what it pulls; 0: none. None of these is one.
    pub his: [usize; 2],
}

/// One of the vehicles about.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Car {
    vehicle: usize,
    /// A number of its own.
    own: u32,
    at: [f32; 3],
    speed: f32,
    kind: u8,
}

/// The one a set of wheels is of.
fn car(set: usize) -> Option<Car> {
    let wheel = rd::<u32>(set + COUNT).filter(|n| (1..=16).contains(n)).and_then(|_| rd::<usize>(rd::<usize>(set + LIST)?))?;
    let (at, goes, vehicle) = (rd::<[f32; 3]>(wheel + AT)?, rd::<[f32; 2]>(wheel + GOES)?, rd::<usize>(wheel + VEHICLE).filter(|v| *v != 0)?);
    let (model, id, kind) = (rd::<usize>(vehicle + MODEL)?, rd::<u32>(vehicle + ID)?, rd::<u8>(vehicle + KIND)?);
    let own = [vehicle as u64 >> 4, model as u64 >> 4, u64::from(id)].iter().fold(0xCBF2_9CE4_8422_2325u64, |h, v| (h ^ v).wrapping_mul(0x100_0000_01B3).rotate_left(29));
    let own = (own ^ own >> 32).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    Some(Car { vehicle, own: (own >> 32) as u32, at, speed: goes[0].hypot(goes[1]), kind })
}

fn off(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The one that was named.
#[derive(Clone, Copy, Debug)]
struct One {
    set: usize,
    is: Car,
    /// When it began to slide, and when it did last.
    slid: Option<[u64; 2]>,
}

/// What the worker keeps of it.
#[derive(Default)]
pub(super) struct Summer {
    one: Option<One>,
    looks: u64,
    /// No other one before this.
    next: u64,
    careful: [u32; CAREFUL],
    learnt: usize,
}

impl Summer {
    /// Often. `sets`: the sets of wheels about; `calm`: there is no mission and no police after him; `traffic`: whether a vehicle is one of the game's own drivers'.
    pub(super) fn look(&mut self, now: Now, sets: &[usize], calm: impl FnOnce() -> bool, traffic: impl Fn(usize) -> bool) {
        if now.many == 0 {
            return self.let_go();
        }
        if now.at < self.looks {
            return;
        }
        self.looks = now.at + LOOKS;
        let slid = SLID.swap(0, Ordering::Relaxed) >= STEPS;
        if !calm() {
            return self.let_go();
        }
        let (many, day) = (usize::from(now.many - 1).min(ONE_IN.len() - 1), now.day.clamp(0, 2) as usize);
        if let Some(one) = &mut self.one {
            if car(one.set).is_none_or(|is| is.own != one.is.own || off(is.at, now.cam) > FAR || now.his.contains(&is.vehicle)) {
                return self.let_go();
            }
            if slid {
                one.slid = Some([one.slid.map_or(now.at, |s| s[0]), now.at]);
            }
            if let Some([from, last]) = one.slid.filter(|s| now.at - s[1] >= OVER || now.at - s[0] >= STUCK) {
                tracing::info!("snow: a car on summer tires slid for {} ms on day {} of winter", last - from + LOOKS, now.day + 1);
                self.careful[self.learnt % CAREFUL] = one.is.own;
                self.learnt += 1;
                self.next = now.at + PAUSES[many][day];
                self.let_go();
            }
            return;
        }
        if now.at < self.next {
            return;
        }
        let least = 1.0 / ONE_IN[many][day];
        let has = |c: &Car| {
            c.kind == 0 && !now.his.contains(&c.vehicle) && (c.own as f32 / u32::MAX as f32) < least && (SPEEDS[0]..SPEEDS[1]).contains(&c.speed) && (NEAR[0]..NEAR[1]).contains(&off(c.at, now.cam)) && !self.careful.contains(&c.own)
        };
        let all = sets.iter().filter_map(|&set| Some((set, car(set).filter(has)?)));
        let first = all.filter(|(_, c)| traffic(c.vehicle)).min_by(|a, b| off(a.1.at, now.cam).total_cmp(&off(b.1.at, now.cam)));
        if let Some((set, is)) = first {
            tracing::info!("snow: a car on summer tires is {:.0} m off on day {} of winter", off(is.at, now.cam), now.day + 1);
            self.one = Some(One { set, is, slid: None });
            ONE.store(is.vehicle, Ordering::Relaxed);
        }
    }

    fn let_go(&mut self) {
        if self.one.take().is_some() {
            ONE.store(0, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::cell::Cell;

    use super::super::skids::tests::alone;
    use super::super::there;
    use super::*;

    const SET: usize = 0x5100_0000;

    /// This one is named, for a test of the hook.
    pub(in super::super) fn named(vehicle: usize) {
        ONE.store(vehicle, Ordering::Relaxed);
    }

    /// In how many steps a wheel slid since that was last asked.
    pub(in super::super) fn slid() -> u32 {
        SLID.swap(0, Ordering::Relaxed)
    }

    /// A car in the memory of this test.
    fn drives(n: usize, at: [f32; 2], speed: f32, kind: u8) -> usize {
        let (set, wheel, vehicle) = (SET + n * 0x1_0000, SET + n * 0x1_0000 + 0x1000, SET + n * 0x1_0000 + 0x4000);
        there(set + COUNT, 4u32);
        there(set + LIST, set + 0x200);
        there(set + 0x200, wheel);
        there(wheel + AT, [at[0], at[1], 3.0f32]);
        there(wheel + GOES, [0.0f32, speed]);
        there(wheel + VEHICLE, vehicle);
        there(vehicle + MODEL, 0x7700_0000usize + n % 40 * 0x500);
        there(vehicle + ID, 0x4_0000u32 + n as u32);
        there(vehicle + KIND, kind);
        set
    }

    /// So many of the cars about have them as the menu and the day say.
    #[test]
    fn hardly_any_car_has_them_after_some_days() {
        let all: Vec<f32> = (0..20_000).map(|n| car(drives(n, [40.0, 0.0], 9.0, 0)).unwrap().own as f32 / u32::MAX as f32).collect();
        for one_in in ONE_IN.as_flattened() {
            let have = all.iter().filter(|v| **v < 1.0 / one_in).count() as f32;
            assert!((have * one_in / 20_000.0 - 1.0).abs() < 0.35, "{have} for 1 in {one_in}");
        }
    }

    /// One at most is named, near enough and on its way. Once it slid its driver is careful, and there is no other one for some minutes.
    #[test]
    fn one_slides_and_then_there_is_none_for_long() {
        let _one = alone();
        // Those of the first 400 that have them on the first day, with many of them.
        let have: Vec<usize> = (0..400).filter(|&n| (car(drives(n, [900.0, 0.0], 9.0, 0)).unwrap().own as f32 / u32::MAX as f32) < 1.0 / ONE_IN[1][0]).collect();
        assert!(have.len() > 12);
        let sets: Vec<usize> = (0..400).map(|n| SET + n * 0x1_0000).collect();
        let vehicle = |n: usize| SET + n * 0x1_0000 + 0x4000;
        let (mut s, at, his) = (Summer::default(), Cell::new(1000u64), Cell::new([0usize; 2]));
        let look = |s: &mut Summer, calm: bool, day: i64| {
            at.set(at.get() + LOOKS);
            s.look(Now { at: at.get(), day, many: 2, cam: [0.0; 3], his: his.get() }, &sets, || calm, |v| v != vehicle(have[2]));
            ONE.load(Ordering::Relaxed)
        };
        assert_eq!(look(&mut s, true, 0), 0, "all are far off");
        // Too near, too slow, no car, not one of the game's drivers, and one that has other tyres.
        let other = (0..400).find(|n| !have.contains(n)).unwrap();
        for (n, x, speed, kind) in [(have[0], 9.0, 9.0, 0), (have[1], 40.0, 2.0, 0), (have[3], 40.0, 9.0, 7), (have[2], 40.0, 9.0, 0), (other, 40.0, 9.0, 0)] {
            drives(n, [x, 0.0], speed, kind);
            assert_eq!(look(&mut s, true, 0), 0, "{n}");
        }
        // The nearer of two, and it stays that one.
        drives(have[4], [60.0, 0.0], 9.0, 0);
        drives(have[5], [50.0, 0.0], 9.0, 0);
        assert_eq!(look(&mut s, true, 0), vehicle(have[5]));
        drives(have[5], [80.0, 0.0], 0.0, 0);
        assert_eq!(look(&mut s, true, 0), vehicle(have[5]));
        assert!(is_one(vehicle(have[5])) && !is_one(vehicle(have[4])));
        // The player gets into it, as into a taxi.
        his.set([vehicle(have[5]), 0]);
        assert_eq!((look(&mut s, true, 0), look(&mut s, true, 0)), (0, vehicle(have[4])));
        his.set([0; 2]);
        drives(have[4], [FAR + 1.0, 0.0], 9.0, 0);
        assert_eq!((look(&mut s, true, 0), drives(have[5], [80.0, 0.0], 9.0, 0) != 0, look(&mut s, true, 0)), (0, true, vehicle(have[5])));
        drives(have[4], [60.0, 0.0], 9.0, 0);
        // A mission begins; after that there is one again.
        assert_eq!((look(&mut s, false, 0), look(&mut s, true, 0)), (0, vehicle(have[4])));
        // It is far off.
        drives(have[4], [FAR + 1.0, 0.0], 9.0, 0);
        assert_eq!((look(&mut s, true, 0), ONE.load(Ordering::Relaxed)), (0, 0));
        drives(have[4], [60.0, 0.0], 9.0, 0);
        assert_eq!(look(&mut s, true, 0), vehicle(have[4]));
        // Its wheels slide: to their side, or blocked as it brakes. Not as it pulls away, nor when it hardly moves.
        [([0.2, 9.0], 0.0), ([1.0, 1.0], 0.0), ([0.0, 9.0], 0.8), ([0.0, 2.0], -1.0)].iter().for_each(|(goes, spins)| (0..50).for_each(|_| slides(*goes, *spins)));
        assert_eq!((SLID.load(Ordering::Relaxed), look(&mut s, true, 0)), (0, vehicle(have[4])));
        for goes in [([3.0, 9.0], 0.0), ([0.0, 9.0], -0.9), ([-3.0, -2.0], 0.0), ([0.0, -9.0], 0.9)] {
            (0..5).for_each(|_| slides(goes.0, goes.1));
            assert_eq!(look(&mut s, true, 0), vehicle(have[4]), "that is short");
            (0..20).for_each(|_| slides(goes.0, goes.1));
            assert_eq!(look(&mut s, true, 0), vehicle(have[4]), "it slides");
        }
        assert_eq!([look(&mut s, true, 0), look(&mut s, true, 0)], [vehicle(have[4]); 2]);
        assert_eq!(look(&mut s, true, 0), 0, "that is over");
        let ended = at.get();
        // The other one has them, too, but only after the pause; the first one's driver is careful by then.
        drives(have[5], [50.0, 0.0], 9.0, 0);
        while look(&mut s, true, 0) == 0 {
            assert!(at.get() < ended + 2 * PAUSES[1][0]);
        }
        assert_eq!((at.get() - ended, ONE.load(Ordering::Relaxed)), (PAUSES[1][0], vehicle(have[5])));
        // One that spins on the spot for long is let go.
        let mut many = 0;
        while look(&mut s, true, 0) != 0 {
            (0..50).for_each(|_| slides([3.0, 1.0], 0.0));
            many += 1;
        }
        assert_eq!(many, STUCK / LOOKS + 1);
        // Later in winter the pause is longer. With the option off there is none at once.
        s.next = 0;
        s.careful = [0; CAREFUL];
        assert_eq!(look(&mut s, true, 0), vehicle(have[5]));
        s.look(Now { at: at.get(), day: 0, many: 0, cam: [0.0; 3], his: his.get() }, &sets, || true, |_| true);
        assert_eq!(ONE.load(Ordering::Relaxed), 0);
    }
}
