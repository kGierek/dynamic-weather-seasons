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
//! - **Falling snow.** The game's hail flakes ([`crate::snow`]), put on for the
//!   two weathers on now as the menu has it ([`snow`]); never in a save.

use std::sync::Mutex;
use std::time::Instant;

use super::{
    At, DateTime, SeasonDayState, WeatherEvalOut, add_shifted_offset, clock_is_valid, get,
    get_f32_atomic, put, put_f32_atomic,
};
use crate::settings::{Hurricanes, Types};
use crate::sky::Look;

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
}

#[derive(Clone, Copy, Debug)]
struct Ramp {
    from: i32,
    to: i32,
    start: Instant,
    sec: f32,
    /// At the end, `to` is held (a switch or the preview); else the schedule goes on.
    hold: bool,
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
    let length = crate::settings::rain_length();
    let mut out = String::new();
    if length > 1.0 {
        out.push_str(&format!("   Rain x{}", trim(length)));
    }
    if (day - 1.0).abs() > 0.001 || (night - 1.0).abs() > 0.001 {
        out.push_str(&format!("   Day {:.0}% Night {:.0}%", day * 100.0, night * 100.0));
    }
    for i in [crate::settings::STORMS, crate::settings::RAIN, crate::settings::FOG, crate::settings::CLOUDS] {
        if crate::settings::value(i) != 0 {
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
        out.push_str(if with(|c| c.drawn.iter().any(|d| d.2 == Some(Look::Hurricane))) { "   Hurricane!" } else { "   Hurricanes on" });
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
        let christmas = choice.christmas && crate::snow::is_christmas(now.clk.month, now.clk.day);
        // A forced or overridden weather (the menu's preview, a trainer) is the one on
        // screen, as the rain fix has it, not the cycle's.
        let blend = crate::sky::blend_now(t.base).map(|b| {
            let over = get::<i32>(t.g(g.override_type_idx));
            let force = get::<i32>(t.g(g.force_type_idx));
            if over >= 0 { (over, -1, 0.0) } else if force >= 0 { (force, -1, 0.0) } else { b }
        });
        let mut want = false;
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
            crate::snow::native::set(ground_white, falling);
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
    match unsafe { crate::sky::blend_now(t.base) } {
        Some((prev, next, interp)) if next >= 0 && (interp >= 0.5 || prev < 0) => next,
        Some((prev, _, _)) => prev,
        None => -1,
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

/// Starts a fade from what is on screen to `to` over `sec`, drawn by
/// [`apply_ramp`] after each of the title's weather updates.
///
/// # Safety
/// On the title's thread.
unsafe fn start_ramp(t: &At, to: i32, sec: f32, hold: bool) {
    let from = unsafe { shown_now(t) };
    let from = if from < 0 { to } else { from };
    with(|c| c.ramp = (to >= 0).then(|| Ramp { from, to, start: Instant::now(), sec, hold }));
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
        let p = ramp_at(r.start.elapsed().as_secs_f32(), r.sec);
        if p < 1.0 {
            crate::sky::set_blend(t.base, r.from as usize, r.to as usize, p);
            return;
        }
        with(|c| c.ramp = None);
        crate::sky::set_blend(t.base, r.to as usize, r.to as usize, 1.0);
        if r.hold {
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
    let length = crate::settings::rain_length();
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
            let step = step as f32;
            if length > 1.0 && wet >= WET_FROM {
                c.drift_sec = (c.drift_sec + step * (1.0 - 1.0 / length)).min(MAX_DRIFT_SEC);
            } else if c.drift_sec > 0.0 && wet < WET_FROM {
                c.drift_sec = (c.drift_sec - step * CATCH_UP).max(0.0);
            }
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
        // The season switch right after puts the title's offset back to its own
        // (his log): that is not someone else's, the days go on top of it.
        c.shuffled = true;
        by
    })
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
unsafe fn game_sec(t: &At, clk: &DateTime) -> i64 {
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
            let clk = get::<DateTime>(t.g(t.w.globals.clock));
            let day = t.days_since_year(&clk, 1970).wrapping_add(c.shuffle_days);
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
            let clk = unsafe { get::<DateTime>(t.g(t.w.globals.clock)) };
            let day = unsafe { t.days_since_year(&clk, 1970) }.wrapping_add(c.shuffle_days);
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
            let clk = get::<DateTime>(t.g(g.clock));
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
    with(|c| unsafe { shown_in(t, c, ty as i32) }) as u32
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
            && !(get::<i32>(t.g(g.script_trans_prev)) != -1 && get::<i32>(t.g(g.script_trans_next)) != -1);
        if !quiet || mission_weather(t) {
            return;
        }
        let Some(looks) = crate::sky::current_looks(t.base) else { return };
        let on_mission = get::<u8>(t.g(g.on_mission_flag)) != 0;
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
            // Winter in the Florida overhaul: when it was last wet on screen.
            let rank = (get::<u32>(t.g(g.active_cycle_idx)) * 2 + get::<u32>(t.g(g.active_season_idx))) as i32;
            if c.types.is_some_and(|ty| ty.florida)
                && winter(rank)
                && crate::sky::wet_level(t.base).is_some_and(|w| w >= 0.5)
            {
                c.last_winter_wet = Some(game_sec(t, &clk));
            }
        });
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
