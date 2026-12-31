//! Dynamic Weather & Seasons extras from the F10 menu, on the title's thread after its
//! dynamic weather update (`hook_update_dynamic`):
//!
//! - **Day and night length.** The title's clock lasts a game minute for
//!   `ms per game minute / (time-of-day scale * minute scale)` (0x1410344A0).
//!   The minute scale (a float at 0x147F028E0) is set to 1 when a session
//!   starts and nothing else writes it, nor does the weather save hold it.
//!   Here it follows the menu: 1/1.5 for a day half as long again.
//! - **Longer rain.** The dynamic weather is read at the clock plus the
//!   weather time offset. While it is wet, in quiet free roam, the offset is
//!   pulled back so the schedule runs slower (x2: at half speed); while dry
//!   it runs half as fast again until it has caught up. The save always gets
//!   the title's own offset ([`before_save`]), never ours.
//! - **Hurricanes.** On some days of the wet season (rank 5 rarely, rank 6
//!   more often), for a few hours each weather the schedule brings in is shown
//!   as the hurricane ([`remap_types`]): it comes and goes with the schedule's
//!   own blend, never at once (the overtime weather skips to its end in this
//!   build). After a load or a wake-up it is there at once, unseen. Missions
//!   and scripts keep their own weather.
//! - **Weather types.** Right after the title's update has picked the two
//!   current weathers, another can be shown in its place ([`remap_types`]), the
//!   way the title itself puts a script's override there: so much of the
//!   weather is storms, rain, fog or clouds. It is drawn once per weather type and day, and stays for
//!   as long as that type is on; a new choice comes with the next weather.
//! - **Weathers from every season and the missions'.** On top of that the type
//!   shown can be any type of the same look, of any season (or one of the
//!   missions' own), drawn the same way ([`mixed`]).
//! - **Weather flow.** Instead of what the schedule picks, the two current weathers and how far
//!   between them it is come from a map of the mod's own ([`super::flow`], [`lead`]), with the
//!   season's own weather types.
//! - **The weather to come.** The phone's Weather app is told what will be on screen, not what the
//!   schedule has ([`forecast`]).
//! - **Falling snow.** The game's hail flakes ([`crate::snow`]), put on for the
//!   two weathers on now as the menu has it ([`snow`]); never in a save.

use std::sync::{Mutex, TryLockError};
use std::time::{Duration, Instant};

use super::flow::{self, Chain, Change, Family, Odds, SLOWER, Season};
use super::{
    At, DateTime, DayPattern, SeasonDayState, SetEntry, WeatherEvalOut, add_shifted_offset, clock_is_valid, get,
    get_f32_atomic, put, put_f32_atomic,
};
use crate::settings::{FlowStyle, Hurricanes, Types};
use crate::sky::Look;

#[path = "forecast.rs"]
pub(super) mod forecast;

/// Shown in the F10 weather line.
pub(super) const VERSION: &str = "Dynamic Weather & Seasons";

/// The clock's minute scale (1: as the title).
const MINUTE_SCALE: usize = 0x07F0_28E0;
/// The day for the day length: 06:00 to 20:00.
const DAY_HOURS: std::ops::Range<i32> = 6..20;

/// How far back the longer rain may hold the weather schedule.
const MAX_DRIFT_SEC: f32 = 4.0 * 3600.0;
/// While dry, how much faster the schedule runs until it has caught up.
const CATCH_UP: f32 = 0.5;
/// Mostly wet: the blend of the two current weathers at least this wet.
const WET_FROM: f32 = 0.5;
/// A clock step longer than this (sleeping, a cutscene, loading) is not
/// counted for the longer rain.
const MAX_STEP_SEC: i32 = 600;

/// Seconds a previewed weather takes to come in, and the schedule's to come back after it: as long as clouds need to change without a jump. And seconds one takes to be back
/// that is held on after the title let go of it: nobody sees that.
const PREVIEW_FADE_SEC: f32 = 6.0;
const HELD_ON_SEC: f32 = 2.0;
/// A sleep lets go of the weather that the preview holds, some seconds before or after the clock jumps. Lost for longer
/// than that without one, somebody else has another on.
const LOST_FOR: Duration = Duration::from_secs(10);
/// The same while it still comes in: whatever somebody else puts on meanwhile is seen at once.
const LOST_COMING: Duration = Duration::from_secs(1);
/// The title's own way out of a held weather, when a script lets go of it: over to the schedule's within so long (ms), and nothing is held after that; or
/// nothing is held at once, if the season has that weather.
const WAY_OUT_MS: f32 = 45_000.0;
/// A script that ends often lets go more than once: within so long that is one and the same.
const AT_ONCE: Duration = Duration::from_secs(1);

#[derive(Default)]
struct Climate {
    /// The minute scale this wrote last (`None`: the title's own).
    scale_mine: Option<f32>,
    last_clock: Option<DateTime>,
    /// How far the weather schedule is held back, in game seconds.
    drift_sec: f32,
    /// The title's own weather time offset (fraction of a day).
    own_offset: Option<f32>,
    /// What this wrote there last.
    offset_mine: Option<f32>,
    /// Non-zero while a weather-clock save hook is serializing `own_offset`.
    save_depth: u32,
    hurricane_missing_warned: bool,
    /// The preview: the type it shows and its kind.
    preview: Option<i32>,
    preview_kind: u32,
    /// The type the title was told to hold last for that: it does so till it is let go of, also while another one comes in.
    preview_held: Option<i32>,
    /// Since when the title does not hold that any more, when the clock last jumped, and what it was at the last look.
    preview_lost: Option<Instant>,
    /// What the title held and had coming in as a fade to it began.
    preview_from: Option<[i32; 2]>,
    /// When it was first held again after a script had let go of it.
    held_again: Option<Instant>,
    jumped: Option<Instant>,
    looked: Option<i64>,
    /// The choices the weather types follow now (`None`: not yet).
    types: Option<Types>,
    /// What was drawn for the types on now: (type, season, shown instead).
    drawn: Vec<(i32, i32, Option<Look>)>,
    /// Whether the menu has the list of kinds.
    listed: bool,
    /// The menu has the types and the mission weathers.
    types_listed: bool,
    /// The missions' own weather types: (type, own name hash).
    missions: Vec<(i32, u32)>,
    /// High pressure types on now, and whether each is shown as the cloudy one.
    pastel: Vec<(i32, bool)>,
    /// The schedule's types on now and what each is shown as from every season
    /// or of the missions ([`mixed`]).
    mixed: Vec<(i32, i32)>,
    /// The types on now and the snow's draw for each, 0 to 99 ([`snow`]).
    rolls: Vec<(i32, u32)>,
    /// The hail timecycle module (falling snow) is on, put there by this.
    flakes_mine: bool,
    /// A save has it off: on again after the save.
    flakes_saved: bool,
    /// A fade this module draws itself (the title's own overtime fade skips to
    /// its end in this build: a jump).
    ramp: Option<Ramp>,
    /// The last frame, for that ([`RAMP_FRAME`]).
    ramp_seen: Option<Instant>,
    /// What the title was told to hold at the last update (-1: nothing).
    force_seen: Option<i32>,
    /// What was on as somebody else's weather (its type) began to come in over a rare one: it stays below that until that is there.
    under: Option<((i32, i32, f32), i32)>,
    /// Florida overhaul, winter: the last in-game second (since 1970) a wet
    /// weather was on; no new rain for `WINTER_DRY_SEC` after it.
    last_winter_wet: Option<i64>,
    /// A shuffle's move of the schedule by whole days, on top of the title's own
    /// time offset (with the longer rain's; never in a save).
    shuffle_days: i32,
    /// A shuffle was just made: the title's offset put back to its own by the
    /// season switch is expected, not a reason to drop the days.
    shuffled: bool,
    /// The weather flow, while it is on.
    flow: Option<Flow>,
    /// How the flow takes what comes next: a load, a new season.
    flow_next: Next,
    /// What was written down of the weather to come.
    cast: forecast::Cast,
    /// Only in a copy that is run ahead ([`forecast`]): the time it is there.
    then: Option<DateTime>,
}

impl Climate {
    /// The title's clock, or the time a copy run ahead is at.
    ///
    /// # Safety
    /// As [`shown_in`].
    unsafe fn clock(&self, t: &At) -> DateTime {
        self.then.unwrap_or_else(|| unsafe { get::<DateTime>(t.g(t.w.globals.clock)) })
    }
}

/// What the weather flow does with a change that is not its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Next {
    /// It goes on slowly from what is on screen.
    #[default]
    Slowly,
    /// Not seen (a load, a sleep), or the light jumps anyway: at once.
    AtOnce,
    /// As that, but he may see it by now: the last session's season comes back a second or two after a load.
    AfterLoad,
    /// As that, with any weather (a shuffle).
    Anew,
}

/// The weather flow in one season.
#[derive(Clone)]
struct Flow {
    style: FlowStyle,
    rank: i32,
    menu: Types,
    rain_length: f32,
    /// Which weathers the season has.
    from: crate::settings::WeathersFrom,
    /// How its hours go against the clock's.
    pace: flow::Pace,
    season: Season,
    /// The season's tropical storm, on the way to a hurricane and back.
    tropical: Option<i32>,
    odds: Odds,
    chain: Chain,
    /// The weather types of the chain's last change.
    types: [i32; 2],
    /// It was on screen on the last tick. While a mission, a script or the preview has the
    /// weather it goes on unseen.
    seen: bool,
    /// The clock then (in-game seconds since 1970).
    last: i64,
}

#[derive(Clone, Copy, Debug)]
struct Ramp {
    /// Begun between two weathers (from, to, how far): first to the nearer one, in so many seconds. With 0 that is part of the fade itself ([`Ramp::in_one`]).
    before: Option<((i32, i32, f32), f32)>,
    from: i32,
    to: i32,
    start: Instant,
    sec: f32,
    /// At the end, `to` is held (a switch or the preview); else the schedule goes on.
    hold: bool,
    /// The title was told to hold it: that takes it a moment, with its own weather on till then.
    told: bool,
}

/// Seconds a fade first takes to the nearer of two weathers, and at its end from its weather to
/// where the schedule is between two.
const RAMP_BEFORE_SEC: f32 = 1.5;
const RAMP_AFTER_SEC: f32 = 3.0;

impl Ramp {
    /// A fade to `to` from what is on screen (`shown`).
    fn from_shown(shown: Option<(i32, i32, f32)>, to: i32, sec: f32, hold: bool) -> Self {
        let (a, b, p) = shown.unwrap_or((to, to, 1.0));
        let near = nearer((a, b, p));
        let between = a >= 0 && b >= 0 && a != b && (0.02..0.98).contains(&p);
        Self { before: between.then_some(((a, b, p), RAMP_BEFORE_SEC)), from: if near < 0 { to } else { near }, to, start: Instant::now(), sec, hold, told: false }
    }

    /// The same in one motion of `sec` seconds, however many weathers there are on the way: slow only at its beginning and its end, and to one of the two on screen it goes
    /// straight.
    fn in_one(shown: Option<(i32, i32, f32)>, to: i32, sec: f32, hold: bool) -> Self {
        let mut new = Self::from_shown(shown, to, sec, hold);
        // (However little there is of one of them: that goes with the rest as well.)
        new.before = shown.filter(|(a, b, p)| *a >= 0 && *b >= 0 && a != b && *p > 0.0 && *p < 1.0).map(|is| (is, 0.0));
        if new.before.is_some_and(|((a, b, _), _)| [a, b].contains(&to)) {
            new.from = to;
        }
        new
    }

    /// Only to the nearer of the two weathers on screen, as slowly as a fade of `sec` seconds goes. `None`: none is on.
    fn to_nearer(shown: (i32, i32, f32), sec: f32) -> Option<Self> {
        let near = nearer(shown);
        let mut new = Self::from_shown(Some(shown), near, 0.0, false);
        if let Some(((_, _, p), takes)) = &mut new.before {
            *takes = takes.max(p.min(1.0 - *p) * sec);
        }
        (near >= 0).then_some(new)
    }

    /// From what to what and how far it is after `gone` seconds; `None` at its end.
    fn at(&self, gone: f32) -> Option<(i32, i32, f32)> {
        let gone = match self.before {
            Some(((a, b, p), takes)) if takes <= 0.0 => {
                let end = if self.from == b { 1.0 } else { 0.0 };
                let (first, second) = ((end - p).abs(), if self.from == self.to { 0.0 } else { 1.0 });
                let way = ramp_at(gone, self.sec) * (first + second);
                return match way {
                    way if way < first => Some((a, b, p + (end - p) * way / first)),
                    way if way < first + second => Some((self.from, self.to, way - first)),
                    _ => None,
                };
            }
            Some(((a, b, p), takes)) if gone < takes => {
                let end = if nearer((a, b, p)) == b { 1.0 } else { 0.0 };
                return Some((a, b, p + (end - p) * ramp_at(gone, takes)));
            }
            Some((_, takes)) => gone - takes,
            None => gone,
        };
        let p = ramp_at(gone, self.sec);
        (p < 1.0).then_some((self.from, self.to, p))
    }

    /// After that: from its weather on to `now`, what the schedule has, if it is one of these two.
    fn after(&self, gone: f32, now: (i32, i32, f32)) -> Option<(i32, i32, f32)> {
        let (a, b, p) = now;
        let gone = gone - self.sec - self.before.map_or(0.0, |b| b.1);
        let q = ramp_at(gone, RAMP_AFTER_SEC);
        let end = if self.to == b { 1.0 } else { 0.0 };
        (!self.hold && q < 1.0 && a != b && b >= 0 && (self.to == a || self.to == b)).then_some((a, b, end + (p - end) * q))
    }

    /// What it shows after `gone` seconds, where `now` is on without it; `None` once it is over.
    fn shown(&self, gone: f32, now: Option<(i32, i32, f32)>) -> Option<(i32, i32, f32)> {
        self.at(gone).or_else(|| self.after(gone, now?))
    }

    /// It is over, but what it went to is not on any more (the season changed meanwhile): a fade from there to what is.
    fn goes_on(&self, now: Option<(i32, i32, f32)>) -> Option<Self> {
        let now = now.filter(|now| !self.hold && self.to != now.0 && self.to != now.1)?;
        Some(Self::from_shown(Some((self.to, self.to, 1.0)), nearer(now), FLOW_JUMP_SEC, false))
    }
}

/// The weather a blend (from, to, how far) is nearer to.
pub(super) fn nearer((from, to, p): (i32, i32, f32)) -> i32 {
    if to >= 0 && (p >= 0.5 || from < 0) { to } else { from }
}

/// How far a fade of `sec` seconds is after `elapsed`, eased at both ends.
fn ramp_at(elapsed: f32, sec: f32) -> f32 {
    let p = if sec <= 0.0 { 1.0 } else { (elapsed / sec).clamp(0.0, 1.0) };
    p * p * (3.0 - 2.0 * p)
}

static CLIMATE: Mutex<Option<Climate>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Climate) -> R) -> R {
    let mut guard = CLIMATE.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Climate::default))
}

/// [`with`] for code that a lock of the title's may be held around: it tries for some
/// microseconds, as long as a tick has it at most, and gives up then.
fn try_with<R>(f: impl FnOnce(&mut Climate) -> R) -> Option<R> {
    for _ in 0..2000 {
        let mut guard = match CLIMATE.try_lock() {
            Ok(guard) => guard,
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
            Err(TryLockError::WouldBlock) => {
                std::hint::spin_loop();
                continue;
            }
        };
        return Some(f(guard.get_or_insert_with(Climate::default)));
    }
    None
}

/// What the free roam is doing now (from `hook_update_dynamic`).
pub(super) struct Now {
    pub clk: DateTime,
    /// No mission, cutscene preset, script weather, lock or freeze.
    pub quiet: bool,
    /// A mission or a cutscene preset owns the weather.
    pub mission: bool,
    /// A mission put its own weather on ([`mission_weather`]).
    pub mission_weather: bool,
}

/// Whether `force_type` is held by this module's preview tool (the watchdog
/// leaves it: it lets itself go). While another one of its weathers comes in
/// the last one is still held below that.
pub(super) fn holds(force_type: i32) -> bool {
    force_type >= 0 && with(|c| c.preview.is_some() && (c.preview == Some(force_type) || c.ramp.is_some()))
}

/// The F10 line's part for these options (empty when all are as the game).
pub(super) fn status() -> String {
    let (day, night) = crate::settings::day_night_length();
    let decides = crate::settings::flow_decides();
    let length = if decides { 1.0 } else { crate::settings::rain_length() };
    let mut out = String::new();
    if length > 1.0 {
        out.push_str(&format!("   Rain x{}", trim(length)));
    }
    if (day - 1.0).abs() > 0.001 || (night - 1.0).abs() > 0.001 {
        out.push_str(&format!("   Day {:.0}% Night {:.0}%", day * 100.0, night * 100.0));
    }
    use crate::settings::{CLOUDS, FLOW, FOG, RAIN, STORMS};
    for i in [FLOW, STORMS, RAIN, FOG, CLOUDS] {
        if crate::settings::value(i) != 0 && (i == FLOW || !decides) {
            let c = &crate::settings::CHOICES[i];
            out.push_str(&format!("   {} {}", c.label, c.choices[usize::from(crate::settings::value(i))]));
        }
    }
    let allowed = crate::settings::seasons_allowed();
    if allowed != 0xFF && allowed != 0 {
        const NAMES: [&str; 8] = ["Winter 1", "Winter 2", "Spring 1", "Spring 2", "Summer 1", "Summer 2", "Autumn 1", "Autumn 2"];
        let off: Vec<&str> = (0..8).filter(|r| allowed & (1 << r) == 0).map(|r| NAMES[r]).collect();
        out.push_str(&format!("   Off: {}", off.join(", ")));
    }
    if crate::settings::hurricanes() != Hurricanes::Off {
        let on = |c: &mut Climate| match &c.flow {
            Some(f) => f.chain.to() == Family::Hurricane,
            None => c.drawn.iter().any(|d| d.2 == Some(Look::Hurricane)),
        };
        out.push_str(if with(on) { "   Hurricane!" } else { "   Hurricanes on" });
    }
    out
}

fn trim(v: f32) -> String {
    let s = format!("{v:.1}");
    s.strip_suffix(".0").map_or(s.clone(), str::to_owned)
}

/// After the title's dynamic weather update, on its thread.
///
/// # Safety
/// The weather tables are loaded and `now.clk` is valid.
pub(super) unsafe fn tick(t: &At, now: &Now) {
    // A save (which may run on another thread) has the title's own offset in
    // place until it ends: leave everything be until it is done. `longer_rain`
    // checks again under the lock, so a save starting right now is safe too.
    if with(|c| c.save_depth) > 0 {
        return;
    }
    unsafe {
        day_night(t, now);
        longer_rain(t, now);
        lists(t);
        wonders(t, now);
        preview(t, now);
        snow(t, now);
        new_types(t, now);
    }
}

/// What the preview's kind is while a weather of our own holds one of the title's.
const WONDER: u32 = 1;

/// Has the weathers of our own go on ([`crate::wonders`]): what they have of the title's is held as the preview holds one.
///
/// # Safety
/// As [`tick`].
unsafe fn wonders(t: &At, now: &Now) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let took = LAST.lock().unwrap_or_else(|e| e.into_inner()).replace(Instant::now()).map_or(0.0, |at| at.elapsed().as_secs_f32());
    // SAFETY: as in this function.
    unsafe { crate::wonders::tick(took, for_wonders(t, now), by_chance(), |name| crate::sky::type_named(t.base, name)) };
}

/// What decides whether one of them comes by itself now.
///
/// # Safety
/// As [`tick`].
unsafe fn for_wonders(t: &At, now: &Now) -> crate::wonders::Now {
    let picked = crate::settings::preview_kind().is_some() || crate::settings::preview_type().is_some();
    let snow = crate::snow::native::present() && unsafe { Snows::now(t, &now.clk, now.mission_weather) }.is_some();
    // SAFETY: as in this function.
    let of = |ty: i32| unsafe { family_of(t, ty) }.map_or(0, |f| 1u16 << f as u16);
    // SAFETY: as in this function.
    let on = shown_last().or_else(|| unsafe { crate::sky::blend_now(t.base) }).map_or(0, |is| held(is).map_or_else(|| of(is.0) | of(is.1), of));
    crate::wonders::Now {
        mission: now.mission,
        quiet: now.quiet && !picked && crate::colours::present(),
        snow,
        white: crate::snow::native::lies(),
        picture: crate::snow::native::sights::can(),
        open: unsafe { open(t.base) },
        hour: now.clk.hour as f32 + now.clk.minute as f32 / 60.0,
        sun: crate::snow::native::sun_height(),
        // SAFETY: as in this function.
        season: unsafe { rank_now(t) }.clamp(0, 7) as u8,
        on,
    }
}

/// How much of the sky is open in the weather on screen: without the clouds, the rain or the fog that would hide what is to be seen in it (0 to 1).
///
/// # Safety
/// As [`tick`].
unsafe fn open(base: usize) -> f32 {
    // SAFETY: as in this function.
    let of = |ty: i32| match unsafe { crate::sky::look_of(base, ty) } {
        Some(Look::Dry | Look::Other) | None => 1.0,
        _ => 0.0,
    };
    // SAFETY: as in this function.
    match unsafe { crate::sky::blend_now(base) } {
        Some((from, to, p)) if to >= 0 => of(from) + (of(to) - of(from)) * p,
        Some((from, ..)) => of(from),
        None => 1.0,
    }
}

/// The weather preview: holds the weather kind picked in the menu as a script
/// would; off (or a mission) gives the weather back to the schedule.
unsafe fn preview(t: &At, now: &Now) {
    let mut show: Option<(i32, String, f32)> = None;
    // Those of the preview's that the title may hold.
    let mut release: Option<([Option<i32>; 2], f32)> = None;
    // Held on: the type, and whether nothing but that is to be seen at once.
    let mut again: Option<(i32, bool)> = None;
    let mut over_ours = false;
    let [force, over] = [t.w.globals.force_type_idx, t.w.globals.over_type_idx].map(|rva| unsafe { get::<i32>(t.g(rva)) });
    // SAFETY: as in this function.
    let let_out = unsafe { get::<f32>(t.g(t.w.globals.over_dur_ms)) == WAY_OUT_MS && get::<u8>(t.g(t.w.globals.persist_after_over)) == 0 } && over >= 0 || force < 0 && over < 0;
    let sec = unsafe { game_sec(t, &now.clk) };
    with(|c| {
        if c.looked.replace(sec).is_some_and(|was| !(0..=i64::from(MAX_STEP_SEC)).contains(&(sec - was))) {
            c.jumped = Some(Instant::now());
        }
        if !c.listed {
            let kinds = unsafe { crate::sky::kinds_to_preview(t.base) };
            if !kinds.is_empty() {
                c.listed = true;
                tracing::info!("preview: {} kinds of weather", kinds.len());
                crate::settings::set_kinds(kinds.iter().map(|&(_, kind, name)| (kind, name)).collect());
            }
        }
        if now.mission && crate::settings::preview_kind().is_some() {
            crate::settings::set_preview_kind(None);
        }
        if now.mission && crate::settings::preview_type().is_some() {
            crate::settings::set_preview_type(None);
        }
        // It stays on over a sleep, as the menu says. Any other time it is another menu or a script that has a weather
        // of its own on, or wants none held: then the menu says that it is off.
        let lately = |at: Option<Instant>| at.is_some_and(|at| at.elapsed() < LOST_FOR);
        let coming = c.ramp.is_some();
        if lately(c.jumped) || let_out {
            // The title lets the weather of the new hour come in by itself, and so it does when a script of its own ends: neither is another weather put on.
            c.preview_from = None;
        }
        let from = if coming { *c.preview_from.get_or_insert([force, over]) } else { c.preview_from.take().unwrap_or([-1; 2]) };
        match c.preview.filter(|_| !now.mission) {
            // While it comes in the title's own numbers stay as they were.
            Some(ty) if coming && [force, over] != from && [force, over].iter().any(|v| *v >= 0 && *v != ty) && !lately(c.jumped) => {
                if c.preview_lost.get_or_insert_with(Instant::now).elapsed() > LOST_COMING {
                    (c.preview, c.preview_lost, c.preview_from, c.ramp) = (None, None, None, None);
                    // SAFETY: as in this function.
                    c.under = unsafe { crate::sky::blend_now(t.base) }.map(|is| (is, over));
                    crate::settings::set_preview_kind(None);
                    crate::settings::set_preview_type(None);
                    crate::wonders::stop();
                    tracing::info!("preview: over: another weather was put on while it came in (held #{force}, coming #{over})");
                }
            }
            Some(ty) if coming && let_out && over >= 0 && over != ty => (over_ours, c.preview_lost) = (true, None),
            Some(ty) if !coming && over != ty && (over >= 0 || force != ty) => {
                let lost = c.preview_lost.get_or_insert_with(Instant::now).elapsed();
                // A script that ends lets go of whatever is held, of this as well. Only who does that again soon after means it.
                let before = c.held_again.map(|at| at.elapsed()).filter(|e| *e < LOST_FOR);
                let script = let_out && before.is_none_or(|e| e < AT_ONCE);
                if lately(c.jumped) || script {
                    if script && before.is_none() {
                        c.held_again = Some(Instant::now());
                    }
                    c.preview_lost = None;
                    again = Some((ty, script));
                } else if lost > if let_out { LOST_COMING } else { LOST_FOR } {
                    (c.preview, c.preview_lost) = (None, None);
                    crate::settings::set_preview_kind(None);
                    crate::settings::set_preview_type(None);
                    crate::wonders::stop();
                    tracing::info!("preview: over: another weather was put on (held #{force}, coming #{over})");
                }
            }
            _ => c.preview_lost = None,
        }
        if let Some((ty, fade)) = crate::wonders::holds() {
            if c.preview != Some(ty) || c.preview_kind != WONDER {
                (c.preview, c.preview_kind, c.preview_from) = (Some(ty), WONDER, None);
                show = Some((ty, "for a rare one".to_owned(), fade));
            }
            return;
        }
        // One of all the types (kind 0) comes before a kind.
        if let Some(ty) = crate::settings::preview_type() {
            if c.preview != Some(ty) || c.preview_kind != 0 {
                (c.preview, c.preview_kind, c.preview_from) = (Some(ty), 0, None);
                let name = usize::try_from(ty).ok().and_then(crate::settings::type_name).unwrap_or_else(|| format!("#{ty}"));
                show = Some((ty, name, PREVIEW_FADE_SEC));
            }
            return;
        }
        let Some(kind) = crate::settings::preview_kind() else {
            if let Some(ty) = c.preview.take() {
                let ours = c.preview_kind == WONDER;
                if ours && crate::wonders::leaves_fair() && let Some(flow) = &mut c.flow {
                    // SAFETY: as in this function.
                    unsafe { flow.clear_up(t, sec) };
                }
                release = Some(([Some(ty), c.preview_held.take()], if ours { crate::wonders::leaves() } else { PREVIEW_FADE_SEC }));
                tracing::info!("preview: off");
            }
            return;
        };
        if c.preview.is_some() && c.preview_kind == kind {
            return;
        }
        let found = unsafe { crate::sky::kinds_to_preview(t.base) }.into_iter().find(|&(_, k, _)| k == kind);
        match found {
            Some((ty, _, name)) => {
                (c.preview, c.preview_kind, c.preview_from) = (Some(ty as i32), kind, None);
                show = Some((ty as i32, name.unwrap_or("no known name").to_owned(), PREVIEW_FADE_SEC));
            }
            None => crate::settings::set_preview_kind(None),
        }
    });
    unsafe {
        let shown = super::on_screen(t);
        if over_ours || (show.is_some() || again.is_some()) && over >= 0 {
            // The title's own fade to another one would go on over it.
            let_go(t);
        }
        if let Some((ty, at_once)) = again.filter(|_| show.is_none() && release.is_none()) {
            let mut from = shown;
            if at_once {
                // The title has put its own on in this update, and nobody has seen that yet.
                from = Some((ty, ty, 1.0));
                crate::sky::set_blend(t.base, ty as usize, ty as usize, 1.0);
                *super::SHOWN.lock().unwrap_or_else(|e| e.into_inner()) = from;
            }
            start_ramp(from, ty, HELD_ON_SEC, true);
            tracing::info!("preview: type #{ty} is held on");
        }
        if let Some((ty, name, fade)) = show {
            start_ramp(shown, ty, fade, true);
            tracing::info!("preview: type #{ty} ({name}), over {fade} s");
        }
        if let Some((its, fade)) = release {
            // The hold ends at once, then the fade to the schedule. The title's own way out is not for this: it holds
            // a weather that the season lacks, and its rain, for 45 s more, with another sky long on.
            // And not if a mission has begun its own over it: that would go with it.
            if its.contains(&Some(over)) || its.contains(&Some(force)) && (over == -1 || !now.mission) {
                let_go(t);
            }
            let to = schedule_target(t, &now.clk);
            start_ramp(shown, to as i32, fade, false);
        }
    }
}

