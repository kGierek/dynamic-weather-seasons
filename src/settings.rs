//! The menu's choices: set by the menu on ViceHook's script thread, read by the
//! weather code on the title's own threads, kept in `DynamicWeatherSeasons.ini`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicI8, AtomicI32, AtomicU8, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

pub(crate) struct Choice {
    pub key: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub choices: &'static [&'static str],
    pub default: u8,
}

const fn choice(key: &'static str, label: &'static str, choices: &'static [&'static str], default: u8, help: &'static str) -> Choice {
    Choice { key, label, help, choices, default }
}

const SWITCH: &[&str] = &["off", "on"];
/// How much of the weather is of a kind: the game's, or this part of it.
const SHARE: &[&str] = &["default", "0%", "10%", "25%", "50%", "75%", "100%"];
const SHARE_LESS: &[&str] = &["default", "less", "0%", "10%", "25%", "50%", "75%", "100%"];
/// How often in 100 a weather brings snow.
const SNOW_SHARE: &[&str] = &["0%", "5%", "10%", "15%", "25%", "35%", "50%", "75%", "100%"];
const TIMES: &[&str] = &["50%", "75%", "100%", "125%", "150%", "175%", "200%", "250%", "300%", "400%"];

pub(crate) const MODE: usize = 0;
pub(crate) const DAYS: usize = 1;
pub(crate) const CHANCE: usize = 2;
pub(crate) const RAIN_LENGTH: usize = 3;
pub(crate) const HURRICANES: usize = 4;
pub(crate) const FOG: usize = 5;
pub(crate) const CLOUDS: usize = 6;
pub(crate) const RAIN_WHERE: usize = 7;
pub(crate) const DAY: usize = 8;
pub(crate) const NIGHT: usize = 9;
pub(crate) const RAIN_FIX: usize = 10;

pub(crate) const SIZE: usize = 11;
pub(crate) const PLACE: usize = 12;
pub(crate) const OPACITY: usize = 13;

pub(crate) const COLOURS: usize = 14;

pub(crate) const RAIN: usize = 15;
pub(crate) const STORMS: usize = 16;
pub(crate) const LANGUAGE: usize = 17;
/// When a new season is drawn out of turn.
pub(crate) const AFTER: usize = 18;
/// The clock under the menu's title: off, in game, real, both.
pub(crate) const CLOCK: usize = 19;
/// Florida overhaul: how much the dry seasons rain, against the mod's own.
pub(crate) const DRY_RAIN: usize = 20;
/// Falling snow: off, winter only, every season.
pub(crate) const SNOW: usize = 21;
/// How often a dry or cloudy weather brings snow.
pub(crate) const SNOW_DRY: usize = 22;
/// How often a rain is snow instead.
pub(crate) const SNOW_RAIN: usize = 23;
pub(crate) const CHRISTMAS: usize = 24;
pub(crate) const SNOW_MISSIONS: usize = 25;
/// The weathers of their own season only, or of every season.
pub(crate) const WEATHERS_FROM: usize = 26;
/// The missions' own weathers in free roam too.
pub(crate) const MISSIONS: usize = 27;
/// Native snow: white ground all the snow season.
pub(crate) const SNOW_GROUND: usize = 28;

