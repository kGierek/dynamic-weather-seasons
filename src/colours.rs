//! The values of the game's colour cycle, changed after the game has worked them out.
//!
//! The game has some 1400 numbers for the light, the sky, the air, the sun, the moon and the stars, for lightning and for the camera. In each frame it
//! works them out anew from the weathers on screen and the time of day, and puts its own modules of colours over them. What is asked for here ([`set`])
//! goes over them after the last of that. So it lies over whatever weather there is, and nothing of it is left once it ends.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use crate::snow::fnv1a;

/// The game's function that puts all modules of a frame over its values, the last step of them: how long it is, and what its bytes come to
/// ([`fnv1a`]).
const RVA_LAST_STEP: usize = 0x49_4CA0;
const LAST_STEP_LEN: usize = 44;
const LAST_STEP: u64 = 0x1724_ABB6_1F99_0C06;
/// The frame's values, and what is known of each of them: 24 bytes that begin with its number, the hash of its name and what it is where nothing says
/// otherwise.
const RVA_VALUES: usize = 0xAB4_8D40;
const RVA_ABOUT: usize = 0x65D_9A20;
const ABOUT_LEN: usize = 24;
#[cfg(test)]
pub(crate) const VALUES: usize = 1406;

/// How strong the light of the sun on everything is, and how far bright things shine around themselves in the picture.
pub(crate) const LIGHT: u16 = 3;
pub(crate) const BLOOM: u16 = 648;
/// How much air there is and what it scatters of red, green and blue; how high haze reaches (km), how much of it is right around the sun, how much there
/// is and what it scatters, how much light it takes away and of which colours; and how much ozone there is.
pub(crate) const AIR: u16 = 394;
pub(crate) const AIR_COLOUR: u16 = 395;
pub(crate) const HAZE_HIGH: u16 = 398;
pub(crate) const HAZE_AROUND: u16 = 399;
pub(crate) const HAZE: u16 = 400;
pub(crate) const HAZE_COLOUR: u16 = 401;
pub(crate) const HAZE_TAKES: u16 = 404;
pub(crate) const HAZE_TAKES_COLOUR: u16 = 405;
pub(crate) const OZONE: u16 = 413;
/// The light of the sun and that of the moon.
pub(crate) const SUN: u16 = 433;
pub(crate) const MOON_LIGHT: u16 = 439;
/// The glow of the air at night, a green and a blue one: the colour, then how much.
pub(crate) const GLOW_GREEN: u16 = 450;
pub(crate) const GLOW_BLUE: u16 = 454;
/// How large the sun is drawn and how bright its disc is, how large and how bright the moon is, and how bright the stars are.
pub(crate) const SUN_SIZE: u16 = 459;
pub(crate) const SUN_BRIGHT: u16 = 461;
pub(crate) const MOON_SIZE: u16 = 470;
pub(crate) const MOON_BRIGHT: u16 = 471;
pub(crate) const STARS: u16 = 472;
/// By how much more or less light the picture is taken (in stops), and within which bounds the camera does that by itself.
pub(crate) const EXPOSURE: u16 = 794;
pub(crate) const EXPOSURE_LEAST: u16 = 796;
pub(crate) const EXPOSURE_MOST: u16 = 797;
/// Lightning: from how far to how far off it flashes in the clouds (m), how hot its light is (from, to, in K), how often there is some (a chance in each frame),
/// and how much of that stays in the clouds; the rest are bolts. The last two make it bolts or flashes, too, before that is asked.
pub(crate) const FLASH_FAR: u16 = 1143;
pub(crate) const FLASH_HOT: u16 = 1145;
pub(crate) const FLASHES: u16 = 1147;
pub(crate) const IN_CLOUDS: u16 = 1148;
pub(crate) const BOLT_LIGHT: u16 = 1151;
pub(crate) const FLASH_OR_BOLT: u16 = 1152;
pub(crate) const ONLY_BOLTS: u16 = 1153;

