//! The menu's choices: set by the menu on ViceHook's script thread, read by the
//! weather code on the title's own threads, kept in `DynamicWeatherSeasons.ini`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI8, AtomicU8, AtomicU64, Ordering::Relaxed};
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
const LESS: &[&str] = &["vanilla", "less", "none"];
const TIMES: &[&str] = &["50%", "75%", "100%", "125%", "150%", "175%", "200%", "250%", "300%", "400%"];

pub(crate) const MODE: usize = 0;
pub(crate) const DAYS: usize = 1;
pub(crate) const CHANCE: usize = 2;
pub(crate) const RAIN_LENGTH: usize = 3;
pub(crate) const HURRICANES: usize = 4;
pub(crate) const FOG: usize = 5;
pub(crate) const CLOUDS: usize = 6;
pub(crate) const WET: usize = 7;
pub(crate) const DAY: usize = 8;
pub(crate) const NIGHT: usize = 9;
pub(crate) const RAIN_FIX: usize = 10;

pub(crate) const SIZE: usize = 11;
pub(crate) const PLACE: usize = 12;
pub(crate) const OPACITY: usize = 13;

pub(crate) const COLOURS: usize = 14;

pub(crate) const CHOICES: [Choice; 15] = [
    choice("season_mode", "Season mode", &["vanilla", "florida overhaul", "random jumps"], 1,
        "Florida: month to month. Random: any. Vanilla: the story's."),
    choice("season_length", "Season length", &["1 day", "2 days", "3 days", "5 days", "7 days"], 1,
        "In-game days each season lasts. Drawn at 06:00."),
    choice("rain_chance", "Rainy season chance",
        &["normal", "0%", "10%", "20%", "30%", "40%", "50%", "60%", "70%", "80%", "90%", "100%"], 0,
        "The chance that a new season is Summer 2 or Autumn 1."),
    choice("rain_length", "Rain length", &["x1", "x1.5", "x2", "x3"], 0, "Once rain comes, it lasts this many times longer."),
    choice("hurricanes", "Hurricanes", SWITCH, 0, "Now and then a hurricane, only in Summer 2 and Autumn 1."),
    choice("fog", "Fog", LESS, 0, "Less: about half the days keep it. None: clear instead."),
    choice("clouds", "Clouds", LESS, 0, "Less: about half the days keep them. None: clear instead."),
    choice("wet_season_rain", "Wet season rain", &["vanilla", "more", "all day"], 0,
        "Only in Summer 2 and Autumn 1: dry spells turn to showers."),
    choice("day_length", "Day length", TIMES, 2, "How long 06:00 to 20:00 lasts. 50%: twice as fast."),
    choice("night_length", "Night length", TIMES, 2, "How long 20:00 to 06:00 lasts. 50%: twice as fast."),
    choice("rain_fix", "Rain fix", SWITCH, 1, "Wet weather that only had clouds really rains."),
    choice("menu_size", "Size", &["70%", "80%", "90%", "100%", "110%", "120%", "130%"], 3, "How big this menu is."),
    choice("menu_place", "Place", &["top left", "bottom left", "middle", "top right", "bottom right"], 0, "Where this menu is on the screen."),
    choice("menu_opacity", "Background", &["40%", "60%", "75%", "90%", "100%"], 3, "How solid the menu's background is."),
    choice("menu_colours", "Colours", &["vice city", "sunset", "ocean", "palm", "plain"], 0, "The menu's colours."),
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
/// Seasons (bit = rank) switched off.
static SEASONS_OFF: AtomicU8 = AtomicU8::new(0);
static SHUFFLES: AtomicU8 = AtomicU8::new(0);
static NEXT_SEASON: AtomicI8 = AtomicI8::new(-1);
static OWN_RAIN_FIX: AtomicBool = AtomicBool::new(false);
/// The previewed kind's hash, with bit 32 set (0: off). Not kept.
static PREVIEW: AtomicU64 = AtomicU64::new(0);
static KINDS: Mutex<Vec<(u32, Option<&'static str>)>> = Mutex::new(Vec::new());
static WORLD: Mutex<String> = Mutex::new(String::new());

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
    SEASONS_OFF.store(0, Relaxed);
    set_preview_kind(None);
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

pub(crate) fn hurricanes() -> bool {
    value(HURRICANES) == 1
}

pub(crate) fn rain_fix() -> bool {
    value(RAIN_FIX) == 1
}

pub(crate) fn weather_types() -> (u8, u8, u8) {
    (value(FOG), value(CLOUDS), value(WET))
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
    !SEASONS_OFF.load(Relaxed)
}

/// Switches a season on or off; false when it is the last one on.
pub(crate) fn toggle_season(rank: u8) -> bool {
    let off = SEASONS_OFF.load(Relaxed) ^ (1 << (rank & 7));
    if off == 0xFF {
        return false;
    }
    SEASONS_OFF.store(off, Relaxed);
    true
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

pub(crate) fn set_own_rain_fix() {
    OWN_RAIN_FIX.store(true, Relaxed);
}

/// Whether the rain fix here is ours (else VODKA's own runs).
pub(crate) fn own_rain_fix() -> bool {
    OWN_RAIN_FIX.load(Relaxed)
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
";

/// The text of the file for what is chosen now.
fn text() -> String {
    let mut out = HEAD.replace('\n', "\r\n");
    out.push_str(&format!("menu_key = {}\r\nmenu_pad = {}\r\n\r\n", crate::inputs::key().0, crate::inputs::pad().0));
    for (i, c) in CHOICES.iter().enumerate() {
        out.push_str(&format!("{} = {}\r\n", c.key, c.choices[usize::from(value(i))]));
    }
    let off = SEASONS_OFF.load(Relaxed);
    for rank in 0..8 {
        out.push_str(&format!("{} = {}\r\n", season_key(rank), if off & (1 << rank) == 0 { "on" } else { "off" }));
    }
    out
}

/// `season_winter_1` and so on.
fn season_key(rank: usize) -> String {
    format!("season_{}", crate::sky::SEASONS[rank].to_ascii_lowercase().replace(' ', "_"))
}

/// Takes over what `text` chooses; anything unknown is left at its default.
fn read(text: &str) {
    let mut off = 0u8;
    for line in text.lines().map(str::trim).filter(|l| !l.starts_with([';', '#'])) {
        let Some((key, val)) = line.split_once('=').map(|(k, v)| (k.trim(), v.trim())) else { continue };
        if key == "menu_key" || key == "menu_pad" {
            let ok = if key == "menu_key" { crate::inputs::set_key(val) } else { crate::inputs::set_pad(val) };
            if !ok {
                tracing::warn!("settings: {key} = {val} is not known; kept the default");
            }
        } else if let Some(i) = CHOICES.iter().position(|c| c.key == key) {
            if let Some(v) = CHOICES[i].choices.iter().position(|&c| c == val) {
                VALUES[i].store(v as u8, Relaxed);
            }
        } else if let Some(rank) = (0..8).find(|&r| season_key(r) == key)
            && val == "off"
        {
            off |= 1 << rank;
        }
    }
    SEASONS_OFF.store(if off == 0xFF { 0 } else { off }, Relaxed);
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
        assert!(toggle_season(3) && toggle_season(5));
        let kept = text();
        assert!(kept.contains("season_spring_2 = off\r\n") && kept.contains("season_winter_1 = on\r\n"), "{kept}");
        step(DAYS, 1);
        read("season_length = nonsense\r\njunk\r\n= \r\n");
        assert_eq!(seasons_allowed(), 0xFF);
        read(&kept);
        assert_eq!((season_days(), rain_chance(), seasons_allowed()), (Some(5), Some(1.0), !0b10_1000));
        // The last season cannot go.
        read("");
        assert_eq!((0..8).filter(|&r| toggle_season(r)).count(), 7);
        assert_eq!(seasons_allowed().count_ones(), 1);
        assert!(toggle_season(0), "and one comes back");
        read("menu_key = k\r\nmenu_pad = lt + Square\r\n; menu_key = F5\r\n");
        assert!(text().contains("menu_key = k\r\nmenu_pad = lt + Square\r\n"));
        read("menu_key = nonsense\r\nday_length = 50%\r\n");
        assert_eq!((crate::inputs::key().1, day_night_length()), (0x4B, (0.5, 1.0)));
        let all_off: String = (0..8).map(|r| format!("{} = off\n", season_key(r))).collect();
        read(&all_off);
        assert_eq!(seasons_allowed(), 0xFF);
        for (i, c) in CHOICES.iter().enumerate() {
            assert!(usize::from(c.default) < c.choices.len() && usize::from(value(i)) < c.choices.len());
        }
    }
}