pub(crate) const CHOICES: [Choice; 29] = [
    choice("season_mode", "Season mode", &["vanilla seasons", "florida overhaul", "random seasons"], 1,
        "Vanilla: as the game. Florida: one after another, any weather, rain rarer in winter. Random: any season."),
    choice("season_length", "Season length", &["1 day", "2 days", "3 days", "5 days", "7 days"], 1,
        "In-game days each season lasts. Drawn at 06:00."),
    choice("rain_chance", "Rainy season chance",
        &["default", "0%", "10%", "20%", "30%", "40%", "50%", "60%", "70%", "80%", "90%", "100%"], 0,
        "The chance that a new season is Summer 2 or Autumn 1."),
    choice("rain_length", "Rain length", &["x1", "x1.5", "x2", "x3"], 0, "Once rain comes, it lasts this many times longer."),
    choice("hurricanes", "Hurricanes", &["off", "rare", "10%", "25%", "50%", "75%", "100%"], 1,
        "Rare: Summer 2 and Autumn 1. %: chance a day, any season."),
    choice("fog", "Fog", SHARE_LESS, 0, "Default: not changed. Over 100% in total is shared out."),
    choice("clouds", "Cloudy", SHARE_LESS, 0, "Default: not changed. Over 100% in total is shared out."),
    choice("rain_where", "Rain % applies in", &["all seasons", "rainy seasons only"], 0,
        "Rainy: Summer 2, Autumn 1. The others keep their rain."),
    choice("day_length", "Day length", TIMES, 2, "How long 06:00 to 20:00 lasts. 50%: twice as fast."),
    choice("night_length", "Night length", TIMES, 2, "How long 20:00 to 06:00 lasts. 50%: twice as fast."),
    choice("rain_fix", "Rain fix", SWITCH, 1, "Wet weather that only had clouds really rains."),
    choice("menu_size", "Size", &["70%", "80%", "90%", "100%", "110%", "120%", "130%"], 3, "How big this menu is."),
    choice("menu_place", "Place", &["top left", "bottom left", "middle", "top right", "bottom right"], 0, "Where this menu is on the screen."),
    choice("menu_opacity", "Background", &["40%", "60%", "75%", "90%", "100%"], 3, "How solid the menu's background is."),
    choice("menu_colours", "Colours", &["vice city", "sunset", "ocean", "palm", "plain"], 0, "The menu's colours."),
    choice("rain", "Rain", SHARE, 0, "Default: not changed. Over 100% in total is shared out."),
    choice("storms", "Thunderstorms", SHARE, 0, "Default: not changed. Over 100% in total is shared out."),
    choice("menu_language", "Language", crate::lang::CODES, 0, "The menu's language. Auto: as Windows."),
    choice("new_season_after", "New season after", &["restart", "every load", "its days only"], 2, "Its days only: the season lasts through restarts and loads."),
    choice("menu_clock", "Clock", &["off", "game", "real life", "both"], 1, "Time under the menu's title: in game, on your PC, or both."),
    choice("dry_season_rain", "Dry season rain", &["0%", "50%", "100%", "150%", "200%", "300%"], 2,
        "Florida overhaul: rain outside the rainy seasons. 100%: winter 5%, spring 7-10%, summer 15% of the time."),
    choice("falling_snow", "Falling snow", &["off", "winter only", "every season"], 0,
        "The game's white flakes. Winter: Winter 1 and 2."),
    choice("snow_in_dry_weather", "Snow in dry weather", SNOW_SHARE, 0, "How often a dry or cloudy weather brings snow. 0%: never."),
    choice("snow_instead_of_rain", "Snow instead of rain", SNOW_SHARE, 8,
        "How often a rain is snow instead: no rain falls or sounds, only drops stay on the ground."),
    choice("white_christmas", "White Christmas", SWITCH, 0, "The real 24 to 26 December (your PC's date): snow all day."),
    choice("snow_in_missions", "Snow in missions", SWITCH, 0, "Off: missions and cutscenes keep their own weather."),
    choice("weathers_from", "Weathers from", &["their season", "every season"], 1,
        "Their season: as the game. Every season: any season's weathers, any time, but no snow or hurricanes."),
    choice("mission_weathers", "Mission weathers", SWITCH, 0, "On: the missions' own weathers come in free roam too. Pick them below."),
    choice("snow_on_the_ground", "Snow on the ground", SWITCH, 1,
        "White ground all the snow season, rain or not. It shows after about half a minute."),
];

