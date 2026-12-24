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
use std::time::Instant;

use super::flow::{self, Chain, Change, Family, Odds, Season};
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

/// Seconds a previewed weather takes to come in.
const PREVIEW_FADE_SEC: f32 = 2.0;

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
    /// Begun between two weathers (from, to, how far): first to the nearer one.
    before: Option<(i32, i32, f32)>,
    from: i32,
    to: i32,
    start: Instant,
    sec: f32,
    /// At the end, `to` is held (a switch or the preview); else the schedule goes on.
    hold: bool,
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
        Self { before: between.then_some((a, b, p)), from: if near < 0 { to } else { near }, to, start: Instant::now(), sec, hold }
    }

    /// From what to what and how far it is after `gone` seconds; `None` at its end.
    fn at(&self, gone: f32) -> Option<(i32, i32, f32)> {
        let gone = match self.before {
            Some((a, b, p)) if gone < RAMP_BEFORE_SEC => {
                let end = if nearer((a, b, p)) == b { 1.0 } else { 0.0 };
                return Some((a, b, p + (end - p) * ramp_at(gone, RAMP_BEFORE_SEC)));
            }
            Some(_) => gone - RAMP_BEFORE_SEC,
            None => gone,
        };
        let p = ramp_at(gone, self.sec);
        (p < 1.0).then_some((self.from, self.to, p))
    }

    /// After that: from its weather on to `now`, what the schedule has, if it is one of these two.
    fn after(&self, gone: f32, now: (i32, i32, f32)) -> Option<(i32, i32, f32)> {
        let (a, b, p) = now;
        let gone = gone - self.sec - self.before.map_or(0.0, |_| RAMP_BEFORE_SEC);
        let q = ramp_at(gone, RAMP_AFTER_SEC);
        let end = if self.to == b { 1.0 } else { 0.0 };
        (!self.hold && q < 1.0 && a != b && b >= 0 && (self.to == a || self.to == b)).then_some((a, b, end + (p - end) * q))
    }
}

/// The weather a blend (from, to, how far) is nearer to.
fn nearer((from, to, p): (i32, i32, f32)) -> i32 {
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
/// leaves it: it lets itself go).
pub(super) fn holds(force_type: i32) -> bool {
    force_type >= 0 && with(|c| c.preview == Some(force_type))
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
        preview(t, now);
        snow(t, now);
        new_types(t, now);
    }
}

