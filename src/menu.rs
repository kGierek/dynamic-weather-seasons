//! The menu: drawn on ViceHook's overlay, worked with the keyboard or a pad.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, GetForegroundWindow, GetWindowThreadProcessId};

use crate::lang::{self, tr};
use crate::settings::{self, CHOICES};
use crate::sky::SEASONS;
use crate::vh::Api;
use crate::weather::Problem;
use crate::{inputs, pad, settings as s};

const VK_BACK: u32 = 0x08;
const VK_RETURN: u32 = 0x0D;
const VK_LEFT: u32 = 0x25;
const VK_UP: u32 = 0x26;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;
const VK_DELETE: u32 = 0x2E;

/// What the eight seasons are like, by rank.
const ABOUT: [&str; 8] = [
    "From mid-December. Dry.",
    "From February. Dry.",
    "From March. Dry.",
    "From April. Dry, its light has a colour tint.",
    "From late April. Mostly dry.",
    "From late June. Rainy, its light has a colour tint.",
    "From September. Rainy.",
    "From late October. Mostly dry.",
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Main,
    Seasons,
    Preview,
    Chances,
    Menu,
    Snow,
    Types,
    /// Under Snow: which kinds of weather or mission weathers can have it.
    SnowDry,
    SnowRain,
    SnowMissions,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Row {
    Choice(usize),
    Key,
    Pad,
    Shuffle,
    Open(Page),
    Season(u8),
    Reset,
    PreviewOff,
    Kind(u32, Option<&'static str>),
    /// One weather type of all 168, by its number (under the kinds).
    Type(usize),
    /// A mission weather, by its own name hash: ticked or not.
    Mission(u32),
    /// A kind of weather, by its hash: it can bring snow or not.
    SnowKind(u32),
    /// A mission weather, by its own name hash: it can have snow or not.
    SnowMission(u32),
}

/// The main page, each part under its heading.
const PARTS: [(&str, &[Row]); 4] = [
    ("Seasons", &[
        Row::Choice(s::MODE),
        Row::Choice(s::DAYS),
        Row::Choice(s::AFTER),
        Row::Choice(s::CHANCE),
        Row::Open(Page::Seasons),
        Row::Shuffle,
    ]),
    ("Weather", &[
        Row::Choice(s::RAIN_LENGTH),
        Row::Open(Page::Chances),
        Row::Open(Page::Types),
        Row::Choice(s::RAIN_FIX),
        Row::Open(Page::Preview),
        Row::Open(Page::Snow),
    ]),
    ("Time", &[Row::Choice(s::DAY), Row::Choice(s::NIGHT)]),
    ("Menu", &[Row::Open(Page::Menu)]),
];
const CHANCES: [Row; 7] = [
    Row::Choice(s::RAIN),
    Row::Choice(s::RAIN_WHERE),
    Row::Choice(s::DRY_RAIN),
    Row::Choice(s::STORMS),
    Row::Choice(s::FOG),
    Row::Choice(s::CLOUDS),
    Row::Choice(s::HURRICANES),
];
const MENU_ROWS: [Row; 9] = [
    Row::Choice(s::LANGUAGE),
    Row::Choice(s::COLOURS),
    Row::Choice(s::SIZE),
    Row::Choice(s::PLACE),
    Row::Choice(s::OPACITY),
    Row::Choice(s::CLOCK),
    Row::Key,
    Row::Pad,
    Row::Reset,
];

const SNOW_ROWS: [Row; 8] = [
    Row::Choice(s::SNOW),
    Row::Choice(s::SNOW_DRY),
    Row::Open(Page::SnowDry),
    Row::Choice(s::SNOW_RAIN),
    Row::Open(Page::SnowRain),
    Row::Choice(s::CHRISTMAS),
    Row::Choice(s::SNOW_MISSIONS),
    Row::Open(Page::SnowMissions),
];
/// With native snow: snow lies all its season and falls where a rain turns to
/// snow or a dry weather brings it.
const NATIVE_SNOW_ROWS: [Row; 9] = [
    Row::Choice(s::SNOW),
    Row::Choice(s::SNOW_GROUND),
    Row::Choice(s::SNOW_RAIN),
    Row::Open(Page::SnowRain),
    Row::Choice(s::SNOW_DRY),
    Row::Open(Page::SnowDry),
    Row::Choice(s::CHRISTMAS),
    Row::Choice(s::SNOW_MISSIONS),
    Row::Open(Page::SnowMissions),
];

/// The Snow page's rows: native snow's when it runs, else the hail flakes'.
fn snow_rows() -> Vec<Row> {
    if crate::snow::native::present() { NATIVE_SNOW_ROWS.to_vec() } else { SNOW_ROWS.to_vec() }
}

/// Why the list `page` under Snow cannot be opened now, if it cannot: it would
/// change nothing, or the game has not given it yet.
fn snow_list_off(page: Page) -> Option<&'static str> {
    let (off, why, empty) = match page {
        Page::SnowDry if settings::value(s::SNOW) == 0 => (true, "Snow season is off.", false),
        Page::SnowDry => (settings::value(s::SNOW_DRY) == 0, "Snow in dry weather is 0%.", !settings::snow_kinds().iter().any(|k| !k.2)),
        Page::SnowRain if settings::value(s::SNOW) == 0 => (true, "Snow season is off.", false),
        Page::SnowRain => (
            settings::value(s::SNOW_RAIN) == 0,
            if crate::snow::native::present() { "Rain falls as snow is 0%." } else { "Snow instead of rain is 0%." },
            !settings::snow_kinds().iter().any(|k| k.2),
        ),
        Page::SnowMissions => (
            settings::value(s::SNOW_MISSIONS) == 0 && settings::value(s::MISSIONS) == 0,
            "Snow in missions and Mission weathers are both off.",
            settings::missions().is_empty(),
        ),
        _ => return None,
    };
    if off {
        Some(why)
    } else if empty {
        Some("The list comes once the world is loaded.")
    } else {
        None
    }
}

/// Shortest time between two Shuffles.
const SHUFFLE_GAP: Duration = Duration::from_millis(1500);

const ROW: f32 = 0.028;
const HEADING: f32 = 0.026;
/// The list's height on every page, so nothing jumps: the main page's.
const BODY: f32 = ROW * 15.0 + HEADING * 4.0;
/// Rows on screen at once where there are no headings; a longer list scrolls.
const VISIBLE: usize = (BODY / ROW) as usize;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Do {
    Up,
    Down,
    Left,
    Right,
    Ok,
    Back,
    Default,
    Toggle,
}

struct Menu {
    open: bool,
    page: Page,
    sel: usize,
    /// Where the main page was left.
    main_sel: usize,
    top: usize,
    dirty: bool,
    problem: Option<Problem>,
    /// Said under the list until the next press.
    said: &'static str,
    /// Reset was pressed once: the next press does it.
    sure: bool,
    /// A pad direction held: since when it repeats.
    repeat: Option<(u32, Instant)>,
    /// The last Shuffle: the next only after `SHUFFLE_GAP`.
    shuffled: Option<Instant>,
}

static MENU: Mutex<Menu> = Mutex::new(Menu {
    open: false,
    page: Page::Main,
    sel: 0,
    main_sel: 0,
    top: 0,
    dirty: false,
    problem: None,
    said: "",
    sure: false,
    repeat: None,
    shuffled: None,
});

impl Menu {
    fn rows(&self) -> Vec<Row> {
        match self.page {
            Page::Main => PARTS.iter().flat_map(|(_, rows)| rows.iter().copied()).collect(),
            Page::Menu => MENU_ROWS.to_vec(),
            Page::Chances => CHANCES.to_vec(),
            Page::Snow => snow_rows(),
            Page::Seasons => (0..8).map(Row::Season).chain([Row::Shuffle]).collect(),
            Page::Preview => {
                std::iter::once(Row::PreviewOff)
                    .chain(settings::kinds().into_iter().map(|(k, n)| Row::Kind(k, n)))
                    .chain(settings::type_names().into_iter().map(|e| Row::Type(e.0)))
                    .collect()
            }
            Page::SnowDry | Page::SnowRain => {
                let wet = self.page == Page::SnowRain;
                settings::snow_kinds().into_iter().filter(|k| k.2 == wet).map(|k| Row::SnowKind(k.0)).collect()
            }
            Page::SnowMissions => settings::missions().into_iter().map(|m| Row::SnowMission(m.0)).collect(),
            Page::Types => {
                let missions = settings::mission_weathers().then(settings::missions).unwrap_or_default();
                [Row::Choice(s::WEATHERS_FROM), Row::Choice(s::MISSIONS)].into_iter().chain(missions.into_iter().map(|m| Row::Mission(m.0))).collect()
            }
        }
    }

    fn go(&mut self, page: Page) {
        if self.page == Page::Main {
            self.main_sel = self.sel;
        }
        self.page = page;
        self.top = 0;
        self.sel = match page {
            Page::Main => self.main_sel,
            // On the weather shown now.
            Page::Preview => settings::preview_kind()
                .and_then(|k| self.rows().iter().position(|r| matches!(r, Row::Kind(kind, _) if *kind == k)))
                .unwrap_or(0),
            _ => 0,
        };
    }

    fn close(&mut self) {
        self.open = false;
        self.repeat = None;
        if std::mem::take(&mut self.dirty) {
            settings::save();
        }
    }

    fn act(&mut self, what: Do) {
        if what == Do::Toggle {
            if self.open { self.close() } else { self.open = true }
            return;
        }
        if !self.open {
            return;
        }
        self.said = "";
        let sure = std::mem::take(&mut self.sure);
        let rows = self.rows();
        self.sel = self.sel.min(rows.len() - 1);
        let by = if what == Do::Left { -1 } else { 1 };
        match what {
            Do::Up => self.sel = (self.sel + rows.len() - 1) % rows.len(),
            Do::Down => self.sel = (self.sel + 1) % rows.len(),
            Do::Back if self.page == Page::Main => self.close(),
            Do::Back if matches!(self.page, Page::SnowDry | Page::SnowRain | Page::SnowMissions) => {
                let from = self.page;
                self.go(Page::Snow);
                self.sel = snow_rows().iter().position(|r| *r == Row::Open(from)).unwrap_or(0);
            }
            Do::Back => self.go(Page::Main),
            Do::Default => {
                let changed = match rows[self.sel] {
                    Row::Choice(i) => settings::to_default(i),
                    Row::Key => inputs::set_key(inputs::defaults().0),
                    Row::Pad => inputs::set_pad(inputs::defaults().1),
                    Row::Season(rank) => settings::season_to_default(rank),
                    Row::Mission(hash) => settings::tick_to_default(settings::Ticks::Missions, hash),
                    Row::SnowKind(hash) => settings::tick_to_default(settings::Ticks::SnowKinds, hash),
                    Row::SnowMission(hash) => settings::tick_to_default(settings::Ticks::SnowMissions, hash),
                    _ => return,
                };
                self.dirty |= changed;
                self.said = "Back to the default.";
            }
            Do::Left | Do::Right | Do::Ok => match rows[self.sel] {
                Row::Choice(s::RAIN_WHERE) if settings::value(s::RAIN) == 0 => {}
                Row::Choice(s::DRY_RAIN) if settings::value(s::MODE) != 1 || settings::value(s::RAIN) != 0 => {}
                // Without the snow season no rain turns to snow (White Christmas snows whatever the %).
                Row::Choice(s::SNOW_RAIN | s::SNOW_DRY) if settings::value(s::SNOW) == 0 => self.said = "Snow season is off.",
                Row::Choice(i) => {
                    settings::step(i, by);
                    self.dirty = true;
                }
                Row::Key | Row::Pad => {
                    if rows[self.sel] == Row::Key { inputs::step_key(by) } else { inputs::step_pad(by) }
                    self.dirty = true;
                }
                Row::Season(rank) => {
                    self.dirty = true;
                    if !settings::step_season(rank, by) {
                        self.said = "One season has to stay on.";
                    }
                }
                Row::Shuffle if what == Do::Ok => {
                    if settings::value(s::MODE) == 0 {
                        self.said = "Season mode is off: choose another one first.";
                    } else if self.shuffled.is_some_and(|t| t.elapsed() < SHUFFLE_GAP) {
                        // Each one switches the title's season tables: not many a second.
                        self.said = "Wait a moment before the next shuffle.";
                    } else {
                        self.shuffled = Some(Instant::now());
                        settings::shuffle();
                        self.said = "A new season is on its way.";
                    }
                }
                Row::Open(page) if what != Do::Left => match snow_list_off(page) {
                    Some(why) => self.said = why,
                    None => self.go(page),
                },
                Row::Reset if what == Do::Ok => {
                    if sure {
                        settings::reset();
                        self.dirty = true;
                        self.said = "Everything is as on the first start.";
                    } else {
                        self.sure = true;
                        self.said = "Press again to reset all settings of this mod.";
                    }
                }
                Row::PreviewOff if what == Do::Ok => {
                    settings::set_preview_kind(None);
                    settings::set_preview_type(None);
                }
                Row::Type(ty) if what == Do::Ok => {
                    // Picked again: back to the schedule.
                    let again = settings::preview_type() == Some(ty as i32);
                    settings::set_preview_kind(None);
                    settings::set_preview_type((!again).then_some(ty as i32));
                }
                Row::Kind(kind, _) if what == Do::Ok => {
                    // Picked again: back to the schedule.
                    settings::set_preview_type(None);
                    settings::set_preview_kind((settings::preview_kind() != Some(kind)).then_some(kind));
                }
                Row::Mission(hash) => {
                    settings::toggle(settings::Ticks::Missions, hash);
                    self.dirty = true;
                }
                Row::SnowKind(hash) => {
                    settings::toggle(settings::Ticks::SnowKinds, hash);
                    self.dirty = true;
                }
                Row::SnowMission(hash) => {
                    settings::toggle(settings::Ticks::SnowMissions, hash);
                    self.dirty = true;
                }
                _ => {}
            },
            Do::Toggle => {}
        }
    }

    /// The pad: presses, and a held direction repeating.
    fn pad(&mut self, pressed: u32, held: u32, now: Instant) {
        if pressed & pad::TOGGLE != 0 {
            self.act(Do::Toggle);
            return;
        }
        const WHAT: [(u32, Do); 7] = [
            (pad::UP, Do::Up),
            (pad::DOWN, Do::Down),
            (pad::LEFT, Do::Left),
            (pad::RIGHT, Do::Right),
            (pad::A, Do::Ok),
            (pad::B, Do::Back),
            (pad::X, Do::Default),
        ];
        for (bit, what) in WHAT {
            if pressed & bit != 0 {
                self.act(what);
                if !matches!(what, Do::Ok | Do::Back | Do::Default) {
                    self.repeat = Some((bit, now + Duration::from_millis(400)));
                }
            }
        }
        if let Some((bit, at)) = self.repeat {
            if held & bit == 0 || !self.open {
                self.repeat = None;
            } else if now >= at {
                self.repeat = Some((bit, now + Duration::from_millis(90)));
                // Round the list's end only on a new press.
                let last = self.rows().len() - 1;
                if !((bit == pad::UP && self.sel == 0) || (bit == pad::DOWN && self.sel >= last)) {
                    self.act(WHAT.iter().find(|w| w.0 == bit).map_or(Do::Up, |w| w.1));
                }
            }
        }
    }

    /// Label, value and help in the menu's language, and whether the value is
    /// not the default.
    fn label(&self, row: Row) -> (String, String, String, bool) {
        let all = |label: &str, value: String, help: &str, changed| (tr(label).to_owned(), value, tr(help).to_owned(), changed);
        let shown = |v: &str| tr(v).to_owned();
        match row {
            Row::Choice(s::RAIN_WHERE) if settings::value(s::RAIN) == 0 => {
                all(CHOICES[s::RAIN_WHERE].label, "-".into(), "Give Rain a % first.", false)
            }
            Row::Choice(s::DRY_RAIN) if settings::value(s::MODE) != 1 => {
                all(CHOICES[s::DRY_RAIN].label, "-".into(), "For the Florida overhaul season mode only.", false)
            }
            Row::Choice(s::DRY_RAIN) if settings::value(s::RAIN) != 0 => {
                all(CHOICES[s::DRY_RAIN].label, "-".into(), "Rain has a % of its own: that goes.", false)
            }
            Row::Choice(i @ (s::SNOW_RAIN | s::SNOW_DRY)) if settings::value(s::SNOW) == 0 => {
                let label = if i == s::SNOW_RAIN && crate::snow::native::present() { "Rain falls as snow" } else { CHOICES[i].label };
                all(label, "-".into(), "Snow season is off.", false)
            }
            // Native snow: the same choices, said as they work there.
            Row::Choice(i @ (s::SNOW | s::SNOW_RAIN)) if crate::snow::native::present() => {
                let c = &CHOICES[i];
                let v = settings::value(i);
                let (label, help) = if i == s::SNOW {
                    ("Snow season", "When snow lies on the ground: Winter 1 and 2, or all year.")
                } else {
                    ("Rain falls as snow", "How often a rain in the snow season falls as snow. 100%: every rain.")
                };
                all(label, shown(c.choices[usize::from(v)]), help, v != c.default)
            }
            Row::Choice(i) => {
                let c = &CHOICES[i];
                let v = settings::value(i);
                let value = if i == s::LANGUAGE { lang::name(v) } else { shown(c.choices[usize::from(v)]) };
                all(c.label, value, c.help, v != c.default)
            }
            Row::Key => {
                let now = inputs::key().0;
                let changed = now != inputs::defaults().0;
                all("Menu key", now, "Any other key: in DynamicWeatherSeasons.ini.", changed)
            }
            Row::Pad => {
                let now = inputs::pad().0;
                let changed = now != inputs::defaults().1;
                all("Menu on the pad", now, "Hold, then press. Others: in DynamicWeatherSeasons.ini.", changed)
            }
            Row::Shuffle => all("Shuffle season", "Enter".into(), "Draws a new season now.", false),
            Row::Open(Page::Seasons) => {
                let on = settings::seasons_allowed().count_ones();
                let changed = (0..8).any(|r| settings::season(r) != 0);
                all("Season chances", format!("{}   >", lang::fill("{} of 8 on", &[&on.to_string()])), "How often each season comes.", changed)
            }
            Row::Open(Page::Chances) => {
                let set = CHANCES.iter().filter(|r| matches!(r, Row::Choice(i) if *i != s::RAIN_WHERE && settings::value(*i) != CHOICES[*i].default)).count();
                let value = if set == 0 { ">".into() } else { format!("{}   >", lang::fill("{} set", &[&set.to_string()])) };
                all("Weather chances", value, "Rain, storms, fog, clouds and hurricanes in %.", set != 0)
            }
            Row::Open(Page::Snow) => {
                let when = settings::value(s::SNOW);
                let christmas = settings::value(s::CHRISTMAS) == 1;
                let value = match (when, christmas) {
                    (0, false) => ">".into(),
                    (0, true) => format!("{}   >", tr(CHOICES[s::CHRISTMAS].label)),
                    (v, _) => format!("{}   >", shown(CHOICES[s::SNOW].choices[usize::from(v)])),
                };
                let help = if crate::snow::native::present() {
                    "Native snow: on the ground all its season, falling when it rains."
                } else {
                    "Falling snow: when, where and how often."
                };
                all("Snow", value, help, when != 0 || christmas)
            }
            Row::Open(Page::Types) => {
                let set = [s::WEATHERS_FROM, s::MISSIONS].iter().filter(|&&i| settings::value(i) != CHOICES[i].default).count();
                let value = if set == 0 { ">".into() } else { format!("{}   >", lang::fill("{} set", &[&set.to_string()])) };
                all("Weather types", value, "Each season's own weathers or all of them, and the missions'.", set != 0)
            }
            Row::Mission(hash) => {
                // The name in English, as the game's.
                let on = settings::mission_on(hash);
                let name = settings::missions().into_iter().find(|m| m.0 == hash).map_or_else(|| format!("{hash:08X}"), |m| m.1);
                let (_, value, help, _) = all("", shown(if on { "on" } else { "off" }), "Enter: on or off. On: it can come in free roam.", !on);
                (name, value, help, !on)
            }
            Row::SnowKind(hash) | Row::SnowMission(hash) => {
                // The name in English, as the game's.
                let (list, name) = match row {
                    Row::SnowKind(_) => (settings::Ticks::SnowKinds, settings::snow_kinds().into_iter().find(|k| k.0 == hash).map(|k| k.1)),
                    _ => (settings::Ticks::SnowMissions, settings::missions().into_iter().find(|m| m.0 == hash).map(|m| m.1)),
                };
                let on = settings::ticked(list, hash);
                let (_, value, help, _) = all("", shown(if on { "on" } else { "off" }), "Enter: on or off. On: it can bring snow.", !on);
                (name.unwrap_or_else(|| format!("{hash:08X}")), value, help, !on)
            }
            Row::Open(page @ (Page::SnowDry | Page::SnowRain | Page::SnowMissions)) => {
                let (label, help, list) = match page {
                    Page::SnowDry => ("Dry weathers", "Which dry weathers can bring snow.", settings::Ticks::SnowKinds),
                    Page::SnowRain => ("Rainy weathers", "Which rains can turn into snow.", settings::Ticks::SnowKinds),
                    _ => ("Mission weathers", "Which mission weathers can have snow.", settings::Ticks::SnowMissions),
                };
                if let Some(why) = snow_list_off(page) {
                    return all(label, "-".into(), why, false);
                }
                // How many of this list are off.
                let off = match page {
                    Page::SnowMissions => settings::off_count(list),
                    _ => {
                        let wet = page == Page::SnowRain;
                        settings::snow_kinds().iter().filter(|k| k.2 == wet && !settings::ticked(list, k.0)).count()
                    }
                };
                let value = if off == 0 { ">".into() } else { format!("{}   >", lang::fill("{} set", &[&off.to_string()])) };
                all(label, value, help, off != 0)
            }
            Row::Open(Page::Menu) => all("Menu settings", ">".into(), "Colours, language, size, place, keys, reset.", false),
            Row::Reset => all("Reset everything", "Enter".into(), "All settings of this mod back to their defaults.", false),
            Row::Open(_) => {
                let on = settings::preview_kind().is_some() || settings::preview_type().is_some();
                all("Weather preview", if on { format!("{}   >", tr("on")) } else { ">".into() }, "Pick a weather and see it now.", on)
            }
            Row::Season(rank) => {
                let v = settings::season(rank);
                let (_, value, help, changed) = all("", shown(settings::SEASON_CHANCES[usize::from(v)]), ABOUT[usize::from(rank)], v != 0);
                (lang::season(SEASONS[usize::from(rank)]), value, help, changed)
            }
            Row::PreviewOff => {
                let off = settings::preview_kind().is_none() && settings::preview_type().is_none();
                all(
                    "Off: the schedule's weather",
                    if off { shown("now") } else { String::new() },
                    "Back to the normal weather. A mission does this too.",
                    false,
                )
            }
            Row::Kind(kind, name) => {
                let on = settings::preview_kind() == Some(kind);
                let name = name.map_or_else(|| format!("{kind:08X}"), |n| tr(n).to_owned());
                let (_, value, help, _) =
                    all("", if on { shown("now") } else { String::new() }, "Enter: show it. It stays until you switch it off.", on);
                (name, value, help, on)
            }
            Row::Type(ty) => {
                // The name in English, as the game's.
                let on = settings::preview_type() == Some(ty as i32);
                let name = settings::type_name(ty).unwrap_or_else(|| format!("#{ty}"));
                let (_, value, help, _) =
                    all("", if on { shown("now") } else { String::new() }, "Enter: show it. It stays until you switch it off.", on);
                (name, value, help, on)
            }
        }
    }
}

/// Keys, on the script thread. `down`: it was down already (held).
pub(crate) fn key(key: u32, down: bool, up: bool) {
    if up {
        return;
    }
    let mut menu = MENU.lock().unwrap_or_else(|e| e.into_inner());
    if key == inputs::key().1 {
        if !down {
            menu.act(Do::Toggle);
        }
        return;
    }
    let what = match key {
        VK_UP => Do::Up,
        VK_DOWN => Do::Down,
        VK_LEFT => Do::Left,
        VK_RIGHT => Do::Right,
        VK_RETURN if !down => Do::Ok,
        VK_BACK if !down => Do::Back,
        VK_DELETE if !down => Do::Default,
        _ => return,
    };
    menu.act(what);
}

pub(crate) fn set_problem(problem: Option<Problem>) {
    MENU.lock().unwrap_or_else(|e| e.into_inner()).problem = problem;
}

/// Once per frame, from the script.
pub(crate) fn frame(api: &Api) {
    let mut menu = MENU.lock().unwrap_or_else(|e| e.into_inner());
    pad::set(menu.open, inputs::pad().1);
    let (pressed, held) = pad::poll(api);
    menu.pad(pressed, held, Instant::now());
    pad::set(menu.open, inputs::pad().1);
    if menu.open {
        api.block(&[VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_RETURN, VK_BACK, VK_DELETE].map(|k| k as i32));
        draw(&mut menu, api);
    }
}

/// The key that closes the menu (Backspace when there is none).
fn close_with() -> String {
    let (name, code) = inputs::key();
    if code == 0 { "Backspace".to_owned() } else { name }
}

/// The weather and the season now, for the top of the menu.
fn now_lines() -> [String; 2] {
    let line = settings::world_line();
    let mut parts = line.split(['\n']).flat_map(|l| l.split("   "));
    let weather = match parts.next().and_then(|p| p.strip_prefix("Weather: ")) {
        Some(now) if !now.starts_with("waiting") => format!("{}: {}", tr("Weather"), weather_now(now)),
        _ => tr("Weather: waiting for the world").to_owned(),
    };
    let mut season = parts
        .next()
        .and_then(|p| p.strip_prefix("Season: "))
        .map_or_else(String::new, |p| format!("{}: {}", tr("Season"), lang::season(p)));
    // The clock (F10 > Menu settings): the in-game time ("Time: 01:30"), the PC's, or both.
    let clock = settings::value(s::CLOCK);
    if clock & 1 != 0
        && let Some(time) = line.split(['\n']).flat_map(|l| l.split("   ")).find_map(|p| p.strip_prefix("Time: "))
    {
        season.push_str(&format!("   {}: {time}", tr("Time")));
    }
    if clock & 2 != 0 {
        // SAFETY: fills the struct it is given.
        let now = unsafe {
            let mut st = std::mem::zeroed::<windows_sys::Win32::Foundation::SYSTEMTIME>();
            windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut st);
            st
        };
        season.push_str(&format!("   {}: {:02}:{:02}", tr("Real time"), now.wHour, now.wMinute));
    }
    if let Some(next) = settings::next_season() {
        season.push_str(&format!("   {}", lang::fill("Next: {} (waits)", &[&lang::season(SEASONS[next])])));
    }
    if line.contains("Hurricane!") {
        season.push_str(&format!("   {}!", tr("Hurricane")));
    }
    [weather, season]
}