/// Nothing is held any more, and nothing comes in over it.
///
/// # Safety
/// On the title's thread.
unsafe fn let_go(t: &At) {
    unsafe {
        t.lock_mutex();
        t.clear_forced_weather();
        t.unlock_mutex();
    }
}

/// Once a session, with the weather table loaded: the menu gets every weather
/// type (for the preview) and the mission weathers.
///
/// # Safety
/// On the title's thread, after its weather update.
unsafe fn lists(t: &At) {
    if with(|c| c.types_listed) {
        return;
    }
    let types = unsafe { crate::sky::types_to_preview(t.base) };
    if types.is_empty() {
        return;
    }
    let missions = unsafe { crate::sky::mission_types(t.base) };
    let kinds = unsafe { crate::sky::snow_kinds(t.base) };
    tracing::info!(
        "weather: {} weather types, {} of them the missions'; {} kinds can bring snow",
        types.len(),
        missions.len(),
        kinds.len()
    );
    crate::settings::set_type_names(types);
    crate::settings::set_snow_kinds(kinds);
    crate::settings::set_missions(missions.iter().map(|m| (m.1, m.2.clone())).collect());
    crate::settings::set_seasons_own(unsafe { seasons_own(t) });
    with(|c| {
        c.missions = missions.iter().map(|m| (m.0 as i32, m.1)).collect();
        c.types_listed = true;
    });
}

/// What a weather brings snow by, while there is any.
struct Snows {
    choice: crate::snow::Choice,
    season: bool,
    christmas: bool,
    /// What is drawn is drawn for this day.
    day: i32,
}

impl Snows {
    /// None: no snow now, by the menu, the season or a mission that has the weather.
    ///
    /// # Safety
    /// On the title's thread, after its weather update; `clk` is valid.
    unsafe fn now(t: &At, clk: &DateTime, mission_weather: bool) -> Option<Self> {
        let choice = crate::settings::snow();
        let season = match choice.when {
            crate::snow::When::Off => false,
            crate::snow::When::Winter => winter(unsafe { rank_now(t) }),
            crate::snow::When::Always => true,
        };
        let christmas = choice.christmas && crate::snow::is_christmas();
        ((season || christmas) && (!mission_weather || choice.missions)).then(|| {
            let day = unsafe { t.days_since_year(clk, 1970) }.wrapping_add(with(|c| c.shuffle_days));
            Self { choice, season, christmas, day }
        })
    }

    /// Whether weather type `ty` brings snow, and whether it is a wet one. Drawn once, then kept while it is on.
    ///
    /// # Safety
    /// As [`Self::now`].
    unsafe fn brings(&self, t: &At, ty: i32) -> (bool, bool) {
        let sky = unsafe { crate::sky::sky_of(t.base, ty) }.unwrap_or(crate::snow::Sky::Never);
        if let Some(kind) = crate::wonders::snow_in(ty) {
            return (kind.is_some(), sky == crate::snow::Sky::Wet);
        }
        let (roll, mission) = with(|c| {
            let mission = c.missions.iter().find(|m| m.0 == ty).map(|m| m.1);
            let roll = match c.rolls.iter().find(|r| r.0 == ty) {
                Some(r) => r.1,
                None => {
                    let roll = dice(self.day, ty, 0x5A0) % 100;
                    c.rolls.push((ty, roll));
                    roll
                }
            };
            (roll, mission)
        });
        // The menu's lists: a mission weather by its own, the others by their kind.
        let listed = match mission {
            Some(own) => crate::settings::ticked(crate::settings::Ticks::SnowMissions, own),
            None => unsafe { crate::sky::kind_of(t.base, ty) }.is_some_and(|k| crate::settings::ticked(crate::settings::Ticks::SnowKinds, k)),
        };
        (listed && crate::snow::snows(sky, &self.choice, roll, self.season, self.christmas), sky == crate::snow::Sky::Wet)
    }
}

/// Tells of a weather type whether what falls in it is snow now, as [`snow`] will have it: that comes
/// later in an update, and the rain fix has to know it as soon as a weather is on. Without native snow
/// it stays rain, with the hail's flakes in it.
///
/// # Safety
/// On the title's thread, after its weather update.
pub(super) unsafe fn falls_as_snow(t: &At, clk: &DateTime) -> impl Fn(i32) -> bool {
    let can = clock_is_valid(clk) && crate::snow::native::present();
    let snows = if can { unsafe { Snows::now(t, clk, mission_weather(t)) } } else { None };
    move |ty| snows.as_ref().is_some_and(|s| unsafe { s.brings(t, ty) }.0)
}

/// What falls in weather type `ty` where that is snow now, by its name in the menu ("heavy snow").
///
/// # Safety
/// As [`falls_as_snow`].
pub(super) unsafe fn snow_name(t: &At, clk: &DateTime, ty: i32) -> Option<&'static str> {
    use crate::settings::{CHOICES, SNOW_TYPE, value};
    unsafe {
        let wet = || crate::sky::sky_of(t.base, ty) == Some(crate::snow::Sky::Wet);
        let by_weather = || crate::snow::native::kinds::by_weather(crate::sky::kind_of(t.base, ty).unwrap_or(0), wet());
        let kind = (ty >= 0 && falls_as_snow(t, clk)(ty)).then(|| match value(SNOW_TYPE) { 0 => by_weather(), chosen => chosen })?;
        CHOICES[SNOW_TYPE].choices.get(usize::from(kind)).copied()
    }
}

/// Falling snow: on while the two weathers on now bring it, as the menu has
/// it; off in a mission that puts its own weather on unless the menu says
/// otherwise. Left alone while
/// something else (another mod, the game) has a timecycle module there.
///
/// # Safety
/// On the title's thread, after its weather update.
unsafe fn snow(t: &At, now: &Now) {
    unsafe {
        let snows = Snows::now(t, &now.clk, now.mission_weather);
        // What is on screen, as the rain fix has it. A forced or overridden weather (the
        // menu's preview, a trainer) is in there too: the title puts it in.
        let blend = crate::sky::blend_now(t.base);
        let mut want = false;
        let mut kind = crate::snow::native::kinds::HEAVY;
        // Native snow: on the ground all the snow season; falling where a weather snows
        // (a rain by "Rain falls as snow", a dry one by "Snow in dry weather").
        let ground = snows.is_some();
        let ground_white = ground && crate::settings::value(crate::settings::SNOW_GROUND) == 1;
        if let Some(snows) = &snows
            && let Some((prev, next, interp)) = blend
        {
            let (w_prev, w_next) = if next >= 0 { (1.0 - interp, interp) } else { (1.0, 0.0) };
            let slot = |ty: i32, weight: f32| {
                if ty < 0 {
                    return (false, false, 0.0);
                }
                let (snows, wet) = snows.brings(t, ty);
                (snows, wet, weight)
            };
            let slots = [slot(prev, w_prev), slot(next, w_next)];
            want = crate::snow::flakes(slots);
            // The kind of snow goes with the weather that is more there, of those that snow.
            let more = [(prev, slots[0]), (next, slots[1])].into_iter().filter(|(_, s)| s.0).max_by(|a, b| a.1.2.total_cmp(&b.1.2));
            if let Some((ty, (_, wet, _))) = more {
                let by_weather = || crate::snow::native::kinds::by_weather(crate::sky::kind_of(t.base, ty).unwrap_or(0), wet);
                kind = crate::wonders::snow_in(ty).flatten().unwrap_or_else(by_weather);
            }
        }
        if let Some((prev, next, _)) = blend {
            with(|c| c.rolls.retain(|r| r.0 == prev || r.0 == next));
        }
        let cur = crate::sky::tc_module(t.base);
        // Native snow runs: instead of the hail flakes.
        if crate::snow::native::present() {
            // Flakes as soon as a weather that snows (as the menu has it) comes in, unless a
            // rain that stays rain is still the larger part (then from halfway on).
            let falling = ground && want;
            crate::snow::native::set(ground_white, falling, kind);
            if clock_is_valid(&now.clk) {
                crate::snow::native::clock(game_sec(t, &now.clk));
            }
            with(|c| {
                if c.flakes_mine {
                    if cur == crate::sky::TC_HAIL {
                        crate::sky::set_tc_module(t.base, crate::sky::TC_NONE);
                    }
                    c.flakes_mine = false;
                }
            });
            return;
        }
        with(|c| {
            // A save started meanwhile: the falling snow waits for its end.
            if c.save_depth > 0 {
                return;
            }
            if c.flakes_mine && cur != crate::sky::TC_HAIL && cur != crate::sky::TC_NONE {
                // Something else put its own module there: it has it now.
                c.flakes_mine = false;
                tracing::info!("weather: falling snow: the timecycle module is {cur} now, not ours");
            }
            if want && cur == crate::sky::TC_NONE {
                crate::sky::set_tc_module(t.base, crate::sky::TC_HAIL);
                c.flakes_mine = true;
                tracing::info!("weather: falling snow on");
            } else if want && !c.flakes_mine && cur != crate::sky::TC_HAIL {
                static SAID: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(i32::MIN);
                if SAID.swap(cur, std::sync::atomic::Ordering::Relaxed) != cur {
                    tracing::info!("weather: falling snow waits: the timecycle module is {cur}");
                }
            } else if !want && c.flakes_mine {
                if cur == crate::sky::TC_HAIL {
                    crate::sky::set_tc_module(t.base, crate::sky::TC_NONE);
                }
                c.flakes_mine = false;
                tracing::info!("weather: falling snow off");
            }
        });
    }
}

/// What the schedule shows now (with the menu's choices).
///
/// # Safety
/// On the title's thread, after its weather update.
unsafe fn schedule_target(t: &At, clk: &DateTime) -> u32 {
    unsafe {
        let g = &t.w.globals;
        let mut probe = *clk;
        add_shifted_offset(t, &mut probe, get::<i32>(t.g(g.day_offset)), get_f32_atomic(t.g(g.time_offset)));
        let mut sd = SeasonDayState::default();
        let mut out = WeatherEvalOut::default();
        t.eval_dynamic_at_date(&mut probe, &mut sd, &mut out);
        shown_as(t, out.next_type)
    }
}

/// Starts a fade from what is on screen (`shown`) to `to` over `sec`, drawn by
/// [`apply_ramp`] after each of the title's weather updates.
fn start_ramp(shown: Option<(i32, i32, f32)>, to: i32, sec: f32, hold: bool) {
    with(|c| c.ramp = (to >= 0).then(|| Ramp::in_one(shown, to, sec, hold)));
}

/// So long the title goes over to a weather it is told to hold, and the longest it is waited for.
const HOLD_SEC: f32 = 0.1;
const HOLD_WAIT_SEC: f32 = 1.0;

/// A frame that takes longer counts as this long: after a hitch, or behind the game's menu, a fade goes on from where it was.
const RAMP_FRAME: Duration = Duration::from_millis(100);

/// Draws the fade on the two current weathers; at its end a switch is held
/// (on the type already shown: no jump) or the schedule goes on.
///
/// # Safety
/// On the title's thread, right after its weather update.
unsafe fn apply_ramp(t: &At) {
    let now = Instant::now();
    // SAFETY: the title's own values.
    let [force, over] = unsafe { [t.w.globals.force_type_idx, t.w.globals.over_type_idx].map(|rva| get::<i32>(t.g(rva))) };
    let (ramp, put_on, under) = with(|c| {
        let took = c.ramp_seen.replace(now).map_or(Duration::ZERO, |at| now.saturating_duration_since(at));
        let ramp = c.ramp.as_mut().map(|r| {
            r.start = (r.start + took.saturating_sub(RAMP_FRAME)).min(now);
            *r
        });
        let put_on = c.force_seen.replace(force).is_some_and(|was| was != force) && force >= 0;
        c.under = c.under.filter(|u| ramp.is_none() && u.1 == over);
        (ramp, put_on, c.under)
    });
    let Some(r) = ramp else {
        // SAFETY: as above.
        if let Some(((from, to, p), _)) = under.filter(|_| unsafe { !mission_weather(t) }) {
            // SAFETY: as above.
            unsafe { crate::sky::set_blend(t.base, from as usize, to as usize, p) };
        }
        return;
    };
    unsafe {
        // A held fade (a switch or the preview) does not end in any mission:
        // its hold would lock the weather there.
        if mission_weather(t) || (r.hold && get::<u8>(t.g(t.w.globals.on_mission_flag)) != 0) {
            with(|c| c.ramp = None);
            return;
        }
        // Somebody else has had another weather held since the last update. The title puts that on the screen once at the most: a fade that goes on would stay over it.
        if put_on && force != r.to {
            with(|c| c.ramp = None);
            crate::sky::set_blend(t.base, force as usize, force as usize, 1.0);
            return;
        }
        let gone = r.start.elapsed().as_secs_f32();
        if r.told {
            let over = get::<i32>(t.g(t.w.globals.over_type_idx));
            if over == r.to && gone < HOLD_WAIT_SEC {
                crate::sky::set_blend(t.base, r.to as usize, r.to as usize, 1.0);
            } else {
                with(|c| c.ramp = None);
            }
            return;
        }
        let now = crate::sky::blend_now(t.base);
        if let Some((from, to, p)) = r.shown(gone, now) {
            crate::sky::set_blend(t.base, from as usize, to as usize, p);
            return;
        }
        if let Some(on) = r.goes_on(now) {
            with(|c| c.ramp = Some(on));
            crate::sky::set_blend(t.base, r.to as usize, r.to as usize, 1.0);
            return;
        }
        // Somebody else's that comes in meanwhile is not thrown out for it: this one stays below that until that is there.
        let anothers = over >= 0 && over != r.to;
        with(|c| {
            c.ramp = (r.hold && !anothers).then(|| Ramp { told: true, start: Instant::now(), ..r });
            c.preview_held = c.ramp.map(|r| r.to).or(c.preview_held);
            c.under = (r.hold && anothers).then_some(((r.to, r.to, 1.0), over));
        });
        if r.hold {
            crate::sky::set_blend(t.base, r.to as usize, r.to as usize, 1.0);
        }
        if r.hold && !anothers {
            t.lock_mutex();
            t.start_overtime_weather(r.to as u32, HOLD_SEC, 1);
            t.unlock_mutex();
        }
    }
}

/// The minute scale for the day or night length.
unsafe fn day_night(t: &At, now: &Now) {
    if !t.is_1021 {
        return;
    }
    let (day, night) = crate::settings::day_night_length();
    let length = if DAY_HOURS.contains(&now.clk.hour) { day } else { night };
    let want = 1.0 / length.clamp(0.25, 10.0);
    let addr = t.g(MINUTE_SCALE);
    let cur = unsafe { get::<f32>(addr) };
    with(|c| {
        // Only over the title's 1 or our own value: anything else is not ours to change.
        let ours = c.scale_mine.is_some_and(|m| m.to_bits() == cur.to_bits());
        if !(ours || cur == 1.0) {
            c.scale_mine = None;
            return;
        }
        if (want - 1.0).abs() < 1e-6 {
            if ours {
                unsafe { put::<f32>(addr, 1.0) };
                tracing::info!("time: day and night as the game");
            }
            c.scale_mine = None;
        } else if cur.to_bits() != want.to_bits() {
            unsafe { put::<f32>(addr, want) };
            if c.scale_mine.is_none() {
                tracing::info!(day, night, "time: day and night length set");
            }
            c.scale_mine = Some(want);
        }
    });
}

/// Holds the weather schedule back while it is wet (see the module's notes),
/// and moves it on by a shuffle's days: both on top of the title's own time offset.
unsafe fn longer_rain(t: &At, now: &Now) {
    let g = &t.w.globals;
    let addr = t.g(g.time_offset);
    // The weather flow makes its own rain last longer: the schedule is not seen then.
    let length = if crate::settings::weather_flow().is_some() { 1.0 } else { crate::settings::rain_length() };
    let wet = unsafe { crate::sky::wet_level(t.base) }.unwrap_or(0.0);
    with(|c| {
        if c.save_depth > 0 {
            return;
        }
        let cur = unsafe { get_f32_atomic(addr) };
        // Anything other than our last value is the title's (or a script's): take it
        // as the schedule's own, and start over from there.
        if c.offset_mine.is_none_or(|m| m.to_bits() != cur.to_bits()) {
            if c.drift_sec > 0.0 {
                tracing::debug!("weather: longer rain: the time offset was set elsewhere; starting over");
            }
            if c.offset_mine.is_some() && c.shuffle_days != 0 && !c.shuffled {
                tracing::info!("weather: shuffle: the time offset was set elsewhere; its {} day(s) dropped", c.shuffle_days);
                c.shuffle_days = 0;
                c.drawn.clear();
            }
            c.own_offset = Some(cur);
            c.offset_mine = None;
            c.drift_sec = 0.0;
        }
        c.shuffled = false;
        let step = c.last_clock.map_or(0, |last| unsafe { t.diff_seconds(&last, &now.clk) });
        c.last_clock = Some(now.clk);
        let before = c.drift_sec;
        if (1..=MAX_STEP_SEC).contains(&step) && now.quiet {
            c.drift_sec = held_back(before, step as f32, length, wet);
        }
        let own = c.own_offset.unwrap_or(cur);
        let want = own - c.drift_sec / 86_400.0 + c.shuffle_days as f32;
        if want.to_bits() == cur.to_bits() {
            return;
        }
        unsafe { put_f32_atomic(addr, want) };
        c.offset_mine = Some(want);
        if c.drift_sec != before {
            if before == 0.0 {
                tracing::info!(length, "weather: longer rain: holding the rain");
            } else if c.drift_sec == 0.0 {
                tracing::info!("weather: longer rain: the schedule has caught up");
            }
        }
    });
}

/// How far back the schedule is held after `step` more seconds that are this `wet`.
fn held_back(drift: f32, step: f32, length: f32, wet: f32) -> f32 {
    if length > 1.0 && wet >= WET_FROM {
        (drift + step * (1.0 - 1.0 / length)).min(MAX_DRIFT_SEC)
    } else if drift > 0.0 && wet < WET_FROM {
        (drift - step * CATCH_UP).max(0.0)
    } else {
        drift
    }
}

/// Before the title writes the weather clock into a save: its own time offset
/// goes in, not ours. Returns what to put back after.
///
/// # Safety
/// Safe across concurrent title/save threads via [`CLIMATE`] and atomic `time_offset` access.
pub(super) unsafe fn before_save(t: &At) -> Option<f32> {
    let addr = t.g(t.w.globals.time_offset);
    with(|c| {
        c.save_depth = c.save_depth.saturating_add(1);
        if c.save_depth != 1 {
            return None;
        }
        // The falling snow never goes into a save: the game's none is put
        // back, and the snow again right after the save.
        if c.flakes_mine && unsafe { crate::sky::tc_module(t.base) } == crate::sky::TC_HAIL {
            unsafe { crate::sky::set_tc_module(t.base, crate::sky::TC_NONE) };
            c.flakes_mine = false;
            c.flakes_saved = true;
        }
        // The longer rain's and the shuffle's offset never go into a save: the title's own does.
        let mine = c.offset_mine?;
        let own = c.own_offset?;
        let cur = unsafe { get_f32_atomic(addr) };
        (cur.to_bits() == mine.to_bits()).then(|| {
            unsafe { put_f32_atomic(addr, own) };
            mine
        })
    })
}

/// After the save: ours back (from [`before_save`]).
///
/// # Safety
/// As [`before_save`].
pub(super) unsafe fn after_save(t: &At, mine: Option<f32>) {
    let addr = t.g(t.w.globals.time_offset);
    with(|c| {
        c.save_depth = c.save_depth.saturating_sub(1);
        if c.save_depth != 0 {
            return;
        }
        if std::mem::take(&mut c.flakes_saved) && unsafe { crate::sky::tc_module(t.base) } == crate::sky::TC_NONE {
            unsafe { crate::sky::set_tc_module(t.base, crate::sky::TC_HAIL) };
            c.flakes_mine = true;
        }
        let Some(mine) = mine else { return };
        if let (Some(active), Some(own)) = (c.offset_mine, c.own_offset)
            && active.to_bits() == mine.to_bits()
            && unsafe { get_f32_atomic(addr) }.to_bits() == own.to_bits()
        {
            unsafe { put_f32_atomic(addr, mine) };
        }
    });
}

/// A shuffle: the weather schedule moves 1 to 28 days on from the title's own
/// (by the time offset, from the next tick on, as the longer rain), so the new
/// season shows another day's weather. Returns the days.
pub(super) fn shift_day(seed: u64) -> i32 {
    with(|c| {
        let by = 1 + (dice(c.shuffle_days, 0, seed) % 28) as i32;
        c.shuffle_days = by;
        c.drawn.clear();
        c.flow_next = Next::Anew;
        // A fade back to the weather there was (the preview's end) has nowhere to go now.
        c.ramp = c.ramp.filter(|r| r.hold);
        // The season switch right after puts the title's offset back to its own
        // start: that is not someone else's, the days go on top of it.
        c.shuffled = true;
        by
    })
}

/// The season was just switched, for this reason.
pub(super) fn season_switched(why: &str) {
    let next = [(super::GATE_LOADED, Next::AfterLoad), (super::GATE_SLEPT, Next::AtOnce)].into_iter().find(|n| n.0 == why);
    if let Some((_, next)) = next {
        with(|c| c.flow_next = next);
    }
}

/// A save was loaded: its offset and weather are the title's own.
pub(super) fn on_load() {
    crate::wonders::stop();
    crate::settings::set_preview_kind(None);
    crate::settings::set_preview_type(None);
    with(|c| {
        // `scale_mine` stays: the minute scale is not in the save, ours lives on.
        c.offset_mine = None;
        c.own_offset = None;
        c.shuffle_days = 0;
        c.drift_sec = 0.0;
        c.last_clock = None;
        c.preview = None;
        c.preview_held = None;
        c.listed = false;
        c.pastel.clear();
        c.mixed.clear();
        c.rolls.clear();
        c.ramp = None;
        c.types = None;
        c.drawn.clear();
        c.flow = None;
        c.flow_next = Next::AtOnce;
    });
}

/// A number for one weather type on one day.
fn dice(day: i32, ty: i32, salt: u64) -> u32 {
    let mut x = (day as u64) << 32 ^ (ty as u32 as u64) ^ salt;
    x = (x ^ (x >> 33)).wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    x = (x ^ (x >> 33)).wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    ((x ^ (x >> 33)) >> 32) as u32
}

/// Florida overhaul: parts in 100 of rain and of storms in each season (by
/// rank) where the menu leaves them at the game's, so every season can be wet,
/// winter least (rain on about one day in four, with the 48 h pause). `None`: the season's own (the wet season, Summer 2 and Autumn 1).
const FLORIDA_RAIN: [Option<u32>; 8] = [Some(5), Some(5), Some(7), Some(10), Some(15), None, None, Some(10)];
const FLORIDA_STORMS: [Option<u32>; 8] = [Some(1), Some(1), Some(2), Some(3), Some(5), None, None, Some(2)];

/// Florida overhaul, winter: after a rainy spell no new one for 48 in-game hours.
const WINTER_DRY_SEC: i64 = 48 * 3600;
/// A spell still going on: wet weather this recent counts as the same one.
const WINTER_SAME_SPELL_SEC: i64 = 3600;
/// In those 48 hours a new rain still comes this often (parts in 100 of the
/// rain that would have come).
const WINTER_DRY_SLIP: u32 = 10;

/// Winter 1 and Winter 2.
fn winter(rank: i32) -> bool {
    rank == 0 || rank == 1
}

/// Whether a new rain in winter waits at in-game second `now`, the last wet
/// weather having been on at `last`.
fn winter_rain_waits(now: i64, last: Option<i64>) -> bool {
    last.is_some_and(|l| (WINTER_SAME_SPELL_SEC..WINTER_DRY_SEC).contains(&(now - l)))
}

/// The in-game time in seconds since 1970.
///
/// # Safety
/// As [`shown_in`].
pub(super) unsafe fn game_sec(t: &At, clk: &DateTime) -> i64 {
    i64::from(unsafe { t.days_since_year(clk, 1970) }) * 86_400 + i64::from(clk.hour * 3600 + clk.minute * 60 + clk.second)
}

