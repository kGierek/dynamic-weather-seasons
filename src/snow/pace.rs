//! How long the snow's threads take for each thing they do in a round, for the log. A picture that comes late shows tracks and the snow on vehicles where they are no
//! longer, and only the processor's time tells whether a thread had too much to do or was kept from doing it: both look alike from outside.
//!
//! Each thread tells of itself: what it begins with ([`to`]), and when a round begins, one go through all of it ([`round`]).

use std::cell::RefCell;
use std::time::{Duration, Instant};

/// This often it is said (s), with so many of those that took the most.
const SAYS: Duration = Duration::from_secs(60);
const MOST: usize = 7;
/// A thread that has nothing to do sleeps for less than this between two rounds: that is not late.
const IDLE: Duration = Duration::from_millis(400);

/// What a thread did since that was last said.
struct Pace {
    /// What it does now, and since when.
    now: Option<(&'static str, Instant)>,
    /// How long each took, in all and at most, and how often.
    all: Vec<(&'static str, [Duration; 2], u32)>,
    rounds: u32,
    /// When the last round began, how far two of them were apart at most, and what took the most of the time between those.
    began: Option<Instant>,
    apart: (Duration, &'static str),
    longest: (Duration, &'static str),
    since: Option<(Instant, Duration)>,
}

thread_local! {
    static PACE: RefCell<Pace> = const {
        RefCell::new(Pace { now: None, all: Vec::new(), rounds: 0, began: None, apart: (Duration::ZERO, ""), longest: (Duration::ZERO, ""), since: None })
    };
}

impl Pace {
    fn to(&mut self, what: &'static str, at: Instant) {
        let Some((was, from)) = self.now.replace((what, at)) else { return };
        let took = at.saturating_duration_since(from);
        self.longest = self.longest.max((took, was));
        match self.all.iter_mut().find(|a| a.0 == was) {
            Some((_, [all, most], n)) => (*all, *most, *n) = (*all + took, took.max(*most), *n + 1),
            None => self.all.push((was, [took; 2], 1)),
        }
    }

    /// A round begins. What is to be said, now and then, if two rounds were as far apart as `late`; `worked`: how much of the processor's time this thread had so far.
    fn round(&mut self, at: Instant, late: Duration, worked: impl Fn() -> Duration) -> Option<String> {
        self.to("the rest", at);
        self.rounds += 1;
        let (longest, last) = (std::mem::replace(&mut self.longest, (Duration::ZERO, "")), self.began.replace(at));
        if let Some(apart) = last.map(|last| at.saturating_duration_since(last)).filter(|a| longest.1 != SLEEPS || *a >= IDLE) {
            self.apart = self.apart.max((apart, longest.1));
        }
        let (since, had) = *self.since.get_or_insert_with(|| (at, worked()));
        let passed = at.saturating_duration_since(since);
        if passed < SAYS {
            return None;
        }
        let ms = |d: Duration| format!("{:.0}", d.as_secs_f32() * 1000.0);
        let mut all = std::mem::take(&mut self.all);
        all.retain(|a| a.0 != SLEEPS);
        all.sort_by(|a, b| b.1[0].cmp(&a.1[0]));
        let mut most: Vec<_> = all.iter().take(MOST).copied().collect();
        // One that seldom takes long is not among those that take the most in all.
        all.sort_by(|a, b| b.1[1].cmp(&a.1[1]));
        most.extend(all.iter().take(3).filter(|a| !most.iter().any(|m| m.0 == a.0)).copied().collect::<Vec<_>>());
        let each: Vec<String> = most.iter().map(|(what, [all, most], n)| format!("{what} {}/{} ({n})", ms(*all), ms(*most))).collect();
        let (rounds, apart, its) = (std::mem::take(&mut self.rounds), std::mem::replace(&mut self.apart, (Duration::ZERO, "")), worked());
        self.since = Some((at, its));
        (apart.0 >= late).then(|| {
            format!(
                "{rounds} rounds in {:.0} s, at most {} ms apart (by {}), {} ms of the processor's time; what took how long, in all and at most (ms, how often): {}",
                passed.as_secs_f32(), ms(apart.0), apart.1, ms(its.saturating_sub(had)), each.join(", ")
            )
        })
    }
}

/// What it does while it does nothing.
pub(super) const SLEEPS: &str = "sleep";

/// This thread goes on with that.
pub(super) fn to(what: &'static str) {
    PACE.with_borrow_mut(|p| p.to(what, Instant::now()));
}

/// This thread begins a round. `who` it is in the log, where nothing is said while no two rounds are so far apart (ms).
pub(super) fn round(who: &str, late: u64) {
    if let Some(says) = PACE.with_borrow_mut(|p| p.round(Instant::now(), Duration::from_millis(late), worked)) {
        tracing::info!("snow: {who}: {says}");
    }
}

/// How much of the processor's time this thread had so far.
#[cfg(windows)]
fn worked() -> Duration {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
    let mut times = [FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 }; 4];
    let [a, b, system, own] = &mut times;
    // SAFETY: this thread's own handle, and four places for what it says.
    if unsafe { GetThreadTimes(GetCurrentThread(), a, b, system, own) } == 0 {
        return Duration::ZERO;
    }
    // (In steps of 100 ns.)
    let of = |t: &FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
    Duration::from_nanos((of(&times[2]) + of(&times[3])) * 100)
}

#[cfg(not(windows))]
fn worked() -> Duration {
    Duration::ZERO
}

/// Which threads a thread of the snow comes before while the processor has not enough time for all of them.
#[derive(Clone, Copy)]
pub(super) enum Comes {
    /// The worker, before nearly all: the game keeps all of the processor busy where much is new, and a worker that waits its turn shows the ground of some seconds
    /// ago. It sleeps most of the time.
    First,
    /// Those that make what is soon to be seen, before those that load.
    Soon,
    /// What takes long and is not needed at once, as any other thread.
    InTurn,
}

/// This thread is one of these from now on.
pub(super) fn comes(when: Comes) {
    // (THREAD_PRIORITY_HIGHEST, THREAD_PRIORITY_ABOVE_NORMAL and THREAD_PRIORITY_NORMAL)
    let to = match when {
        Comes::First => 2,
        Comes::Soon => 1,
        Comes::InTurn => 0,
    };
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority};
        // SAFETY: it is this thread's own handle, which needs no closing.
        if unsafe { SetThreadPriority(GetCurrentThread(), to) } == 0 {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| tracing::warn!("snow: a thread keeps its priority, {to} was asked for"));
        }
    }
    #[cfg(not(windows))]
    let _: i32 = to;
}

