//! The game goes on slower while the menu is open, if the menu is set to that.
//!
//! The game has one number for how fast it goes, and slows itself down by it, too: for Focus and the weapon wheel. So it is
//! slowed only from its ordinary speed, and set back only from the speed that was set here. What anybody else sets
//! meanwhile stays; once that is over and the speed set here is there again, it is set back as if nothing had been.
//!
//! It goes over from one speed to another within a moment: a jump would throw off whoever drives with the menu open. For
//! the same reason it stays slow where a weather is picked to be seen. That weather comes in by the clock on the wall in
//! any case. And what falls of it falls as many times as fast then as the game is slower ([`Falls`]), so it is seen as
//! it is.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::Instant;

use crate::settings;
use crate::vh::Api;

/// The natives: how fast the game goes (1: as ever), and one that sets it.
const SPEED: u64 = 0xAC6F_A543_38A2_1472;
const SET_SPEED: u64 = 0xAF7A_B7A9_697D_509F;

const ORDINARY: f32 = 1.0;
/// For each choice in the menu; the first leaves the game alone.
const SPEEDS: [f32; 5] = [ORDINARY, 0.75, 0.5, 0.25, 0.1];
/// How long it takes to a tenth of a speed, and from there back (s). A frame counts for no more than the last.
const SLOWS_IN: f32 = 0.3;
const BACK_IN: f32 = 0.6;
const FRAME: f32 = 0.1;

fn same(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.0001
}

/// What a speed on its way `to` another one is after so many seconds more.
fn toward(is: f32, to: f32, passed: f32) -> f32 {
    let next = if to < is { (is * 0.1f32.powf(passed / SLOWS_IN)).max(to) } else { (is * 10.0f32.powf(passed / BACK_IN)).min(to) };
    if same(next, to) { to } else { next }
}

/// The speed set here last, until the game goes at its ordinary one again.
struct Slowed(Option<f32>);

impl Slowed {
    /// The speed to set, if any: the game goes at `is`, and is to go at `to` (none: as ever). So many seconds have
    /// `passed` since the last frame.
    fn step(&mut self, is: f32, to: Option<f32>, passed: f32) -> Option<f32> {
        match self.0 {
            // Somebody else has another one on.
            Some(ours) if !same(is, ours) && !same(is, ORDINARY) => return None,
            None if !same(is, ORDINARY) => return None,
            _ => (),
        }
        let to = to.unwrap_or(ORDINARY);
        if same(is, to) {
            self.0 = self.0.filter(|_| to != ORDINARY);
            return None;
        }
        let set = toward(is, to, passed);
        self.0 = Some(set).filter(|set| *set != ORDINARY);
        Some(set)
    }
}

/// How rain and snow fall while the game is slowed from here and a weather is picked to be seen.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Falls {
    /// So many times as fast as by the game's own speed.
    pub(crate) times: f32,
    /// The game draws drops wider and shorter the slower it goes. This much of that is taken back (0: nothing, 1: all).
    pub(crate) ever: f32,
}

impl Falls {
    pub(crate) const PLAIN: Falls = Falls { times: 1.0, ever: 0.0 };

    /// For a game that goes at a speed set here (none: at another one), where they are to fall as at `rain`.
    fn of(goes: Option<f32>, rain: f32) -> Falls {
        match goes {
            Some(goes) if goes < rain && !same(goes, rain) => Falls { times: rain / goes, ever: (rain - goes) / (ORDINARY - goes) },
            _ => Falls::PLAIN,
        }
    }

    const fn packed(self) -> u64 {
        (self.times.to_bits() as u64) << 32 | self.ever.to_bits() as u64
    }
}

impl Default for Falls {
    fn default() -> Falls {
        Falls::PLAIN
    }
}

struct State {
    slowed: Slowed,
    last: Option<Instant>,
    /// The speed of the game at which rain and snow would fall by themselves as they are to.
    rain: f32,
}

static STATE: Mutex<State> = Mutex::new(State { slowed: Slowed(None), last: None, rain: ORDINARY });
static FALLS: AtomicU64 = AtomicU64::new(Falls::PLAIN.packed());
/// See [`speed`] (the bits).
static GOES: AtomicU32 = AtomicU32::new(ORDINARY.to_bits());

pub(crate) fn falls() -> Falls {
    let is = FALLS.load(Ordering::Acquire);
    Falls { times: f32::from_bits((is >> 32) as u32), ever: f32::from_bits(is as u32) }
}