/// The rain and storm shares for season `rank`: the menu's, else in the Florida
/// overhaul its own for the season.
fn florida_shares(rank: i32, c: Types) -> (Option<u32>, Option<u32>) {
    let at = |table: &[Option<u32>; 8]| usize::try_from(rank).ok().and_then(|r| table.get(r).copied().flatten());
    let florida = |own: Option<u32>, table| if c.florida && own.is_none() { at(table) } else { own };
    // The menu's dry season rain scales the mod's own (the wet season is the game's).
    let rain = if c.rain.is_none() { florida(None, &FLORIDA_RAIN).map(|r| r * c.dry_rain.unwrap_or(100) / 100) } else { c.rain };
    (rain, florida(c.storms, &FLORIDA_STORMS))
}

/// What to show in place of a weather of look `look` (type `ty`) first seen on
/// `day` in season `rank`, if anything.
fn replacement(look: Look, ty: i32, day: i32, rank: i32, c: Types) -> Option<Look> {
    // Never the game's own hurricane.
    if look == Look::Hurricane {
        return None;
    }
    let (rain, storms) = florida_shares(rank, c);
    let c = Types { storms, ..c };
    // Rain asked for in the wet season only: the other seasons keep their own.
    let rain = rain.filter(|_| !c.rain_wet_season || rank == 5 || rank == 6);
    let coin = |salt| dice(day, ty, salt) & 1 == 1;
    let shares = [(Look::Storm, c.storms), (Look::Wet, rain), (Look::Fog, c.fog), (Look::Clouds, c.clouds)];
    let sum: u32 = shares.iter().filter_map(|s| s.1).sum();
    // More than everything: each gets its part.
    let mut at = dice(day, ty, 0x57A7) % sum.max(100);
    for (to, share) in shares {
        let share = share.unwrap_or(0);
        if at < share {
            return (to != look).then_some(to);
        }
        at -= share;
    }
    // A kind with a share of its own is only there when drawn.
    let gone = shares.iter().any(|s| s.0 == look && s.1.is_some())
        || (look == Look::Fog && c.less_fog && coin(0xF06))
        || (look == Look::Clouds && c.less_clouds && coin(0xC10D));
    (gone && look != Look::Dry).then_some(Look::Dry)
}

/// The type shown for the schedule's type `ty` with the choices followed now;
/// drawn once, then kept while `ty` is on (so nothing jumps at midnight).
///
/// # Safety
/// On the title's thread, with the weather tables loaded.
unsafe fn shown_in(t: &At, c: &mut Climate, ty: i32) -> i32 {
    let to = unsafe { shown_by_menu(t, c, ty) };
    let to = unsafe { mixed(t, c, ty, to) };
    unsafe { pastel_cloudy(t, c, ty, to) }
}

/// Mission weathers on while the weathers are from their season only: how
/// often in 100 a weather is one of the missions' (of the same look).
const MISSION_SHARE: u32 = 10;

/// The type shown for the schedule's `ty` (shown as `to` by the menu's
/// choices) with the weathers from every season and the missions': any type of
/// the same look from all of them, or now and then a mission's. Also what comes
/// for one that the menu has off for this season. Drawn once per type and day,
/// kept while `ty` is on (a new choice comes with the next weather, as the
/// menu's others).
///
/// # Safety
/// As [`shown_in`].
unsafe fn mixed(t: &At, c: &mut Climate, ty: i32, to: i32) -> i32 {
    if ty < 0 || to < 0 {
        return to;
    }
    if let Some(m) = c.mixed.iter().find(|m| m.0 == ty) {
        return m.1;
    }
    // A type this put there itself is never drawn again (nothing chains).
    if c.mixed.iter().any(|m| m.1 == ty) {
        return to;
    }
    let every = crate::settings::every_season();
    let missions = crate::settings::mission_weathers();
    let look = unsafe { crate::sky::look_of(t.base, to) };
    let rank = unsafe { rank_now(t) };
    let shown = match look {
        Some(look) if look != Look::Other && !unsafe { comes(t, rank, to) } => unsafe { instead(t, c, rank, ty, look) }.unwrap_or(to),
        Some(look) if (every || missions) && !matches!(look, Look::Hurricane | Look::Other) => unsafe {
            let ours: Vec<usize> = if missions {
                crate::sky::mission_types(t.base)
                    .into_iter()
                    .filter(|m| crate::settings::mission_on(m.1) && crate::sky::look_of(t.base, m.0 as i32) == Some(look))
                    .map(|m| m.0)
                    .collect()
            } else {
                Vec::new()
            };
            let day = t.days_since_year(&c.clock(t), 1970).wrapping_add(c.shuffle_days);
            let roll = dice(day, ty, 0x7E5) as usize;
            if every {
                let mut pool: Vec<usize> = like(t, rank, to).into_iter().filter(|&i| comes(t, rank, i as i32)).collect();
                pool.extend(ours);
                pool.get(roll % pool.len().max(1)).map_or(to, |&i| i as i32)
            } else if !ours.is_empty() && (roll % 100) < MISSION_SHARE as usize {
                ours[(roll / 100) % ours.len()] as i32
            } else {
                to
            }
        },
        _ => to,
    };
    c.mixed.push((ty, shown));
    if shown != to {
        tracing::info!("weather: type #{ty} shown as #{shown} ({})", if every { "every season" } else { "mission weathers, or off in the menu" });
    }
    shown
}

/// Whether the menu has weathers of `ty`'s kind on for season `rank`.
///
/// # Safety
/// As [`shown_in`].
unsafe fn comes(t: &At, rank: i32, ty: i32) -> bool {
    unsafe { crate::sky::kind_of(t.base, ty) }.is_none_or(|kind| crate::settings::comes_in(rank as usize / 2 % 4, kind))
}

/// The weathers of every season that can come for `ty` in season `rank`: those that look like it, and with a rain the
/// storms where the season has none itself. A tropical storm comes for another one only, unless the season has none.
///
/// # Safety
/// As [`shown_in`].
unsafe fn like(t: &At, rank: i32, ty: i32) -> Vec<usize> {
    unsafe {
        let season = rank as usize / 2 % 4;
        let anywhere = matches!(crate::settings::hurricanes(), Hurricanes::Chance(_)) || !crate::settings::seasons_own(season, crate::settings::TROPICAL_KIND);
        let mut pool = crate::sky::types_like(t.base, ty, anywhere);
        let storm = |ty: &i32| crate::sky::look_of(t.base, *ty) == Some(Look::Storm);
        if crate::sky::look_of(t.base, ty) == Some(Look::Wet)
            && !types_of(t, rank).any(|of| storm(&of.0))
            && let Some(one) = crate::sky::type_for(t.base, Look::Storm)
        {
            pool.extend(crate::sky::types_like(t.base, one as i32, anywhere));
        }
        pool
    }
}

/// What comes in season `rank` instead of the schedule's `ty`, which looks like `look` and is off for it in the menu:
/// one that looks like it, or else the next best. `None`: all are off.
///
/// # Safety
/// As [`shown_in`].
unsafe fn instead(t: &At, c: &Climate, rank: i32, ty: i32, look: Look) -> Option<i32> {
    let next: &[Look] = match look {
        Look::Hurricane => &[Look::Storm, Look::Wet, Look::Clouds, Look::Dry, Look::Fog],
        Look::Storm => &[Look::Storm, Look::Wet, Look::Clouds, Look::Dry, Look::Fog],
        Look::Wet => &[Look::Wet, Look::Storm, Look::Clouds, Look::Dry, Look::Fog],
        Look::Fog => &[Look::Fog, Look::Clouds, Look::Dry, Look::Wet, Look::Storm],
        Look::Clouds => &[Look::Clouds, Look::Dry, Look::Fog, Look::Wet, Look::Storm],
        _ => &[Look::Dry, Look::Clouds, Look::Fog, Look::Wet, Look::Storm],
    };
    unsafe {
        let day = t.days_since_year(&c.clock(t), 1970).wrapping_add(c.shuffle_days);
        let roll = dice(day, ty, 0x0FF) as usize;
        // The season's own first, if there are any that do.
        let own: Vec<i32> = types_of(t, rank).map(|of| of.0).filter(|&i| comes(t, rank, i)).collect();
        let every = if crate::settings::every_season() { (0..8).flat_map(|r| types_of(t, r)).map(|of| of.0).filter(|&i| comes(t, rank, i)).collect() } else { Vec::new() };
        next.iter().flat_map(|&look| [(&own, look), (&every, look)]).find_map(|(of, look)| {
            let fit: Vec<i32> = of.iter().copied().filter(|&i| crate::sky::look_of(t.base, i) == Some(look)).collect();
            fit.get(roll % fit.len().max(1)).copied()
        })
    }
}

/// The weathers that season `rank`'s day patterns have, each as often as they have it: the type, and from when to when
/// (parts of a day).
///
/// # Safety
/// As [`shown_in`].
unsafe fn types_of(t: &At, rank: i32) -> impl Iterator<Item = (i32, f32, f32)> {
    let mut out = Vec::new();
    unsafe {
        let g = &t.w.globals;
        let patterns = get::<*const DayPattern>(t.g(g.day_patterns_ptr));
        let sets = get::<*const SetEntry>(t.g(g.weather_sets_ptr));
        if !(0..8).contains(&rank) || patterns.is_null() || sets.is_null() {
            return out.into_iter();
        }
        let count = usize::from(get::<u16>(t.g(g.day_patterns_count)));
        let days = *(*sets.add(rank as usize / 2)).cycles.add(rank as usize % 2);
        for at in (0..usize::from(days.count)).map(|d| *days.days.add(d) as usize).filter(|&d| d < count) {
            let day = *patterns.add(at);
            if day.arr_b.is_null() || day.cum_times.is_null() {
                continue;
            }
            let mut from = 0.0;
            for j in 0..usize::from(day.count_b.min(day.count_t)) {
                let to = *day.cum_times.add(j);
                out.push((*day.arr_b.add(j) as i32, from, to));
                from = to;
            }
        }
    }
    out.into_iter()
}

/// The kinds of weather that winter, spring, summer and autumn have in the game.
///
/// # Safety
/// As [`shown_in`].
unsafe fn seasons_own(t: &At) -> [Vec<u32>; 4] {
    std::array::from_fn(|season| {
        let mut kinds: Vec<u32> = Vec::new();
        for rank in [season * 2, season * 2 + 1] {
            for kind in unsafe { types_of(t, rank as i32) }.filter_map(|of| unsafe { crate::sky::kind_of(t.base, of.0) }) {
                if !kinds.contains(&kind) {
                    kinds.push(kind);
                }
            }
        }
        kinds
    })
}

/// How often in 100 a High pressure comes in as the cloudy one (a base type the
/// game never puts on itself).
const PASTEL_CLOUDY: u32 = 15;

/// Now and then a High pressure (`ty`, shown for the schedule's `key`) is the
/// cloudy one instead: drawn once as it comes in, kept while `key` is on (so
/// nothing changes at midnight).
///
/// # Safety
/// As [`shown_in`].
unsafe fn pastel_cloudy(t: &At, c: &mut Climate, key: i32, ty: i32) -> i32 {
    if ty < 0 || !unsafe { crate::sky::is_pastel(t.base, ty) } {
        return ty;
    }
    let cloudy = match c.pastel.iter().find(|p| p.0 == key) {
        Some(p) => p.1,
        None => {
            let day = unsafe { t.days_since_year(&c.clock(t), 1970) }.wrapping_add(c.shuffle_days);
            let cloudy = dice(day, key, 0x9A57) % 100 < PASTEL_CLOUDY;
            c.pastel.push((key, cloudy));
            if cloudy {
                tracing::info!("weather: type #{ty} (High pressure) shown as High pressure (cloudy)");
            }
            cloudy
        }
    };
    if cloudy { unsafe { crate::sky::pastel_cloudy_type(t.base) }.map_or(ty, |i| i as i32) } else { ty }
}

/// The menu's weather choices and hurricanes, for [`shown_in`].
///
/// # Safety
/// As [`shown_in`].
unsafe fn shown_by_menu(t: &At, c: &mut Climate, ty: i32) -> i32 {
    let choices = *c.types.get_or_insert_with(crate::settings::weather_types);
    let how = crate::settings::hurricanes();
    // All as the game: nothing new is drawn, but what is on stays as drawn.
    let off = choices == Types::default() && how == Hurricanes::Off;
    if ty < 0 || (off && c.drawn.iter().all(|d| d.0 != ty)) {
        return ty;
    }
    unsafe {
        let g = &t.w.globals;
        let rank = (get::<u32>(t.g(g.active_cycle_idx)) * 2 + get::<u32>(t.g(g.active_season_idx))) as i32;
        let known = c.drawn.iter().find(|d| (d.0, d.1) == (ty, rank)).map(|d| d.2);
        let to = known.unwrap_or_else(|| {
            let Some(look) = crate::sky::look_of(t.base, ty) else { return None };
            let clk = c.clock(t);
            // The schedule's day: a shuffle moves it on.
            let day = t.days_since_year(&clk, 1970).wrapping_add(c.shuffle_days);
            // A hurricane day: each weather that comes in now is the hurricane.
            if look != Look::Hurricane && hurricane_window(day, rank, how).is_some_and(|w| w.contains(&clk.hour)) {
                c.drawn.push((ty, rank, Some(Look::Hurricane)));
                tracing::info!("weather: type #{ty} ({look:?}) shown as the hurricane (hurricane day, {:02}:{:02})", clk.hour, clk.minute);
                return Some(Look::Hurricane);
            }
            let mut to = replacement(look, ty, day, rank, choices);
            // Winter in the Florida overhaul: no new rain for 48 h after the last.
            if choices.florida
                && winter(rank)
                && matches!(to.unwrap_or(look), Look::Wet | Look::Storm)
                && winter_rain_waits(game_sec(t, &clk), c.last_winter_wet)
                && dice(day, ty, 0xD27) % 100 >= WINTER_DRY_SLIP
            {
                to = (look != Look::Dry).then_some(Look::Dry);
                tracing::info!("weather: winter: type #{ty} kept dry, under 48 h since the last rain");
            }
            c.drawn.push((ty, rank, to));
            if let Some(to) = to {
                tracing::info!("weather: type #{ty} ({look:?}) shown as {to:?} (menu)");
            }
            to
        });
        let found = to.map(|look| {
            let i = if look == Look::Hurricane {
                crate::sky::hurricane_near(t.base, ty)
            } else {
                crate::sky::type_for(t.base, look)
            };
            (look, i)
        });
        if let Some((Look::Hurricane, None)) = found
            && !c.hurricane_missing_warned
        {
            c.hurricane_missing_warned = true;
            tracing::warn!("weather: no hurricane weather type in this build; hurricanes left out");
        }
        found.and_then(|f| f.1).map_or(ty, |i| i as i32)
    }
}

/// [`shown_in`] for a change to the schedule's weather `ty`: fading straight to
/// what will be shown.
///
/// # Safety
/// As [`shown_in`], and the clock is valid.
pub(super) unsafe fn shown_as(t: &At, ty: u32) -> u32 {
    with(|c| match &c.flow {
        Some(f) => f.types[1],
        None => unsafe { shown_in(t, c, ty as i32) },
    }) as u32
}

/// Follows a new choice in the menu: from the next weather the schedule
/// brings in, with its own blend. The weathers on now keep what they were
/// drawn as (a fade here would skip to its end in this build: a jump).
unsafe fn new_types(_t: &At, _now: &Now) {
    let want = crate::settings::weather_types();
    let changed = with(|c| match c.types {
        Some(was) if was != want => {
            c.types = Some(want);
            true
        }
        None => {
            c.types = Some(want);
            false
        }
        _ => false,
    });
    if changed {
        tracing::info!("weather: new choices, from the next weather on");
    }
}

/// Whether a mission has the weather: one is on and put its own weather on (a
/// lock, a freeze, an over or override type, or a scripted change). One that
/// leaves the weather alone does not: the weather goes on as in free roam, so
/// nothing jumps as it starts or ends.
///
/// # Safety
/// On the title's thread.
pub(super) unsafe fn mission_weather(t: &At) -> bool {
    unsafe {
        let g = &t.w.globals;
        get::<u8>(t.g(g.on_mission_flag)) != 0
            && (get::<i32>(t.g(g.force_type_idx)) >= 0
                || get::<u8>(t.g(g.freeze_weather)) != 0
                || get::<i32>(t.g(g.over_type_idx)) != -1
                || get::<i32>(t.g(g.override_type_idx)) >= 0
                || (get::<i32>(t.g(g.script_trans_prev)) != -1 && get::<i32>(t.g(g.script_trans_next)) != -1))
    }
}

/// Right after the title's weather update (before the rain fix reads it):
/// puts the F10 weather type choices on the two current weathers, in quiet
/// free roam and in missions that leave the weather alone.
///
/// # Safety
/// On the title's thread, right after its dynamic weather update.
pub(super) unsafe fn remap_types(t: &At) {
    unsafe {
        remap_menu(t);
        // Over what the menu put there: a fade of this module's own.
        apply_ramp(t);
    }
}

/// [`remap_types`] without the fade: the menu's choices, hurricanes, the
/// cloudy High pressure and the weathers from every season.
///
/// # Safety
/// As [`remap_types`].
unsafe fn remap_menu(t: &At) {
    unsafe {
        let g = &t.w.globals;
        let clk = get::<DateTime>(t.g(g.clock));
        // A mission that leaves the weather alone keeps these as free roam does:
        // handing the weather back as one started (and taking it again as it
        // ended) was a jump on screen. One that puts its own weather on locks,
        // freezes or scripts it, which is not quiet.
        let quiet = clock_is_valid(&clk)
            && get::<i32>(t.g(g.force_type_idx)) < 0
            && get::<u8>(t.g(g.freeze_weather)) == 0
            && get::<i32>(t.g(g.over_type_idx)) == -1
            && !(get::<i32>(t.g(g.script_trans_prev)) != -1 && get::<i32>(t.g(g.script_trans_next)) != -1)
            && !mission_weather(t);
        let on_mission = get::<u8>(t.g(g.on_mission_flag)) != 0;
        match crate::settings::weather_flow() {
            Some(style) if clock_is_valid(&clk) => {
                if with(|c| lead(t, c, game_sec(t, &clk), style, quiet, on_mission)) {
                    return;
                }
            }
            _ => leave_flow(t, &clk, quiet),
        }
        if !quiet {
            return;
        }
        let Some(looks) = crate::sky::current_looks(t.base) else { return };
        with(|c| {
            for (slot, &(ty, _)) in looks.iter().enumerate() {
                // A mission's own weather type on in a mission is the mission's.
                if on_mission && c.missions.iter().any(|m| m.0 == ty) {
                    continue;
                }
                let to = shown_in(t, c, ty);
                if to != ty {
                    crate::sky::replace_current(t.base, slot, to as usize);
                }
            }
            c.drawn.retain(|d| looks.iter().any(|l| l.0 == d.0));
            c.pastel.retain(|p| looks.iter().any(|l| l.0 == p.0));
            c.mixed.retain(|m| looks.iter().any(|l| l.0 == m.0 || l.0 == m.1));
            winter_wet(t, c, game_sec(t, &clk));
        });
    }
}

/// Winter in the Florida overhaul: when it was last wet on screen.
///
/// # Safety
/// As [`remap_types`].
unsafe fn winter_wet(t: &At, c: &mut Climate, now: i64) {
    unsafe {
        if c.types.is_some_and(|ty| ty.florida) && winter(rank_now(t)) && crate::sky::wet_level(t.base).is_some_and(|w| w >= 0.5) {
            c.last_winter_wet = Some(now);
        }
    }
}

/// The season now, by rank.
///
/// # Safety
/// As [`remap_types`].
unsafe fn rank_now(t: &At) -> i32 {
    let g = &t.w.globals;
    unsafe { (get::<u32>(t.g(g.active_cycle_idx)) * 2 + get::<u32>(t.g(g.active_season_idx))) as i32 }
}

/// For how long it has not rained at in-game second `now`, by the clock, also in hours that it left out (0: it rains).
/// Only the weather flow knows that. `None`: it is off, or something else has the weather.
pub(super) fn dry_for(now: i64) -> Option<i64> {
    with(|c| dry_since(c, now))
}

/// [`dry_for`].
fn dry_since(c: &Climate, now: i64) -> Option<i64> {
    c.flow.as_ref().filter(|f| f.seen).map(|f| f.chain.dry_for(now))
}

/// How many times as long the ground takes to dry where the sun does not help, at night too.
const DRIES_WITHOUT_SUN: f32 = 2.0;

/// How fast the ground dries now (1: when it is sunny), between two weathers and how far it is from the one to the other.
///
/// # Safety
/// On the title's thread, with the tables loaded.
pub(super) unsafe fn how_dry(t: &At, clk: &DateTime, (prev, next, p): (i32, i32, f32)) -> f32 {
    let of = |ty: i32| unsafe {
        // (One with no known name goes by its look: it is a High pressure with more clouds. None at all: as the menu has it.)
        let by_look = || match family_by_look(t, ty) {
            Some(Family::Clear | Family::Few) => flow::sun_dries("highpressure"),
            Some(_) => 0.0,
            None => 1.0,
        };
        let sun = if DAY_HOURS.contains(&clk.hour) { crate::sky::file_name(t.base, ty).map_or_else(by_look, flow::sun_dries) } else { 0.0 };
        1.0 / (DRIES_WITHOUT_SUN + (1.0 - DRIES_WITHOUT_SUN) * sun)
    };
    let (from, to) = (of(prev), if next < 0 { of(prev) } else { of(next) });
    from + (to - from) * p.clamp(0.0, 1.0)
}

// ---- The weather flow ------------------------------------------------------

/// Seconds the weather takes back to the title's once the flow is switched off, from a mission's
/// own weather to the flow's after it, and after a jump of the clock (not a sleep's). After a load
/// it is mostly over before the game shows the world.
const FLOW_OFF_SEC: f32 = 20.0;
const FLOW_BACK_SEC: f32 = 10.0;
const FLOW_JUMP_SEC: f32 = 6.0;
const FLOW_LOAD_SEC: f32 = 3.0;
/// How much counts what only the other half of the season has, and what only the six halves of the others have, each
/// of them, against its own: together a quarter.
const OTHERS_COUNT: [f32; 2] = [0.25, 0.25 / 6.0];

/// The last tick's weather on screen.
fn shown_last() -> Option<(i32, i32, f32)> {
    *super::SHOWN.lock().unwrap_or_else(|e| e.into_inner())
}

/// The weather a blend is at, unless it is between two.
fn held((from, to, p): (i32, i32, f32)) -> Option<i32> {
    match p {
        _ if from == to || to < 0 => Some(from),
        0.98.. => Some(to),
        ..0.02 => Some(from),
        _ => None,
    }
}

/// Another number each time.
fn by_chance() -> u64 {
    #[cfg(test)]
    return tests::CHANCE.get();
    #[cfg(not(test))]
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64)
}

/// The weather flow just switched off: over a while back to the title's own weather.
///
/// # Safety
/// As [`remap_types`].
unsafe fn leave_flow(t: &At, clk: &DateTime, quiet: bool) {
    let was = with(|c| {
        c.flow_next = Next::Slowly;
        c.flow.take()
    });
    if was.is_some_and(|f| f.seen) && quiet {
        let to = unsafe { schedule_target(t, clk) } as i32;
        with(|c| c.ramp = (to >= 0).then(|| Ramp::from_shown(shown_last(), to, FLOW_OFF_SEC, false)));
        tracing::info!("weather flow: off, back to type #{to}");
    }
}

/// The weather flow at in-game second `now`: puts its two weathers on as the current ones while
/// nothing else has the weather (`quiet`), else it goes on unseen. False if this season's types
/// cannot be read.
///
/// # Safety
/// As [`remap_types`].
unsafe fn lead(t: &At, c: &mut Climate, now: i64, style: FlowStyle, quiet: bool, on_mission: bool) -> bool {
    unsafe {
        let titles = crate::sky::blend_now(t.base).unwrap_or((-1, -1, 0.0));
        let a_missions = |ty: i32| c.missions.iter().any(|m| m.0 == ty);
        let free = quiet
            && get::<i32>(t.g(t.w.globals.override_type_idx)) < 0
            && !(on_mission && (a_missions(titles.0) || a_missions(titles.1)));
        let Some(mut flow) = take_flow(t, c, now, style, free, titles) else { return false };
        // It has the weather again.
        if free && !flow.seen {
            let shown = shown_last().unwrap_or(titles);
            if c.ramp.is_some_and(|r| !r.hold) || held(shown) == Some(flow.types[1]) {
                // Faded to it: the preview's end, or a script's.
                flow.arrive(now);
            } else if c.missions.iter().any(|m| m.0 == nearer(shown)) {
                // A mission's own does not stay.
                flow.arrive(now);
                c.ramp = Some(Ramp::from_shown(Some(shown), flow.types[1], FLOW_BACK_SEC, false));
            } else {
                flow.begin(t, shown, now);
            }
        }
        flow.seen = free;
        let was = std::mem::replace(&mut flow.last, now);
        if crate::wonders::came_by_itself() {
            // The weather that one came out of is there again after it, and goes on from there. (While it comes in nothing is held yet.)
            flow.chain.set_clock(was, now);
        }
        flow.go_on(t, now, c.shuffle_days);
        c.flow = Some(flow);
        let flow = c.flow.as_mut().expect("just put there");
        if !free {
            return true;
        }
        if now - was > i64::from(MAX_STEP_SEC) && !super::slept_through_night(was, now) && c.ramp.is_none() {
            flow.arrive(now);
            c.ramp = Some(Ramp::from_shown(shown_last(), flow.types[1], FLOW_JUMP_SEC, false));
        }
        crate::sky::set_blend(t.base, flow.types[0] as usize, flow.types[1] as usize, flow.chain.done(now));
        winter_wet(t, c, now);
        true
    }
}

