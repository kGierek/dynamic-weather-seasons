//! Dynamic weather progression and seasonal schedule fixes, installed before
//! the title runs (`larp_game::hooks::Weather`).
//!
//! Ported from the community fix by sov87
//! (<https://github.com/sov87/larp-weather-fix>, commit 4a675df,
//! GPL-3.0-or-later), whose own patch targets `larp-dilih` `rel/1.2.2`; the
//! hooks here are rebased onto this tree's build table.
//!
//! All seasonal weather equivalences and cycle/subseason hashes are discovered
//! at runtime from the title's own loaded in-memory `SetEntry` / `CycleEntry` /
//! `DayPattern` tables — no title data tables or asset strings are embedded.
//!
//! Opt-in: the fixes are installed only when `LARP_WEATHER_FIX=1` and this
//! build has a weather hook table (`larp_game::hooks::Hooks::weather`). They
//! are not installed, and no state of theirs is armed, otherwise.

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::hooks::{Function, Weather};

mod climate;
mod flow;

const MAX_WEATHER_TYPES: usize = 256;
const MAX_SUBSEASONS: usize = 8;

const POST_MISSION_GRACE_SEC: f32 = 15.0;
const POST_SAVE_GRACE_SEC: f32 = 30.0;
const FREEROAM_TIMEOUT_SEC: f32 = 120.0;
const RECENT_WINDOW: Duration = Duration::from_secs(600);
const CLOCK_RUNNING_WINDOW: Duration = Duration::from_secs(5);

pub(super) struct At {
    w: Weather,
    base: usize,
    is_1021: bool,
}

static AT: OnceLock<At> = OnceLock::new();

fn at() -> &'static At {
    AT.get().expect("weather hooks installed before title runs")
}

// Original trampolines populated by `larp_loader::detour`.
static ORIG_CLEAR_WEATHER_PERSIST: AtomicUsize = AtomicUsize::new(0);
static ORIG_RESET_WEATHER_OVERRIDES: AtomicUsize = AtomicUsize::new(0);
static ORIG_FIND_WEATHER_IN_SEASON: AtomicUsize = AtomicUsize::new(0);
static ORIG_HANDOFF_TO_DYNAMIC: AtomicUsize = AtomicUsize::new(0);
static ORIG_EVAL_OFFSET_HOURS: AtomicUsize = AtomicUsize::new(0);
static ORIG_GET_PREV_DAY_PATTERN: AtomicUsize = AtomicUsize::new(0);
static ORIG_UPDATE_DYNAMIC: AtomicUsize = AtomicUsize::new(0);
static ORIG_UPDATE_OVERTIME: AtomicUsize = AtomicUsize::new(0);
static ORIG_WEATHER_CLOCK_SAVE: AtomicUsize = AtomicUsize::new(0);
static ORIG_WEATHER_CLOCK_LOAD: AtomicUsize = AtomicUsize::new(0);

// Runtime equivalence map built once from the title's loaded `DayPattern` tables.
struct RuntimeSeasonMap {
    /// Generic (`arr_a`) index for a given seasonal (`arr_b`) index, or `-1`.
    b_to_a: [i16; MAX_WEATHER_TYPES],
    /// Seasonal (`arr_b`) index for `(generic_idx, subseason_rank)`, or `-1`.
    a_to_b: [[i16; MAX_SUBSEASONS]; MAX_WEATHER_TYPES],
}

static SEASON_MAP: OnceLock<RuntimeSeasonMap> = OnceLock::new();

// Diagnostic counters (logged at powers of two / milestones).
static DAY0_WRAPS_FIXED: AtomicU32 = AtomicU32::new(0);

// Game-thread state.
static PENDING_SEASON_SYNC: AtomicBool = AtomicBool::new(true);
static SEASON_TABLE_LOGGED: AtomicBool = AtomicBool::new(false);
/// An override ran this session (or vanilla was chosen on purpose and a save came
/// in, which may hold an overridden season): the story mode takes the story's
/// season back once, in either direction.
static RETURN_TO_STORY: AtomicBool = AtomicBool::new(false);
/// A save was loaded (or the session started) since vanilla last looked at it.
static STORY_RECHECK: AtomicBool = AtomicBool::new(true);
/// In-game hour (hours since 1970) last reported by the hourly debug diagnostic
/// (`i32::MIN`: none yet).
static LAST_DIAG_HOUR: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(i32::MIN);
/// Set once a season override asked for a rank this build's table does not have.
static MISSING_RANK_WARNED: AtomicBool = AtomicBool::new(false);
/// Set after a season switch so the next tick reports the new season's day.
static DIAG_AFTER_SWITCH: AtomicBool = AtomicBool::new(false);

/// Season override: what `LARP_WEATHER_SEASON` asks for (needs `LARP_WEATHER_FIX=1`);
/// the F10 menu's Weather: seasons, when set, wins (see `season_mode`).
///
/// - unset: `florida` (unless the F10 menu says otherwise);
/// - `vanilla` / `story` / invalid: the original behaviour (seasons follow the story,
///   forward only), after one return to the story's season (see `RETURN_TO_STORY`);
/// - `0`..=`7`: hold exactly that season (moves back as well as forward);
/// - `florida`: like `random`, but each next season is mostly a neighbouring one, and
///   `LARP_WEATHER_RAIN` (or the F10 rain chance) sets how often it is a wet one;
/// - `year`: a compressed calendar year, seasons in calendar order with their real
///   relative lengths, one year every `LARP_WEATHER_YEAR_DAYS` in-game days (24);
/// - `random`: a new season every `LARP_WEATHER_SEASON_DAYS` in-game days (default 2),
///   switched at 06:00, drawn from a shuffled bag so every season comes up before any
///   repeats; the bag is weighted towards the wet seasons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SeasonMode {
    Story,
    Fixed(i32),
    /// A new season every `days` days, drawn from `bag` (see `SeasonBag`).
    Random { days: i32, bag: SeasonBag },
    /// A compressed calendar year: the seasons in calendar order, each lasting as
    /// long (relative to the others) as it does in the real year, one year every
    /// `year_days` in-game days.
    Year { year_days: i32 },
}

/// Which seasons the random modes draw from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SeasonBag {
    /// `florida`: the next season is mostly a neighbouring one, weighted by the rain
    /// chance (the F10 menu's, else `LARP_WEATHER_RAIN`), see [`florida_weights`].
    Florida,
    /// `random`: every season, weighted towards rain, from a shuffled bag.
    Mixed,
}

/// The rain chance `LARP_WEATHER_RAIN` gives: `low`, `normal`, `high`, or a
/// percentage (`40`, `40%`). Unset or unreadable: `normal`.
fn parse_rain_chance(value: Option<&str>) -> f32 {
    let Some(v) = value.map(|v| v.trim().to_ascii_lowercase()) else { return RAIN_NORMAL };
    match v.as_str() {
        "low" => RAIN_LOW,
        "normal" => RAIN_NORMAL,
        "high" => RAIN_HIGH,
        t => t
            .trim_end_matches('%')
            .trim()
            .parse::<f32>()
            .ok()
            .filter(|p| (0.0..=100.0).contains(p))
            .map_or(RAIN_NORMAL, |p| p / 100.0),
    }
}

const RAIN_LOW: f32 = 0.20;
const RAIN_NORMAL: f32 = 0.35;
const RAIN_HIGH: f32 = 0.55;

/// The rain chance now: the F10 menu's when it is set, else `LARP_WEATHER_RAIN`.
fn rain_chance() -> f32 {
    static ENV: OnceLock<f32> = OnceLock::new();
    crate::settings::rain_chance()
        .unwrap_or_else(|| *ENV.get_or_init(|| parse_rain_chance(std::env::var("LARP_WEATHER_RAIN").ok().as_deref())))
}

/// How the dry seasons share what the rain chance leaves: the shoulder seasons
/// (4: late spring, 7: late October) most, then spring (3), then winter (0 to 2).
const DRY_WEIGHT: [f32; MAX_SUBSEASONS] = [0.6, 0.6, 0.6, 0.8, 1.0, 0.0, 0.0, 1.0];
/// At a rain chance of 0: the dry winter months alone (0 to 2, mid-December to
/// March), none of the shoulder seasons whose days can bring a shower.
const DRY_WINTER: [f32; MAX_SUBSEASONS] = [0.6, 0.6, 0.6, 0.0, 0.0, 0.0, 0.0, 0.0];
const WET_RANKS: [usize; 2] = [5, 6];
/// The same as bits, and those of [`DRY_WINTER`].
pub(crate) const RAINY: u8 = 1 << WET_RANKS[0] | 1 << WET_RANKS[1];
const DRIEST: u8 = 0b111;

/// How much more likely a season this far round the year is (ranks run in
/// calendar order, 7 wraps to 0): mostly the next or previous one.
const NEAR: [f32; 5] = [0.0, 1.0, 0.3, 0.08, 0.03];

/// All eight seasons allowed (bit = rank).
const ALL_SEASONS: u8 = 0xFF;

/// The weight of every rank as the next season after `from` with rain chance
/// `chance` (0 to 1), among the seasons `allowed` (bit = rank; the F10 season
/// switches). `neighbours`: weight by distance round the year too (the first
/// season after loading does not). `from` itself never comes next. Without an
/// allowed wet season the chance goes to the dry ones, and the other way round.
fn florida_weights(from: i32, chance: f32, neighbours: bool, allowed: u8) -> [f32; MAX_SUBSEASONS] {
    let allowed = if allowed == 0 { ALL_SEASONS } else { allowed };
    let ok = |rank: usize| allowed & (1 << rank) != 0;
    let masked = |table: &[f32; MAX_SUBSEASONS]| {
        let mut d = *table;
        for (rank, v) in d.iter_mut().enumerate() {
            if !ok(rank) || WET_RANKS.contains(&rank) {
                *v = 0.0;
            }
        }
        d
    };
    let mut chance = chance.clamp(0.0, 1.0);
    let mut dry = masked(if chance <= 0.0 { &DRY_WINTER } else { &DRY_WEIGHT });
    if dry.iter().sum::<f32>() <= 0.0 {
        dry = masked(&DRY_WEIGHT);
    }
    let dry_total: f32 = dry.iter().sum();
    let wet_count = WET_RANKS.iter().filter(|&&r| ok(r)).count();
    if wet_count == 0 {
        chance = 0.0;
    } else if dry_total <= 0.0 {
        chance = 1.0;
    }
    let mut w = [0.0f32; MAX_SUBSEASONS];
    for (rank, slot) in w.iter_mut().enumerate() {
        let base = if !ok(rank) {
            0.0
        } else if WET_RANKS.contains(&rank) {
            chance / wet_count as f32
        } else if dry_total > 0.0 {
            (1.0 - chance) * dry[rank] / dry_total
        } else {
            0.0
        };
        let dist = {
            let d = (rank as i32 - from).rem_euclid(MAX_SUBSEASONS as i32);
            d.min(MAX_SUBSEASONS as i32 - d) as usize
        };
        let near = if neighbours { NEAR[dist.min(NEAR.len() - 1)] } else { f32::from(u8::from(dist != 0)) };
        *slot = if rank as i32 == from { 0.0 } else { base * near };
    }
    w
}

/// In-game days per compressed calendar year unless `LARP_WEATHER_YEAR_DAYS` says
/// otherwise. At 24, the wet season (late June to late October) lasts about 8 days.
const DEFAULT_YEAR_DAYS: i32 = 24;
/// Day of year at which the compressed year starts when the title's table has no
/// rank 0 (Dec 15, where rank 0, the dry season the story begins in, starts in build
/// b99f876b). Normally the year starts where the loaded table says rank 0 starts.
const FALLBACK_YEAR_START_DOY: i32 = 349;

/// The rank whose season covers `doy` (0..365), given each rank's starting day of
/// year as the title's table has it. Seasons wrap round the end of the year.
fn rank_for_doy(starts: &[i32], doy: i32) -> i32 {
    // The season with the latest start at or before `doy`; if none, the one with the
    // latest start overall (it runs over New Year).
    let mut best: Option<(i32, usize)> = None;
    let mut latest: Option<(i32, usize)> = None;
    for (rank, &start) in starts.iter().enumerate() {
        if start < 0 {
            continue;
        }
        if latest.is_none_or(|(s, _)| start > s) {
            latest = Some((start, rank));
        }
        if start <= doy && best.is_none_or(|(s, _)| start > s) {
            best = Some((start, rank));
        }
    }
    best.or(latest).map_or(0, |(_, r)| r as i32)
}

/// Day of year the compressed year has reached on `weather_day`, for a year that
/// starts on day of year `start_doy` (rank 0's start in the title's table).
fn florida_doy(weather_day: i32, year_days: i32, start_doy: i32) -> i32 {
    let y = year_days.max(1);
    let pos = weather_day.rem_euclid(y);
    (start_doy.rem_euclid(365) + pos * 365 / y) % 365
}

/// Starting day of year of every rank (`ci * 2 + si`) in the title's loaded weather
/// table; -1 for a rank the table does not have.
unsafe fn season_starts(t: &At) -> [i32; MAX_SUBSEASONS] {
    let mut starts = [-1i32; MAX_SUBSEASONS];
    unsafe {
        let g = &t.w.globals;
        let set_count = usize::from(get::<u16>(t.g(g.weather_set_count)));
        let sets = get::<*const SetEntry>(t.g(g.weather_sets_ptr));
        if sets.is_null() {
            return starts;
        }
        for ci in 0..set_count {
            let set = *sets.add(ci);
            if set.cycles.is_null() {
                continue;
            }
            for si in 0..usize::from(set.count) {
                let rank = ci * 2 + si;
                if rank < MAX_SUBSEASONS {
                    starts[rank] = (*set.cycles.add(si)).day_of_year;
                }
            }
        }
    }
    starts
}

fn parse_season_mode(value: Option<&str>, days: Option<&str>) -> SeasonMode {
    let Some(v) = value.map(str::trim) else { return SeasonMode::Story };
    if v.eq_ignore_ascii_case("year") || v.eq_ignore_ascii_case("calendar") {
        let year_days = days
            .map(str::trim)
            .and_then(|d| d.parse::<i32>().ok())
            .filter(|d| (8..=365).contains(d))
            .unwrap_or(DEFAULT_YEAR_DAYS);
        return SeasonMode::Year { year_days };
    }
    let bag = if v.eq_ignore_ascii_case("florida") {
        Some(SeasonBag::Florida)
    } else if v.eq_ignore_ascii_case("random") {
        Some(SeasonBag::Mixed)
    } else {
        None
    };
    if let Some(bag) = bag {
        let days = days
            .map(str::trim)
            .and_then(|d| d.parse::<i32>().ok())
            .filter(|d| (1..=30).contains(d))
            .unwrap_or(DEFAULT_SEASON_DAYS);
        return SeasonMode::Random { days, bag };
    }
    match v.parse::<i32>() {
        Ok(r) if (0..MAX_SUBSEASONS as i32).contains(&r) => SeasonMode::Fixed(r),
        _ => SeasonMode::Story,
    }
}

fn season_mode() -> SeasonMode {
    static ENV: OnceLock<SeasonMode> = OnceLock::new();
    let env = *ENV.get_or_init(|| {
        let value = std::env::var("LARP_WEATHER_SEASON").ok();
        let is_year = value
            .as_deref()
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("year") || v.trim().eq_ignore_ascii_case("calendar"));
        let days = std::env::var(if is_year { "LARP_WEATHER_YEAR_DAYS" } else { "LARP_WEATHER_SEASON_DAYS" }).ok();
        parse_season_mode(value.as_deref(), days.as_deref())
    });
    // The F10 menu's choices win when they are set; else the environment's
    // (or the default).
    let days = match env {
        SeasonMode::Random { days, .. } => days,
        _ => DEFAULT_SEASON_DAYS,
    };
    // The F10 season length wins over the environment's.
    let days = crate::settings::season_days().unwrap_or(days);
    let env = match env {
        SeasonMode::Random { bag, .. } => SeasonMode::Random { days, bag },
        other => other,
    };
    // Nothing chosen anywhere (no F10 choice, no `LARP_WEATHER_SEASON`): florida
    // overhaul. An explicit `vanilla` / `story` (or an F10 vanilla) keeps the story's.
    static ENV_SET: OnceLock<bool> = OnceLock::new();
    let env_set = *ENV_SET.get_or_init(|| std::env::var("LARP_WEATHER_SEASON").is_ok_and(|v| !v.trim().is_empty()));
    let env = if env_set { env } else { SeasonMode::Random { days, bag: SeasonBag::Florida } };
    match crate::settings::weather_seasons() {
        Some(1) => SeasonMode::Story,
        Some(2) => SeasonMode::Random { days, bag: SeasonBag::Florida },
        Some(3) => SeasonMode::Random { days, bag: SeasonBag::Mixed },
        _ => env,
    }
}

/// Whether vanilla was chosen on purpose: in F10, or `LARP_WEATHER_SEASON` set to
/// `vanilla` / `story`. (Vanilla for another reason, an unreadable value, does not
/// move the season back.)
fn vanilla_chosen() -> bool {
    static ENV: OnceLock<bool> = OnceLock::new();
    crate::settings::weather_seasons() == Some(1)
        || *ENV.get_or_init(|| {
            std::env::var("LARP_WEATHER_SEASON").is_ok_and(|v| {
                let v = v.trim();
                v.eq_ignore_ascii_case("vanilla") || v.eq_ignore_ascii_case("story")
            })
        })
}

/// How the season mode draws.
fn chooser(bag: SeasonBag) -> Chooser {
    match bag {
        SeasonBag::Florida => Chooser::Florida(rain_chance()),
        // With an F10 rain chance, random follows it too; without, the bag.
        SeasonBag::Mixed => crate::settings::rain_chance().map_or(Chooser::Bag(&SEASON_BAG), Chooser::Jump),
    }
}

/// What the menu's choices for the seasons come to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ToCome {
    /// The seasons (bit = rank) that are drawn sooner or later, whichever there is now.
    pub seasons: u8,
    /// Whether the rainy season chance changes how often one of them is: where the mode has a rainy and a dry one to draw.
    /// (At 0% it leaves out the dry ones that can have a shower, too, with or without a rainy one.)
    pub by_chance: bool,
}

/// That, with `on` (one of winter, spring, summer and autumn) switched on. `None`: the seasons are the story's.
pub(crate) fn seasons_to_come(on: Option<u8>) -> Option<ToCome> {
    let SeasonMode::Random { bag, .. } = season_mode() else { return None };
    let mut plan = SeasonPlan::new(0);
    (plan.allowed, plan.shares) = (crate::settings::seasons_allowed(), crate::settings::season_shares());
    if let Some(season) = on.filter(|&season| !crate::settings::season_comes(season)) {
        plan.allowed |= 3 << (season * 2);
    }
    let drawn = if plan.rest() > 0 { plan.others() } else { 0 };
    let has = |some: u8| drawn & some != 0;
    let at_none = crate::settings::rain_chance() == Some(0.0) && has(DRIEST) && has(!(DRIEST | RAINY));
    Some(ToCome { seasons: plan.to_come(chooser(bag)), by_chance: has(RAINY) && has(!RAINY) || at_none })
}

/// What F10 changed since the last call (nothing on the first): `.0` the
/// season mode or the shuffle choice (a new season now), `.1` the seasons
/// switched on or off or given a chance (a new season only if the current one is now off). A new
/// rainy season chance counts from the next change on.
fn menu_choice_changed() -> (bool, bool) {
    static LAST: AtomicU64 = AtomicU64::new(u64::MAX);
    let mode = u64::from(crate::settings::weather_seasons().unwrap_or(0));
    let shuffles = u64::from(crate::settings::season_shuffles());
    // Three bits a season.
    let seasons = (0..8).fold(0u64, |all, r| all << 3 | u64::from(crate::settings::season(r)));
    let key = (mode << 32) | (seasons << 8) | shuffles;
    let last = LAST.swap(key, Ordering::AcqRel);
    if last == u64::MAX {
        return (false, false);
    }
    let draw = (last >> 32) != (key >> 32) || (last & 0xFF) != (key & 0xFF);
    let mask = ((last >> 8) & 0xFF_FFFF) != ((key >> 8) & 0xFF_FFFF);
    (draw, mask)
}

/// The fix's name for the F10 line, when the weather fix is in.
pub(crate) fn fix_version() -> Option<&'static str> {
    AT.get().map(|_| climate::VERSION)
}

/// The F10 line's part for the extras (rain length, day and night, hurricanes),
/// empty without the weather fix or when all are as the game.
pub(crate) fn fix_extras() -> String {
    if AT.get().is_some() { climate::status() } else { String::new() }
}

/// Hour of the in-game day at which a random season change happens.
const SEASON_CHANGE_HOUR: i32 = 6;
/// The random bag, weighted towards rain: the wet-season ranks (5: late June,
/// 6: September) three times each, late spring (4) twice, every other season once.
/// Nearly half the draws are a wet season.
const SEASON_BAG: [i32; 13] = [0, 1, 2, 3, 4, 4, 5, 5, 5, 6, 6, 6, 7];
/// Days each random season lasts unless `LARP_WEATHER_SEASON_DAYS` says otherwise:
/// long enough for the weather to build up to rain before the next season.
const DEFAULT_SEASON_DAYS: i32 = 2;

/// A new in-game day must hold this long (real time) before it counts. The clock can
/// flicker between two days for a moment (around the change hour, while loading or
/// sleeping); without this every flicker would draw a new season.
const SEASON_DAY_SETTLE: Duration = Duration::from_secs(5);

/// How [`SeasonPlan::wanted`] picks the next season.
#[derive(Clone, Copy)]
enum Chooser {
    /// From a shuffled bag of these ranks.
    Bag(&'static [i32]),
    /// Any season but the current one, by this rain chance alone (no pull to the
    /// neighbours): `random` once the F10 rain chance is set.
    Jump(f32),
    /// The Florida way, with this rain chance.
    Florida(f32),
}

/// A season with the in-game day it was drawn on and the mode that drew it: kept in a
/// file beside the mod, so that a restart of the game does not draw a new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct KeptSeason {
    rank: i32,
    day: i32,
    bag: SeasonBag,
}

impl KeptSeason {
    fn text(self) -> String {
        format!(
            "; Dynamic Weather & Seasons: the season now, for the next start. Safe to delete.\r\nseason = {}\r\nday = {}\r\nmode = {:?}\r\n",
            self.rank, self.day, self.bag
        )
    }

    fn read(text: &str) -> Option<Self> {
        let get = |key: &str| {
            text.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == key).map(|(_, v)| v.trim())
        };
        let bag = match get("mode")? {
            "Florida" => SeasonBag::Florida,
            "Mixed" => SeasonBag::Mixed,
            _ => return None,
        };
        let rank = get("season")?.parse().ok().filter(|r| (0..MAX_SUBSEASONS as i32).contains(r))?;
        Some(Self { rank, day: get("day")?.parse().ok()?, bag })
    }
}

static KEPT_FILE: OnceLock<std::path::PathBuf> = OnceLock::new();