/// What the picture in the sky has of its own in place of the game's: the sun, the moon and the stars. As much as those are there, the game's are gone ([`hide`]): the values
/// that show them, and what these are with none of them left. The moon is the smaller the less light it has: it is dark before it shrinks.
const HIDDEN: [(u16, f32); 5] = [(SUN_SIZE, 0.05), (SUN_BRIGHT, 0.0), (MOON_SIZE, 0.05), (MOON_BRIGHT, 0.0), (STARS, 0.0)];

/// What some of them are where nothing says otherwise. With others there the program is another one.
const KNOWN: [(u16, f32); 21] = [
    (LIGHT, 14.75), (BLOOM, 2.88),
    (AIR, 1.0), (AIR_COLOUR, 0.1601), (HAZE_HIGH, 1.2), (HAZE_AROUND, 0.78), (HAZE, 1.0), (OZONE, 1.0), (SUN, 1.0), (SUN_SIZE, 2.5), (MOON_SIZE, 2.5),
    (STARS, 1.0), (EXPOSURE, 0.0), (EXPOSURE_LEAST, -3.5), (EXPOSURE_MOST, 3.0), (FLASH_FAR, 500.0), (FLASH_HOT, 20_000.0), (FLASHES, 0.0), (IN_CLOUDS, 0.0),
    (BOLT_LIGHT, 1.0), (SUN_BRIGHT, 1.0),
];

/// What a value is to be, against what the game has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Change {
    To(f32),
    Times(f32),
    /// No less, or no more, than that.
    Least(f32),
    Most(f32),
    /// So much a second, for a value that counts in each frame.
    Rate(f32),
}

impl Change {
    /// `took`: how long the frame was (s).
    fn of(self, is: f32, took: f32) -> f32 {
        match self {
            Change::To(v) => v,
            Change::Times(v) => is * v,
            Change::Least(v) => is.max(v),
            Change::Most(v) => is.min(v),
            Change::Rate(v) => v * took,
        }
    }
}

/// Three values in a row, as a colour has them.
pub(crate) fn rgb(first: u16, [r, g, b]: [f32; 3], how: fn(f32) -> Change) -> [(u16, Change); 3] {
    [(first, how(r)), (first + 1, how(g)), (first + 2, how(b))]
}

/// What one goes over from: what the game has, a change, or a number it had just then on the way to another.
#[derive(Clone, Copy, Debug, PartialEq)]
enum From {
    Game,
    Change(Change),
    Number(f32),
}

/// One value that is changed, or was till just now.
#[derive(Clone, Copy, Debug, PartialEq)]
struct One {
    which: u16,
    from: From,
    to: Option<Change>,
    /// What the game had last, what it came to, and what was put there: that is another where something is on top of it, and less where the game's own is hidden.
    own: f32,
    came: f32,
    put: f32,
}

impl One {
    fn new(which: u16, to: Option<Change>) -> One {
        One { which, from: From::Game, to, own: f32::NAN, came: f32::NAN, put: f32::NAN }
    }
}

struct Over {
    all: Vec<One>,
    /// How far it has gone over (0 to 1), and how long that takes (s).
    far: f32,
    takes: f32,
    /// What holds at once, over all of it ([`on_top`]).
    top: Vec<(u16, Change)>,
}

impl Over {
    /// Goes over from what there is to `to` in so many seconds.
    fn go(&mut self, to: &[(u16, Change)], takes: f32) {
        let arrived = self.far >= 1.0;
        for one in &mut self.all {
            one.from = match one.to {
                _ if !arrived && one.came.is_finite() => From::Number(one.came),
                _ if !arrived => From::Game,
                Some(change) => From::Change(change),
                None => From::Game,
            };
            one.to = to.iter().rev().find(|t| t.0 == one.which).map(|t| t.1);
        }
        for &(which, change) in to {
            if !self.all.iter().any(|o| o.which == which) {
                self.all.push(One::new(which, Some(change)));
            }
        }
        (self.far, self.takes) = (if takes > 0.0 { 0.0 } else { 1.0 }, takes);
    }

