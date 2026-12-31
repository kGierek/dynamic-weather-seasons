//! The game's time of day, set from the menu.
//!
//! A time is picked first, by going to the next full or half hour or to the one before ([`pick`]), and nothing changes until it is set ([`set`]). Then
//! the clock runs there as fast as [`settings::CLOCK_SPEED`] says, so the sun, the light and the weather are seen to change, or it jumps. Past midnight
//! the date changes with it, as it does by itself. A clock that jumps over the night is a sleep for the seasons and the snow otherwise
//! ([`crate::weather`]), so they are told that this one is not ([`set_lately`]).
//!
//! A rare weather that needs another hour has it run there in the same way, but as in a time lapse ([`lapse`]).

use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::settings;
use crate::vh::Api;

/// The natives: the hour, the minute and the second, one that sets all three, and one that adds to them and to the date.
const HOURS: u64 = 0x3D4E_6E66_37D3_0DF7;
const MINUTES: u64 = 0x47DC_2440_B1E9_DDCE;
const SECONDS: u64 = 0x9D4A_0F7F_49EF_E541;
const SET: u64 = 0x04D2_1127_C5AD_3A60;
const ADD: u64 = 0x88FE_2CC9_5483_DAE3;

/// So many of its seconds a step goes, and so many there are in a day.
const STEP: i64 = 30 * 60;
const DAY: i64 = 24 * 3600;
/// The jump is seen within this time after it was set.
const SEEN: Duration = Duration::from_secs(1);

/// How many of its seconds go by in a real one while it runs, by [`settings::CLOCK_SPEED`]; none: it jumps.
const SPEEDS: [f64; 5] = [0.0, 7200.0, 1800.0, 720.0, 360.0];
/// It gets as fast within the first of these (s) and slower over the second, but never less than such a part of it.
const STARTS: f64 = 0.5;
const STOPS: f64 = 0.4;
const LEAST: f64 = 0.1;
/// A time lapse takes so long for an hour, and not much longer than so in all, with the time it takes to start and to stop (s): it gets faster over the first of these and slower
/// over the second, at an even rate.
const AN_HOUR: f64 = 0.35;
const ALL: f64 = 5.0;
const LAPSE_STARTS: f64 = 0.8;
const LAPSE_STOPS: f64 = 1.0;
/// No more of its seconds than this at once: 300 are a jump for the title, which then has other people and cars about, and for the ground
/// ([`crate::weather`]). And a frame counts for no longer than this (s).
const AT_ONCE: f64 = 240.0;
const FRAME: f64 = 0.1;
/// It is more of its seconds than this from where it was put a frame ago: something else has set it.
const ELSEWHERE: i64 = 180;

/// The clock on its way.
struct Run {
    /// The second of the day it is at, and the one it goes to. Past midnight they go on and on, or below 0.
    at: f64,
    to: i64,
    /// Which way it goes, since when, and when it was moved last.
    on: bool,
    since: Instant,
    last: Instant,
    /// It is a time lapse, and as fast as this at the most.
    lapse: Option<f64>,
}

impl Run {
    fn new(at: i64, on: bool, now: Instant) -> Self {
        Self { at: at as f64, to: at, on, since: now, last: now, lapse: None }
    }

    /// A time lapse from here, so far on or back.
    fn lapse(at: i64, by: i64, now: Instant) -> Self {
        let moves = ALL - (LAPSE_STARTS + LAPSE_STOPS) / 2.0;
        Self { to: at + by, lapse: Some((3600.0 / AN_HOUR).max(by.abs() as f64 / moves)), ..Self::new(at, by > 0, now) }
    }

    /// It is to go so far as a picked time is from where that was picked. Once round the clock is enough.
    fn turn(&mut self, pick: Pick) {
        // It can have gone on by itself since.
        self.to += pick.to - pick.from - nearest(self.to - pick.from);
        while (self.to as f64 - self.at).abs() > DAY as f64 {
            self.to -= if self.to as f64 > self.at { DAY } else { -DAY };
        }
    }

