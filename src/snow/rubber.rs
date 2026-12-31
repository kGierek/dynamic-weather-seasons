//! Rubber that sliding tyres leave on the road, where new snow comes to lie on it. The game draws these marks over the snow,
//! so none is laid where snow lies ([`super::skids`]), and those from before are taken away as they are covered.
//!
//! The worker keeps the places where a mark was laid, as in the hollow of a wheel that spun ([`Rubber::slid`]), and compares
//! them with the small picture of the snow ([`Rubber::look`]). What is covered again goes into a list, and the script's thread
//! has the game remove the marks there ([`frame`]), a few places at a time. While no snow lies nothing is kept, so once the
//! snow is back after that all marks about the camera go ([`Rubber::lies`]). After a night, or in another game, all that was
//! kept is covered ([`Rubber::all_covered`]).
//!
//! The game keeps all marks on surfaces in one list, whatever made them. `REMOVE_DECALS_IN_RANGE` goes through all of it
//! and takes those whose middle is in the sphere, but for what is on something that is not shown now.
//! `WASH_DECALS_IN_RANGE` takes a sphere that only touches a mark, but only those that water can wash off.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::vh::Api;

/// Removes the marks on the ground in a sphere. (place, radius)
const REMOVE_IN_RANGE: u64 = 0xFD6F_D4BF_7921_A605;
/// Takes so much off the marks that a sphere touches. (place, radius, how much: 1 is all)
const WASH_IN_RANGE: u64 = 0xA46C_A276_6B1A_6B7D;
/// How many marks of all kinds the game has.
const RVA_MARKS: usize = 0xA22_6BE4;

/// A wheel slides whose tread is so much faster or slower than the wheel goes (m/s).
pub(super) const SLIDES: f32 = 2.0;
/// Places are kept once for each cube of this size (m), and marks are removed this far around them (m).
const CELL: f32 = 0.5;
const RADIUS: f32 = 0.6;
/// So many places are kept; beyond that the ones farthest off go.
const MOST: usize = 4000;
/// How often they are looked at, and how old a place is at least before it counts as covered (ms).
const LOOKS: u64 = 500;
const LEAST: u64 = 5000;
/// Nothing is removed so near to a wheel (m): marks on the vehicle itself would go as well.
const BESIDE: f32 = 4.0;
/// Once there was no snow for so long (ms), marks may be left from then: all go within this radius (m).
const WITHOUT: u64 = 10_000;
const ALL_ABOUT: f32 = 100.0;
/// So many places are cleared in one frame, and so many wait at most.
const AT_ONCE: usize = 4;
const WAIT: usize = 2 * MOST;

/// What was cleared is told at most so often (ms), and so long after it began, when the game has let the marks go.
const TELLS: u64 = 10_000;
const TOLD_AFTER: u64 = 2000;

static CLEAR: Mutex<Vec<([f32; 3], f32)>> = Mutex::new(Vec::new());
/// How many places are kept.
static KEPT: AtomicUsize = AtomicUsize::new(0);

struct Place {
    at: [f32; 3],
    /// When a wheel slid there last, and how long its track stays (ms).
    when: u64,
    stay: u64,
}

/// What the snow at a place is like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Snow {
    /// Beyond the picture, or on a road over or below the one it shows there.
    Unknown,
    /// Less of it than elsewhere.
    Thin,
    /// All of it, but pressed down.
    Pressed,
    Whole,
}

#[derive(Default)]
pub(super) struct Rubber {
    places: HashMap<[i32; 3], Place>,
    next: u64,
    /// Since when no snow lies (0: it does, or did not yet).
    none_since: u64,
}

impl Rubber {
    /// A wheel leaves a mark there now, and its track stays for so long (ms).
    pub(super) fn slid(&mut self, at: [f32; 3], stay: u64, now: u64) {
        self.places.insert(at.map(|v| (v / CELL).floor() as i32), Place { at, when: now, stay });
    }