/// The in-game day (since 1970) the season that goes on was drawn on; `i32::MIN`: none is known.
static SEASON_SINCE: AtomicI32 = AtomicI32::new(i32::MIN);

/// The in-game day (since 1970, from 06:00 on) the season now was drawn on; none if the story or the calendar has them, or nothing is drawn yet.
pub(crate) fn season_since() -> Option<i32> {
    Some(SEASON_SINCE.load(Ordering::Relaxed)).filter(|day| *day != i32::MIN)
}

/// Takes the season of the last session from `path`, and keeps it there from now on.
pub(crate) fn keep_season_in(path: std::path::PathBuf) {
    let kept = crate::place::kept(&path).and_then(|text| KeptSeason::read(&text));
    if let Ok(mut plan) = season_plan().lock() {
        plan.kept = kept;
    }
    let _ = KEPT_FILE.set(path);
}

fn keep_season(kept: KeptSeason) {
    static LAST: AtomicU32 = AtomicU32::new(0);
    let Some(path) = KEPT_FILE.get() else { return };
    crate::place::keep(path, &LAST, "weather: the season", move |_| kept.text());
}

/// The first season of a session only waits for the clock to hold this long, so
/// that it comes in with the loading.
const FIRST_SEASON_SETTLE: Duration = Duration::from_secs(1);

struct SeasonPlan {
    /// The season held when the game was last closed, for the first draw.
    kept: Option<KeptSeason>,
    bag: Vec<i32>,
    /// The seasons it may pick (bit = rank; the F10 season switches).
    allowed: u8,
    /// The seasons that come exactly this often, in 100.
    shares: [Option<u32>; MAX_SUBSEASONS],
    /// A shuffle or another choice asked for this draw: not the season now, if
    /// there is another.
    asked: bool,
    current: i32,
    last_day: i32,
    rng: u64,
    seen_day: i32,
    seen_since: Option<Instant>,
    /// A save was just loaded: its day counts as soon as the first of a session does.
    loading: bool,
}

impl SeasonPlan {
    fn new(seed: u64) -> Self {
        Self {
            kept: None,
            bag: Vec::new(),
            allowed: ALL_SEASONS,
            shares: [None; MAX_SUBSEASONS],
            asked: false,
            current: -1,
            last_day: i32::MIN,
            rng: seed | 1,
            seen_day: i32::MIN,
            seen_since: None,
            loading: false,
        }
    }

    fn next_u32(&mut self) -> u32 {
        // xorshift64*
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        (x.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 32) as u32
    }

    /// Refills the bag in an order with no season twice in a row, and whose first
    /// draw (the bag's last element) differs from `avoid`.
    fn refill(&mut self, avoid: i32, source: &[i32]) {
        let mut bag = source.to_vec();
        for _ in 0..200 {
            for i in (1..bag.len()).rev() {
                let j = (self.next_u32() as usize) % (i + 1);
                bag.swap(i, j);
            }
            let no_pairs = bag.windows(2).all(|w| w[0] != w[1]);
            if no_pairs && bag.last() != Some(&avoid) {
                break;
            }
        }
        self.bag = bag;
    }

    fn draw(&mut self, avoid: i32, source: &[i32]) -> i32 {
        // Drop what was switched off since the bag was filled.
        let allowed = self.allowed;
        self.bag.retain(|&r| allowed & (1 << (r & 7)) != 0);
        if self.bag.is_empty() {
            // Only the allowed seasons (all of them if that leaves none).
            let allowed: Vec<i32> = source.iter().copied().filter(|&r| self.allowed & (1 << (r & 7)) != 0).collect();
            let from = if allowed.is_empty() { source.to_vec() } else { allowed };
            self.refill(avoid, &from);
        }
        self.bag.pop().unwrap_or(0)
    }

    /// The next Florida season after `from` (the first after loading when
    /// `first`): one rank drawn by [`florida_weights`].
    fn florida_next(&mut self, from: i32, chance: f32, first: bool) -> i32 {
        let w = florida_weights(from, chance, !first, self.allowed);
        let total: f32 = w.iter().sum();
        if total <= 0.0 {
            return self.draw(from, &SEASON_BAG);
        }
        let mut x = (self.next_u32() as f32 / u32::MAX as f32) * total;
        for (rank, &wi) in w.iter().enumerate() {
            if wi <= 0.0 {
                continue;
            }
            if x < wi {
                return rank as i32;
            }
            x -= wi;
        }
        w.iter().rposition(|&wi| wi > 0.0).map_or(0, |r| r as i32)
    }

    /// Right after the first draw of a session: the season of the last one in its place,
    /// while its days last. Not for an older or a much later save, another mode, a season
    /// switched off since, or a draw that was asked for.
    fn kept_instead(&mut self, bag: SeasonBag, weather_day: i32, days: i32) -> Option<KeptSeason> {
        let kept = self.kept.take()?;
        let lasts = (-1..days).contains(&weather_day.saturating_sub(kept.day));
        let on = self.allowed & (1 << kept.rank) != 0 && self.shares[kept.rank as usize] != Some(0);
        if kept.bag != bag || !lasts || !on {
            return None;
        }
        self.current = kept.rank;
        self.last_day = kept.day.min(weather_day);
        Some(kept)
    }

    /// Draws anew at the next call, as at the start of the game.
    fn forget(&mut self) {
        self.current = -1;
        self.last_day = i32::MIN;
    }

    /// Draws anew at the next call (the F10 choices changed), as after loading.
    fn redraw(&mut self) {
        self.current = -1;
        self.last_day = i32::MIN;
        self.bag.clear();
        self.asked = true;
        self.kept = None;
    }

    /// What is left of 100 for the seasons without a chance of their own, if there are any.
    fn rest(&self) -> u32 {
        let any = (0..MAX_SUBSEASONS).any(|r| self.allowed & (1 << r) != 0 && self.shares[r].is_none());
        if any { 100u32.saturating_sub(self.shares.iter().flatten().sum()) } else { 0 }
    }

    /// One of the seasons with a chance of their own; `None`: the mode draws,
    /// among the others.
    fn share_next(&mut self, from: i32) -> Option<i32> {
        let asked = std::mem::take(&mut self.asked);
        if self.shares.iter().all(Option::is_none) {
            return None;
        }
        let (mut shares, rest) = (self.shares.map(|s| s.unwrap_or(0)), self.rest());
        if asked && let Some(now) = usize::try_from(from).ok().filter(|&r| r < MAX_SUBSEASONS) {
            let others = rest + shares.iter().enumerate().filter(|s| s.0 != now).map(|s| s.1).sum::<u32>();
            if others > 0 {
                shares[now] = 0;
            }
        }
        let total = rest + shares.iter().sum::<u32>();
        if total == 0 {
            return None;
        }
        let mut x = self.next_u32() % total;
        for (rank, &share) in shares.iter().enumerate() {
            if x < share {
                return Some(rank as i32);
            }
            x -= share;
        }
        None
    }

    /// The seasons the mode may draw: the allowed ones without a chance of their own.
    fn others(&self) -> u8 {
        let others = (0..8).filter(|&r| self.shares[r].is_none()).fold(0, |m, r| m | 1 << r) & self.allowed;
        if others == 0 { self.allowed } else { others }
    }

    /// The seasons (bit = rank) that are drawn sooner or later, whichever there is now.
    fn to_come(&self, chooser: Chooser) -> u8 {
        let of = |some: &dyn Fn(usize) -> bool| (0..MAX_SUBSEASONS).filter(|&r| some(r)).fold(0, |all, r| all | 1 << r);
        let own = of(&|r| self.shares[r].is_some_and(|s| s > 0));
        if own != 0 && self.rest() == 0 {
            return own;
        }
        let others = self.others();
        let next = |from: usize| match chooser {
            Chooser::Bag(source) => of(&|r| source.contains(&(r as i32))) & others,
            Chooser::Jump(chance) | Chooser::Florida(chance) => {
                let weights = florida_weights(from as i32, chance, false, others);
                // With none left of these the bag has all of them.
                Some(of(&|r| weights[r] > 0.0)).filter(|some| *some != 0).unwrap_or(others)
            }
        };
        (0..MAX_SUBSEASONS).fold(own, |all, from| all | next(from))
    }

    /// The season wanted on `weather_day` (days counted from the change hour), changing
    /// every `days` days. Returns `(season, changed_now)`; `season` is -1 until the first
    /// draw. A day counts only once it has held for `SEASON_DAY_SETTLE`; a draw happens
    /// when `days` have passed, or when the day went back more than one (an older save).
    fn wanted(
        &mut self,
        weather_day: i32,
        days: i32,
        cur_rank: i32,
        now: Instant,
        chooser: Chooser,
        slept: bool,
    ) -> (i32, bool) {
        if weather_day != self.seen_day {
            self.seen_day = weather_day;
            self.seen_since = Some(now);
        }
        // After a sleep the new day is drawn at once: the change has to come on
        // this tick, behind the black screen.
        let settled = (slept && self.current >= 0)
            || self.seen_since.is_some_and(|t0| {
                let wait = if self.current < 0 || self.loading { FIRST_SEASON_SETTLE } else { SEASON_DAY_SETTLE };
                now.saturating_duration_since(t0) >= wait
            });
        if !settled {
            return (self.current, false);
        }
        let due = self.current < 0
            || weather_day < self.last_day.saturating_sub(1)
            || weather_day.saturating_sub(self.last_day) >= days;
        if due {
            let first = self.current < 0;
            let avoid = if first { cur_rank } else { self.current };
            self.current = self.share_next(avoid).unwrap_or_else(|| {
                let others = self.others();
                let allowed = std::mem::replace(&mut self.allowed, others);
                let next = match chooser {
                    Chooser::Bag(source) => self.draw(avoid, source),
                    Chooser::Jump(chance) => self.florida_next(avoid, chance, true),
                    Chooser::Florida(chance) => self.florida_next(avoid, chance, first),
                };
                self.allowed = allowed;
                next
            });
            self.last_day = weather_day;
        } else if weather_day < self.last_day {
            // Back by one day (e.g. the hour stepped back over the change hour): keep
            // the season, and count the next change from here.
            self.last_day = weather_day;
        }
        (self.current, due)
    }
}

/// Bytes of the title's data (build 1.0.2.1) that are 0 outside and 1 while
/// the player is inside a building (a vehicle does not count): found by
/// comparing outside and indoor snapshots, then followed live through doors.
const INDOORS: [usize; 4] = [0x76d_57b2, 0x926_e83c, 0x92d_ef65, 0x99a_ae18];

/// Whether the player is inside a building: at least two of [`INDOORS`] say
/// so (one odd byte alone does not). Not a season gate any more (windows show
/// the sky); kept for later.
///
/// # Safety
/// `base` is the mapped image of build 1.0.2.1.
#[allow(dead_code)]
unsafe fn indoors(base: usize) -> bool {
    // SAFETY: bytes of the title's own data section, mapped for as long as it runs.
    INDOORS.iter().filter(|&&rva| unsafe { *((base + rva) as *const u8) } == 1).count() >= 2
}

/// What [`SeasonGate::step`] goes by, read every tick.
#[derive(Clone, Copy)]
struct GateTick {
    now: Instant,
    /// The season wanted and the one the title has.
    want: i32,
    cur: i32,
    /// Free roam with nothing holding the weather.
    quiet: bool,
    /// A choice in F10 changed on this tick.
    chosen: bool,
    /// The in-game time, in minutes since midnight.
    minute: i32,
    /// The clock jumped over the night on this very tick (a sleep, behind a
    /// black screen of a moment).
    slept: bool,
    /// A sleep's change is still to come (the sleep delay): nothing else first.
    waking: bool,
}

/// When a season may change. The light follows the season at once (its date
/// moves the sun) and only the weather can fade, so a season waits for a moment
/// when the jump is not seen: a load, a jump of the clock (sleep), inside a
/// building, or the dead of night. A choice made in F10 does not wait.
struct SeasonGate {
    loaded: bool,
    quiet_since_load: Option<Instant>,
    chosen: bool,
    last_cur: i32,
    last_want: i32,
    flipped_at: Option<Instant>,
    waiting: bool,
}

/// How long after a load's first free tick a season may still change.
const GATE_LOAD: Duration = Duration::from_secs(5);
/// So long at most, if the season is still another one.
const GATE_LOAD_MOST: Duration = Duration::from_secs(60);
/// Not before this.
const GATE_LOAD_FIRST: Duration = Duration::from_millis(1500);
/// The same after the title put its own season back.
const GATE_JUMP: Duration = Duration::from_secs(3);
/// The dark of the night, when a season may change: 22:00 to 04:50 (his
/// measure: from 05:00 the sky shows the change).
const NIGHT_FROM: i32 = 22 * 60;
const NIGHT_TO: i32 = 4 * 60 + 50;

/// Whether `minute` (since midnight) is in the dark of the night.
fn dark(minute: i32) -> bool {
    minute >= NIGHT_FROM || minute < NIGHT_TO
}

/// The clock moving at least this far forward in one tick is a sleep (or a
/// skip): the title sets it behind a black screen.
const SLEEP_JUMP_SEC: i64 = 30 * 60;

/// Whether a jump of the clock from `from` to `to` (seconds since 1970) is a
/// sleep through the dark of the night: forward, long enough, and over at
/// least one minute of 22:00 to 04:50.
fn slept_through_night(from: i64, to: i64) -> bool {
    if to - from < SLEEP_JUMP_SEC {
        return false;
    }
    let (a, b) = (from.div_euclid(60), to.div_euclid(60));
    (b - a) >= 24 * 60 || (a + 1..=b).any(|m| dark(m.rem_euclid(24 * 60) as i32))
}

impl SeasonGate {
    const fn new() -> Self {
        Self {
            loaded: true,
            quiet_since_load: None,
            chosen: false,
            last_cur: -1,
            last_want: -1,
            flipped_at: None,
            waiting: false,
        }
    }

    fn on_load(&mut self) {
        *self = Self { chosen: self.chosen, ..Self::new() };
    }

    /// Why the season may change on this tick, if it may.
    fn step(&mut self, k: GateTick) -> Option<&'static str> {
        let within = |t: Option<Instant>, d: Duration| t.is_some_and(|t0| k.now.saturating_duration_since(t0) < d);
        // The title left the season we held: its light has just jumped anyway.
        if k.want == self.last_want && self.last_cur == k.want && k.cur != k.want {
            self.flipped_at = Some(k.now);
        }
        self.last_cur = k.cur;
        self.last_want = k.want;
        self.chosen |= k.chosen;
        if self.loaded && k.quiet {
            let since = *self.quiet_since_load.get_or_insert(k.now);
            let since = k.now.saturating_duration_since(since);
            // Our own change is not over in that time where the title put its own back.
            self.loaded = since < GATE_LOAD || (k.want != k.cur && since < GATE_LOAD_MOST);
            // The title sets the save's season 0.6 s after the first tick.
            if since < GATE_LOAD_FIRST {
                return None;
            }
        }
        if k.want == k.cur {
            self.chosen = false;
            self.waiting = false;
            return None;
        }
        if !k.quiet {
            return None;
        }
        let why = if self.chosen {
            GATE_CHOSEN
        } else if self.loaded {
            GATE_LOADED
        } else if k.slept {
            GATE_SLEPT
        } else if k.waking {
            return None;
        } else if within(self.flipped_at, GATE_JUMP) {
            "the title had put its own back"
        } else if dark(k.minute) {
            "at night"
        } else {
            if !self.waiting {
                self.waiting = true;
                tracing::info!(
                    "weather: season rank {} waits for the night (22:00 to 04:50) or a load (now rank {})",
                    k.want,
                    k.cur
                );
            }
            return None;
        };
        Some(why)
    }
}

/// A save was loaded: a new season, if so chosen.
static DRAW_BY_LOAD: AtomicBool = AtomicBool::new(false);

/// A save was loaded: its clock is on at the next update.
static CLOCK_BY_LOAD: AtomicBool = AtomicBool::new(false);
/// So long after that update the clock's jumps are the load's, no sleep: another save's day, and two seconds later the hour
/// he gets up at in it. The game does not show the world before four or five seconds.
const LOAD_TAKES: Duration = Duration::from_secs(10);

/// [`SeasonGate::step`]'s reason for a choice made in F10.
const GATE_CHOSEN: &str = "chosen in the menu";
/// And for the moment a save was loaded.
const GATE_LOADED: &str = "after a load";
/// And for a sleep through the night, on the tick the clock jumps.
const GATE_SLEPT: &str = "slept through the night";

/// Day debounce for the Florida year (same reason as in `SeasonPlan`).
#[derive(Default)]
struct FloridaSettle {
    seen_day: Option<i32>,
    seen_since: Option<Instant>,
    day: Option<i32>,
    last_logged: Option<(i32, i32)>,
}

impl FloridaSettle {
    /// The last in-game day that held for `SEASON_DAY_SETTLE`, if any.
    fn settled(&mut self, weather_day: i32, now: Instant, slept: bool) -> Option<i32> {
        if self.seen_day != Some(weather_day) {
            self.seen_day = Some(weather_day);
            self.seen_since = Some(now);
            if slept {
                self.day = Some(weather_day);
            }
        }
        if self
            .seen_since
            .is_some_and(|t0| now.saturating_duration_since(t0) >= SEASON_DAY_SETTLE)
        {
            self.day = Some(weather_day);
        }
        self.day
    }
}

fn florida_settle() -> &'static Mutex<FloridaSettle> {
    static F: OnceLock<Mutex<FloridaSettle>> = OnceLock::new();
    F.get_or_init(|| Mutex::new(FloridaSettle::default()))
}

fn season_plan() -> &'static Mutex<SeasonPlan> {
    static P: OnceLock<Mutex<SeasonPlan>> = OnceLock::new();
    P.get_or_init(|| {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9e37_79b9_7f4a_7c15);
        Mutex::new(SeasonPlan::new(seed ^ u64::from(std::process::id())))
    })
}

/// Logs every weather set / cycle the title has loaded, once, so we can see
/// which rank is which season (by day of year).
unsafe fn log_season_table_once(t: &At, cur_ci: u32, cur_si: u32, story_rank: i32) {
    if SEASON_TABLE_LOGGED.swap(true, Ordering::AcqRel) {
        return;
    }
    unsafe {
        let g = &t.w.globals;
        let set_count = usize::from(get::<u16>(t.g(g.weather_set_count)));
        let sets = get::<*const SetEntry>(t.g(g.weather_sets_ptr));
        tracing::info!(
            "weather: season override: season table: {set_count} set(s); current ({cur_ci}, {cur_si}) rank {}; story rank {story_rank}; mode {:?}",
            cur_ci * 2 + cur_si,
            season_mode()
        );
        if sets.is_null() {
            return;
        }
        for ci in 0..set_count {
            let set = *sets.add(ci);
            if set.cycles.is_null() {
                continue;
            }
            for si in 0..usize::from(set.count) {
                let cyc = *set.cycles.add(si);
                tracing::debug!(
                    "weather: season override:   rank {} = ({ci}, {si}) set {:#010x} cycle {:#010x} DOY {} days {}",
                    ci * 2 + si,
                    set.hash,
                    cyc.hash,
                    cyc.day_of_year,
                    cyc.count
                );
            }
        }
    }
}

struct WatchdogState {
    last_story_rank: i32,
    prev_on_mission: u8,
    prev_active_presets: u32,
    mission_ended_at: Option<Instant>,
    last_save_at: Option<Instant>,
    last_clock_sec_key: i32,
    last_clock_adv_at: Option<Instant>,
    last_tick_at: Option<Instant>,
    lock_accum_sec: f32,
    tracked_lock_type: i32,
    tracked_frozen: u8,
    last_override_sync_at: Option<Instant>,
    gate: SeasonGate,
}

impl Default for WatchdogState {
    fn default() -> Self {
        Self {
            last_story_rank: -2,
            prev_on_mission: 0,
            prev_active_presets: 0,
            mission_ended_at: None,
            last_save_at: None,
            last_clock_sec_key: -1,
            last_clock_adv_at: None,
            last_tick_at: None,
            lock_accum_sec: 0.0,
            tracked_lock_type: -2,
            tracked_frozen: 0,
            last_override_sync_at: None,
            gate: SeasonGate::new(),
        }
    }
}

static WATCHDOG: OnceLock<Mutex<WatchdogState>> = OnceLock::new();

fn watchdog() -> &'static Mutex<WatchdogState> {
    WATCHDOG.get_or_init(|| Mutex::new(WatchdogState::default()))
}