    /// It goes on to this moment. Whether it is there.
    fn goes_on(&mut self, now: Instant, speed: f64) -> bool {
        let sec = |from: Instant| now.saturating_duration_since(from).as_secs_f64();
        let left = self.to as f64 - self.at;
        if (left > 0.0) != self.on {
            (self.on, self.since) = (left > 0.0, now);
        }
        let (starts, stops) = match self.lapse {
            Some(_) => (LAPSE_STARTS, (left.abs() / (speed * LAPSE_STOPS / 2.0)).sqrt()),
            None => (STARTS, left.abs() / (speed * STOPS)),
        };
        let part = (sec(self.since) / starts + LEAST).min(stops).clamp(LEAST, 1.0);
        let by = (speed * part * sec(self.last).min(FRAME)).min(AT_ONCE);
        self.last = now;
        let there = speed <= 0.0 || left.abs() <= by;
        self.at = if there { self.to as f64 } else { self.at + by.copysign(left) };
        there
    }
}

/// A time picked in the menu, and the one that was there before (s of its day). Past midnight they go on and on, or below 0.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Pick {
    from: i64,
    to: i64,
}

/// The one that is seen in the menu, and the one that is to be set.
static PICK: Mutex<Option<Pick>> = Mutex::new(None);
static ASKED: Mutex<Option<Pick>> = Mutex::new(None);
/// What time it is, or will be once the clock is there (s; less than 0: not known).
static NOW: AtomicI32 = AtomicI32::new(-1);
static SET_AT: Mutex<Option<Instant>> = Mutex::new(None);
static RUN: Mutex<Option<Run>> = Mutex::new(None);
/// How far a time lapse is to go that was asked for.
static LAPSE: Mutex<Option<i64>> = Mutex::new(None);

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Picks the time so many steps further, or back. Once round the clock is enough, and the time that is there is none that is picked.
pub(crate) fn pick(by: i32) {
    let now = i64::from(NOW.load(Ordering::Acquire));
    if now < 0 {
        return;
    }
    let mut pick = lock(&PICK);
    let Pick { from, to } = pick.unwrap_or(Pick { from: now, to: now });
    let to = stepped(to, by);
    let to = if (to - from).abs() > DAY { to - DAY * (to - from).signum() } else { to };
    *pick = Some(Pick { from, to }).filter(|_| nearest(to - from).abs() >= 60);
}

/// The clock is to go to the time that was picked.
pub(crate) fn set() {
    if let Some(pick) = lock(&PICK).take() {
        NOW.store(pick.to.rem_euclid(DAY) as i32, Ordering::Release);
        *lock(&ASKED) = Some(pick);
    }
}

/// Has the clock run on, or back, by so many seconds of its own as in a time lapse, whatever [`settings::CLOCK_SPEED`] says and wherever else it was on its way to.
pub(crate) fn lapse(by: i64) {
    *lock(&LAPSE) = Some(by).filter(|by| by.abs() >= 60);
}

/// The lapse that is on, if one is: how far it still has to go from here (s of the clock).
pub(crate) fn lapses() -> Option<i64> {
    lock(&LAPSE).or_else(|| lock(&RUN).as_ref().filter(|r| r.lapse.is_some()).map(|r| r.to - r.at as i64))
}

/// It turns out to have so far still to go. It never turns round for that, but stops.
pub(crate) fn lapses_on(by: i64) {
    if let Some(r) = lock(&RUN).as_mut().filter(|r| r.lapse.is_some()) {
        r.to = r.at as i64 + if r.on { by.max(0) } else { by.min(0) };
    }
}

/// A time lapse stops where it is. A time that was set in the menu is still gone to.
pub(crate) fn rest() {
    *lock(&LAPSE) = None;
    lock(&RUN).take_if(|r| r.lapse.is_some());
}

/// What hour of the day it is now (0 to 24), also while the clock runs; none: that is not known.
pub(crate) fn hour() -> Option<f32> {
    let at = lock(&RUN).as_ref().map_or(i64::from(NOW.load(Ordering::Acquire)), |r| (r.at as i64).rem_euclid(DAY));
    (at >= 0).then(|| at as f32 / 3600.0)
}

/// The time of day while the menu is open, as "17:30": the one that was set while the clock runs there, but the one that it is in a time lapse.
pub(crate) fn says() -> Option<String> {
    let now = NOW.load(Ordering::Acquire);
    (now >= 0).then(|| told(now.into()))
}

/// The time that is picked and not set yet, told in the same way.
pub(crate) fn picked() -> Option<String> {
    lock(&PICK).map(|pick| told(pick.to))
}

/// Whether the clock was set from here a moment ago, or runs.
pub(crate) fn set_lately() -> bool {
    lock(&SET_AT).is_some_and(|at| at.elapsed() < SEEN)
}