    /// Has the marks removed at all places that are covered again. `snow`: what lies at a place; `wheels`: where wheels are.
    pub(super) fn look(&mut self, now: u64, cam: [f32; 2], snow: impl Fn([f32; 3]) -> Snow, wheels: &[[f32; 2]]) {
        if self.places.is_empty() || now < self.next {
            return;
        }
        self.next = now + LOOKS;
        let off = |a: [f32; 3], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        let mut covered = Vec::new();
        self.places.retain(|_, p| {
            let age = now.saturating_sub(p.when);
            let is = match snow(p.at) {
                _ if age < LEAST => false,
                Snow::Whole => true,
                // Other wheels may press the new snow there again and again.
                Snow::Pressed => age >= p.stay,
                Snow::Thin | Snow::Unknown => false,
            };
            let goes = is && wheels.iter().all(|w| off(p.at, *w) > BESIDE);
            covered.extend(goes.then_some((p.at, RADIUS)));
            !goes
        });
        if self.places.len() > MOST {
            let mut far: Vec<_> = self.places.iter().map(|(k, p)| (off(p.at, cam), *k)).collect();
            far.sort_by(|a, b| b.0.total_cmp(&a.0));
            far[..self.places.len() - MOST].iter().for_each(|(_, k)| _ = self.places.remove(k));
        }
        KEPT.store(self.places.len(), Ordering::Relaxed);
        clear(covered);
    }

    /// New snow lies on all there is, as after a night: nothing is asked of the picture, nor where wheels are.
    pub(super) fn all_covered(&mut self, cam: [f32; 3]) {
        let mut all: Vec<_> = self.places.drain().map(|(_, p)| (p.at, RADIUS)).collect();
        // The last one goes first.
        all.push((cam, ALL_ABOUT));
        KEPT.store(0, Ordering::Relaxed);
        clear(all);
    }

    /// Whether snow lies on the ground, told again and again.
    pub(super) fn lies(&mut self, is: bool, cam: [f32; 3], now: u64) {
        if !is {
            if self.none_since == 0 {
                self.none_since = now.max(1);
            }
            return;
        }
        let since = std::mem::take(&mut self.none_since);
        if since != 0 && now.saturating_sub(since) >= WITHOUT {
            self.places.clear();
            clear(vec![(cam, ALL_ABOUT)]);
        }
    }
}

fn clear(more: Vec<([f32; 3], f32)>) {
    if more.is_empty() {
        return;
    }
    let mut all = CLEAR.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let room = WAIT.saturating_sub(all.len());
    all.extend(more.into_iter().take(room));
}

/// On the script's thread, once a frame.
pub(crate) fn frame(api: &Api) {
    {
        let mut told = TOLD.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let ticks = super::ticks();
        if told.is_due(ticks) {
            told.tell(ticks, super::rd::<u32>(super::BASE.load(Ordering::Acquire) + RVA_MARKS).unwrap_or_default());
        }
    }
    let Ok(mut all) = CLEAR.try_lock() else { return };
    if all.is_empty() {
        return;
    }
    if !api.has_native(REMOVE_IN_RANGE) {
        all.clear();
        return;
    }
    let from = all.len().saturating_sub(AT_ONCE);
    let now: Vec<_> = all.drain(from..).collect();
    drop(all);
    let left = from;
    let marks = || super::rd::<u32>(super::BASE.load(Ordering::Acquire) + RVA_MARKS).unwrap_or_default();
    let mut told = TOLD.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let ticks = super::ticks();
    if told.began == 0 {
        (told.began, told.had) = (ticks.max(1), marks());
    }
    let washes = api.has_native(WASH_IN_RANGE);
    for (at, radius) in now {
        // The fourth float must be 0: the game takes squares of the map from it.
        let bits = at.map(|v| u64::from(v.to_bits()));
        let sphere = [bits[0] | bits[1] << 32, bits[2], u64::from(radius.to_bits())];
        api.native(REMOVE_IN_RANGE, &sphere);
        if radius < ALL_ABOUT {
            told.places += 1;
            if washes {
                api.native(WASH_IN_RANGE, &[sphere[0], sphere[1], sphere[2], u64::from(1.0f32.to_bits())]);
            }
        } else {
            told.all += 1;
        }
    }
    told.left = left;
}

/// What was cleared so far, for the log.
struct Told {
    places: u64,
    all: u64,
    left: usize,
    /// When the first was cleared since the last line (0: none was), how many marks the game had then, and when that line was.
    began: u64,
    had: u32,
    last: u64,
}

static TOLD: Mutex<Told> = Mutex::new(Told { places: 0, all: 0, left: 0, began: 0, had: 0, last: 0 });