/// Does something on one of the threads of [`Comes::Soon`], in its turn if it is `long`.
pub(super) fn soon<T>(long: bool, what: impl FnOnce() -> T) -> T {
    comes(if long { Comes::InTurn } else { Comes::Soon });
    let out = what();
    comes(Comes::Soon);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each thing has its time, a long wait is said with what held it up, and nothing is said while all goes as it should.
    #[test]
    fn it_says_what_held_it_up() {
        let mut p = Pace { now: None, all: Vec::new(), rounds: 0, began: None, apart: (Duration::ZERO, ""), longest: (Duration::ZERO, ""), since: None };
        let (start, mut at) = (Instant::now(), 0u64);
        let ms = |at: u64| start + Duration::from_millis(at);
        let mut says = Vec::new();
        for i in 0..14_000u32 {
            says.extend(p.round(ms(at), Duration::from_millis(100), || Duration::from_millis(u64::from(i))).map(|s| (at / 1000, s)));
            p.to("wheels", ms(at));
            at += 2;
            p.to("made", ms(at));
            // In the second minute it had to wait once.
            at += if i == 5000 { 1900 } else { 3 };
            p.to(SLEEPS, ms(at));
            at += 7;
        }
        assert_eq!(says.len(), 1, "{says:?}");
        let (when, text) = &says[0];
        assert!((119..=122).contains(when) && text.contains("at most 1909 ms apart (by made)"), "{when} {text}");
        assert!(text.contains("made 16") && text.contains("/1900 (") && text.contains("wheels 9") && text.contains("/2 (") && !text.contains(SLEEPS), "{text}");
        // With nothing to do it sleeps for longer.
        let mut idle = Pace { now: None, all: Vec::new(), rounds: 0, began: None, apart: (Duration::ZERO, ""), longest: (Duration::ZERO, ""), since: None };
        for i in 0..1000 {
            assert_eq!(idle.round(ms(i * 250), Duration::from_millis(100), || Duration::ZERO), None);
            idle.to(SLEEPS, ms(i * 250));
        }
    }
}
