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
//!   more often), a hurricane is brought in for a few hours with the title's
//!   own overtime weather (as a script would), and handed back to the
//!   schedule after. Missions and scripts keep their own weather.
//! - **Weather types.** Right after the title's update has picked the two
//!   current weathers, another can be shown in its place ([`remap_types`]), the
//!   way the title itself puts a script's override there: so much of the
//!   weather is storms, rain, fog or clouds. It is drawn once per weather type and day, and stays for
//!   as long as that type is on; a new choice fades in.

use std::sync::Mutex;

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
/// Seconds the hurricane takes to come in and to go.
const HURRICANE_FADE_SEC: f32 = 60.0;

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
    /// The hurricane on now (its weather type), and the day it is for.
    hurricane: Option<(i32, i32)>,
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
    pub force_type: i32,
    /// The weather an overtime change is going to (-1: none).
    pub over_type: i32,
    pub cur_rank: i32,
}

/// Whether `force_type` is held by this module, a hurricane or the preview tool
/// (the watchdog leaves it: each lets itself go).
pub(super) fn holds(force_type: i32) -> bool {
    force_type >= 0
        && with(|c| c.hurricane.is_some_and(|(ty, _)| ty == force_type) || c.preview == Some(force_type))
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
        out.push_str(if with(|c| c.hurricane.is_some()) { "   Hurricane!" } else { "   Hurricanes on" });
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
        preview(t, now);
        hurricanes(t, now);
        new_types(t, now);
    }
}

/// The weather preview: holds the weather kind picked in the menu as a script
/// would; off (or a mission) gives the weather back to the schedule.
unsafe fn preview(t: &At, now: &Now) {
    let mut show: Option<(i32, &'static str)> = None;
    let mut release = false;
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
        let Some(kind) = crate::settings::preview_kind() else {
            if c.preview.take().is_some() {
                release = !now.mission;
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
                show = Some((ty as i32, name.unwrap_or("no known name")));
            }
            None => crate::settings::set_preview_kind(None),
        }
    });
    unsafe {
        if let Some((ty, name)) = show {
            t.lock_mutex();
            t.start_overtime_weather(ty as u32, PREVIEW_FADE_SEC, 1);
            t.unlock_mutex();
            tracing::info!("preview: type #{ty} ({name})");
        }
        if release {
            back_to_schedule(t, &now.clk, 5.0);
        }
    }
}