impl Told {
    /// Whether it is time for a line.
    fn is_due(&self, now: u64) -> bool {
        self.began != 0 && now >= self.began + TOLD_AFTER && (self.last == 0 || now >= self.last + TELLS)
    }

    fn tell(&mut self, now: u64, marks: u32) {
        tracing::info!(
            "snow: marks of tyres under new snow: {} places cleared so far, and {} times all about the camera; {} wait, {} are kept; the game has {marks} marks of all kinds, {} before",
            self.places, self.all, self.left, KEPT.load(Ordering::Relaxed), self.had
        );
        (self.began, self.last) = (0, now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static ONE: Mutex<()> = Mutex::new(());
    fn cleared() -> Vec<([f32; 3], f32)> {
        std::mem::take(&mut *CLEAR.lock().unwrap())
    }

    #[test]
    fn marks_go_once_new_snow_covers_them() {
        let _one = ONE.lock().unwrap();
        cleared();
        let mut r = Rubber::default();
        let at = [10.0, -20.0, 3.0];
        r.slid(at, 60_000, 1000);
        r.slid([10.1, -19.9, 3.1], 60_000, 1010); // the same cube
        assert_eq!(r.places.len(), 1);
        for (now, snow, wheels, goes) in [
            (3000, Snow::Whole, vec![], false),                 // too soon
            (10_000, Snow::Thin, vec![], false),                // still dug out
            (11_000, Snow::Unknown, vec![], false),             // beyond the picture
            (12_000, Snow::Pressed, vec![], false),             // its own track
            (13_000, Snow::Whole, vec![[12.0, -20.0]], false),  // a car stands there
            (14_000, Snow::Whole, vec![[30.0, -20.0]], true),
        ] {
            r.look(now, [0.0; 2], |_| snow, &wheels);
            assert_eq!(cleared().len(), usize::from(goes), "{now}");
        }
        assert!(r.places.is_empty());
        // One that others roll over goes with its own time.
        r.slid(at, 60_000, 20_000);
        r.look(79_000, [0.0; 2], |_| Snow::Pressed, &[]);
        assert!(cleared().is_empty());
        r.look(80_500, [0.0; 2], |_| Snow::Pressed, &[]);
        assert_eq!(cleared(), [(at, RADIUS)]);
    }

    #[test]
    fn marks_from_before_the_snow_go() {
        let _one = ONE.lock().unwrap();
        cleared();
        let mut r = Rubber::default();
        r.lies(true, [1.0; 3], 5000); // it lay from the start
        r.lies(false, [1.0; 3], 6000);
        r.lies(true, [1.0; 3], 9000); // a short break
        assert!(cleared().is_empty());
        r.lies(false, [1.0; 3], 10_000);
        r.lies(false, [1.0; 3], 25_000);
        r.lies(true, [1.0; 3], 26_000);
        r.lies(true, [1.0; 3], 27_000);
        assert_eq!(cleared(), [([1.0; 3], ALL_ABOUT)]);
    }

    /// After a night all kept places go, whatever the picture says and wherever wheels stand.
    #[test]
    fn a_night_covers_all() {
        let _one = ONE.lock().unwrap();
        cleared();
        let mut r = Rubber::default();
        (0..10).for_each(|i| r.slid([i as f32 * 90.0, 0.0, 0.0], 60_000, 1000));
        r.all_covered([5.0; 3]);
        let all = cleared();
        assert!(all.len() == 11 && all[10] == ([5.0; 3], ALL_ABOUT) && r.places.is_empty());
    }

    #[test]
    fn the_log_is_told_now_and_then() {
        let mut t = Told { places: 0, all: 0, left: 0, began: 0, had: 0, last: 0 };
        assert!(!t.is_due(1_000_000));
        t.began = 1000;
        assert!(!t.is_due(2000) && t.is_due(3000));
        t.tell(3000, 0);
        assert!(!t.is_due(9000));
        t.began = 4000;
        assert!(!t.is_due(9000) && t.is_due(13_000));
    }

    #[test]
    fn it_keeps_no_more_than_it_may() {
        let _one = ONE.lock().unwrap();
        let mut r = Rubber::default();
        (0..MOST + 500).for_each(|i| r.slid([i as f32, 0.0, 0.0], 60_000, 1000));
        r.look(2000, [0.0; 2], |_| Snow::Thin, &[]);
        assert!(r.places.len() == MOST && r.places.values().all(|p| p.at[0] < MOST as f32));
    }
}
