//! The menu: drawn on ViceHook's overlay, worked with the keyboard or a pad.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, GetForegroundWindow, GetWindowThreadProcessId};

use crate::lang::{self, tr};
use crate::names::Group;
use crate::settings::{self, CHOICES, Mark};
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
    /// With native snow ([`SNOW_PAGES`]): under Snow, and the bubble and the rain on the main page.
    SnowTracks,
    SnowMarks,
    SnowCars,
    SnowFall,
    Bubble,
    Rain,
    /// Under Preview: the single weather types ([`TYPE_PAGES`]).
    Winter,
    Spring,
    Summer,
    Autumn,
    Missions,
    NoSeason,
    Basic,
    /// Which weathers each season has ([`SEASON_PAGES`]).
    Weathers,
    InWinter,
    InSpring,
    InSummer,
    InAutumn,
}
const PAGES: usize = Page::InAutumn as usize + 1;

/// A marked choice left sooner than this was only passed: it keeps its mark.
const READ: Duration = Duration::from_millis(1000);
const NEW_DEFAULT: &str = "New default: {}";

/// A mark's word, in capitals as it is written.
fn mark_word(mark: Mark) -> &'static str {
    tr(match mark {
        Mark::New => "NEW",
        Mark::Changed => "CHANGED",
    })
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
    /// One weather type of all 168, by its number (on the preview's pages).
    Type(usize),
    /// A mission weather, by its own name hash: ticked or not.
    Mission(u32),
    /// A kind of weather, by its hash: it can bring snow or not.
    SnowKind(u32),
    /// A mission weather, by its own name hash: it can have snow or not.
    SnowMission(u32),
    /// A whole season (one of [`SEASON_PAGES`]): it comes or not.
    Comes(usize),
    /// A kind of weather in one of these, by its hash: it can come then or not.
    ComesIn(usize, u32),
}