/// "Sunny -> Rain 45% (held: Rain)" in the menu's language.
fn weather_now(now: &str) -> String {
    let (blend, held) = now.split_once(" (held: ").map_or((now, None), |(b, h)| (b, Some(h.trim_end_matches(')'))));
    let mut out = match blend.split_once(" -> ") {
        Some((from, to)) => {
            let (to, part) = to.rsplit_once(' ').unwrap_or((to, ""));
            format!("{} -> {} {part}", tr(from), tr(to))
        }
        None => tr(blend).to_owned(),
    };
    if let Some(held) = held {
        out.push_str(&format!(" ({}: {})", tr("held"), tr(held)));
    }
    out
}

/// Width over height of the game's window (16:9 until it is in front).
fn aspect() -> f32 {
    static LAST: Mutex<f32> = Mutex::new(16.0 / 9.0);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: plain queries.
    unsafe {
        let window = GetForegroundWindow();
        let (mut pid, mut r) = (0, RECT::default());
        if !window.is_null()
            && GetWindowThreadProcessId(window, &mut pid) != 0
            && pid == GetCurrentProcessId()
            && GetClientRect(window, &mut r) != 0
            && r.right > 0
            && r.bottom > 0
        {
            *last = r.right as f32 / r.bottom as f32;
        }
    }
    *last
}