/// The weather preview: holds the weather kind picked in the menu as a script
/// would; off (or a mission) gives the weather back to the schedule.
unsafe fn preview(t: &At, now: &Now) {
    let mut show: Option<(i32, String, f32)> = None;
    let mut release: Option<f32> = None;
    with(|c| {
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
        // One of all the types (kind 0) comes before a kind.
        if let Some(ty) = crate::settings::preview_type() {
            if c.preview != Some(ty) || c.preview_kind != 0 {
                c.preview = Some(ty);
                c.preview_kind = 0;
                let name = usize::try_from(ty).ok().and_then(crate::settings::type_name).unwrap_or_else(|| format!("#{ty}"));
                show = Some((ty, name, PREVIEW_FADE_SEC));
            }
            return;
        }
        let Some(kind) = crate::settings::preview_kind() else {
            if c.preview.take().is_some() {
                release = (!now.mission).then_some(5.0);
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
                c.preview = Some(ty as i32);
                c.preview_kind = kind;
                show = Some((ty as i32, name.unwrap_or("no known name").to_owned(), PREVIEW_FADE_SEC));
            }
            None => crate::settings::set_preview_kind(None),
        }
    });
    unsafe {
        if let Some((ty, name, fade)) = show {
            start_ramp(t, ty, fade, true);
            tracing::info!("preview: type #{ty} ({name}), over {fade} s");
        }
        if let Some(fade) = release {
            // The hold ends at once on what is shown now, then the fade to the schedule.
            let here = shown_now(t);
            if here >= 0 {
                t.lock_mutex();
                t.start_overtime_weather(here as u32, 0.1, 0);
                t.unlock_mutex();
            }
            let to = schedule_target(t, &now.clk);
            start_ramp(t, to as i32, fade, false);
        }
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
    with(|c| {
        c.missions = missions.iter().map(|m| (m.0 as i32, m.1)).collect();
        c.types_listed = true;
    });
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
        let g = &t.w.globals;
        let choice = crate::settings::snow();
        let rank = (get::<u32>(t.g(g.active_cycle_idx)) * 2 + get::<u32>(t.g(g.active_season_idx))) as i32;
        let season = match choice.when {
            crate::snow::When::Off => false,
            crate::snow::When::Winter => winter(rank),
            crate::snow::When::Always => true,
        };
        let christmas = choice.christmas && crate::snow::is_christmas();
        // A forced or overridden weather (the menu's preview, a trainer) is the one on
        // screen, as the rain fix has it, not the cycle's.
        let blend = crate::sky::blend_now(t.base).map(|b| {
            let over = get::<i32>(t.g(g.override_type_idx));
            let force = get::<i32>(t.g(g.force_type_idx));
            if over >= 0 { (over, -1, 0.0) } else if force >= 0 { (force, -1, 0.0) } else { b }
        });
        let mut want = false;
        let mut kind = crate::snow::native::kinds::HEAVY;
        // Native snow: on the ground all the snow season; falling where a weather snows
        // (a rain by "Rain falls as snow", a dry one by "Snow in dry weather").
        let ground = (season || christmas) && (!now.mission_weather || choice.missions);
        let ground_white = ground && crate::settings::value(crate::settings::SNOW_GROUND) == 1;
        if (season || christmas) && (!now.mission_weather || choice.missions)
            && let Some((prev, next, interp)) = blend
        {
            let day = t.days_since_year(&now.clk, 1970).wrapping_add(with(|c| c.shuffle_days));
            let (w_prev, w_next) = if next >= 0 { (1.0 - interp, interp) } else { (1.0, 0.0) };
            let slot = |ty: i32, weight: f32| {
                if ty < 0 {
                    return (false, false, 0.0);
                }
                let sky = crate::sky::sky_of(t.base, ty).unwrap_or(crate::snow::Sky::Never);
                let (roll, mission) = with(|c| {
                    let mission = c.missions.iter().find(|m| m.0 == ty).map(|m| m.1);
                    let roll = match c.rolls.iter().find(|r| r.0 == ty) {
                        Some(r) => r.1,
                        None => {
                            let roll = dice(day, ty, 0x5A0) % 100;
                            c.rolls.push((ty, roll));
                            roll
                        }
                    };
                    (roll, mission)
                });
                // The menu's lists: a mission weather by its own, the others by their kind.
                let listed = match mission {
                    Some(own) => crate::settings::ticked(crate::settings::Ticks::SnowMissions, own),
                    None => crate::sky::kind_of(t.base, ty).is_some_and(|k| crate::settings::ticked(crate::settings::Ticks::SnowKinds, k)),
                };
                (listed && crate::snow::snows(sky, &choice, roll, season, christmas), sky == crate::snow::Sky::Wet, weight)
            };
            let slots = [slot(prev, w_prev), slot(next, w_next)];
            want = crate::snow::flakes(slots);
            // The kind of snow goes with the weather that is more there, of those that snow.
            let more = [(prev, slots[0]), (next, slots[1])].into_iter().filter(|(_, s)| s.0).max_by(|a, b| a.1.2.total_cmp(&b.1.2));
            if let Some((ty, (_, wet, _))) = more {
                kind = crate::snow::native::kinds::by_weather(crate::sky::kind_of(t.base, ty).unwrap_or(0), wet);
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

/// The weather type on screen now: the one the blend is nearer to.
///
/// # Safety
/// On the title's thread.
unsafe fn shown_now(t: &At) -> i32 {
    unsafe { crate::sky::blend_now(t.base) }.map_or(-1, nearer)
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

/// Starts a fade from what is on screen to `to` over `sec`, drawn by
/// [`apply_ramp`] after each of the title's weather updates.
///
/// # Safety
/// On the title's thread.
unsafe fn start_ramp(t: &At, to: i32, sec: f32, hold: bool) {
    let shown = unsafe { crate::sky::blend_now(t.base) };
    with(|c| c.ramp = (to >= 0).then(|| Ramp::from_shown(shown, to, sec, hold)));
}

/// Draws the fade on the two current weathers; at its end a switch is held
/// (on the type already shown: no jump) or the schedule goes on.
///
/// # Safety
/// On the title's thread, right after its weather update.
unsafe fn apply_ramp(t: &At) {
    let Some(r) = with(|c| c.ramp) else { return };
    unsafe {
        // A held fade (a switch or the preview) does not end in any mission:
        // its hold would lock the weather there.
        if mission_weather(t) || (r.hold && get::<u8>(t.g(t.w.globals.on_mission_flag)) != 0) {
            with(|c| c.ramp = None);
            return;
        }
        let gone = r.start.elapsed().as_secs_f32();
        let after = || crate::sky::blend_now(t.base).and_then(|now| r.after(gone, now));
        if let Some((from, to, p)) = r.at(gone).or_else(after) {
            crate::sky::set_blend(t.base, from as usize, to as usize, p);
            return;
        }
        with(|c| c.ramp = None);
        if r.hold {
            crate::sky::set_blend(t.base, r.to as usize, r.to as usize, 1.0);
            t.lock_mutex();
            t.start_overtime_weather(r.to as u32, 0.1, 1);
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
        // The season switch right after puts the title's offset back to its own
        // start: that is not someone else's, the days go on top of it.
        c.shuffled = true;
        by
    })
}

/// The season was just switched, for this reason.
pub(super) fn season_switched(why: &str) {
    if [super::GATE_LOADED, super::GATE_SLEPT].contains(&why) {
        with(|c| c.flow_next = Next::AtOnce);
    }
}

/// A save was loaded: its offset and weather are the title's own.
pub(super) fn on_load() {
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
/// the same look from all of them, or now and then a mission's. Drawn once
/// per type and day, kept while `ty` is on (a new choice comes with the next
/// weather, as the menu's others).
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
    let shown = match look {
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
                // Tropical storms in every season only with hurricanes in every season.
                let anywhere = matches!(crate::settings::hurricanes(), Hurricanes::Chance(_));
                let mut pool = crate::sky::types_like(t.base, to, anywhere);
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
        tracing::info!("weather: type #{ty} shown as #{shown} ({})", if every { "every season" } else { "mission weathers" });
    }
    shown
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

// ---- The weather flow ------------------------------------------------------

/// Seconds the weather takes back to the title's once the flow is switched off, from a mission's
/// own weather to the flow's after it, and after a jump of the clock (not a sleep's).
const FLOW_OFF_SEC: f32 = 20.0;
const FLOW_BACK_SEC: f32 = 10.0;
const FLOW_JUMP_SEC: f32 = 6.0;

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
        let (rank, (menu, rain_length)) = (rank_now(t), crate::settings::flow_types());
        let old = c.flow.take().filter(|f| now >= f.last - 60);
        if old.as_ref().is_some_and(|f| (f.style, f.rank, f.menu, f.rain_length) == (style, rank, menu, rain_length)) {
            return old;
        }
        let (season, tropical) = season_types(t, rank, menu);
        if !season.has().contains(&true) {
            return None;
        }
        let odds = Odds::new(style, rank as usize, menu, rain_length, season.has());
        let next = std::mem::take(&mut c.flow_next);
        let kept = old.as_ref().map(|f| (f.chain.clone(), f.types));
        let new = old.is_none_or(|f| f.rank != rank);
        let mut flow = Flow {
            style,
            rank,
            menu,
            rain_length,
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
                let own = flow.is_own(t, types[1]);
                flow.chain.set_foreign(!own);
            }
            (Next::Slowly, None) => flow.begin(t, shown_last().unwrap_or(titles), now),
            (Next::AtOnce, kept) => flow.begin_at_once(t, kept.map(|k| k.1[1]).or(Some(nearer(titles))), now),
            (Next::Anew, _) => flow.begin_at_once(t, None, now),
        }
        Some(flow)
    }
}

/// The weather types that season `rank`'s day patterns have, and its tropical storm. Of a kind of
/// weather the menu wants a share of and the season has none, the base type stands in, as
/// without the flow.
///
/// # Safety
/// As [`lead`].
unsafe fn season_types(t: &At, rank: i32, menu: Types) -> (Season, Option<i32>) {
    let mut season = Season::default();
    let mut tropical = None;
    unsafe {
        let g = &t.w.globals;
        let (ci, si) = (rank as usize / 2, rank as usize % 2);
        let set = *get::<*const SetEntry>(t.g(g.weather_sets_ptr)).add(ci);
        let days = *set.cycles.add(si);
        let patterns = get::<*const DayPattern>(t.g(g.day_patterns_ptr));
        let count = usize::from(get::<u16>(t.g(g.day_patterns_count)));
        for d in 0..usize::from(days.count) {
            let at = *days.days.add(d) as usize;
            let day = if at < count { *patterns.add(at) } else { continue };
            if day.arr_b.is_null() || day.cum_times.is_null() {
                continue;
            }
            let mut from = 0.0;
            for j in 0..usize::from(day.count_b.min(day.count_t)) {
                let (ty, to) = (*day.arr_b.add(j) as i32, *day.cum_times.add(j));
                let name = crate::sky::file_name(t.base, ty);
                match name.and_then(flow::family).or_else(|| family_by_look(t, ty)) {
                    Some(Family::Hurricane) | None => {}
                    Some(Family::Storm) if name.is_some_and(|n| n.contains("tropical")) => tropical = Some(ty),
                    Some(family) => season.add(family, ty, from, to),
                }
                from = to;
            }
        }
        if let Some(ty) = tropical.filter(|_| !season.has()[Family::Storm as usize]) {
            season.only(Family::Storm, ty);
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
            {
                season.only(family, ty as i32);
            }
        }
        season.find_wind(|ty| crate::sky::wind_of(t.base, ty));
    }
    (season, tropical)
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
        self.types = [a, b];
        let own = unsafe { self.is_own(t, b) };
        self.chain.set_foreign(!own);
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
        Some(change)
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
    // In 1000: September and October (6) most, July and August (5) less.
    let per_mille = match (how, rank) {
        (Hurricanes::Chance(n), _) => n as i32 * 10,
        (Hurricanes::Rare, 6) => 120,
        (Hurricanes::Rare, 5) => 50,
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
    }

    /// The title's memory as far as the weather flow reads it: the types of build 1.0.2.1 (with
    /// kinds and winds of the test's own), made up day patterns for two seasons and what holds
    /// the weather.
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
                rec[5] = hold(vec![0, u64::from(wind.to_bits()) << 32, 0, 0]);
                rec[6] = if i < 17 { 0 } else { hold(vec![u64::from(kind(n))]) };
                table.extend(rec);
            }
            let find = |n: &str| names.iter().position(|o| *o == n).unwrap() as u32;
            let f32s = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<u32>>();
            let mut u32s = |v: Vec<u32>| hold(v.chunks(2).map(|c| u64::from(c[0]) | u64::from(c.get(1).copied().unwrap_or(0)) << 32).collect());
            // Two days for each of these seasons: (type, until when).
            let days: [&[(&str, f32)]; 4] = [
                &[("am_clear_su", 0.3), ("am_sunny_su", 0.5), ("am_mixed_su", 0.6), ("am_shower_su", 0.7), ("am_overcast_su", 0.8), ("am_clear_cool_su", 1.0)],
                &[("am_scattered_clouds_su", 0.4), ("am_highpressure_su", 0.6), ("am_drizzle_su", 0.7), ("am_clear_su", 1.0)],
                &[("am_clear_su", 0.2), ("am_haze_su", 0.3), ("am_scattered_cool_clouds_su", 0.4), ("am_scattered_clouds_su", 0.5), ("am_mixed_heavy_su", 0.6), ("am_thunder_storm_su", 0.7), ("am_rain_su", 0.8), ("am_clear_cool_su", 1.0)],
                &[("am_veryhaze_su", 0.3), ("am_mixed_cool_su", 0.5), ("am_clouds_su", 0.55), ("am_shower_thin_su", 0.65), ("am_tropical_storm_su", 0.8), ("am_heavyrain_su", 0.9), ("am_highpressure_su", 1.0)],
            ];
            let mut patterns = Vec::new();
            for day in days {
                let types = u32s(day.iter().map(|d| find(d.0)).collect());
                let times = u32s(f32s(&day.iter().map(|d| d.1).collect::<Vec<_>>()));
                let n = day.len() as u64;
                patterns.extend([0, 0, 0, 0, types, n, times, n, 0, 0]);
            }
            // Every season's table; only these two are ever on.
            let list = [u32s(vec![0, 1]), u32s(vec![2, 3])];
            let cycles: Vec<u64> = list.into_iter().flat_map(|l| [0, l, 2, 0, 0]).collect();
            let cycles = hold(cycles);
            let sets: Vec<u64> = (0..4).flat_map(|_| [0, cycles, 2]).collect();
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
                put(t.g(g.day_patterns_count), 4u16);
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
                    let gone = (now - since) as f32 / 12.0;
                    match r.at(gone).or_else(|| crate::sky::blend_now(self.t.base).and_then(|b| r.after(gone, b))) {
                        Some((a, b, p)) => crate::sky::set_blend(self.t.base, a as usize, b as usize, p),
                        None => c.ramp = None,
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
        assert!(!seen.contains(&w.ty("am_tropical_storm_su")) && !seen.contains(&w.ty("am_hurricane")), "only with a hurricane");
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
        assert!(w.jumps == 0 && suffix(&w, w.shown.0) && suffix(&w, w.shown.1), "{:?}", w.shown);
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
        // A load: what the title has.
        c.flow = None;
        c.flow_next = Next::AtOnce;
        let rain = w.ty("am_rain_su");
        run(&mut w, &mut c, &mut now, (rain, rain, 1.0), true, STEP);
        assert_eq!((w.shown, c.flow_next), ((rain, rain, 1.0), Next::Slowly));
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

        #[test]
        fn dates_are_dates() {
            for (day, d, m, y) in [(0, 1, 1, 1970), (58, 28, 2, 1970), (59, 1, 3, 1970), (789, 29, 2, 1972), (20_000, 4, 10, 2024), (11_016, 29, 2, 2000)] {
                let at = date(day * 86_400 + 3723);
                assert_eq!((at.day, at.month + 1, at.year, at.hour, at.minute, at.second), (d, m, y, 1, 2, 3), "{day}");
                assert_eq!(sec(&at), day * 86_400 + 3723);
            }
        }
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
                (crate::sky::with_name(w.t.base, from, out.prev_type as i32), crate::sky::with_name(w.t.base, to, out.next_type as i32), p)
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
        use crate::settings::{HURRICANES, STORMS, step};
        const HOUR: i64 = 3600;
        let _one = crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        for (round, style) in [FlowStyle::Natural, FlowStyle::Eventful].into_iter().cycle().take(8).enumerate() {
            crate::settings::reset();
            // Hurricanes: rare, every day, none.
            step(HURRICANES, [0, 5, -1, 0][round / 2]);
            step(STORMS, [0, 0, 0, 4][round / 2]);
            CHANCE.set(77 + round as u64 * 7919);
            let (mut w, mut c) = (World::new(), Climate::default());
            let titles = (w.ty("am_clear_su"), w.ty("am_clear_su"), 1.0);
            let mut now = 20_000 * 86_400 + 5 * HOUR;
            for _ in 0..600 {
                w.tick(&mut c, now, titles, style, true);
                now += 60;
            }
            let made = forecast::MADE.get();
            // Each quarter of an hour of the next three days.
            // SAFETY: as in `World::new`.
            let said: Vec<_> = (0..72 * 4).map(|q| unsafe { forecast::look_up(&w.t, &mut c, q * HOUR / 4).unwrap() }).collect();
            let from = c.flow.as_ref().unwrap().last;
            let mut seen = std::collections::BTreeSet::new();
            for (q, said) in said.into_iter().enumerate() {
                let at = from + q as i64 * HOUR / 4;
                for now in (now..=at).step_by(20) {
                    w.tick(&mut c, now, titles, style, true);
                }
                w.tick(&mut c, at, titles, style, true);
                now = at;
                assert_eq!(said, named(&w, w.shown), "{style:?} {round}, {q}/4 h on");
                assert!(said.0 >= 17 && said.1 >= 17);
                seen.extend([said.0, said.1]);
            }
            assert!(seen.len() > 6 && w.jumps == 0);
            assert_eq!(forecast::MADE.get() - made, 1);
        }
        crate::settings::reset();
    }

    #[test]
    fn the_cloudy_pastel_sky_is_rare() {
        let n = (0..10_000).filter(|&d| dice(d, 17, 0x9A57) % 100 < PASTEL_CLOUDY).count();
        assert!((1200..1800).contains(&n), "{n} of 10000");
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
    fn hurricanes_are_rare_and_only_in_the_wet_season() {
        for rank in [0, 1, 2, 3, 4, 7] {
            assert!((0..3650).all(|d| hurricane_window(d, rank, Hurricanes::Rare).is_none()));
        }
        let sept = (0..10_000).filter(|&d| hurricane_window(d, 6, Hurricanes::Rare).is_some()).count();
        let summer = (0..10_000).filter(|&d| hurricane_window(d, 5, Hurricanes::Rare).is_some()).count();
        assert!((900..1500).contains(&sept), "{sept}");
        assert!((300..700).contains(&summer), "{summer}");
        for rank in 0..8 {
            let n = |how| (0..10_000).filter(|&d| hurricane_window(d, rank, how).is_some()).count();
            assert_eq!((n(Hurricanes::Off), n(Hurricanes::Chance(100))), (0, 10_000));
            assert!((2300..2700).contains(&n(Hurricanes::Chance(25))));
        }
        for d in 0..10_000 {
            if let Some(w) = hurricane_window(d, 6, Hurricanes::Rare) {
                assert!(w.start >= 10 && w.end <= 22 && w.end - w.start >= 4, "{w:?}");
                assert_eq!(hurricane_window(d, 6, Hurricanes::Rare), Some(w), "the same day, the same hurricane");
            }
        }
    }
}