/// The main page, each part under its heading (see [`part`]).
const PARTS: [(&str, &[Row]); 4] = [
    ("Seasons", &[
        Row::Choice(s::MODE),
        Row::Choice(s::FLOW),
        Row::Open(Page::Weathers),
        Row::Choice(s::DAYS),
        Row::Choice(s::AFTER),
        Row::Choice(s::CHANCE),
        Row::Open(Page::Seasons),
        Row::Shuffle,
    ]),
    ("Weather", &[
        Row::Open(Page::Rain),
        Row::Open(Page::Snow),
        Row::Open(Page::Bubble),
        Row::Open(Page::Chances),
        Row::Open(Page::Types),
        Row::Choice(s::RAIN_FIX),
        Row::Open(Page::Preview),
    ]),
    ("Time", &[Row::Choice(s::DAY), Row::Choice(s::NIGHT)]),
    ("Menu", &[Row::Open(Page::Menu)]),
];
/// The rows of a part that do something: the bubble needs native snow, and all of the rain's page but the rain fix. That
/// is here without.
fn part(rows: &[Row]) -> impl Iterator<Item = Row> {
    let native = crate::snow::native::present();
    rows.iter().copied().filter(move |r| match r {
        Row::Open(Page::Bubble | Page::Rain) => native,
        Row::Choice(s::RAIN_FIX) => !native,
        _ => true,
    })
}
const CHANCES: [Row; 9] = [
    Row::Choice(s::FLOW_OVERRIDE),
    Row::Choice(s::RAIN),
    Row::Choice(s::RAIN_LENGTH),
    Row::Choice(s::RAIN_WHERE),
    Row::Choice(s::DRY_RAIN),
    Row::Choice(s::STORMS),
    Row::Choice(s::FOG),
    Row::Choice(s::CLOUDS),
    Row::Choice(s::HURRICANES),
];
/// Whether this one of them counts for nothing now, as the weather flow goes by its own.
fn overridden(i: usize) -> bool {
    [s::RAIN, s::RAIN_LENGTH, s::RAIN_WHERE, s::DRY_RAIN, s::STORMS, s::FOG, s::CLOUDS].contains(&i) && settings::flow_decides()
}
const MENU_ROWS: [Row; 10] = [
    Row::Choice(s::LANGUAGE),
    Row::Choice(s::COLOURS),
    Row::Choice(s::SIZE),
    Row::Choice(s::PLACE),
    Row::Choice(s::OPACITY),
    Row::Choice(s::CLOCK),
    Row::Choice(s::CHECK_UPDATES),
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
/// snow or a dry weather brings it. What it is like and what is left in it, when it is there
/// and how it lies; the most on pages of their own, so that none has to scroll.
const NATIVE_SNOW_ROWS: [Row; 12] = [
    Row::Choice(s::SNOW),
    Row::Choice(s::SNOW_TYPE),
    Row::Open(Page::SnowTracks),
    Row::Open(Page::SnowMarks),
    Row::Open(Page::SnowCars),
    Row::Open(Page::SnowFall),
    Row::Choice(s::CHRISTMAS),
    Row::Choice(s::SNOW_MISSIONS),
    Row::Open(Page::SnowMissions),
    Row::Choice(s::SNOW_GROUND),
    Row::Choice(s::SNOW_STRENGTH),
    Row::Choice(s::DRY_SEA),
];
/// Those pages, the bubble's and the rain's: the rows of each, its name, and the help of the row that opens it.
const SNOW_PAGES: [(Page, &[Row], &str, &str); 6] = [
    (Page::SnowTracks, &[
        Row::Choice(s::TRACKS),
        Row::Choice(s::YOUR_TRACKS_STAY),
        Row::Choice(s::YOUR_TRACKS_SNOWING),
        Row::Choice(s::TRACKS_STAY),
        Row::Choice(s::TRACKS_SNOWING),
        Row::Choice(s::TRACKS_CARS),
        Row::Choice(s::NEVER_BARE),
    ], "Tire tracks", "How far you see them, and how long they stay."),
    (Page::SnowMarks, &[
        Row::Choice(s::FOOTPRINTS),
        Row::Choice(s::MARKS),
        Row::Choice(s::HELI),
        Row::Choice(s::HELI_HIGH),
        Row::Choice(s::BARE_STAYS),
    ], "Footprints and marks", "Footprints, marks of parked cars and fires, and helicopter wind."),
    (Page::SnowCars, &[
        Row::Choice(s::SNOW_CARS),
        Row::Choice(s::POWDER),
    ], "Cars", "Snow that lies on cars, and snow that blows off them."),
    (Page::SnowFall, &[
        Row::Choice(s::SNOW_AMOUNT),
        Row::Choice(s::SNOW_QUICK),
        Row::Choice(s::SNOW_FAR),
        Row::Choice(s::SNOW_RAIN),
        Row::Open(Page::SnowRain),
        Row::Choice(s::SNOW_DRY),
        Row::Open(Page::SnowDry),
    ], "Falling snow", "How much snow falls, how fast and how far around you, and which weathers bring it."),
    (Page::Bubble, &[
        Row::Choice(s::BUBBLE),
        Row::Choice(s::BUBBLE_RADIUS),
        Row::Choice(s::BUBBLE_STAY),
        Row::Choice(s::BUBBLE_RADIUS_SNOWING),
        Row::Choice(s::BUBBLE_STAY_SNOWING),
    ], "Bubble around you", CHOICES[s::BUBBLE].help),
    (Page::Rain, &[
        Row::Choice(s::RAIN_FIX),
        Row::Choice(s::RAIN_FAR),
        Row::Choice(s::RAIN_SEEN),
        Row::Choice(s::RAIN_QUICK),
        Row::Choice(s::ROADS_WET),
        Row::Choice(s::WET_BY_WEATHER),
        Row::Choice(s::ROADS_DRY),
        Row::Choice(s::DRY_BY_WEATHER),
    ], "Rain", "How far, how well and how fast it is seen to fall, and how roads get wet and dry."),
];

/// Said to be experimental: snow as a whole, and the tracks in it.
const EXPERIMENTAL: [Row; 4] = [Row::Open(Page::Snow), Row::Choice(s::SNOW), Row::Open(Page::SnowTracks), Row::Choice(s::TRACKS)];

const OF_A_SEASON: &str = "The game's weathers for this season, one by one.";
/// The weather preview's pages of single weather types: what each has, its name and help.
const TYPE_PAGES: [(Page, Group, &str, &str); 7] = [
    (Page::Winter, Group::Winter, "Winter", OF_A_SEASON),
    (Page::Spring, Group::Spring, "Spring", OF_A_SEASON),
    (Page::Summer, Group::Summer, "Summer", OF_A_SEASON),
    (Page::Autumn, Group::Autumn, "Autumn", OF_A_SEASON),
    (Page::Missions, Group::Missions, "Mission weathers", "The missions' own weathers, one by one."),
    (Page::NoSeason, Group::NoSeason, "Without a season", "Weathers made for no season. Winter 1 has some of them."),
    (Page::Basic, Group::Basic, "Basic weathers", "Simple ones no season has, such as hail and a sandstorm."),
];

/// The pages under "Weathers of each season", in the order of the settings' lists.
const SEASON_PAGES: [(Page, &str); 4] =
    [(Page::InWinter, "Winter"), (Page::InSpring, "Spring"), (Page::InSummer, "Summer"), (Page::InAutumn, "Autumn")];

/// The name of one of these pages, and the help of the row that opens it.
fn about(page: Page) -> (&'static str, &'static str) {
    let snow = SNOW_PAGES.iter().map(|p| (p.0, p.2, p.3));
    let types = TYPE_PAGES.iter().map(|p| (p.0, p.2, p.3));
    let seasons = SEASON_PAGES.iter().map(|p| (p.0, p.1, "Which weathers can come then, and whether the season comes at all."));
    let weathers = (Page::Weathers, "Weathers of each season", "Winter, spring, summer and autumn: which weathers can come then.");
    let mut all = snow.chain(types).chain(seasons).chain([weathers]);
    all.find(|p| p.0 == page).map_or(("", ""), |p| (p.1, p.2))
}

/// The Snow page's rows: native snow's when it runs, else the hail flakes'.
fn snow_rows() -> Vec<Row> {
    if crate::snow::native::present() { NATIVE_SNOW_ROWS.to_vec() } else { SNOW_ROWS.to_vec() }
}

/// The Weather types page's rows, but for the mission weathers one by one: those follow the last.
/// Blood needs native snow.
fn types_rows() -> impl Iterator<Item = Row> {
    let blood = crate::snow::native::present().then_some(Row::Choice(s::BLOOD));
    [blood, Some(Row::Choice(s::MISSIONS))].into_iter().flatten()
}

/// Whether weathers of this kind belong to one of the [`SEASON_PAGES`]' seasons: the game has them then. Hurricanes come
/// by an option of their own: to summer and autumn.
fn is_its_own(season: usize, kind: u32) -> bool {
    if kind == settings::HURRICANE_KIND { season >= 2 } else { settings::seasons_own(season, kind) }
}

/// Whether the menu can have weathers of this kind in that season: with those of every season each, else only its own.
/// A hurricane's chance a day is for any season.
fn can_come(season: usize, kind: u32) -> bool {
    let any_day = || kind == settings::HURRICANE_KIND && matches!(settings::hurricanes(), settings::Hurricanes::Chance(_));
    settings::every_season() || is_its_own(season, kind) || any_day()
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
const BODY: f32 = ROW * 17.0 + HEADING * 4.0;
/// Rows on screen at once where there are no headings; a longer list scrolls.
const VISIBLE: usize = (BODY / ROW) as usize;

fn visible() -> usize {
    #[cfg(test)]
    if let Some(rows) = tests::ROOM.get() {
        return rows;
    }
    VISIBLE
}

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

/// ViceHook since 0.30.0 (VISE since 0.9.8) tells only that a key went down or up.
const NO_REPEATS: u32 = 30 << 8;
/// How long an arrow key is held until the menu repeats it: with that ViceHook...
const FIRST: Duration = Duration::from_millis(400);
/// ...and with an older one. VISE's repeats a held key itself, from 425 ms and a frame on:
/// it comes first then. Others never do.
const FIRST_OLD: Duration = Duration::from_millis(700);
/// A key that never reads as down repeats no longer than this without its going up.
const BLIND: Duration = Duration::from_secs(10);

/// An arrow key held down.
#[derive(Clone, Copy)]
struct Arrow {
    key: u32,
    since: Instant,
    /// When it repeats next; `None` once ViceHook has repeated it: then that does.
    at: Option<Instant>,
    /// It has read as down since it was pressed, so when it reads as up, it is.
    seen: bool,
    /// Frames since it was pressed.
    frames: u32,
}

fn arrow(key: u32) -> Option<Do> {
    Some(match key {
        VK_UP => Do::Up,
        VK_DOWN => Do::Down,
        VK_LEFT => Do::Left,
        VK_RIGHT => Do::Right,
        _ => return None,
    })
}

struct Menu {
    open: bool,
    page: Page,
    sel: usize,
    /// Where the main page was left.
    main_sel: usize,
    top: usize,
    dirty: bool,
    /// When something was last done in it.
    done: Option<Instant>,
    /// The choice selected, since when, and whether it was changed since.
    on: Option<(usize, Instant, bool)>,
    /// Lost its mark in this session: its row keeps the room for it.
    noted: [bool; CHOICES.len()],
    /// The pages opened in this session: their marks are gone.
    opened: [bool; PAGES],
    problem: Option<Problem>,
    /// Said under the list until the next press.
    said: &'static str,
    /// Reset was pressed once: the next press does it.
    sure: bool,
    /// A pad direction held: since when it repeats.
    repeat: Option<(u32, Instant)>,
    /// An arrow key held.
    arrow: Option<Arrow>,
    /// The last Shuffle: the next only after `SHUFFLE_GAP`.
    shuffled: Option<Instant>,
}

static MENU: Mutex<Menu> = Mutex::new(CLOSED);
const CLOSED: Menu = Menu {
    open: false,
    page: Page::Main,
    sel: 0,
    main_sel: 0,
    top: 0,
    dirty: false,
    done: None,
    on: None,
    noted: [false; CHOICES.len()],
    opened: [false; PAGES],
    problem: None,
    said: "",
    sure: false,
    repeat: None,
    arrow: None,
    shuffled: None,
};

impl Menu {
    fn rows(&self) -> Vec<Row> {
        Self::rows_of(self.page)
    }

    fn rows_of(page: Page) -> Vec<Row> {
        match page {
            Page::Main => PARTS.iter().flat_map(|p| part(p.1)).collect(),
            Page::Menu => MENU_ROWS.to_vec(),
            Page::Chances => CHANCES.to_vec(),
            Page::Snow => snow_rows(),
            Page::Seasons => (0..8).map(Row::Season).chain([Row::Shuffle]).collect(),
            Page::Preview => {
                // Never an empty page: they come once the world is loaded, as the kinds do.
                let pages = TYPE_PAGES.iter().filter(|p| !settings::types_for(p.1).is_empty());
                std::iter::once(Row::PreviewOff)
                    .chain(pages.map(|p| Row::Open(p.0)))
                    .chain(settings::kinds().into_iter().map(|(k, n)| Row::Kind(k, n)))
                    .collect()
            }
            Page::Winter | Page::Spring | Page::Summer | Page::Autumn | Page::Missions | Page::NoSeason | Page::Basic => {
                TYPE_PAGES.iter().filter(|p| p.0 == page).flat_map(|p| settings::types_for(p.1)).map(Row::Type).collect()
            }
            Page::Weathers => std::iter::once(Row::Choice(s::WEATHERS_FROM)).chain(SEASON_PAGES.iter().map(|p| Row::Open(p.0))).collect(),
            Page::InWinter | Page::InSpring | Page::InSummer | Page::InAutumn => {
                let season = SEASON_PAGES.iter().position(|p| p.0 == page).unwrap_or(0);
                std::iter::once(Row::Comes(season)).chain(settings::season_kinds().into_iter().map(|k| Row::ComesIn(season, k.0))).collect()
            }
            Page::SnowTracks | Page::SnowMarks | Page::SnowCars | Page::SnowFall | Page::Bubble | Page::Rain => {
                SNOW_PAGES.iter().filter(|p| p.0 == page).flat_map(|p| p.1.iter().copied()).collect()
            }
            Page::SnowDry | Page::SnowRain => {
                let wet = page == Page::SnowRain;
                settings::snow_kinds().into_iter().filter(|k| k.2 == wet).map(|k| Row::SnowKind(k.0)).collect()
            }
            Page::SnowMissions => settings::missions().into_iter().map(|m| Row::SnowMission(m.0)).collect(),
            Page::Types => {
                let missions = settings::mission_weathers().then(settings::missions).unwrap_or_default();
                types_rows().chain(missions.into_iter().map(|m| Row::Mission(m.0))).collect()
            }
        }
    }

    fn go(&mut self, page: Page) {
        if self.page == Page::Main {
            self.main_sel = self.sel;
        }
        self.page = page;
        self.opened[page as usize] = true;
        self.top = 0;
        self.sel = match page {
            Page::Main => self.main_sel,
            // On the weather the preview shows now, or the page it is on.
            _ => self.rows().iter().position(|&r| Self::previewed(r)).unwrap_or(0),
        };
    }

    /// The page that `page` opens from.
    fn parent(page: Page) -> Page {
        let has = |&from: &Page| Self::rows_of(from).contains(&Row::Open(page));
        [Page::Snow, Page::SnowFall, Page::Preview, Page::Weathers].into_iter().find(has).unwrap_or(Page::Main)
    }

    /// Whether the preview shows this row's weather now, or one of the page it opens.
    fn previewed(row: Row) -> bool {
        match row {
            Row::Kind(kind, _) => settings::preview_kind() == Some(kind),
            Row::Type(ty) => settings::preview_type() == Some(ty as i32),
            Row::Open(page) => Self::rows_of(page).into_iter().any(Self::previewed),
            _ => false,
        }
    }

    /// Where the selection is now. A marked choice keeps its mark while it is selected;
    /// left after being looked at, or changed, it is seen, and kept so in the ini.
    fn land(&mut self, now: Instant) {
        let on = match self.rows().get(self.sel) {
            Some(&Row::Choice(i)) if self.open => Some(i),
            _ => None,
        };
        if self.on.map(|on| on.0) == on {
            return;
        }
        if let Some(i) = self.looked(now)
            && settings::see(i)
        {
            self.noted[i] = true;
            self.dirty = true;
        }
        self.on = on.map(|i| (i, now, false));
    }

    /// The selected choice, once it was looked at or changed.
    fn looked(&self, now: Instant) -> Option<usize> {
        self.on.filter(|on| on.2 || now.saturating_duration_since(on.1) >= READ).map(|on| on.0)
    }

    /// The selected choice was changed.
    fn touched(&mut self) {
        self.land(Instant::now());
        if let Some(on) = &mut self.on {
            on.2 = true;
        }
    }

    /// Whether to write the ini with the menu still open, as some quit the game that way:
    /// once nothing was pressed for a while. What is selected and was looked at counts as
    /// seen there, its mark stays in the menu until it is left.
    fn save_open(&mut self, now: Instant) -> bool {
        if self.done.is_some_and(|t| now.saturating_duration_since(t) <= Duration::from_secs(2)) {
            return false;
        }
        self.land(now);
        self.dirty |= self.looked(now).is_some_and(settings::look);
        std::mem::take(&mut self.dirty)
    }

    /// A row's mark: a choice's until it is seen; a page's while a choice on it has one,
    /// until the page is opened, and while a page that opens from it has one.
    fn mark(&self, row: Row) -> Option<Mark> {
        match row {
            Row::Choice(i) => settings::mark(i),
            Row::Open(page) => {
                let opened = self.opened[page as usize];
                let rows = Self::rows_of(page).into_iter().filter(|r| !opened || matches!(r, Row::Open(_)));
                rows.filter_map(|r| self.mark(r)).min_by_key(|&m| m != Mark::New)
            }
            _ => None,
        }
    }

    fn close(&mut self) {
        self.open = false;
        self.land(Instant::now());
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
        self.done = Some(Instant::now());
        let sure = std::mem::take(&mut self.sure);
        let rows = self.rows();
        self.sel = self.sel.min(rows.len() - 1);
        let by = if what == Do::Left { -1 } else { 1 };
        match what {
            Do::Up => self.sel = (self.sel + rows.len() - 1) % rows.len(),
            Do::Down => self.sel = (self.sel + 1) % rows.len(),
            Do::Back if self.page == Page::Main => self.close(),
            Do::Back => {
                let from = self.page;
                self.go(Self::parent(from));
                // On the row it was opened from.
                self.sel = self.rows().iter().position(|r| *r == Row::Open(from)).unwrap_or(self.sel);
            }
            Do::Default => {
                let changed = match rows[self.sel] {
                    Row::Choice(i) => settings::to_default(i),
                    Row::Key => inputs::set_key(inputs::defaults().0),
                    Row::Pad => inputs::set_pad(inputs::defaults().1),
                    Row::Season(rank) => settings::season_to_default(rank),
                    Row::Mission(hash) => settings::tick_to_default(settings::Ticks::Missions, hash),
                    Row::SnowKind(hash) => settings::tick_to_default(settings::Ticks::SnowKinds, hash),
                    Row::SnowMission(hash) => settings::tick_to_default(settings::Ticks::SnowMissions, hash),
                    Row::Comes(season) => !settings::season_comes(season as u8) && settings::let_season_come(season as u8, true),
                    Row::ComesIn(season, kind) => settings::season_kind_to_default(season, kind),
                    _ => return,
                };
                self.dirty |= changed;
                if changed {
                    self.touched();
                }
                self.said = "Back to the default.";
            }
            Do::Left | Do::Right | Do::Ok => match rows[self.sel] {
                Row::Choice(s::FLOW_OVERRIDE) if settings::weather_flow().is_none() => self.said = "Weather flow is off.",
                Row::Choice(i) if overridden(i) => self.said = "Override Weather flow is off.",
                Row::Choice(s::RAIN_WHERE) if settings::value(s::RAIN) == 0 => {}
                Row::Choice(s::DRY_RAIN) if settings::value(s::MODE) != 1 || settings::value(s::RAIN) != 0 => {}
                Row::Choice(s::MISSIONS) if settings::weather_flow().is_some() => {}
                // Without the snow season no rain turns to snow (White Christmas snows whatever the %).
                Row::Choice(s::SNOW_RAIN | s::SNOW_DRY) if settings::value(s::SNOW) == 0 => self.said = "Snow season is off.",
                Row::Choice(i) => {
                    settings::step(i, by);
                    self.dirty = true;
                    self.touched();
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
                Row::Comes(season) => {
                    let on = settings::season_comes(season as u8);
                    if settings::let_season_come(season as u8, !on) {
                        self.dirty = true;
                        if settings::value(s::MODE) == 0 {
                            self.said = "Season mode is off: choose another one first.";
                        }
                    } else {
                        self.said = "One season has to stay on.";
                    }
                }
                Row::ComesIn(_, settings::HURRICANE_KIND) if settings::hurricanes() == settings::Hurricanes::Off => self.said = "Hurricanes are off: see Weather chances.",
                Row::ComesIn(season, kind) if !can_come(season, kind) => self.said = "The game has none then: set Weathers from to every season.",
                Row::ComesIn(season, kind) => {
                    let on = settings::comes_in(season, kind);
                    // A hurricane is no weather for every day: another one has to be there.
                    let stays = |k: u32| ![kind, settings::HURRICANE_KIND].contains(&k) && can_come(season, k) && settings::comes_in(season, k);
                    if on && kind != settings::HURRICANE_KIND && !settings::season_kinds().iter().any(|k| stays(k.0)) {
                        self.said = "One weather has to stay on.";
                    } else {
                        settings::let_come(season, kind, !on);
                        self.dirty = true;
                    }
                }
                _ => {}
            },
            Do::Toggle => {}
        }
        self.land(Instant::now());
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
                self.again(WHAT.iter().find(|w| w.0 == bit).map_or(Do::Up, |w| w.1));
            }
        }
    }

    /// A held direction once more: round the list's end only on a new press.
    fn again(&mut self, what: Do) {
        let last = self.rows().len() - 1;
        if !((what == Do::Up && self.sel == 0) || (what == Do::Down && self.sel >= last)) {
            self.act(what);
        }
    }

    /// ViceHook told that `key` went down; `again`: that it was down already.
    fn key_down(&mut self, key: u32, again: bool, now: Instant) {
        self.arrow = match self.arrow {
            _ if !self.open || arrow(key).is_none() => None,
            Some(held) if again && held.key == key => Some(Arrow { at: None, ..held }),
            _ => Some(Arrow { key, since: now, at: Some(now), seen: false, frames: 0 }),
        };
    }

    /// An arrow key held, once per frame, as a pad's direction; `first`: for how long before
    /// it repeats. `down`: whether a key is down now, as its going up is not always told (the
    /// window left meanwhile). VISE's ViceHook tells plugins the truth there, but the other
    /// one says "up" for each key kept from the game: that tells every going up itself.
    fn held_key(&mut self, now: Instant, first: Duration, down: impl FnOnce(u32) -> bool) {
        let Some(mut held) = self.arrow else { return };
        let down = down(held.key);
        held.seen |= down;
        held.frames = held.frames.saturating_add(1);
        let gone = !down && (held.seen || now.duration_since(held.since) > BLIND);
        // Not read as down yet: after a slow frame its going up may still be on the way.
        let sure = down || held.frames > 2;
        let due = sure && held.at.is_some_and(|at| now >= at.max(held.since + first));
        if due {
            held.at = Some(now + Duration::from_millis(90));
        }
        self.arrow = (self.open && !gone).then_some(held);
        if let (true, Some(what)) = (due && self.arrow.is_some(), arrow(held.key)) {
            self.again(what);
        }
    }

    /// Label, value and help in the menu's language, and whether the value is
    /// not the default.
    fn label(&self, row: Row) -> (String, String, String, bool) {
        let all = |label: &str, value: String, help: &str, changed| (tr(label).to_owned(), value, tr(help).to_owned(), changed);
        let shown = |v: &str| tr(v).to_owned();
        match row {
            Row::Choice(s::FLOW_OVERRIDE) if settings::weather_flow().is_none() => {
                all(CHOICES[s::FLOW_OVERRIDE].label, "-".into(), "Weather flow is off.", false)
            }
            Row::Choice(i) if overridden(i) => all(CHOICES[i].label, "-".into(), "Weather flow goes by its own: Override Weather flow is off.", false),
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
            Row::Choice(i @ s::MISSIONS) if settings::weather_flow().is_some() => {
                all(CHOICES[i].label, "-".into(), "Weather flow has none of the missions' weathers.", false)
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
            // Where a newer version is out, that is said instead.
            Row::Choice(s::CHECK_UPDATES) if crate::update::news().is_some() => {
                let c = &CHOICES[s::CHECK_UPDATES];
                (tr(c.label).to_owned(), shown(c.choices[usize::from(settings::value(s::CHECK_UPDATES))]), crate::update::news().unwrap_or_default(), true)
            }
            Row::Choice(i) => {
                let c = &CHOICES[i];
                let v = settings::value(i);
                let mut value = if i == s::LANGUAGE { lang::name(v) } else { shown(c.choices[usize::from(v)]) };
                // (There is no room for that beside its mark.)
                if i == s::FLOW && v == c.default && settings::mark(i).is_none() {
                    value += &format!(" ({})", tr("recommended"));
                }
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
                let counts = |i: usize| i != s::RAIN_WHERE && !overridden(i) && (i != s::FLOW_OVERRIDE || settings::weather_flow().is_some());
                let set = CHANCES.iter().filter(|r| matches!(r, Row::Choice(i) if counts(*i) && settings::value(*i) != CHOICES[*i].default)).count();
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
                let set = types_rows().filter(|r| matches!(r, Row::Choice(i) if settings::value(*i) != CHOICES[*i].default)).count();
                let value = if set == 0 { ">".into() } else { format!("{}   >", lang::fill("{} set", &[&set.to_string()])) };
                all("Weather types", value, "The missions' weathers in free roam too, and blood.", set != 0)
            }
            Row::Open(Page::Weathers) => {
                let (label, help) = about(Page::Weathers);
                let set = settings::value(s::WEATHERS_FROM) != CHOICES[s::WEATHERS_FROM].default;
                let changed = |season| settings::season_kinds().iter().filter(|k| !settings::comes_as_at_first(season, k.0)).count();
                let set = usize::from(set) + (0..SEASON_PAGES.len()).map(changed).sum::<usize>();
                let value = if set == 0 { ">".into() } else { format!("{}   >", lang::fill("{} set", &[&set.to_string()])) };
                all(label, value, help, set != 0)
            }
            Row::Open(page) if SEASON_PAGES.iter().any(|p| p.0 == page) => {
                let (label, help) = about(page);
                let season = SEASON_PAGES.iter().position(|p| p.0 == page).unwrap_or(0);
                let kinds: Vec<_> = settings::season_kinds().into_iter().filter(|k| can_come(season, k.0)).collect();
                let on = kinds.iter().filter(|k| settings::comes_in(season, k.0)).count();
                let changed = kinds.iter().any(|k| !settings::comes_as_at_first(season, k.0));
                match settings::season_comes(season as u8) {
                    false => all(label, format!("{}   >", tr("off")), help, true),
                    // They come once the world is loaded.
                    true if kinds.is_empty() => all(label, ">".into(), help, false),
                    true => all(label, format!("{}   >", lang::fill("{} of {} on", &[&on.to_string(), &kinds.len().to_string()])), help, changed),
                }
            }
            Row::Comes(season) => {
                let on = settings::season_comes(season as u8);
                let help = "Off: this season never comes. How often it does: see Season chances.";
                all(SEASON_PAGES[season].1, shown(if on { "on" } else { "off" }), help, !on)
            }
            Row::ComesIn(_, settings::HURRICANE_KIND) if settings::hurricanes() == settings::Hurricanes::Off => {
                all("Hurricane", "-".into(), "Hurricanes are off: see Weather chances.", false)
            }
            Row::ComesIn(season, kind) => {
                let name = settings::season_kinds().into_iter().find(|k| k.0 == kind).and_then(|k| k.1).map_or_else(|| format!("{kind:08X}"), |n| tr(n).to_owned());
                let (value, help, changed) = match (can_come(season, kind), settings::comes_in(season, kind)) {
                    (false, _) => ("-".into(), "The game has none then: set Weathers from to every season.", false),
                    (true, on) => {
                        let help = if is_its_own(season, kind) { "On: it can come in this season." } else { "On: it can come in this season. The game itself has none then." };
                        (shown(if on { "on" } else { "off" }), help, !settings::comes_as_at_first(season, kind))
                    }
                };
                let (_, value, help, _) = all("", value, help, changed);
                (name, value, help, changed)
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
            Row::Open(page @ (Page::SnowTracks | Page::SnowMarks | Page::SnowCars | Page::SnowFall | Page::Bubble | Page::Rain)) => {
                let (label, help) = about(page);
                let set = Self::rows_of(page).into_iter().filter(|&r| self.label(r).3).count();
                let value = if set == 0 { ">".into() } else { format!("{}   >", lang::fill("{} set", &[&set.to_string()])) };
                all(label, value, help, set != 0)
            }
            Row::Open(page) if TYPE_PAGES.iter().any(|p| p.0 == page) => {
                let (label, help) = about(page);
                let on = Self::previewed(row);
                all(label, if on { format!("{}   >", tr("now")) } else { ">".into() }, help, on)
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
    let mut menu = MENU.lock().unwrap_or_else(|e| e.into_inner());
    if up {
        menu.arrow = menu.arrow.filter(|held| held.key != key);
        return;
    }
    menu.key_down(key, down, Instant::now());
    if key == inputs::key().1 {
        if !down {
            menu.act(Do::Toggle);
        }
        return;
    }
    let what = match key {
        VK_UP | VK_DOWN | VK_LEFT | VK_RIGHT => {
            let Some(what) = arrow(key) else { return };
            what
        }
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
    let first = if api.hook_version() < NO_REPEATS { FIRST_OLD } else { FIRST };
    // SAFETY: a plain query.
    menu.held_key(Instant::now(), first, |key| unsafe { GetAsyncKeyState(key as i32) } < 0);
    pad::set(menu.open, inputs::pad().1);
    if menu.open {
        api.block(&[VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_RETURN, VK_BACK, VK_DELETE].map(|k| k as i32));
        draw(&mut menu, api);
        // Not only when it is closed: some quit the game with it open.
        if menu.save_open(Instant::now()) {
            settings::save();
        }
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

/// "Sunny -> Rain 45% (held: Rain)" and "heavy snow (Rain)" in the menu's language.
fn weather_now(now: &str) -> String {
    // Snow has the weather's own name behind it.
    let named = |name: &str| match name.strip_suffix(')').and_then(|n| n.split_once(" (")) {
        Some((snow, own)) => format!("{} ({})", tr(snow), tr(own)),
        None => tr(name).to_owned(),
    };
    let (blend, held) = now.split_once(" (held: ").map_or((now, None), |(b, h)| (b, Some(h.trim_end_matches(')'))));
    let mut out = match blend.split_once(" -> ") {
        Some((from, to)) => {
            let (to, part) = to.rsplit_once(' ').unwrap_or((to, ""));
            format!("{} -> {} {part}", named(from), named(to))
        }
        None => named(blend),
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

/// What the menu says while the mod is not running.
fn why_not(p: Problem) -> &'static str {
    match p {
        Problem::Taken => "Not running: another weather fix is on. Turn it off in your|launcher or take the mod out, then start again.",
        Problem::OtherBuild => "Not running: this is not game build 1.0.2.1,|the only one this mod knows.",
        Problem::Failed => "Not running: see DynamicWeatherSeasons.log|next to ViceHook.dll.",
    }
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
    /// A mark's size against its row's, the least it may have, and the room before it.
    const MARK: f32 = 0.7;
    const MARK_LEAST: f32 = 0.0115;
    const MARK_GAP: f32 = 0.6;

    let theme = &THEMES[usize::from(settings::value(s::COLOURS)).min(THEMES.len() - 1)];
    let solid = |rgb: u32| rgb << 8 | 0xFF;
    let (base_ink, dim) = (solid(theme.ink), solid(theme.dim));
    let rows = menu.rows();
    menu.sel = menu.sel.min(rows.len() - 1);
    menu.land(Instant::now());
    let visible = if menu.page == Page::Main { rows.len() } else { visible() };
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
        page => lang::heading(about(page).0),
    };
    pen.text(&title, P, 0.014, 0.024, WHITE, 0);
    let (lines, ink): ([String; 2], u32) = match menu.problem {
        None => (now_lines(), solid(theme.now)),
        Some(p) => {
            (lang::wrap(tr(why_not(p)), 0.0), WARN)
        }
    };
    // A line too long in some language is written a little smaller.
    let fit = |text: &str, size: f32, room: f32| size.min(room / lang::width(text).max(1.0));
    pen.text(&lines[0], P, 0.045, fit(&lines[0], 0.017, LINE), ink, 0);
    pen.text(&lines[1], P, 0.067, fit(&lines[1], 0.017, LINE), ink, 0);

    let mut at = HEAD;
    for (i, &row) in rows.iter().enumerate().skip(menu.top).take(visible) {
        if menu.page == Page::Main
            && let Some((heading, _)) = PARTS.iter().find(|p| part(p.1).next() == Some(row))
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
        let (mut label, value, _, changed) = menu.label(row);
        if EXPERIMENTAL.contains(&row) {
            label.push_str(&format!(" ({})", tr("experimental")));
        }
        let ink = if sel { WHITE } else { base_ink };
        let ty = at + (ROW - TEXT) * 0.4;
        // New or changed: a small word after the label. Its room stays once it
        // is seen, so that the row's size does not jump.
        let mark = menu.mark(row);
        let word = mark
            .or(match row {
                Row::Choice(i) if menu.noted[i] => settings::marked(i),
                _ => None,
            })
            .map_or("", mark_word);
        // Where the label, the word and the value (as it is when chosen) are too wide
        // together, all are written smaller; the word not below a size still read.
        let (mut text, mut small) = (TEXT, TEXT * MARK);
        if !word.is_empty() {
            let (room, value_w) = if value.is_empty() { (LINE, 0.0) } else { (LINE - 0.012, lang::width(&format!("< {value} >"))) };
            let (rest, word_w) = (lang::width(&label) + MARK_GAP + value_w, lang::width(word));
            text = text.min(room / (rest + MARK * word_w));
            small = text * MARK;
            if small < MARK_LEAST {
                small = MARK_LEAST;
                text = TEXT.min((room - small * word_w) / rest);
            }
        }
        let ty = ty + (TEXT - text) * 0.6;
        pen.text(&label, P, ty, text, ink, 0);
        if mark.is_some() {
            pen.text(word, P + (lang::width(&label) + MARK_GAP) * text, ty + (text - small) * 0.7, small, solid(theme.from), 0);
        }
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
                        | Row::Comes(_)
                        | Row::ComesIn(..)
                ) {
                format!("< {value} >")
            } else {
                value
            };
            let size = if word.is_empty() { fit(&value, TEXT, LINE - 0.012 - lang::width(&label) * TEXT) } else { text };
            pen.text(&value, W - P, ty + (text - size) * 0.6, size, if changed { solid(theme.changed) } else { ink }, 2);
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
        // Beside it, how many of those below are marked: in the marks' colour, or in one
        // more where the theme has the same for both.
        let new = rows.iter().skip(menu.top + visible).filter(|&&r| menu.mark(r).is_some()).count();
        let new = if new > 0 { format!("    {}: {new}", tr("More new options below")) } else { String::new() };
        let size = 0.015f32.min(LINE / (lang::width(&more) + lang::width(&new)));
        pen.text(&more, P, HEAD + whole + 0.004, size, solid(theme.to), 0);
        if !new.is_empty() {
            let ink = if theme.from == theme.to { theme.changed } else { theme.from };
            pen.text(new.trim_start(), P + (lang::width(&more) + 1.3) * size, HEAD + whole + 0.004, size, solid(ink), 0);
        }
    }
    let foot = HEAD + BODY;
    let (help, ink) = if menu.said.is_empty() { (menu.label(rows[menu.sel]).2, base_ink) } else { (tr(menu.said).to_owned(), WARN) };
    // A changed default, while it is looked at: a line more under the help.
    let new_default = match rows[menu.sel] {
        Row::Choice(i) if menu.said.is_empty() && (menu.noted[i] || settings::mark(i).is_some()) && settings::marked(i) == Some(Mark::Changed) => {
            let d = CHOICES[i].default;
            let value = if i == s::LANGUAGE { lang::name(d) } else { tr(CHOICES[i].choices[usize::from(d)]).to_owned() };
            Some(lang::fill(NEW_DEFAULT, &[&value]))
        }
        _ => None,
    };
    let [first, second] = lang::wrap(&help, LINE / 0.016);
    let mut lines = vec![(first, ink), (second, ink)];
    // Three lines where two are not enough, a little smaller.
    let small = match &new_default {
        Some(_) => !lines[1].0.is_empty(),
        None => lang::width(&lines[1].0) * 0.0145 > LINE,
    };
    if small {
        let [first, rest] = lang::wrap(&help, LINE / 0.0145);
        let [second, third] = if new_default.is_some() { [rest, String::new()] } else { lang::wrap(&rest, LINE / 0.0145) };
        lines = vec![(first, ink), (second, ink), (third, ink)];
    }
    if let Some(line) = new_default {
        *lines.last_mut().unwrap() = (line, solid(theme.from));
    }
    lines.retain(|l| !l.0.is_empty());
    let (size, ys): (f32, &[f32]) = if small { (0.0145, &[0.006, 0.0225, 0.039]) } else { (0.016, &[0.010, 0.031]) };
    for ((line, ink), y) in lines.iter().zip(ys) {
        pen.text(line, P, foot + y, fit(line, size, LINE), *ink, 0);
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

    thread_local! {
        /// So many rows at once on a test's screen, so that a short page scrolls too.
        pub(super) static ROOM: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    }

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

    /// An ini of 0.8.3 read at the start, native snow on, nothing of the menu used yet.
    fn updated() -> (std::sync::MutexGuard<'static, ()>, Menu) {
        let one = settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        settings::reset();
        crate::snow::native::PRETEND.set(true);
        settings::tests::start_with(Some("falling_snow = winter only\r\n"));
        (one, CLOSED)
    }
    /// The lists as the game gives them: 19 kinds, 168 types, 13 mission weathers, 15 dry
    /// and 10 wet kinds that can bring snow.
    fn world() {
        settings::set_kinds((1..20).map(|k| (k, Some("Thunder & lightning"))).collect());
        settings::set_seasons_own([13, 15, 19, 20].map(|n| (1..n).collect()));
        settings::set_type_names(crate::sky::tests::types());
        settings::set_missions((1..14).map(|m| (m, format!("Airport Finale {m}"))).collect());
        settings::set_snow_kinds((1..26).map(|k| (k, format!("High pressure (cloudy) {k}"), k > 15)).collect());
    }
    /// `from` and every page that can be come to from it.
    fn pages(from: Page) -> Vec<Page> {
        let under = Menu::rows_of(from).into_iter().filter_map(|r| if let Row::Open(page) = r { Some(page) } else { None });
        std::iter::once(from).chain(under.flat_map(pages)).collect()
    }
    fn at(page: Page, row: Row) -> usize {
        Menu::rows_of(page).iter().position(|r| *r == row).unwrap()
    }
    fn select(m: &mut Menu, i: usize, now: Instant) {
        let page = pages(Page::Main).into_iter().find(|&p| Menu::rows_of(p).contains(&Row::Choice(i))).unwrap();
        if m.page != page {
            m.go(page);
        }
        m.sel = at(page, Row::Choice(i));
        m.land(now);
    }

    #[test]
    fn a_page_is_marked_until_it_is_opened() {
        let (_one, mut m) = updated();
        let on = |m: &Menu, page| Menu::rows_of(page).into_iter().filter(|&r| m.mark(r).is_some()).collect::<Vec<_>>();
        let marks = |m: &Menu| on(m, Page::Main);
        let flow = Row::Choice(s::FLOW);
        let [seasons, rain, snow, bubble, chances, types, menu] = [Page::Weathers, Page::Rain, Page::Snow, Page::Bubble, Page::Chances, Page::Types, Page::Menu].map(Row::Open);
        assert_eq!(marks(&m), [flow, seasons, rain, snow, bubble, chances, types, menu]);
        assert_eq!(m.mark(Row::Open(Page::Main)), Some(Mark::New), "through the pages that open from one");
        crate::snow::native::PRETEND.set(false);
        assert_eq!(marks(&m), [flow, seasons, chances, menu], "nothing new on the other Snow page, and no bubble or rain");
        crate::snow::native::PRETEND.set(true);
        m.act(Do::Toggle);
        for (page, new) in [(Page::Bubble, 5), (Page::Rain, 7)] {
            m.sel = at(Page::Main, Row::Open(page));
            m.act(Do::Ok);
            assert_eq!((m.page, on(&m, page).len()), (page, new));
            m.act(Do::Back);
        }
        assert_eq!((m.page, marks(&m)), (Page::Main, vec![flow, seasons, snow, chances, types, menu]));
        m.sel = at(Page::Main, snow);
        m.act(Do::Ok);
        let behind = [Page::SnowTracks, Page::SnowMarks, Page::SnowCars, Page::SnowFall];
        let mut left = behind.map(Row::Open).to_vec();
        left.extend([s::SNOW_STRENGTH, s::DRY_SEA].map(Row::Choice));
        assert_eq!((m.page, on(&m, Page::Snow)), (Page::Snow, left.clone()));
        // Opened, but not the pages behind it: marked until these are opened too.
        for (page, new) in behind.into_iter().zip([7, 5, 2, 3]) {
            m.act(Do::Back);
            assert_eq!((m.page, marks(&m)), (Page::Main, vec![flow, seasons, snow, chances, types, menu]), "{page:?}");
            m.act(Do::Ok);
            m.sel = at(Page::Snow, Row::Open(page));
            m.act(Do::Ok);
            assert_eq!((m.page, on(&m, page).len()), (page, new));
            m.act(Do::Back);
            left.retain(|r| *r != Row::Open(page));
            assert_eq!((m.page, on(&m, Page::Snow)), (Page::Snow, left.clone()));
        }
        m.act(Do::Back);
        assert_eq!((m.page, marks(&m)), (Page::Main, vec![flow, seasons, chances, types, menu]));
        assert_eq!(marks(&CLOSED), [flow, seasons, rain, snow, bubble, chances, types, menu], "again after the next start, for what is still unseen");
        // Both: NEW first.
        settings::tests::ALL.set(Some(Mark::Changed));
        assert_eq!(CLOSED.mark(Row::Open(Page::Snow)), Some(Mark::Changed));
        settings::tests::ALL.set(None);
        settings::tests::start_with(None);
        assert_eq!(marks(&CLOSED), []);
    }

    #[test]
    fn a_choice_is_marked_until_it_was_looked_at_and_left() {
        let (_one, mut m) = updated();
        let marked = |i: usize| settings::mark(i).is_some();
        let kept = |i: usize| settings::tests::ini().lines().filter_map(|l| l.strip_prefix("unseen = ")).any(|l| l.split(", ").any(|k| k == CHOICES[i].key));
        m.act(Do::Toggle);
        m.go(Page::Snow);
        // Passed: nothing is seen, and nothing is to be saved.
        let t = Instant::now();
        let ms = |n: u64| t + Duration::from_millis(n);
        for (n, i) in [s::SNOW_STRENGTH, s::SNOW_FAR, s::SNOW_AMOUNT, s::TRACKS].into_iter().enumerate() {
            select(&mut m, i, ms(n as u64 * 90));
        }
        assert!([s::SNOW_STRENGTH, s::SNOW_FAR, s::SNOW_AMOUNT, s::TRACKS].into_iter().all(marked) && !m.dirty);
        // Looked at for long: marked while it is selected, not after.
        m.land(ms(9000));
        assert!(marked(s::TRACKS));
        select(&mut m, s::FOOTPRINTS, ms(9000));
        assert!(!marked(s::TRACKS) && m.noted[s::TRACKS] && m.dirty && !kept(s::TRACKS) && kept(s::FOOTPRINTS));
        // Saved with the menu open, 2 s after the last press: what is selected keeps its
        // mark in the menu, but is not NEW again if the game is quit now.
        m.done = Some(ms(9000));
        assert!(!m.save_open(ms(10_900)) && kept(s::FOOTPRINTS));
        assert!(m.save_open(ms(11_100)) && marked(s::FOOTPRINTS) && !kept(s::FOOTPRINTS));
        assert!(!m.save_open(ms(12_000)), "once");
        select(&mut m, s::MARKS, ms(12_000));
        assert!(!marked(s::FOOTPRINTS) && m.noted[s::FOOTPRINTS]);
        // Changed, then the menu closed at once.
        select(&mut m, s::HELI, Instant::now());
        m.act(Do::Right);
        assert!(marked(s::HELI));
        m.act(Do::Toggle);
        assert!(!m.open && !marked(s::HELI) && !m.dirty && !kept(s::HELI));
        // Closed at once with nothing done: still marked. Back to the default counts as a change.
        m.act(Do::Toggle);
        m.act(Do::Default);
        m.act(Do::Down);
        assert!(marked(s::HELI_HIGH));
        m.act(Do::Toggle);
        assert!(marked(s::HELI_HIGH) && kept(s::HELI_HIGH));
        settings::reset();
        settings::tests::start_with(None);
    }

    /// Draws the menu: its texts, where each starts and ends, its top and its size (in the
    /// menu's units), and its colour.
    fn drawn(m: &mut Menu) -> Vec<(String, f32, f32, f32, f32, String)> {
        crate::vh::fake::DRAWN.lock().unwrap().clear();
        draw(m, &crate::vh::fake::api());
        let all = crate::vh::fake::DRAWN.lock().unwrap().clone();
        let a = aspect();
        let n = |l: &str, i: usize| l.split(' ').nth(i).unwrap().parse::<f32>().unwrap();
        let (left, top, wide, k) = (n(&all[0], 2), n(&all[0], 3), n(&all[0], 4), n(&all[0], 4) * a / 0.50);
        assert!((wide * a / k - 0.50).abs() < 1e-4);
        let texts = all.iter().filter(|l| l.starts_with('T')).map(|l| {
            let text = l.splitn(8, ' ').nth(7).unwrap().trim_matches(['\u{202B}', '\u{202C}']);
            let (x, size) = ((n(l, 2) - left) * a / k, n(l, 4) / k);
            let w = lang::width(text) * size;
            let x = if l.split(' ').nth(6) == Some("2") { x - w } else { x };
            (text.to_owned(), x, x + w, (n(l, 3) - top) / k, size, l.split(' ').nth(5).unwrap().to_owned())
        });
        texts.collect()
    }

    /// Label, mark and value of every row, in every language, size and with the longest
    /// values: none runs into another or out of the menu; no line of the help either.
    #[test]
    fn marks_fit_their_rows() {
        let (_one, _) = updated();
        world();
        let (mut least, mut seen) = (1.0f32, 0);
        for code in 0..lang::CODES.len() {
            for (i, c) in CHOICES.iter().enumerate().filter(|(i, _)| ![s::LANGUAGE, s::SIZE, s::PLACE].contains(i)) {
                let wide = |v: &usize| (lang::width(tr(c.choices[*v])) * 100.0) as u32;
                let to = (0..c.choices.len()).max_by_key(wide).unwrap();
                settings::step(i, to as i32 - i32::from(settings::value(i)));
            }
            // So that what depends on them has a value.
            for i in [s::RAIN, s::SNOW] {
                settings::step(i, i32::from(settings::value(i) == 0));
            }
            for size in [0, 3, 6] {
                settings::step(s::SIZE, size as i32 - i32::from(settings::value(s::SIZE)));
                for (kind, page, native) in [Mark::New, Mark::Changed].into_iter().flat_map(|k| {
                    [Page::Main, Page::Chances, Page::Types, Page::Menu, Page::Snow, Page::SnowTracks, Page::SnowMarks, Page::SnowCars, Page::SnowFall, Page::Bubble, Page::Rain]
                        .map(|p| (k, p, true)).into_iter().chain([(k, Page::Snow, false)])
                }) {
                    settings::tests::ALL.set(Some(kind));
                    settings::tests::start_with(Some(""));
                    crate::snow::native::PRETEND.set(native);
                    let mut m = Menu { page, open: true, ..CLOSED };
                    for sel in 0..m.rows().len() {
                        m.sel = sel;
                        let texts = drawn(&mut m);
                        for t in &texts {
                            assert!(t.1 > 0.0159 && t.2 < 0.4841, "{code} {page:?} {sel}: {t:?}");
                        }
                        for t in texts.iter().filter(|t| t.0 == mark_word(kind)) {
                            seen += 1;
                            assert!(t.4 > 0.01149, "{code} {page:?} {sel}: {t:?}");
                            for other in texts.iter().filter(|o| o.0 != t.0 && (o.3 - t.3).abs() < 0.012) {
                                least = least.min(other.4);
                                assert!(other.2 < t.1 - 0.003 || other.1 > t.2 + 0.003, "{code} {page:?} {sel}: {t:?} {other:?}");
                            }
                        }
                        // The help: one line under the other, above the keys.
                        let help: Vec<_> = texts.iter().filter(|t| t.3 > 0.100 + BODY + 0.0055).collect();
                        assert!((2..=4).contains(&help.len()) && help.windows(2).all(|h| h[0].3 + h[0].4 < h[1].3 + 0.001), "{code} {page:?} {sel}: {help:?}");
                    }
                }
            }
            settings::step(s::LANGUAGE, 1);
        }
        assert!(seen > 30_000 && least > 0.0125, "{seen} {least}");
        settings::tests::ALL.set(None);
        settings::reset();
        settings::tests::start_with(None);
    }

    #[test]
    fn every_option_is_on_one_page_and_no_snow_page_scrolls() {
        let (_one, _) = updated();
        world();
        let all = pages(Page::Main);
        assert!(all.len() == PAGES && all.iter().enumerate().all(|(i, page)| !all[..i].contains(page)), "{all:?}");
        let times = |row: Row| pages(Page::Main).into_iter().flat_map(Menu::rows_of).filter(|r| *r == row).count();
        for (i, c) in CHOICES.iter().enumerate() {
            assert_eq!(times(Row::Choice(i)), 1, "{}", c.key);
        }
        assert_eq!([Row::Key, Row::Pad, Row::Reset, Row::PreviewOff, Row::Shuffle].map(times), [1, 1, 1, 1, 2]);
        for page in pages(Page::Snow).into_iter().chain([Page::Bubble, Page::Rain]) {
            assert!((2..=VISIBLE).contains(&Menu::rows_of(page).len()), "{page:?}");
        }
        // What stands above it is what the help of each of these speaks of.
        for (by_weather, of) in [(s::WET_BY_WEATHER, s::ROADS_WET), (s::DRY_BY_WEATHER, s::ROADS_DRY)] {
            assert_eq!(at(Page::Rain, Row::Choice(by_weather)), at(Page::Rain, Row::Choice(of)) + 1);
        }
        // Without native snow what is only for it is nowhere, the rest as ever, the rain fix on the main page.
        let snow: Vec<Row> = pages(Page::Snow).into_iter().chain([Page::Bubble, Page::Rain]).flat_map(Menu::rows_of).chain([Row::Choice(s::BLOOD)]).filter(|r| *r != Row::Choice(s::RAIN_FIX)).collect();
        crate::snow::native::PRETEND.set(false);
        for (i, c) in CHOICES.iter().enumerate() {
            let gone = snow.contains(&Row::Choice(i)) && !SNOW_ROWS.contains(&Row::Choice(i));
            assert_eq!(times(Row::Choice(i)), usize::from(!gone), "{}", c.key);
        }
        assert_eq!(pages(Page::Snow), [Page::Snow, Page::SnowDry, Page::SnowRain, Page::SnowMissions]);
    }

    /// With the keys, then with the pad: down every page and round its end, into each page
    /// from its row and back onto that row.
    #[test]
    fn every_page_opens_from_its_row_and_goes_back_to_it() {
        fn now() -> (Page, usize) {
            let m = MENU.lock().unwrap();
            (m.page, m.sel)
        }
        fn walk(go: &dyn Fn(Do)) -> usize {
            let (page, mut n) = (now().0, 1);
            for (i, row) in Menu::rows_of(page).into_iter().enumerate() {
                assert_eq!(now(), (page, i));
                if let Row::Open(to) = row {
                    go(Do::Ok);
                    assert_eq!(now(), (to, 0));
                    n += walk(go);
                    go(Do::Back);
                    assert_eq!(now(), (page, i), "from {to:?}");
                }
                go(Do::Down);
            }
            assert_eq!(now(), (page, 0), "round the end");
            n
        }
        let keys = |what| press(&[match what { Do::Ok => VK_RETURN, Do::Back => VK_BACK, _ => VK_DOWN }]);
        let pad = |what| {
            let bit = match what { Do::Ok => pad::A, Do::Back => pad::B, _ => pad::DOWN };
            let mut m = MENU.lock().unwrap();
            m.pad(bit, bit, Instant::now());
            m.pad(0, 0, Instant::now());
        };
        let (_one, _) = updated();
        world();
        // So that no list under Snow stays shut.
        for i in [s::SNOW, s::SNOW_DRY, s::SNOW_MISSIONS] {
            settings::step(i, 1);
        }
        for (native, n) in [(true, PAGES), (false, PAGES - 6)] {
            crate::snow::native::PRETEND.set(native);
            for go in [&keys as &dyn Fn(Do), &pad] {
                *MENU.lock().unwrap() = at_top();
                assert_eq!(walk(go), n);
                go(Do::Back);
                assert!(!MENU.lock().unwrap().open);
            }
        }
        *MENU.lock().unwrap() = CLOSED;
        settings::reset();
        settings::tests::start_with(None);
    }

    #[test]
    fn the_preview_has_every_type_once_and_finds_the_one_it_shows() {
        let (_one, _) = updated();
        world();
        let all: Vec<Row> = TYPE_PAGES.iter().flat_map(|p| Menu::rows_of(p.0)).collect();
        assert!(all.len() == 168 && (0..168).all(|ty| all.contains(&Row::Type(ty))));
        assert!(TYPE_PAGES.iter().all(|p| (13..=2 * VISIBLE).contains(&Menu::rows_of(p.0).len())), "two screens at most");
        let open = || {
            let mut m = Menu { sel: at(Page::Main, Row::Open(Page::Preview)), ..at_top() };
            m.act(Do::Ok);
            m
        };
        let says = |m: &Menu| m.rows().into_iter().filter(|&r| m.label(r).1.starts_with("now")).collect::<Vec<_>>();
        let m = open();
        assert_eq!((m.page, m.sel, says(&m)), (Page::Preview, 0, vec![Row::PreviewOff]));
        for (page, ..) in TYPE_PAGES {
            for (i, row) in Menu::rows_of(page).into_iter().enumerate() {
                let Row::Type(ty) = row else { panic!("{row:?}") };
                settings::set_preview_type(Some(ty as i32));
                let mut m = open();
                assert_eq!((m.rows()[m.sel], says(&m)), (Row::Open(page), vec![Row::Open(page)]));
                m.act(Do::Ok);
                assert_eq!((m.page, m.sel, says(&m)), (page, i, vec![row]));
                // Another one, then the same again: back to the schedule.
                m.act(Do::Down);
                m.act(Do::Ok);
                assert_eq!(says(&m), [m.rows()[m.sel]]);
                m.act(Do::Ok);
                assert!(settings::preview_type().is_none() && says(&m).is_empty());
            }
        }
        // A kind is on the preview's own page.
        settings::set_preview_kind(Some(19));
        let m = open();
        assert_eq!((m.page, says(&m)), (Page::Preview, vec![m.rows()[m.sel]]));
        assert!(matches!(m.rows()[m.sel], Row::Kind(19, _)));
        // Before the world is loaded there is nothing to open.
        settings::set_type_names(Vec::new());
        settings::set_kinds(Vec::new());
        assert_eq!(Menu::rows_of(Page::Preview), [Row::PreviewOff]);
        settings::reset();
    }

    /// On every page of the preview and under Snow, in every language: no text, long names of
    /// weathers too, runs into another or out of the menu.
    #[test]
    fn the_new_pages_texts_fit() {
        let (_one, _) = updated();
        world();
        for i in [s::SNOW, s::SNOW_DRY, s::SNOW_MISSIONS] {
            settings::step(i, 1);
        }
        for code in 0..lang::CODES.len() {
            for page in pages(Page::Preview).into_iter().chain(pages(Page::Snow)).chain([Page::Bubble, Page::Rain, Page::Types]) {
                let mut m = Menu { page, ..at_top() };
                for (sel, row) in m.rows().into_iter().enumerate() {
                    m.sel = sel;
                    if let Row::Type(ty) = row {
                        settings::set_preview_type(Some(ty as i32));
                    }
                    let texts = drawn(&mut m);
                    for (i, t) in texts.iter().enumerate() {
                        assert!(t.1 > 0.0159 && t.2 < 0.4841 && t.4 > 0.011, "{code} {page:?} {sel}: {t:?}");
                        for o in texts[..i].iter().filter(|o| (o.3 - t.3).abs() < 0.012) {
                            assert!(o.2 < t.1 - 0.003 || o.1 > t.2 + 0.003, "{code} {page:?} {sel}: {t:?} {o:?}");
                        }
                    }
                }
            }
            settings::step(s::LANGUAGE, 1);
        }
        settings::reset();
        settings::tests::start_with(None);
    }

    /// Nothing the menu shows is left in English, and nothing is written so small that it cannot be read.
    #[test]
    fn every_text_is_there_in_every_language() {
        let (_one, _) = updated();
        settings::set_missions(vec![(0x1111, "Kidnap".into())]);
        settings::set_snow_kinds(vec![(0xA, "Fair".into(), false), (0xB, "Rain".into(), true)]);
        settings::step(s::MISSIONS, 1);
        let known = |t: &str| t.len() < 3 || ["florida overhaul", "vice city"].contains(&t) || t.starts_with(|c: char| c.is_ascii_digit())
            || (t.starts_with('x') && t.len() == 4) || lang::CODES.contains(&t);
        let mut wrong = Vec::new();
        for code in lang::CODES {
            lang::MISSING.lock().unwrap().clear();
            for page in pages(Page::Main).into_iter().chain(SNOW_PAGES.map(|p| p.0)) {
                let mut m = Menu { page, ..at_top() };
                for sel in 0..m.rows().len() {
                    m.sel = sel;
                    for t in drawn(&mut m).into_iter().filter(|t| t.4 < 0.0118) {
                        wrong.push(format!("{code} {page:?} {sel}: {:.4} {}", t.4, t.0));
                    }
                }
            }
            SAID.iter().for_each(|t| _ = tr(t));
            settings::CHOICES.iter().flat_map(|c| c.choices).for_each(|t| _ = tr(t));
            ["{} is out, yours is {}", "More new options below", "More options below", "More options above"].iter().for_each(|t| _ = tr(t));
            [Problem::Taken, Problem::OtherBuild, Problem::Failed].iter().for_each(|p| _ = tr(why_not(*p)));
            let mut missing = lang::MISSING.lock().unwrap().clone();
            missing.sort();
            missing.dedup();
            wrong.extend(missing.iter().filter(|t| !known(t)).map(|t| format!("{code}: not there: {t}")));
            settings::step(s::LANGUAGE, 1);
        }
        wrong.dedup();
        settings::reset();
        settings::tests::start_with(None);
        assert!(wrong.is_empty(), "{} {wrong:#?}", wrong.len());
    }

    /// With the weather flow the chances count for nothing until they are to override it: they say so,
    /// and nothing changes them by mistake.
    #[test]
    fn the_weather_flow_has_chances_of_its_own() {
        let (_one, _) = updated();
        // Off at first (it is eventful by default).
        settings::step(s::FLOW, 1);
        assert!(settings::weather_flow().is_none());
        let mut m = Menu { page: Page::Chances, ..at_top() };
        let theirs: Vec<Row> = CHANCES.into_iter().filter(|r| ![Row::Choice(s::FLOW_OVERRIDE), Row::Choice(s::HURRICANES)].contains(r)).collect();
        let dashes = |m: &Menu| CHANCES.into_iter().filter(|&r| m.label(r).1 == "-").collect::<Vec<_>>();
        settings::step(s::RAIN, 5);
        // Without it, the one that is for it says so (and rain with a % has none of its own in dry seasons).
        assert_eq!(dashes(&m), [Row::Choice(s::FLOW_OVERRIDE), Row::Choice(s::DRY_RAIN)]);
        m.act(Do::Right);
        assert_eq!((settings::value(s::FLOW_OVERRIDE), m.said), (0, "Weather flow is off."));
        assert!(m.label(Row::Open(Page::Chances)).1.starts_with("1 set"));
        settings::step(s::FLOW, 1);
        assert_eq!((dashes(&m), theirs.len()), (theirs.clone(), 7));
        assert_eq!(m.label(Row::Open(Page::Chances)).1, ">");
        for r in &theirs {
            m.sel = at(Page::Chances, *r);
            let Row::Choice(i) = *r else { unreachable!() };
            let was = settings::value(i);
            m.act(Do::Right);
            assert_eq!((settings::value(i), m.said), (was, "Override Weather flow is off."));
        }
        // On: as without the flow.
        m.sel = 0;
        m.act(Do::Right);
        assert_eq!((settings::value(s::FLOW_OVERRIDE), dashes(&m)), (1, vec![Row::Choice(s::DRY_RAIN)]));
        assert!(m.label(Row::Open(Page::Chances)).1.starts_with("2 set"));
        settings::reset();
        settings::tests::start_with(None);
    }

    /// Beside "More options below: 9", in the marks' colour, how many of them are marked.
    #[test]
    fn marked_ones_below_are_counted() {
        let (_one, _) = updated();
        ROOM.set(Some(4));
        // What is said under the four rows, and in which colour.
        let said = |m: &mut Menu| {
            let line: Vec<_> = drawn(m).into_iter().filter(|t| (t.3 - 0.104 - 4.0 * ROW).abs() < 1e-4).collect();
            assert!(line.iter().all(|t| t.1 > 0.0159 && t.2 < 0.4841 && t.4 == line[0].4 && t.4 > 0.0125), "{line:?}");
            // Beside each other, from right to left in Arabic.
            assert!(line.len() < 2 || (if lang::rtl() { line[0].1 - line[1].2 } else { line[1].1 - line[0].2 }) > 0.015, "{line:?}");
            line.into_iter().map(|t| (t.0, t.5)).collect::<Vec<_>>()
        };
        for theme in &THEMES {
            let [to, from, other] = [theme.to, theme.from, theme.changed].map(|rgb| format!("{rgb:06x}ff"));
            let from = if from == to { other } else { from };
            for _ in lang::CODES {
                let below = |n, new| vec![(format!("\u{25BC} {}: {n}", tr("More options below")), to.clone()), (format!("{}: {new}", tr("More new options below")), from.clone())];
                let mut m = Menu { page: Page::Snow, ..at_top() };
                assert_eq!(said(&mut m), below(8, 4));
                // A page that was opened is not counted any more.
                m.opened[Page::SnowCars as usize] = true;
                assert_eq!(said(&mut m), below(8, 3));
                m.sel = at(Page::Snow, Row::Open(Page::SnowFall));
                assert_eq!(said(&mut m), below(6, 2));
                let mut m = Menu { page: Page::Menu, sel: at(Page::Menu, Row::Choice(s::CHECK_UPDATES)), ..at_top() };
                assert_eq!(said(&mut m), below(3, 0)[..1]);
                m.sel = m.rows().len() - 1;
                assert_eq!(said(&mut m), [(format!("\u{25B2} {}", tr("More options above")), to.clone())]);
                settings::step(s::LANGUAGE, 1);
            }
            settings::step(s::COLOURS, 1);
        }
        settings::tests::start_with(None);
        assert_eq!(said(&mut Menu { page: Page::Snow, ..at_top() }).len(), 1, "nothing new");
        ROOM.set(None);
    }

    const SAID: [&str; 13] = [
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
        "One weather has to stay on.",
        "The game has none then: set Weathers from to every season.",
        "Hurricanes are off: see Weather chances.",
    ];

    /// An open menu of its own at the main page's top.
    fn at_top() -> Menu {
        Menu { open: true, ..CLOSED }
    }

    /// Holds the down arrow from 0 ms to `up`, a frame every `frame` ms until `end`; `tell`:
    /// its going up is told; `reads`: it reads as down while held; `own`: from when and how
    /// often ViceHook repeats it itself. The steps made, with their times.
    fn hold(first: Duration, frame: u64, up: u64, end: u64, tell: bool, reads: bool, own: Option<(u64, u64)>) -> Vec<u64> {
        let (mut m, t0) = (at_top(), Instant::now());
        let (mut steps, mut next) = (Vec::new(), own.map(|o| o.0));
        for t in (0..end).step_by(frame as usize) {
            let now = t0 + Duration::from_millis(t);
            let was = m.sel;
            // Told in the frame after it happened, behind the script's part of it.
            m.held_key(now, first, |key| key == VK_DOWN && reads && t < up);
            steps.extend((was..m.sel).map(|_| t));
            let was = m.sel;
            if t == 0 {
                m.key_down(VK_DOWN, false, now);
                m.act(Do::Down);
            }
            if let (Some(at), Some((_, by))) = (next, own)
                && t >= at
                && t < up
            {
                m.key_down(VK_DOWN, true, now);
                m.act(Do::Down);
                next = Some(at + by);
            }
            if tell && t >= up {
                m.arrow = m.arrow.filter(|a| a.key != VK_DOWN);
            }
            steps.extend((was..m.sel).map(|_| t));
        }
        steps
    }

    #[test]
    fn a_held_arrow_repeats_by_itself() {
        // ViceHook 0.30: 400 ms, then every 90 ms, whether its going up is told or not.
        for tell in [true, false] {
            let s = hold(FIRST, 10, 1000, 3000, tell, true, None);
            assert_eq!((s.len(), s[1], s[2], s[7]), (8, 400, 490, 940), "{s:?}");
        }
        // Another ViceHook hides the keys it keeps from the game: until the going up is told...
        assert_eq!(hold(FIRST, 10, 1000, 3000, true, false, None).len(), 8);
        // ...and not for ever where even that is missing.
        let mut m = at_top();
        let t0 = Instant::now();
        m.key_down(VK_RIGHT, false, t0);
        m.arrow.as_mut().unwrap().at = None;
        m.held_key(t0 + Duration::from_secs(9), FIRST, |_| false);
        assert!(m.arrow.is_some());
        m.held_key(t0 + Duration::from_secs(11), FIRST, |_| false);
        assert!(m.arrow.is_none());
        assert_eq!(hold(FIRST, 10, 60, 3000, false, true, None), [0]);
        // A tap: one step, also over a slow frame.
        for (frame, up) in [(10, 60), (300, 60), (500, 60), (500, 499)] {
            assert_eq!(hold(FIRST, frame, up, 2000, true, true, None), [0], "{frame} {up}");
        }
    }

    #[test]
    fn an_older_hooks_repeats_do_not_double() {
        // VISE up to 0.9.7: from 425 ms, every 33 ms; or as Windows is set.
        for own in [(425, 33), (500, 33), (590, 33)] {
            for frame in [7, 16, 33, 100] {
                for tell in [true, false] {
                    let s = hold(FIRST_OLD, frame, 1000, 2000, tell, true, Some(own));
                    assert_eq!(s[0], 0);
                    assert!(s[1] >= own.0, "{own:?} {frame}: {s:?}");
                    let its = (0..1000).step_by(frame as usize).scan(own.0, |at, t| Some(if t >= *at { *at += own.1; 1 } else { 0 })).sum::<usize>();
                    assert_eq!(s.len().min(13), (1 + its).min(13), "{own:?} {frame}: only its own: {s:?}");
                }
            }
        }
    }

    #[test]
    fn a_held_arrow_stops_with_another_key_and_at_the_end() {
        let (mut m, t0) = (at_top(), Instant::now());
        let at = |ms| t0 + Duration::from_millis(ms);
        m.key_down(VK_UP, false, at(0));
        m.held_key(at(500), FIRST, |_| true);
        assert_eq!(m.sel, 0, "not round the list's end");
        m.key_down(VK_DOWN, false, at(500));
        m.held_key(at(950), FIRST, |key| key == VK_DOWN);
        assert_eq!(m.sel, 1);
        m.key_down(VK_RETURN, false, at(960));
        assert!(m.arrow.is_none());
        m.key_down(VK_DOWN, false, at(970));
        m.open = false;
        m.held_key(at(2000), FIRST, |_| true);
        assert!(m.arrow.is_none() && m.sel == 1, "closed");
        m.key_down(VK_DOWN, true, at(2010));
        assert!(m.arrow.is_none(), "while closed it is the game's");
    }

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
        let go = |row| MENU.lock().unwrap().sel = at(Page::Main, row);
        go(Row::Choice(s::DAYS));
        press(&[VK_RIGHT]);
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
        assert_eq!(MENU.lock().unwrap().sel, at(Page::Main, Row::Open(Page::Seasons)), "back where it was left");
        // The preview, with more kinds than fit.
        let names = ["Clear", "Extra sunny", "Fair", "Partly cloudy", "High pressure", "Scattered clouds", "Sunny", "Cloudy", "Light overcast",
            "Overcast", "Fog", "Mist", "Drizzle", "Heavy rain", "Rain", "Shower", "Thunder", "Thunderstorm", "Tropical storm", "Hurricane"];
        let mut kinds: Vec<_> = names.iter().enumerate().map(|(i, &n)| (i as u32, Some(n))).collect();
        kinds.push((0xABCD_1234, None));
        settings::set_kinds(kinds);
        // With the pad: up three times round the end, open, down to Rain (held).
        let t0 = Instant::now();
        let pad_press = |bits: u32, ms: u64| MENU.lock().unwrap().pad(bits, bits, t0 + Duration::from_millis(ms));
        go(Row::Open(Page::Chances));
        press(&[VK_RETURN]);
        let on_chances = |i| MENU.lock().unwrap().sel = at(Page::Chances, Row::Choice(i));
        // The weather flow goes by its own, unless that is overridden.
        on_chances(s::RAIN);
        press(&[VK_RIGHT]);
        assert_eq!(settings::value(s::RAIN), 0);
        on_chances(s::FLOW_OVERRIDE);
        press(&[VK_RIGHT]);
        on_chances(s::RAIN_WHERE);
        press(&[VK_RIGHT]);
        assert_eq!(settings::value(s::RAIN_WHERE), 0);
        assert!(shot("chances0").contains("< - >"));
        on_chances(s::RAIN);
        press(&[VK_RIGHT, VK_RIGHT, VK_RIGHT]);
        on_chances(s::RAIN_WHERE);
        press(&[VK_RIGHT]);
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
        assert!(shot("main2").contains("3 set"));
        go(Row::Open(Page::Preview));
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
        // Vanilla does not shuffle.
        press(&[F12]);
        go(Row::Choice(s::MODE));
        press(&[VK_LEFT, VK_UP, VK_DOWN]);
        assert_eq!(MENU.lock().unwrap().sel, 0, "round the end and back");
        go(Row::Shuffle);
        press(&[VK_RETURN]);
        assert_eq!((settings::weather_seasons(), settings::season_shuffles()), (Some(1), 2));
        assert!(shot("vanilla").contains("Season mode is off"));
        go(Row::Choice(s::RAIN_FIX));
        press(&[VK_RIGHT, VK_DELETE]);
        assert!(settings::rain_fix());
        // The menu's own page: keys, size and place.
        go(Row::Open(Page::Menu));
        press(&[VK_RETURN, VK_DOWN, VK_DOWN, VK_DOWN, VK_DOWN, VK_DOWN, VK_DOWN, VK_DOWN]);
        assert_eq!(MENU.lock().unwrap().rows()[7], Row::Key);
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
        assert_eq!((settings::value(s::SIZE), settings::value(s::PLACE)), (3, 4));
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
        settings::set_type_names(TYPE_PAGES.iter().enumerate().map(|(i, p)| (i, format!("Rain #{i}"), p.1)).collect());
        settings::step(s::MISSIONS, 1);
        for code in 0..lang::CODES.len() {
            lang::MISSING.lock().unwrap().clear();
            // Nothing of the main page, which does not scroll, runs into the help below it.
            let rows: usize = PARTS.iter().map(|p| part(p.1).count()).sum();
            assert!(rows as f32 * ROW + PARTS.len() as f32 * HEADING <= BODY + 1e-4, "{rows} rows");
            for page in pages(Page::Main).into_iter().chain(SNOW_PAGES.map(|p| p.0)) {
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
            for (i, p) in [Problem::Taken, Problem::OtherBuild, Problem::Failed].into_iter().enumerate() {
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
        go(Row::Choice(s::DAY));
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
        set_problem(Some(Problem::OtherBuild));
        assert!(shot("problem").contains("not game build"));
        set_problem(None);
        // Snow: from the main page; how often in dry weather and instead of rain.
        go(Row::Open(Page::Snow));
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
        go(Row::Open(Page::Types));
        press(&[VK_RETURN]);
        assert_eq!({ let m = MENU.lock().unwrap(); (m.page, m.rows().len()) }, (Page::Types, 1));
        // The weather flow has none of them: then it does not move.
        press(&[VK_RETURN]);
        assert!(!settings::mission_weathers());
        settings::step(s::FLOW, 1);
        press(&[VK_RETURN]);
        assert!(settings::weather_flow().is_none() && settings::mission_weathers());
        assert_eq!(MENU.lock().unwrap().rows().len(), 3);
        press(&[VK_DOWN, VK_DOWN, VK_RETURN]);
        assert!(settings::mission_on(0x1111) && !settings::mission_on(0x2222));
        assert!(shot("types").contains("< off >"));
        press(&[VK_DELETE]);
        assert!(settings::mission_on(0x2222));
        press(&[VK_BACK]);
        assert!(shot("types_main").contains("1 set"));
        // The weather preview has every type too, on pages: Enter holds it, again lets go.
        settings::set_type_names(vec![(3, "Fog #3".into(), Group::Basic), (20, "Rain #20".into(), Group::Winter), (21, "Fog #21".into(), Group::Winter)]);
        go(Row::Open(Page::Preview));
        press(&[VK_RETURN, VK_DOWN, VK_RETURN, VK_DOWN, VK_RETURN]);
        assert_eq!((MENU.lock().unwrap().page, settings::preview_type()), (Page::Winter, Some(21)));
        assert!(shot("preview_type").contains("Rain #20"));
        press(&[VK_BACK]);
        assert!(shot("preview_page").contains("now   >"));
        press(&[VK_RETURN, VK_RETURN]);
        assert_eq!(settings::preview_type(), None);
        press(&[VK_BACK, VK_BACK]);
        settings::reset();
    }

    /// Which weathers come in which season: from the main page over the season to each kind.
    #[test]
    fn each_season_has_a_page_of_its_weathers() {
        let _one = settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        settings::reset();
        let [rain, storm, hurricane] = [0x54A6_9840, 0x7C1C_4A13, settings::HURRICANE_KIND];
        settings::set_kinds(vec![(rain, Some("Rain")), (storm, Some("Thunderstorm")), (hurricane, Some("Hurricane")), (0xABCD, Some("Fair"))]);
        // (No season has the hurricane by itself: it comes by its own option, and is on the pages all the same.)
        settings::set_seasons_own([vec![rain], vec![rain], vec![rain, storm], vec![rain, storm]]);
        let mut m = at_top();
        let label = |m: &Menu, row| { let l = m.label(row); (l.0, l.1, l.3) };
        let shows = |m: &Menu, row| { let l = m.label(row); (l.1, l.3) };
        m.sel = at(Page::Main, Row::Open(Page::Weathers));
        assert_eq!(label(&m, Row::Open(Page::Weathers)), ("Weathers of each season".into(), ">".into(), false));
        m.act(Do::Ok);
        let seasons = [Page::InWinter, Page::InSpring, Page::InSummer, Page::InAutumn].map(Row::Open);
        assert_eq!((m.page, m.rows()), (Page::Weathers, [&[Row::Choice(s::WEATHERS_FROM)][..], &seasons].concat()));
        // No kind that no season has ("Fair"). At first each has its own, all on, and hurricanes only in summer and autumn.
        assert_eq!(seasons.map(|r| m.label(r).1), ["1 of 1 on   >", "1 of 1 on   >", "3 of 3 on   >", "3 of 3 on   >"]);
        // With those of every season there are all in each, and all are on, hurricanes in winter too.
        assert_eq!(m.sel, 0);
        m.act(Do::Right);
        assert_eq!((settings::every_season(), seasons.map(|r| m.label(r).1)), (true, ["3 of 3 on   >"; 4].map(str::to_owned)));
        m.act(Do::Down);
        m.act(Do::Ok);
        const WINTER: usize = 0;
        let [rains, storms, hurricanes] = [rain, storm, hurricane].map(|k| Row::ComesIn(WINTER, k));
        assert_eq!((m.page, m.rows()), (Page::InWinter, vec![Row::Comes(WINTER), rains, storms, hurricanes]));
        assert_eq!([Row::Comes(WINTER), rains, storms, hurricanes].map(|r| label(&m, r)), [
            ("Winter".into(), "on".into(), false),
            ("Rain".into(), "on".into(), false),
            ("Thunderstorm".into(), "on".into(), false),
            ("Hurricane".into(), "on".into(), false),
        ]);
        assert!([storms, hurricanes].iter().all(|&r| m.label(r).2.contains("has none")) && !m.label(rains).2.contains("has none"));
        // Storms off. The last one stays: with hurricanes only there would be no weather for the other days.
        m.sel = 2;
        m.dirty = false;
        m.act(Do::Right);
        assert_eq!((shows(&m, storms), settings::comes_in(WINTER, storm), m.dirty), (("off".into(), true), false, true));
        m.sel = 1;
        m.act(Do::Left);
        assert_eq!((m.said, [rains, storms, hurricanes].map(|r| m.label(r).1)), ("One weather has to stay on.", ["on", "off", "on"].map(str::to_owned)));
        m.sel = 3;
        m.act(Do::Ok);
        assert_eq!([rains, storms, hurricanes].map(|r| m.label(r).1), ["on", "off", "off"]);
        // Winter does not come at all; but one season has to.
        m.sel = 0;
        m.act(Do::Ok);
        assert_eq!((shows(&m, Row::Comes(WINTER)), settings::seasons_allowed()), (("off".into(), true), 0b1111_1100));
        assert_eq!((shows(&m, seasons[0]), settings::let_season_come(1, false) && settings::let_season_come(2, false)), (("off   >".into(), true), true));
        for season in [3, 0] {
            m.go([Page::InWinter, Page::InSpring, Page::InSummer, Page::InAutumn][season]);
            m.act(if season == 3 { Do::Ok } else { Do::Default });
            assert_eq!((m.said, settings::season_comes(season as u8)), (if season == 3 { "One season has to stay on." } else { "Back to the default." }, true));
        }
        // Delete: as at first, one by one.
        for (i, row) in [rains, storms, hurricanes].into_iter().enumerate() {
            m.sel = i + 1;
            m.act(Do::Default);
            assert!(!m.label(row).3);
        }
        assert_eq!((m.label(hurricanes).1, settings::weathers_from().lists), ("on".into(), 0));
        // Back: by the page it came from.
        m.act(Do::Back);
        assert_eq!((m.page, m.sel), (Page::Weathers, 1));
        // Their own only: what the game has none of then cannot be switched on. But a chance of hurricanes a day is for any.
        m.act(Do::Up);
        m.act(Do::Right);
        assert_eq!((settings::every_season(), m.label(seasons[0]).1), (false, "1 of 1 on   >".into()));
        m.go(Page::InWinter);
        m.sel = 2;
        m.act(Do::Ok);
        assert_eq!((m.said, m.label(storms).1, m.label(hurricanes).1), ("The game has none then: set Weathers from to every season.", "-".into(), "-".into()));
        settings::step(s::HURRICANES, 1);
        assert_eq!([rains, storms, hurricanes].map(|r| m.label(r).1), ["on", "-", "on"]);
        settings::step(s::HURRICANES, -2);
        m.sel = 3;
        m.act(Do::Ok);
        assert_eq!((m.said, m.label(hurricanes).1), ("Hurricanes are off: see Weather chances.", "-".into()));
        m.act(Do::Back);
        m.act(Do::Back);
        assert_eq!((m.page, m.sel), (Page::Main, at(Page::Main, Row::Open(Page::Weathers))));
        settings::set_seasons_own(Default::default());
        settings::set_kinds(Vec::new());
        settings::reset();
    }

    /// Snow by its own name in the line under the title, with the weather's behind it.
    #[test]
    fn the_weather_now_is_named() {
        for (now, shown) in [
            ("Weather: Rain", "Weather: Rain"),
            ("Weather: heavy snow (Rain)", "Weather: heavy snow (Rain)"),
            ("Weather: Overcast -> light snow (Drizzle) 45%", "Weather: Overcast -> light snow (Drizzle) 45%"),
            ("Weather: blizzard (held: Thunderstorm)", "Weather: blizzard (held: Thunderstorm)"),
            ("Weather: heavy snow (Rain) -> blizzard (Thunder) 7% (held: Fog)", "Weather: heavy snow (Rain) -> blizzard (Thunder) 7% (held: Fog)"),
        ] {
            assert_eq!(weather_now(now), shown);
        }
    }
}