/// Colours as 0xRRGGBB.
struct Theme {
    back: u32,
    /// The bar at the top runs from the first to the second; headings have the
    /// first, the selected row the second.
    from: u32,
    to: u32,
    ink: u32,
    dim: u32,
    /// The weather lines, and values that are not the default.
    now: u32,
    changed: u32,
}

/// By `menu_colours`' choices.
const THEMES: [Theme; 5] = [
    // vice city: hot pink and turquoise on deep violet.
    Theme { back: 0x1A0B2E, from: 0xFF4FA3, to: 0x22D3EE, ink: 0xE9DDF7, dim: 0xB39BCB, now: 0x5EEAF5, changed: 0xFF8AC4 },
    // sunset: orange into pink on plum.
    Theme { back: 0x24101F, from: 0xFF9A3D, to: 0xFF4D7E, ink: 0xF7E3DC, dim: 0xC7A2A6, now: 0xFFC27A, changed: 0xFFA25E },
    // ocean: the first version's.
    Theme { back: 0x0E1218, from: 0x35B6C9, to: 0x35B6C9, ink: 0xC9D1D9, dim: 0x9AA7B4, now: 0x35B6C9, changed: 0x6FE3B4 },
    // palm: greens.
    Theme { back: 0x0B1A16, from: 0x3DDC97, to: 0xD7F25C, ink: 0xD9EBE2, dim: 0x93B3A5, now: 0x7CF0BE, changed: 0xD7F25C },
    // plain: greys.
    Theme { back: 0x141414, from: 0xE0E0E0, to: 0x8A8A8A, ink: 0xD6D6D6, dim: 0xA0A0A0, now: 0xFFFFFF, changed: 0xFFD866 },
];