    /// Changes a frame's values. `took`: how long ago the last one was (s); `hidden`: how much of what [`HIDDEN`] shows is gone (0 to 1 each).
    fn put(&mut self, took: f32, hidden: [f32; HIDDEN.len()], mut value: impl FnMut(u16, &mut dyn FnMut(f32) -> f32)) {
        if self.far < 1.0 {
            self.far = (self.far + took / self.takes.max(1.0e-3)).min(1.0);
        }
        let by = self.far * self.far * (3.0 - 2.0 * self.far);
        let gone = |which: u16| HIDDEN.iter().zip(hidden).find(|(h, _)| h.0 == which).map_or((0.0, 0.0), |(h, gone)| (h.1, gone));
        let hides = HIDDEN.iter().map(|h| h.0).filter(|which| gone(*which).1 > 0.0);
        for which in self.top.iter().map(|t| t.0).chain(hides) {
            if !self.all.iter().any(|o| o.which == which) {
                self.all.push(One::new(which, None));
            }
        }
        for one in &mut self.all {
            let (none, gone) = gone(one.which);
            let top = self.top.iter().find(|t| t.0 == one.which).map(|t| t.1);
            value(one.which, &mut |is| {
                // Where the game did not work it out anew, it is what was put there.
                let own = if is.to_bits() == one.put.to_bits() { one.own } else { is };
                let from = match one.from {
                    From::Game => own,
                    From::Change(c) => c.of(own, took),
                    From::Number(v) => v,
                };
                let to = one.to.map_or(own, |c| c.of(own, took));
                let came = from + (to - from) * by;
                let new = top.map_or(came, |c| c.of(came, took));
                let new = new + (none - new) * gone;
                if !new.is_finite() {
                    return is;
                }
                (one.own, one.came, one.put) = (own, came, new);
                new
            });
        }
        if self.far >= 1.0 {
            let top = &self.top;
            self.all.retain(|o| o.to.is_some() || gone(o.which).1 > 0.0 || top.iter().any(|t| t.0 == o.which));
        }
    }
}

static BASE: AtomicUsize = AtomicUsize::new(0);
static ORIG: AtomicUsize = AtomicUsize::new(0);
/// How much of what [`HIDDEN`] shows is gone (0 to 1, the bits).
static GONE: [AtomicU32; HIDDEN.len()] = [const { AtomicU32::new(0) }; HIDDEN.len()];
static OVER: Mutex<(Over, Option<Instant>)> = Mutex::new((Over { all: Vec::new(), far: 1.0, takes: 0.0, top: Vec::new() }, None));

fn over() -> MutexGuard<'static, (Over, Option<Instant>)> {
    OVER.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether anything can be changed.
pub(crate) fn present() -> bool {
    #[cfg(test)]
    if PRETEND.get() {
        return true;
    }
    BASE.load(Ordering::Acquire) != 0
}

#[cfg(test)]
thread_local! {
    /// A test may have it as if the game's values were there.
    pub(crate) static PRETEND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// What becomes of a frame's values, which the game has as they are given here. `took`: how long ago the last one was (s).
#[cfg(test)]
pub(crate) fn frame(took: f32, all: &mut [(u16, f32)]) {
    let hidden = GONE.each_ref().map(|gone| f32::from_bits(gone.load(Ordering::Acquire)));
    over().0.put(took, hidden, |which, change| {
        let v = all.iter_mut().find(|v| v.0 == which).unwrap_or_else(|| panic!("no value {which}"));
        v.1 = change(v.1);
    });
}

/// Has the game's values go over to these within so many seconds; with none they are its own again.
pub(crate) fn set(to: &[(u16, Change)], takes: f32) {
    over().0.go(to, takes);
}

/// From now on this holds over all that the values came to, at once: for what leads them from moment to moment itself. None: nothing does.
pub(crate) fn on_top(all: Vec<(u16, Change)>) {
    over().0.top = all;
}

/// How much of the game's own sun, moon and stars is gone (0 to 1 each) as the picture in the sky has its own in their place, from now on.
pub(crate) fn hide([sun, moon, stars]: [f32; 3]) {
    let all = [sun, sun, moon * 2.5 - 1.5, moon, stars].map(|v| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 });
    GONE.iter().zip(all).for_each(|(gone, v)| gone.store(v.to_bits(), Ordering::Release));
}