/// The flow as it is, or one for what has changed: the season, the menu's choices, a load, the
/// clock gone back, or it was just switched on.
///
/// # Safety
/// As [`lead`].
unsafe fn take_flow(t: &At, c: &mut Climate, now: i64, style: FlowStyle, free: bool, titles: (i32, i32, f32)) -> Option<Flow> {
    unsafe {
        let (rank, (menu, rain_length), from) = (rank_now(t), crate::settings::flow_types(), crate::settings::weathers_from());
        // Set back from the menu, the weather that is on goes on from there.
        let old = c.flow.take().map(|mut f| {
            if now < f.last && crate::clock::set_lately() {
                f.chain.set_clock(f.last, now);
                f.last = now;
            }
            f
        });
        let old = old.filter(|f| now >= f.last - 60);
        let same = |f: &Flow| (f.style, f.rank, f.menu, f.rain_length, f.from) == (style, rank, menu, rain_length, from) && f.pace == pace_of(t, &f.odds);
        if old.as_ref().is_some_and(same) {
            return old;
        }
        let (season, tropical) = season_types(t, rank, menu, from.every);
        if !season.has().contains(&true) {
            return None;
        }
        let odds = Odds::new(style, rank as usize, menu, rain_length, season.has(), from.every).slowly(SLOWER);
        let next = std::mem::take(&mut c.flow_next);
        let kept = old.as_ref().map(|f| (f.chain.clone(), f.types));
        let new = old.is_none_or(|f| f.rank != rank || f.season != season);
        let mut flow = Flow {
            style,
            rank,
            menu,
            rain_length,
            from,
            pace: pace_of(t, &odds),
            season,
            tropical,
            odds,
            chain: Chain::begin(Family::Clear, Family::Clear, 1.0, now, by_chance()),
            types: [-1; 2],
            seen: free,
            last: now,
        };
        if new {
            flow.tell(t);
        }
        match (next, kept) {
            (Next::Slowly, Some((chain, types))) => {
                (flow.chain, flow.types) = (chain, types);
                flow.chain.set_pace(flow.pace, now);
                let own = flow.is_own(t, types[1]);
                flow.chain.set_foreign(!own);
            }
            (Next::Slowly, None) => {
                let mut shown = shown_last().unwrap_or(titles);
                // Off for a moment only, as somebody goes through the choices in the menu: the fade to the title's
                // weather goes no further, or that would come, go and come again.
                if free && c.ramp.is_some_and(|r| !r.hold) {
                    c.ramp = Ramp::to_nearer(shown, FLOW_OFF_SEC);
                    shown = (nearer(shown), nearer(shown), 1.0);
                }
                flow.begin(t, shown, now);
            }
            (Next::AtOnce | Next::AfterLoad, kept) => {
                flow.begin_at_once(t, kept.map(|k| k.1[1]).or(Some(nearer(titles))), now);
                if next == Next::AfterLoad {
                    c.ramp = Some(Ramp::from_shown(shown_last(), flow.types[1], FLOW_LOAD_SEC, false));
                }
            }
            (Next::Anew, _) => flow.begin_at_once(t, None, now),
        }
        Some(flow)
    }
}

/// The pace of a flow that goes by these: in rounds it lasts as long however long the menu makes the
/// day and the night ([`day_night`]), else it goes by the clock.
fn pace_of(t: &At, odds: &Odds) -> flow::Pace {
    if odds.rounds() && t.is_1021 { flow::Pace::new(crate::settings::day_night_length()) } else { flow::Pace::CLOCK }
}

/// The weather types that season `rank`'s day patterns have, and its tropical storm. With those of
/// `every` season, too, for each kind of weather that it has none of: its own have its light, and
/// they come more often. None that the menu has off for it, unless that is all. Of a kind of
/// weather the menu wants a share of and the season has none, the base type stands in, as without
/// the flow.
///
/// # Safety
/// As [`lead`].
unsafe fn season_types(t: &At, rank: i32, menu: Types, every: bool) -> (Season, Option<i32>) {
    let mut season = Season::default();
    let mut tropical = None;
    unsafe {
        let family = |ty: i32| {
            let of = crate::sky::file_name(t.base, ty).and_then(flow::family).or_else(|| family_by_look(t, ty));
            of.filter(|&f| f != Family::Hurricane)
        };
        let kind = |ty: i32| crate::sky::kind_of(t.base, ty).unwrap_or(0);
        let half = |r: &i32| r / 2 == rank / 2;
        let ranks: [Vec<i32>; 3] = [vec![rank], vec![rank ^ 1], (0..8).filter(|r| !half(r)).collect()];
        let mut all: Vec<(Family, (i32, f32, f32), f32)> = Vec::new();
        for (ranks, count) in ranks.iter().zip([1.0, OTHERS_COUNT[0], OTHERS_COUNT[1]]).take(if every { 3 } else { 1 }) {
            let had: Vec<u32> = all.iter().map(|of| kind(of.1.0)).collect();
            let new = ranks.iter().flat_map(|&r| types_of(t, r)).filter(|of| !had.contains(&kind(of.0)));
            all.extend(new.filter_map(|of| Some((family(of.0)?, of, count))));
        }
        let all_off = !all.iter().any(|(_, of, _)| comes(t, rank, of.0));
        for &(family, (ty, from, to), count) in all.iter().filter(|(_, of, _)| all_off || comes(t, rank, of.0)) {
            season.add(family, ty, from, to, count);
            // The season's own, where it has one.
            let is = crate::sky::file_name(t.base, ty).is_some_and(|n| n.contains("tropical"));
            tropical = tropical.or(is.then_some(ty));
        }
        let rain = menu.rain.filter(|_| !menu.rain_wet_season || rank == 5 || rank == 6);
        let wanted = [
            (Look::Storm, Family::Storm, menu.storms),
            (Look::Wet, Family::Shower, rain),
            (Look::Fog, Family::Fog, menu.fog),
            (Look::Clouds, Family::Overcast, menu.clouds),
        ];
        for (look, family, share) in wanted {
            let has = season.all().any(|ty| crate::sky::look_of(t.base, ty) == Some(look));
            if share.is_some_and(|s| s > 0)
                && !has
                && let Some(ty) = crate::sky::type_for(t.base, look)
                && comes(t, rank, ty as i32)
            {
                season.only(family, ty as i32);
            }
        }
        season.find_wind(|ty| crate::sky::wind_of(t.base, ty));
    }
    (season, tropical)
}

/// What kind of weather a type is, for whoever does not go by a season's own.
///
/// # Safety
/// As [`lead`].
unsafe fn family_of(t: &At, ty: i32) -> Option<Family> {
    // SAFETY: as in this function.
    unsafe { crate::sky::file_name(t.base, ty).and_then(flow::family).or_else(|| family_by_look(t, ty)) }
}

/// The family of a weather type with no known name.
///
/// # Safety
/// As [`lead`].
unsafe fn family_by_look(t: &At, ty: i32) -> Option<Family> {
    Some(match unsafe { crate::sky::look_of(t.base, ty) }? {
        Look::Fog => Family::Fog,
        Look::Clouds => Family::Overcast,
        Look::Dry => Family::Few,
        Look::Wet => Family::Shower,
        Look::Storm => Family::Storm,
        Look::Hurricane => Family::Hurricane,
        Look::Other => return None,
    })
}

impl Flow {
    /// # Safety
    /// As [`lead`].
    unsafe fn family_at(&self, t: &At, ty: i32) -> Family {
        let by_name = || unsafe { crate::sky::file_name(t.base, ty) }.and_then(flow::family);
        self.season.family_of(ty).or_else(by_name).or_else(|| unsafe { family_by_look(t, ty) }).unwrap_or(Family::Few)
    }

    /// Whether the flow can have put `ty` on in this season.
    ///
    /// # Safety
    /// As [`lead`].
    unsafe fn is_own(&self, t: &At, ty: i32) -> bool {
        self.chain.to() == Family::Hurricane
            || self.season.family_of(ty).is_some()
            || self.tropical == Some(ty)
            || unsafe { crate::sky::pastel_cloudy_type(t.base) } == usize::try_from(ty).ok()
    }

    /// Goes on from what is on screen (`shown`).
    ///
    /// # Safety
    /// As [`lead`].
    unsafe fn begin(&mut self, t: &At, shown: (i32, i32, f32), now: i64) {
        let (a, b, p) = match held(shown) {
            Some(ty) => (ty, ty, 1.0),
            None => shown,
        };
        if a.min(b) < 0 {
            return unsafe { self.begin_at_once(t, None, now) };
        }
        let seed = self.seed();
        let families = unsafe { [self.family_at(t, a), self.family_at(t, b)] };
        self.chain = Chain::begin(families[0], families[1], p, now, seed);
        self.chain.set_pace(self.pace, now);
        self.types = [a, b];
        let own = unsafe { self.is_own(t, b) };
        self.chain.set_foreign(!own);
        unsafe { self.tell_brief(t) };
    }

    /// `on` as this season has it, or any weather, is there now.
    ///
    /// # Safety
    /// As [`lead`].
    unsafe fn begin_at_once(&mut self, t: &At, on: Option<i32>, now: i64) {
        let on = on.filter(|&ty| ty >= 0);
        let roll = self.chain.roll();
        let family = on.map_or_else(|| self.odds.draw(now, roll), |ty| self.odds.at_hand(unsafe { self.family_at(t, ty) }));
        let same = on.filter(|&ty| self.season.family_of(ty) == Some(family));
        let ty = same.or_else(|| unsafe { self.pick(t, family, now, false) }).or(on).unwrap_or(0);
        self.types = [ty; 2];
        self.chain = Chain::begin(family, family, 1.0, now, self.seed());
        self.chain.set_pace(self.pace, now);
        unsafe { self.tell_brief(t) };
    }

    /// It is fair now.
    ///
    /// # Safety
    /// As [`lead`].
    unsafe fn clear_up(&mut self, t: &At, now: i64) {
        let family = self.odds.at_hand(Family::Few);
        // SAFETY: as in this function.
        let ty = unsafe { self.pick(t, family, now, false) }.unwrap_or(self.types[1]);
        self.types = [ty; 2];
        self.chain = Chain::begin(family, family, 1.0, now, self.seed());
        self.chain.set_pace(self.pace, now);
        // SAFETY: as in this function.
        unsafe { self.tell_brief(t) };
    }

    fn seed(&mut self) -> u64 {
        1 + u64::from((self.chain.roll() * 1e9) as u32)
    }

    /// Its last change is over now.
    fn arrive(&mut self, now: i64) {
        self.chain.arrive(now);
        self.types[0] = self.types[1];
    }

    /// A weather type for `family`, coming at second `at`. A storm before or after a hurricane is
    /// the season's tropical one.
    ///
    /// # Safety
    /// As [`lead`].
    unsafe fn pick(&mut self, t: &At, family: Family, at: i64, near_hurricane: bool) -> Option<i32> {
        let but = self.types[1];
        let roll = self.chain.roll();
        let ty = match family {
            Family::Hurricane => unsafe { crate::sky::hurricane_near(t.base, but) }.map(|i| i as i32),
            Family::Storm if near_hurricane && self.tropical.is_some() => self.tropical,
            _ => self.season.pick(family, at, but, roll),
        }?;
        let cloudy = unsafe { crate::sky::is_pastel(t.base, ty) } && self.chain.roll() * 100.0 < PASTEL_CLOUDY as f32;
        let cloudy = if cloudy { unsafe { crate::sky::pastel_cloudy_type(t.base) } } else { None };
        Some(cloudy.map_or(ty, |i| i as i32))
    }

    /// The next change that has begun by `now`: to be called until there is none.
    ///
    /// # Safety
    /// As [`lead`].
    unsafe fn next(&mut self, t: &At, now: i64, shuffle_days: i32) -> Option<Change> {
        let (rank, how) = (self.rank, crate::settings::hurricanes());
        let hurricane = |at: i64| {
            let day = at.div_euclid(86_400);
            let hours = hurricane_window(day as i32 + shuffle_days, rank, how)?;
            Some(day * 86_400 + i64::from(hours.start) * 3600..day * 86_400 + i64::from(hours.end) * 3600)
        };
        let change = self.chain.next(now, &self.odds, hurricane)?;
        let near = change.from == Family::Hurricane || hurricane(change.at).is_some_and(|w| change.at < w.start);
        let to = unsafe { self.pick(t, change.to, change.at, near) }.unwrap_or(self.types[1]);
        self.types = [self.types[1], to];
        unsafe { self.tell_brief(t) };
        Some(change)
    }

    /// The chain only has the families: showers and heavy rain are over sooner than the others of theirs.
    ///
    /// # Safety
    /// As [`lead`].
    unsafe fn tell_brief(&mut self, t: &At) {
        self.chain.set_brief(unsafe { crate::sky::file_name(t.base, self.types[1]) }.is_some_and(flow::is_brief));
    }

    /// The changes that have begun by `now`.
    ///
    /// # Safety
    /// As [`lead`].
    unsafe fn go_on(&mut self, t: &At, now: i64, shuffle_days: i32) {
        while let Some(change) = unsafe { self.next(t, now, shuffle_days) } {
            tracing::info!(
                "weather flow: {:02}:{:02} {:?} -> {:?} (#{} -> #{}) in {} min, after {} min{}",
                change.at.rem_euclid(86_400) / 3600,
                change.at.rem_euclid(3600) / 60,
                change.from,
                change.to,
                self.types[0],
                self.types[1],
                change.len / 60,
                change.held / 60,
                if self.seen { "" } else { " (unseen)" }
            );
        }
    }

    /// For the log: which weather types the season has for what.
    ///
    /// # Safety
    /// As [`lead`].
    unsafe fn tell(&self, t: &At) {
        let mut out = String::new();
        for family in flow::ALL {
            let types: Vec<String> = self.season.types(family).map(|ty| format!("#{ty}")).collect();
            out.push_str(&format!(" {family:?} {}", if types.is_empty() { "-".to_owned() } else { types.join(" ") }));
        }
        let wind = self.season.types(Family::Wind).map(|ty| unsafe { crate::sky::wind_of(t.base, ty) }).fold(0.0, f32::max);
        tracing::info!("weather flow: {:?}, season rank {}:{out} (up to {wind:.1} m/s)", self.style, self.rank);
    }
}