/// Hands the weather back to the schedule: an overtime change to what it
/// has now, over `fade_sec`, then the schedule again.
///
/// # Safety
/// On the title's thread, after its weather update.
unsafe fn back_to_schedule(t: &At, clk: &DateTime, fade_sec: f32) -> u32 {
    unsafe {
        let g = &t.w.globals;
        let mut probe = *clk;
        add_shifted_offset(t, &mut probe, get::<i32>(t.g(g.day_offset)), get_f32_atomic(t.g(g.time_offset)));
        let mut sd = SeasonDayState::default();
        let mut out = WeatherEvalOut::default();
        t.eval_dynamic_at_date(&mut probe, &mut sd, &mut out);
        let to = shown_as(t, out.next_type);
        t.lock_mutex();
        t.start_overtime_weather(to, fade_sec, 0);
        t.unlock_mutex();
        to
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
    with(|c| {
        // `scale_mine` stays: the minute scale is not in the save, ours lives on.
        c.offset_mine = None;
        c.own_offset = None;
        c.shuffle_days = 0;
        c.drift_sec = 0.0;
        c.last_clock = None;
        c.hurricane = None;
        c.preview = None;
        c.listed = false;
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
    let choices = *c.types.get_or_insert_with(crate::settings::weather_types);
    if ty < 0 || choices == Types::default() {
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
        to.and_then(|look| crate::sky::type_for(t.base, look)).map_or(ty, |i| i as i32)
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

/// Follows a new choice in the menu: fades to what the schedule's weather is
/// shown as with it.
///
/// # Safety
/// As [`tick`].
unsafe fn new_types(t: &At, now: &Now) {
    let want = crate::settings::weather_types();
    // Read again: the preview or a hurricane may have just begun.
    let g = &t.w.globals;
    let free = now.quiet && unsafe { get::<i32>(t.g(g.over_type_idx)) == -1 && get::<i32>(t.g(g.force_type_idx)) < 0 };
    let fade = with(|c| match c.types {
        None => {
            c.types = Some(want);
            false
        }
        Some(was) if was != want && free => {
            c.types = Some(want);
            c.drawn.clear();
            true
        }
        _ => false,
    });
    if fade {
        let to = unsafe { super::fade_to_schedule(t, &now.clk, 5.0, true) };
        tracing::info!("weather: new choices, fading to type #{to}");
    }
}

/// Right after the title's weather update (before the rain fix reads it):
/// puts the F10 weather type choices on the two current weathers, in quiet
/// free roam only.
///
/// # Safety
/// On the title's thread, right after its dynamic weather update.
pub(super) unsafe fn remap_types(t: &At) {
    if with(|c| *c.types.get_or_insert_with(crate::settings::weather_types)) == Types::default() {
        return;
    }
    unsafe {
        let g = &t.w.globals;
        let clk = get::<DateTime>(t.g(g.clock));
        let quiet = clock_is_valid(&clk)
            && get::<u8>(t.g(g.on_mission_flag)) == 0
            && get::<i32>(t.g(g.force_type_idx)) < 0
            && get::<u8>(t.g(g.freeze_weather)) == 0
            && get::<i32>(t.g(g.over_type_idx)) == -1
            && !(get::<i32>(t.g(g.script_trans_prev)) != -1 && get::<i32>(t.g(g.script_trans_next)) != -1);
        if !quiet {
            return;
        }
        let Some(looks) = crate::sky::current_looks(t.base) else { return };
        with(|c| {
            for (slot, &(ty, _)) in looks.iter().enumerate() {
                let to = shown_in(t, c, ty);
                if to != ty {
                    crate::sky::replace_current(t.base, slot, to as usize);
                }
            }
            c.drawn.retain(|d| looks.iter().any(|l| l.0 == d.0));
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

/// Brings a hurricane in on a hurricane day, and hands the weather back after.
unsafe fn hurricanes(t: &At, now: &Now) {
    let how = crate::settings::hurricanes();
    let on = how != Hurricanes::Off;
    let day = unsafe { t.days_since_year(&now.clk, 1970) };
    let window = hurricane_window(day, now.cur_rank, how);
    let hour = now.clk.hour;
    let mut release = false;
    let mut start: Option<i32> = None;
    with(|c| {
        if let Some((ty, for_day)) = c.hurricane {
            let still_ours = now.force_type == ty || (now.force_type < 0 && now.over_type == ty);
            if now.mission || !still_ours {
                // A mission or a script took the weather (or it was let go elsewhere).
                c.hurricane = None;
                tracing::info!("weather: hurricane left to the mission or script that took the weather");
                return;
            }
            let still = on && for_day == day && window.as_ref().is_some_and(|w| w.contains(&hour));
            if !still {
                c.hurricane = None;
                release = true;
            }
            return;
        }
        if on && now.quiet && c.preview.is_none() && window.as_ref().is_some_and(|w| w.contains(&hour)) {
            match unsafe { crate::sky::base_type_named(t.base, "hurricane") } {
                Some(ty) => start = Some(ty as i32),
                None => {
                    if !c.hurricane_missing_warned {
                        c.hurricane_missing_warned = true;
                        tracing::warn!("weather: no hurricane weather type in this build; hurricanes left out");
                    }
                }
            }
        }
        if let Some(ty) = start {
            c.hurricane = Some((ty, day));
        }
    });
    unsafe {
        if let Some(ty) = start {
            t.lock_mutex();
            t.start_overtime_weather(ty as u32, HURRICANE_FADE_SEC, 1);
            t.unlock_mutex();
            tracing::info!(
                "weather: hurricane coming in (type #{ty}) until {:02}:00",
                window.as_ref().map_or(0, |w| w.end)
            );
        }
        if release {
            let to = back_to_schedule(t, &now.clk, HURRICANE_FADE_SEC);
            tracing::info!("weather: hurricane passing, back to the schedule (type #{to})");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