/// `t` of the way from one colour to another.
fn mix(from: u32, to: u32, t: f32) -> u32 {
    [16, 8, 0].iter().fold(0, |all, &s| {
        let (a, b) = ((from >> s & 255) as f32, (to >> s & 255) as f32);
        all | ((a + (b - a) * t).round() as u32) << s
    })
}

/// Draws in the menu's own units (parts of the window's height, from its top
/// left corner), at its size and place.
struct Pen<'a> {
    api: &'a Api,
    /// The corner, in parts of the window; `k` scales, `a` is the window's shape.
    x: f32,
    y: f32,
    k: f32,
    a: f32,
    /// The menu's width where it is mirrored (a language from right to left).
    mirror: Option<f32>,
}

impl Pen<'_> {
    fn rect(&self, x: f32, y: f32, w: f32, h: f32, rgba: u32) {
        let (kx, k) = (self.k / self.a, self.k);
        let x = self.mirror.map_or(x, |m| m - x - w);
        self.api.rect(self.x + x * kx, self.y + y * k, w * kx, h * k, rgba);
    }
    fn text(&self, text: &str, x: f32, y: f32, size: f32, rgba: u32, align: i32) {
        let put = |text: &str, x: f32, align| {
            self.api.text(text, self.x + x * self.k / self.a, self.y + y * self.k, size * self.k, rgba, align)
        };
        match self.mirror {
            None => put(text, x, align),
            // Marked, so that numbers and names in it keep their order.
            Some(m) => put(&format!("\u{202B}{text}\u{202C}"), m - x, 2 - align),
        }
    }
}