static VALUES: [AtomicU8; CHOICES.len()] = {
    let mut v = [const { AtomicU8::new(0) }; CHOICES.len()];
    let mut i = 0;
    while i < CHOICES.len() {
        v[i] = AtomicU8::new(CHOICES[i].default);
        i += 1;
    }
    v
};
/// How often a season comes: as the season mode has it, never, or this often.
pub(crate) const SEASON_CHANCES: [&str; 7] = ["on", "off", "10%", "25%", "50%", "75%", "100%"];
const SEASON_OFF: u8 = 1;
/// By rank, which of [`SEASON_CHANCES`].
static SEASONS: [AtomicU8; 8] = [const { AtomicU8::new(0) }; 8];
static SHUFFLES: AtomicU8 = AtomicU8::new(0);
static NEXT_SEASON: AtomicI8 = AtomicI8::new(-1);
/// The previewed kind's hash, with bit 32 set (0: off). Not kept.
static PREVIEW: AtomicU64 = AtomicU64::new(0);
static KINDS: Mutex<Vec<(u32, Option<&'static str>)>> = Mutex::new(Vec::new());
static WORLD: Mutex<String> = Mutex::new(String::new());
/// The mission weathers switched off (their own name hashes), kept in the ini.
static MISSIONS_OFF: Mutex<Vec<u32>> = Mutex::new(Vec::new());
/// The kinds of weather that never bring snow (their hashes), kept in the ini.
static SNOW_KINDS_OFF: Mutex<Vec<u32>> = Mutex::new(Vec::new());
/// The mission weathers that never have snow (own name hashes), kept in the ini.
static SNOW_MISSIONS_OFF: Mutex<Vec<u32>> = Mutex::new(Vec::new());
/// The kinds of weather for the snow lists: hash, name, wet.
static SNOW_KINDS: Mutex<Vec<(u32, String, bool)>> = Mutex::new(Vec::new());
/// The weather type the preview holds (-1: none). Not kept.
static PREVIEW_TYPE: AtomicI32 = AtomicI32::new(-1);
/// Every weather type with its name, for the preview.
static TYPE_NAMES: Mutex<Vec<(usize, String)>> = Mutex::new(Vec::new());
/// The mission weathers: own name hash and name.
static MISSION_LIST: Mutex<Vec<(u32, String)>> = Mutex::new(Vec::new());
/// After a sleep through the night, how long after the clock jumps the season
/// and the new weather show (the dark moment as he wakes), in ms. In the ini as
/// `sleep_delay_seconds`.
pub(crate) const SLEEP_DELAY_DEFAULT_MS: u32 = 3940;
pub(crate) const SLEEP_DELAY_MAX_MS: u32 = 20_000;
static SLEEP_DELAY_MS: AtomicU32 = AtomicU32::new(SLEEP_DELAY_DEFAULT_MS);

pub(crate) fn sleep_delay_ms() -> u32 {
    SLEEP_DELAY_MS.load(Relaxed)
}

pub(crate) fn value(i: usize) -> u8 {
    VALUES[i].load(Relaxed)
}

/// Back to the default; whether that changed it.
pub(crate) fn to_default(i: usize) -> bool {
    VALUES[i].swap(CHOICES[i].default, Relaxed) != CHOICES[i].default
}

/// Everything as on the first start.
pub(crate) fn reset() {
    (0..CHOICES.len()).for_each(|i| {
        to_default(i);
    });
    SEASONS.iter().for_each(|s| s.store(0, Relaxed));
    SLEEP_DELAY_MS.store(SLEEP_DELAY_DEFAULT_MS, Relaxed);
    set_preview_kind(None);
    set_preview_type(None);
    for off in [&MISSIONS_OFF, &SNOW_KINDS_OFF, &SNOW_MISSIONS_OFF] {
        lock(off).clear();
    }
    let (key, pad) = crate::inputs::defaults();
    crate::inputs::set_key(key);
    crate::inputs::set_pad(pad);
}

/// The menu's size, as a factor.
pub(crate) fn menu_size() -> f32 {
    0.7 + 0.1 * f32::from(value(SIZE))
}

/// The menu background's alpha, 0 to 255.
pub(crate) fn menu_alpha() -> u32 {
    [102, 153, 191, 230, 255][usize::from(value(OPACITY)).min(4)]
}

pub(crate) fn step(i: usize, by: i32) {
    let n = CHOICES[i].choices.len() as i32;
    VALUES[i].store((i32::from(value(i)) + by).rem_euclid(n) as u8, Relaxed);
}

// ---- What the weather code reads ------------------------------------------

pub(crate) fn weather_seasons() -> Option<u8> {
    Some(value(MODE) + 1)
}

pub(crate) fn season_days() -> Option<i32> {
    Some([1, 2, 3, 5, 7][usize::from(value(DAYS)).min(4)])
}

pub(crate) fn rain_chance() -> Option<f32> {
    match value(CHANCE) {
        0 => None,
        v => Some(f32::from(v - 1) / 10.0),
    }
}

pub(crate) fn rain_length() -> f32 {
    [1.0, 1.5, 2.0, 3.0][usize::from(value(RAIN_LENGTH)).min(3)]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hurricanes {
    Off,
    /// A few days of the wet season.
    Rare,
    /// This many days in 100, in any season.
    Chance(u32),
}

pub(crate) fn hurricanes() -> Hurricanes {
    match value(HURRICANES) {
        0 => Hurricanes::Off,
        1 => Hurricanes::Rare,
        v => Hurricanes::Chance([10, 25, 50, 75, 100][usize::from(v - 2).min(4)]),
    }
}

/// The season of the last session goes on.
pub(crate) fn keep_season() -> bool {
    value(AFTER) == 2
}

/// Each load draws a new season.
pub(crate) fn season_by_load() -> bool {
    value(AFTER) == 1
}

pub(crate) fn rain_fix() -> bool {
    value(RAIN_FIX) == 1
}

/// What the weather types are to be like; the default leaves them to the game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Types {
    /// Parts in 100 of the weather (`None`: the game's).
    pub storms: Option<u32>,
    pub rain: Option<u32>,
    pub fog: Option<u32>,
    pub clouds: Option<u32>,
    /// About half of the game's own.
    pub less_fog: bool,
    pub less_clouds: bool,
    /// `rain` is for the wet season only.
    pub rain_wet_season: bool,
    /// Florida overhaul: every season can rain and storm (`florida_shares`),
    /// where the menu leaves rain or storms at the game's.
    pub florida: bool,
    /// Florida overhaul: the dry seasons' rain in percent of the mod's own
    /// (`None`: 100%).
    pub dry_rain: Option<u32>,
}

pub(crate) fn weather_types() -> Types {
    let share = |i: usize| CHOICES[i].choices[usize::from(value(i))].strip_suffix('%').and_then(|n| n.parse().ok());
    Types {
        storms: share(STORMS),
        rain: share(RAIN),
        fog: share(FOG),
        clouds: share(CLOUDS),
        less_fog: value(FOG) == 1,
        less_clouds: value(CLOUDS) == 1,
        // Without a share for rain it says nothing.
        rain_wet_season: value(RAIN_WHERE) == 1 && share(RAIN).is_some(),
        florida: value(MODE) == 1,
        dry_rain: share(DRY_RAIN).filter(|&p| p != 100),
    }
}

pub(crate) fn day_night_length() -> (f32, f32) {
    let get = |i| [0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0][usize::from(value(i)).min(9)];
    (get(DAY), get(NIGHT))
}

pub(crate) fn season_shuffles() -> u8 {
    SHUFFLES.load(Relaxed)
}

pub(crate) fn shuffle() {
    SHUFFLES.fetch_add(1, Relaxed);
}

/// The seasons (bit = rank) that may be drawn: never none.
pub(crate) fn seasons_allowed() -> u8 {
    (0..8).filter(|&r| season(r) != SEASON_OFF).fold(0, |m, r| m | 1 << r)
}

/// Which of [`SEASON_CHANCES`] season `rank` has.
pub(crate) fn season(rank: u8) -> u8 {
    SEASONS[usize::from(rank & 7)].load(Relaxed)
}

/// The seasons that come exactly this often, in 100 (`None`: as the mode has it).
pub(crate) fn season_shares() -> [Option<u32>; 8] {
    std::array::from_fn(|r| SEASON_CHANCES[usize::from(season(r as u8))].strip_suffix('%').and_then(|n| n.parse().ok()))
}

/// The next choice for a season; false when "off" was passed over, because it
/// is the last one on.
pub(crate) fn step_season(rank: u8, by: i32) -> bool {
    let n = SEASON_CHANCES.len() as i32;
    let step = |v: u8| (i32::from(v) + by).rem_euclid(n) as u8;
    let mut to = step(season(rank));
    let last = to == SEASON_OFF && seasons_allowed() & !(1 << rank) == 0;
    if last {
        to = step(to);
    }
    SEASONS[usize::from(rank & 7)].store(to, Relaxed);
    !last
}

/// Back to "on"; whether that changed it.
pub(crate) fn season_to_default(rank: u8) -> bool {
    SEASONS[usize::from(rank & 7)].swap(0, Relaxed) != 0
}

/// Falling snow as chosen.
pub(crate) fn snow() -> crate::snow::Choice {
    use crate::snow::{Choice, When};
    let share = |i: usize| CHOICES[i].choices[usize::from(value(i))].strip_suffix('%').and_then(|n| n.parse().ok()).unwrap_or(0);
    Choice {
        when: [When::Off, When::Winter, When::Always][usize::from(value(SNOW)).min(2)],
        dry: share(SNOW_DRY),
        rain: share(SNOW_RAIN),
        christmas: value(CHRISTMAS) == 1,
        missions: value(SNOW_MISSIONS) == 1,
    }
}

/// The weathers of every season can come in any season.
pub(crate) fn every_season() -> bool {
    value(WEATHERS_FROM) == 1
}

/// The missions' own weathers can come in free roam.
pub(crate) fn mission_weathers() -> bool {
    value(MISSIONS) == 1
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A list of what is switched off (by hash): ticks for the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ticks {
    /// The mission weathers in free roam.
    Missions,
    /// The kinds of weather that bring snow.
    SnowKinds,
    /// The mission weathers that have snow.
    SnowMissions,
}

fn off_list(t: Ticks) -> &'static Mutex<Vec<u32>> {
    match t {
        Ticks::Missions => &MISSIONS_OFF,
        Ticks::SnowKinds => &SNOW_KINDS_OFF,
        Ticks::SnowMissions => &SNOW_MISSIONS_OFF,
    }
}

/// Whether `hash` is ticked in list `t`.
pub(crate) fn ticked(t: Ticks, hash: u32) -> bool {
    !lock(off_list(t)).contains(&hash)
}

pub(crate) fn toggle(t: Ticks, hash: u32) {
    let mut off = lock(off_list(t));
    match off.iter().position(|&h| h == hash) {
        Some(i) => {
            off.remove(i);
        }
        None => off.push(hash),
    }
}

/// Back to ticked; whether that changed it.
pub(crate) fn tick_to_default(t: Ticks, hash: u32) -> bool {
    let mut off = lock(off_list(t));
    let was = off.len();
    off.retain(|&h| h != hash);
    off.len() != was
}

/// How many of list `t` are switched off.
pub(crate) fn off_count(t: Ticks) -> usize {
    lock(off_list(t)).len()
}

/// Whether the mission weather `hash` (its own name hash) is ticked.
pub(crate) fn mission_on(hash: u32) -> bool {
    ticked(Ticks::Missions, hash)
}

/// The weather type the preview holds.
pub(crate) fn preview_type() -> Option<i32> {
    let v = PREVIEW_TYPE.load(Relaxed);
    (v >= 0).then_some(v)
}

pub(crate) fn set_preview_type(ty: Option<i32>) {
    PREVIEW_TYPE.store(ty.filter(|&t| t >= 0).unwrap_or(-1), Relaxed);
}

pub(crate) fn preview_kind() -> Option<u32> {
    let v = PREVIEW.load(Relaxed);
    (v != 0).then_some(v as u32)
}

pub(crate) fn set_preview_kind(kind: Option<u32>) {
    PREVIEW.store(kind.map_or(0, |k| u64::from(k) | 1 << 32), Relaxed);
}

// ---- What the weather code tells the menu ---------------------------------

pub(crate) fn set_kinds(kinds: Vec<(u32, Option<&'static str>)>) {
    *KINDS.lock().unwrap_or_else(|e| e.into_inner()) = kinds;
}

pub(crate) fn kinds() -> Vec<(u32, Option<&'static str>)> {
    KINDS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub(crate) fn set_type_names(names: Vec<(usize, String)>) {
    *lock(&TYPE_NAMES) = names;
}

pub(crate) fn type_names() -> Vec<(usize, String)> {
    lock(&TYPE_NAMES).clone()
}

pub(crate) fn type_name(ty: usize) -> Option<String> {
    lock(&TYPE_NAMES).iter().find(|t| t.0 == ty).map(|t| t.1.clone())
}

pub(crate) fn set_snow_kinds(list: Vec<(u32, String, bool)>) {
    *lock(&SNOW_KINDS) = list;
}

pub(crate) fn snow_kinds() -> Vec<(u32, String, bool)> {
    lock(&SNOW_KINDS).clone()
}

pub(crate) fn set_missions(list: Vec<(u32, String)>) {
    *lock(&MISSION_LIST) = list;
}

pub(crate) fn missions() -> Vec<(u32, String)> {
    lock(&MISSION_LIST).clone()
}

pub(crate) fn set_world_line(line: String) {
    *WORLD.lock().unwrap_or_else(|e| e.into_inner()) = line;
}

pub(crate) fn world_line() -> String {
    WORLD.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The season drawn that is still waiting for its moment.
pub(crate) fn set_next_season(rank: Option<i32>) {
    NEXT_SEASON.store(rank.and_then(|r| i8::try_from(r).ok()).unwrap_or(-1), Relaxed);
}

pub(crate) fn next_season() -> Option<usize> {
    usize::try_from(NEXT_SEASON.load(Relaxed)).ok().filter(|&r| r < 8)
}

// ---- The file -------------------------------------------------------------

static FILE: OnceLock<PathBuf> = OnceLock::new();

const HEAD: &str = "\
; Dynamic Weather & Seasons
; The menu writes this file. Change it here with the game closed.
;
; menu_key: F1 to F24, A to Z, 0 to 9, Num 0 to Num 9, Home, End, Insert, Delete,
;   Page Up, Page Down, Tab, Space, Pause..., a key code such as 0xDC, or off.
;   Your launcher may use some: VODKA F5 to F11, larp F5 to F10, VIctory F1 to F3 and F7 to F9, darner F1.
; menu_pad: buttons joined with +; hold the first ones, press the last one. Or off.
;   Up Down Left Right, Cross Circle Square Triangle, L1 R1 L2 R2 L3 R3,
;   Create Options Touchpad. Xbox: A B X Y, LB RB LT RT LS RS, View Menu.
;   Examples: R1 + Left, L2 + Square, Touchpad
; menu_language: auto (as Windows), en, fr, de, es, pt-BR, it, pl, cs, hu, uk, ru, tr, ar, zh-CN, ja, ko.
; mission_weathers_off: the mission weathers switched off in the menu (Weather types), by their hash.
; snow_weathers_off, snow_mission_weathers_off: the weathers with no snow (Snow), by their hash.
";

/// The text of the file for what is chosen now.
fn text() -> String {
    let mut out = HEAD.replace('\n', "\r\n");
    out.push_str(&format!("menu_key = {}\r\nmenu_pad = {}\r\n\r\n", crate::inputs::key().0, crate::inputs::pad().0));
    for (i, c) in CHOICES.iter().enumerate() {
        out.push_str(&format!("{} = {}\r\n", c.key, c.choices[usize::from(value(i))]));
    }
    for rank in 0..8 {
        out.push_str(&format!("{} = {}\r\n", season_key(rank), SEASON_CHANCES[usize::from(season(rank as u8))]));
    }
    out.push_str(&format!("sleep_delay_seconds = {:.2}\r\n", f64::from(sleep_delay_ms()) / 1000.0));
    for (key, t) in OFF_KEYS {
        let off: Vec<String> = lock(off_list(t)).iter().map(|h| format!("{h:#010x}")).collect();
        out.push_str(&format!("{key} = {}\r\n", off.join(", ")));
    }
    out
}

/// The ini's keys for the lists of what is switched off.
const OFF_KEYS: [(&str, Ticks); 3] =
    [("mission_weathers_off", Ticks::Missions), ("snow_weathers_off", Ticks::SnowKinds), ("snow_mission_weathers_off", Ticks::SnowMissions)];

/// `season_winter_1` and so on.
fn season_key(rank: usize) -> String {
    format!("season_{}", crate::sky::SEASONS[rank].to_ascii_lowercase().replace(' ', "_"))
}

/// Takes over what `text` chooses; anything unknown is left at its default.
fn read(text: &str) {
    SEASONS.iter().for_each(|s| s.store(0, Relaxed));
    SLEEP_DELAY_MS.store(SLEEP_DELAY_DEFAULT_MS, Relaxed);
    for (_, t) in OFF_KEYS {
        lock(off_list(t)).clear();
    }
    for line in text.lines().map(str::trim).filter(|l| !l.starts_with([';', '#'])) {
        let Some((key, val)) = line.split_once('=').map(|(k, v)| (k.trim(), v.trim())) else { continue };
        if key == "menu_key" || key == "menu_pad" {
            let ok = if key == "menu_key" { crate::inputs::set_key(val) } else { crate::inputs::set_pad(val) };
            if !ok {
                tracing::warn!("settings: {key} = {val} is not known; kept the default");
            }
        } else if let Some(i) = CHOICES.iter().position(|c| c.key == key) {
            // As versions before 0.4 wrote them.
            let val = match (i, val) {
                // As versions before 0.6 named the season modes.
                (MODE, "off" | "vanilla") => "vanilla seasons",
                (MODE, "random jumps") => "random seasons",
                (FOG | CLOUDS, "none") => "0%",
                (HURRICANES, "on") => "rare",
                (_, "vanilla" | "normal") => "default",
                _ => val,
            };
            if let Some(v) = CHOICES[i].choices.iter().position(|&c| c == val) {
                VALUES[i].store(v as u8, Relaxed);
            }
        } else if key == "sleep_delay_seconds" {
            match val.parse::<f64>() {
                Ok(s) if s.is_finite() => {
                    let ms = (s * 1000.0).round().clamp(0.0, f64::from(SLEEP_DELAY_MAX_MS));
                    SLEEP_DELAY_MS.store(ms as u32, Relaxed);
                }
                _ => tracing::warn!("settings: {key} = {val} is not a number of seconds; kept the default"),
            }
        } else if let Some(&(_, t)) = OFF_KEYS.iter().find(|k| k.0 == key) {
            let hashes = val.split(',').map(str::trim).filter(|v| !v.is_empty());
            let mut off = lock(off_list(t));
            for v in hashes {
                match u32::from_str_radix(v.trim_start_matches("0x").trim_start_matches("0X"), 16) {
                    Ok(h) if !off.contains(&h) => off.push(h),
                    Ok(_) => {}
                    Err(_) => tracing::warn!("settings: {key}: {v} is not a weather's hash; left out"),
                }
            }
        } else if let Some(rank) = (0..8).find(|&r| season_key(r) == key)
            && let Some(v) = SEASON_CHANCES.iter().position(|&c| c == val)
        {
            SEASONS[rank].store(v as u8, Relaxed);
        }
    }
    if seasons_allowed() == 0 {
        SEASONS.iter().for_each(|s| s.store(0, Relaxed));
    }
}

/// Reads `path`, or the test versions' `.cfg` beside it when there is none yet.
pub(crate) fn load(path: PathBuf) {
    let old = path.with_extension("cfg");
    let from = if !path.exists() && old.exists() { &old } else { &path };
    match std::fs::read(from) {
        Ok(bytes) => read(&String::from_utf8_lossy(&bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => tracing::warn!("settings: {} not read: {e}", path.display()),
    }
    let first = !path.exists();
    let _ = FILE.set(path);
    if first {
        // There from the start, for whoever wants another key.
        save();
    }
}

/// Written beside and moved over, so a crash never leaves half a file.
pub(crate) fn save() {
    let Some(path) = FILE.get() else { return };
    let tmp = path.with_extension("ini.tmp");
    if let Err(e) = std::fs::write(&tmp, text()).and_then(|()| std::fs::rename(&tmp, path)) {
        tracing::warn!("settings: not saved: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_gives_back_what_was_chosen() {
        read("");
        step(DAYS, 2);
        step(CHANCE, -1);
        assert!(step_season(3, 1) && step_season(5, 1));
        let kept = text();
        assert!(kept.contains("season_spring_2 = off\r\n") && kept.contains("season_winter_1 = on\r\n"), "{kept}");
        step(DAYS, 1);
        read("season_length = nonsense\r\njunk\r\n= \r\n");
        assert_eq!(seasons_allowed(), 0xFF);
        read(&kept);
        assert_eq!((season_days(), rain_chance(), seasons_allowed()), (Some(5), Some(1.0), !0b10_1000));
        // The last season cannot go.
        read("");
        assert_eq!((0..8).filter(|&r| step_season(r, 1)).count(), 7);
        assert_eq!((seasons_allowed(), season_shares()[7]), (1 << 7, Some(10)), "off is passed over");
        assert!(season_to_default(0) && !season_to_default(0), "and one comes back");
        assert!(step_season(7, -1) && seasons_allowed() == 1);
        read("season_summer_2 = 75%\r\nseason_autumn_1 = 25%\r\nseason_winter_1 = off\r\nseason_winter_2 = 33%\r\n");
        assert_eq!(season_shares(), [None, None, None, None, None, Some(75), Some(25), None]);
        assert_eq!(seasons_allowed(), 0xFE);
        assert!(text().contains("season_summer_2 = 75%\r\n"));
        read("menu_key = k\r\nmenu_pad = lt + Square\r\n; menu_key = F5\r\n");
        assert!(text().contains("menu_key = k\r\nmenu_pad = lt + Square\r\n"));
        read("menu_key = nonsense\r\nday_length = 50%\r\n");
        assert_eq!((crate::inputs::key().1, day_night_length()), (0x4B, (0.5, 1.0)));
        // The Florida overhaul (the default mode) says so in the weather types.
        let fl = |t: Types| Types { florida: value(MODE) == 1, ..t };
        assert_eq!((hurricanes(), weather_types()), (Hurricanes::Rare, fl(Types::default())));
        read("hurricanes = on\r\nfog = none\r\nclouds = less\r\nrain = 25%\r\n");
        assert_eq!(hurricanes(), Hurricanes::Rare);
        assert_eq!(weather_types(), fl(Types { fog: Some(0), less_clouds: true, rain: Some(25), ..Types::default() }));
        assert!(text().contains("\r\nfog = 0%\r\n"));
        read("season_mode = vanilla\r\nwet_season_rain = all day\r\nrain_where = rainy seasons only\r\nrain_chance = normal\r\n");
        assert_eq!((value(MODE), value(RAIN_WHERE), weather_types()), (0, 1, Types { fog: Some(0), less_clouds: true, rain: Some(25), rain_wet_season: true, ..Types::default() }));
        read("rain = default\r\n");
        assert!(!weather_types().rain_wet_season);
        read("rain_where = all seasons\r\n");
        assert!(text().contains("season_mode = vanilla seasons\r\n") && text().contains("rain_chance = default\r\n") && !text().contains("= normal"));
        read("season_mode = random jumps\r\n");
        assert!(text().contains("season_mode = random seasons\r\n"));
        read("season_mode = off\r\n");
        assert_eq!(value(MODE), 0);
        read("hurricanes = 100%\r\nfog = 100%\r\nclouds = vanilla\r\nrain = vanilla\r\nstorms = 0%\r\n");
        assert_eq!(hurricanes(), Hurricanes::Chance(100));
        assert_eq!(weather_types(), fl(Types { fog: Some(100), storms: Some(0), ..Types::default() }));
        reset();
        let all_off: String = (0..8).map(|r| format!("{} = off\n", season_key(r))).collect();
        read(&all_off);
        assert_eq!(seasons_allowed(), 0xFF);
        for (i, c) in CHOICES.iter().enumerate() {
            assert!(usize::from(c.default) < c.choices.len() && usize::from(value(i)) < c.choices.len());
        }
        // The sleep delay (seconds in the file).
        read("sleep_delay_seconds = 2.75\r\n");
        assert_eq!(sleep_delay_ms(), 2750);
        assert!(text().contains("sleep_delay_seconds = 2.75\r\n"));
        read("sleep_delay_seconds = 99\r\n");
        assert_eq!(sleep_delay_ms(), SLEEP_DELAY_MAX_MS);
        read("sleep_delay_seconds = soon\r\n");
        assert_eq!(sleep_delay_ms(), SLEEP_DELAY_DEFAULT_MS);
        read("");
        assert_eq!(sleep_delay_ms(), SLEEP_DELAY_DEFAULT_MS);
        // Snow and the weather types.
        read("falling_snow = winter only\r\nsnow_instead_of_rain = 100%\r\nsnow_in_dry_weather = 50%\r\nwhite_christmas = on\r\n");
        let chosen = snow();
        assert_eq!((chosen.when, chosen.dry, chosen.rain, chosen.christmas, chosen.missions),
            (crate::snow::When::Winter, 50, 100, true, false));
        read("weathers_from = every season\r\nmission_weathers = on\r\nmission_weathers_off = 0x0000abcd, nonsense, 0x1234ABCD, 0xabcd\r\n");
        assert!(every_season() && mission_weathers() && !mission_on(0xABCD) && !mission_on(0x1234_ABCD) && mission_on(1));
        assert!(text().contains("mission_weathers_off = 0x0000abcd, 0x1234abcd\r\n"), "{}", text());
        toggle(Ticks::Missions, 0xABCD);
        assert!(mission_on(0xABCD) && !tick_to_default(Ticks::Missions, 0xABCD) && tick_to_default(Ticks::Missions, 0x1234_ABCD));
        assert!(text().contains("mission_weathers_off = \r\n"));
        // The snow's own lists, apart from it.
        read("snow_weathers_off = 0x54a69840\r\nsnow_mission_weathers_off = 0x0000beef\r\n");
        assert!(!ticked(Ticks::SnowKinds, 0x54A6_9840) && !ticked(Ticks::SnowMissions, 0xBEEF) && mission_on(0xBEEF));
        assert_eq!((off_count(Ticks::SnowKinds), off_count(Ticks::Missions)), (1, 0));
        assert!(text().contains("snow_weathers_off = 0x54a69840\r\nsnow_mission_weathers_off = 0x0000beef\r\n"));
        toggle(Ticks::Missions, 7);
        reset();
        assert!(mission_on(7) && ticked(Ticks::SnowKinds, 0x54A6_9840) && every_season() && snow().when == crate::snow::When::Off);
        assert_eq!((snow().dry, snow().rain), (15, 0), "the defaults");
    }
}