fn told(sec: i64) -> String {
    format!("{:02}:{:02}", sec.rem_euclid(DAY) / 3600, sec.rem_euclid(3600) / 60)
}

/// The full or half hour so many steps from `now`, of which only the minute counts, as it is told.
fn stepped(now: i64, by: i32) -> i64 {
    let now = now.div_euclid(60) * 60;
    let from = if by > 0 { now.div_euclid(STEP) } else { (now + STEP - 1).div_euclid(STEP) };
    (from + i64::from(by)) * STEP
}

/// So many seconds on or back, whichever is less, between two times of day that are `by` apart.
fn nearest(by: i64) -> i64 {
    (by + DAY / 2).rem_euclid(DAY) - DAY / 2
}

/// Each frame, from the script. `open`: the menu is; `picks`: the time of day is selected in it. Otherwise nothing stays picked.
pub(crate) fn frame(api: &Api, open: bool, picks: bool) {
    if !picks {
        *lock(&PICK) = None;
    }
    frame_at(api, open, Instant::now());
}

fn frame_at(api: &Api, open: bool, now: Instant) {
    let (asked, lapse) = (lock(&ASKED).take(), lock(&LAPSE).take());
    let mut run = lock(&RUN);
    if (!open && asked.is_none() && lapse.is_none() && run.is_none()) || ![HOURS, MINUTES, SECONDS, SET].iter().all(|id| api.has_native(*id)) {
        return;
    }
    let read = |id: u64, of: u32| i64::from(api.native(id, &[]) as u32 % of);
    let is = read(HOURS, 24) * 3600 + read(MINUTES, 60) * 60 + read(SECONDS, 60);
    if let Some(r) = run.take_if(|r| nearest(r.at as i64 - is).abs() > ELSEWHERE) {
        tracing::info!("clock: something else has set it on its way to {}: it is {}", told(r.to), told(is));
    }
    if let Some(by) = lapse {
        *run = Some(Run::lapse(is, by, now));
    }
    if let Some(pick) = asked {
        // Whoever sets the time has it, also in a lapse.
        run.take_if(|r| r.lapse.is_some());
        run.get_or_insert_with(|| Run::new(is, pick.to > pick.from, now)).turn(pick);
    }
    let Some(r) = run.as_mut() else { return NOW.store(is as i32, Ordering::Release) };
    let was = r.at.floor() as i64;
    let speed = r.lapse.unwrap_or(SPEEDS[usize::from(settings::value(settings::CLOCK_SPEED)).min(SPEEDS.len() - 1)]);
    let there = r.goes_on(now, speed);
    // It has gone on by itself since it was put there, and maybe past midnight.
    let to = is + nearest(was - is) + r.at.floor() as i64 - was;
    if !(0..DAY).contains(&to) && api.has_native(ADD) {
        api.native(ADD, &[0, 0, u64::from((to - is) as i32 as u32)]);
    }
    // That one leaves the title's own count of the minute as it was, so the clock is set after it too.
    let sec = to.rem_euclid(DAY) as u64;
    api.native(SET, &[sec / 3600, sec / 60 % 60, sec % 60, 0]);
    *lock(&SET_AT) = Some(now);
    let shows = if r.lapse.is_some() { r.at as i64 } else { r.to };
    NOW.store(shows.rem_euclid(DAY) as i32, Ordering::Release);
    if there {
        tracing::info!("clock: set to {}", told(r.to));
        *run = None;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::vh::fake;

    const HOUR: i64 = 3600;

    /// As if the menu had set the clock a moment ago, or not.
    pub(crate) fn pretend_set(on: bool) {
        *lock(&SET_AT) = on.then(Instant::now);
    }

    /// As if it were so many seconds after midnight (none: not known), with nothing picked.
    pub(crate) fn pretend(now: Option<i32>) {
        NOW.store(now.unwrap_or(-1), Ordering::Release);
        (*lock(&PICK), *lock(&ASKED), *lock(&LAPSE)) = (None, None, None);
    }

    /// The time that is to be set, told.
    pub(crate) fn asked() -> Option<String> {
        lock(&ASKED).map(|pick| told(pick.to))
    }

    /// The title's clock from this second on (of a day that begins at 0), in frames of so many ms, till nothing of ours moves it any more or `each` has seen enough: what it was at
    /// after each of them. `each` is what the script does besides.
    pub(crate) fn frames(from: i64, ms: u64, each: impl FnMut(&Api, i64) -> bool) -> Vec<i64> {
        frames_while(from, ms, || false, each)
    }

    /// The same, and it also goes on as long as `waits` says that the clock is still to be moved.
    pub(crate) fn frames_while(from: i64, ms: u64, waits: impl Fn() -> bool, mut each: impl FnMut(&Api, i64) -> bool) -> Vec<i64> {
        let (api, mut now) = (title::api(), Instant::now());
        (*lock(&RUN), *lock(&SET_AT)) = (None, None);
        pretend(None);
        title::AT.set(from);
        frame_at(&api, true, now);
        let mut all = vec![from];
        while each(&api, title::AT.get()) && (all.len() < 3 || waits() || lock(&RUN).is_some() || lock(&LAPSE).is_some()) {
            // By itself it goes on too.
            title::AT.set(title::AT.get() + i64::from(all.len() % 2 == 0));
            now += Duration::from_millis(ms);
            frame_at(&api, false, now);
            all.push(title::AT.get());
            assert!(all.len() < 100_000);
        }
        all
    }

    /// As if somebody else had set the title's clock.
    pub(crate) fn anothers(at: i64) {
        title::AT.set(at);
    }

    /// The title from this second on, for a test that leads it and the script frame by frame ([`script`]), with nothing of ours that moves its clock.
    pub(crate) fn begins(at: i64) -> Api {
        (*lock(&RUN), *lock(&SET_AT)) = (None, None);
        pretend(None);
        title::AT.set(at);
        title::OTHER.set((0, 0));
        title::api()
    }

    /// What a frame of the script does with the clock. `open`: the menu is.
    pub(crate) fn script(api: &Api, open: bool, now: Instant) {
        frame_at(api, open, now);
    }

    /// The title's clock, and whether nothing of ours moves it or is to.
    pub(crate) fn is() -> (i64, bool) {
        (title::AT.get(), lock(&RUN).is_none() && lock(&LAPSE).is_none() && lock(&ASKED).is_none())
    }

    /// The last native that was called and is none of the clock's, and its first number.
    pub(crate) fn other() -> (u64, i32) {
        title::OTHER.get()
    }

    #[test]
    fn a_press_goes_to_a_full_or_half_hour() {
        let at = |h: i64, m: i64| h * HOUR + m * 60;
        for (now, by, to) in [
            (at(17, 47), 1, at(18, 0)), (at(17, 47), -1, at(17, 30)), (at(18, 0), 1, at(18, 30)), (at(18, 0), -1, at(17, 30)), (at(18, 0), 3, at(19, 30)),
            (at(18, 0) + 59, -1, at(17, 30)), (at(18, 1), -1, at(18, 0)), (at(23, 30), 1, at(24, 0)), (at(23, 59) + 59, 1, at(24, 0)), (0, -1, -STEP), (at(0, 10), -1, 0), (at(0, 10), -2, -STEP),
        ] {
            assert_eq!(stepped(now, by), to, "{now} {by}");
        }
        assert_eq!([nearest(at(23, 59) - at(0, 1)), nearest(at(0, 1) - at(23, 59)), nearest(at(8, 0) - at(6, 0)), nearest(0)], [-120, 120, 2 * HOUR, 0]);
        assert_eq!([told(at(17, 30)), told(at(24, 5)), told(-STEP), told(59)], ["17:30", "00:05", "23:30", "00:00"]);
        // Once round the clock is enough, from wherever it is on its way.
        let mut r = Run::new(at(12, 10), true, Instant::now());
        for (from, to, goes) in [(at(12, 10), at(18, 0), at(18, 0)), (at(18, 0), at(18, 0) - 15 * HOUR, at(3, 0)), (at(3, 0), at(3, 0) - 16 * HOUR, at(11, 0))] {
            r.turn(Pick { from, to });
            assert_eq!(r.to, goes);
        }
    }

    /// Nothing is set while a time is picked, and none stays picked once another row is selected.
    #[test]
    fn a_time_is_picked_before_it_is_set() {
        let _one = settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        settings::choose(settings::CLOCK_SPEED, 0);
        let (api, at) = (title::api(), |h: i64, m: i64| 100 * DAY + h * HOUR + m * 60);
        let is = || (says().unwrap(), picked());
        let go_on = |to: i64, picks: bool| (title::AT.set(to), frame(&api, true, picks)).1;
        pretend(None);
        pick(1);
        assert_eq!((says(), picked()), (None, None), "it is not known yet");
        go_on(at(17, 47), true);
        for (by, to) in [(1, "18:00"), (1, "18:30"), (-2, "17:30"), (-1, "17:00"), (15, "00:30"), (32, "16:30"), (3, "18:00"), (-1, "17:30")] {
            pick(by);
            go_on(at(17, 47), true);
            assert_eq!((is(), title::AT.get()), (("17:47".into(), Some(to.into())), at(17, 47)));
        }
        go_on(at(17, 47), false);
        assert_eq!(is(), ("17:47".into(), None));
        set();
        go_on(at(17, 47), true);
        assert_eq!((is(), title::AT.get()), (("17:47".into(), None), at(17, 47)), "nothing was picked");
        // Back at the time that is there, none is.
        go_on(at(18, 0), true);
        for by in [1, -1, 48] {
            pick(by);
            assert_eq!(picked().is_some(), by == 1);
        }
        // By itself the clock goes on meanwhile, past what was picked and past midnight too.
        for (from, by, later, to) in [
            (at(17, 47), 1, at(17, 49), at(18, 0)), (at(17, 47), 1, at(18, 2), at(18, 0)), (at(17, 47), -1, at(17, 49), at(17, 30)),
            (at(23, 59), 1, at(24, 1), at(24, 0)), (at(23, 59), -1, at(24, 1), at(23, 30)), (at(0, 10), -1, at(0, 40), at(0, 0)), (at(12, 0), 47, at(12, 1), at(35, 30)),
        ] {
            go_on(from, true);
            pick(by);
            go_on(later, true);
            set();
            go_on(later, true);
            assert_eq!((title::AT.get(), is()), (to, (told(to), None)), "{from} {by} {later}");
        }
        settings::reset();
        pretend(None);
    }

    /// Runs from here to there in frames of so many ms: how long that takes (s), and the times it was at.
    fn run(from: i64, to: i64, speed: f64, frame: u64) -> (f64, Vec<f64>) {
        let start = Instant::now();
        let mut r = Run { to, ..Run::new(from, to > from, start) };
        let mut all = vec![r.at];
        for i in 1..100_000u64 {
            let there = r.goes_on(start + Duration::from_millis(i * frame), speed);
            all.push(r.at);
            if there {
                return ((i * frame) as f64 / 1000.0, all);
            }
        }
        panic!("never there");
    }

    /// An hour takes as long as the menu says, and a bit more for the start and the stop; it goes one way only and ends where it should.
    #[test]
    fn the_clock_runs_to_the_time_that_was_chosen() {
        for (speed, hour) in [(SPEEDS[1], 0.5), (SPEEDS[2], 2.0), (SPEEDS[3], 5.0), (SPEEDS[4], 10.0)] {
            for (from, hours) in [(12 * HOUR, 6), (12 * HOUR + STEP, -6), (22 * HOUR, 6), (HOUR, -6)] {
                let to = from + hours * HOUR;
                for frame in [7, 16, 33] {
                    let (took, all) = run(from, to, speed, frame);
                    assert!((0.0..1.6).contains(&(took - 6.0 * hour)), "{speed} {from} {to} {frame}: {took}");
                    assert!(all.windows(2).all(|w| (w[1] - w[0]) * hours as f64 > 0.0 && (w[1] - w[0]).abs() <= AT_ONCE) && all[all.len() - 1] == to as f64);
                    // Slowly at first and at last.
                    let by = |i: usize| (all[i + 1] - all[i]).abs();
                    let usual = by(all.len() / 2);
                    assert!(by(0) < usual * 0.3 && by(all.len() - 3) < usual * 0.5, "{speed} {frame}: {} {usual} {}", by(0), by(all.len() - 3));
                }
            }
        }
        // A frame that took long is no jump. None of these: it is there at once.
        assert!(run(10 * HOUR, 20 * HOUR, SPEEDS[1], 900).1.windows(2).all(|w| w[1] - w[0] <= AT_ONCE));
        assert_eq!(run(10 * HOUR, 20 * HOUR, SPEEDS[0], 16).1, [36_000.0, 72_000.0]);
        assert_eq!(settings::CHOICES[settings::CLOCK_SPEED].choices.len(), SPEEDS.len());
    }

    /// Another time chosen on the way: it goes there, and turns round slowly if that is behind it.
    #[test]
    fn it_turns_round_on_the_way() {
        let start = Instant::now();
        let mut r = Run { to: 15 * HOUR, ..Run::new(10 * HOUR, true, start) };
        let go = |r: &mut Run, from: u64, n: u64| {
            let at = |i| {
                r.goes_on(start + Duration::from_millis(i * 16), SPEEDS[2]);
                r.at
            };
            (from..from + n).map(at).collect::<Vec<_>>()
        };
        let on = go(&mut r, 1, 200);
        r.to = 10 * HOUR + STEP;
        let back = go(&mut r, 201, 300);
        assert!(on.is_sorted() && on[199] > 11.0 * HOUR as f64 && back.iter().rev().is_sorted() && back[299] == (10 * HOUR + STEP) as f64);
        assert!(on[199] - back[0] < (on[199] - on[198]) * 0.3);
    }

    /// The title's clock, in seconds since some day began. As the title does it, setting it leaves the day as it is, and adding to it does not.
    mod title {
        use super::*;
        use std::cell::{Cell, RefCell};

        thread_local! {
            pub static AT: Cell<i64> = const { Cell::new(0) };
            /// The most it was moved by at once.
            pub static MOST: Cell<i64> = const { Cell::new(0) };
            pub static OTHER: Cell<(u64, i32)> = const { Cell::new((0, 0)) };
            static CALL: RefCell<(u64, Vec<i32>)> = const { RefCell::new((0, Vec::new())) };
            static ANSWER: Cell<u64> = const { Cell::new(0) };
        }

        unsafe extern "C" fn init(id: u64) {
            CALL.set((id, Vec::new()));
        }
        unsafe extern "C" fn push(cell: u64) {
            CALL.with_borrow_mut(|c| c.1.push(cell as i32));
        }
        unsafe extern "C" fn call() -> *const u64 {
            let (id, cells) = CALL.take();
            let is = AT.get();
            let sec = is.rem_euclid(DAY);
            let all = || i64::from(cells[0]) * HOUR + i64::from(cells[1]) * 60 + i64::from(cells[2]);
            match id {
                HOURS => ANSWER.set((sec / HOUR) as u64),
                MINUTES => ANSWER.set((sec / 60 % 60) as u64),
                SECONDS => ANSWER.set((sec % 60) as u64),
                SET => AT.set(is - sec + all()),
                ADD => AT.set(is + all()),
                _ => OTHER.set((id, cells[0])),
            }
            MOST.set(MOST.get().max((AT.get() - is).abs()));
            ANSWER.with(Cell::as_ptr)
        }
        unsafe extern "C" fn has(_: u64) -> i32 {
            1
        }

        pub fn api() -> Api {
            fake::with_natives((init, push, call, has))
        }
    }

    /// The date goes past midnight with the clock, there and back, and nothing of it is a jump for the title.
    #[test]
    fn midnight_is_the_next_day() {
        let _one = settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        let (api, day, mut now) = (title::api(), 100 * DAY, Instant::now());
        let runs = || RUN.lock().unwrap().is_some();
        for speed in 0..SPEEDS.len() as u8 {
            settings::choose(settings::CLOCK_SPEED, speed);
            title::AT.set(day + 22 * HOUR + 7);
            title::MOST.set(0);
            frame_at(&api, true, now);
            for (by, to) in [(4, day + DAY), (3, day + DAY + 3 * STEP), (-3, day + DAY), (-4, day + 22 * HOUR), (-44, day), (-1, day - STEP), (1, day)] {
                (pick(by), set()).0;
                for i in 1.. {
                    // By itself it goes on too.
                    title::AT.set(title::AT.get() + i % 2);
                    now += Duration::from_millis(16);
                    frame_at(&api, false, now);
                    assert!(set_lately() && i < 100_000);
                    if !runs() {
                        break;
                    }
                }
                assert_eq!((title::AT.get(), says()), (to, Some(told(to))), "{speed} {by}");
            }
            assert!((title::MOST.get() < 300) == (speed > 0), "{speed}: {}", title::MOST.get());
        }
        // Somebody else sets it: then it stays there.
        (pick(6), set()).0;
        frame_at(&api, false, now);
        assert!(runs() && says().as_deref() == Some("03:00"));
        title::AT.set(day + 5 * HOUR);
        frame_at(&api, true, now);
        assert!(!runs() && title::AT.get() == day + 5 * HOUR && says().as_deref() == Some("05:00"));
        // The menu is closed and it goes nowhere: nothing is asked.
        title::AT.set(day);
        frame_at(&api, false, now);
        assert_eq!(says().as_deref(), Some("05:00"));
    }
}