/// Whether the hurricane day `day` (days since 1970) in season `rank` has a
/// hurricane, and from which hour to which.
fn hurricane_window(day: i32, rank: i32, how: Hurricanes) -> Option<std::ops::Range<i32>> {
    if !crate::settings::comes_in(rank as usize / 2 % 4, crate::settings::HURRICANE_KIND) {
        return None;
    }
    // In 1000: September and October (6) most, July and August (5) less, and as much in the others that have the
    // weathers of every season.
    let per_mille = match (how, rank) {
        (Hurricanes::Chance(n), _) => n as i32 * 10,
        (Hurricanes::Rare, 6) => 120,
        (Hurricanes::Rare, _) if rank == 5 || crate::settings::every_season() => 50,
        _ => return None,
    };
    let mut x = (day as u64).wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    if (x % 1000) as i32 >= per_mille {
        return None;
    }
    let start = 10 + ((x >> 16) % 6) as i32;
    let hours = 4 + ((x >> 24) % 4) as i32;
    Some(start..start + hours)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fades_ease_from_start_to_end() {
        assert_eq!((ramp_at(0.0, 10.0), ramp_at(5.0, 10.0), ramp_at(10.0, 10.0), ramp_at(99.0, 10.0)), (0.0, 0.5, 1.0, 1.0));
        assert_eq!(ramp_at(1.0, 0.0), 1.0);
        assert!(ramp_at(1.0, 10.0) < 0.1 && ramp_at(9.0, 10.0) > 0.9);
    }

    #[test]
    fn a_fade_begins_and_ends_where_the_weather_is() {
        // From between two weathers: first to the nearer one, then to the new one.
        let r = Ramp::from_shown(Some((1, 2, 0.6)), 9, 10.0, false);
        let near = |got: Option<(i32, i32, f32)>, want: (i32, i32, f32)| {
            let got = got.unwrap_or((-9, -9, -9.0));
            assert!((got.0, got.1) == (want.0, want.1) && (got.2 - want.2).abs() < 0.001, "{got:?} {want:?}");
        };
        near(r.at(0.0), (1, 2, 0.6));
        near(r.at(RAMP_BEFORE_SEC / 2.0), (1, 2, 0.8));
        near(r.at(RAMP_BEFORE_SEC), (2, 9, 0.0));
        near(r.at(RAMP_BEFORE_SEC + 5.0), (2, 9, 0.5));
        let end = RAMP_BEFORE_SEC + 10.0;
        assert_eq!(r.at(end), None);
        near(Ramp::from_shown(Some((1, 2, 0.3)), 9, 10.0, false).at(RAMP_BEFORE_SEC / 2.0), (1, 2, 0.15));
        // Then on to where the schedule is between its two.
        near(r.after(end, (9, 7, 0.4)), (9, 7, 0.0));
        near(r.after(end + RAMP_AFTER_SEC / 2.0, (9, 7, 0.4)), (9, 7, 0.2));
        near(r.after(end + RAMP_AFTER_SEC / 2.0, (7, 9, 0.4)), (7, 9, 0.7));
        assert_eq!([r.after(end + RAMP_AFTER_SEC, (9, 7, 0.4)), r.after(end, (9, 9, 1.0)), r.after(end, (3, 4, 0.5))], [None; 3]);
        // One that is held stays, and from a weather that is there it begins at once.
        assert_eq!(Ramp::from_shown(Some((1, 1, 1.0)), 9, 10.0, true).after(99.0, (9, 7, 0.4)), None);
        near(Ramp::from_shown(Some((1, 2, 1.0)), 9, 10.0, false).at(5.0), (2, 9, 0.5));
        near(Ramp::from_shown(None, 9, 10.0, false).at(5.0), (9, 9, 0.5));
        // Something else is on at its end: from its weather on to that. Not where it is on its way already, nor a held one.
        let r = Ramp::from_shown(Some((1, 1, 1.0)), 9, 10.0, false);
        let on = |r: &Ramp, now| r.goes_on(now).map(|r| (r.before.is_none(), r.from, r.to, r.hold));
        assert_eq!((on(&r, Some((3, 4, 0.2))), on(&r, Some((3, 4, 0.8)))), (Some((true, 9, 3, false)), Some((true, 9, 4, false))));
        assert_eq!([Some((9, 9, 1.0)), Some((9, 4, 0.8)), Some((4, 9, 0.1)), None].map(|now| on(&r, now)), [None; 4]);
        assert_eq!(on(&Ramp::from_shown(None, 9, 10.0, true), Some((3, 3, 1.0))), None);
    }

    /// What of the title's weather a rare one comes out of is told by the flow's families, a bit for each in their order.
    #[test]
    fn rare_weathers_know_the_families() {
        use Family::*;
        let all = [Clear, Few, Many, Overcast, Shower, Rain, Storm, Fog, Wind, Hurricane];
        assert!(all.iter().enumerate().all(|(i, f)| *f as usize == i));
        let out_of = |name: &str| crate::wonders::ALL.iter().find(|w| w.name == name).unwrap().out_of[0];
        let bits = |of: &[Family]| of.iter().fold(0, |all, f| all | 1u16 << *f as u16);
        assert_eq!(out_of("Northern lights"), bits(&[Clear, Few]));
        assert_eq!(out_of("Sun shower"), bits(&[Shower, Rain]));
        assert_eq!(out_of("Ghost fog"), bits(&[Clear, Few, Fog]));
        assert_eq!(out_of("Wildfire smoke"), bits(&[Clear, Few, Wind]));
        assert_eq!(out_of("Eye of the hurricane"), bits(&[Storm, Hurricane]));
        assert_eq!(out_of("Green sky"), bits(&[Overcast, Storm]));
    }

    /// A weather that is picked comes in one motion, however many there are on the way to it: slow at its beginning and its end only, and to one of the two on screen straight.
    #[test]
    fn a_picked_weather_comes_in_one_motion() {
        const STEP: f32 = 1.0 / 30.0;
        for (shown, to) in [((1, 1, 1.0), 9), ((1, 2, 0.6), 9), ((1, 2, 0.3), 9), ((1, 2, 0.3), 2), ((1, 2, 0.7), 1), ((1, 2, 0.98), 9), ((1, 2, 0.5), 2)] {
            let r = Ramp::in_one(Some(shown), to, PREVIEW_FADE_SEC, true);
            // How much there is of each weather.
            let parts = |(a, b, p): (i32, i32, f32)| {
                let mut parts = [0.0f32; 10];
                parts[a as usize] += 1.0 - p;
                parts[b as usize] += p;
                parts
            };
            let mut all = vec![parts(shown)];
            all.extend((0..).map(|i| r.at(i as f32 * STEP)).map_while(|is| is.map(parts)));
            assert!((all.len() as f32 * STEP - PREVIEW_FADE_SEC).abs() < 0.1, "{shown:?} to {to}: {}", all.len());
            all.push(parts((to, to, 1.0)));
            let pace: Vec<f32> = all.windows(2).map(|w| (0..10).map(|k| (w[1][k] - w[0][k]).abs()).fold(0.0, f32::max)).collect();
            assert!(pace.iter().all(|v| *v < 0.021) && pace[..3].iter().chain(&pace[pace.len() - 3..]).all(|v| *v < 0.0125), "{shown:?} to {to}: {pace:?}");
            assert!(all.windows(2).all(|w| w[1][to as usize] >= w[0][to as usize]), "{shown:?} to {to}: it goes back");
            // Nowhere on its way does it stand still.
            assert!(pace[20..pace.len() - 20].iter().all(|v| *v > 0.0015), "{shown:?} to {to}: {pace:?}");
        }
    }

    /// The title's memory as far as the weather flow reads it: the types of build 1.0.2.1 (with
    /// kinds and winds of the test's own), made up day patterns for winter and two other seasons
    /// and what holds the weather.
    struct World {
        t: At,
        /// Names of the types, by number.
        names: Vec<&'static str>,
        shown: (i32, i32, f32),
        /// The fade on now, and since which second.
        fade: Option<i64>,
        jumps: usize,
        _keep: Vec<Vec<u64>>,
    }

    /// Summer 1 and Summer 2.
    const EARLY: usize = 4;
    const WET: usize = 5;

    impl World {
        fn new() -> Self {
            use crate::names::TYPE_NAMES;
            use crate::sky::joaat;
            const BASE: [&str; 17] = [
                "highpressure", "sunny", "misty", "fog", "clouds", "overcast", "overcastdark", "drizzle", "rain", "thunder", "thunderstorm",
                "hurricane", "shower", "hail", "sandstorm", "", "",
            ];
            let season = |n: &str| ["_w", "_sp", "_su", "_au"].iter().position(|s| n.ends_with(s)).map_or(if n.starts_with("am_mission") { 9 } else { 0 }, |i| i + 1);
            let mut names: Vec<&str> = TYPE_NAMES.iter().map(|n| n.2).collect();
            names.sort_by_key(|n| season(n));
            let names: Vec<&str> = BASE.into_iter().chain(names).collect();
            let mut keep: Vec<Vec<u64>> = Vec::new();
            let mut hold = |words: Vec<u64>| { let at = words.as_ptr() as u64; keep.push(words); at };
            let kind = |n: &str| match flow::family(n) {
                _ if n.contains("highpressure") => joaat("highpressure"),
                _ if n.contains("tropical") => joaat("tropicalstorm"),
                _ if n.contains("thunder_lightning") => joaat("thunderlightning"),
                _ if n.contains("heavyrain") => joaat("heavyrain"),
                _ if n.contains("drizzle") => joaat("drizzle"),
                Some(Family::Storm) if !n.contains("thunder_storm") => joaat("thunder"),
                Some(Family::Clear) => joaat("clear"),
                Some(Family::Few) => joaat("scatteredclouds"),
                Some(Family::Many) => 0xD978_B73F,
                Some(Family::Overcast) => joaat("overcast"),
                Some(Family::Shower) => joaat("shower"),
                Some(Family::Rain) => joaat("rain"),
                Some(Family::Storm) => joaat("thunderstorm"),
                Some(Family::Fog) => joaat("fog"),
                Some(Family::Hurricane) => joaat("hurricane"),
                _ => 0xE772_2212,
            };
            let mut table = Vec::new();
            for (i, n) in names.iter().enumerate() {
                let own = match i { 15 => 0xA528_5968, 16 => 0xCD48_9A71, _ => joaat(n) };
                // The wind is the second half of the second word.
                let wind: f32 = if n.contains("scattered_cool") { 12.0 } else { 4.0 };
                let mut rec = [0u64; 7];
                rec[0] = u64::from(own);
                // And the rain is the first of the fourth: the base types have it as the title does.
                let rain: f32 = match i { 7 => 0.4, 8 => 0.6, 10 => 1.0, 12 => 0.2, 13 => 0.3, _ if n.contains("hurricane") => 0.8, _ => 0.0 };
                rec[5] = hold(vec![0, u64::from(wind.to_bits()) << 32, 0, u64::from(rain.to_bits())]);
                rec[6] = if i < 17 { 0 } else { hold(vec![u64::from(kind(n))]) };
                table.extend(rec);
            }
            let find = |n: &str| names.iter().position(|o| *o == n).unwrap() as u32;
            let f32s = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<u32>>();
            let mut u32s = |v: Vec<u32>| hold(v.chunks(2).map(|c| u64::from(c[0]) | u64::from(c.get(1).copied().unwrap_or(0)) << 32).collect());
            // Two days for each of these seasons: (type, until when).
            let days: [&[(&str, f32)]; 6] = [
                &[("am_clear_su", 0.3), ("am_sunny_su", 0.5), ("am_mixed_su", 0.6), ("am_shower_su", 0.7), ("am_overcast_su", 0.8), ("am_clear_cool_su", 1.0)],
                &[("am_scattered_clouds_su", 0.4), ("am_highpressure_su", 0.6), ("am_drizzle_su", 0.7), ("am_clear_su", 1.0)],
                &[("am_clear_su", 0.2), ("am_haze_su", 0.3), ("am_scattered_cool_clouds_su", 0.4), ("am_scattered_clouds_su", 0.5), ("am_mixed_heavy_su", 0.6), ("am_thunder_storm_su", 0.7), ("am_rain_su", 0.8), ("am_clear_cool_su", 1.0)],
                &[("am_veryhaze_su", 0.3), ("am_mixed_cool_su", 0.5), ("am_clouds_su", 0.55), ("am_shower_thin_su", 0.65), ("am_tropical_storm_su", 0.8), ("am_heavyrain_su", 0.9), ("am_highpressure_su", 1.0)],
                &[("am_clear_w", 0.3), ("am_sunny_w", 0.5), ("am_scattered_clouds_w", 0.6), ("am_shower_w", 0.7), ("am_overcast_bright_w", 0.8), ("am_clear_cooln_w", 1.0)],
                &[("am_fog_w", 0.3), ("am_mixed_w", 0.5), ("am_drizzle_w", 0.6), ("am_highpressure_w", 1.0)],
            ];
            let mut patterns = Vec::new();
            for day in days {
                let types = u32s(day.iter().map(|d| find(d.0)).collect());
                let times = u32s(f32s(&day.iter().map(|d| d.1).collect::<Vec<_>>()));
                let n = day.len() as u64;
                patterns.extend([0, 0, 0, 0, types, n, times, n, 0, 0]);
            }
            // Every season's table; only winter and these two are ever on.
            let mut cycles = |lists: [[u32; 2]; 2]| {
                let lists = lists.map(|l| u32s(l.to_vec()));
                lists.into_iter().flat_map(|l| [0, l, 2, 0, 0]).collect::<Vec<u64>>()
            };
            let (others, winter) = (cycles([[0, 1], [2, 3]]), cycles([[4, 5]; 2]));
            let [others, winter] = [others, winter].map(&mut hold);
            let sets: Vec<u64> = [winter, others, others, others].into_iter().flat_map(|c| [0, c, 2]).collect();
            let sets = hold(sets);
            let (patterns, count) = (hold(patterns), names.len() as u32);
            let table = hold(table);
            // Zeros the system gives only where they are touched.
            keep.push(vec![0u64; 0xAB5_D000 / 8]);
            let base = keep.last().unwrap().as_ptr() as usize;
            let t = At { w: crate::hooks::WEATHER, base, is_1021: true };
            let g = t.w.globals;
            // SAFETY: all inside the memory just made.
            unsafe {
                put(base + 0x0AB4_5E80, count);
                put(base + 0x0AB4_5EB8, table);
                put(t.g(g.weather_sets_ptr), sets);
                put(t.g(g.weather_set_count), 4u16);
                put(t.g(g.day_patterns_ptr), patterns);
                put(t.g(g.day_patterns_count), 6u16);
                for none in [g.force_type_idx, g.over_type_idx, g.override_type_idx, g.script_trans_prev, g.script_trans_next] {
                    put(t.g(none), -1i32);
                }
            }
            let new = Self { t, names, shown: (-1, -1, 0.0), fade: None, jumps: 0, _keep: keep };
            new.season(WET);
            new
        }

        fn season(&self, rank: usize) {
            let g = &self.t.w.globals;
            // SAFETY: as in `new`.
            unsafe {
                put(self.t.g(g.active_cycle_idx), (rank / 2) as u32);
                put(self.t.g(g.active_season_idx), (rank % 2) as u32);
            }
        }

        fn ty(&self, name: &str) -> i32 {
            self.names.iter().position(|n| *n == name).unwrap() as i32
        }

        /// One tick with the flow off: the title has `ty` on, and what is left of a fade to it is over that.
        fn tick_off(&mut self, c: &Climate, now: i64, ty: i32) {
            let (gone, on) = ((now - self.fade.unwrap_or(now)) as f32 / 12.0, (ty, ty, 1.0));
            let shown = c.ramp.and_then(|r| r.shown(gone, Some(on))).unwrap_or(on);
            self.jumps += usize::from(super::super::is_jump(self.shown, shown));
            self.shown = shown;
            *super::super::SHOWN.lock().unwrap() = Some(shown);
        }

        /// One tick: the title puts `titles` on, then the flow (and a fade over it) has its turn.
        fn tick(&mut self, c: &mut Climate, now: i64, titles: (i32, i32, f32), style: FlowStyle, quiet: bool) {
            let was = c.ramp.map(|r| (r.to, r.start));
            // SAFETY: as in `new`; the flow calls nothing of the title.
            unsafe {
                crate::sky::set_blend(self.t.base, titles.0 as usize, titles.1 as usize, titles.2);
                assert!(lead(&self.t, c, now, style, quiet, false));
                if c.ramp.map(|r| (r.to, r.start)) != was {
                    self.fade = Some(now);
                }
                if let (Some(r), Some(since)) = (c.ramp, self.fade) {
                    // Twelve seconds in the game are one.
                    let (gone, on) = ((now - since) as f32 / 12.0, crate::sky::blend_now(self.t.base));
                    match r.shown(gone, on) {
                        Some((a, b, p)) => crate::sky::set_blend(self.t.base, a as usize, b as usize, p),
                        None => {
                            c.ramp = r.goes_on(on);
                            if c.ramp.is_some() {
                                self.fade = Some(now);
                                crate::sky::set_blend(self.t.base, r.to as usize, r.to as usize, 1.0);
                            }
                        }
                    }
                }
                let shown = crate::sky::blend_now(self.t.base).unwrap();
                self.jumps += usize::from(self.shown.0 >= 0 && super::super::is_jump(self.shown, shown));
                self.shown = shown;
                *super::super::SHOWN.lock().unwrap() = Some(shown);
            }
        }
    }

    thread_local! {
        /// What [`by_chance`] gives.
        pub(super) static CHANCE: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
    }

    /// The flow through all that can come between, and never a jump that is not meant to be.
    #[test]
    fn the_weather_flow_takes_over_and_gives_way() {
        let _one = crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        let rounds = std::env::var("FLOW_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(2);
        for round in 0..rounds {
            CHANCE.set(1 + round * 7919);
            all_that_can_come_between(if round % 2 == 0 { FlowStyle::Eventful } else { FlowStyle::Natural });
        }
    }

    fn all_that_can_come_between(style: FlowStyle) {
        crate::settings::reset();
        // Without the flow and without hurricanes at first.
        let no_flow = || while crate::settings::value(crate::settings::FLOW) != 0 { crate::settings::step(crate::settings::FLOW, 1) };
        no_flow();
        crate::settings::step(crate::settings::HURRICANES, -1);
        // (Each season has its own weathers only.)
        let mut w = World::new();
        let mut c = Climate { missions: vec![(w.ty("am_mission_kidnap"), 1)], ..Climate::default() };
        let suffix = |w: &World, ty: i32| w.names[ty as usize].ends_with("_su");
        const STEP: i64 = 4;
        const HOUR: i64 = 3600;
        let mut now = 20_000 * 86_400 + 13 * HOUR;
        let titles = (w.ty("am_clear_su"), w.ty("am_sunny_su"), 0.5);
        let run = |w: &mut World, c: &mut Climate, now: &mut i64, titles, quiet, secs: i64| {
            for _ in 0..secs / STEP {
                w.tick(c, *now, titles, style, quiet);
                *now += STEP;
            }
        };
        // Switched on while the title's weather is half way over: it goes on from there.
        *super::super::SHOWN.lock().unwrap() = Some(titles);
        w.shown = titles;
        w.tick(&mut c, now, titles, style, true);
        assert_eq!((w.shown.0, w.shown.1, w.jumps), (titles.0, titles.1, 0));
        assert!((w.shown.2 - 0.5).abs() < 0.02);
        let seen_types = |w: &mut World, c: &mut Climate, now: &mut i64, titles, hours: i64| {
            let mut seen = std::collections::BTreeSet::new();
            for _ in 0..hours * 60 {
                run(w, c, now, titles, true, 60);
                seen.extend((w.shown.2 < 0.99).then_some(w.shown.0));
                seen.extend((w.shown.2 > 0.01).then_some(w.shown.1));
            }
            seen
        };
        let seen = seen_types(&mut w, &mut c, &mut now, titles, 72);
        assert_eq!(w.jumps, 0);
        assert!(seen.len() > 6 && seen.iter().all(|&ty| suffix(&w, ty) || ty == 15), "{seen:?}");
        assert!(!seen.contains(&w.ty("am_hurricane")));
        let f = c.flow.as_ref().unwrap();
        assert_eq!(f.season.types(Family::Wind).collect::<Vec<_>>(), [w.ty("am_scattered_cool_clouds_su")]);
        assert_eq!((f.tropical, f.season.types(Family::Fog).collect::<Vec<_>>()), (Some(w.ty("am_tropical_storm_su")), vec![w.ty("am_veryhaze_su")]));
        // A mission puts rain on (that is the title's jump), then lets go of it at once.
        run(&mut w, &mut c, &mut now, (8, 8, 1.0), false, 3 * HOUR);
        assert_eq!((w.shown, c.flow.as_ref().unwrap().seen), ((8, 8, 1.0), false));
        w.jumps = 0;
        run(&mut w, &mut c, &mut now, titles, true, 60);
        assert_eq!((w.shown.0, w.jumps, c.flow.as_ref().unwrap().chain.to()), (8, 0, Family::Rain));
        run(&mut w, &mut c, &mut now, titles, true, 2 * HOUR);
        // What it came from may still be there unseen.
        assert!(w.jumps == 0 && (suffix(&w, w.shown.0) || w.shown.2 >= 1.0) && suffix(&w, w.shown.1), "{:?}", w.shown);
        // One of its own weathers does not stay for hours, but goes without a jump.
        let own = w.ty("am_mission_kidnap");
        run(&mut w, &mut c, &mut now, (own, own, 1.0), false, HOUR);
        w.jumps = 0;
        run(&mut w, &mut c, &mut now, titles, true, 5 * 60);
        assert!(w.jumps == 0 && w.shown.0 != own && w.shown.1 != own && c.ramp.is_none(), "{:?} {:?}", w.shown, c.ramp);
        // The title fades to what the flow has (`shown_as`): there it goes on.
        run(&mut w, &mut c, &mut now, (8, 8, 1.0), false, HOUR);
        let to = c.flow.as_ref().unwrap().types[1];
        run(&mut w, &mut c, &mut now, (8, to, 1.0), false, STEP);
        w.jumps = 0;
        run(&mut w, &mut c, &mut now, titles, true, STEP);
        assert_eq!((w.shown, w.jumps), ((to, to, 1.0), 0));
        // Another season at night: over to one of its weathers. (Both have the summer's names.)
        run(&mut w, &mut c, &mut now, titles, true, 5 * HOUR);
        w.season(EARLY);
        run(&mut w, &mut c, &mut now, titles, true, 3 * HOUR);
        let types = c.flow.as_ref().unwrap();
        assert!(types.rank == EARLY as i32 && types.is_own_type(types.types[1]) && w.jumps == 0, "{:?}", types.types);
        // A sleep, and the season with it: at once.
        w.season(WET);
        c.flow_next = Next::AtOnce;
        now += 8 * HOUR;
        run(&mut w, &mut c, &mut now, titles, true, STEP);
        let types = c.flow.as_ref().unwrap();
        assert!(types.types[0] == types.types[1] && types.is_own_type(types.types[1]) && w.shown == (types.types[0], types.types[1], 1.0));
        // The clock jumps on by day: no jump of the weather.
        let day = now.div_euclid(86_400) * 86_400 + 86_400;
        now = day + 9 * HOUR;
        run(&mut w, &mut c, &mut now, titles, true, HOUR);
        for hours in [1, 3, 6] {
            now = now.div_euclid(86_400) * 86_400 + 86_400 + 9 * HOUR;
            run(&mut w, &mut c, &mut now, titles, true, 30 * 60);
            w.jumps = 0;
            now += hours * HOUR;
            run(&mut w, &mut c, &mut now, titles, true, 30 * 60);
            assert_eq!((w.jumps, c.ramp.is_none()), (0, true), "{hours}");
        }
        // Back in time: on from what is shown.
        now -= 2 * 86_400;
        run(&mut w, &mut c, &mut now, titles, true, HOUR);
        assert_eq!(w.jumps, 0);
        // The menu lets the clock run back, or sets it back at once: what is on stays as it is, and goes on from there.
        for (times, by) in [(50, 200), (1, 9 * HOUR)] {
            let of = |c: &Climate, now: i64| c.flow.as_ref().map(|f| (f.types, f.chain.done(now))).unwrap();
            let is = of(&c, c.flow.as_ref().unwrap().last);
            for _ in 0..times {
                crate::clock::tests::pretend_set(true);
                now -= by;
                w.tick(&mut c, now, titles, style, true);
                assert_eq!((of(&c, now), c.flow.as_ref().unwrap().last), (is, now));
            }
            crate::clock::tests::pretend_set(false);
            let seen = seen_types(&mut w, &mut c, &mut now, titles, 24);
            assert!(w.jumps == 0 && seen.len() > 2, "{seen:?}");
        }
        // A load: what the title has.
        c.flow = None;
        c.flow_next = Next::AtOnce;
        let rain = w.ty("am_rain_su");
        run(&mut w, &mut c, &mut now, (rain, rain, 1.0), true, STEP);
        assert_eq!((w.shown, c.flow_next), ((rain, rain, 1.0), Next::Slowly));
        // The last session's season a moment later: over to its weather without a jump. After a sleep it is one.
        let frames = |w: &mut World, c: &mut Climate, now: &mut i64| {
            for _ in 0..5 * 60 {
                w.tick(c, *now, titles, style, true);
                *now += 1;
            }
        };
        for (next, jumps) in [(Next::AfterLoad, 0), (Next::AtOnce, 1)] {
            for season in [EARLY, WET] {
                w.season(season);
                c.flow_next = next;
                w.jumps = 0;
                run(&mut w, &mut c, &mut now, titles, true, STEP);
                let to = c.flow.as_ref().unwrap().types[1];
                assert_eq!((w.shown.1 == to && w.shown.2 == 1.0, c.ramp.is_some()), (jumps == 1, jumps == 0));
                frames(&mut w, &mut c, &mut now);
                assert!(w.jumps <= jumps && c.ramp.is_none() && c.flow.as_ref().unwrap().is_own_type(w.shown.0), "{next:?} {season}: {} {:?}", w.jumps, w.shown);
            }
        }
        // A moment after a load the clock goes on to the hour he gets up at, then the season changes: the first one's
        // fade does not end in the old season's weather and jump to the new one's.
        for next in [Next::AfterLoad, Next::AtOnce] {
            now = now.div_euclid(86_400) * 86_400 + 86_400 + 7 * HOUR;
            w.season(EARLY);
            (c.flow, c.ramp, c.flow_next) = (None, None, Next::AtOnce);
            run(&mut w, &mut c, &mut now, titles, true, STEP);
            now += 54 * 60;
            run(&mut w, &mut c, &mut now, titles, true, STEP);
            assert!(c.ramp.is_some());
            w.season(WET);
            c.flow_next = next;
            w.jumps = 0;
            frames(&mut w, &mut c, &mut now);
            assert!(w.jumps == 0 && c.ramp.is_none() && c.flow.as_ref().unwrap().is_own_type(w.shown.0), "{next:?}: {} {:?}", w.jumps, w.shown);
        }
        run(&mut w, &mut c, &mut now, (rain, rain, 1.0), true, HOUR);
        c.flow = None;
        c.flow_next = Next::AtOnce;
        run(&mut w, &mut c, &mut now, (rain, rain, 1.0), true, STEP);
        // Rain switched off while it rains: it goes, and none comes back.
        crate::settings::step(crate::settings::RAIN, 1);
        w.jumps = 0;
        run(&mut w, &mut c, &mut now, titles, true, HOUR);
        assert!(!w.names[w.shown.1 as usize].contains("rain"), "{:?}", w.shown);
        let seen = seen_types(&mut w, &mut c, &mut now, titles, 48);
        assert!(seen.iter().all(|&ty| !["rain", "shower", "drizzle"].iter().any(|n| w.names[ty as usize].contains(n))) && w.jumps == 0, "{seen:?}");
        // The menu's chances count for nothing, unless they are to override the flow's.
        {
            use crate::settings::{FLOW, FLOW_OVERRIDE, RAIN_LENGTH, step, to_default};
            [FLOW, RAIN_LENGTH].into_iter().for_each(|i| step(i, 1));
            run(&mut w, &mut c, &mut now, titles, true, STEP);
            let of = |c: &Climate| c.flow.as_ref().map(|f| (f.menu, f.rain_length)).unwrap();
            assert_eq!(of(&c), (Types { florida: true, ..Types::default() }, 1.0));
            assert!(status().contains("Weather flow natural") && !status().contains("Rain"), "{}", status());
            step(FLOW_OVERRIDE, 1);
            run(&mut w, &mut c, &mut now, titles, true, STEP);
            assert_eq!((of(&c).0.rain, of(&c).1), (Some(0), 1.5));
            assert!(status().contains("Rain x1.5") && w.jumps == 0, "{}", status());
            [RAIN_LENGTH, FLOW_OVERRIDE].into_iter().for_each(|i| _ = to_default(i));
            no_flow();
        }
        // A storm share in a season without storms: the base type, as without the flow.
        crate::settings::to_default(crate::settings::RAIN);
        crate::settings::step(crate::settings::STORMS, 6);
        w.season(EARLY);
        let seen = seen_types(&mut w, &mut c, &mut now, titles, 24);
        assert!(seen.contains(&10) && w.jumps == 0, "{seen:?}");
        // A shuffle: at once, any weather.
        c.flow_next = Next::Anew;
        w.season(WET);
        crate::settings::to_default(crate::settings::STORMS);
        run(&mut w, &mut c, &mut now, titles, true, STEP);
        assert!(c.flow.as_ref().unwrap().is_own_type(w.shown.0));
        // Every day a hurricane: it comes and goes by its hours, with the tropical storm beside it.
        crate::settings::step(crate::settings::HURRICANES, 6);
        let seen = seen_types(&mut w, &mut c, &mut now, titles, 48);
        assert!(seen.contains(&w.ty("am_tropical_storm_su")) && seen.iter().any(|&ty| w.names[ty as usize].contains("hurricane")), "{seen:?}");
        crate::settings::reset();
    }

    /// Somebody goes through the choices in the menu: the flow is off for a moment and on again. From where the fade to
    /// the title's weather is then it goes to the nearer one, not all the way there and back.
    #[test]
    fn switched_off_and_on_again_it_goes_no_further() {
        let _one = crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        crate::settings::reset();
        // Frames of a second of the clock: twelve are one of the player's.
        const FRAMES: i64 = 12;
        let (hour, rain) = (20_000 * 86_400 + 11 * 3600, 8);
        for style in [FlowStyle::Eventful, FlowStyle::Natural] {
            // How long it was off, then on, then off and so on; and whether it is the title's weather by then.
            for (turns, there) in [(&[2][..], false), (&[6, 50, 10], false), (&[24], false), (&[60], false), (&[115], false), (&[130], true), (&[200], true), (&[230], true), (&[300], true), (&[60, 5, 40], false)] {
                let (mut w, mut c, mut now) = (World::new(), Climate::default(), hour);
                let (clear, share) = (w.ty("am_clear_su"), |(a, b, p): (i32, i32, f32)| f32::from(u8::from(b == rain)) * p + f32::from(u8::from(a == rain)) * (1.0 - p));
                (w.shown, *super::super::SHOWN.lock().unwrap()) = ((clear, clear, 1.0), Some((clear, clear, 1.0)));
                w.tick(&mut c, now, (rain, rain, 1.0), style, true);
                for (i, &frames) in turns.iter().chain([&(if there { 12 } else { 60 } * FRAMES)]).enumerate() {
                    let (off, last) = (i % 2 == 0 && i < turns.len(), i == turns.len());
                    if off {
                        (c.flow, c.flow_next) = (None, Next::Slowly);
                        c.ramp = Some(Ramp::from_shown(Some(w.shown), rain, FLOW_OFF_SEC, false));
                        w.fade = Some(now);
                    }
                    let mut was = share(w.shown);
                    for _ in 0..frames {
                        now += 1;
                        if off { w.tick_off(&c, now, rain) } else { w.tick(&mut c, now, (rain, rain, 1.0), style, true) }
                        let is = share(w.shown);
                        // Once it is on again, no quicker than the fade, and never back. (From the title's weather, which is
                        // none of the season's, the flow goes on at once, at its own pace.)
                        assert!(off || (is - was).abs() * FRAMES as f32 <= 0.09 && if last && there { is > was - 0.001 } else { is <= was }, "{style:?} {turns:?}: {was} to {is}");
                        was = is;
                    }
                }
                assert!(w.jumps == 0 && c.ramp.is_none() && if there { share(w.shown) > 0.95 } else { share(w.shown) == 0.0 }, "{style:?} {turns:?}: {} {:?} {:?}", w.jumps, w.shown, c.ramp);
            }
        }
        crate::settings::reset();
    }

    /// The kinds of weather on in `days` of the flow in season `rank`, each with its parts in 100 of the time.
    fn kinds_on(w: &mut World, rank: usize, style: FlowStyle, days: i64) -> std::collections::BTreeMap<&'static str, f32> {
        w.season(rank);
        let mut c = Climate::default();
        let titles = (w.ty("am_clear_w"), w.ty("am_clear_w"), 1.0);
        w.shown = titles;
        w.jumps = 0;
        *super::super::SHOWN.lock().unwrap() = Some(titles);
        let mut out = std::collections::BTreeMap::new();
        const EACH: i64 = 120;
        for i in 0..days * 86_400 / EACH {
            w.tick(&mut c, 20_000 * 86_400 + i * EACH, titles, style, true);
            let ty = if w.shown.2 > 0.5 { w.shown.1 } else { w.shown.0 };
            // A cloudy High pressure is a base type.
            let own = ty == 15 || w.names[ty as usize].ends_with("_w");
            // SAFETY: as in `World::new`.
            let kind = unsafe { crate::sky::kind_of(w.t.base, ty) }.unwrap();
            let known = [
                "highpressure", "clear", "scatteredclouds", "overcast", "drizzle", "shower", "rain", "heavyrain", "thunder", "thunderlightning",
                "thunderstorm", "tropicalstorm", "hurricane", "fog",
            ];
            let name = known.into_iter().find(|n| crate::sky::joaat(n) == kind).unwrap_or("other");
            *out.entry(name).or_insert(0.0) += 100.0 * EACH as f32 / (days * 86_400) as f32;
            *out.entry(if own { "own" } else { "others'" }).or_insert(0.0) += 100.0 * EACH as f32 / (days * 86_400) as f32;
        }
        assert_eq!(w.jumps, 0);
        out
    }

    /// The menu says which weathers come in which season.
    #[test]
    fn a_season_has_the_weathers_that_are_on_for_it() {
        use crate::settings::{HURRICANE_KIND, HURRICANES, TROPICAL_KIND, WEATHERS_FROM, let_come, reset, set_seasons_own, step};
        use crate::sky::joaat;
        let _one = crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        CHANCE.set(4711);
        let mut w = World::new();
        // SAFETY: as in `World::new`.
        set_seasons_own(unsafe { seasons_own(&w.t) });
        let has = |season, kind| crate::settings::seasons_own(season, joaat(kind));
        assert!(has(0, "drizzle") && has(0, "fog") && !has(0, "thunder") && !has(0, "heavyrain") && has(2, "thunderstorm") && has(3, "tropicalstorm"));
        const WINTER: usize = 0;
        for style in [FlowStyle::Natural, FlowStyle::Eventful] {
            // Winter with its own weathers only: showers and drizzle.
            let own = kinds_on(&mut w, WINTER, style, 120);
            assert!(!own.contains_key("others'") && own.contains_key("fog") && own.contains_key("shower"), "{own:?}");
            // With those of every season, storms and heavy rain too, but no more rain; and now and then a tropical storm or a
            // hurricane.
            step(WEATHERS_FROM, 1);
            let all = kinds_on(&mut w, WINTER, style, 400);
            let of = |all: &std::collections::BTreeMap<&str, f32>, kinds: &[&str]| kinds.iter().map(|k| all.get(k).copied().unwrap_or(0.0)).sum::<f32>();
            const STORMS: [&str; 3] = ["thunder", "thunderlightning", "thunderstorm"];
            const RAINS: [&str; 4] = ["drizzle", "shower", "rain", "heavyrain"];
            assert!(of(&all, &STORMS) > 0.2 && all.contains_key("heavyrain") && all["tropicalstorm"] > 0.1 && (0.2..3.0).contains(&all["hurricane"]), "{all:?}");
            assert!((2.0..16.0).contains(&(of(&all, &STORMS) + of(&all, &RAINS))), "{all:?}");
            assert!(all["own"] > 60.0, "its own come more often: {all:?}");
            // Some switched off: they never come.
            ["fog", "thunder", "thunderlightning", "thunderstorm", "drizzle", "hurricane"].iter().for_each(|k| let_come(WINTER, joaat(k), false));
            let some = kinds_on(&mut w, WINTER, style, 400);
            assert!(of(&some, &["fog", "drizzle", "hurricane"]) + of(&some, &STORMS) == 0.0 && some["tropicalstorm"] > 0.1, "{some:?}");
            // The others have what they had.
            let summer = kinds_on(&mut w, WET, style, 60);
            assert!(of(&summer, &STORMS) > 0.0 && summer.contains_key("fog") && summer.contains_key("drizzle"), "{summer:?}");
            // Only one: always that. None: as if all were on.
            let kinds: Vec<u32> = unsafe { seasons_own(&w.t) }.concat();
            kinds.iter().for_each(|&k| let_come(WINTER, k, k == joaat("heavyrain")));
            let_come(WINTER, HURRICANE_KIND, false);
            let one = kinds_on(&mut w, WINTER, style, 20);
            assert!(one["heavyrain"] > 99.0, "{one:?}");
            let_come(WINTER, joaat("heavyrain"), false);
            let none = kinds_on(&mut w, WINTER, style, 60);
            assert!(none.len() > 8, "{none:?}");
            reset();
        }
        // A share of storms that the menu wants, but all are off: none.
        step(WEATHERS_FROM, 1);
        step(crate::settings::FLOW_OVERRIDE, 1);
        step(crate::settings::STORMS, 6);
        assert!(kinds_on(&mut w, WINTER, FlowStyle::Natural, 40).contains_key("thunderstorm"));
        ["thunder", "thunderlightning", "thunderstorm"].iter().for_each(|k| let_come(WINTER, joaat(k), false));
        assert!(!kinds_on(&mut w, WINTER, FlowStyle::Natural, 40).keys().any(|k| k.contains("thunder")));
        reset();
        // Without the flow: what is shown for the title's, day by day.
        title::put_in(&mut w);
        w.season(WINTER);
        step(HURRICANES, -1);
        step(WEATHERS_FROM, 1);
        let_come(WINTER, TROPICAL_KIND, false);
        // No season mode: the Florida one has most winter rains dry.
        step(crate::settings::MODE, -1);
        let shown = |w: &World, of: &str| {
            let mut out = std::collections::BTreeSet::new();
            for day in 0..600 {
                let mut c = Climate { then: Some(title::date((20_000 + day) * 86_400 + 12 * 3600)), ..Climate::default() };
                // SAFETY: as in `World::new`.
                out.insert(w.names[unsafe { shown_in(&w.t, &mut c, w.ty(of)) } as usize]);
            }
            out
        };
        let any = |of: &std::collections::BTreeSet<&str>, what: &str| of.iter().any(|n| n.contains(what));
        let rains = shown(&w, "am_drizzle_w");
        assert!(any(&rains, "thunder_storm") && any(&rains, "heavyrain") && any(&rains, "_w") && !any(&rains, "tropical") && !any(&rains, "hurricane"), "{rains:?}");
        // The base types too, but not the one for drizzle: its sky is blue.
        assert!(rains.contains("shower") && rains.contains("rain") && !rains.contains("drizzle"), "{rains:?}");
        ["thunder", "thunderlightning", "thunderstorm", "drizzle", "fog", "clear", "scatteredclouds", "highpressure"].iter().for_each(|k| let_come(WINTER, joaat(k), false));
        let rains = shown(&w, "am_drizzle_w");
        assert!(!any(&rains, "thunder") && !any(&rains, "drizzle") && any(&rains, "shower"), "{rains:?}");
        let (fogs, clears) = (shown(&w, "am_fog_w"), shown(&w, "am_clear_w"));
        assert!(![&fogs, &clears].iter().any(|s| any(s, "fog") || any(s, "clear") || any(s, "highpressure") || any(s, "scattered")), "{fogs:?} {clears:?}");
        // Its own only: what is off is another one of its own.
        step(WEATHERS_FROM, 1);
        let (rains, clears) = (shown(&w, "am_drizzle_w"), shown(&w, "am_clear_w"));
        assert!(rains.iter().chain(&clears).all(|n| n.ends_with("_w") || !n.starts_with("am_")) && any(&rains, "am_shower_w"), "{rains:?} {clears:?}");
        reset();
        set_seasons_own(Default::default());
    }

    impl Flow {
        fn is_own_type(&self, ty: i32) -> bool {
            self.season.family_of(ty).is_some() || self.tropical == Some(ty) || ty == 15
        }
    }

    /// The title's functions for its schedule, as far as the forecast and the tick call them.
    mod title {
        use super::*;

        thread_local! {
            static BASE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        }

        /// Puts them in place of the title's.
        pub(super) fn put_in(w: &mut World) {
            BASE.set(w.t.base);
            let at = |f: usize| f.wrapping_sub(w.t.base);
            w.t.w.calls.days_since_year = at(days as *const () as usize);
            w.t.w.calls.add_seconds = at(add_seconds as *const () as usize);
            w.t.w.calls.diff_seconds = at(diff_seconds as *const () as usize);
            w.t.w.calls.eval_dynamic_at_date = at(eval as *const () as usize);
            w.t.w.calls.lock_mutex = at(lock as *const () as usize);
            w.t.w.calls.unlock_mutex = at(lock as *const () as usize);
            w.t.w.calls.start_overtime_weather = at(start_overtime as *const () as usize);
            w.t.w.calls.clear_forced_weather = at(clear_forced as *const () as usize);
            // SAFETY: inside the world's memory.
            unsafe { put(w.t.g(w.t.w.globals.transition_frac), 0.4f32) };
        }

        pub(super) fn sec(d: &DateTime) -> i64 {
            let (y, m) = (i64::from(d.year) - i64::from(d.month < 2), i64::from(d.month + 1));
            let year = y.rem_euclid(400);
            let of_year = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(d.day) - 1;
            let days = y.div_euclid(400) * 146_097 + year * 365 + year / 4 - year / 100 + of_year - 719_468;
            days * 86_400 + i64::from(d.hour * 3600 + d.minute * 60 + d.second)
        }

        pub(super) fn date(sec: i64) -> DateTime {
            let (days, s) = (sec.div_euclid(86_400), sec.rem_euclid(86_400) as i32);
            let mut d = DateTime { day: 1, year: 1970, hour: s / 3600, minute: s / 60 % 60, second: s % 60, ..DateTime::default() };
            let day = |d: &DateTime| self::sec(d).div_euclid(86_400);
            while day(&DateTime { year: d.year + 1, ..d }) <= days {
                d.year += 1;
            }
            while d.month < 11 && day(&DateTime { month: d.month + 1, ..d }) <= days {
                d.month += 1;
            }
            d.day += (days - day(&d)) as i32;
            d
        }

        extern "system" fn days(d: *const DateTime, _: u32) -> i32 {
            sec(unsafe { &*d }).div_euclid(86_400) as i32
        }

        extern "system" fn add_seconds(d: *mut DateTime, by: i32) -> u64 {
            unsafe { *d = date(sec(&*d) + i64::from(by)) };
            1
        }

        extern "system" fn diff_seconds(a: *const DateTime, b: *const DateTime) -> i32 {
            unsafe { (sec(&*b) - sec(&*a)) as i32 }
        }

        /// What the title's plan has at a time: each of a day's weathers comes in over the first part of its own.
        extern "system" fn eval(d: *mut DateTime, _: *mut SeasonDayState, out: *mut WeatherEvalOut) -> u64 {
            unsafe {
                let g = &crate::hooks::WEATHER.globals;
                let at = |rva: usize| BASE.get() + rva;
                let now = sec(&*d) + i64::from(get::<i32>(at(g.day_offset))) * 86_400;
                let set = *get::<*const SetEntry>(at(g.weather_sets_ptr)).add(get::<u32>(at(g.active_cycle_idx)) as usize);
                let days = *set.cycles.add(get::<u32>(at(g.active_season_idx)) as usize);
                let day = |n: i64| *get::<*const DayPattern>(at(g.day_patterns_ptr)).add(*days.days.add(n.rem_euclid(i64::from(days.count)) as usize) as usize);
                let (today, before) = (day(now.div_euclid(86_400)), day(now.div_euclid(86_400) - 1));
                let part = now.rem_euclid(86_400) as f32 / 86_400.0;
                let i = (0..usize::from(today.count_t)).find(|&i| *today.cum_times.add(i) > part).unwrap();
                let (from, prev) = match i {
                    0 => (0.0, *before.arr_b.add(usize::from(before.count_b) - 1)),
                    _ => (*today.cum_times.add(i - 1), *today.arr_b.add(i - 1)),
                };
                let len = (*today.cum_times.add(i) - from) * get::<f32>(at(g.transition_frac));
                *out = WeatherEvalOut { prev_type: prev, next_type: *today.arr_b.add(i), interp: ((part - from) / len).min(1.0) };
            }
            1
        }

        extern "system" fn lock(_: usize) {}

        extern "system" fn start_overtime(ty: u32, sec: f32, persist: u8) {
            let g = &crate::hooks::WEATHER.globals;
            let at = |rva: usize| BASE.get() + rva;
            // SAFETY: as in `put_in`.
            unsafe {
                put(at(g.over_type_idx), ty as i32);
                put(at(g.over_dur_ms), sec * 1000.0);
                put(at(g.over_rem_ms), sec * 1000.0);
                put(at(g.persist_after_over), persist);
            }
        }

        extern "system" fn clear_forced() -> u64 {
            // SAFETY: as in `put_in`.
            unsafe { put(BASE.get() + crate::hooks::WEATHER.globals.force_type_idx, -1i32) };
            start_overtime(u32::MAX, 0.0, 1);
            1
        }

        /// The title's own part of a tick, `sec` after the last one: a weather put over the others comes in and is
        /// held or handed over to its plan, and with none held it has what is planned.
        pub(super) fn update(w: &World, now: i64, sec: f32) {
            let g = &w.t.w.globals;
            // SAFETY: as in `put_in`.
            unsafe {
                let mut plan = WeatherEvalOut::default();
                w.t.eval_dynamic_at_date(&mut date(now), &mut SeasonDayState::default(), &mut plan);
                let over = get::<i32>(w.t.g(g.over_type_idx));
                let left = get::<f32>(w.t.g(g.over_rem_ms)) - sec * 1000.0;
                put(w.t.g(g.over_rem_ms), left);
                if over >= 0 && left <= 0.0 {
                    let lasts = get::<u8>(w.t.g(g.persist_after_over)) == 1;
                    clear_forced();
                    if lasts {
                        put(w.t.g(g.force_type_idx), over);
                        crate::sky::set_blend(w.t.base, over as usize, over as usize, 1.0);
                    } else if !plans(over) {
                        // It has no place for that one: held on, with what is planned coming in over it.
                        put(w.t.g(g.force_type_idx), over);
                        start_overtime(plan.next_type, 45.0, 0);
                    }
                }
                if get::<i32>(w.t.g(g.force_type_idx)) < 0 {
                    crate::sky::set_blend(w.t.base, plan.prev_type as usize, plan.next_type as usize, plan.interp);
                }
            }
        }

        /// A script, as the one for a sleep, wants nothing held any more.
        pub(super) fn lets_go(w: &World, now: i64) {
            // SAFETY: as in `put_in`.
            unsafe {
                let mut plan = WeatherEvalOut::default();
                w.t.eval_dynamic_at_date(&mut date(now), &mut SeasonDayState::default(), &mut plan);
                match get::<i32>(w.t.g(w.t.w.globals.force_type_idx)) {
                    ..0 => {}
                    held if plans(held) => _ = clear_forced(),
                    _ => start_overtime(plan.next_type, 45.0, 0),
                }
            }
        }

        /// Whether the season on now has that type.
        unsafe fn plans(ty: i32) -> bool {
            unsafe {
                let g = &crate::hooks::WEATHER.globals;
                let at = |rva: usize| BASE.get() + rva;
                let set = *get::<*const SetEntry>(at(g.weather_sets_ptr)).add(get::<u32>(at(g.active_cycle_idx)) as usize);
                let days = *set.cycles.add(get::<u32>(at(g.active_season_idx)) as usize);
                (0..usize::from(days.count)).any(|d| {
                    let day = *get::<*const DayPattern>(at(g.day_patterns_ptr)).add(*days.days.add(d) as usize);
                    (0..usize::from(day.count_b)).any(|j| *day.arr_b.add(j) as i32 == ty)
                })
            }
        }

        #[test]
        fn dates_are_dates() {
            for (day, d, m, y) in [(0, 1, 1, 1970), (58, 28, 2, 1970), (59, 1, 3, 1970), (789, 29, 2, 1972), (20_000, 4, 10, 2024), (11_016, 29, 2, 2000)] {
                let at = date(day * 86_400 + 3723);
                assert_eq!((at.day, at.month + 1, at.year, at.hour, at.minute, at.second), (d, m, y, 1, 2, 3), "{day}");
                assert_eq!(sec(&at), day * 86_400 + 3723);
            }
        }
    }

    /// Switched off, the preview lets go of its weather at once, also of one that this season lacks. The title would
    /// hold that on, and the rain fix would let it rain, long after another sky has come in.
    #[test]
    fn a_preview_lets_go_at_once() {
        use crate::settings::{FLOW, set_preview_type, step};
        const FRAME: f32 = 0.05;
        let _one = crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        // By the menu or by a mission, with the flow or without it, and with its fade over or not yet.
        for round in 0..24 {
            let (name, by_mission, flow, early) = (["am_rain_su", "am_rain_sp", "rain"][round / 8], round & 4 != 0, round & 2 != 0, round & 1 != 0);
            crate::settings::reset();
            step(FLOW, if flow { 0 } else { 1 });
            let mut w = World::new();
            title::put_in(&mut w);
            *CLIMATE.lock().unwrap() = None;
            let ty = w.ty(name);
            let mut now = 20_000 * 86_400 + 11 * 3600;
            let mut frames = |sec: f32, mission: bool| -> Vec<((i32, i32, f32), [i32; 2])> {
                let frame = |i: usize| unsafe {
                    // As much later for the fade as for the title.
                    with(|c| c.ramp.iter_mut().for_each(|r| r.start -= std::time::Duration::from_secs_f32(FRAME)));
                    now += i64::from(i % 5 < 3);
                    let (clk, g) = (title::date(now), &w.t.w.globals);
                    put(w.t.g(g.clock), clk);
                    put(w.t.g(g.on_mission_flag), u8::from(mission));
                    title::update(&w, now, FRAME);
                    remap_types(&w.t);
                    super::super::note_shown(&w.t);
                    preview(&w.t, &Now { clk, quiet: !mission, mission, mission_weather: mission_weather(&w.t) });
                    let shown = crate::sky::blend_now(w.t.base);
                    (shown.unwrap(), [g.force_type_idx, g.over_type_idx].map(|rva| get(w.t.g(rva))))
                };
                (0..(sec / FRAME) as usize).map(frame).collect()
            };
            frames(3.0, false);
            set_preview_type(Some(ty));
            let on = frames(if early { 1.0 } else { PREVIEW_FADE_SEC + 2.0 }, false);
            assert!(early || on.last() == Some(&((ty, ty, 1.0), [ty, -1])), "{round}: {:?}", on.last());
            if !by_mission {
                set_preview_type(None);
            }
            let off = frames(60.0, by_mission);
            assert!(off.iter().all(|f| f.1 == [-1; 2]), "{round}: held on");
            // It fades, and then it is gone, unless it is one of this season's.
            let part = |f: &((i32, i32, f32), _)| (if f.0.0 == ty { 1.0 - f.0.2 } else { 0.0 }) + if f.0.1 == ty { f.0.2 } else { 0.0 };
            let parts: Vec<f32> = off.iter().map(part).collect();
            assert!(parts.windows(2).take(100).all(|p| (p[0] - p[1]).abs() < 0.05 && (early || p[1] <= p[0])) && (early || parts[1] > 0.99), "{round}: {:?}", &parts[..20]);
            assert!(name == "am_rain_su" || parts[((PREVIEW_FADE_SEC + 2.0) / FRAME) as usize..].iter().all(|p| *p == 0.0), "{round}");
        }
        *CLIMATE.lock().unwrap() = None;
        crate::settings::reset();
    }

    /// The one that is held goes with the one that comes in after it, where that is switched off or a mission begins before it is there: the title would hold it for the
    /// whole mission.
    #[test]
    fn nothing_is_held_on_below_a_weather_that_comes_in() {
        use crate::settings::{FLOW, set_preview_type, step};
        let _one = crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        for round in 0..16 {
            let (by_mission, flow, after) = (round & 1 != 0, round & 2 != 0, [1, 20, 60, 110][round / 4]);
            crate::settings::reset();
            step(FLOW, if flow { 0 } else { 1 });
            let mut w = World::new();
            title::put_in(&mut w);
            *CLIMATE.lock().unwrap() = None;
            let [first, second] = ["am_rain_sp", "am_clear_w"].map(|name| w.ty(name));
            let mut now = 20_000 * 86_400 + 11 * 3600;
            let mut run = |frames: usize| (0..frames).map(|i| { now += i64::from(i % 5 < 3); frame(&w, now) }).last().unwrap();
            set_preview_type(Some(first));
            assert_eq!(run(160), ((first, first, 1.0), [first, -1]), "{round}");
            set_preview_type(Some(second));
            assert_eq!(run(after).1, [first, -1], "{round}: it is held below the other");
            set_preview_type(None);
            if by_mission {
                // SAFETY: inside the world's memory.
                unsafe {
                    put(w.t.g(w.t.w.globals.on_mission_flag), 1u8);
                    preview(&w.t, &Now { clk: title::date(20_000 * 86_400), quiet: false, mission: true, mission_weather: true });
                }
            }
            assert_eq!(run(1).1, [-1; 2], "{round}");
            let is = run(200).0;
            assert!(![is.0, is.1].iter().any(|ty| [first, second].contains(ty)), "{round}: {is:?}");
        }
        *CLIMATE.lock().unwrap() = None;
        crate::settings::reset();
    }

    /// A twentieth of a second of the title's and then of ours, at `now`: what is on screen after it, and what is held
    /// and comes in over it.
    fn frame(w: &World, now: i64) -> ((i32, i32, f32), [i32; 2]) {
        const FRAME: std::time::Duration = std::time::Duration::from_millis(50);
        let (clk, g) = (title::date(now), &w.t.w.globals);
        // As much later for ours as for the title.
        with(|c| {
            c.ramp.iter_mut().for_each(|r| r.start -= FRAME);
            c.preview_lost.iter_mut().chain(&mut c.jumped).chain(&mut c.held_again).for_each(|at| *at -= FRAME);
        });
        // SAFETY: as in `World::new`.
        unsafe {
            put(w.t.g(g.clock), clk);
            title::update(w, now, FRAME.as_secs_f32());
            remap_types(&w.t);
            super::super::note_shown(&w.t);
            preview(&w.t, &Now { clk, quiet: true, mission: false, mission_weather: false });
            (shown_last().unwrap(), [g.force_type_idx, g.over_type_idx].map(|rva| get(w.t.g(rva))))
        }
    }

    /// Whoever picks one weather after the other, however quickly, sees each go over from what is on screen: nothing jumps, and the last one is there after some 6 seconds. The
    /// schedule's comes back as smoothly.
    #[test]
    fn one_picked_after_the_other_does_not_jump() {
        use crate::settings::{FLOW, set_preview_type, step};
        let _one = crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        let picks = ["am_sunny_su", "am_rain_su", "fog", "am_sunny_sp", "am_thunder_storm_su", "overcast"];
        for (round, waits) in [0.3f32, 0.9, 2.2, 3.1, 4.6, 7.0].into_iter().enumerate() {
            crate::settings::reset();
            step(FLOW, i32::from(round % 2 == 0));
            let mut w = World::new();
            title::put_in(&mut w);
            *CLIMATE.lock().unwrap() = None;
            let mut now = 20_000 * 86_400 + 12 * 3600;
            let mut last: Option<Vec<f32>> = None;
            let mut run = |now: &mut i64, secs: f32, what: &str| {
                let mut is = ((0, 0, 0.0), [0; 2]);
                for i in 0..(secs / 0.05) as usize {
                    *now += i64::from(i % 5 < 3);
                    is = frame(&w, *now);
                    let mut parts = vec![0.0f32; w.names.len()];
                    parts[is.0.0 as usize] += 1.0 - is.0.2;
                    parts[is.0.1 as usize] += is.0.2;
                    let most = last.as_ref().map_or(0.0, |last| last.iter().zip(&parts).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max));
                    assert!(most < 0.03, "{round}, {what}, {i}: {most}");
                    last = Some(parts);
                }
                is
            };
            run(&mut now, 3.0, "before");
            for name in picks {
                set_preview_type(Some(w.ty(name)));
                run(&mut now, waits, name);
            }
            let ty = w.ty(picks[5]);
            assert_eq!(run(&mut now, 6.5, "the last"), ((ty, ty, 1.0), [ty, -1]), "{round}");
            set_preview_type(None);
            assert_eq!(run(&mut now, 20.0, "off").1, [-1; 2], "{round}");
        }
        *CLIMATE.lock().unwrap() = None;
        crate::settings::reset();
    }

    /// A sleep lets go of what is held, just before the clock jumps, with that or just after it. The preview's weather
    /// is held on all the same, as the menu says that it stays. When another menu puts its own on, the preview is over
    /// soon, and that one stays.
    #[test]
    fn a_preview_stays_on_over_a_sleep() {
        use crate::settings::{FLOW, preview_type, set_preview_type, step};
        let _one = crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        for round in 0..24 {
            let (name, flow, lets_go) = (["am_sunny_su", "am_sunny_sp", "rain"][round / 8], round & 4 == 0, [57usize, 0, 3, 100][round & 3]);
            crate::settings::reset();
            step(FLOW, if flow { 0 } else { 1 });
            let mut w = World::new();
            title::put_in(&mut w);
            *CLIMATE.lock().unwrap() = None;
            let (ty, other) = (w.ty(name), w.ty("am_rain_su"));
            let mut now = 20_000 * 86_400 + 20 * 3600;
            let run = |now: &mut i64, frames: usize| (0..frames).map(|i| { *now += i64::from(i % 5 < 3); frame(&w, *now) }).last().unwrap();
            run(&mut now, 60);
            set_preview_type(Some(ty));
            let on = ((ty, ty, 1.0), [ty, -1]);
            assert_eq!(run(&mut now, 140), on, "{round}");
            // The sleep, twice.
            for _ in 0..2 {
                for i in 0..200 {
                    if i == lets_go {
                        title::lets_go(&w, now);
                    }
                    if i == 60 {
                        now += 11 * 3600;
                    }
                    let is = run(&mut now, 1);
                    // (He sees nothing of the first seconds after it.)
                    assert!(i < 60 + 79 || is.0.0 == ty && is.0.1 == ty, "{round}, {i}: {is:?}");
                }
                assert_eq!((run(&mut now, 60), preview_type()), (on, Some(ty)), "{round}");
            }
            // SAFETY: as in `World::new`.
            unsafe { w.t.start_overtime_weather(other as u32, 3.0, 1) };
            run(&mut now, 150);
            assert_eq!(preview_type(), Some(ty));
            assert_eq!((run(&mut now, 100), preview_type(), with(|c| c.preview)), (((other, other, 1.0), [other, -1]), None, None), "{round}");
        }
        *CLIMATE.lock().unwrap() = None;
        crate::settings::reset();
    }

    /// A script of the title's that ends lets go of whatever is held, now and then more than once. The weather that the menu holds stays on, and nothing of that is
    /// seen. Who lets go of it again some seconds later means it.
    #[test]
    fn a_script_that_ends_does_not_end_a_preview() {
        use crate::settings::{FLOW, preview_type, set_preview_type, step};
        let _one = crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        for round in 0..12 {
            let (name, flow, often) = (["am_sunny_su", "am_sunny_sp", "rain"][round / 4], round & 2 == 0, [1usize, 15][round & 1]);
            crate::settings::reset();
            step(FLOW, if flow { 0 } else { 1 });
            let mut w = World::new();
            title::put_in(&mut w);
            *CLIMATE.lock().unwrap() = None;
            let ty = w.ty(name);
            let mut now = 20_000 * 86_400 + 12 * 3600;
            let run = |now: &mut i64, frames: usize| (0..frames).map(|i| { *now += i64::from(i % 5 < 3); frame(&w, *now) }).last().unwrap();
            run(&mut now, 60);
            set_preview_type(Some(ty));
            let on = ((ty, ty, 1.0), [ty, -1]);
            assert_eq!(run(&mut now, 140), on, "{round}");
            for _ in 0..3 {
                for i in 0..260 {
                    if i < often {
                        title::lets_go(&w, now);
                    }
                    let is = run(&mut now, 1);
                    assert!(is.0.0 == ty && is.0.1 == ty, "{round}, {i}: {is:?}");
                }
                assert_eq!((run(&mut now, 1), preview_type()), (on, Some(ty)), "{round}");
            }
            title::lets_go(&w, now);
            run(&mut now, 80);
            assert_eq!(preview_type(), Some(ty), "{round}");
            title::lets_go(&w, now);
            run(&mut now, 80);
            assert_eq!((preview_type(), with(|c| c.preview)), (None, None), "{round}");
        }
        *CLIMATE.lock().unwrap() = None;
        crate::settings::reset();
    }

    /// The title lets go of a weather that this season lacks: it lets what it has planned come in over it for 45
    /// seconds. From that the flow goes on, not from the one that was held.
    #[test]
    fn what_came_in_over_it_stays() {
        let _one = crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        for (seed, held) in ["am_sunny_sp", "rain", "am_mission_kidnap"].into_iter().cycle().take(30).enumerate() {
            crate::settings::reset();
            CHANCE.set(1 + seed as u64 * 7919);
            let mut w = World::new();
            title::put_in(&mut w);
            *CLIMATE.lock().unwrap() = Some(Climate { missions: vec![(w.ty("am_mission_kidnap"), 1)], ..Climate::default() });
            let mut now = 20_000 * 86_400 + (seed as i64 * 5 % 24) * 3600;
            // How much there is of each type, and whether something comes in over them.
            let run = |now: &mut i64, frames: usize| -> Vec<_> {
                let g = &w.t.w.globals;
                let mut one = |i: usize| {
                    *now += i64::from(i % 5 < 3);
                    let over = frame(&w, *now).1[1];
                    // SAFETY: as in `World::new`.
                    let ((a, b, p), laid) = unsafe { (crate::sky::blend_now(w.t.base).unwrap(), 1.0 - get::<f32>(w.t.g(g.over_rem_ms)) / get::<f32>(w.t.g(g.over_dur_ms))) };
                    let (mut parts, laid) = (vec![0.0f32; w.names.len()], if over < 0 { 0.0 } else { laid });
                    parts[a as usize] += (1.0 - p) * (1.0 - laid);
                    parts[b as usize] += p * (1.0 - laid);
                    parts[over.max(0) as usize] += laid;
                    (parts, over)
                };
                (0..frames).map(&mut one).collect()
            };
            run(&mut now, 60);
            // SAFETY: as in `World::new`.
            unsafe { w.t.start_overtime_weather(w.ty(held) as u32, 3.0, 1) };
            run(&mut now, 200);
            title::lets_go(&w, now);
            let seen = run(&mut now, 2000);
            let came = seen.iter().position(|s| s.1 < 0).unwrap();
            assert!((890..=902).contains(&came), "{held}: {came}");
            for (i, s) in seen.windows(2).enumerate() {
                let most = s[0].0.iter().zip(&s[1].0).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
                assert!(most < 0.05, "{seed}, {held}, {i}: {most}");
            }
        }
        *CLIMATE.lock().unwrap() = None;
        crate::settings::reset();
    }

    /// What a script or another menu puts on while a rare one still comes in is left on, and the rare one ends.
    #[test]
    fn a_weather_put_on_while_a_rare_one_comes_in_stays() {
        let _one = crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        crate::settings::reset();
        crate::wonders::tests::none();
        let mut w = World::new();
        title::put_in(&mut w);
        *CLIMATE.lock().unwrap() = None;
        let its = w.ty("am_sunny_su");
        let (g, clk) = (w.t.w.globals, title::date(20_000 * 86_400 + 11 * 3600));
        // SAFETY: inside the world's memory.
        let look = || unsafe {
            let now = Now { clk, quiet: true, mission: false, mission_weather: false };
            wonders(&w.t, &now);
            preview(&w.t, &now);
        };
        let set = |rva: usize, is: i32| unsafe { put(w.t.g(rva), is) };
        crate::wonders::toggle(0);
        (0..5).for_each(|_| look());
        assert!(crate::wonders::holds().is_some() && with(|c| c.ramp.is_some() && c.preview_kind == WONDER));
        set(g.over_type_idx, its);
        look();
        assert!(crate::wonders::holds().is_some(), "not at the first look");
        with(|c| c.preview_lost = Instant::now().checked_sub(LOST_COMING * 2));
        look();
        look();
        assert!(crate::wonders::on().is_none() && with(|c| c.preview.is_none()));
        // SAFETY: as above.
        assert_eq!(unsafe { get::<i32>(w.t.g(g.over_type_idx)) }, its);
        // But what comes in as the clock jumps does so by itself, and the rare one goes on after it, too.
        crate::wonders::tests::none();
        *CLIMATE.lock().unwrap() = None;
        set(g.over_type_idx, -1);
        crate::wonders::toggle(0);
        (0..5).for_each(|_| look());
        with(|c| c.jumped = Some(Instant::now()));
        set(g.over_type_idx, its);
        (0..5).for_each(|_| look());
        with(|c| (c.jumped, c.preview_lost) = (Instant::now().checked_sub(LOST_FOR * 2), c.preview_lost.and_then(|at| at.checked_sub(LOST_COMING * 2))));
        (0..5).for_each(|_| look());
        assert!(crate::wonders::holds().is_some() && with(|c| c.preview.is_some()));
        crate::wonders::tests::none();
        *CLIMATE.lock().unwrap() = None;
        crate::settings::reset();
    }

    /// A rare weather of several acts has another type of weather on in each. What was held for the last act is no lock that was left behind.
    #[test]
    fn the_last_acts_weather_is_not_let_go_while_the_next_comes_in() {
        const FRAME: std::time::Duration = std::time::Duration::from_millis(50);
        let _one = crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        for name in ["Whiteout", "Green sky", "Eye of the hurricane"] {
            crate::settings::reset();
            crate::settings::step(crate::settings::FLOW, 1);
            crate::wonders::tests::none();
            let mut w = World::new();
            title::put_in(&mut w);
            *CLIMATE.lock().unwrap() = None;
            let g = w.t.w.globals;
            let mut now = 20_000 * 86_400 + 22 * 3600;
            crate::wonders::toggle(crate::wonders::ALL.iter().position(|w| w.name == name).unwrap());
            let mut forced = Vec::new();
            for i in 0..20 * 240 {
                // SAFETY: inside the world's memory.
                let force = unsafe {
                    with(|c| {
                        c.ramp.iter_mut().for_each(|r| r.start -= FRAME);
                        c.preview_lost.iter_mut().chain(&mut c.jumped).chain(&mut c.held_again).for_each(|at| *at -= FRAME);
                    });
                    now += 1;
                    let clk = title::date(now);
                    put(w.t.g(g.clock), clk);
                    title::update(&w, now, FRAME.as_secs_f32());
                    remap_types(&w.t);
                    super::super::note_shown(&w.t);
                    let now = Now { clk, quiet: false, mission: false, mission_weather: false };
                    let look = crate::wonders::Now { mission: false, quiet: false, snow: false, white: false, picture: true, open: 1.0, hour: 22.0, sun: None, season: 0, on: 1 };
                    crate::wonders::tick(FRAME.as_secs_f32(), look, 0, |name| crate::sky::type_named(w.t.base, name));
                    preview(&w.t, &now);
                    get::<i32>(w.t.g(g.force_type_idx))
                };
                if crate::wonders::on().is_none() {
                    break;
                }
                assert!(force < 0 || holds(force), "{name}, {i}: #{force}");
                if force >= 0 && forced.last() != Some(&force) {
                    forced.push(force);
                }
            }
            assert!(forced.len() > 1, "{name}: {forced:?}");
        }
        crate::wonders::tests::none();
        *CLIMATE.lock().unwrap() = None;
        crate::settings::reset();
    }

    /// What somebody else has held or lets come in while a fade of ours is on, in or out: once it is there it is on the screen, and stays; and till then nothing jumps.
    #[test]
    fn whatever_is_put_on_during_a_fade_is_seen() {
        const FRAME: std::time::Duration = std::time::Duration::from_millis(50);
        let _one = crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        let dust = crate::wonders::ALL.iter().position(|w| w.name == "Sahara dust").unwrap();
        // In its fade in, up to its last moment, and in its fade out; at once, only held, or over so many seconds.
        for round in 0..7 * 5 {
            let (at, takes) = ([(false, 5usize), (false, 20), (false, 40), (false, 58), (true, 5), (true, 30), (true, 58)][round % 7], [None, Some(0.0f32), Some(0.5), Some(3.0), Some(30.0)][round / 7]);
            crate::settings::reset();
            crate::settings::step(crate::settings::FLOW, 1);
            crate::wonders::tests::none();
            let mut w = World::new();
            title::put_in(&mut w);
            *CLIMATE.lock().unwrap() = None;
            let (g, other) = (w.t.w.globals, w.ty("am_rain_su"));
            let mut now = 20_000 * 86_400 + 12 * 3600;
            // How much of the picture is each of them, with the title's own fade over ours.
            let mut frame = || unsafe {
                with(|c| {
                    c.ramp.iter_mut().for_each(|r| r.start -= FRAME);
                    c.preview_lost.iter_mut().chain(&mut c.jumped).chain(&mut c.held_again).for_each(|at| *at -= FRAME);
                });
                now += 1;
                let clk = title::date(now);
                put(w.t.g(g.clock), clk);
                title::update(&w, now, FRAME.as_secs_f32());
                remap_types(&w.t);
                super::super::note_shown(&w.t);
                let now = Now { clk, quiet: false, mission: false, mission_weather: false };
                wonders(&w.t, &now);
                preview(&w.t, &now);
                let ((from, to, p), over) = (crate::sky::blend_now(w.t.base).unwrap(), get::<i32>(w.t.g(g.over_type_idx)));
                let laid = if over < 0 { 0.0 } else { 1.0 - (get::<f32>(w.t.g(g.over_rem_ms)) / get::<f32>(w.t.g(g.over_dur_ms))).clamp(0.0, 1.0) };
                let mut parts = [0.0f32; 256];
                parts[from as usize] += (1.0 - p) * (1.0 - laid);
                parts[to as usize] += p * (1.0 - laid);
                parts[over.max(0) as usize] += laid;
                parts
            };
            (0..60).for_each(|_| _ = frame());
            crate::wonders::toggle(dust);
            if at.0 {
                (0..600).for_each(|_| _ = frame());
                crate::wonders::stop();
            }
            let mut was = (0..at.1).map(|_| frame()).last().unwrap();
            // SAFETY: inside the world's memory.
            unsafe {
                match takes {
                    None => put(w.t.g(g.force_type_idx), other),
                    Some(sec) => w.t.start_overtime_weather(other as u32, sec, 1),
                }
            }
            for i in 0..1000 {
                let is = frame();
                let step = was.iter().zip(&is).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
                assert!(step < 0.1 || takes.is_none_or(|sec| sec < 1.0), "{at:?}, {takes:?}, {i}: {step}");
                was = is;
            }
            assert!(was[other as usize] > 0.99 && crate::wonders::on().is_none(), "{at:?}, {takes:?}: {}", was[other as usize]);
            // SAFETY: as above.
            assert_eq!(unsafe { get::<i32>(w.t.g(g.force_type_idx)) }, other);
        }
        crate::wonders::tests::none();
        *CLIMATE.lock().unwrap() = None;
        crate::settings::reset();
    }

    /// The weather that a rare one came out of by itself is there again after it, with as long to go as it had; after one that clears up it is fair. On screen nothing jumps.
    #[test]
    fn the_flow_waits_for_a_rare_weather() {
        const FRAME: f32 = 0.1;
        let _one = crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        crate::colours::PRETEND.set(true);
        for (round, (name, clears)) in [("Sahara dust", false), ("Green sky", true), ("Lightning storm", false)].into_iter().enumerate() {
            crate::settings::reset();
            crate::settings::choose(crate::settings::RARE, 3);
            crate::settings::choose(crate::settings::RARE_SEASONS, 1);
            crate::wonders::tests::comes_next(name);
            CHANCE.set(77 + round as u64);
            let mut w = World::new();
            title::put_in(&mut w);
            w.season(EARLY);
            *CLIMATE.lock().unwrap() = None;
            let g = w.t.w.globals;
            // How much of the picture is each of them.
            let frame = |now: i64| unsafe {
                with(|c| c.ramp.iter_mut().for_each(|r| r.start -= std::time::Duration::from_secs_f32(FRAME)));
                let clk = title::date(now);
                put(w.t.g(g.clock), clk);
                title::update(&w, now, FRAME);
                remap_types(&w.t);
                super::super::note_shown(&w.t);
                let now = Now { clk, quiet: get::<i32>(w.t.g(g.force_type_idx)) < 0 && get::<i32>(w.t.g(g.over_type_idx)) < 0, mission: false, mission_weather: false };
                crate::wonders::tick(FRAME, for_wonders(&w.t, &now), by_chance(), |name| crate::sky::type_named(w.t.base, name));
                preview(&w.t, &now);
                let (from, to, p) = crate::sky::blend_now(w.t.base).unwrap();
                let mut parts = [0.0f32; 256];
                parts[from as usize] += 1.0 - p;
                parts[to.max(0) as usize] += p;
                parts
            };
            let flow = |now: i64| with(|c| c.flow.as_ref().map(|f| (f.types[1], f.chain.to(), f.chain.waits(now)))).unwrap();
            let mut now = 20_000 * 86_400 + 9 * 3600;
            let mut frames = 0;
            while crate::wonders::on().is_none() {
                (now, frames) = (now + 20, frames + 1);
                frame(now);
                assert!(frames < 60_000, "{name}");
            }
            assert!(crate::wonders::came_by_itself() && crate::wonders::ALL[crate::wonders::on().unwrap()].name == name);
            let (before, began) = (flow(now), now);
            let mut was = frame(now);
            let mut on = 0;
            for i in 0..12_000 {
                now += 1;
                let is = frame(now);
                let step = was.iter().zip(&is).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
                assert!(step < 0.05, "{name}, {i}: {step}");
                was = is;
                on += i64::from(crate::wonders::on().is_some());
                if crate::wonders::on().is_none() && now - began > on + 500 {
                    break;
                }
            }
            let after = flow(now);
            assert!((1000..9000).contains(&on), "{name}: {on}");
            if clears {
                assert!(matches!(after.1, Family::Few | Family::Clear) && was[after.0 as usize] > 0.99, "{name}: {before:?} {after:?}");
            } else {
                assert_eq!((after.0, after.1), (before.0, before.1), "{name}");
                // (It looks every ten minutes whether it goes on.)
                let off = (before.2 - after.2 - (now - began - on)).rem_euclid(600);
                assert!(was[after.0 as usize] > 0.99 && (off <= 30 || off >= 570), "{name}: {before:?} {after:?}, {on} of {}", now - began);
            }
        }
        crate::colours::PRETEND.set(false);
        crate::wonders::tests::none();
        *CLIMATE.lock().unwrap() = None;
        crate::settings::reset();
    }

    /// The title, its script and its light in one, frame by frame, for [`nothing_is_left_of_a_rare_weather`].
    struct Play {
        w: World,
        api: crate::vh::Api,
        now: Instant,
        /// How many frames there were, for how many more of them all stands still, and for how many only the script does.
        n: u64,
        stands: u32,
        no_script: u32,
        open: bool,
        mission: bool,
        /// Whether something can be shown in the sky, whether it is known how high the sun is, and its way by the season ([`crate::wonders::tests::over_florida`]).
        picture: bool,
        known: bool,
        north: f32,
        /// What a save that is on is to put back.
        saves: Option<Option<f32>>,
        /// The weathers that somebody else has put on.
        theirs: Vec<i32>,
        /// For how many frames a time lapse has gone on, and the clock been at rest.
        lapses: u32,
        rests: u32,
        own: Vec<(u16, f32)>,
        values: Vec<(u16, f32)>,
        did: Vec<String>,
    }

    impl Play {
        const FRAME: f32 = 0.05;
        const LASTS: std::time::Duration = std::time::Duration::from_millis(50);

        fn held(&self) -> [i32; 2] {
            let g = &self.w.t.w.globals;
            // SAFETY: inside the world's memory.
            [g.force_type_idx, g.over_type_idx].map(|rva| unsafe { get::<i32>(self.w.t.g(rva)) })
        }

        fn frame(&mut self) {
            use crate::{clock::tests as clock, wonders::tests as wonders};
            (self.n, self.now) = (self.n + 1, self.now + Self::LASTS);
            if self.stands == 0 {
                let at = clock::is().0 + i64::from(self.n % 5 < 3);
                clock::anothers(at);
                self.weather(at);
                if self.no_script == 0 {
                    clock::script(&self.api, self.open, self.now);
                    crate::wonders::frame(&self.api);
                }
                // The clock was set lately by the time of this test, not by that of whoever runs it.
                self.rests = if clock::is().1 { self.rests + 1 } else { 0 };
                clock::pretend_set(self.rests < 20);
                self.lapses = if crate::clock::lapses().is_some() && self.no_script == 0 { self.lapses + 1 } else { 0 };
                assert!(self.lapses < 600, "the clock runs on and on: {:?}", self.did);
            }
            (self.stands, self.no_script) = (self.stands.saturating_sub(1), self.no_script.saturating_sub(1));
            self.values = self.own.clone();
            crate::colours::frame(Self::FRAME, &mut self.values);
            assert!(self.values.iter().all(|v| v.1.is_finite()), "{:?}: {:?}", self.did, self.values);
            assert!(wonders::SHOWN.get().is_none_or(|s| s.fast.is_finite() && s.numbers.iter().all(|n| n.is_finite())), "{:?}: {:?}", self.did, wonders::SHOWN.get());
            assert!(wonders::waited() < 91.0, "it waits for good: {:?}", self.did);
        }

        /// The weather's part of a frame.
        fn weather(&mut self, at: i64) {
            let (t, g, clk) = (&self.w.t, &self.w.t.w.globals, title::date(at));
            with(|c| {
                let all = c.ramp.iter_mut().map(|r| &mut r.start).chain(&mut c.preview_lost).chain(&mut c.jumped).chain(&mut c.held_again);
                // (Windows knows no time from before it was started.)
                all.for_each(|at| *at = at.checked_sub(Self::LASTS).unwrap_or(*at));
            });
            crate::wonders::tests::SUN.set(self.known.then(|| crate::wonders::tests::over_florida(self.north, at)));
            CHANCE.set(self.n.wrapping_mul(7919) | 1);
            // SAFETY: inside the world's memory.
            unsafe {
                put(t.g(g.clock), clk);
                put(t.g(g.on_mission_flag), u8::from(self.mission));
                title::update(&self.w, at, Self::FRAME);
                remap_types(t);
                super::super::note_shown(t);
                if with(|c| c.save_depth) == 0 {
                    let quiet = !self.mission && self.held() == [-1; 2];
                    let now = Now { clk, quiet, mission: self.mission, mission_weather: mission_weather(t) };
                    let look = crate::wonders::Now { sun: crate::wonders::tests::SUN.get(), picture: self.picture, ..for_wonders(t, &now) };
                    crate::wonders::tick(Self::FRAME, look, by_chance(), |name| crate::sky::type_named(t.base, name));
                    preview(t, &now);
                    snow(t, &now);
                }
                let (from, to, p) = crate::sky::blend_now(t.base).unwrap();
                let known = 0..self.w.names.len() as i32;
                assert!(known.contains(&from) && known.contains(&to) && (0.0..=1.0).contains(&p), "{from} {to} {p}: {:?}", self.did);
            }
        }

        fn frames(&mut self, secs: f32) {
            (0..(secs / Self::FRAME) as u32).for_each(|_| self.frame());
        }

        /// One of all that can happen, by these numbers.
        fn happens(&mut self, mut up_to: impl FnMut(u64) -> u64) {
            use crate::settings as s;
            use crate::{clock::tests as clock, wonders};
            let t = &self.w.t;
            let any = |up_to: &mut dyn FnMut(u64) -> u64| up_to(self.w.names.len() as u64) as i32;
            let what = match up_to(31) {
                0..=7 => {
                    let which = up_to(wonders::ALL.len() as u64) as usize;
                    // As the menu does it.
                    s::set_preview_kind(None);
                    s::set_preview_type(None);
                    wonders::toggle(which);
                    format!("{} from the menu", wonders::ALL[which].name)
                }
                8 => {
                    wonders::stop();
                    s::set_preview_kind(None);
                    s::set_preview_type(None);
                    "off in the menu".to_owned()
                }
                9 => {
                    let ty = any(&mut up_to);
                    wonders::stop();
                    s::set_preview_kind(None);
                    s::set_preview_type(Some(ty));
                    format!("type {ty} from the menu")
                }
                10 => {
                    let ty = any(&mut up_to);
                    // SAFETY: inside the world's memory.
                    let kind = unsafe { crate::sky::kind_of(t.base, ty) };
                    wonders::stop();
                    s::set_preview_type(None);
                    s::set_preview_kind(kind);
                    format!("kind {kind:?} from the menu")
                }
                11 | 12 if !self.mission => {
                    self.mission = true;
                    let own = up_to(2) == 0;
                    if own {
                        let its = self.w.ty("am_mission_kidnap");
                        self.theirs.push(its);
                        // SAFETY: as above.
                        unsafe { t.start_overtime_weather(its as u32, up_to(4) as f32, 1) };
                    }
                    format!("a mission begins, with a weather of its own: {own}")
                }
                11..=13 if self.mission => {
                    self.mission = false;
                    title::lets_go(&self.w, clock::is().0);
                    "the mission ends".to_owned()
                }
                14 => {
                    if let Some(mine) = self.saves.take() {
                        // SAFETY: as above.
                        unsafe { after_save(t, mine) };
                    }
                    on_load();
                    // SAFETY: as above.
                    unsafe { let_go(t) };
                    clock::anothers(20_000 * 86_400 + up_to(20 * 86_400) as i64);
                    self.w.season(up_to(8) as usize);
                    season_switched(super::super::GATE_LOADED);
                    self.mission = false;
                    "a load".to_owned()
                }
                15 => {
                    let by = up_to(48) as i64 * 1800 - 6 * 3600;
                    clock::anothers(clock::is().0 + by);
                    format!("somebody sets the clock by {by} s")
                }
                16 => {
                    title::lets_go(&self.w, clock::is().0);
                    if up_to(2) == 0 {
                        self.frames(2.0);
                    }
                    clock::anothers(clock::is().0 + 8 * 3600);
                    "a sleep".to_owned()
                }
                17 => {
                    self.stands = up_to(200) as u32;
                    format!("all stands still for {} frames", self.stands)
                }
                18 => {
                    self.no_script = up_to(200) as u32;
                    format!("no script for {} frames", self.no_script)
                }
                19 => {
                    self.open = !self.open;
                    format!("the menu is open: {}", self.open)
                }
                20 | 21 => {
                    let by = up_to(80) as i32 - 40;
                    crate::clock::pick(by);
                    crate::clock::set();
                    format!("the clock set by {by} steps")
                }
                22 | 23 => {
                    const SOME: [usize; 9] = [s::RARE, s::RARE, s::RARE_SEASONS, s::CLOCK_SPEED, s::FLOW, s::WEATHERS_FROM, s::SNOW, s::STORMS, s::FLOW_OVERRIDE];
                    let i = SOME[up_to(SOME.len() as u64) as usize];
                    s::choose(i, up_to(s::CHOICES[i].choices.len() as u64) as u8);
                    format!("{} is {}", s::CHOICES[i].key, s::CHOICES[i].choices[usize::from(s::value(i))])
                }
                24 => {
                    let which = up_to(wonders::ALL.len() as u64) as usize;
                    s::toggle(s::Ticks::Rare, wonders::key(which));
                    format!("{} comes by itself: {}", wonders::ALL[which].name, wonders::comes(which))
                }
                25 => {
                    let (rank, chosen) = (up_to(8) as usize, up_to(2) == 0);
                    if chosen {
                        shift_day(up_to(1000));
                    }
                    self.w.season(rank);
                    season_switched(super::super::GATE_CHOSEN);
                    format!("season {rank}, chosen in the menu: {chosen}")
                }
                26 => {
                    let (ty, secs) = (any(&mut up_to), [0.0, 0.5, 3.0, 30.0][up_to(4) as usize]);
                    self.theirs.push(ty);
                    // SAFETY: as above.
                    unsafe {
                        if up_to(4) == 0 { put(t.g(t.w.globals.force_type_idx), ty) } else { t.start_overtime_weather(ty as u32, secs, 1) }
                    }
                    format!("somebody has {ty} on in {secs} s")
                }
                27 => {
                    self.saves = match self.saves.take() {
                        Some(mine) => {
                            // SAFETY: as above.
                            unsafe { after_save(t, mine) };
                            None
                        }
                        // SAFETY: as above.
                        None => Some(unsafe { before_save(t) }),
                    };
                    format!("a save is on: {}", self.saves.is_some())
                }
                28 => {
                    (self.known, self.picture) = (up_to(6) != 0, up_to(6) != 0);
                    format!("the sun is known: {}, pictures: {}", self.known, self.picture)
                }
                29 => {
                    s::reset();
                    "all settings are reset".to_owned()
                }
                _ => {
                    wonders::tests::come_soon();
                    "one comes by itself soon".to_owned()
                }
            };
            self.did.push(format!("{:.1} s: {what}", self.n as f32 * Self::FRAME));
            // (Another one can have the clock run somewhere else.)
            self.lapses = 0;
        }

        /// All of that ends, and time goes by.
        fn settles(&mut self, up_to: &mut impl FnMut(u64) -> u64) {
            use crate::settings as s;
            (self.stands, self.no_script, self.mission) = (0, 0, false);
            if let Some(mine) = self.saves.take() {
                // SAFETY: inside the world's memory.
                unsafe { after_save(&self.w.t, mine) };
            }
            s::choose(s::RARE, 0);
            // (A clock that he set runs there for minutes at the slowest.)
            s::choose(s::CLOCK_SPEED, 0);
            s::set_preview_kind(None);
            s::set_preview_type(None);
            // (What was asked for during a save begins now.)
            self.frame();
            // One that came by itself goes by itself, too.
            let by_itself = crate::wonders::came_by_itself() && up_to(2) == 0;
            if !by_itself {
                crate::wonders::stop();
            }
            self.did.push(format!("{:.1} s: all of it ends, a rare one by itself: {by_itself}", self.n as f32 * Self::FRAME));
            // (The title's own way out of a weather that is held takes 45 s, and as long again where the season became another one meanwhile.)
            self.frames(if by_itself { 800.0 } else { 100.0 });
            // What others have on is theirs.
            if self.held() != [-1; 2] {
                assert!(with(|c| c.preview.is_none()) && self.held().iter().any(|ty| self.theirs.contains(ty)), "{:?} is held: {:?}", self.held(), self.did);
                // SAFETY: as above.
                unsafe { let_go(&self.w.t) };
            }
            self.frames(80.0);
        }
    }

    /// Whatever the player and the game do while a rare weather is on, comes, goes or has the clock run, and in whatever order: no number on the way is none or without an end,
    /// and nothing waits or runs for good. Once all of that is over nothing is left of it: no weather is held, the clock is at rest, and each value is the game's own again.
    #[test]
    fn nothing_is_left_of_a_rare_weather() {
        use crate::{clock::tests as clock, wonders::tests as wonders};
        let _settings = crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        let _one = wonders::ONE.lock().unwrap_or_else(|e| e.into_inner());
        let rounds = std::env::var("RARE_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(100);
        let first = std::env::var("RARE_FROM").ok().and_then(|n| n.parse().ok()).unwrap_or(0u64);
        crate::colours::PRETEND.set(true);
        crate::snow::native::PRETEND.set(true);
        for round in first..first + rounds {
            let mut dice = (round + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
            let mut up_to = |n: u64| {
                dice ^= dice << 13;
                dice ^= dice >> 7;
                dice ^= dice << 17;
                (dice >> 20) % n
            };
            crate::settings::reset();
            wonders::none();
            wonders::SHOWN.set(None);
            let mut w = World::new();
            title::put_in(&mut w);
            w.season(up_to(8) as usize);
            *CLIMATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
            let its = w.ty("am_mission_kidnap");
            with(|c| c.missions = vec![(its, 1)]);
            let own = wonders::own();
            crate::colours::set(&[], 0.0);
            crate::colours::on_top(Vec::new());
            crate::colours::hide([0.0; 3]);
            crate::colours::frame(1.0, &mut own.clone());
            let api = clock::begins(20_000 * 86_400 + up_to(86_400) as i64);
            let north = [-23.4, 0.0, 23.4][up_to(3) as usize];
            let mut p = Play {
                w, api, now: Instant::now(), n: 0, stands: 0, no_script: 0, open: true, mission: false, picture: true, known: true, north,
                saves: None, theirs: Vec::new(), lapses: 0, rests: 0, values: own.clone(), own, did: vec![format!("round {round}")],
            };
            p.frames(3.0);
            for _ in 0..60 {
                p.happens(&mut up_to);
                // Often one right after the other, now and then with a while between.
                let secs = [0.05, 0.4, 2.0, 7.0, 60.0][up_to(5) as usize] * (up_to(100) as f32 + 1.0) / 50.0;
                p.frames(secs);
            }
            p.settles(&mut up_to);
            let did = &p.did;
            assert_eq!(wonders::left(), Vec::<&str>::new(), "{did:#?}");
            assert_eq!((crate::wonders::holds(), p.held()), (None, [-1; 2]), "{did:#?}");
            assert_eq!(with(|c| (c.preview, c.ramp.is_some(), c.under.is_some())), (None, false, false), "{did:#?}");
            assert!(with(|c| c.flow.as_ref().is_none_or(|f| f.seen)), "{did:#?}");
            assert!(clock::is().1 && p.rests > 100, "{did:#?}");
            assert_eq!(p.values, p.own, "{did:#?}");
        }
        crate::colours::PRETEND.set(false);
        crate::snow::native::PRETEND.set(false);
        crate::wonders::tests::SUN.set(None);
        clock::pretend(None);
        clock::pretend_set(false);
        wonders::none();
        *CLIMATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
        crate::settings::reset();
    }

    /// A mission ends the preview. A weather of its own that it has begun by then stays; without one the preview's goes.
    #[test]
    fn a_mission_keeps_the_weather_it_begins_over_a_preview() {
        let _one = crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        for own in [false, true] {
            crate::settings::reset();
            let mut w = World::new();
            title::put_in(&mut w);
            *CLIMATE.lock().unwrap() = None;
            let [shown, its] = ["am_rain_su", "am_sunny_su"].map(|n| w.ty(n));
            let (g, clk) = (w.t.w.globals, title::date(20_000 * 86_400 + 11 * 3600));
            // SAFETY: inside the world's memory.
            let look = |mission: bool| unsafe { preview(&w.t, &Now { clk, quiet: !mission, mission, mission_weather: false }) };
            let set = |rva: usize, is: i32| unsafe { put(w.t.g(rva), is) };
            crate::settings::set_preview_type(Some(shown));
            look(false);
            // The title holds it by now.
            set(g.force_type_idx, shown);
            set(g.over_type_idx, if own { its } else { -1 });
            look(true);
            let held = [g.force_type_idx, g.over_type_idx].map(|rva| unsafe { get::<i32>(w.t.g(rva)) });
            assert_eq!(held, if own { [shown, its] } else { [-1; 2] });
        }
        *CLIMATE.lock().unwrap() = None;
        crate::settings::reset();
    }

    /// The preview's fade ends in a weather that the title holds. It is told to, and has its own on for a moment more:
    /// none of that is seen.
    #[test]
    fn a_held_fade_ends_without_a_jump() {
        let _one = crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        let mut w = World::new();
        title::put_in(&mut w);
        let g = &w.t.w.globals;
        let (clear, rain) = (w.ty("am_clear_su"), w.ty("am_rain_su"));
        // SAFETY: inside the world's memory.
        let update = |force: i32, titles: i32| unsafe {
            put(w.t.g(g.force_type_idx), force);
            crate::sky::set_blend(w.t.base, titles as usize, titles as usize, 1.0);
            apply_ramp(&w.t);
            (crate::sky::blend_now(w.t.base).unwrap(), get::<i32>(w.t.g(g.over_type_idx)))
        };
        let begin = || {
            let ramp = Ramp { start: Instant::now().checked_sub(std::time::Duration::from_secs(3)).unwrap(), ..Ramp::from_shown(Some((clear, clear, 1.0)), rain, 2.0, true) };
            *CLIMATE.lock().unwrap() = Some(Climate { ramp: Some(ramp), ..Climate::default() });
        };
        let goes_on = || with(|c| c.ramp.is_some());
        begin();
        for _ in 0..3 {
            assert_eq!((update(-1, clear), goes_on()), (((rain, rain, 1.0), rain), true));
        }
        // It holds it now.
        unsafe { put(w.t.g(g.over_type_idx), -1i32) };
        assert_eq!((update(rain, rain), goes_on()), (((rain, rain, 1.0), -1), false));
        // Or something else came: that has it.
        begin();
        update(-1, clear);
        unsafe { put(w.t.g(g.over_type_idx), clear) };
        assert_eq!((update(-1, clear), goes_on()), (((clear, clear, 1.0), clear), false));
        // A frame of five seconds in the middle of a fade: it is no farther after it than after a short one.
        let ago = |sec: f32| Instant::now().checked_sub(Duration::from_secs_f32(sec)).unwrap();
        for (took, shows) in [(5.0, 0.21), (0.05, 0.352)] {
            let ramp = Ramp { start: ago(3.0 + took), ..Ramp::from_shown(Some((clear, clear, 1.0)), rain, if took > 1.0 { 11.0 } else { 7.8 }, false) };
            *CLIMATE.lock().unwrap() = Some(Climate { ramp: Some(ramp), ramp_seen: Some(ago(took)), ..Climate::default() });
            let ((from, to, p), _) = update(-1, clear);
            assert!((from, to) == (clear, rain) && (p - shows).abs() < 0.02, "{took}: {p}");
        }
        // One that has just begun does not wait for what was before it.
        *CLIMATE.lock().unwrap() = Some(Climate { ramp: Some(Ramp::from_shown(None, rain, 2.0, false)), ramp_seen: Some(ago(9.0)), ..Climate::default() });
        update(-1, clear);
        assert!(with(|c| c.ramp.unwrap().start <= Instant::now()));
        // A shuffle ends a fade back to the weather there was, and no other.
        for hold in [true, false] {
            with(|c| c.ramp = Some(Ramp::from_shown(None, clear, 5.0, hold)));
            shift_day(1);
            assert_eq!(goes_on(), hold);
        }
        *CLIMATE.lock().unwrap() = None;
    }

    /// Without the flow: the title's plan as the menu has it shown.
    #[test]
    fn what_the_phone_says_comes_without_the_flow() {
        use crate::settings::{FOG, HURRICANES, RAIN, RAIN_LENGTH, STORMS, WEATHERS_FROM, step};
        const HOUR: i64 = 3600;
        let _one = crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        let menus: [&[(usize, i32)]; 6] = [&[], &[(RAIN, 4), (FOG, 3)], &[(HURRICANES, 5), (WEATHERS_FROM, -1)], &[(RAIN_LENGTH, 2)], &[(STORMS, 3), (RAIN_LENGTH, 3)], &[(crate::settings::MODE, -1)]];
        for (round, (menu, rank)) in menus.iter().flat_map(|m| [0, EARLY, WET].map(|r| (m, r))).enumerate() {
            crate::settings::reset();
            step(crate::settings::FLOW, 1);
            assert!(crate::settings::weather_flow().is_none());
            menu.iter().for_each(|&(i, by)| step(i, by));
            let mut w = World::new();
            title::put_in(&mut w);
            w.season(rank);
            *CLIMATE.lock().unwrap() = None;
            let mut now = (20_000 + round as i64) * 86_400 + 5 * HOUR;
            let tick = |now: i64| unsafe {
                let clk = title::date(now);
                let g = &w.t.w.globals;
                put(w.t.g(g.clock), clk);
                let mut at = title::date(now + (get::<f32>(w.t.g(g.time_offset)) * 24.0 * 3600.0) as i64);
                let mut out = WeatherEvalOut::default();
                w.t.eval_dynamic_at_date(&mut at, &mut SeasonDayState::default(), &mut out);
                crate::sky::set_blend(w.t.base, out.prev_type as usize, out.next_type as usize, out.interp);
                remap_menu(&w.t);
                longer_rain(&w.t, &Now { clk, quiet: true, mission: false, mission_weather: false });
                let (from, to, p) = crate::sky::blend_now(w.t.base).unwrap();
                let near = with(|c| c.flow.as_ref().and_then(|f| f.season.all().next()));
                let name = |ty: i32, titles: u32| crate::sky::with_name(w.t.base, ty, near.unwrap_or(titles as i32));
                (name(from, out.prev_type), name(to, out.next_type), p)
            };
            for _ in 0..200 {
                tick(now);
                now += 180;
            }
            tick(now);
            let made = forecast::MADE.get();
            let from = now;
            let ask = |hours: f32| unsafe { forecast::ahead(&w.t, hours).unwrap() };
            let said: Vec<_> = (0..48 * 4).map(|q| ask(q as f32 / 4.0)).collect();
            assert_eq!(forecast::MADE.get() - made, 1);
            for (q, said) in said.into_iter().enumerate() {
                let at = from + q as i64 * HOUR / 4;
                for now in (now..at).step_by(20) {
                    tick(now);
                }
                now = at;
                let is = tick(now);
                assert!((said.0, said.1) == (is.0, is.1) && (said.2 - is.2).abs() < 0.06, "{round}, {menu:?}: in {} h {said:?}, not {is:?}", q as f32 / 4.0);
            }
            // Only who asks for a forecast gets that: all others, and he too while a tick has the weather, get the
            // title's own answer.
            extern "system" fn titles(_: f32, out: *mut WeatherEvalOut) {
                unsafe { out.write(WeatherEvalOut { prev_type: 1, next_type: 2, interp: 0.5 }) };
            }
            let answer = |back_to: usize| unsafe {
                let mut out = WeatherEvalOut::default();
                super::super::weather_ahead(&w.t, 3.0, &mut out, back_to, titles);
                (out.prev_type as i32, out.next_type as i32, out.interp)
            };
            let [weather, rain] = w.t.w.forecasts;
            let ours = unsafe { forecast::ahead(&w.t, 3.0) };
            assert_eq!([weather, rain].map(answer), [ours.unwrap_or((1, 2, 0.5)); 2]);
            assert_eq!([0x237_0C63, weather - 1, 0].map(answer), [(1, 2, 0.5); 3]);
            let busy = CLIMATE.lock().unwrap();
            assert_eq!(answer(weather), (1, 2, 0.5));
            drop(busy);
        }
        *CLIMATE.lock().unwrap() = None;
        crate::settings::reset();
    }

    /// The weather the phone should have a name for: what is on screen, but no base type.
    fn named(w: &World, (from, to, p): (i32, i32, f32)) -> (i32, i32, f32) {
        // SAFETY: as in `World::new`.
        let name = |ty: i32| unsafe { crate::sky::with_name(w.t.base, ty, w.ty("am_clear_su")) };
        (name(from), name(to), p)
    }

    #[test]
    fn what_the_phone_says_comes() {
        use crate::settings::{DAY, HURRICANES, NIGHT, STORMS, step};
        const HOUR: i64 = 3600;
        let _one = crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        for (round, style) in [FlowStyle::Natural, FlowStyle::Eventful].into_iter().cycle().take(12).enumerate() {
            crate::settings::reset();
            // Hurricanes: rare, every day, none. The day and the night as long as usual, half as long, four times.
            step(HURRICANES, [0, 5, -1, 0, 0, 5][round / 2]);
            step(STORMS, [0, 0, 0, 4, 0, 0][round / 2]);
            step(DAY, [0, 0, 0, 0, -2, 7][round / 2]);
            step(NIGHT, [0, 0, 0, 0, 7, -2][round / 2]);
            // (Where the clock goes four times slower, the weather goes over in four times less of its time.)
            let by = [20, 5][round / 8];
            CHANCE.set(77 + round as u64 * 7919);
            let (mut w, mut c) = (World::new(), Climate::default());
            let titles = (w.ty("am_clear_su"), w.ty("am_clear_su"), 1.0);
            let mut now = 20_000 * 86_400 + 5 * HOUR;
            for _ in 0..10 * HOUR / by {
                w.tick(&mut c, now, titles, style, true);
                now += by;
            }
            let made = forecast::MADE.get();
            // Each quarter of an hour of the next three days.
            // SAFETY: as in `World::new`.
            let said: Vec<_> = (0..72 * 4).map(|q| unsafe { forecast::look_up(&w.t, &mut c, q * HOUR / 4).unwrap() }).collect();
            let from = c.flow.as_ref().unwrap().last;
            let mut seen = std::collections::BTreeSet::new();
            for (q, said) in said.into_iter().enumerate() {
                let at = from + q as i64 * HOUR / 4;
                for now in (now..=at).step_by(by as usize) {
                    w.tick(&mut c, now, titles, style, true);
                }
                w.tick(&mut c, at, titles, style, true);
                now = at;
                assert_eq!(said, named(&w, w.shown), "{style:?} {round}, {q}/4 h on");
                assert!(said.0 >= 17 && said.1 >= 17);
                seen.extend([said.0, said.1]);
            }
            // (With a day four times as long, the rounds change four times less often by the clock.)
            assert!(seen.len() > 3 && w.jumps == 0, "{style:?} {round}: {seen:?}, {} jumps", w.jumps);
            assert_eq!(forecast::MADE.get() - made, 1);
        }
        crate::settings::reset();
    }

    /// Whether what falls in a weather is snow is known as soon as it is on, before the snow of the same update has
    /// looked at it, and that has it the same. It stays so while the weather is on.
    #[test]
    fn what_falls_is_known_at_once() {
        use crate::settings::{SNOW, SNOW_MISSIONS, SNOW_RAIN, step};
        const DAY: i64 = 86_400;
        let _one = crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        crate::settings::reset();
        crate::snow::native::PRETEND.set(true);
        *CLIMATE.lock().unwrap() = None;
        let mut w = World::new();
        title::put_in(&mut w);
        let (w, g) = (&w, &w.t.w.globals);
        let [rain, shower, sunny] = ["am_rain_su", "am_shower_su", "am_sunny_su"].map(|n| w.ty(n));
        let noon = title::date(20_000 * DAY + DAY / 2);
        // SAFETY: as in `World::new`, here and below.
        let falls = |clk: &DateTime, ty: i32| unsafe { falls_as_snow(&w.t, clk)(ty) };
        let all = |clk: &DateTime| [rain, shower, sunny].map(|ty| falls(clk, ty));
        w.season(0);
        assert_eq!(all(&noon), [false; 3], "off");
        // In winter only, then in every season.
        step(SNOW, 1);
        assert_eq!(all(&noon), [true, true, false]);
        w.season(WET);
        assert_eq!(all(&noon), [false; 3]);
        step(SNOW, 1);
        assert_eq!(all(&noon), [true, true, false]);
        // Without the game's own snow it stays rain. And without a clock nothing is known.
        crate::snow::native::PRETEND.set(false);
        assert_eq!(all(&noon), [false; 3]);
        crate::snow::native::PRETEND.set(true);
        assert_eq!(all(&DateTime::default()), [false; 3]);
        // A mission with a weather of its own, not one that leaves it alone.
        unsafe { put(w.t.g(g.on_mission_flag), 1u8) };
        assert!(falls(&noon, rain));
        unsafe { put(w.t.g(g.freeze_weather), 1u8) };
        assert!(!falls(&noon, rain));
        step(SNOW_MISSIONS, 1);
        assert!(falls(&noon, rain));
        [g.on_mission_flag, g.freeze_weather].into_iter().for_each(|a| unsafe { put(w.t.g(a), 0u8) });
        // The snow of the update has it the same. Half of the rains now: each is drawn for its day.
        step(SNOW_RAIN, -2);
        let looks = |(from, to, p): (i32, i32, f32), clk: DateTime| unsafe {
            crate::sky::set_blend(w.t.base, from as usize, to as usize, p);
            snow(&w.t, &Now { clk, quiet: true, mission: false, mission_weather: false });
            crate::snow::native::TOLD.get().1
        };
        let mut snows = 0;
        for day in 20_000..20_200 {
            let [late, after] = [-60, 60].map(|by| title::date((day + 1) * DAY + by));
            let said = falls(&late, rain);
            assert_eq!(looks((rain, rain, 1.0), late), said);
            // Past midnight still the same.
            assert_eq!((falls(&after, rain), looks((rain, rain, 1.0), after)), (said, said));
            // The menu's preview goes on to it from a dry one, that is still forced.
            unsafe { put(w.t.g(g.force_type_idx), sunny) };
            assert_eq!(looks((sunny, rain, 0.1), after), said);
            unsafe { put(w.t.g(g.force_type_idx), -1i32) };
            // Gone: the next time it is drawn anew.
            assert!(!looks((sunny, sunny, 1.0), after) && with(|c| c.rolls.iter().all(|r| r.0 == sunny)));
            snows += i32::from(said);
        }
        assert!((70..130).contains(&snows), "{snows}");
        *CLIMATE.lock().unwrap() = None;
        crate::snow::native::PRETEND.set(false);
        crate::settings::reset();
    }

    #[test]
    fn the_cloudy_pastel_sky_is_rare() {
        let n = (0..10_000).filter(|&d| dice(d, 17, 0x9A57) % 100 < PASTEL_CLOUDY).count();
        assert!((1200..1800).contains(&n), "{n} of 10000");
    }

    /// Heavy rain wets the ground sooner than a shower, and it dries sooner in the sun than without.
    #[test]
    fn the_ground_goes_by_the_weather() {
        let w = World::new();
        // SAFETY: as in `tick`.
        let hard = |on: (i32, i32, f32)| unsafe { crate::sky::how_hard(w.t.base, on) };
        let of = |name: &str| hard((w.ty(name), w.ty(name), 1.0));
        for (name, is) in [("am_rain_su", 1.0), ("am_heavyrain_su", 5.0 / 3.0), ("am_thunder_storm_su", 5.0 / 3.0), ("am_drizzle_su", 2.0 / 3.0), ("am_shower_su", 1.0 / 3.0),
            ("am_tropical_storm_su", 4.0 / 3.0), ("am_hurricane_au", 4.0 / 3.0), ("am_clear_su", 1.0)] {
            assert!((of(name) - is).abs() < 1e-3, "{name}: {}", of(name));
        }
        // A base type by itself, one that names no other one, and what is none.
        assert_eq!([(8, 8, 1.0), (13, -1, 0.0), (-1, -1, 0.0), (9999, 0, 0.5)].map(|on| (hard(on) * 10.0).round()), [10.0, 5.0, 10.0, 10.0]);
        // On the way it is that of what is wet of the two, or between them.
        let [clear, shower, heavy] = ["am_clear_su", "am_shower_su", "am_heavyrain_su"].map(|n| w.ty(n));
        assert_eq!((hard((clear, heavy, 0.1)), hard((heavy, clear, 0.9))), (of("am_heavyrain_su"), of("am_heavyrain_su")));
        assert!((hard((shower, heavy, 0.5)) - 1.0).abs() < 1e-3);
        let dries = |on: (i32, i32, f32), hour: i32| unsafe { how_dry(&w.t, &DateTime { hour, ..DateTime::default() }, on) };
        let under = |name: &str| dries((w.ty(name), w.ty(name), 1.0), 12);
        // How many times as long as when it is sunny.
        let takes = |name: &str| (100.0 / under(name)).round() / 100.0;
        for (times, names) in [
            (1.0, &["am_sunny_su", "am_sunny_w"][..]),
            (1.25, &["am_clear_su", "am_clear_cooln_w", "am_highpressure_su"]),
            (1.5, &["am_scattered_clouds_su", "am_scattered_cool_clouds_su", "am_convection_su", "am_clouds_su", "am_clouds_au"]),
            (2.0, &["am_mixed_su", "am_mixed_heavy_su", "am_haze_su", "am_veryhaze_su", "am_overcast_su", "am_overcast_bright_w", "am_misty_w", "am_patchymist_w", "am_fog_w", "am_seafog_w",
                "am_rain_su", "am_shower_clear_su", "am_thunder_storm_su", "am_hurricane_au", "am_mission_kidnap"]),
        ] {
            names.iter().for_each(|name| assert_eq!(takes(name), times, "{name}"));
        }
        // Base types by themselves, and none that is known: as the menu has it.
        assert_eq!([(1, 1, 1.0), (0, 0, 1.0), (5, 5, 1.0), (3, 3, 1.0), (-1, -1, 0.0)].map(|on| dries(on, 12)), [1.0, 0.8, 0.5, 0.5, 1.0]);
        // Half way it is between them. The sun is there from 6 to 20 h.
        let sunny = w.ty("am_sunny_su");
        assert!((dries((sunny, w.ty("am_overcast_su"), 0.5), 12) - 0.75).abs() < 1e-3);
        assert_eq!([5, 6, 19, 20].map(|h| dries((sunny, -1, 0.0), h)), [0.5, 1.0, 1.0, 0.5]);
    }

    /// He goes to bed in the rain, and the clock jumps over the night: in the morning it is known whether it rained
    /// until shortly before, but only while the weather flow has the weather.
    #[test]
    fn a_rain_in_the_night_is_known_in_the_morning() {
        let _one = crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        crate::settings::reset();
        const HOUR: i64 = 3600;
        let mut w = World::new();
        let (clear, rain) = (w.ty("am_clear_su"), w.ty("am_rain_su"));
        assert_eq!(dry_since(&Climate::default(), 0), None);
        let morning = 20_001 * 86_400 + 6 * HOUR;
        let mut of = [0; 2];
        for night in 0..100 {
            let evening = morning - [8, 2][night as usize % 2] * HOUR;
            CHANCE.set(1 + night * 7919);
            let mut c = Climate::default();
            *super::super::SHOWN.lock().unwrap() = Some((rain, rain, 1.0));
            w.tick(&mut c, evening, (rain, rain, 1.0), FlowStyle::Eventful, true);
            assert_eq!(dry_since(&c, evening), Some(0));
            // The same night minute by minute.
            let (mut awake, mut last) = (c.flow.clone().unwrap(), evening);
            for now in (evening..=morning).step_by(60) {
                // SAFETY: as in `tick`.
                let wet = unsafe {
                    awake.go_on(&w.t, now, 0);
                    crate::sky::set_blend(w.t.base, awake.types[0] as usize, awake.types[1] as usize, awake.chain.done(now));
                    crate::sky::wet_level(w.t.base).unwrap()
                };
                last = if wet > 0.0 { now } else { last };
            }
            w.tick(&mut c, morning, (clear, clear, 1.0), FlowStyle::Eventful, true);
            assert_eq!(c.flow.as_ref().unwrap().types, awake.types);
            let dry_for = morning - last;
            // The chain knows it but for a quarter of an hour: at its end a rain is not seen any more.
            let known = dry_since(&c, morning).unwrap();
            assert!(known.min(8 * HOUR).abs_diff(dry_for) <= 16 * 60, "{night}: {dry_for} {known}");
            of[usize::from(dry_for == 0)] += 1;
            // A script has the weather: what the flow would have does not count.
            w.tick(&mut c, morning + 60, (clear, clear, 1.0), FlowStyle::Eventful, false);
            assert_eq!(dry_since(&c, morning + 60), None);
        }
        assert!(of.iter().all(|&n| n > 3), "{of:?}");
        crate::settings::reset();
    }

    #[test]
    fn winter_waits_48_hours_after_rain() {
        use super::winter_rain_waits;
        let h = 3600;
        assert!(!winter_rain_waits(1000 * h, None), "no rain yet");
        assert!(!winter_rain_waits(1000 * h, Some(1000 * h - 30 * 60)), "still the same spell");
        assert!(winter_rain_waits(1000 * h, Some(1000 * h - 2 * h)));
        assert!(winter_rain_waits(1000 * h, Some(1000 * h - 47 * h)));
        assert!(!winter_rain_waits(1000 * h, Some(1000 * h - 48 * h)), "48 h on");
        assert!(!winter_rain_waits(1000 * h, Some(1001 * h)), "a load back in time");
    }

    #[test]
    fn weather_types_follow_the_choices() {
        use Look::*;
        let vanilla = Types::default();
        let all = [Fog, Clouds, Dry, Wet, Storm, Hurricane, Other];
        for look in all {
            for (d, rank) in (0..200).flat_map(|d| (0..8).map(move |r| (d, r))) {
                assert_eq!(replacement(look, 30, d, rank, vanilla), None);
            }
        }
        let none = Types { fog: Some(0), clouds: Some(0), rain: Some(0), storms: Some(0), ..vanilla };
        for look in [Fog, Clouds, Wet, Storm] {
            assert_eq!(replacement(look, 30, 100, 1, none), Some(Dry));
        }
        assert_eq!((replacement(Dry, 30, 1, 1, none), replacement(Other, 30, 1, 1, none)), (None, None));
        // Rain for the wet season only: the other seasons are left alone.
        let wet = Types { rain: Some(100), rain_wet_season: true, ..vanilla };
        for look in [Dry, Clouds, Fog, Storm, Other] {
            for rank in 0..8 {
                let want = (rank == 5 || rank == 6).then_some(Wet);
                assert_eq!(replacement(look, 33, 100, rank, wet), want, "{look:?} {rank}");
            }
        }
        assert_eq!(replacement(Wet, 33, 100, 2, Types { rain: Some(0), ..wet }), None, "the dry seasons keep their rain");
        assert_eq!(replacement(Wet, 33, 100, 5, Types { rain: Some(0), ..wet }), Some(Dry));
        // The others do not mind: fog stays at its share there.
        assert_eq!(replacement(Dry, 33, 100, 2, Types { fog: Some(100), ..wet }), Some(Fog));
        // What is on the screen over many days, for every look of the schedule's.
        let seen = |look: Look, c: Types, what: Look| {
            (0..20_000).filter(|&d| replacement(look, 30 + d % 7, d / 7, 1, c).unwrap_or(look) == what).count() as f32 / 200.0
        };
        for look in [Fog, Clouds, Dry, Wet, Storm, Other] {
            for n in [10u32, 25, 50, 75, 100] {
                let got = seen(look, Types { storms: Some(n), ..vanilla }, Storm);
                assert!((got - n as f32).abs() < 2.0, "{look:?} {n}: {got}");
            }
            let mix = Types { rain: Some(25), fog: Some(50), ..vanilla };
            assert!((seen(look, mix, Wet) - 25.0).abs() < 2.0 && (seen(look, mix, Fog) - 50.0).abs() < 2.0);
            // More than 100 in all: shared out.
            let much = Types { rain: Some(100), storms: Some(100), ..vanilla };
            assert!((seen(look, much, Wet) - 50.0).abs() < 2.0 && (seen(look, much, Storm) - 50.0).abs() < 2.0);
        }
        assert_eq!(seen(Hurricane, Types { rain: Some(100), ..vanilla }, Hurricane), 100.0, "the game's hurricanes stay");
        // The Florida overhaul: every season can rain and storm, winter seldom;
        // the wet season keeps its own; a share set in the menu wins.
        let florida = Types { florida: true, ..vanilla };
        let rain_in = |rank: i32, c: Types| {
            (0..20_000).filter(|&d| replacement(Dry, 30 + d % 7, d / 7, rank, c) == Some(Wet)).count() as f32 / 200.0
        };
        assert!((rain_in(0, florida) - 5.0).abs() < 1.5, "winter");
        assert!((rain_in(4, florida) - 15.0).abs() < 2.0, "summer 1");
        assert!(rain_in(4, florida) > rain_in(0, florida));
        assert_eq!(rain_in(5, florida), 0.0, "the wet season is the game's own");
        assert!((rain_in(0, Types { rain: Some(50), ..florida }) - 50.0).abs() < 2.0, "the menu's share");
        assert_eq!(rain_in(0, vanilla), 0.0);
        // The menu's dry season rain scales it: twice, none.
        assert!((rain_in(0, Types { dry_rain: Some(200), ..florida }) - 10.0).abs() < 1.5);
        assert_eq!(rain_in(0, Types { dry_rain: Some(0), ..florida }), 0.0);
        assert_eq!(rain_in(0, Types { dry_rain: Some(200), ..vanilla }), 0.0, "not without the Florida overhaul");
        let less = seen(Fog, Types { less_fog: true, ..vanilla }, Fog);
        assert!((40.0..60.0).contains(&less), "{less}");
    }

    #[test]
    fn hurricanes_are_rare_and_only_where_they_are_on() {
        use crate::settings::{HURRICANE_KIND, HURRICANES, WEATHERS_FROM, let_come, step, to_default};
        let _one = crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        crate::settings::reset();
        let n = |rank, how| (0..10_000).filter(|&d| hurricane_window(d, rank, how).is_some()).count();
        let rare = || [0, 1, 2, 3, 4, 5, 6, 7].map(|rank| (n(rank, Hurricanes::Rare) + 250) / 500);
        // From July to October as the game has them, and with the weathers of every season in all of them.
        assert_eq!(rare(), [0, 0, 0, 0, 0, 1, 2, 0]);
        step(WEATHERS_FROM, 1);
        assert_eq!(rare(), [1, 1, 1, 1, 1, 1, 2, 1]);
        // Switched off for the spring and the autumn.
        let_come(1, HURRICANE_KIND, false);
        let_come(3, HURRICANE_KIND, false);
        assert_eq!(rare(), [1, 1, 0, 0, 1, 1, 0, 0]);
        to_default(WEATHERS_FROM);
        assert_eq!(rare(), [0, 0, 0, 0, 0, 1, 0, 0]);
        // A chance a day is for any season, but not where they are switched off.
        step(HURRICANES, 2);
        for rank in 0..8 {
            let on = ![2, 3, 6, 7].contains(&rank);
            assert_eq!((n(rank, Hurricanes::Off), n(rank, Hurricanes::Chance(100))), (0, if on { 10_000 } else { 0 }), "{rank}");
            assert!(!on || (2300..2700).contains(&n(rank, Hurricanes::Chance(25))));
        }
        crate::settings::reset();
        for d in 0..10_000 {
            if let Some(w) = hurricane_window(d, 6, Hurricanes::Rare) {
                assert!(w.start >= 10 && w.end <= 22 && w.end - w.start >= 4, "{w:?}");
                assert_eq!(hurricane_window(d, 6, Hurricanes::Rare), Some(w), "the same day, the same hurricane");
            }
        }
    }
}