/// How fast the game goes while it is slowed from here, 1 while it is not: for what lasts as long as something of the game's.
pub(crate) fn speed() -> f32 {
    f32::from_bits(GOES.load(Ordering::Acquire))
}

/// As if the game were slowed to this speed from here (none: it is not), with rain and snow to fall as at `rain`.
#[cfg(test)]
pub(crate) fn pretend(goes: Option<f32>, rain: f32) {
    GOES.store(goes.unwrap_or(ORDINARY).to_bits(), Ordering::Release);
    FALLS.store(Falls::of(goes, rain).packed(), Ordering::Release);
}

/// Each frame, from the script. `open`: the menu is; `weather`: at a page where one is picked to be seen.
pub(crate) fn frame(api: &Api, open: bool, weather: bool) {
    let to = SPEEDS.get(usize::from(settings::value(settings::MENU_SLOW))).copied().filter(|to| open && *to < ORDINARY);
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let State { slowed, last, rain } = &mut *state;
    let passed = last.replace(Instant::now()).map_or(0.0, |last| last.elapsed().as_secs_f32().min(FRAME));
    *rain = toward(*rain, to.filter(|_| !weather).unwrap_or(ORDINARY), passed);
    let mut goes = None;
    if (to.is_some() || slowed.0.is_some()) && api.has_native(SPEED) && api.has_native(SET_SPEED) {
        let is = f32::from_bits(api.native(SPEED, &[]) as u32);
        let set = slowed.step(is, to, passed);
        if let Some(to) = set {
            api.native(SET_SPEED, &[u64::from(to.to_bits())]);
        }
        goes = slowed.0.filter(|ours| same(*ours, set.unwrap_or(is)));
    }
    GOES.store(goes.unwrap_or(ORDINARY).to_bits(), Ordering::Release);
    FALLS.store(Falls::of(goes, *rain).packed(), Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A game that goes as fast as it is told, and the speeds it was told: long after one another.
    fn goes(slowed: &mut Slowed, is: &mut f32, to: Option<f32>) -> Option<f32> {
        let set = slowed.step(*is, to, 10.0);
        set.into_iter().for_each(|to| *is = to);
        set
    }

    #[test]
    fn the_game_is_slowed_and_set_back() {
        let (mut s, mut is) = (Slowed(None), 1.0);
        assert_eq!(goes(&mut s, &mut is, None), None, "the menu is closed");
        assert_eq!((goes(&mut s, &mut is, Some(0.1)), goes(&mut s, &mut is, Some(0.1))), (Some(0.1), None), "once");
        assert_eq!(goes(&mut s, &mut is, Some(0.5)), Some(0.5), "another choice in the menu");
        assert_eq!((goes(&mut s, &mut is, None), goes(&mut s, &mut is, None), is, s.0), (Some(1.0), None, 1.0, None));
    }

    /// It goes there and back without a jolt, at any number of frames in a second, and ends where it is to.
    #[test]
    fn it_goes_over_within_a_moment() {
        for (slow, fps) in SPEEDS[1..].iter().flat_map(|slow| [15.0, 60.0, 240.0, 1000.0f32].map(|fps| (*slow, fps))) {
            let (mut s, mut is) = (Slowed(None), 1.0f32);
            for (to, within) in [(Some(slow), SLOWS_IN), (None, BACK_IN)] {
                let (mut frames, mut all) = (0, vec![is]);
                while let Some(set) = s.step(is, to, 1.0 / fps) {
                    (is, frames) = (set, frames + 1);
                    all.push(set);
                    assert!(frames < 10_000, "{slow} {fps}");
                }
                assert_eq!((is, s.0), (to.unwrap_or(1.0), to));
                assert!(frames as f32 / fps <= within * -slow.log10() + 1.01 / fps, "{slow} {fps}: {frames}");
                let most = 10.0f32.powf(1.0 / fps / within) + 0.001;
                assert!(all.windows(2).all(|w| (w[0] / w[1]).max(w[1] / w[0]) <= most), "{slow} {fps}: {all:?}");
            }
        }
        // Closed before it is all slow, and opened again before it is as ever.
        let (mut s, mut is) = (Slowed(None), 1.0f32);
        for to in [Some(0.1), None, Some(0.1), None].into_iter().flat_map(|to| [to; 5]) {
            is = s.step(is, to, 0.02).unwrap_or(is);
            assert!((0.1..=1.0).contains(&is) && s.0.is_none_or(|ours| ours == is));
        }
        assert_eq!((goes(&mut s, &mut is, None), is, s.0), (Some(1.0), 1.0, None));
    }

    /// Where a weather is picked rain falls as ever, however slow the game goes and gets there. At the menu's other pages it
    /// is as slow as the game.
    #[test]
    fn a_picked_weather_falls_as_ever() {
        for (slow, fps) in SPEEDS[1..].iter().flat_map(|slow| [30.0, 60.0, 144.0f32].map(|fps| (*slow, fps))) {
            let (mut s, mut is, mut rain) = (Slowed(None), 1.0f32, 1.0f32);
            // How fast rain falls to look at, and how much of a drop's look is that of slow motion.
            let mut go = |open: bool, weather: bool, frames: usize| -> Vec<[f32; 2]> {
                (0..frames).map(|_| {
                    let to = Some(slow).filter(|_| open);
                    rain = toward(rain, to.filter(|_| !weather).unwrap_or(1.0), 1.0 / fps);
                    is = s.step(is, to, 1.0 / fps).unwrap_or(is);
                    let falls = Falls::of(s.0.filter(|ours| same(*ours, is)), rain);
                    assert!(falls.times >= 1.0 && (0.0..=1.0).contains(&falls.ever) && (falls.times == 1.0) == (falls == Falls::PLAIN), "{falls:?}");
                    [is * falls.times, (1.0 - is) * (1.0 - falls.ever)]
                }).collect()
            };
            let near = |[a, b]: [f32; 2], c: f32, d: f32| (a - c).abs() < 0.001 && (b - d).abs() < 0.001;
            let all = (fps * 2.0) as usize;
            // Opened where one is picked, and closed there.
            assert!(go(true, true, all).into_iter().chain(go(false, true, all)).all(|v| near(v, 1.0, 0.0)), "{slow} {fps}");
            // Opened at another page: as slow as the game, all the way there and back.
            assert!(go(true, false, all).into_iter().all(|[fast, still]| (fast + still - 1.0).abs() < 0.001));
            // From there to where one is picked and back again it goes over like the game.
            let (to, back) = (go(true, true, all), go(true, false, all));
            assert!(to.windows(2).all(|w| w[0][0] <= w[1][0] + 0.0001) && near(to[all - 1], 1.0, 0.0) && to[0][0] < slow * 1.4, "{slow} {fps}: {to:?}");
            assert!(back.windows(2).all(|w| w[0][0] >= w[1][0] - 0.0001) && near(back[all - 1], slow, 1.0 - slow));
            assert!(go(false, false, all).into_iter().all(|[fast, still]| (fast + still - 1.0).abs() < 0.001));
        }
        assert_eq!([Falls::of(None, 1.0), Falls::of(Some(0.1), 0.1), Falls::of(Some(0.5), 0.1)], [Falls::PLAIN; 3]);
    }

    /// Focus is on as the menu is opened, or begins while it is open: the game keeps its speed, and afterwards ends at its
    /// ordinary one in any case.
    #[test]
    fn the_games_own_speeds_stay() {
        let (mut s, mut is) = (Slowed(None), 0.3);
        assert_eq!((goes(&mut s, &mut is, Some(0.1)), is), (None, 0.3));
        is = 1.0;
        assert_eq!(goes(&mut s, &mut is, Some(0.1)), Some(0.1), "it is over, and the menu is still open");
        is = 0.3;
        assert_eq!((goes(&mut s, &mut is, Some(0.1)), goes(&mut s, &mut is, None), is), (None, None, 0.3), "the menu is closed before Focus ends");
        for back in [1.0, 0.1] {
            // The game goes back to its ordinary speed, or to what it was before.
            let (mut s, mut is) = (Slowed(Some(0.1)), back);
            goes(&mut s, &mut is, None);
            assert_eq!((is, s.0), (1.0, None));
        }
    }

    /// Without an answer of the game's nothing is set.
    #[test]
    fn a_speed_that_is_not_known_is_left_alone() {
        for is in [0.0, f32::NAN] {
            assert_eq!(Slowed(None).step(is, Some(0.1), 10.0), None);
        }
        assert_eq!(SPEEDS.len(), settings::CHOICES[settings::MENU_SLOW].choices.len());
    }
}