// ---------------------------------------------------------------------------
// Title binary layouts (verified against build b99f876b)
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct DateTime {
    weekday: i32,
    day: i32,    // 1..=31
    month: i32,  // 0..=11
    year: i32,   // >= 1970
    hour: i32,   // 0..=23
    minute: i32, // 0..=59
    second: i32, // 0..=59
    ms: i32,     // 0..=999
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct SeasonDayState {
    cycle_idx: u32,
    season_idx: u32,
    day_idx: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct WeatherEvalOut {
    prev_type: u32,
    next_type: u32,
    interp: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CycleEntry {
    hash: u32,
    day_of_year: i32,
    days: *const u32,
    count: u16,
    capacity: u16,
    _pad: [u8; 16],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SetEntry {
    hash: u32,
    _pad0: u32,
    cycles: *const CycleEntry,
    count: u16,
    capacity: u16,
    _pad1: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct DayPattern {
    _header: [u8; 16],
    arr_a: *const u32,
    count_a: u16,
    _cap_a: u16,
    _pad_a: u32,
    arr_b: *const u32,
    count_b: u16,
    _cap_b: u16,
    _pad_b: u32,
    cum_times: *const f32,
    count_t: u16,
    _cap_t: u16,
    _pad_t: u32,
    _tail: [u8; 16],
}

const _: () = assert!(std::mem::size_of::<DateTime>() == 32);
const _: () = assert!(std::mem::size_of::<CycleEntry>() == 40);
const _: () = assert!(std::mem::size_of::<SetEntry>() == 24);
const _: () = assert!(std::mem::size_of::<DayPattern>() == 80);

// ---------------------------------------------------------------------------
// Memory & title call helpers
// ---------------------------------------------------------------------------

/// # Safety
/// `addr` must be readable for `T`.
unsafe fn get<T: Copy>(addr: usize) -> T {
    unsafe { (addr as *const T).read_unaligned() }
}

/// # Safety
/// `addr` must be writable for `T`.
unsafe fn put<T>(addr: usize, value: T) {
    unsafe { (addr as *mut T).write_unaligned(value) }
}

/// Atomic 32-bit float load for globals shared with save callbacks (`time_offset`).
///
/// # Safety
/// `addr` must point to live, readable memory for an `f32`.
pub(super) unsafe fn get_f32_atomic(addr: usize) -> f32 {
    if addr.is_multiple_of(core::mem::align_of::<AtomicU32>()) {
        // SAFETY: aligned 4-byte global accessed atomically across threads.
        f32::from_bits(unsafe { &*(addr as *const AtomicU32) }.load(Ordering::Acquire))
    } else {
        unsafe { get::<f32>(addr) }
    }
}

/// Atomic 32-bit float store for globals shared with save callbacks (`time_offset`).
///
/// # Safety
/// `addr` must point to live, writable memory for an `f32`.
pub(super) unsafe fn put_f32_atomic(addr: usize, value: f32) {
    if addr.is_multiple_of(core::mem::align_of::<AtomicU32>()) {
        // SAFETY: aligned 4-byte global accessed atomically across threads.
        unsafe { &*(addr as *const AtomicU32) }.store(value.to_bits(), Ordering::Release);
    } else {
        unsafe { put::<f32>(addr, value) };
    }
}

/// Shifts `probe` forward by `day_off` days and `time_off` day-fraction without
/// crossing back into 1969 before `1970-01-01`.
///
/// # Safety
/// On the title's thread with a valid `DateTime`.
pub(super) unsafe fn add_shifted_offset(t: &At, probe: &mut DateTime, day_off: i32, time_off: f32) {
    unsafe {
        if day_off != 0 {
            t.add_days(probe, day_off);
        }
        let sec = if time_off.is_finite() { (time_off * 86_400.0).round() as i32 } else { 0 };
        if sec != 0 {
            let days_from_1970 = t.days_since_year(probe, 1970);
            let day_sec = probe.hour * 3600 + probe.minute * 60 + probe.second;
            if days_from_1970 > 0 || day_sec + sec >= 0 {
                t.add_seconds(probe, sec);
            } else {
                probe.hour = 0;
                probe.minute = 0;
                probe.second = 0;
                probe.ms = 0;
            }
        }
    }
}

impl At {
    fn g(&self, rva: usize) -> usize {
        self.base + rva
    }

    /// (A test's functions can lie anywhere.)
    fn f(&self, rva: usize) -> usize {
        self.base.wrapping_add(rva)
    }

    unsafe fn lock_mutex(&self) {
        let f: extern "system" fn(usize) = unsafe { std::mem::transmute(self.f(self.w.calls.lock_mutex)) };
        f(self.g(self.w.globals.script_mutex));
    }

    unsafe fn unlock_mutex(&self) {
        let f: extern "system" fn(usize) = unsafe { std::mem::transmute(self.f(self.w.calls.unlock_mutex)) };
        f(self.g(self.w.globals.script_mutex));
    }

    unsafe fn condition_is_active(&self, hash: u32) -> bool {
        let f: extern "system" fn(u32) -> u8 =
            unsafe { std::mem::transmute(self.f(self.w.calls.condition_is_active)) };
        f(hash) != 0
    }

    unsafe fn get_ms_per_game_min(&self) -> i32 {
        let f: extern "system" fn() -> i32 = unsafe { std::mem::transmute(self.f(self.w.calls.get_ms_per_game_min)) };
        f()
    }

    unsafe fn eval_dynamic_at_date(&self, dt: *mut DateTime, sd: *mut SeasonDayState, out: *mut WeatherEvalOut) {
        let f: extern "system" fn(*mut DateTime, *mut SeasonDayState, *mut WeatherEvalOut) -> u64 =
            unsafe { std::mem::transmute(self.f(self.w.calls.eval_dynamic_at_date)) };
        f(dt, sd, out);
    }

    unsafe fn set_weather_cycle_season(&self, cycle_hash: u32, season_hash: u32) {
        let f: extern "system" fn(u32, u32) =
            unsafe { std::mem::transmute(self.f(self.w.calls.set_weather_cycle_season)) };
        f(cycle_hash, season_hash);
    }

    unsafe fn clear_forced_weather(&self) {
        let f: extern "system" fn() -> u64 =
            unsafe { std::mem::transmute(self.f(self.w.calls.clear_forced_weather)) };
        f();
    }

    unsafe fn start_overtime_weather(&self, type_idx: u32, dur_sec: f32, persist_after: u8) {
        let f: extern "system" fn(u32, f32, u8) =
            unsafe { std::mem::transmute(self.f(self.w.calls.start_overtime_weather)) };
        f(type_idx, dur_sec, persist_after);
    }

    unsafe fn find_segment_end_time(&self, state: *const SeasonDayState, frac_day: f32) -> f32 {
        let f: extern "system" fn(*const SeasonDayState, f32) -> f32 =
            unsafe { std::mem::transmute(self.f(self.w.calls.find_segment_end_time)) };
        f(state, frac_day)
    }

    unsafe fn find_segment_start_time(&self, state: *const SeasonDayState, frac_day: f32) -> f32 {
        let f: extern "system" fn(*const SeasonDayState, f32) -> f32 =
            unsafe { std::mem::transmute(self.f(self.w.calls.find_segment_start_time)) };
        f(state, frac_day)
    }

    unsafe fn get_time_scale_for_tod(&self, frac_day: f32) -> f32 {
        let f: extern "system" fn(f32) -> f32 =
            unsafe { std::mem::transmute(self.f(self.w.calls.get_time_scale_for_tod)) };
        f(frac_day)
    }

    unsafe fn frac_day_to_hms(&self, frac_day: f32, h: *mut u32, m: *mut u32, s: *mut u32) {
        let f: extern "system" fn(f32, *mut u32, *mut u32, *mut u32) =
            unsafe { std::mem::transmute(self.f(self.w.calls.frac_day_to_hms)) };
        f(frac_day, h, m, s);
    }

    unsafe fn diff_seconds(&self, a: *const DateTime, b: *const DateTime) -> i32 {
        let f: extern "system" fn(*const DateTime, *const DateTime) -> i32 =
            unsafe { std::mem::transmute(self.f(self.w.calls.diff_seconds)) };
        f(a, b)
    }

    unsafe fn add_seconds(&self, dt: *mut DateTime, seconds: i32) {
        let f: extern "system" fn(*mut DateTime, i32) -> u64 =
            unsafe { std::mem::transmute(self.f(self.w.calls.add_seconds)) };
        f(dt, seconds);
    }

    unsafe fn add_days(&self, dt: *mut DateTime, days: i32) {
        let f: extern "system" fn(*mut DateTime, i32) -> u64 =
            unsafe { std::mem::transmute(self.f(self.w.calls.add_days)) };
        f(dt, days);
    }

    unsafe fn epoch_seconds(&self, dt: *const DateTime, epoch_year: u32) -> i32 {
        let f: extern "system" fn(*const DateTime, u32) -> i32 =
            unsafe { std::mem::transmute(self.f(self.w.calls.epoch_seconds)) };
        f(dt, epoch_year)
    }

    unsafe fn days_since_year(&self, dt: *const DateTime, epoch_year: u32) -> i32 {
        let f: extern "system" fn(*const DateTime, u32) -> i32 =
            unsafe { std::mem::transmute(self.f(self.w.calls.days_since_year)) };
        f(dt, epoch_year)
    }
}

fn time_of_day_fraction(dt: &DateTime) -> f32 {
    let h = dt.hour as f32
        + (dt.minute as f32) / 60.0
        + (dt.second as f32) / 3600.0
        + (dt.ms as f32) / 3_600_000.0;
    h / 24.0
}

fn clock_is_valid(c: &DateTime) -> bool {
    (1970..2600).contains(&c.year)
        && (0..12).contains(&c.month)
        && (1..=31).contains(&c.day)
        && (0..24).contains(&c.hour)
        && (0..60).contains(&c.minute)
        && (0..60).contains(&c.second)
}

unsafe fn weather_tables_ready(t: &At) -> bool {
    let g = &t.w.globals;
    let set_count = unsafe { get::<u16>(t.g(g.weather_set_count)) };
    let pat_count = unsafe { get::<u16>(t.g(g.day_patterns_count)) };
    let sets = unsafe { get::<*const SetEntry>(t.g(g.weather_sets_ptr)) };
    let pats = unsafe { get::<*const DayPattern>(t.g(g.day_patterns_ptr)) };
    if set_count < 4 || pat_count == 0 || sets.is_null() || pats.is_null() {
        return false;
    }
    let ci = unsafe { get::<u32>(t.g(g.active_cycle_idx)) };
    let si = unsafe { get::<u32>(t.g(g.active_season_idx)) };
    if ci >= u32::from(set_count) {
        return false;
    }
    let set = unsafe { *sets.add(ci as usize) };
    if set.cycles.is_null() || si >= u32::from(set.count) {
        return false;
    }
    let cyc = unsafe { *set.cycles.add(si as usize) };
    !cyc.days.is_null() && cyc.count > 0
}

unsafe fn get_active_preset_count(t: &At) -> u32 {
    let mgr = unsafe { get::<usize>(t.g(t.w.globals.atmos_preset_mgr_ptr)) };
    if mgr == 0 {
        return 0;
    }
    unsafe { get::<u32>(mgr + 4) }
}

/// Builds the generic <-> seasonal weather equivalence map once from the
/// title's loaded in-memory `DayPattern` `arr_a` / `arr_b` pairs.
unsafe fn ensure_season_map(t: &At) -> &'static RuntimeSeasonMap {
    SEASON_MAP.get_or_init(|| {
        let mut map = RuntimeSeasonMap {
            b_to_a: [-1; MAX_WEATHER_TYPES],
            a_to_b: [[-1; MAX_SUBSEASONS]; MAX_WEATHER_TYPES],
        };
        let g = &t.w.globals;
        let set_count = unsafe { get::<u16>(t.g(g.weather_set_count)) }.min(4);
        let pat_count = usize::from(unsafe { get::<u16>(t.g(g.day_patterns_count)) });
        let sets = unsafe { get::<*const SetEntry>(t.g(g.weather_sets_ptr)) };
        let pats = unsafe { get::<*const DayPattern>(t.g(g.day_patterns_ptr)) };
        if sets.is_null() || pats.is_null() || pat_count == 0 {
            return map;
        }
        for ci in 0..usize::from(set_count) {
            let set = unsafe { *sets.add(ci) };
            if set.cycles.is_null() {
                continue;
            }
            let sub_count = usize::from(set.count).min(2);
            for si in 0..sub_count {
                let rank = ci * 2 + si;
                if rank >= MAX_SUBSEASONS {
                    continue;
                }
                let cyc = unsafe { *set.cycles.add(si) };
                if cyc.days.is_null() {
                    continue;
                }
                for d in 0..usize::from(cyc.count) {
                    let pat_idx = unsafe { *cyc.days.add(d) } as usize;
                    if pat_idx >= pat_count {
                        continue;
                    }
                    let pat = unsafe { *pats.add(pat_idx) };
                    if pat.arr_a.is_null() || pat.arr_b.is_null() {
                        continue;
                    }
                    let n = usize::from(pat.count_a.min(pat.count_b));
                    for j in 0..n {
                        let a = unsafe { *pat.arr_a.add(j) } as usize;
                        let b = unsafe { *pat.arr_b.add(j) } as usize;
                        if a < MAX_WEATHER_TYPES && b < MAX_WEATHER_TYPES {
                            if map.b_to_a[b] < 0 {
                                map.b_to_a[b] = a as i16;
                            }
                            if map.a_to_b[a][rank] < 0 {
                                map.a_to_b[a][rank] = b as i16;
                            }
                        }
                    }
                }
            }
        }
        map
    })
}

/// Scans the active subseason's generic `arr_a` slots directly for `type_idx`.
unsafe fn find_in_season_array_a(t: &At, type_idx: i32, out_day_off: *mut i32, out_time_off: *mut f32) -> bool {
    if type_idx < 0 || out_day_off.is_null() || out_time_off.is_null() || !unsafe { weather_tables_ready(t) } {
        return false;
    }
    let g = &t.w.globals;
    let ci = unsafe { get::<u32>(t.g(g.active_cycle_idx)) } as usize;
    let si = unsafe { get::<u32>(t.g(g.active_season_idx)) } as usize;
    let sets = unsafe { get::<*const SetEntry>(t.g(g.weather_sets_ptr)) };
    let pats = unsafe { get::<*const DayPattern>(t.g(g.day_patterns_ptr)) };
    let pat_count = usize::from(unsafe { get::<u16>(t.g(g.day_patterns_count)) });
    let cyc = unsafe { *(*sets.add(ci)).cycles.add(si) };
    let num_days = u32::from(cyc.count);
    if num_days == 0 {
        return false;
    }

    let clk = unsafe { get::<DateTime>(t.g(g.clock)) };
    if !clock_is_valid(&clk) {
        return false;
    }
    let raw_days = unsafe { t.days_since_year(&clk, 1970) }.max(0);
    let base_idx = (raw_days as u32) % num_days;
    let cur_frac = time_of_day_fraction(&clk);

    for d in 0..num_days {
        let idx = ((base_idx + d) % num_days) as usize;
        let pat_idx = unsafe { *cyc.days.add(idx) } as usize;
        if pat_idx >= pat_count {
            continue;
        }
        let pat = unsafe { *pats.add(pat_idx) };
        if pat.arr_a.is_null() || pat.cum_times.is_null() || pat.count_a == 0 || pat.count_t < pat.count_a {
            continue;
        }
        let mut found = false;
        let mut best_time = 0.0f32;
        let mut best_dist = 2.0f32;
        for j in 0..usize::from(pat.count_a) {
            if unsafe { *pat.arr_a.add(j) } as i32 == type_idx {
                let frac = unsafe { *pat.cum_times.add(j) };
                let dist = (frac - cur_frac).abs();
                if dist < best_dist {
                    best_dist = dist;
                    best_time = frac;
                    found = true;
                }
            }
        }
        if found {
            let mut diff = best_time - cur_frac;
            if diff.abs() < 0.01 {
                diff = 0.0;
            }
            unsafe {
                *out_day_off = d as i32;
                *out_time_off = diff;
            }
            return true;
        }
    }
    false
}

unsafe fn query_story_min_rank(t: &At) -> i32 {
    let g = &t.w.globals;
    let slots = unsafe { get::<u32>(t.g(g.story_cond_slots)) };
    let table = unsafe { get::<usize>(t.g(g.story_cond_table_ptr)) };
    if slots == 0 || table == 0 {
        return 0;
    }
    for &(cond_hash, ci, si) in &t.w.story_stages {
        if unsafe { t.condition_is_active(cond_hash) } {
            return (ci * 2 + si) as i32;
        }
    }
    0
}

// ---------------------------------------------------------------------------
// Detour implementations
// ---------------------------------------------------------------------------

/// Fix 2a: Season-suffix / runtime `DayPattern` lookup + non-negative `day_offset`.
extern "system" fn hook_find_weather_in_season(type_idx: i32, out_day_off: *mut i32, out_time_off: *mut f32) -> u8 {
    let t = at();
    let orig: extern "system" fn(i32, *mut i32, *mut f32) -> u8 =
        unsafe { std::mem::transmute(ORIG_FIND_WEATHER_IN_SEASON.load(Ordering::Acquire)) };
    let mut ok = orig(type_idx, out_day_off, out_time_off);

    unsafe {
        if ok == 0 && weather_tables_ready(t) {
            let g = &t.w.globals;
            let ci = get::<u32>(t.g(g.active_cycle_idx)) as usize;
            let si = get::<u32>(t.g(g.active_season_idx)) as usize;
            let rank = ci * 2 + si;

            // 1. Direct scan of the active subseason's generic `arr_a` slots.
            if find_in_season_array_a(t, type_idx, out_day_off, out_time_off) {
                ok = 1;
                tracing::debug!("weather: matched type #{type_idx} via active subseason arr_a (cycle={ci}, sub={si})");
            }

            // 2. Runtime equivalence graph across loaded `DayPattern` tables.
            if ok == 0 && type_idx >= 0 && (type_idx as usize) < MAX_WEATHER_TYPES && rank < MAX_SUBSEASONS {
                let map = ensure_season_map(t);
                let mut candidate = i32::from(map.a_to_b[type_idx as usize][rank]);
                if candidate < 0 {
                    let canon = map.b_to_a[type_idx as usize];
                    if canon >= 0 && (canon as usize) < MAX_WEATHER_TYPES {
                        candidate = i32::from(map.a_to_b[canon as usize][rank]);
                        if candidate < 0 && find_in_season_array_a(t, i32::from(canon), out_day_off, out_time_off) {
                            ok = 1;
                            tracing::debug!(
                                "weather: remapped type #{type_idx} via canonical #{canon} in arr_a (cycle={ci}, sub={si})"
                            );
                        }
                    }
                }
                if ok == 0 && candidate >= 0 && candidate != type_idx {
                    ok = orig(candidate, out_day_off, out_time_off);
                    if ok != 0 {
                        tracing::debug!(
                            "weather: remapped type #{type_idx} -> #{candidate} (cycle={ci}, sub={si})"
                        );
                    }
                }
            }
        }

        // Keep `*out_day_off >= 0` so negative offsets never push 1970-01-XX
        // into 1969 inside `days_since_year(..., 1970)`.
        if ok != 0 && !out_day_off.is_null() && !out_time_off.is_null() && weather_tables_ready(t) {
            let g = &t.w.globals;
            let ci = get::<u32>(t.g(g.active_cycle_idx)) as usize;
            let si = get::<u32>(t.g(g.active_season_idx)) as usize;
            let sets = get::<*const SetEntry>(t.g(g.weather_sets_ptr));
            let num_days = i32::from((*(*sets.add(ci)).cycles.add(si)).count);
            if num_days > 0 {
                let mut day_off = *out_day_off;
                while day_off < 0 {
                    day_off += num_days;
                }
                let clk = get::<DateTime>(t.g(g.clock));
                let raw_days = t.days_since_year(&clk, 1970);
                if raw_days + day_off <= 0 && *out_time_off < 0.0 {
                    day_off += num_days;
                }
                *out_day_off = day_off;
            }
        }
    }
    ok
}

/// Fix 2b: Never leave `force_type_idx` stuck when `allow_fallback == 0` fails lookup.
extern "system" fn hook_handoff_to_dynamic(type_idx: i32, allow_fallback: u8) {
    let t = at();
    let orig: extern "system" fn(i32, u8) =
        unsafe { std::mem::transmute(ORIG_HANDOFF_TO_DYNAMIC.load(Ordering::Acquire)) };
    orig(type_idx, allow_fallback);

    unsafe {
        let g = &t.w.globals;
        let force = get::<i32>(t.g(g.force_type_idx));
        let over = get::<i32>(t.g(g.over_type_idx));
        if allow_fallback == 0 && force >= 0 && over == -1 {
            tracing::debug!("weather: unmapped handoff for type #{type_idx}, falling back to dynamic");
            orig(type_idx, 1);
            if get::<i32>(t.g(g.force_type_idx)) >= 0 && get::<i32>(t.g(g.over_type_idx)) == -1 {
                t.clear_forced_weather();
            }
        }
    }
}

/// Fix 2c: Also clear `persist_after_over` when `CLEAR_WEATHER_TYPE_PERSIST`
/// runs mid-overtime transition.
extern "system" fn hook_clear_weather_persist() {
    let t = at();
    unsafe {
        let g = &t.w.globals;
        let force = get::<i32>(t.g(g.force_type_idx));
        let over = get::<i32>(t.g(g.over_type_idx));
        let pers_after = get::<u8>(t.g(g.persist_after_over));
        if force < 0 && over != -1 && pers_after == 1 {
            put::<u8>(t.g(g.persist_after_over), 0);
            tracing::debug!("weather: cleared mid-overtime persist flag for type #{over}");
        }
    }
    let orig: extern "system" fn() =
        unsafe { std::mem::transmute(ORIG_CLEAR_WEATHER_PERSIST.load(Ordering::Acquire)) };
    orig();
}

/// Fix 5: Implement `_RESET_WEATHER_OVERRIDES` (empty lock/unlock stub in this build).
extern "system" fn hook_reset_weather_overrides(ctx: usize) -> i64 {
    let t = at();
    let orig: extern "system" fn(usize) -> i64 =
        unsafe { std::mem::transmute(ORIG_RESET_WEATHER_OVERRIDES.load(Ordering::Acquire)) };
    let ret = orig(ctx);
    if ctx == 0 {
        return ret;
    }

    unsafe {
        // Negative arg count at ctx+16 is a native-ID discovery query, not a script call.
        let arg_count = get::<i32>(ctx + 16);
        if arg_count < 0 {
            return ret;
        }
        t.lock_mutex();
        let g = &t.w.globals;
        let force = get::<i32>(t.g(g.force_type_idx));
        let over = get::<i32>(t.g(g.over_type_idx));
        let freeze = get::<u8>(t.g(g.freeze_weather));
        let pers_after = get::<u8>(t.g(g.persist_after_over));
        if force >= 0 || freeze != 0 || (over != -1 && pers_after == 1) {
            put::<u8>(t.g(g.freeze_weather), 0);
            if over != -1 && pers_after == 1 {
                put::<u8>(t.g(g.persist_after_over), 0);
            }
            hook_clear_weather_persist();
            if get::<i32>(t.g(g.force_type_idx)) >= 0 && get::<i32>(t.g(g.over_type_idx)) == -1 {
                t.clear_forced_weather();
            }
            tracing::debug!("weather: _RESET_WEATHER_OVERRIDES cleared residual lock/freeze");
        }
        t.unlock_mutex();
    }
    ret
}

/// Fix 4: Fix unsigned `(day_idx - 1) % num_days` wraparound on day 0.
extern "system" fn hook_get_prev_day_pattern(state: *const SeasonDayState) -> usize {
    let t = at();
    let orig: extern "system" fn(*const SeasonDayState) -> usize =
        unsafe { std::mem::transmute(ORIG_GET_PREV_DAY_PATTERN.load(Ordering::Acquire)) };
    if state.is_null() || !unsafe { weather_tables_ready(t) } {
        return orig(state);
    }

    unsafe {
        let g = &t.w.globals;
        let s = *state;
        let set_count = get::<u16>(t.g(g.weather_set_count));
        if s.cycle_idx >= u32::from(set_count) {
            return orig(state);
        }
        let sets = get::<*const SetEntry>(t.g(g.weather_sets_ptr));
        let set = *sets.add(s.cycle_idx as usize);
        if set.cycles.is_null() || s.season_idx >= u32::from(set.count) {
            return orig(state);
        }
        let cyc = *set.cycles.add(s.season_idx as usize);
        let num_days = u32::from(cyc.count);
        if cyc.days.is_null() || num_days == 0 {
            return orig(state);
        }

        if s.day_idx == 0 {
            let n = DAY0_WRAPS_FIXED.fetch_add(1, Ordering::Relaxed) + 1;
            if n == 1 || n.is_power_of_two() {
                tracing::debug!("weather: day-0 previous-day wraparound prevented ({n}x)");
            }
        }
        let prev_idx = (s.day_idx + num_days - 1) % num_days;
        let pat_idx = *cyc.days.add(prev_idx as usize) as usize;
        let pat_count = usize::from(get::<u16>(t.g(g.day_patterns_count)));
        if pat_idx >= pat_count {
            return orig(state);
        }
        let pat_base = get::<usize>(t.g(g.day_patterns_ptr));
        pat_base + pat_idx * std::mem::size_of::<DayPattern>()
    }
}

/// Passes on where the call comes from: what is on top of the stack as a function begins is where
/// it returns to.
#[unsafe(naked)]
extern "win64" fn hook_eval_offset_hours(hours_ahead: f32, out: *mut WeatherEvalOut) {
    core::arch::naked_asm!("mov r8, [rsp]", "jmp {}", sym eval_offset_hours)
}

extern "win64" fn eval_offset_hours(hours_ahead: f32, out: *mut WeatherEvalOut, back_to: usize) {
    let t = at();
    let orig: extern "system" fn(f32, *mut WeatherEvalOut) =
        unsafe { std::mem::transmute(ORIG_EVAL_OFFSET_HOURS.load(Ordering::Acquire)) };
    // SAFETY: the title's own call, passed on.
    unsafe { weather_ahead(t, hours_ahead, out, back_to.wrapping_sub(t.base), orig) };
}

/// The weather `hours_ahead`. The natives that a script (the phone's Weather app) asks get what
/// will be on screen. Everyone else, above all the title's own handoff to its dynamic weather,
/// which looks for the schedule's place, gets the title's answer.
///
/// Fix 3c: Align forecast/check queries with `time_offset`.
///
/// # Safety
/// `out` is the caller's, `back_to` the offset in the title it goes on at.
unsafe fn weather_ahead(t: &At, hours_ahead: f32, out: *mut WeatherEvalOut, back_to: usize, orig: extern "system" fn(f32, *mut WeatherEvalOut)) {
    let asks = t.w.forecasts.iter().position(|&f| f == back_to);
    let ours = asks.and_then(|_| unsafe { climate::forecast::ahead(t, hours_ahead) });
    if let Some((prev, next, interp)) = ours {
        unsafe { out.write(WeatherEvalOut { prev_type: prev as u32, next_type: next as u32, interp }) };
    } else {
        let time_off_hours = unsafe { get_f32_atomic(t.g(t.w.globals.time_offset)) } * 24.0;
        orig(hours_ahead + time_off_hours, out);
    }
}

/// Fades from the weather shown now to what the schedule has `fade_sec` from
/// now, with the title's own overtime change, then leaves it to the schedule
/// (held until the schedule itself has reached that weather). Returns the type
/// faded to. `lock` takes the title's weather lock for the change itself: not
/// from inside its own overtime update.
///
/// # Safety
/// On the title's thread with the weather tables loaded and `clk` valid.
unsafe fn fade_to_schedule(t: &At, clk: &DateTime, fade_sec: f32, lock: bool) -> u32 {
    unsafe {
        let g = &t.w.globals;
        let mut ms_per_min = t.get_ms_per_game_min();
        if ms_per_min <= 0 {
            ms_per_min = 5000;
        }
        let base_game_sec = (fade_sec * 60_000.0) / (ms_per_min as f32);
        let mut cur_scale = get::<f32>(t.g(g.clock_time_scale));
        if cur_scale <= 0.0 {
            cur_scale = 1.0;
        }

        let day_off = get::<i32>(t.g(g.day_offset));
        let time_off = get_f32_atomic(t.g(g.time_offset));
        let time_off_sec = if time_off.is_finite() { (time_off * 86_400.0).round() as i32 } else { 0 };

        let mut probe = *clk;
        t.add_seconds(&mut probe, (cur_scale * base_game_sec) as i32);
        let future_scale = t.get_time_scale_for_tod(time_of_day_fraction(&probe));
        if future_scale > cur_scale {
            probe = *clk;
            t.add_seconds(&mut probe, (future_scale * base_game_sec) as i32);
        }

        // Include `time_offset` before probing dynamic weather.
        t.add_seconds(&mut probe, time_off_sec);
        let mut probe_copy = probe;
        let mut sd_state = SeasonDayState::default();
        let mut eval_out = WeatherEvalOut::default();
        t.eval_dynamic_at_date(&mut probe_copy, &mut sd_state, &mut eval_out);

        // What the menu's choices show it as, so the fade ends where it stays.
        let shown = climate::shown_as(t, eval_out.next_type);
        if lock {
            t.lock_mutex();
        }
        t.start_overtime_weather(shown, fade_sec, 0);
        if lock {
            t.unlock_mutex();
        }
        put::<u8>(t.g(g.release_pending), 0);
        put::<i32>(t.g(g.hold_until_epoch_sec), 0);

        if eval_out.interp < 1.0 {
            let shifted_frac = time_of_day_fraction(&probe_copy);
            let seg_end = t.find_segment_end_time(&sd_state, shifted_frac);
            let seg_start = t.find_segment_start_time(&sd_state, shifted_frac);
            let trans_frac = get::<f32>(t.g(g.transition_frac));
            let hold_frac = (seg_start + trans_frac * (seg_end - seg_start)).clamp(0.0, 0.9999);

            let (mut h, mut m, mut s) = (0u32, 0u32, 0u32);
            t.frac_day_to_hms(hold_frac, &mut h, &mut m, &mut s);

            // Compute `hold_until` in the same shifted clock domain as expiry checks.
            let mut shifted_now = *clk;
            t.add_days(&mut shifted_now, day_off);
            t.add_seconds(&mut shifted_now, time_off_sec);

            let mut hold_date = shifted_now;
            hold_date.hour = h.min(23) as i32;
            hold_date.minute = m.min(59) as i32;
            hold_date.second = s.min(59) as i32;
            hold_date.ms = 0;

            if t.diff_seconds(&shifted_now, &hold_date) < 0 {
                t.add_days(&mut hold_date, 1);
            }
            put::<i32>(t.g(g.hold_until_epoch_sec), t.epoch_seconds(&hold_date, 1970));
        }
        eval_out.next_type
    }
}

/// Fix 3a: Align Stage-2 overtime release probe and `hold_until_epoch_sec` to
/// the shifted `(clock + day_offset + time_offset)` domain.
extern "system" fn hook_update_overtime(allow_complete: u8) -> u8 {
    let t = at();
    let orig: extern "system" fn(u8) -> u8 =
        unsafe { std::mem::transmute(ORIG_UPDATE_OVERTIME.load(Ordering::Acquire)) };

    unsafe {
        let g = &t.w.globals;
        let over_before = get::<i32>(t.g(g.over_type_idx));
        if over_before == -1 {
            return 0;
        }

        // Guard against 0/0 NaN if duration <= 0 or NaN.
        let mut dur_ms = get::<f32>(t.g(g.over_dur_ms));
        if !(dur_ms > 0.0) {
            dur_ms = 1.0;
            put::<f32>(t.g(g.over_dur_ms), dur_ms);
            put::<f32>(t.g(g.over_rem_ms), 0.0);
        }

        let pers_before = get::<u8>(t.g(g.persist_after_over));
        let rel_pending_before = get::<u8>(t.g(g.release_pending));

        if allow_complete == 0 || rel_pending_before != 1 {
            let done = orig(allow_complete);
            // Fix 2b (overtime completion path): if Stage 1 finished with
            // persist_after_over == 0 and HandoffToDynamic(over_before, 0)
            // left force_type_idx set, release smoothly now that over_type_idx is -1.
            if done != 0
                && allow_complete != 0
                && rel_pending_before == 0
                && pers_before == 0
                && get::<i32>(t.g(g.force_type_idx)) >= 0
                && get::<i32>(t.g(g.over_type_idx)) == -1
            {
                let handoff: extern "system" fn(i32, u8) =
                    std::mem::transmute(ORIG_HANDOFF_TO_DYNAMIC.load(Ordering::Acquire));
                handoff(over_before, 1);
                if get::<i32>(t.g(g.force_type_idx)) >= 0 && get::<i32>(t.g(g.over_type_idx)) == -1 {
                    t.clear_forced_weather();
                }
                tracing::debug!("weather: released unmapped overtime handoff for type #{over_before}");
            }
            return done;
        }

        let dt = get::<f32>(t.g(g.frame_dt));
        let next_rem = get::<f32>(t.g(g.over_rem_ms)) - 1000.0 * dt;
        // Match the title's exact completion threshold (`1.0 - min(1.0, next_rem / dur_ms) >= 1.0`).
        if (1.0f32 - (next_rem / dur_ms).min(1.0f32)) < 1.0f32 {
            return orig(allow_complete);
        }

        // Let the title finish Stage 1 cleanly without running its mismatched Stage-2 block.
        let rel_dur = get::<f32>(t.g(g.release_dur));
        put::<u8>(t.g(g.release_pending), 0);
        let done = orig(allow_complete);
        if done == 0 {
            put::<u8>(t.g(g.release_pending), 1);
            return 0;
        }

        let cur_clock = get::<DateTime>(t.g(g.clock));
        if !clock_is_valid(&cur_clock) {
            return 1;
        }

        let next_type = fade_to_schedule(t, &cur_clock, rel_dur, false);

        tracing::debug!(
            "weather: synced Stage-2 release -> type #{} (rel={rel_dur:.0}s, hold={})",
            next_type,
            get::<i32>(t.g(g.hold_until_epoch_sec))
        );
    }
    1
}

extern "system" fn hook_weather_clock_save(save_buf: usize) -> i64 {
    let orig: extern "system" fn(usize) -> i64 =
        unsafe { std::mem::transmute(ORIG_WEATHER_CLOCK_SAVE.load(Ordering::Acquire)) };
    // The save gets the title's own weather time offset, not the longer rain's.
    let mine = unsafe { climate::before_save(at()) };
    let ret = orig(save_buf);
    unsafe { climate::after_save(at(), mine) };
    if let Ok(mut wd) = watchdog().lock() {
        wd.last_save_at = Some(Instant::now());
    }
    ret
}

extern "system" fn hook_weather_clock_load(save_buf: usize) -> u64 {
    let orig: extern "system" fn(usize) -> u64 =
        unsafe { std::mem::transmute(ORIG_WEATHER_CLOCK_LOAD.load(Ordering::Acquire)) };
    let ret = orig(save_buf);
    climate::on_load();
    STORY_RECHECK.store(true, Ordering::Release);
    DRAW_BY_LOAD.store(true, Ordering::Release);
    CLOCK_BY_LOAD.store(true, Ordering::Release);
    GROUND_BY_LOAD.store(true, Ordering::Release);
    crate::sky::on_load();
    PENDING_SEASON_SYNC.store(true, Ordering::Release);
    if let Ok(mut wd) = watchdog().lock() {
        wd.lock_accum_sec = 0.0;
        wd.mission_ended_at = None;
        wd.gate.on_load();
        wd.last_override_sync_at = None;
    }
    ret
}

unsafe fn release_weather_lock_on_game_thread(t: &At, reason: &str) {
    unsafe {
        t.lock_mutex();
        let g = &t.w.globals;
        let old_force = get::<i32>(t.g(g.force_type_idx));
        let old_freeze = get::<u8>(t.g(g.freeze_weather));

        put::<u8>(t.g(g.freeze_weather), 0);
        put::<i32>(t.g(g.override_type_idx), -1);
        put::<u8>(t.g(g.release_pending), 0);
        if get::<i32>(t.g(g.over_type_idx)) != -1 && get::<u8>(t.g(g.persist_after_over)) == 1 {
            put::<u8>(t.g(g.persist_after_over), 0);
        }
        if get::<i32>(t.g(g.force_type_idx)) >= 0 {
            hook_clear_weather_persist();
            if get::<i32>(t.g(g.force_type_idx)) >= 0 && get::<i32>(t.g(g.over_type_idx)) == -1 {
                t.clear_forced_weather();
            }
        }
        t.unlock_mutex();
        tracing::info!("weather: released orphaned lock (force=#{old_force}, frozen={old_freeze}) — {reason}");
    }
}

unsafe fn sync_season_on_game_thread(t: &At, target_rank: i32, why: &str) {
    if !(0..MAX_SUBSEASONS as i32).contains(&target_rank) {
        return;
    }
    let dst_ci = (target_rank as usize) / 2;
    let dst_si = (target_rank as usize) % 2;
    unsafe {
        let g = &t.w.globals;
        let set_count = usize::from(get::<u16>(t.g(g.weather_set_count)));
        let sets = get::<*const SetEntry>(t.g(g.weather_sets_ptr));
        if sets.is_null() || dst_ci >= set_count {
            return;
        }
        let set = *sets.add(dst_ci);
        if set.cycles.is_null() || dst_si >= usize::from(set.count) {
            return;
        }
        let cyc = *set.cycles.add(dst_si);
        let cur_ci = get::<u32>(t.g(g.active_cycle_idx));
        let cur_si = get::<u32>(t.g(g.active_season_idx));

        // The new season's weather shows on the next frame, at once: a season
        // changes only where that is not seen (the night, a sleep, a load) or
        // where it was asked for, and its light jumps anyway (the date moves the sun).
        t.lock_mutex();
        t.set_weather_cycle_season(set.hash, cyc.hash);
        t.unlock_mutex();
        tracing::info!(
            "weather: synced season ({cur_ci}, {cur_si}) -> ({dst_ci}, {dst_si}) (DOY {}) ({why})",
            cyc.day_of_year
        );
    }
}

/// Fix 3b (stale hold timer), Fix 6 (monotonic season sync), and Fix 7
/// (free-roam orphaned-lock watchdog).
/// How far the blend may move in one tick and still count as a fade (a short
/// day in F10 makes it run faster).
const JUMP_INTERP: f32 = 0.15;

/// Whether the weather went from `a` to `b` (prev, next, interp) without a fade:
/// a type out of nowhere, or the blend leaping.
fn is_jump(a: (i32, i32, f32), b: (i32, i32, f32)) -> bool {
    let (ap, an, ai) = a;
    let (bp, bn, bi) = b;
    let held = |p: i32, n: i32| n < 0 || n == p;
    if (ap, an) == (bp, bn) {
        // A held weather has no blend to move.
        return !held(ap, an) && (bi - ai).abs() > JUMP_INTERP;
    }
    // The fade got where it was going (held there, or the next one starts).
    if bp == an && ai >= 1.0 - JUMP_INTERP && (held(bp, bn) || bi <= JUMP_INTERP) {
        return false;
    }
    // Back where it came from, there or on to something else.
    if ap == bp && ai <= JUMP_INTERP && (held(bp, bn) || bi <= JUMP_INTERP) {
        return false;
    }
    // The same weather held, written either way.
    if held(ap, an) && held(bp, bn) && ap == bp {
        return false;
    }
    // A new fade starting from the weather that was held.
    !(held(ap, an) && bp == ap && bi <= JUMP_INTERP)
}

/// Logs a weather change with no fade (stage 0: the title's own, 1: as shown,
/// with the F10 choices), and what was going on: the in-game time, season, the
/// longer rain's time offset and any script hold.
///
/// # Safety
/// On the title's thread, right after its dynamic weather update, with the tables loaded.
unsafe fn log_weather_jumps(t: &At, stage: usize) {
    static LAST: Mutex<[Option<(i32, i32, f32)>; 2]> = Mutex::new([None, None]);
    let now = unsafe { if stage == 0 { crate::sky::blend_now(t.base) } else { on_screen(t) } };
    let Some(now) = now else { return };
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let was = last[stage].replace(now);
    let Some(was) = was else { return };
    if !is_jump(was, now) {
        return;
    }
    unsafe {
        let g = &t.w.globals;
        let clk = get::<DateTime>(t.g(g.clock));
        let rank = get::<u32>(t.g(g.active_cycle_idx)) * 2 + get::<u32>(t.g(g.active_season_idx));
        let show = |(p, n, i): (i32, i32, f32)| {
            format!("{} -> {} {:.0}%", crate::sky::type_label(t.base, p), crate::sky::type_label(t.base, n), i * 100.0)
        };
        tracing::info!(
            "weather jump ({}): {} => {} at {:02}:{:02}, season rank {rank}, day offset {}, time offset {:.4}, over #{}, force #{}, mission {}, scripts {}",
            if stage == 0 { "game" } else { "shown" },
            show(was),
            show(now),
            clk.hour,
            clk.minute,
            get::<i32>(t.g(g.day_offset)),
            get_f32_atomic(t.g(g.time_offset)),
            get::<i32>(t.g(g.over_type_idx)),
            get::<i32>(t.g(g.force_type_idx)),
            get::<u8>(t.g(g.on_mission_flag)),
            get_active_preset_count(t),
        );
    }
}

/// The weather shown on the last tick, and on the one before it: what goes on from it is not seen to begin.
static SHOWN: Mutex<Option<(i32, i32, f32)>> = Mutex::new(None);
static SHOWN_BEFORE: Mutex<Option<(i32, i32, f32)>> = Mutex::new(None);

/// What is on screen, as two weathers and how far it is from the one to the other. The title's overtime weather comes in
/// over its two current ones: after a sleep with a weather held, after a mission, or where a script wants it. It is from
/// the nearer of the two to that one then.
///
/// # Safety
/// On the title's thread, after its weather update.
unsafe fn on_screen(t: &At) -> Option<(i32, i32, f32)> {
    unsafe {
        let now = crate::sky::blend_now(t.base)?;
        let g = &t.w.globals;
        let (over, lasts, left) = (get::<i32>(t.g(g.over_type_idx)), get::<f32>(t.g(g.over_dur_ms)), get::<f32>(t.g(g.over_rem_ms)));
        let laid = if lasts > 0.0 && left.is_finite() { 1.0 - (left / lasts).clamp(0.0, 1.0) } else { 1.0 };
        Some(if over < 0 { now } else { (climate::nearer(now), over, laid) })
    }
}

/// Keeps [`SHOWN`].
///
/// # Safety
/// As [`on_screen`].
unsafe fn note_shown(t: &At) {
    if let Some(now) = unsafe { on_screen(t) } {
        let mut last = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
        *SHOWN_BEFORE.lock().unwrap_or_else(|e| e.into_inner()) = last.replace(now);
    }
}
/// Held on screen from a sleep's clock jump until he wakes (the sleep delay).
static SLEEP_HOLD: Mutex<Option<(i32, i32, f32)>> = Mutex::new(None);

/// A save was loaded, or another season or day was chosen in the menu, whose weather comes at once: the ground in the
/// picture is looked at anew. (At the start one has been loaded.)
static GROUND_BY_LOAD: AtomicBool = AtomicBool::new(true);
static GROUND_BY_CHOICE: AtomicBool = AtomicBool::new(false);
/// So long after its first update: the season and the weather on are the save's by then.
const GROUND_LOAD: Duration = Duration::from_secs(2);

/// What goes by on the game's clock, for the ground in the picture.
#[derive(Default)]
struct GroundClock {
    /// At the last update: what it was, and how much rain was on.
    at: Option<i64>,
    rain: Option<f32>,
    /// For how long it has stood (the frames' seconds).
    stood: f32,
    /// What it left out while he slept, and for how long it had not rained when he woke: that counts at the next update, when
    /// the new day's weather and season are on.
    slept: f32,
    woke: Option<i64>,
}

impl GroundClock {
    const NEW: Self = Self { at: None, rain: None, stood: 0.0, slept: 0.0, woke: None };
    /// The clock's seconds that go by in one of the frames' by day, about, and after how many of those it stands.
    const USUAL: f32 = 12.0;
    const STANDS: f32 = 5.0;
    /// More of its seconds than that at once were left out: he slept, or somebody set it. No more than two days count.
    const LEFT_OUT: i64 = 300;
    const MOST: i64 = 48 * 3600;

    /// It is `now`, `sec` of the frames' seconds later. How many of its own that is, and whether it left them out.
    fn goes_on(&mut self, now: i64, sec: f32, mission: bool) -> (f32, bool) {
        let on = self.at.replace(now).map_or(0, |was| now - was);
        self.stood = if on == 0 { self.stood + sec } else { 0.0 };
        match on {
            // As if it went on: it would rain on a dry road for good, where a mission or somebody stops it.
            0 if self.stood > Self::STANDS => (sec * Self::USUAL, false),
            _ if on.abs() <= Self::LEFT_OUT => (on.max(0) as f32, false),
            // A mission sets it as it likes, and the ground could be seen to change.
            _ if mission => (0.0, false),
            // Set back, it is that time of the next day.
            ..0 => (on.rem_euclid(24 * 3600) as f32, true),
            _ => (on.min(Self::MOST) as f32, true),
        }
    }

    /// The weather came at once in a mission: a new scene. Else it always goes over.
    fn new_scene(&mut self, rain: f32, mission: bool) -> bool {
        self.rain.replace(rain).is_some_and(|was| mission && (was - rain).abs() > 0.5)
    }
}

/// Tells who has the ground in the picture ([`crate::snow::native::ground`]) of the time that went by and of the rain.
/// `sleeps`: the clock has jumped over the night, but the evening's weather is still on. `woke`: that ends on this update.
///
/// # Safety
/// On the title's thread, after its weather update, with the tables loaded and `clk` valid.
unsafe fn ground_goes_on(t: &At, clk: &DateTime, sleeps: bool, woke: bool, mission: bool) {
    /// When it is looked at anew.
    static LOOK: Mutex<Option<Instant>> = Mutex::new(None);
    static CLOCK: Mutex<GroundClock> = Mutex::new(GroundClock::NEW);
    let mut look = LOOK.lock().unwrap_or_else(|e| e.into_inner());
    let mut clock = CLOCK.lock().unwrap_or_else(|e| e.into_inner());
    let due = look.take_if(|at| Instant::now() >= *at).is_some() && !mission;
    if GROUND_BY_LOAD.swap(false, Ordering::AcqRel) {
        *look = Some(Instant::now() + GROUND_LOAD);
        *clock = GroundClock::NEW;
    } else if GROUND_BY_CHOICE.swap(false, Ordering::AcqRel) {
        // Its weather is on now.
        *look = Some(Instant::now());
    }
    unsafe {
        let now = climate::game_sec(t, clk);
        let on_screen = on_screen(t).unwrap_or((-1, -1, 0.0));
        let rain = crate::sky::wet_of(t.base, on_screen).unwrap_or(0.0);
        // The game's own time, which stands in its menu as the ground does.
        let sec = Some(get::<f32>(t.g(t.w.globals.frame_dt))).filter(|s| s.is_finite()).unwrap_or(0.0).clamp(0.0, 0.25);
        let (on, left_out) = clock.goes_on(now, sec, mission);
        // Where rain falls as ever in a slowed game, it also gets wet as soon as ever. A clock that the menu lets run is not slowed.
        let on = if left_out || crate::clock::set_lately() { on } else { on * crate::slow::falls().times };
        let mut passed = crate::snow::native::Passed { sec, rain, anew: due || clock.new_scene(rain, mission), mission, ..Default::default() };
        let [wet_by, dry_by] = crate::settings::roads_by_weather();
        if wet_by {
            passed.hard = crate::sky::how_hard(t.base, on_screen);
        }
        if dry_by {
            passed.dries = climate::how_dry(t, clk, on_screen);
        }
        let dry_for = climate::dry_for(now);
        if sleeps || woke {
            clock.slept += on;
            // Of the night only the season knows that goes now.
            clock.woke = dry_for.filter(|_| woke);
        } else {
            let slept = std::mem::take(&mut clock.slept);
            passed.clock = on + slept;
            passed.left_out = left_out || slept > 0.0;
            passed.dry_for = dry_for.into_iter().chain(clock.woke.take()).min().map(|s| s as f32);
        }
        crate::snow::native::ground(passed);
    }
}

extern "system" fn hook_update_dynamic() {
    let t = at();

    // Fix 3b: Clear expired or mismatched hold timer before dynamic evaluation.
    unsafe {
        let g = &t.w.globals;
        let hold = get::<i32>(t.g(g.hold_until_epoch_sec));
        if hold > 0 {
            let clk = get::<DateTime>(t.g(g.clock));
            if clock_is_valid(&clk) {
                let mut shifted = clk;
                let day_off = get::<i32>(t.g(g.day_offset));
                let time_off = get_f32_atomic(t.g(g.time_offset));
                add_shifted_offset(t, &mut shifted, day_off, time_off);
                let now_sec = i64::from(t.epoch_seconds(&shifted, 1970));
                let hold64 = i64::from(hold);
                if hold64 < now_sec || hold64 > now_sec + 86_400 {
                    put::<i32>(t.g(g.hold_until_epoch_sec), 0);
                    tracing::debug!("weather: cleared stale/mismatched hold timer ({:+}h)", (hold64 - now_sec) / 3600);
                }
            }
        }
    }

    let orig: extern "system" fn() =
        unsafe { std::mem::transmute(ORIG_UPDATE_DYNAMIC.load(Ordering::Acquire)) };
    orig();
    let ready = unsafe { weather_tables_ready(t) };
    // Jumps in the title's own weather, before the menu's choices go on it.
    if ready {
        unsafe { log_weather_jumps(t, 0) };
    }
    // The F10 weather type choices go on the weathers the title just picked,
    // before the rain fix and the F10 line read them.
    if ready {
        unsafe { climate::remap_types(t) };
        // What was on screen the tick before: held over a sleep until he wakes.
        unsafe { note_shown(t) };
        // And in what is shown, with them.
        unsafe { log_weather_jumps(t, 1) };
    }
    // The rain fix goes by what is on screen: once a sleep's hold is on it, too.
    // SAFETY: on the title's thread, right after its dynamic weather update.
    let rain = || unsafe {
        let clk = get::<DateTime>(t.g(t.w.globals.clock));
        crate::rain::tick(clock_is_valid(&clk).then(|| climate::game_sec(t, &clk)), climate::falls_as_snow(t, &clk));
    };
    // The status line is
    // refreshed after `climate::tick` so preview/hurricane changes show immediately.

    unsafe {
        if !weather_tables_ready(t) {
            return rain();
        }
        let g = &t.w.globals;
        let clk = get::<DateTime>(t.g(g.clock));
        if !clock_is_valid(&clk) {
            return rain();
        }

        // Prime the runtime `DayPattern` map once tables are populated.
        let _ = ensure_season_map(t);

        let now = Instant::now();
        let on_mission = get::<u8>(t.g(g.on_mission_flag));
        let active_presets = get_active_preset_count(t);
        let clock_paused = get::<u8>(t.g(g.clock_paused_flag));
        let force_type = get::<i32>(t.g(g.force_type_idx));
        let over_type = get::<i32>(t.g(g.over_type_idx));
        let pers_after = get::<u8>(t.g(g.persist_after_over));
        let rel_pending = get::<u8>(t.g(g.release_pending));
        let frozen = get::<u8>(t.g(g.freeze_weather));
        let script_prev = get::<i32>(t.g(g.script_trans_prev));
        let script_next = get::<i32>(t.g(g.script_trans_next));
        let cur_ci = get::<u32>(t.g(g.active_cycle_idx));
        let cur_si = get::<u32>(t.g(g.active_season_idx));
        let cur_rank = (cur_ci * 2 + cur_si) as i32;
        let story_rank = query_story_min_rank(t);
        let story_min_rank = story_rank;
        let mode = season_mode();
        // Polled every tick, so F10 changes are never missed.
        let (draw, mask) = menu_choice_changed();
        let starts = if matches!(mode, SeasonMode::Story) {
            [-1i32; MAX_SUBSEASONS]
        } else {
            log_season_table_once(t, cur_ci, cur_si, story_rank);
            season_starts(t)
        };
        // In-game day counted from 06:00 without ever passing a 1969 date to `days_since_year`.
        // A sleep through the night: the clock jumped on this tick. The season then
        // changes the sleep delay later, behind the sleep screen.
        let (slept, sleep_due, waking, loading) = {
            static LAST: Mutex<Option<i64>> = Mutex::new(None);
            static DUE: Mutex<Option<Instant>> = Mutex::new(None);
            static LOADED: Mutex<Option<Instant>> = Mutex::new(None);
            let now_sec = i64::from(t.days_since_year(&clk, 1970)) * 86_400
                + i64::from(clk.hour * 3600 + clk.minute * 60 + clk.second);
            let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
            let mut loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
            if CLOCK_BY_LOAD.swap(false, Ordering::AcqRel) {
                *loaded = Some(now);
            }
            let loading = loaded.is_some_and(|at| now.saturating_duration_since(at) < LOAD_TAKES);
            let slept = !loading && !crate::clock::set_lately() && last.is_some_and(|l| slept_through_night(l, now_sec));
            if slept || loading {
                crate::snow::native::stands_anew(slept);
            }
            if slept {
                tracing::info!(
                    "weather: slept through the night: the clock jumped {:+} min to {:02}:{:02}",
                    (now_sec - last.unwrap_or(now_sec)) / 60,
                    clk.hour,
                    clk.minute
                );
            }
            *last = Some(now_sec);
            let mut due = DUE.lock().unwrap_or_else(|e| e.into_inner());
            let mut hold = SLEEP_HOLD.lock().unwrap_or_else(|e| e.into_inner());
            if loading {
                (*due, *hold) = (None, None);
            }
            if slept {
                let ms = crate::settings::sleep_delay_ms();
                *due = Some(Instant::now() + Duration::from_millis(u64::from(ms)));
                // The title has just put the new day's weather on: the old one stays
                // on screen until he wakes.
                *hold = (ms > 0).then(|| *SHOWN_BEFORE.lock().unwrap_or_else(|e| e.into_inner())).flatten();
            }
            let sleep_due = due.is_some_and(|at| Instant::now() >= at);
            if sleep_due {
                *due = None;
                if hold.take().is_some() {
                    tracing::info!("weather: woke up: the new weather and season show now");
                }
            }
            if let Some((p, n, i)) = *hold
                && p >= 0
            {
                crate::sky::set_blend(t.base, p as usize, if n < 0 { p } else { n } as usize, i);
            }
            (slept, sleep_due, due.is_some(), loading)
        };
        rain();
        let weather_day = if matches!(mode, SeasonMode::Random { .. } | SeasonMode::Year { .. }) {
            let base_day = t.days_since_year(&clk, 1970);
            if clk.hour < SEASON_CHANGE_HOUR { base_day - 1 } else { base_day }
        } else {
            0
        };
        // After an override, the story mode (chosen in F10) goes back to the story's
        // season once, in either direction, then leaves the seasons to the story.
        if !matches!(mode, SeasonMode::Story) {
            RETURN_TO_STORY.store(true, Ordering::Release);
        } else if story_rank >= 0 && STORY_RECHECK.swap(false, Ordering::AcqRel) && vanilla_chosen() {
            // A save made with another mode keeps its season in the save: vanilla
            // chosen on purpose takes the story's back.
            RETURN_TO_STORY.store(true, Ordering::Release);
        }
        let wanted_rank: Option<i32> = match mode {
            // Only once the story's rank is known (not while loading).
            SeasonMode::Story if story_rank >= 0 && RETURN_TO_STORY.load(Ordering::Acquire) => {
                let back = story_rank.max(0);
                if cur_rank == back {
                    RETURN_TO_STORY.store(false, Ordering::Release);
                    None
                } else {
                    Some(back)
                }
            }
            SeasonMode::Story => None,
            SeasonMode::Fixed(r) => Some(r),
            SeasonMode::Random { days, bag } => season_plan().lock().ok().map(|mut plan| {
                // A new season mode or a shuffle in F10: a new season at once.
                plan.allowed = crate::settings::seasons_allowed();
                plan.shares = crate::settings::season_shares();
                let now_off = |r: i32| (0..8).contains(&r) && plan.allowed & (1 << r) == 0;
                if draw || (mask && (now_off(cur_rank) || now_off(plan.current))) {
                    plan.redraw();
                    tracing::info!("weather: season override: mode change, shuffle or season switched off, drawing a new season");
                } else if mask {
                    // A season switched on or off elsewhere: the bag is drawn anew.
                    plan.bag.clear();
                }
                if DRAW_BY_LOAD.swap(false, Ordering::AcqRel) && crate::settings::season_by_load() {
                    plan.forget();
                }
                plan.loading = loading;
                let chooser = chooser(bag);
                let (mut r, changed) = plan.wanted(weather_day, days, cur_rank, Instant::now(), chooser, slept);
                // The first of this session: rather the one the last session had.
                let kept = if !changed {
                    None
                } else if crate::settings::keep_season() {
                    plan.kept_instead(bag, weather_day, days)
                } else {
                    // Not at a later draw either, once it is switched on.
                    plan.kept = None;
                    None
                };
                if let Some(kept) = kept {
                    r = kept.rank;
                    tracing::info!(
                        "weather: season override: rank {r} of the last session goes on, since in-game day {} (now {weather_day})",
                        kept.day
                    );
                } else if changed {
                    keep_season(KeptSeason { rank: r, day: weather_day, bag });
                }
                SEASON_SINCE.store(plan.last_day, Ordering::Relaxed);
                // Nothing drawn yet: hold the current season (and keep the story sync off).
                let r = if r < 0 { cur_rank } else { r };
                if changed && kept.is_none() {
                    let own = usize::try_from(r).ok().and_then(|i| plan.shares.get(i).copied().flatten());
                    let how = match chooser {
                        _ if own.is_some() => format!("its own chance {}%", own.unwrap_or(0)),
                        Chooser::Bag(_) => "from the bag".to_owned(),
                        Chooser::Florida(c) | Chooser::Jump(c) => format!("rain chance {:.0}%", c * 100.0),
                    };
                    tracing::info!(
                        "weather: season override: {bag:?} season: rank {r} for {days} day(s) from in-game day {weather_day}; {how}"
                    );
                }
                r
            }),
            SeasonMode::Year { year_days } => {
                let start_doy = if starts[0] >= 0 { starts[0] } else { FALLBACK_YEAR_START_DOY };
                florida_settle().lock().ok().map(|mut fs| {
                    match fs.settled(weather_day, Instant::now(), slept || loading) {
                        Some(day) => {
                            let doy = florida_doy(day, year_days, start_doy);
                            let r = rank_for_doy(&starts, doy);
                            if fs.last_logged != Some((day, r)) {
                                fs.last_logged = Some((day, r));
                                tracing::info!(
                                    "weather: season override: calendar year: in-game day {day} = day {} of {year_days} = DOY {doy} -> rank {r}",
                                    day.rem_euclid(year_days) + 1
                                );
                            }
                            r
                        }
                        None => cur_rank,
                    }
                })
            }
        };
        // A rank this build's table does not have can never be switched to: hold the
        // current season instead of retrying it forever. Skipped while the table is
        // not loaded yet (every start -1).
        let table_loaded = starts.iter().any(|&s| s >= 0);
        let wanted_rank = wanted_rank.map(|want| {
            let known = usize::try_from(want).is_ok_and(|w| w < MAX_SUBSEASONS && starts[w] >= 0);
            if known || !table_loaded {
                return want;
            }
            if !MISSING_RANK_WARNED.swap(true, Ordering::AcqRel) {
                tracing::warn!(
                    "weather: season override: rank {want} is not in this build's season table; holding rank {cur_rank}"
                );
            }
            cur_rank
        });

        crate::settings::set_next_season(wanted_rank.filter(|&want| want != cur_rank));

        let release_in_flight = rel_pending != 0 || (over_type != -1 && pers_after == 0);
        let script_trans_active = script_prev != -1 && script_next != -1;

        let mut release_reason: Option<&'static str> = None;
        let mut sync_target: Option<(i32, &'static str)> = None;

        if let Ok(mut wd) = watchdog().lock() {
            let elapsed_sec = wd
                .last_tick_at
                .map(|prev| now.saturating_duration_since(prev).as_secs_f32().min(0.25))
                .unwrap_or(0.0);
            wd.last_tick_at = Some(now);

            let sec_key = clk.hour * 3600 + clk.minute * 60 + clk.second;
            if sec_key != wd.last_clock_sec_key {
                wd.last_clock_sec_key = sec_key;
                wd.last_clock_adv_at = Some(now);
            }
            let clock_running = clock_paused == 0
                && wd
                    .last_clock_adv_at
                    .is_some_and(|t0| now.saturating_duration_since(t0) < CLOCK_RUNNING_WINDOW);

            if (wd.prev_on_mission != 0 && on_mission == 0)
                || (wd.prev_active_presets > 0 && active_presets == 0)
            {
                wd.mission_ended_at = Some(now);
                wd.lock_accum_sec = 0.0;
            }
            wd.prev_on_mission = on_mission;
            wd.prev_active_presets = active_presets;

            if story_min_rank != wd.last_story_rank {
                if wd.last_story_rank >= 0 && story_min_rank > wd.last_story_rank {
                    PENDING_SEASON_SYNC.store(true, Ordering::Release);
                }
                wd.last_story_rank = story_min_rank;
            }

            // Free roam with nothing holding the weather. An atmosphere preset does not
            // count: the title keeps one on all night, so the night and
            // sleep gates never opened.
            let season_quiet = on_mission == 0 && force_type < 0 && frozen == 0 && over_type == -1 && !script_trans_active;

            if let Some(want) = wanted_rank {
                // Season override (fixed or random): hold `want` exactly, in either
                // direction, switching only in quiet free roam.
                PENDING_SEASON_SYNC.store(false, Ordering::Release);
                let why = wd.gate.step(GateTick {
                    now,
                    want,
                    cur: cur_rank,
                    quiet: season_quiet,
                    chosen: draw || mask,
                    minute: clk.hour * 60 + clk.minute,
                    slept: sleep_due,
                    waking,
                });
                // Why a season that is due waits for free roam: logged when that changes.
                {
                    static HELD_BY: Mutex<Option<(u8, u32, i32, u8, i32, bool)>> = Mutex::new(None);
                    let by = (want != cur_rank && !season_quiet)
                        .then_some((on_mission, active_presets, force_type, frozen, over_type, script_trans_active));
                    let mut last = HELD_BY.lock().unwrap_or_else(|e| e.into_inner());
                    if *last != by {
                        *last = by;
                        if let Some((m, p, f, z, o, sc)) = by {
                            tracing::info!(
                                "weather: season rank {want} waits: the weather is held (mission {m}, scripts {p}, force #{f}, frozen {z}, overtime #{o}, script fade {sc})"
                            );
                        }
                    }
                }
                // At most one retry every 10 s if a switch fails (1 s while loading, when
                // the title may still set its own), while explicit F10 changes apply at once.
                let retry = Duration::from_secs(if wd.gate.loaded { 1 } else { 10 });
                if let Some(why) = why
                    && (draw
                        || why == GATE_SLEPT
                        || wd
                            .last_override_sync_at
                            .is_none_or(|t0| now.saturating_duration_since(t0) >= retry))
                {
                    wd.last_override_sync_at = Some(now);
                    sync_target = Some((want, why));
                }
            } else if PENDING_SEASON_SYNC.load(Ordering::Acquire) {
                // Fix 6: Monotonic season reconciliation (never demotes subseasons).
                if story_min_rank <= cur_rank {
                    PENDING_SEASON_SYNC.store(false, Ordering::Release);
                } else if on_mission == 0
                    && active_presets == 0
                    && force_type < 0
                    && frozen == 0
                    && over_type == -1
                    && !script_trans_active
                {
                    PENDING_SEASON_SYNC.store(false, Ordering::Release);
                    sync_target = Some((story_min_rank, "the story moved on"));
                }
            }

            // Fix 7: Free-roam orphaned-lock / freeze watchdog.
            // The preview (F10 option) is held on purpose; it lets itself go. What a trainer froze under it waits till then.
            let has_lock = (force_type >= 0 || frozen != 0) && !climate::holds(force_type);
            let in_freeroam =
                on_mission == 0 && active_presets == 0 && !release_in_flight && !script_trans_active;
            if has_lock && in_freeroam {
                if force_type != wd.tracked_lock_type || frozen != wd.tracked_frozen {
                    wd.tracked_lock_type = force_type;
                    wd.tracked_frozen = frozen;
                    wd.lock_accum_sec = 0.0;
                }
                let recent_mission = wd
                    .mission_ended_at
                    .is_some_and(|t0| now.saturating_duration_since(t0) < RECENT_WINDOW);
                let recent_save = wd
                    .last_save_at
                    .is_some_and(|t0| now.saturating_duration_since(t0) < RECENT_WINDOW);
                let (target_sec, why) = if recent_mission {
                    (POST_MISSION_GRACE_SEC, "post-mission grace elapsed")
                } else if recent_save {
                    (POST_SAVE_GRACE_SEC, "post-save grace elapsed")
                } else {
                    (FREEROAM_TIMEOUT_SEC, "free-roam timeout elapsed")
                };
                if clock_running {
                    wd.lock_accum_sec += elapsed_sec;
                    if wd.lock_accum_sec >= target_sec {
                        wd.lock_accum_sec = 0.0;
                        wd.tracked_lock_type = -2;
                        wd.tracked_frozen = 0;
                        wd.mission_ended_at = None;
                        release_reason = Some(why);
                    }
                }
            } else {
                wd.lock_accum_sec = 0.0;
                wd.tracked_lock_type = -2;
                wd.tracked_frozen = 0;
            }
        }

        // Hourly debug diagnostic (season override only, diagnostics builds): which day
        // of which season the title's own schedule picks now, next to every lock that
        // can hold the weather on top of it. Skipped entirely unless debug is enabled.
        if !matches!(mode, SeasonMode::Story) && tracing::enabled!(tracing::Level::DEBUG) {
            let hour_key = t.days_since_year(&clk, 1970) * 24 + clk.hour;
            let again = DIAG_AFTER_SWITCH.swap(false, Ordering::AcqRel);
            if again || LAST_DIAG_HOUR.swap(hour_key, Ordering::AcqRel) != hour_key {
                let mut probe = clk;
                add_shifted_offset(t, &mut probe, get::<i32>(t.g(g.day_offset)), get_f32_atomic(t.g(g.time_offset)));
                let mut sd = SeasonDayState::default();
                let mut out = WeatherEvalOut::default();
                t.eval_dynamic_at_date(&mut probe, &mut sd, &mut out);
                let set_count = usize::from(get::<u16>(t.g(g.weather_set_count)));
                let sets = get::<*const SetEntry>(t.g(g.weather_sets_ptr));
                let mut days_in_season = 0u16;
                if !sets.is_null() && (sd.cycle_idx as usize) < set_count {
                    let set = *sets.add(sd.cycle_idx as usize);
                    if !set.cycles.is_null() && sd.season_idx < u32::from(set.count) {
                        days_in_season = (*set.cycles.add(sd.season_idx as usize)).count;
                    }
                }
                tracing::debug!(
                    "weather: season override: {:04}-{:02}-{:02} {:02}:{:02}: rank {} day {} of {days_in_season}; schedule #{} -> #{} ({:.0}%); force {} freeze {} over {} (persist {}, release {}) override {} script {}->{} presets {} mission {} hold {}",
                    clk.year,
                    clk.month + 1,
                    clk.day,
                    clk.hour,
                    clk.minute,
                    sd.cycle_idx * 2 + sd.season_idx,
                    sd.day_idx + 1,
                    out.prev_type,
                    out.next_type,
                    out.interp * 100.0,
                    force_type,
                    frozen,
                    over_type,
                    pers_after,
                    rel_pending,
                    get::<i32>(t.g(g.override_type_idx)),
                    script_prev,
                    script_next,
                    active_presets,
                    on_mission,
                    get::<i32>(t.g(g.hold_until_epoch_sec))
                );
            }
        }

        // An atmosphere preset does not count: the title keeps one on all
        // night, which kept the longer rain and the F10 weather off then.
        let quiet = on_mission == 0 && force_type < 0 && frozen == 0 && over_type == -1 && !script_trans_active;
        ground_goes_on(t, &clk, waking, sleep_due, on_mission != 0);
        climate::tick(
            t,
            &climate::Now {
                clk,
                quiet,
                mission: on_mission != 0,
                mission_weather: climate::mission_weather(t),
            },
        );
        crate::sky::refresh_status();

        if let Some((target_rank, why)) = sync_target {
            // A shuffle or another season chosen in F10: another day's weather too.
            if why == GATE_CHOSEN {
                let seed = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_nanos() as u64);
                let days = climate::shift_day(seed);
                tracing::info!("weather: shuffle: the weather schedule moves {days} day(s) on");
                GROUND_BY_CHOICE.store(true, Ordering::Release);
            }
            sync_season_on_game_thread(t, target_rank, why);
            climate::season_switched(why);
            DIAG_AFTER_SWITCH.store(true, Ordering::Release);
        }
        if let Some(why) = release_reason {
            release_weather_lock_on_game_thread(t, why);
        }
    }
}

// ---------------------------------------------------------------------------
// Installation
// ---------------------------------------------------------------------------

/// What falls in weather type `ty` where that is snow now ("heavy snow").
///
/// # Safety
/// On the title's thread, after its weather update.
pub(crate) unsafe fn snow_name(ty: i32) -> Option<&'static str> {
    let t = AT.get()?;
    unsafe { climate::snow_name(t, &get::<DateTime>(t.g(t.w.globals.clock)), ty) }
}

/// Why the mod is not running, for the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Problem {
    /// Another mod has changed these functions already.
    Taken,
    /// Not the build the table is for.
    OtherBuild,
    Failed,
}

/// The file whose code has changed the functions, where [`Problem::Taken`] is the answer and that is known.
static TAKEN_BY: Mutex<Option<String>> = Mutex::new(None);

pub(crate) fn taken_by() -> Option<String> {
    TAKEN_BY.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// `jmp [rip+0]`, followed by the address.
const JUMP: [u8; 6] = [0xFF, 0x25, 0, 0, 0, 0];
const JUMP_LEN: usize = JUMP.len() + 8;
/// The weather update's place among the ten functions of [`install`].
const UPDATE: usize = 6;

/// A function that the launchers' own loader has hooked. It begins with a jump to a relay nearby, which jumps on
/// to the hook. Right behind the relay lie the function's first instructions and a jump back to the rest of it:
/// what the hook calls as the original. They stay there for good.
///
/// A launcher that runs the game as a finished program of its own has all of that built into it: the relay jumps by a
/// cell of the program's imports, and the first instructions lie elsewhere in the relay's section.
struct Hooked {
    hook: usize,
    first: usize,
}

impl Hooked {
    /// None: `at` is not hooked, or not in just that way.
    ///
    /// # Safety
    /// `at` is the function `f` in the mapped title.
    unsafe fn find(at: usize, f: &Function) -> Option<Self> {
        let bytes = |a: usize, n: usize| unsafe { core::slice::from_raw_parts(a as *const u8, n) };
        if bytes(at, 1) != [0xE9] {
            return None;
        }
        let relay = (at + 5).wrapping_add_signed(unsafe { get::<i32>(at + 1) } as isize);
        // The same instructions at `first`, but a displacement reaches from there what it reached from here.
        let is_first = |first: usize| {
            let mut entry = f.entry.to_vec();
            for field in f.rip_relative.iter().map(|&d| d..d + 4) {
                let here = i32::from_le_bytes(entry[field.clone()].try_into().unwrap_or_default());
                entry[field].copy_from_slice(&here.wrapping_add(at.wrapping_sub(first) as i32).to_le_bytes());
            }
            bytes(first, entry.len()) == entry
        };
        let (first, rest) = (relay.wrapping_add(JUMP_LEN), at + f.entry.len());
        let back = first.wrapping_add(f.entry.len());
        if crate::loader::readable(relay, 2 * JUMP_LEN + f.entry.len()) && bytes(relay, JUMP.len()) == JUMP {
            let same = is_first(first) && bytes(back, JUMP.len()) == JUMP;
            // SAFETY: read above.
            return unsafe { (same && get::<usize>(back + JUMP.len()) == rest).then(|| Self { hook: get(relay + JUMP.len()), first }) };
        }
        // Built in.
        if !crate::loader::readable(relay, JUMP.len()) || *bytes(relay, 2) != JUMP[..2] {
            return None;
        }
        let cell = (relay + JUMP.len()).wrapping_add_signed(unsafe { get::<i32>(relay + 2) } as isize);
        let (from, to) = crate::loader::region(relay)?;
        // What lies there, and a jump behind it to the rest of the function.
        let leads_back = |back: usize| bytes(back, 1) == [0xE9] && (back + 5).wrapping_add_signed(unsafe { get::<i32>(back + 1) } as isize) == rest;
        let first = (from..to.checked_sub(f.entry.len() + 5)?).find(|&first| leads_back(first + f.entry.len()) && is_first(first))?;
        // SAFETY: checked.
        crate::loader::readable(cell, 8).then(|| Self { hook: unsafe { get(cell) }, first })
    }
}

/// Where a launcher's finished program has the overtime patch: in place of the instruction there is nothing, and what the call
/// behind it leads to sets the register, by whether the launcher's fix is on, before it goes on to where the title calls.
/// The place of the byte that says how far to jump if it is off.
///
/// # Safety
/// `site` is the patch's place in the mapped title, whose first bytes can be read.
unsafe fn built_in(site: usize) -> Option<usize> {
    /// pushfq; cmp byte ptr [rip + it is on], 0; mov r8b, 1; je past the next; mov r8b, bl; popfq; jmp
    const SETS: [Option<u8>; 18] = [
        Some(0x9C), Some(0x80), Some(0x3D), None, None, None, None, Some(0), Some(0x41), Some(0xB0), Some(1), Some(0x74), None, Some(0x41), Some(0x88), Some(0xD8),
        Some(0x9D), Some(0xE9),
    ];
    let bytes = |a: usize, n: usize| unsafe { core::slice::from_raw_parts(a as *const u8, n) };
    if !crate::loader::readable(site, 8) || bytes(site, 4) != [0x90, 0x90, 0x90, 0xE8] {
        return None;
    }
    let sets = (site + 8).wrapping_add_signed(unsafe { get::<i32>(site + 4) } as isize);
    let same = crate::loader::readable(sets, SETS.len()) && SETS.iter().zip(bytes(sets, SETS.len())).all(|(is, b)| is.is_none_or(|is| is == *b));
    (same && [0, 3].contains(&bytes(sets, SETS.len())[JUMP_IF_OFF])).then_some(sets + JUMP_IF_OFF)
}
const JUMP_IF_OFF: usize = 12;

/// Whose hook a function is, by where the jumps lead that it begins with.
///
/// # Safety
/// `at` can be read.
unsafe fn leads_to(mut at: usize) -> usize {
    // Into a relay, out of it, and past a jump that the hook itself may begin with.
    for _ in 0..4 {
        if !crate::loader::readable(at, JUMP.len()) {
            break;
        }
        match unsafe { get::<[u8; 2]>(at) } {
            [0xE9, _] => at = (at + 5).wrapping_add_signed(unsafe { get::<i32>(at + 1) } as isize),
            [0xFF, 0x25] => {
                let holds = (at + 6).wrapping_add_signed(unsafe { get::<i32>(at + 2) } as isize);
                if !crate::loader::readable(holds, 8) {
                    break;
                }
                at = unsafe { get(holds) };
            }
            _ => break,
        }
    }
    at
}

/// Whether code in `file` is the launcher's: in its program, or in a library, where those that run the game as a finished
/// program have theirs. Plugins are `.asi` files.
fn is_launchers(file: &str, launcher: Option<&str>) -> bool {
    launcher.is_some_and(|program| file.eq_ignore_ascii_case(program) || file.to_ascii_lowercase().ends_with(".dll"))
}

/// Installs the weather and season code in the running title at `base`: every
/// site is checked first, then all are switched on at once with the title's
/// other threads stopped, so it is never half in.
///
/// A launcher may have an older version of this fix in it, and have it on: then
/// this one takes its place. MinHook's jumps go over the launcher's, whose hooks
/// are never called again, and what ours call as the original are the first
/// instructions as the launcher keeps them. Nothing of the title is without a
/// hook in between, and when a step fails MinHook puts back what it found: the
/// launcher's jumps.
///
/// The launcher's rain fix alone has a hook in the weather update, and stays:
/// ours goes on those first instructions, so inside of it. It reads the weather
/// after us, as it does when the weather fix is built in.
///
/// `file_of` gives the file name of the module that the code at an address is
/// in; `launcher` is that of the program itself ([`is_launchers`]).
/// Any other hook is another mod's, but for that of a rain fix alone.
///
/// # Safety
/// `base` is the mapped title; call once, on one of its threads.
pub(crate) unsafe fn install(w: &Weather, base: usize, launcher: Option<&str>, file_of: &dyn Fn(usize) -> Option<String>) -> Result<(), Problem> {
    let patch = w.overtime_persist_patch;
    let detours: [(&str, Function, usize, &AtomicUsize); 10] = [
        ("clear_weather_persist", w.clear_weather_persist, hook_clear_weather_persist as *const () as usize, &ORIG_CLEAR_WEATHER_PERSIST),
        ("reset_weather_overrides", w.reset_weather_overrides, hook_reset_weather_overrides as *const () as usize, &ORIG_RESET_WEATHER_OVERRIDES),
        ("find_weather_in_season", w.find_weather_in_season, hook_find_weather_in_season as *const () as usize, &ORIG_FIND_WEATHER_IN_SEASON),
        ("handoff_to_dynamic", w.handoff_to_dynamic, hook_handoff_to_dynamic as *const () as usize, &ORIG_HANDOFF_TO_DYNAMIC),
        ("eval_offset_hours", w.eval_offset_hours, hook_eval_offset_hours as *const () as usize, &ORIG_EVAL_OFFSET_HOURS),
        ("get_prev_day_pattern", w.get_prev_day_pattern, hook_get_prev_day_pattern as *const () as usize, &ORIG_GET_PREV_DAY_PATTERN),
        ("update_dynamic", w.update_dynamic, hook_update_dynamic as *const () as usize, &ORIG_UPDATE_DYNAMIC),
        ("update_overtime", w.update_overtime, hook_update_overtime as *const () as usize, &ORIG_UPDATE_OVERTIME),
        ("weather_clock_save", w.weather_clock_save, hook_weather_clock_save as *const () as usize, &ORIG_WEATHER_CLOCK_SAVE),
        ("weather_clock_load", w.weather_clock_load, hook_weather_clock_load as *const () as usize, &ORIG_WEATHER_CLOCK_LOAD),
    ];
    let places = detours.map(|(_, f, ..)| base + f.rva);
    // The first instructions of those that the launcher has hooked.
    let mut firsts = [None; 10];
    let (mut taken, mut other, mut elsewhere, mut whose) = (0, 0, false, None);
    for (i, (((name, f, ..), &at), first)) in detours.iter().zip(&places).zip(&mut firsts).enumerate() {
        if !crate::loader::readable(at, f.entry.len()) {
            return Err(Problem::OtherBuild);
        }
        let now = unsafe { core::slice::from_raw_parts(at as *const u8, f.entry.len()) };
        if now == f.entry {
            continue;
        }
        // A rain fix alone is one to work beside, wherever its hook is.
        let (found, launchers) = (unsafe { Hooked::find(at, f) }, |h: &Hooked| file_of(h.hook).is_some_and(|file| is_launchers(&file, launcher)));
        if let Some(h) = found.as_ref().filter(|h| i == UPDATE && !launchers(h)) {
            elsewhere = true;
            whose = whose.or_else(|| file_of(h.hook));
        }
        *first = found.filter(|h| i == UPDATE || launchers(h)).map(|h| h.first);
        if first.is_none() {
            let by = (now[0] == 0xE9).then(|| file_of(unsafe { leads_to(at) }));
            if by.is_some() { taken += 1 } else { other += 1 }
            let is = by.as_ref().map_or("other code".to_owned(), |file| format!("hooked already, by {}", file.as_deref().unwrap_or("code of no file")));
            tracing::warn!("install: {name} at title+{:#x} is {is}", f.rva);
            whose = whose.or(by.flatten());
        }
    }
    let site = base + patch.rva;
    let now = crate::loader::readable(site, patch.old.len())
        .then(|| unsafe { core::slice::from_raw_parts(site as *const u8, patch.old.len()) });
    // The launcher's is the same as ours. If it is built in, it is on with the launcher's fix only: from now on it always is.
    let built_in = unsafe { built_in(site) };
    let patched = now == Some(patch.new) || built_in.is_some();
    let patch = built_in.map(|at| (at, &[3][..], &[0][..])).or((now == Some(patch.old)).then_some((site, patch.old, patch.new)));
    if !patched && patch.is_none() {
        tracing::warn!("install: other code at the overtime patch, title+{:#x}: {now:02x?}", site - base);
        other += 1;
    }
    if other > 0 {
        return Err(Problem::OtherBuild);
    }
    let patch = patch.filter(|(at, old, _)| unsafe { get::<u8>(*at) } == old[0]);
    let beside = !patched && firsts.iter().enumerate().all(|(i, first)| first.is_some() == (i == UPDATE));
    if taken > 0 || elsewhere && !beside {
        // What such a hook looks like: needed to work beside it.
        for ((name, f, ..), &at) in detours.iter().zip(&places) {
            let hex = |at: usize, len: usize| match crate::loader::readable(at, len) {
                true => unsafe { core::slice::from_raw_parts(at as *const u8, len) }.iter().map(|b| format!("{b:02x}")).collect::<String>(),
                false => "not readable".to_owned(),
            };
            let start = hex(at, f.entry.len().max(16));
            let to = start.starts_with("e9").then(|| unsafe { leads_to(at) });
            tracing::info!("install: {name}: {start}{}", to.map_or(String::new(), |to| format!(", leads to {}: {}", file_of(to).unwrap_or_else(|| "code of no file".to_owned()), hex(to, 64))));
        }
        tracing::info!("install: overtime patch already there: {patched}");
        *TAKEN_BY.lock().unwrap_or_else(|e| e.into_inner()) = whose;
        return Err(Problem::Taken);
    }
    let over = !beside && firsts.iter().any(Option::is_some);
    // The hooks may run the moment they are on: what they use goes first.
    let _ = AT.set(At { w: *w, base, is_1021: true });
    crate::sky::install(w, base);
    crate::rain::install(w, base, crate::loader::image_size(base));
    crate::rain::FOLLOWS.store(over, Ordering::Release);
    let mut made: Vec<usize> = Vec::new();
    for (((name, _, hook, original), &at), first) in detours.iter().zip(&places).zip(firsts) {
        let place = first.filter(|_| beside).unwrap_or(at);
        match unsafe { crate::loader::create(place, *hook) } {
            Ok(tramp) => {
                // Over the launcher's jump, MinHook's own way back leads into the launcher's hook.
                original.store(first.filter(|_| over).unwrap_or(tramp), Ordering::Release);
                made.push(place);
            }
            Err(e) => {
                tracing::error!("install: {name}: {e}; nothing was changed");
                unsafe { crate::loader::remove(&made) };
                return Err(Problem::Failed);
            }
        }
    }
    if let Some((at, old, new)) = patch && let Err(e) = unsafe { crate::loader::patch(at, old, new) } {
        tracing::error!("install: overtime patch: {e}; nothing was changed");
        unsafe { crate::loader::remove(&made) };
        return Err(Problem::Failed);
    }
    if let Err(e) = unsafe { crate::loader::enable(&made) } {
        tracing::error!("install: switching on: {e}; undone");
        // The hooks stay made (a thread may be in one) but off.
        if let Some((at, old, new)) = patch {
            let _ = unsafe { crate::loader::patch(at, new, old) };
        }
        return Err(Problem::Failed);
    }
    let how = if over {
        " in place of the launcher's own weather fix, which was on"
    } else if beside {
        " behind the launcher's own hook"
    } else {
        ""
    };
    tracing::info!("install: weather and seasons running{how}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{AtomicUsize, Chooser, Function, Ordering, SEASON_BAG, SeasonPlan, is_jump, parse_season_mode};

    /// The clock as the ground in the picture has it: as it goes, with what it left out, and also where it stands.
    #[test]
    fn the_grounds_clock() {
        use super::GroundClock;
        const SEC: f32 = 1.0 / 60.0;
        const DAY: i64 = 24 * 3600;
        let mut c = GroundClock::NEW;
        let mut at = 20_000 * DAY + 22 * 3600;
        assert_eq!(c.goes_on(at, SEC, false), (0.0, false), "nobody knows what was before");
        // At any pace every second of it counts, once: a day of 50%, 100% and 400%, and somebody who lets it run.
        for pace in [60.0, 30.0, 7.5, 7200.0] {
            let (from, mut own, mut sum) = (at, 0.0, 0.0);
            for _ in 0..1200 {
                own += pace * f64::from(SEC);
                at = from + own as i64;
                let (on, left_out) = c.goes_on(at, SEC, false);
                assert!(!left_out);
                sum += on;
            }
            assert_eq!(sum, (at - from) as f32, "{pace}");
        }
        // It leaves out some: on by hours, back to the morning, and years. Not for a mission.
        for (jump, on) in [(301, 301), (8 * 3600, 8 * 3600), (-14 * 3600, 10 * 3600), (400 * DAY, 2 * DAY)] {
            at += jump;
            assert_eq!(c.goes_on(at, SEC, false), (on as f32, true), "{jump}");
            at += jump;
            assert_eq!(c.goes_on(at, SEC, true), (0.0, false), "{jump}");
        }
        // It is put right by a little.
        for (off, on) in [(-300, 0.0), (300, 300.0), (-1, 0.0), (1, 1.0)] {
            at += off;
            assert_eq!(c.goes_on(at, SEC, false), (on, false), "{off}");
        }
        // It stands: after five seconds it counts as if it went, and as soon as it goes, as it does.
        let sum: f32 = (0..60 * 15).map(|_| c.goes_on(at, SEC, true).0).sum();
        assert!((sum - 10.0 * GroundClock::USUAL).abs() < 1.0, "{sum}");
        assert_eq!((c.goes_on(at + 1, SEC, true), c.goes_on(at + 1, SEC, true)), ((1.0, false), (0.0, false)));
        // In the game's menu no time goes by at all.
        assert_eq!((0..9999).map(|_| c.goes_on(at + 1, 0.0, false).0).sum::<f32>(), 0.0);
        // A mission's new scene; what fades is none, nor is what comes at once without one.
        for (rain, mission, new) in [(0.0, true, false), (1.0, true, true), (1.0, true, false), (0.6, true, false), (0.2, true, false), (0.9, false, false), (0.0, true, true)] {
            assert_eq!(c.new_scene(rain, mission), new, "{rain}");
        }
    }

    #[test]
    fn fades_are_not_jumps() {
        assert!(!is_jump((28, 8, 0.30), (28, 8, 0.32)), "a fade going on");
        assert!(!is_jump((28, 8, 0.97), (8, 12, 0.01)), "the next fade starts where it went");
        assert!(!is_jump((28, 8, 0.99), (8, 8, 1.0)), "the end is held");
        assert!(!is_jump((8, 8, 1.0), (8, 12, 0.02)), "a fade from a held weather");
        assert!(!is_jump((8, -1, 0.0), (8, 8, 1.0)), "held either way");
    }

    #[test]
    fn jumps_are_found() {
        assert!(is_jump((28, 32, 0.30), (8, 8, 1.0)), "rain out of nowhere");
        assert!(is_jump((28, 8, 0.10), (28, 8, 0.90)), "the blend leaps");
        assert!(is_jump((28, 8, 0.40), (8, 12, 0.0)), "a fade cut short");
        assert!(is_jump((28, 32, 0.50), (28, 8, 0.50)), "another target mid-fade");
    }

    /// `LARP_WEATHER_SEASON`: a rank holds it, `random` draws, anything else keeps the story.
    #[test]
    fn season_mode_parses() {
        use super::SeasonBag::{Florida, Mixed};
        use super::SeasonMode::*;
        use super::{RAIN_HIGH, RAIN_LOW, RAIN_NORMAL, parse_rain_chance};
        assert_eq!(parse_season_mode(None, None), Story);
        assert_eq!(parse_season_mode(Some(""), None), Story);
        assert_eq!(parse_season_mode(Some("abc"), None), Story);
        assert_eq!(parse_season_mode(Some("8"), None), Story);
        assert_eq!(parse_season_mode(Some("-1"), None), Story);
        assert_eq!(parse_season_mode(Some("sometimes"), None), Story);
        assert_eq!(parse_season_mode(Some(" 5 "), None), Fixed(5));
        assert_eq!(parse_season_mode(Some("0"), None), Fixed(0));
        assert_eq!(parse_season_mode(Some("florida"), None), Random { days: 2, bag: Florida });
        assert_eq!(parse_season_mode(Some("Florida"), Some("1")), Random { days: 1, bag: Florida });
        assert_eq!(parse_season_mode(Some("random"), None), Random { days: 2, bag: Mixed });
        assert_eq!(parse_season_mode(Some("RANDOM"), Some("3")), Random { days: 3, bag: Mixed });
        assert_eq!(parse_season_mode(Some("random"), Some("0")), Random { days: 2, bag: Mixed });
        assert_eq!(parse_season_mode(Some("random"), Some("x")), Random { days: 2, bag: Mixed });
        assert_eq!(parse_season_mode(Some("year"), None), Year { year_days: 24 });
        assert_eq!(parse_season_mode(Some("year"), Some("48")), Year { year_days: 48 });
        assert_eq!(parse_season_mode(Some("year"), Some("3")), Year { year_days: 24 });
        assert_eq!(parse_rain_chance(None), RAIN_NORMAL);
        assert_eq!(parse_rain_chance(Some(" HIGH ")), RAIN_HIGH);
        assert_eq!(parse_rain_chance(Some("low")), RAIN_LOW);
        assert_eq!(parse_rain_chance(Some("lots")), RAIN_NORMAL);
        assert_eq!(parse_rain_chance(Some("40")), 0.40);
        assert_eq!(parse_rain_chance(Some("40%")), 0.40);
        assert_eq!(parse_rain_chance(Some("140")), RAIN_NORMAL);
    }

    /// The bag gives every season, never the same one twice in a row, and changes
    /// only when the days are up and the day has settled.
    #[test]
    fn season_bag_covers_all_without_repeats() {
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        let mut plan = SeasonPlan::new(12345);
        let mut seen = [0u32; 8];
        let mut prev = -1;
        for day in 0..1000 {
            let base = 100 * day as u64;
            assert_eq!(plan.wanted(day, 1, 0, at(base), Chooser::Bag(&SEASON_BAG), false).1, false, "unsettled day drew");
            let (r, changed) = plan.wanted(day, 1, 0, at(base + 6), Chooser::Bag(&SEASON_BAG), false);
            assert!(changed);
            assert!((0..8).contains(&r));
            assert_ne!(r, prev, "same season twice in a row at day {day}");
            prev = r;
            seen[r as usize] += 1;
        }
        assert!(seen.iter().all(|&n| n > 0));
        assert!(seen[5] > 2 * seen[0] && seen[6] > 2 * seen[7]);
        let wet = seen[5] + seen[6];
        assert!(wet * 100 / 1000 >= 40, "wet seasons only {wet} of 1000");
    }

    /// Seasons with a chance of their own come that often; the mode draws the rest.
    #[test]
    fn seasons_come_as_often_as_asked() {
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let run = |allowed: u8, set: &[(usize, u32)], chooser: Chooser, shuffle: bool| {
            let mut plan = SeasonPlan::new(99);
            plan.allowed = allowed;
            set.iter().for_each(|&(r, n)| plan.shares[r] = Some(n));
            let (mut seen, mut same, mut prev) = ([0.0f32; 8], 0, 3);
            for day in 0..8000 {
                if shuffle {
                    plan.redraw();
                }
                let t = t0 + Duration::from_secs(100 * day as u64);
                plan.wanted(day, 1, prev, t, chooser, false);
                let (r, changed) = plan.wanted(day, 1, prev, t + Duration::from_secs(6), chooser, false);
                assert!(changed);
                same += i32::from(r == prev);
                prev = r;
                seen[r as usize] += 100.0 / 8000.0;
            }
            (seen, same)
        };
        for chooser in [Chooser::Bag(&SEASON_BAG), Chooser::Florida(0.35), Chooser::Jump(0.5)] {
            let (seen, _) = run(0xFF, &[(5, 50), (0, 10)], chooser, false);
            assert!((seen[5] - 50.0).abs() < 2.5 && (seen[0] - 10.0).abs() < 2.5, "{seen:?}");
            assert!((1..5).all(|r| seen[r] > 0.0));
            let (seen, _) = run(0xFF, &[(5, 100)], chooser, false);
            assert!(seen[5] > 99.9, "{seen:?}");
            let (seen, _) = run(0xFF, &[(5, 100), (6, 100)], chooser, false);
            assert!((seen[5] - 50.0).abs() < 2.5 && (seen[6] - 50.0).abs() < 2.5);
            // The others off: shared out between the two.
            let (seen, _) = run(0b0110_0000, &[(5, 10), (6, 10)], chooser, false);
            assert!((seen[5] - 50.0).abs() < 2.5 && seen[5] + seen[6] > 99.9);
            // A shuffle never gives the season there is, while there is another.
            assert_eq!(run(0xFF, &[(5, 75), (6, 25)], chooser, true).1, 0);
            assert!(run(0xFF, &[(5, 100)], chooser, true).0[5] > 99.9);
        }
    }

    /// What the menu goes by is what is drawn: from whichever season there is, these come and no others. And where it is said
    /// that the rainy season chance changes nothing, each of them comes as often with a small one as with a large one.
    #[test]
    fn the_seasons_to_come_are_known() {
        use std::time::{Duration, Instant};
        use super::{SeasonBag, chooser, seasons_to_come};
        use crate::settings::{self, CHANCE, MODE, choose};
        let _one = settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        let t0 = Instant::now();
        // How often each comes (of 1) from this one on, with the seasons as the menu has them.
        let draws = |chooser: Chooser, from: i32| {
            let (mut plan, mut prev, mut seen) = (SeasonPlan::new(7919 + from as u64), from, [0.0f32; 8]);
            (plan.allowed, plan.shares) = (settings::seasons_allowed(), settings::season_shares());
            for day in 0..2000 {
                let t = t0 + Duration::from_secs(100 * day as u64);
                plan.wanted(day, 1, prev, t, chooser, false);
                prev = plan.wanted(day, 1, prev, t + Duration::from_secs(6), chooser, false).0;
                seen[prev as usize] += 1.0 / 2000.0;
            }
            seen
        };
        let mut counts = [0; 2];
        // By rank, which of the menu's: on, off, 10%, 25%, 50%, 75% or 100%.
        for seasons in [
            [0; 8], [0, 1, 1, 1, 1, 1, 1, 1], [6, 0, 0, 0, 0, 0, 0, 0], [4, 0, 0, 0, 0, 4, 0, 0], [0, 0, 0, 0, 0, 1, 1, 0], [0, 0, 0, 0, 0, 3, 3, 0], [1, 1, 1, 1, 1, 0, 0, 1],
            [1, 1, 1, 0, 0, 1, 1, 0], [0, 0, 0, 0, 0, 0, 1, 0], [2, 0, 1, 1, 0, 0, 3, 0], [2, 2, 2, 1, 1, 1, 1, 1],
        ] {
            for (mode, chance) in [1, 2].into_iter().flat_map(|mode| [0, 1, 2, 6, 11].map(|chance| (mode, chance))) {
                settings::reset();
                choose(MODE, mode);
                choose(CHANCE, chance);
                for (rank, to) in seasons.into_iter().enumerate() {
                    (0..to).for_each(|_| _ = settings::step_season(rank as u8, 1));
                }
                let bag = if mode == 1 { SeasonBag::Florida } else { SeasonBag::Mixed };
                let to = seasons_to_come(None).unwrap();
                let come = [0, 4, 6].iter().map(|&from| draws(chooser(bag), from)).flat_map(|seen| (0..8).filter(move |&r| seen[r] > 0.0)).fold(0, |all, r| all | 1u8 << r);
                assert_eq!(come, to.seasons, "{seasons:?} {mode} {chance}: {come:08b} {:08b}", to.seasons);
                if chance != 1 {
                    let [few, many] = [Chooser::Florida(0.1), Chooser::Florida(0.9)].map(|c| draws(c, 4));
                    let differs = few.iter().zip(many).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
                    assert!(if to.by_chance { differs > 0.1 } else { differs < 0.05 }, "{seasons:?} {mode} {chance}: {differs}");
                }
                counts[usize::from(to.by_chance)] += 1;
            }
        }
        assert!(counts.iter().all(|n| *n > 20), "{counts:?}");
        // With a season switched on that is off; and the story's are not known.
        settings::reset();
        (0..2).for_each(|rank| _ = settings::step_season(rank, 1));
        assert_eq!([None, Some(0), Some(1)].map(|on| seasons_to_come(on).unwrap().seasons), [0b1111_1100, 0xFF, 0b1111_1100]);
        choose(MODE, 0);
        assert!(seasons_to_come(None).is_none());
        settings::reset();
    }

    /// A clock flickering between two days never draws; days and older saves do.
    #[test]
    fn a_season_changes_only_when_it_is_not_seen() {
        use super::{GATE_CHOSEN, GATE_SLEPT, GateTick, SeasonGate, slept_through_night};
        // Sleeps: 08:10 -> 06:30 the next day goes through the night; 23:00 -> 23:40
        // is too short; 07:00 -> 21:00 never gets dark; a step back is no sleep.
        let at = |day: i64, h: i64, m: i64| day * 86_400 + h * 3600 + m * 60;
        assert!(slept_through_night(at(10, 8, 10), at(11, 6, 30)));
        assert!(!slept_through_night(at(10, 23, 0), at(10, 23, 20)));
        assert!(slept_through_night(at(10, 21, 0), at(10, 22, 0)));
        assert!(!slept_through_night(at(10, 7, 0), at(10, 21, 0)));
        assert!(slept_through_night(at(10, 4, 0), at(10, 7, 0)));
        assert!(!slept_through_night(at(11, 6, 30), at(10, 8, 10)));
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let k = |s: u64, want: i32, cur: i32| GateTick {
            now: t0 + Duration::from_secs(s),
            want,
            cur,
            quiet: true,
            chosen: false,
            minute: 14 * 60,
            slept: false,
            waking: false,
        };
        let mut g = SeasonGate::new();
        // Not quiet yet (loading), then quiet: at once, for a few seconds.
        assert_eq!(g.step(GateTick { quiet: false, ..k(0, 4, 2) }), None);
        assert_eq!(g.step(k(60, 4, 2)), None, "the save's own season comes first");
        assert_eq!(g.step(k(62, 4, 2)), Some("after a load"));
        // Put back while the weather was still fading.
        assert_eq!(g.step(GateTick { quiet: false, ..k(63, 4, 1) }), None);
        assert_eq!(g.step(k(67, 4, 1)), Some("after a load"));
        assert_eq!(g.step(k(68, 4, 4)), None);
        // By day: a new season waits, however long.
        for s in 70..200 {
            assert_eq!(g.step(k(s, 5, 4)), None, "{s}");
        }
        // The dark of the night only: 22:00 to 04:50; never with a mission or a lock on.
        assert_eq!(g.step(GateTick { minute: 21 * 60 + 59, ..k(200, 5, 4) }), None);
        assert_eq!(g.step(GateTick { minute: 4 * 60 + 50, ..k(201, 5, 4) }), None);
        assert_eq!(g.step(GateTick { minute: 22 * 60, quiet: false, ..k(202, 5, 4) }), None);
        assert_eq!(g.step(GateTick { minute: 22 * 60, ..k(203, 5, 4) }), Some("at night"));
        assert_eq!(g.step(GateTick { minute: 4 * 60 + 49, ..k(204, 5, 4) }), Some("at night"));
        // Waking up at night: the night does not come before the sleep's own change.
        assert_eq!(g.step(GateTick { minute: 3 * 60, waking: true, ..k(204, 5, 4) }), None);
        // A sleep through the night: on the tick the clock jumps only.
        assert_eq!(g.step(GateTick { slept: true, quiet: false, ..k(204, 5, 4) }), None);
        assert_eq!(g.step(GateTick { slept: true, ..k(204, 5, 4) }), Some(GATE_SLEPT));
        assert_eq!(g.step(k(204, 5, 4)), None);
        // The title puts its own season back: undone at once, by day too.
        assert_eq!(g.step(k(205, 5, 5)), None);
        assert_eq!(g.step(k(206, 5, 4)), Some("the title had put its own back"));
        assert_eq!(g.step(k(230, 5, 4)), None);
        // An F10 choice waits only for a mission or a running change to end.
        assert_eq!(g.step(GateTick { chosen: true, quiet: false, want: 6, ..k(231, 6, 4) }), None);
        assert_eq!(g.step(k(240, 6, 4)), Some(GATE_CHOSEN));
        assert_eq!(g.step(k(241, 6, 6)), None);
        assert_eq!(g.step(k(242, 7, 6)), None);
        // A load opens it again.
        g.on_load();
        assert_eq!(g.step(k(250, 7, 6)), None);
        assert_eq!(g.step(k(252, 7, 6)), Some("after a load"));
        assert_eq!(g.step(k(256, 7, 7)), None);
        assert_eq!(g.step(k(262, 8, 7)), None);
    }

    #[test]
    fn a_restart_keeps_the_season() {
        use super::{KeptSeason, SeasonBag};
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let kept = KeptSeason { rank: 6, day: 14, bag: SeasonBag::Florida };
        assert_eq!(KeptSeason::read(&kept.text()), Some(kept));
        for junk in ["", "season = 9\nday = 1\nmode = Florida", "season = 1\nday = x\nmode = Mixed", "season = 1\nday = 1"] {
            assert_eq!(KeptSeason::read(junk), None, "{junk}");
        }
        let start = |day: i32, bag, change: fn(&mut SeasonPlan)| {
            let mut plan = SeasonPlan::new(7);
            plan.kept = Some(kept);
            change(&mut plan);
            plan.wanted(day, 2, 1, t0, Chooser::Florida(0.35), false);
            assert!(plan.wanted(day, 2, 1, t0 + Duration::from_secs(2), Chooser::Florida(0.35), false).1);
            (plan.kept_instead(bag, day, 2), plan)
        };
        for day in [13, 14, 15] {
            let (got, mut plan) = start(day, SeasonBag::Florida, |_| ());
            assert_eq!((got, plan.current), (Some(kept), 6));
            assert_eq!(plan.wanted(day, 2, 6, t0 + Duration::from_secs(3), Chooser::Florida(0.35), false), (6, false));
            assert_eq!(plan.kept_instead(SeasonBag::Florida, day, 2), None, "once");
        }
        // Its two days still end on day 16.
        let (_, mut plan) = start(15, SeasonBag::Florida, |_| ());
        plan.wanted(16, 2, 6, t0 + Duration::from_secs(10), Chooser::Florida(0.35), false);
        assert!(plan.wanted(16, 2, 6, t0 + Duration::from_secs(20), Chooser::Florida(0.35), false).1);
        // A load, where each one is to bring another.
        let (_, mut plan) = start(14, SeasonBag::Florida, |_| ());
        plan.forget();
        let (next, changed) = plan.wanted(14, 2, 6, t0 + Duration::from_secs(30), Chooser::Florida(0.35), false);
        assert!(changed && (0..8).contains(&next));
        assert_eq!(start(16, SeasonBag::Florida, |_| ()).0, None, "over");
        assert_eq!(start(10, SeasonBag::Florida, |_| ()).0, None, "an older save");
        assert_eq!(start(14, SeasonBag::Mixed, |_| ()).0, None, "another mode");
        assert_eq!(start(14, SeasonBag::Florida, |p| p.allowed = !(1 << 6)).0, None, "switched off");
        assert_eq!(start(14, SeasonBag::Florida, |p| p.redraw()).0, None, "shuffled");
    }

    /// Whatever became of the season's file, it has a season that can be, or none; and with it one comes as ever, on any day.
    #[test]
    fn a_season_comes_whatever_its_file_says() {
        use super::{KeptSeason, SeasonBag};
        use std::time::{Duration, Instant};
        let (t0, mut n) = (Instant::now(), 0x2545_F491_4F6C_DD1Du64);
        let mut dice = |most: usize| {
            n ^= n << 13;
            n ^= n >> 7;
            n ^= n << 17;
            (n >> 16) as usize % most
        };
        const DAYS: [i32; 7] = [i32::MIN, i32::MIN + 1, -1, 0, 20_000, i32::MAX - 1, i32::MAX];
        const WORDS: [&str; 12] = ["0", "7", "8", "-1", "2147483647", "-2147483648", "2147483648", "20000", "x", "", "1.5", "NaN"];
        let mut read = [0; 2];
        for round in 0..4000usize {
            let mut bytes = if round % 2 == 0 {
                KeptSeason { rank: (round / 2 % 8) as i32, day: DAYS[dice(7)], bag: SeasonBag::Mixed }.text().into_bytes()
            } else {
                format!("season = {}\nday={}\n mode = {}\n", WORDS[dice(12)], WORDS[dice(12)], ["Mixed", "Florida", "mixed", ""][dice(4)]).into_bytes()
            };
            match round / 2 % 3 {
                0 => {}
                1 => bytes.truncate(dice(bytes.len())),
                _ => (0..4).for_each(|_| { let at = dice(bytes.len()); bytes[at] = dice(256) as u8 }),
            }
            let kept = KeptSeason::read(&String::from_utf8_lossy(&bytes));
            assert!(kept.is_none_or(|k| (0..8).contains(&k.rank)));
            read[usize::from(kept.is_some())] += 1;
            let mut plan = SeasonPlan::new(round as u64);
            plan.kept = kept;
            for i in 0..6u64 {
                // (The least number is no day: none is known then.)
                let day = kept.filter(|_| dice(2) == 0).map_or(DAYS[dice(7)], |k| k.day.saturating_add(dice(3) as i32)).max(DAYS[1]);
                let at = |ms: u64| t0 + Duration::from_millis(i * 20_000 + ms);
                plan.wanted(day, 2, 1, at(0), Chooser::Florida(0.35), false);
                let (season, changed) = plan.wanted(day, 2, 1, at(9000), Chooser::Florida(0.35), false);
                assert!((0..8).contains(&season), "{round}: {season}");
                if changed && let Some(kept) = plan.kept_instead(SeasonBag::Mixed, day, 2) {
                    assert!(plan.current == kept.rank && (-1..2).contains(&day.saturating_sub(kept.day)), "{round}");
                }
            }
        }
        assert!(read.iter().all(|n| *n > 500), "{read:?}");
    }

    #[test]
    fn season_plan_ignores_flicker() {
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let ms = |m: u64| t0 + Duration::from_millis(m);
        let mut plan = SeasonPlan::new(7);
        assert_eq!(plan.wanted(15, 1, 2, ms(0), Chooser::Bag(&SEASON_BAG), false), (-1, false));
        let (a, changed) = plan.wanted(15, 1, 2, ms(6000), Chooser::Bag(&SEASON_BAG), false);
        assert!(changed && a != 2);
        // Flicker 14 <-> 15 every 500 ms for a minute: no draw.
        for i in 0..120u64 {
            let d = if i % 2 == 0 { 14 } else { 15 };
            assert_eq!(plan.wanted(d, 1, a, ms(6500 + 500 * i), Chooser::Bag(&SEASON_BAG), false), (a, false));
        }
        // Day 16 holds: one draw.
        assert_eq!(plan.wanted(16, 1, a, ms(70_000), Chooser::Bag(&SEASON_BAG), false).1, false);
        let (b, changed) = plan.wanted(16, 1, a, ms(76_000), Chooser::Bag(&SEASON_BAG), false);
        assert!(changed && b != a);
        assert_eq!(plan.wanted(16, 1, b, ms(80_000), Chooser::Bag(&SEASON_BAG), false), (b, false));
        // Every 3 days.
        let mut plan = SeasonPlan::new(9);
        let (c, _) = plan.wanted(100, 3, 0, ms(10_000), Chooser::Bag(&SEASON_BAG), false);
        let (c2, changed) = plan.wanted(100, 3, 0, ms(16_000), Chooser::Bag(&SEASON_BAG), false);
        assert!(c == -1 && changed);
        for (i, d) in [101, 102].into_iter().enumerate() {
            let t = 20_000 + 10_000 * i as u64;
            plan.wanted(d, 3, c2, ms(t), Chooser::Bag(&SEASON_BAG), false);
            assert_eq!(plan.wanted(d, 3, c2, ms(t + 6000), Chooser::Bag(&SEASON_BAG), false), (c2, false));
        }
        plan.wanted(103, 3, c2, ms(50_000), Chooser::Bag(&SEASON_BAG), false);
        assert!(plan.wanted(103, 3, c2, ms(56_000), Chooser::Bag(&SEASON_BAG), false).1);
        // An older save (well back in time) draws again: while it loads, before the game shows the world.
        for (day, loading, after) in [(40, false, 5000), (10, true, 1000)] {
            plan.loading = loading;
            let t = 60_000 + 20_000 * u64::from(loading);
            plan.wanted(day, 3, 0, ms(t), Chooser::Bag(&SEASON_BAG), false);
            assert!(!plan.wanted(day, 3, 0, ms(t + after - 10), Chooser::Bag(&SEASON_BAG), false).1);
            assert!(plan.wanted(day, 3, 0, ms(t + after), Chooser::Bag(&SEASON_BAG), false).1);
        }
    }

    /// The Florida seasons: more rain chance, more wet seasons; no season twice in a
    /// row; mostly a step to a neighbouring season; none wet at 0%.
    #[test]
    fn florida_seasons_follow_the_rain_chance_and_move_smoothly() {
        use std::time::{Duration, Instant};
        let run = |chance: f32| {
            let t0 = Instant::now();
            let mut plan = SeasonPlan::new(4242);
            let (mut wet, mut near, mut prev) = (0, 0, -1);
            for day in 0..2000 {
                let t = t0 + Duration::from_secs(100 * day as u64);
                plan.wanted(day, 1, 0, t, Chooser::Florida(chance), false);
                let (r, changed) = plan.wanted(day, 1, 0, t + Duration::from_secs(6), Chooser::Florida(chance), false);
                assert!(changed && (0..8).contains(&r));
                assert_ne!(r, prev, "same season twice in a row");
                if prev >= 0 {
                    let d = (r - prev).rem_euclid(8);
                    near += i32::from(d.min(8 - d) == 1);
                }
                prev = r;
                wet += i32::from(r == 5 || r == 6);
                if chance <= 0.0 {
                    assert!((0..=2).contains(&r), "0% keeps to the dry winter months, got {r}");
                }
            }
            (wet, near)
        };
        let (dry_wet, _) = run(0.0);
        assert_eq!(dry_wet, 0);
        let (low, _) = run(0.2);
        let (normal, near) = run(0.35);
        let (high, _) = run(0.55);
        let (all, _) = run(1.0);
        assert!(low < normal && normal < high && high < all, "{low} {normal} {high} {all}");
        assert!(near >= 1400, "only {near} of 1999 steps to a neighbouring season");
    }

    /// The first season after loading goes by the rain chance alone, so a high
    /// chance can start straight in a wet season.
    #[test]
    fn the_first_florida_season_can_jump() {
        let w = super::florida_weights(0, 1.0, false, super::ALL_SEASONS);
        assert!(w[5] > 0.0 && w[6] > 0.0 && w[0] == 0.0);
        let w = super::florida_weights(0, 1.0, true, super::ALL_SEASONS);
        assert!(w[5] > 0.0, "a far season stays possible, only less likely");
        assert!(super::florida_weights(5, 0.5, true, super::ALL_SEASONS)[4] > super::florida_weights(5, 0.5, true, super::ALL_SEASONS)[1]);
    }

    /// A changed F10 choice draws a new season at once, on the same day, by the
    /// new rain chance alone.
    #[test]
    fn a_changed_choice_draws_at_once() {
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let later = t0 + Duration::from_secs(6);
        let mut plan = SeasonPlan::new(99);
        plan.wanted(40, 2, 7, t0, Chooser::Florida(0.55), false);
        let (first, changed) = plan.wanted(40, 2, 7, later, Chooser::Florida(0.55), false);
        assert!(changed && first >= 0);
        assert_eq!(plan.wanted(40, 2, first, later, Chooser::Florida(0.0), false), (first, false), "no change without a redraw");
        for _ in 0..50 {
            plan.redraw();
            let (r, changed) = plan.wanted(40, 2, first, later, Chooser::Florida(0.0), false);
            assert!(changed && (0..=2).contains(&r), "{r}");
            plan.redraw();
            let (r, changed) = plan.wanted(40, 2, r, later, Chooser::Florida(1.0), false);
            assert!(changed && (r == 5 || r == 6), "{r}");
        }
    }

    /// Random with an F10 rain chance jumps anywhere by that chance alone.
    #[test]
    fn random_follows_the_rain_chance_when_set() {
        let mut plan = SeasonPlan::new(5);
        for from in 0..8 {
            for _ in 0..30 {
                let wet = plan.florida_next(from, 1.0, true);
                assert!((wet == 5 || wet == 6) && wet != from, "{from} -> {wet}");
                let dry = plan.florida_next(from, 0.0, true);
                assert!((0..=2).contains(&dry) && dry != from, "{from} -> {dry}");
            }
        }
    }

    /// Seasons switched off in F10 never come, whatever the mode or chance; with
    /// every season off, all count again.
    #[test]
    fn switched_off_seasons_never_come() {
        use super::{ALL_SEASONS, SEASON_BAG, florida_weights};
        let no_summer_2_spring_2: u8 = ALL_SEASONS & !(1 << 5) & !(1 << 3);
        let mut plan = SeasonPlan::new(11);
        plan.allowed = no_summer_2_spring_2;
        for from in 0..8 {
            for chance in [0.0, 0.35, 1.0] {
                for first in [true, false] {
                    for _ in 0..40 {
                        let r = plan.florida_next(from, chance, first);
                        assert!(r != 5 && r != 3, "{from} {chance} -> {r}");
                    }
                }
            }
        }
        // 100% with only one wet season left: always that one.
        assert!((0..50).all(|_| plan.florida_next(0, 1.0, true) == 6));
        // No wet season allowed: the chance goes to the dry ones.
        let dry_only = ALL_SEASONS & !(1 << 5) & !(1 << 6);
        let w = florida_weights(0, 1.0, false, dry_only);
        assert!(w[5] == 0.0 && w[6] == 0.0 && w.iter().sum::<f32>() > 0.0);
        // The bag skips them too.
        let mut bagged = SeasonPlan::new(3);
        bagged.allowed = no_summer_2_spring_2;
        for _ in 0..100 {
            let r = bagged.draw(-1, &SEASON_BAG);
            assert!(r != 5 && r != 3, "{r}");
        }
        // Everything off counts as everything on.
        assert!(florida_weights(0, 0.35, false, 0).iter().sum::<f32>() > 0.0);
    }

    /// The calendar year walks the seasons in calendar order with real proportions.
    #[test]
    fn calendar_year_is_in_order() {
        use super::{florida_doy, rank_for_doy};
        // Starting days of year as build b99f876b's table has them.
        let starts = [349, 38, 64, 90, 119, 180, 250, 301];
        assert_eq!(rank_for_doy(&starts, 349), 0);
        assert_eq!(rank_for_doy(&starts, 364), 0);
        assert_eq!(rank_for_doy(&starts, 0), 0);
        assert_eq!(rank_for_doy(&starts, 37), 0);
        assert_eq!(rank_for_doy(&starts, 38), 1);
        assert_eq!(rank_for_doy(&starts, 200), 5);
        assert_eq!(rank_for_doy(&starts, 260), 6);
        assert_eq!(rank_for_doy(&starts, 340), 7);
        assert_eq!(florida_doy(0, 24, starts[0]), 349);
        assert_eq!(florida_doy(24, 24, starts[0]), 349);
        assert_eq!(florida_doy(-1, 24, starts[0]), florida_doy(23, 24, starts[0]));
        // The year follows the table's own rank 0 start.
        assert_eq!(florida_doy(0, 24, 10), 10);
        assert_eq!(florida_doy(0, 24, 365 + 3), 3);
        // Over one 24-day year: every season, in calendar order, wet ~ a third.
        let mut counts = [0; 8];
        let mut order = Vec::new();
        for day in 0..24 * 10 {
            let r = rank_for_doy(&starts, florida_doy(day / 10, 24, starts[0]));
            counts[r as usize] += 1;
            if order.last() != Some(&r) {
                order.push(r);
            }
        }
        assert_eq!(order, vec![0, 1, 2, 3, 4, 5, 6, 7]);
        let wet = counts[5] + counts[6];
        assert!((60..=110).contains(&wet), "wet tenths {wet} of 240");
        assert!(counts[5] > counts[1] && counts[0] > counts[2]);
    }

    /// The ten functions, in the order of [`super::install`].
    fn ten() -> [Function; 10] {
        let w = &crate::hooks::WEATHER;
        [w.clear_weather_persist, w.reset_weather_overrides, w.find_weather_in_season, w.handoff_to_dynamic, w.eval_offset_hours,
            w.get_prev_day_pattern, w.update_dynamic, w.update_overtime, w.weather_clock_save, w.weather_clock_load]
    }

    /// A stand-in for the mapped title: the sites' real first bytes, each
    /// followed by what undoes them and a return.
    struct Title(usize);

    impl Title {
        fn new() -> Self {
            use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc};
            let base = unsafe { VirtualAlloc(std::ptr::null(), 0x0AC0_0000, MEM_RESERVE | MEM_COMMIT, PAGE_EXECUTE_READWRITE) } as usize;
            assert_ne!(base, 0);
            let t = Self(base);
            let w = &crate::hooks::WEATHER;
            t.put(0, b"MZ");
            t.put(0x3C, &0x80u32.to_le_bytes());
            t.put(0x80, &0x4550u32.to_le_bytes());
            t.put(0x80 + 0x50, &0x0AC0_0000u32.to_le_bytes());
            let ends: [(&Function, &[u8]); 10] = [
                (&w.clear_weather_persist, &[0x89, 0xC8, 0xC3]), // mov eax, ecx; ret
                (&w.reset_weather_overrides, &[0x48, 0x83, 0xC4, 0x20, 0x5E, 0xC3]),
                (&w.find_weather_in_season, &[0x41, 0x5D, 0x41, 0x5E, 0x41, 0x5F, 0xC3]),
                (&w.handoff_to_dynamic, &[0x48, 0x83, 0xC4, 0x40, 0x5B, 0x5F, 0x5E, 0xC3]),
                (&w.eval_offset_hours, &[0x48, 0x83, 0xC4, 0x38, 0xC3]),
                (&w.get_prev_day_pattern, &[0xC3]), // returns what its RIP-relative load read
                (&w.update_dynamic, &[0x48, 0x83, 0xC4, 0x50, 0x5E, 0xC3]),
                (&w.update_overtime, &[0x5B, 0x5F, 0x5E, 0x41, 0x5E, 0xC3]),
                (&w.weather_clock_save, &[0x48, 0x83, 0xC4, 0x28, 0x5F, 0x5E, 0xC3]),
                (&w.weather_clock_load, &[0x48, 0x83, 0xC4, 0x20, 0x5E, 0xC3]),
            ];
            for (f, end) in ends {
                t.put(f.rva, f.entry);
                t.put(f.rva + f.entry.len(), end);
            }
            t.put(w.overtime_persist_patch.rva, w.overtime_persist_patch.old);
            t
        }
        fn put(&self, rva: usize, bytes: &[u8]) {
            unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), (self.0 + rva) as *mut u8, bytes.len()) }
        }
        fn bytes(&self, rva: usize, n: usize) -> Vec<u8> {
            unsafe { std::slice::from_raw_parts((self.0 + rva) as *const u8, n) }.to_vec()
        }
        fn update(&self) {
            let f: extern "system" fn() = unsafe { std::mem::transmute(self.0 + crate::hooks::WEATHER.update_dynamic.rva) };
            f();
        }
        /// Calls them as the title does, all but the one that reads from where it is told to.
        fn call(&self) {
            for (i, f) in ten().iter().enumerate().filter(|(i, _)| *i != 5) {
                let at = self.0 + f.rva;
                unsafe {
                    if i == 4 {
                        std::mem::transmute::<usize, extern "win64" fn(f32, usize)>(at)(0.0, 0);
                    } else {
                        std::mem::transmute::<usize, extern "system" fn(usize, usize, usize)>(at)(0, 0, 0);
                    }
                }
            }
        }
        /// What is at the places that are changed, the patch's last.
        fn sites(&self) -> Vec<Vec<u8>> {
            let patch = crate::hooks::WEATHER.overtime_persist_patch;
            ten().iter().map(|f| self.bytes(f.rva, 16)).chain([self.bytes(patch.rva, patch.old.len())]).collect()
        }
        /// The originals do what they did, the moved RIP-relative loads included.
        fn originals_work(&self) {
            let g = &crate::hooks::WEATHER.globals;
            self.put(g.weather_sets_ptr, &0x1234_5678_9ABCusize.to_le_bytes());
            let arg = 7u32;
            let prev: extern "win64" fn(*const u32) -> usize =
                unsafe { std::mem::transmute(super::ORIG_GET_PREV_DAY_PATTERN.load(Ordering::Acquire)) };
            assert_eq!(prev(&arg), 0x1234_5678_9ABC);
            self.put(g.force_type_idx, &41u32.to_le_bytes());
            let clear: extern "win64" fn() -> u32 =
                unsafe { std::mem::transmute(super::ORIG_CLEAR_WEATHER_PERSIST.load(Ordering::Acquire)) };
            assert_eq!(clear(), 41);
        }
        /// Runs `what` while other threads keep calling the functions.
        fn while_it_runs<T>(&self, what: impl FnOnce() -> T) -> T {
            let stop = std::sync::atomic::AtomicBool::new(false);
            std::thread::scope(|s| {
                for _ in 0..4 {
                    s.spawn(|| {
                        while !stop.load(Ordering::Acquire) {
                            self.call();
                        }
                    });
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
                let done = what();
                std::thread::sleep(std::time::Duration::from_millis(200));
                stop.store(true, Ordering::Release);
                done
            })
        }
        /// Hooks the weather update as VODKA's loader does, with a page nearby.
        fn vodka_rain_fix(&self) {
            let f = crate::hooks::WEATHER.update_dynamic;
            let (at, relay) = (self.0 + f.rva, 0x0A00_0000usize);
            let mut code = super::JUMP.to_vec();
            code.extend((vodka_hook as *const () as usize).to_le_bytes());
            code.extend(f.entry);
            code.extend(super::JUMP);
            code.extend((at + f.entry.len()).to_le_bytes());
            self.put(relay, &code);
            VODKA_ORIGINAL.store(self.0 + relay + 14, Ordering::Release);
            let mut jump = vec![0xE9];
            jump.extend(((self.0 + relay) as i64 - (at + 5) as i64).to_le_bytes()[..4].iter());
            self.put(f.rva, &jump);
        }
    }

    static VODKA_ORIGINAL: AtomicUsize = AtomicUsize::new(0);
    static VODKA_CALLS: AtomicUsize = AtomicUsize::new(0);
    /// The hold timer as VODKA's hook finds it after the original: ours has run.
    static VODKA_SAW: AtomicUsize = AtomicUsize::new(0);

    extern "system" fn vodka_hook() {
        let orig: extern "system" fn() = unsafe { std::mem::transmute(VODKA_ORIGINAL.load(Ordering::Acquire)) };
        orig();
        VODKA_CALLS.fetch_add(1, Ordering::AcqRel);
        if crate::weather::ORIG_UPDATE_DYNAMIC.load(Ordering::Acquire) != 0 {
            VODKA_SAW.fetch_add(1, Ordering::AcqRel);
        }
    }

    const LAUNCHER: Option<&str> = Some("launcher.exe");

    fn launchers(_: usize) -> Option<String> {
        LAUNCHER.map(str::to_owned)
    }

    /// The launcher's weather fix, as its loader puts it in: for each of its hooks a jump to a page nearby, which holds
    /// the relay, the first instructions and the jump back. The hooks are in that page here as well: each counts its
    /// calls and goes on to the original.
    struct Launcher(usize);

    impl Launcher {
        const SLOT: usize = 48;
        const HOOKS: usize = 0x800;
        /// Where in the title the calls are counted.
        const CALLS: usize = 0x0A10_0000;

        fn new(title: &Title, of: &[usize]) -> Self {
            use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc};
            let page = (1..0x1000)
                .map(|k| unsafe { VirtualAlloc((title.0 - k * 0x1_0000) as *const _, 0x1000, MEM_RESERVE | MEM_COMMIT, PAGE_EXECUTE_READWRITE) } as usize)
                .find(|&at| at != 0)
                .unwrap();
            // From the end of an instruction or a field to where it aims.
            let far = |to: usize, from: usize| i32::try_from(to as i64 - from as i64).unwrap().to_le_bytes();
            let put = |at: usize, code: &[u8]| unsafe { std::ptr::copy_nonoverlapping(code.as_ptr(), at as *mut u8, code.len()) };
            for &i in of {
                let f = ten()[i];
                let (at, relay, hook) = (title.0 + f.rva, page + i * Self::SLOT, page + Self::HOOKS + i * 32);
                let first = relay + 14;
                // lock inc qword [its count]; jmp [the first instructions]
                let count = far(title.0 + Self::CALLS + i * 8, hook + 8);
                put(hook, &[&[0xF0, 0x48, 0xFF, 0x05], &count[..], &super::JUMP, &first.to_le_bytes()].concat());
                let mut entry = f.entry.to_vec();
                for &d in f.rip_relative {
                    let aimed = (at + d + 4).wrapping_add_signed(i32::from_le_bytes(entry[d..d + 4].try_into().unwrap()) as isize);
                    entry[d..d + 4].copy_from_slice(&far(aimed, first + d + 4));
                }
                put(relay, &[&super::JUMP[..], &hook.to_le_bytes(), &entry, &super::JUMP, &(at + entry.len()).to_le_bytes()].concat());
                put(at, &[&[0xE9], &far(relay, at + 5)[..], &[0xCC; 4][..entry.len() - 5]].concat());
            }
            let patch = crate::hooks::WEATHER.overtime_persist_patch;
            title.put(patch.rva, patch.new);
            Self(page)
        }
        /// Where the one below has how far to jump if the launcher's fix is off, and whether that is on.
        const IF_OFF: usize = 0xF00 + super::JUMP_IF_OFF;
        const IS_ON: usize = 0xFF0;

        /// All ten as a finished program has them built in, and the overtime patch, with the fix on or not.
        fn built_in(title: &Title, on: bool) -> Self {
            let it = Self::new(title, &[]);
            let page = it.0;
            let far = |to: usize, from: usize| i32::try_from(to as i64 - from as i64).unwrap().to_le_bytes();
            let put = |at: usize, code: &[u8]| unsafe { std::ptr::copy_nonoverlapping(code.as_ptr(), at as *mut u8, code.len()) };
            for (i, f) in ten().iter().enumerate() {
                let (at, cell, relay, first, hook) = (title.0 + f.rva, page + 0x40 + i * 8, page + 0x100 + i * 16, page + 0x300 + i * 24, page + Self::HOOKS + i * 32);
                put(hook, &[&[0xF0, 0x48, 0xFF, 0x05], &far(title.0 + Self::CALLS + i * 8, hook + 8)[..], &super::JUMP, &first.to_le_bytes()].concat());
                put(cell, &hook.to_le_bytes());
                put(relay, &[&[0xFF, 0x25], &far(cell, relay + 6)[..]].concat());
                let mut entry = f.entry.to_vec();
                for &d in f.rip_relative {
                    let aimed = (at + d + 4).wrapping_add_signed(i32::from_le_bytes(entry[d..d + 4].try_into().unwrap()) as isize);
                    entry[d..d + 4].copy_from_slice(&far(aimed, first + d + 4));
                }
                put(first, &[&entry[..], &[0xE9], &far(at + entry.len(), first + entry.len() + 5)].concat());
                put(at, &[&[0xE9], &far(relay, at + 5)[..]].concat());
            }
            let (site, sets) = (title.0 + crate::hooks::WEATHER.overtime_persist_patch.rva, page + 0xF00);
            put(page + Self::IS_ON, &[u8::from(on)]);
            put(sets, &[&[0x9C, 0x80, 0x3D], &far(page + Self::IS_ON, sets + 8)[..], &[0, 0x41, 0xB0, 1, 0x74, 3, 0x41, 0x88, 0xD8, 0x9D, 0xE9], &far(site, sets + 22)].concat());
            put(site, &[&[0x90, 0x90, 0x90, 0xE8], &far(sets, site + 8)[..]].concat());
            it
        }
        fn bytes(&self) -> Vec<u8> {
            unsafe { std::slice::from_raw_parts(self.0 as *const u8, 0x1000) }.to_vec()
        }
        fn file_of(&self, at: usize) -> Option<String> {
            (self.0..self.0 + 0x1000).contains(&at).then(|| launchers(at)).flatten()
        }
        fn calls(&self, title: &Title) -> Vec<usize> {
            title.bytes(Self::CALLS, 80).chunks(8).map(|n| usize::from_le_bytes(n.try_into().unwrap())).collect()
        }
    }

    /// Installs while other threads keep running the functions, then
    /// calls everything through the hooks.
    fn goes_in(beside: bool) {
        let w = &crate::hooks::WEATHER;
        let title = Title::new();
        if beside {
            title.vodka_rain_fix();
        }
        // Its rain fix alone can be in any file.
        let of = |at: usize| if beside { None } else { launchers(at) };
        assert_eq!(title.while_it_runs(|| unsafe { super::install(w, title.0, LAUNCHER, &of) }), Ok(()));
        assert_eq!(title.bytes(w.overtime_persist_patch.rva, 3), w.overtime_persist_patch.new);
        for f in ten() {
            assert_eq!(title.bytes(f.rva, 1), [0xE9], "{:#x}", f.rva);
        }
        title.originals_work();
        let (calls, saw) = (VODKA_CALLS.load(Ordering::Acquire), VODKA_SAW.load(Ordering::Acquire));
        for _ in 0..10 {
            title.update();
        }
        assert_eq!(VODKA_CALLS.load(Ordering::Acquire) - calls, if beside { 10 } else { 0 }, "VODKA's rain fix keeps running");
        assert_eq!(VODKA_SAW.load(Ordering::Acquire) - saw, if beside { 10 } else { 0 });
        is_not_taken_for_the_launchers(&title);
    }

    /// A second one of this mod finds them taken and changes nothing: by how they are hooked, wherever the hooks are.
    fn is_not_taken_for_the_launchers(title: &Title) {
        let before = title.sites();
        assert_eq!(unsafe { super::install(&crate::hooks::WEATHER, title.0, LAUNCHER, &launchers) }, Err(super::Problem::Taken));
        assert_eq!(title.sites(), before);
    }

    /// With the launcher's fix on, or one that has only some of its hooks, in this file; or with one that is built in, on or
    /// not (`built_in`).
    fn takes_over(of: &[usize], file: &str, built_in: Option<bool>) {
        let title = Title::new();
        let launcher = built_in.map_or_else(|| Launcher::new(&title, of), |on| Launcher::built_in(&title, on));
        let mut page = launcher.bytes();
        if built_in.is_some() {
            page[Launcher::IF_OFF] = 0;
        }
        let files = |at| launcher.file_of(at).map(|_| file.to_owned());
        let done = title.while_it_runs(|| unsafe { super::install(&crate::hooks::WEATHER, title.0, LAUNCHER, &files) });
        assert_eq!(done, Ok(()));
        // Its hooks were called, and none is any more: each function leads to ours.
        let calls = launcher.calls(&title);
        assert!(of.iter().all(|&i| i == 5 || calls[i] > 0), "{calls:?}");
        title.call();
        assert_eq!(launcher.calls(&title), calls);
        let ours = [
            super::hook_clear_weather_persist as *const () as usize,
            super::hook_reset_weather_overrides as *const () as usize,
            super::hook_find_weather_in_season as *const () as usize,
            super::hook_handoff_to_dynamic as *const () as usize,
            super::hook_eval_offset_hours as *const () as usize,
            super::hook_get_prev_day_pattern as *const () as usize,
            super::hook_update_dynamic as *const () as usize,
            super::hook_update_overtime as *const () as usize,
            super::hook_weather_clock_save as *const () as usize,
            super::hook_weather_clock_load as *const () as usize,
        ];
        assert_eq!(ten().map(|f| unsafe { super::leads_to(title.0 + f.rva) }), ours);
        // What the launcher keeps is as it was: ours goes through it.
        assert!(launcher.bytes() == page);
        title.originals_work();
        assert_eq!(launcher.calls(&title), calls);
        is_not_taken_for_the_launchers(&title);
    }

    // Each needs a process of its own (one title per process): run by name.
    #[test]
    #[ignore]
    fn installs_alone_with_its_own_rain_fix() {
        goes_in(false);
    }

    #[test]
    #[ignore]
    fn installs_beside_vodkas_rain_fix() {
        goes_in(true);
    }

    #[test]
    #[ignore]
    fn takes_the_place_of_the_launchers_fix() {
        takes_over(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9], "launcher.exe", None);
    }

    #[test]
    #[ignore]
    fn takes_the_place_of_the_fix_in_the_launchers_library() {
        takes_over(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9], "launcher_native.dll", None);
    }

    #[test]
    #[ignore]
    fn takes_the_place_of_a_fix_that_is_built_in() {
        takes_over(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9], "launcher_runtime.dll", Some(true));
    }

    #[test]
    #[ignore]
    fn takes_the_place_of_a_fix_that_is_built_in_and_off() {
        takes_over(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9], "launcher_runtime.dll", Some(false));
    }

    #[test]
    #[ignore]
    fn takes_the_place_of_a_smaller_one() {
        takes_over(&[0, 5, 6], "Launcher.exe", None);
    }

    /// The launcher's fix is on as before, whole, when ours cannot go in.
    #[test]
    #[ignore]
    fn a_failure_in_the_middle_leaves_the_launchers_fix_on() {
        let w = &crate::hooks::WEATHER;
        let title = Title::new();
        let launcher = Launcher::new(&title, &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
        // MinHook makes no second hook in one place, and this one is among the last.
        unsafe { crate::loader::create(title.0 + w.weather_clock_save.rva, vodka_hook as *const () as usize) }.unwrap();
        let (before, page) = (title.sites(), launcher.bytes());
        let done = title.while_it_runs(|| unsafe { super::install(w, title.0, LAUNCHER, &|at| launcher.file_of(at)) });
        assert_eq!(done, Err(super::Problem::Failed));
        assert!(title.sites() == before && launcher.bytes() == page);
        let calls = launcher.calls(&title);
        title.call();
        assert_eq!(launcher.calls(&title), calls.iter().enumerate().map(|(i, n)| n + usize::from(i != 5)).collect::<Vec<_>>());
    }

    #[test]
    fn another_build_or_fix_is_left_alone() {
        let w = &crate::hooks::WEATHER;
        let refused = |title: &Title, launcher: Option<&str>, file_of: &dyn Fn(usize) -> Option<String>, why: super::Problem| {
            let before = title.sites();
            assert_eq!(unsafe { super::install(w, title.0, launcher, file_of) }, Err(why));
            assert_eq!(title.sites(), before);
        };
        let title = Title::new();
        title.put(w.handoff_to_dynamic.rva, &[0x90; 7]);
        refused(&title, LAUNCHER, &launchers, super::Problem::OtherBuild);
        let title = Title::new();
        title.vodka_rain_fix();
        title.put(w.update_overtime.rva, &[0xE9, 0, 0, 0, 0]);
        refused(&title, LAUNCHER, &launchers, super::Problem::Taken);
        // An update hook of another shape than VODKA's: not guessed at.
        let title = Title::new();
        title.put(w.update_dynamic.rva, &[0xE9, 0, 1, 0, 0]);
        refused(&title, LAUNCHER, &launchers, super::Problem::Taken);

        // The launcher's own, but one of its hooks is in another file or in none, or nobody knows which is the launcher's.
        let title = Title::new();
        let launcher = Launcher::new(&title, &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
        for one in [super::UPDATE, 9].map(|i| launcher.0 + Launcher::HOOKS + i * 32) {
            refused(&title, LAUNCHER, &|at| if at == one { Some("other.asi".to_owned()) } else { launcher.file_of(at) }, super::Problem::Taken);
            assert_eq!(super::taken_by().as_deref(), Some("other.asi"));
            refused(&title, LAUNCHER, &|at| launcher.file_of(at).filter(|_| at != one), super::Problem::Taken);
            assert_eq!(super::taken_by(), None);
        }
        refused(&title, None, &|at| launcher.file_of(at), super::Problem::Taken);
        // One byte of one of them is not as the loader has it: the way to the relay, the relay, an instruction, how far a
        // load reaches, the way back.
        let relay = launcher.0 + 5 * Launcher::SLOT;
        for other in [title.0 + w.get_prev_day_pattern.rva + 1, relay, relay + 14, relay + 14 + 5, relay + 14 + 9, relay + 14 + 9 + 6] {
            let flip = || unsafe { *(other as *mut u8) ^= 1 };
            flip();
            refused(&title, LAUNCHER, &|at| launcher.file_of(at), super::Problem::Taken);
            flip();
        }
        // Built in, but one byte is not as it should be: the relay, the first instructions, the way back, and what sets the
        // register at the overtime patch.
        let title = Title::new();
        let launcher = Launcher::built_in(&title, true);
        let first = launcher.0 + 0x300 + 5 * 24;
        for (other, why) in [(launcher.0 + 0x100 + 5 * 16, super::Problem::Taken), (first + 1, super::Problem::Taken), (first + 6, super::Problem::Taken), (first + 9 + 1, super::Problem::Taken), (launcher.0 + 0xF00 + 9, super::Problem::OtherBuild), (title.0 + w.overtime_persist_patch.rva, super::Problem::OtherBuild)] {
            let flip = || unsafe { *(other as *mut u8) ^= 1 };
            flip();
            refused(&title, LAUNCHER, &|at| launcher.file_of(at), why);
            flip();
        }
        refused(&title, LAUNCHER, &|_| Some("other.asi".to_owned()), super::Problem::Taken);
        let title = Title::new();
        let _launcher = Launcher::new(&title, &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
        // Another mod has one of them, through MinHook as well.
        let at = title.0 + w.update_overtime.rva;
        title.put(w.update_overtime.rva, w.update_overtime.entry);
        unsafe { crate::loader::create(at, vodka_hook as *const () as usize).and_then(|_| crate::loader::enable(&[at])) }.unwrap();
        assert_eq!(unsafe { super::leads_to(at) }, vodka_hook as *const () as usize);
        refused(&title, LAUNCHER, &launchers, super::Problem::Taken);
        assert!(super::AT.get().is_none());
    }
}