/// At the start.
///
/// # Safety
/// `base` is where the title of the known build is mapped.
pub(crate) unsafe fn hook(base: usize) {
    let at = base + RVA_LAST_STEP;
    // SAFETY: both lie inside the title's program.
    let (code, about) = unsafe {
        let code = std::slice::from_raw_parts(at as *const u8, LAST_STEP_LEN);
        (fnv1a(code), KNOWN.map(|(which, _)| ((base + RVA_ABOUT + usize::from(which) * ABOUT_LEN) as *const [u32; 3]).read_unaligned()))
    };
    let known = code == LAST_STEP && KNOWN.iter().zip(about).all(|((which, first), [id, _, is])| id == u32::from(*which) && (f32::from_bits(is) - first).abs() <= first.abs() * 1.0e-3);
    let done = if known {
        // SAFETY: the start of the function in this build, with the hook's signature.
        unsafe {
            crate::loader::create(at, last_step as *const () as usize).and_then(|orig| {
                ORIG.store(orig, Ordering::Release);
                crate::loader::enable(&[at])
            })
        }
    } else {
        Err("other code".to_owned())
    };
    match done {
        Ok(()) => {
            BASE.store(base, Ordering::Release);
            tracing::info!("sky: the light, the air and lightning can be changed");
        }
        Err(why) => tracing::warn!("sky: the light, the air and lightning are left as the game has them: {why}"),
    }
}