fn draw(menu: &mut Menu, api: &Api) {
    const WHITE: u32 = 0xFFFF_FFFF;
    const WARN: u32 = 0xFFC6_5CFF;
    const TEXT: f32 = 0.0195;
    const HEAD: f32 = 0.100;
    const FOOT: f32 = 0.086;
    /// The widest a line of text may be.
    const LINE: f32 = W - 2.0 * P;
    const W: f32 = 0.50;
    const H: f32 = HEAD + BODY + FOOT;
    const P: f32 = 0.016;
    /// Left free at the window's edges.
    const EDGE: f32 = 0.03;

    let theme = &THEMES[usize::from(settings::value(s::COLOURS)).min(THEMES.len() - 1)];
    let solid = |rgb: u32| rgb << 8 | 0xFF;
    let (base_ink, dim) = (solid(theme.ink), solid(theme.dim));
    let rows = menu.rows();
    menu.sel = menu.sel.min(rows.len() - 1);
    let visible = if menu.page == Page::Main { rows.len() } else { VISIBLE };
    menu.top = menu.top.clamp(menu.sel.saturating_sub(visible - 1), menu.sel).min(rows.len().saturating_sub(visible));
    let a = aspect();
    // Never bigger than the window.
    let k = settings::menu_size().min((1.0 - 2.0 * EDGE) / H).min((a - 2.0 * EDGE) / W);
    let (left, right) = (EDGE / a, 1.0 - (EDGE + W * k) / a);
    let (top, bottom) = (EDGE, 1.0 - EDGE - H * k);
    let (x, y) = match settings::value(s::PLACE) {
        1 => (left, bottom),
        2 => ((left + right) / 2.0, (top + bottom) / 2.0),
        3 => (right, top),
        4 => (right, bottom),
        _ => (left, top),
    };
    let pen = Pen { api, x, y, k, a, mirror: lang::rtl().then_some(W) };
    pen.rect(0.0, 0.0, W, H, theme.back << 8 | settings::menu_alpha());
    const STEPS: u32 = 24;
    for i in 0..STEPS {
        let w = W / STEPS as f32;
        pen.rect(w * i as f32, 0.0, w, 0.005, solid(mix(theme.from, theme.to, i as f32 / (STEPS - 1) as f32)));
    }
    let title = match menu.page {
        Page::Main => "DYNAMIC WEATHER & SEASONS".to_owned(),
        Page::Seasons => lang::heading("Season chances"),
        Page::Preview => lang::heading("Weather preview"),
        Page::Chances => lang::heading("Weather chances"),
        Page::Menu => lang::heading("Menu settings"),
        Page::Snow => lang::heading("Snow"),
        Page::Types => lang::heading("Weather types"),
        Page::SnowDry => lang::heading("Dry weathers"),
        Page::SnowRain => lang::heading("Rainy weathers"),
        Page::SnowMissions => lang::heading("Mission weathers"),
    };
    pen.text(&title, P, 0.014, 0.024, WHITE, 0);
    let (lines, ink): ([String; 2], u32) = match menu.problem {
        None => (now_lines(), solid(theme.now)),
        Some(p) => {
            let text = match p {
                Problem::Vodka => "Not running: turn off Dynamic Weather Fix in your|launcher, then start the game again.",
                Problem::Taken => "Not running: another weather fix is on. Turn it off in your|launcher or take the mod out, then start again.",
                Problem::OtherBuild => "Not running: this is not game build 1.0.2.1,|the only one this mod knows.",
                Problem::Failed => "Not running: see DynamicWeatherSeasons.log|in the mods folder.",
            };
            (lang::wrap(tr(text), 0.0), WARN)
        }
    };
    // A line too long in some language is written a little smaller.
    let fit = |text: &str, size: f32, room: f32| size.min(room / lang::width(text).max(1.0));
    pen.text(&lines[0], P, 0.045, fit(&lines[0], 0.017, LINE), ink, 0);
    pen.text(&lines[1], P, 0.067, fit(&lines[1], 0.017, LINE), ink, 0);

    let mut at = HEAD;
    for (i, &row) in rows.iter().enumerate().skip(menu.top).take(visible) {
        if menu.page == Page::Main
            && let Some((heading, _)) = PARTS.iter().find(|(_, rows)| rows[0] == row)
        {
            let heading = lang::heading(heading);
            pen.text(&heading, P, at + 0.008, 0.0145, solid(theme.from), 0);
            let from = (P + 0.012 + lang::width(&heading) * 0.0145).max(0.095);
            pen.rect(from, at + 0.0165, W - from - P, 0.001, theme.from << 8 | 0x60);
            at += HEADING;
        }
        let sel = i == menu.sel;
        if sel {
            pen.rect(P * 0.5, at, W - P, ROW, theme.to << 8 | 0x48);
            pen.rect(P * 0.5, at, 0.003, ROW, solid(theme.to));
        }
        let (label, value, _, changed) = menu.label(row);
        let ink = if sel { WHITE } else { base_ink };
        let ty = at + (ROW - TEXT) * 0.4;
        pen.text(&label, P, ty, TEXT, ink, 0);
        if !value.is_empty() {
            let value = if sel
                && matches!(
                    row,
                    Row::Choice(_)
                        | Row::Season(_)
                        | Row::Key
                        | Row::Pad
                        | Row::Mission(_)
                        | Row::SnowKind(_)
                        | Row::SnowMission(_)
                ) {
                format!("< {value} >")
            } else {
                value
            };
            let size = fit(&value, TEXT, LINE - 0.012 - lang::width(&label) * TEXT);
            pen.text(&value, W - P, ty + (TEXT - size) * 0.6, size, if changed { solid(theme.changed) } else { ink }, 2);
        }
        at += ROW;
    }
    if rows.len() > visible {
        let whole = ROW * visible as f32;
        let (shown, all) = (visible as f32, rows.len() as f32);
        pen.rect(W - 0.006, HEAD, 0.005, whole, theme.to << 8 | 0x50);
        pen.rect(W - 0.006, HEAD + whole * menu.top as f32 / all, 0.005, whole * shown / all, solid(theme.to));
        // Said in words too: a scroll bar alone is easily missed.
        let below = rows.len() - menu.top - visible;
        let more = if below > 0 { format!("\u{25BC} {}: {below}", tr("More options below")) } else { format!("\u{25B2} {}", tr("More options above")) };
        pen.text(&more, P, HEAD + whole + 0.004, fit(&more, 0.015, LINE), solid(theme.to), 0);
    }
    let foot = HEAD + BODY;
    let (help, ink) = if menu.said.is_empty() { (menu.label(rows[menu.sel]).2, base_ink) } else { (tr(menu.said).to_owned(), WARN) };
    for (line, y) in lang::wrap(&help, LINE / 0.016).iter().zip([0.010, 0.031]) {
        if !line.is_empty() {
            pen.text(line, P, foot + y, fit(line, 0.016, LINE), ink, 0);
        }
    }
    let main = menu.page == Page::Main;
    let (act, leave) = if main { ("change", "close") } else { ("choose", "back") };
    let key = if main { close_with() } else { "Backspace".to_owned() };
    let keys = format!("Enter / X: {}    Del / {}: {}    {key} / O: {}", tr(act), tr("Square"), tr("default"), tr(leave));
    pen.text(&keys, P, foot + 0.057, fit(&keys, 0.015, LINE), dim, 0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(keys: &[u32]) {
        for &k in keys {
            key(k, false, false);
            key(k, true, true);
        }
    }
    fn shot(name: &str) -> String {
        let api = crate::vh::fake::api();
        crate::vh::fake::DRAWN.lock().unwrap().clear();
        frame(&api);
        let all = crate::vh::fake::DRAWN.lock().unwrap().join("\n");
        let _ = std::fs::write(format!("shot_{name}.txt"), &all);
        all
    }

    const SAID: [&str; 10] = [
        "Back to the default.",
        "One season has to stay on.",
        "Season mode is off: choose another one first.",
        "A new season is on its way.",
        "Everything is as on the first start.",
        "Press again to reset all settings of this mod.",
        "Snow in dry weather is 0%.",
        "Snow instead of rain is 0%.",
        "Snow in missions and Mission weathers are both off.",
        "The list comes once the world is loaded.",
    ];

    /// Ignored with the others that share the settings: run by name.
    #[test]
    #[ignore]
    fn every_page_works_with_keys_and_pad() {
        const F12: u32 = 0x7B;
        settings::set_world_line("Weather: Sunny -> Thunderstorm 45%   Season: Spring 1\nDynamic Weather & Seasons   Hurricane!".into());
        settings::set_next_season(Some(5));
        assert_eq!(shot("closed"), "");
        press(&[F12]);
        assert!(shot("main").contains("Next: Summer 2 (waits)"));
        // Season length, then the seasons page.
        press(&[VK_DOWN, VK_RIGHT]);
        assert_eq!(settings::season_days(), Some(3));
        press(&[VK_DOWN, VK_DOWN, VK_DOWN, VK_DOWN, VK_RETURN]);
        assert_eq!(settings::season_shuffles(), 1);
        press(&[VK_UP, VK_RETURN, VK_DOWN, VK_DOWN, VK_DOWN, VK_RETURN, VK_DOWN, VK_DOWN, VK_RIGHT]);
        assert_eq!(settings::seasons_allowed(), !0b10_1000, "Spring 2 and Summer 2 off");
        press(&[VK_DOWN, VK_LEFT, VK_LEFT, VK_LEFT, VK_DOWN, VK_RIGHT, VK_DELETE]);
        assert_eq!(settings::season_shares()[6], Some(50));
        assert!(shot("seasons").contains("< on >"));
        // A second shuffle so soon waits; after the gap it goes.
        press(&[VK_DOWN, VK_RETURN]);
        assert_eq!(settings::season_shuffles(), 1);
        MENU.lock().unwrap().shuffled = None;
        press(&[VK_RETURN]);
        assert_eq!(settings::season_shuffles(), 2);
        press(&[VK_UP, VK_UP, VK_DELETE]);
        press(&[VK_BACK]);
        assert!(shot("back").contains("6 of 8 on"));
        assert_eq!(MENU.lock().unwrap().sel, 4, "back where it was left");
        // The preview, with more kinds than fit.
        let names = ["Clear", "Extra sunny", "Fair", "Partly cloudy", "High pressure", "Scattered clouds", "Sunny", "Cloudy", "Light overcast",
            "Overcast", "Fog", "Mist", "Drizzle", "Heavy rain", "Rain", "Shower", "Thunder", "Thunderstorm", "Tropical storm", "Hurricane"];
        let mut kinds: Vec<_> = names.iter().enumerate().map(|(i, &n)| (i as u32, Some(n))).collect();
        kinds.push((0xABCD_1234, None));
        settings::set_kinds(kinds);
        // With the pad: up three times round the end, open, down to Rain (held).
        let t0 = Instant::now();
        let pad_press = |bits: u32, ms: u64| MENU.lock().unwrap().pad(bits, bits, t0 + Duration::from_millis(ms));
        MENU.lock().unwrap().sel = 7;
        press(&[VK_RETURN, VK_DOWN, VK_RIGHT]);
        assert_eq!(settings::value(s::RAIN_WHERE), 0);
        assert!(shot("chances0").contains("< - >"));
        press(&[VK_UP, VK_RIGHT, VK_RIGHT, VK_RIGHT, VK_DOWN, VK_RIGHT]);
        assert!(settings::weather_types().rain_wet_season && shot("chances1").contains("< rainy seasons only >"));
        // Dry season rain: Rain has a % of its own, so it does not move.
        press(&[VK_DOWN, VK_RIGHT]);
        assert_eq!(settings::value(s::DRY_RAIN), 2);
        assert!(shot("chances_dry").contains("< - >"));
        // Hurricanes from rare (the default): off, then round to 100%.
        press(&[VK_DOWN, VK_DOWN, VK_DOWN, VK_DOWN, VK_LEFT, VK_LEFT]);
        assert_eq!((settings::weather_types().rain, settings::hurricanes()), (Some(25), settings::Hurricanes::Chance(100)));
        assert!(shot("chances").contains("Thunderstorms"));
        press(&[VK_BACK]);
        assert!(shot("main2").contains("2 set"));
        MENU.lock().unwrap().sel = 10;
        pad_press(pad::A, 0);
        pad_press(pad::DOWN, 10);
        for ms in (50..1700).step_by(37) {
            MENU.lock().unwrap().pad(0, pad::DOWN, t0 + Duration::from_millis(ms));
        }
        let at = MENU.lock().unwrap().sel;
        assert!((11..=16).contains(&at), "repeated to {at}");
        MENU.lock().unwrap().sel = 15;
        pad_press(pad::A, 2000);
        assert_eq!(settings::preview_kind(), Some(14));
        let s = shot("preview");
        assert!(s.contains(" Rain") && s.contains(" now"), "{s}");
        press(&[VK_UP, VK_DOWN, VK_RETURN]);
        assert_eq!(settings::preview_kind(), None, "picked again: off");
        press(&[VK_DOWN; 6]);
        assert!(shot("preview_end").contains("ABCD1234"));
        pad_press(pad::B, 2100);
        assert_eq!(MENU.lock().unwrap().page, Page::Main);
        MENU.lock().unwrap().pad(pad::TOGGLE, 0, t0);
        assert!(!MENU.lock().unwrap().open);
        assert_eq!(shot("closed"), "");
        // Vanilla does not shuffle; the rain fix is VODKA's.
        press(&[F12]);
        MENU.lock().unwrap().sel = 0;
        press(&[VK_LEFT, VK_UP, VK_DOWN, VK_DOWN, VK_DOWN, VK_DOWN, VK_DOWN, VK_DOWN, VK_RETURN]);
        assert_eq!((settings::weather_seasons(), settings::season_shuffles()), (Some(1), 2));
        assert!(shot("vanilla").contains("Season mode is off"));
        MENU.lock().unwrap().sel = 9;
        press(&[VK_RIGHT, VK_DELETE]);
        assert!(settings::rain_fix());
        // The menu's own page: keys, size and place.
        press(&[VK_DOWN, VK_DOWN, VK_DOWN, VK_DOWN, VK_DOWN, VK_RETURN, VK_DOWN, VK_DOWN, VK_DOWN, VK_DOWN, VK_DOWN, VK_DOWN]);
        assert_eq!(MENU.lock().unwrap().rows()[6], Row::Key);
        press(&[VK_RIGHT, F12]);
        assert!(MENU.lock().unwrap().open, "F12 is not the key any more");
        assert!(shot("keys").contains("< F3 >"));
        press(&[VK_DELETE]);
        assert_eq!(inputs::key().1, F12);
        // Every size in every place stays on the screen, at both shapes.
        for size in 0..7 {
            for place in 0..5 {
                let s = shot("place");
                for l in s.lines().filter(|l| l.starts_with('R')) {
                    let n: Vec<f32> = l.split(' ').skip(2).take(4).map(|v| v.parse().unwrap()).collect();
                    assert!(n[0] >= 0.0 && n[1] >= 0.0 && n[0] + n[2] <= 1.0 && n[1] + n[3] <= 1.0, "{size} {place}: {l}");
                }
                settings::step(s::PLACE, 1);
            }
            settings::step(s::SIZE, 1);
        }
        assert_eq!((settings::value(s::SIZE), settings::value(s::PLACE)), (3, 0));
        for theme in 0..5 {
            shot(&format!("menu{theme}"));
            settings::step(s::COLOURS, 1);
        }
        assert_eq!((mix(0, 0xFF8040, 0.0), mix(0, 0xFF8040, 1.0), mix(0, 0xFF8040, 0.5)), (0, 0xFF8040, 0x804020));
        // Every text of every page in every language.
        let line = settings::world_line();
        settings::set_world_line("Weather: Sunny -> Thunder & lightning 45% (held: Rain)   Season: Autumn 2\n   Hurricane!".into());
        settings::step(s::RAIN, 1);
        settings::set_missions(vec![(0x1111, "Kidnap".into()), (0x2222, "Fair #158".into())]);
        settings::set_snow_kinds(vec![(0xA, "Fair".into(), false), (0xB, "Rain".into(), true)]);
        settings::step(s::MISSIONS, 1);
        for code in 0..lang::CODES.len() {
            lang::MISSING.lock().unwrap().clear();
            // Nothing of the main page, which does not scroll, runs into the help below it.
            let rows: usize = PARTS.iter().map(|p| p.1.len()).sum();
            assert!(rows as f32 * ROW + PARTS.len() as f32 * HEADING <= BODY + 1e-4, "{rows} rows");
            for page in [Page::Main, Page::Seasons, Page::Preview, Page::Chances, Page::Menu, Page::Snow, Page::Types, Page::SnowDry, Page::SnowRain, Page::SnowMissions] {
                let n = { let mut m = MENU.lock().unwrap(); m.page = page; m.rows().len() };
                for sel in 0..n {
                    { let mut m = MENU.lock().unwrap(); m.sel = sel; m.said = ""; }
                    shot(&format!("lang_{code}_{page:?}_{sel}"));
                }
            }
            for said in SAID {
                MENU.lock().unwrap().said = said;
                shot(&format!("lang_{code}_said_{}", said.len()));
            }
            for (i, p) in [Problem::Vodka, Problem::Taken, Problem::OtherBuild, Problem::Failed].into_iter().enumerate() {
                set_problem(Some(p));
                shot(&format!("lang_{code}_problem_{i}"));
            }
            set_problem(None);
            settings::CHOICES.iter().flat_map(|c| c.choices).for_each(|c| { tr(c); });
            let missing = lang::MISSING.lock().unwrap().clone();
            let known = |t: &str| t.len() < 3 || ["florida overhaul", "vice city"].contains(&t) || t.starts_with(|c: char| c.is_ascii_digit())
                || (t.starts_with('x') && t.len() == 4) || lang::CODES.contains(&t);
            assert!(missing.iter().all(|t| known(t)), "{code}: {:?}", missing.iter().filter(|t| !known(t)).collect::<Vec<_>>());
            settings::step(s::LANGUAGE, 1);
        }
        settings::set_world_line(line);
        settings::step(s::RAIN, -1);
        settings::step(s::MISSIONS, -1);
        MENU.lock().unwrap().page = Page::Menu;
        press(&[VK_BACK]);
        MENU.lock().unwrap().sel = 12;
        press(&[VK_LEFT, VK_LEFT]);
        assert_eq!(settings::day_night_length(), (0.5, 1.0));
        shot("half");
        press(&[VK_DELETE]);
        assert_eq!(settings::day_night_length(), (1.0, 1.0));
        // Reset asks once.
        press(&[VK_DOWN, VK_DOWN, VK_RETURN, VK_UP, VK_RETURN]);
        assert_eq!(settings::weather_seasons(), Some(1));
        press(&[VK_UP, VK_DOWN, VK_RETURN]);
        assert_eq!(settings::weather_seasons(), Some(1), "moving away takes the first press back");
        press(&[VK_RETURN]);
        assert_eq!((settings::weather_seasons(), settings::seasons_allowed(), settings::season_days()), (Some(2), 0xFF, Some(2)));
        // After a reset: the Florida overhaul, its own weather in every season, rare hurricanes.
        let florida = settings::Types { florida: true, ..settings::Types::default() };
        assert_eq!((settings::weather_types(), settings::hurricanes()), (florida, settings::Hurricanes::Rare));
        press(&[VK_BACK]);
        set_problem(Some(Problem::Taken));
        assert!(shot("taken").contains("another weather fix"));
        set_problem(Some(Problem::Vodka));
        assert!(shot("problem").contains("turn off Dynamic Weather Fix"));
        set_problem(None);
        // Snow: from the main page; how often in dry weather and instead of rain.
        MENU.lock().unwrap().sel = 11;
        press(&[VK_RETURN]);
        assert_eq!(MENU.lock().unwrap().page, Page::Snow);
        press(&[VK_RIGHT, VK_DOWN, VK_RIGHT, VK_DOWN, VK_DOWN]);
        let snow = settings::snow();
        assert_eq!((snow.when, snow.dry, snow.rain), (crate::snow::When::Winter, 5, 100));
        assert!(shot("snow").contains("< 100% >"));
        // The dry weathers' list: one kind off, then back on the row it came from.
        press(&[VK_UP, VK_RETURN]);
        assert_eq!({ let m = MENU.lock().unwrap(); (m.page, m.rows()) }, (Page::SnowDry, vec![Row::SnowKind(0xA)]));
        press(&[VK_RETURN]);
        assert!(!settings::ticked(settings::Ticks::SnowKinds, 0xA));
        press(&[VK_BACK]);
        assert_eq!({ let m = MENU.lock().unwrap(); (m.page, m.sel) }, (Page::Snow, 2));
        assert!(shot("snow_dry_set").contains("1 set"));
        // The rainy ones, then rain at 0%: that list does not open.
        press(&[VK_DOWN, VK_DOWN, VK_RETURN]);
        assert_eq!({ let m = MENU.lock().unwrap(); (m.page, m.rows()) }, (Page::SnowRain, vec![Row::SnowKind(0xB)]));
        press(&[VK_BACK, VK_UP, VK_RIGHT, VK_DOWN, VK_RETURN]);
        assert_eq!(settings::snow().rain, 0);
        assert_eq!({ let m = MENU.lock().unwrap(); (m.page, m.said) }, (Page::Snow, "Snow instead of rain is 0%."));
        // The mission weathers: not while there is no snow for them, then their own list.
        press(&[VK_DOWN, VK_DOWN, VK_DOWN, VK_RETURN]);
        assert_eq!({ let m = MENU.lock().unwrap(); (m.page, m.said) }, (Page::Snow, "Snow in missions and Mission weathers are both off."));
        press(&[VK_UP, VK_RETURN, VK_DOWN, VK_RETURN]);
        assert_eq!(MENU.lock().unwrap().page, Page::SnowMissions);
        press(&[VK_RETURN]);
        assert!(!settings::ticked(settings::Ticks::SnowMissions, 0x1111) && settings::mission_on(0x1111), "a list of its own");
        press(&[VK_DELETE]);
        assert!(settings::ticked(settings::Ticks::SnowMissions, 0x1111));
        press(&[VK_BACK, VK_UP, VK_UP, VK_RETURN]);
        assert!(settings::snow().christmas && settings::snow().missions);
        press(&[VK_BACK]);
        assert!(shot("snow_main").contains("winter only   >"));
        // Weather types: mission weathers on, then one of them off.
        settings::set_missions(vec![(0x1111, "Kidnap".into()), (0x2222, "Fair #158".into())]);
        MENU.lock().unwrap().sel = 8;
        press(&[VK_RETURN]);
        assert_eq!({ let m = MENU.lock().unwrap(); (m.page, m.rows().len()) }, (Page::Types, 2));
        // Every season is the default: Right goes back to their season.
        press(&[VK_RIGHT, VK_DOWN, VK_RETURN]);
        assert!(!settings::every_season() && settings::mission_weathers());
        assert_eq!(MENU.lock().unwrap().rows().len(), 4);
        press(&[VK_DOWN, VK_DOWN, VK_RETURN]);
        assert!(settings::mission_on(0x1111) && !settings::mission_on(0x2222));
        assert!(shot("types").contains("< off >"));
        press(&[VK_DELETE]);
        assert!(settings::mission_on(0x2222));
        press(&[VK_BACK]);
        assert!(shot("types_main").contains("2 set"));
        // The weather preview lists every type too: Enter holds it, again lets go.
        settings::set_type_names(vec![(3, "Fog #3".into()), (20, "Rain #20".into())]);
        {
            let mut m = MENU.lock().unwrap();
            m.go(Page::Preview);
            let at = m.rows().iter().position(|r| *r == Row::Type(20)).expect("type 20 listed");
            m.sel = at;
        }
        press(&[VK_RETURN]);
        assert_eq!(settings::preview_type(), Some(20));
        assert!(shot("preview_type").contains("Rain #20"));
        press(&[VK_RETURN]);
        assert_eq!(settings::preview_type(), None);
        press(&[VK_BACK]);
        settings::reset();
    }
}