unsafe extern "C" fn last_step() {
    // SAFETY: the game's own function, called as it was.
    unsafe {
        let orig: unsafe extern "C" fn() = std::mem::transmute(ORIG.load(Ordering::Acquire));
        orig();
    }
    let base = BASE.load(Ordering::Acquire);
    let mut over = over();
    let took = over.1.replace(Instant::now()).map_or(0.0, |last| last.elapsed().as_secs_f32().min(0.25));
    let hidden = GONE.each_ref().map(|gone| f32::from_bits(gone.load(Ordering::Acquire)));
    if base == 0 || over.0.all.is_empty() && over.0.top.is_empty() && hidden == [0.0; HIDDEN.len()] {
        return;
    }
    over.0.put(took, hidden, |which, change| {
        // SAFETY: the frame's own values, on the thread that makes them, right after it did.
        unsafe {
            let at = (base + RVA_VALUES + usize::from(which) * 4) as *mut f32;
            let is = at.read_volatile();
            if is.is_finite() {
                at.write_volatile(change(is));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A game that has these in each frame.
    struct Game {
        over: Over,
        hidden: [f32; HIDDEN.len()],
        own: Vec<(u16, f32)>,
        is: Vec<(u16, f32)>,
    }

    impl Game {
        fn new(own: &[(u16, f32)]) -> Game {
            Game { over: Over { all: Vec::new(), far: 1.0, takes: 0.0, top: Vec::new() }, hidden: [0.0; HIDDEN.len()], own: own.to_vec(), is: own.to_vec() }
        }
        /// A frame of so many seconds; `anew`: the game works its values out in it.
        fn frame(&mut self, took: f32, anew: bool) {
            if anew {
                self.is = self.own.clone();
            }
            let is = &mut self.is;
            self.over.put(took, self.hidden, |which, change| {
                let v = is.iter_mut().find(|v| v.0 == which).unwrap();
                v.1 = change(v.1);
            });
        }
        fn has(&self, which: u16) -> f32 {
            self.is.iter().find(|v| v.0 == which).unwrap().1
        }
    }

    /// What is asked for is there in the end, by each way to say it, and before and after that it is the game's own.
    #[test]
    fn values_go_over_and_back() {
        let mut g = Game::new(&[(1, 2.0), (2, 2.0), (3, 2.0), (4, 2.0), (5, 0.0), (6, 7.0)]);
        g.frame(0.016, true);
        assert_eq!(g.is, g.own);
        g.over.go(&[(1, Change::To(5.0)), (2, Change::Times(0.5)), (3, Change::Least(3.0)), (4, Change::Most(3.0)), (5, Change::Rate(2.0))], 1.0);
        let mut last = 2.0;
        for _ in 0..70 {
            g.frame(0.016, true);
            assert!(g.has(1) >= last && g.has(1) - last < 0.2, "{last} {}", g.has(1));
            last = g.has(1);
        }
        assert_eq!([1, 2, 3, 4].map(|w| g.has(w)), [5.0, 1.0, 3.0, 2.0]);
        assert!((g.has(5) - 0.032).abs() < 1.0e-6 && g.has(6) == 7.0);
        g.over.go(&[], 0.5);
        for _ in 0..40 {
            g.frame(0.016, true);
        }
        assert_eq!(g.is, g.own);
        assert!(g.over.all.is_empty());
    }

    /// From one look to the next nothing goes back towards the game's own in between, also when that begins on the way to the one before.
    #[test]
    fn from_one_to_the_next() {
        let mut g = Game::new(&[(1, 1.0), (2, 1.0)]);
        g.over.go(&[(1, Change::Times(0.25))], 1.0);
        (0..100).for_each(|_| g.frame(0.02, true));
        g.over.go(&[(1, Change::Times(0.003)), (2, Change::To(4.0))], 1.0);
        let mut last = 0.25;
        for _ in 0..25 {
            g.frame(0.02, true);
            assert!(g.has(1) <= last, "{last} {}", g.has(1));
            last = g.has(1);
        }
        // On the way it is to be another one: it goes on from where it is.
        let at = [g.has(1), g.has(2)];
        g.over.go(&[(1, Change::Times(0.5))], 1.0);
        g.frame(0.001, true);
        assert!((g.has(1) - at[0]).abs() < 0.01 && (g.has(2) - at[1]).abs() < 0.01);
        (0..100).for_each(|_| g.frame(0.02, true));
        assert_eq!([g.has(1), g.has(2)], [0.5, 1.0]);
    }

    /// In a frame for which the game did not work them out anew nothing is changed twice.
    #[test]
    fn nothing_is_changed_twice() {
        let mut g = Game::new(&[(1, 8.0)]);
        g.over.go(&[(1, Change::Times(0.5))], 0.0);
        g.frame(0.016, true);
        assert_eq!(g.has(1), 4.0);
        (0..5).for_each(|_| g.frame(0.016, false));
        assert_eq!(g.has(1), 4.0);
        g.own[0].1 = 6.0;
        g.frame(0.016, true);
        assert_eq!(g.has(1), 3.0);
    }

    /// What is on top goes from what the values came to, at once and whatever else is on its way, and leaves no trace of itself.
    #[test]
    fn what_is_on_top_holds_at_once() {
        let stars = HIDDEN.iter().position(|h| h.0 == STARS).unwrap();
        let mut g = Game::new(&[(1, 4.0), (2, 1.0), (STARS, 1.0)]);
        g.over.go(&[(1, Change::Times(0.5))], 1.0);
        g.over.top = vec![(1, Change::Times(0.25)), (2, Change::Most(0.5)), (STARS, Change::Least(30.0))];
        g.frame(0.5, true);
        assert_eq!([g.has(1), g.has(2), g.has(STARS)], [0.75, 0.5, 30.0]);
        g.hidden[stars] = 0.5;
        (0..3).for_each(|_| g.frame(0.25, true));
        assert_eq!([g.has(1), g.has(2), g.has(STARS)], [0.5, 0.5, 15.0]);
        // Also where the game did not work them out anew.
        (0..3).for_each(|_| g.frame(0.25, false));
        assert_eq!([g.has(1), g.has(2), g.has(STARS)], [0.5, 0.5, 15.0]);
        // A change that begins meanwhile goes on from what is below it.
        g.over.go(&[(1, Change::Times(1.0))], 1.0);
        g.over.top.clear();
        g.hidden[stars] = 0.0;
        g.frame(0.0, true);
        assert_eq!(g.is, [(1, 2.0), (2, 1.0), (STARS, 1.0)]);
        g.over.go(&[], 0.5);
        (0..4).for_each(|_| g.frame(0.25, true));
        assert!(g.is == g.own && g.over.all.is_empty());
    }

    /// As much of the game's own as the picture has in its place is gone, whatever else is to become of it at that time, and all of it comes back. Nothing of that jumps, also
    /// where a change begins while some of it is hidden.
    #[test]
    fn what_the_picture_has_of_its_own_is_hidden() {
        let own = [(SUN_SIZE, 1.5), (SUN_BRIGHT, 256.0), (MOON_SIZE, 1.5), (MOON_BRIGHT, 2.0), (STARS, 1.0), (7, 3.0)];
        let mut g = Game::new(&own);
        let mut last = own.map(|o| o.1);
        let mut frame = |g: &mut Game, sun: f32, moon: f32, stars: f32| {
            hide([sun, moon, stars]);
            g.hidden = GONE.each_ref().map(|gone| f32::from_bits(gone.load(Ordering::Acquire)));
            g.frame(0.02, true);
            for ((is, own), last) in own.iter().map(|o| (g.has(o.0), o.1)).zip(&mut last) {
                assert!((is - *last).abs() < 0.1 * own, "{last} {is}");
                *last = is;
            }
        };
        for i in 0..=50 {
            frame(&mut g, 0.0, 0.0, i as f32 * 0.02);
            if i == 25 {
                g.over.go(&[(STARS, Change::Times(2.0)), (7, Change::To(4.0))], 1.0);
            }
        }
        assert_eq!((g.has(STARS), g.has(SUN_SIZE)), (0.0, 1.5));
        (0..30).for_each(|_| frame(&mut g, 0.0, 0.0, 1.0));
        assert_eq!((g.has(STARS), g.has(7)), (0.0, 4.0));
        (0..=50).for_each(|i| frame(&mut g, i as f32 * 0.02, i as f32 * 0.02, 1.0 - i as f32 * 0.02));
        assert!([(SUN_SIZE, 0.05), (SUN_BRIGHT, 0.0), (MOON_SIZE, 0.05), (MOON_BRIGHT, 0.0), (STARS, 2.0)].iter().all(|(w, v)| (g.has(*w) - v).abs() < 1.0e-6));
        g.over.go(&[], 0.5);
        (0..=50).for_each(|i| frame(&mut g, 1.0 - i as f32 * 0.02, 1.0 - i as f32 * 0.02, 0.0));
        assert!(g.is == g.own && g.over.all.is_empty());
        hide([0.0; 3]);
        // The moon is all but dark before it is any smaller.
        hide([0.0, 0.6, 0.0]);
        assert_eq!(GONE.each_ref().map(|gone| f32::from_bits(gone.load(Ordering::Acquire))), [0.0, 0.0, 0.0, 0.6, 0.0]);
        hide([f32::NAN, 7.0, -1.0]);
        assert_eq!(GONE.each_ref().map(|gone| f32::from_bits(gone.load(Ordering::Acquire))), [0.0, 0.0, 1.0, 1.0, 0.0]);
        hide([0.0; 3]);
    }

    /// Without a number from the game, or to one that is none, it is left as it is.
    #[test]
    fn what_is_no_number_is_left() {
        let mut g = Game::new(&[(1, 1.0)]);
        g.over.go(&[(1, Change::Times(f32::INFINITY))], 0.0);
        g.frame(0.016, true);
        assert_eq!(g.has(1), 1.0);
        assert_eq!(rgb(10, [1.0, 2.0, 3.0], Change::To), [(10, Change::To(1.0)), (11, Change::To(2.0)), (12, Change::To(3.0))]);
    }
}
