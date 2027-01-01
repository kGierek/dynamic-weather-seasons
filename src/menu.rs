//! The menu: its pages and rows, and what the keyboard and the pad do there. [`crate::panel`] draws it.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

use crate::art::Sign;
use crate::inputs::{self, For};
use crate::lang::{self, tr};
use crate::names::Group;
use crate::panel::{self, Kind, Line, Scale, Section, Slow, Stand, Star, Tone, Use, View};
use crate::settings::{self, CHOICES, Mark};
use crate::sky::SEASONS;
use crate::snow::{When, native};
use crate::vh::Api;
use crate::weather::{self, Problem};
use crate::{device, pad, settings as s, wonders};

const VK_BACK: u32 = 0x08;
const VK_RETURN: u32 = 0x0D;
const VK_LEFT: u32 = 0x25;
const VK_UP: u32 = 0x26;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;
const VK_DELETE: u32 = 0x2E;
const VK_ESCAPE: u32 = 0x1B;
/// The keys for the section before and the next one.
const VK_Q: u32 = 0x51;
const VK_E: u32 = 0x45;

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
    /// The sections, side by side: below them stands the page of the selected one.
    Main,
    /// The first pages of three of them; [`Page::Snow`] and [`Page::Menu`] are those of the others.
    SeasonsFirst,
    WeatherFirst,
    TimeFirst,
    /// Which seasons come, how often and with which weathers.
    SeasonSettings,
    Seasons,
    Preview,
    /// The weathers of our own ([`wonders`]), to see one at once; and which of them come by themselves.
    Rare,
    RareFlow,
    Chances,
    Menu,
    Snow,
    /// What is off until it is switched on: of the weather, and of the snow.
    Extras,
    SnowExtras,
    /// Under the snow's: which weathers or mission weathers can have it.
    SnowDry,
    SnowRain,
    SnowMissions,
    SnowFall,
    /// With native snow only.
    SnowTracks,
    SnowMarks,
    SnowCars,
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
    /// What is asked as the menu is opened for the first time ([`STARTS`]). No page leads there.
    Start,
}
const PAGES: usize = Page::InAutumn as usize + 1;

/// The ways to begin, each with what it does: chosen once, all of it can be changed in the menu afterwards.
const STARTS: [(&str, &str); 4] = [
    ("Normal seasons", "The story changes the season. The weather changes by itself."),
    ("Changing seasons", "A new season every 2 in-game days, each with its own weather."),
    ("Snow now", "Changing seasons, and snow on the ground all year."),
    ("I set it up myself", "Changes nothing and opens all settings."),
];
const START_ASKS: [&str; 2] = ["How do you want to play?", "Pick one. You can change everything later in this menu."];

/// A marked choice left sooner than this was only passed: it keeps its mark.
const READ: Duration = Duration::from_millis(1000);
const NEW_DEFAULT: &str = "New default: {}";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Row {
    Choice(usize),
    /// The key and the pad's buttons for something.
    Key(For),
    Pad(For),
    /// The game's time of day.
    Clock,
    Shuffle,
    /// One of [`STARTS`].
    Start(usize),
    Open(Page),
    Season(u8),
    Reset,
    PreviewOff,
    Kind(u32, Option<&'static str>),
    /// One of our own, by its place in [`wonders::ALL`]; and whether it comes by itself.
    Rare(usize),
    RareComes(usize),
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

/// The sections of the menu, each with its first page and its name.
const SECTIONS: [(Page, &str); 5] = [
    (Page::SeasonsFirst, "Seasons"),
    (Page::WeatherFirst, "Weather"),
    (Page::TimeFirst, "Time"),
    (Page::Snow, "Snow"),
    (Page::Menu, "Settings"),
];

/// The seasons are the game's own.
fn vanilla() -> bool {
    settings::value(s::MODE) == 0
}

/// The seasons (bit = rank) that there are from now on: the one now, and those that come sooner or later. With the story's
/// all may. `on`: with this one of [`SEASON_PAGES`] switched on.
fn seasons(on: Option<usize>) -> u8 {
    let now = settings::season_now().map_or(0, |rank| 1 << rank);
    weather::seasons_to_come(on.map(|season| season as u8)).map_or(u8::MAX, |to| to.seasons | now)
}

/// Whether one of the halves of `season` is among these.
fn has(seasons: u8, season: usize) -> bool {
    seasons >> (season * 2) & 3 != 0
}

// Why a row changes nothing, and what to do for it: see [`idle`].
const STORY: &str = "Vanilla seasons: the story changes the season, not this. To use this, choose another Season mode.";
const ONE_SEASON: &str = "Only one season comes now. To use this, let others come in Season chances.";
const NO_DRAW: &str = "Season chances decides alone now. To use this, set a rainy and a dry season to on there, with less than 100% in all.";
const ONLY_RAINY: &str = "Only rainy seasons come now. To use this, change Season chances or Rainy season chance.";
const SEASON_OFF: &str = "This season is off. To use this, turn it on.";
const NEVER: &str = "This season never comes now. To use this, change Season chances or Rainy season chance.";
const NO_HURRICANES: &str = "Hurricanes are off. Turn them on in Weather, Weather chances.";
const NOT_THEN: &str = "The game has none in this season. For it, set Weathers from to every season.";
const NO_MISSIONS: &str = "Weather flow has no mission weathers. To use this, turn Weather flow off.";
const NO_RAIN: &str = "It never rains now: Rain and Thunderstorms are at 0%. To use this, raise one of them.";
/// Of the roads: getting wet, and drying.
const BY_WEATHER: [&str; 2] = [
    "The weather decides this. To choose a time, turn Wetting by weather off.",
    "The weather decides this. To choose a time, turn Drying by weather off.",
];
const NO_SNOW: &str = "Snow is off. To use this, set Snow to every season or to winter only.";
const NO_WINTER: &str = "Snow is for winter only, and no winter comes. To use this, set Snow to every season.";
const NO_GROUND: &str = "Snow on the ground is off. To use this, turn it on.";
const NO_TRACKS: &str = "Tire tracks are off. To use this, turn them on.";
const NO_CARS: &str = "Snow on cars is off. To use this, turn it on in Cars.";
/// Without native snow, and with it: one of the two has another name then.
const NO_FALL: [&str; 2] = [
    "No snow falls now. To use this, raise Snow instead of rain or Snow in dry weather.",
    "No snow falls now. To use this, raise Rain falls as snow or Snow in dry weather.",
];
const NONE_AT_ALL: &str = "No snow lies or falls now. To use this, turn Snow on the ground on.";
const ALWAYS_SNOWS: &str = "It snows in every weather all year now. To use this, lower Snow in dry weather.";
const NOTHING_BARE: &str = "Nothing clears the asphalt now. To use this, set Worn streets to bare asphalt.";
const NOT_LOADED: &str = "The list comes once the world is loaded.";
const NO_PICTURE: &str = "This is drawn by the mod's own shader, which the launcher does not have yet. Start the game twice.";
const NO_SNOW_NOW: &str = "No snow falls at this time of the year. To use this, set Snow to every season.";
const NOT_SO_YET: &str = "This needs the mod's own snow, which is not there.";

/// What there is to choose of the snow, but for when it comes.
const OF_THE_SNOW: [Page; 7] = [Page::Snow, Page::SnowExtras, Page::SnowFall, Page::SnowTracks, Page::SnowMarks, Page::SnowCars, Page::Bubble];
/// Those of what lies on the ground, but for how much that is.
const OF_THE_GROUND: [Page; 4] = [Page::SnowTracks, Page::SnowMarks, Page::SnowCars, Page::Bubble];
/// Those that need the picture of the tracks.
const OF_THE_TRACKS: [Page; 2] = [Page::SnowMarks, Page::Bubble];

/// Whether a row is on one of these pages or opens one.
fn is_of(row: Row, pages: &[Page]) -> bool {
    matches!(row, Row::Open(page) if pages.contains(&page)) || LISTS.iter().any(|l| pages.contains(&l.0) && l.1.contains(&row))
}

/// Why this row changes nothing with what else is chosen, and what to do for it. It shows "-" then, stays as it is and
/// opens nothing.
fn idle(row: Row) -> Option<&'static str> {
    let empty = |page| match page {
        Page::SnowDry | Page::SnowRain => !settings::snow_kinds().iter().any(|k| k.2 == (page == Page::SnowRain)),
        Page::SnowMissions => settings::missions().is_empty(),
        _ => false,
    };
    idle_by_seasons(row).or_else(|| idle_by_weather(row)).or_else(|| idle_by_snow(row)).or_else(|| match row {
        // One of falling snow comes only where there can be any.
        Row::Rare(which) if wonders::ALL[which].snow.is_some() => match snowy() {
            Snowy::Off | Snowy::Christmas => Some(NO_SNOW),
            Snowy::NotNow(_) => no_season().or(Some(NO_SNOW_NOW)),
            _ => Some(NOT_SO_YET).filter(|_| !native::present()),
        },
        Row::Rare(which) if wonders::ALL[which].picture => Some(NO_PICTURE).filter(|_| !can_be_seen()[0]),
        Row::Open(page) if empty(page) => Some(NOT_LOADED),
        _ => None,
    })
}

/// [`idle`] by which seasons come.
fn idle_by_seasons(row: Row) -> Option<&'static str> {
    Some(match row {
        Row::Choice(s::DAYS | s::AFTER | s::CHANCE) | Row::Open(Page::Seasons) | Row::Shuffle | Row::Season(_) | Row::Comes(_) if vanilla() => STORY,
        Row::Choice(s::DAYS | s::AFTER | s::CHANCE) | Row::Shuffle if seasons(None).count_ones() == 1 => ONE_SEASON,
        Row::Choice(s::CHANCE) if weather::seasons_to_come(None).is_some_and(|to| !to.by_chance) => NO_DRAW,
        Row::Choice(s::RAIN_WHERE | s::DRY_RAIN) if seasons(None) & !weather::RAINY == 0 => ONLY_RAINY,
        Row::Comes(season) if !has(seasons(Some(season)), season) => NEVER,
        Row::ComesIn(season, _) if !has(seasons(None), season) => if settings::season_comes(season as u8) { NEVER } else { SEASON_OFF },
        Row::ComesIn(_, settings::HURRICANE_KIND) if settings::hurricanes() == settings::Hurricanes::Off => NO_HURRICANES,
        Row::ComesIn(season, kind) if !can_come(season, kind) => NOT_THEN,
        _ => return None,
    })
}

/// [`idle`] by what else is chosen of the weather.
fn idle_by_weather(row: Row) -> Option<&'static str> {
    let [wets, dries] = settings::roads_by_weather();
    Some(match row {
        Row::Choice(s::MISSIONS) if settings::weather_flow().is_some() => NO_MISSIONS,
        Row::Choice(s::RAIN_LENGTH) if never_rains() => NO_RAIN,
        Row::Choice(s::ROADS_WET) if wets => BY_WEATHER[0],
        Row::Choice(s::ROADS_DRY) if dries => BY_WEATHER[1],
        _ => return None,
    })
}

/// Whether the chances leave no rain that could last longer. (Without the weather flow a hurricane does, too.)
fn never_rains() -> bool {
    let types = settings::weather_types();
    let none = [types.rain, types.storms] == [Some(0); 2] && !types.rain_wet_season;
    none && (settings::weather_flow().is_some() || settings::hurricanes() == settings::Hurricanes::Off)
}

/// Why the snow has no season. (White Christmas needs none.)
fn no_season() -> Option<&'static str> {
    match settings::snow().when {
        When::Off => Some(NO_SNOW),
        When::Winter if !has(seasons(None), 0) => Some(NO_WINTER),
        _ => None,
    }
}

/// [`idle`] by when snow lies and falls, and by what is on of it.
fn idle_by_snow(row: Row) -> Option<&'static str> {
    if !matches!(row, Row::SnowKind(_) | Row::SnowMission(_)) && !is_of(row, &OF_THE_SNOW) {
        return None;
    }
    let off = |i: usize| settings::value(i) == 0;
    let is = |some: &[usize]| matches!(row, Row::Choice(i) if some.contains(&i));
    let (snow, no_season) = (settings::snow(), no_season());
    let falls = snow.christmas || no_season.is_none() && [snow.dry, snow.rain] != [0; 2];
    let lies = native::present() && !off(s::SNOW_GROUND);
    let of_ground = is(&[s::DRY_SEA, s::SNOW_CITY, s::SNOW_STRENGTH, s::DRY_ROOFS]) || is_of(row, &OF_THE_GROUND);
    // Without tracks nothing says where a vehicle lost its snow: all have as much as fell on them.
    let of_tracks = is(&[s::DRY_SEA, s::DRY_ROOFS, s::POWDER, s::SUMMER_TIRES]) || is_of(row, &OF_THE_TRACKS) || !falls && is(&[s::SNOW_CARS]);
    let of_fall = matches!(row, Row::Open(Page::SnowMissions) | Row::SnowMission(_))
        || is(&[s::SNOW_TYPE, s::SNOW_AMOUNT, s::SNOW_QUICK, s::SNOW_FAR])
        || is(&[s::TRACKS_SNOWING, s::YOUR_TRACKS_SNOWING, s::BUBBLE_RADIUS_SNOWING, s::BUBBLE_STAY_SNOWING]);
    Some(match row {
        Row::Choice(s::CHRISTMAS) if snow.when == When::Always && [snow.dry, snow.rain] == [100; 2] => ALWAYS_SNOWS,
        Row::Choice(s::SNOW | s::CHRISTMAS) | Row::Open(Page::Snow | Page::SnowExtras) => return None,
        // At Christmas every weather brings snow, whatever these two say.
        _ if no_season.is_some() && (!snow.christmas || is(&[s::SNOW_DRY, s::SNOW_RAIN])) => return no_season,
        _ if off(s::SNOW_GROUND) && of_ground => NO_GROUND,
        _ if off(s::TRACKS) && of_tracks => NO_TRACKS,
        Row::Choice(s::HAND_PRINTS) if off(s::SNOW_CARS) => NO_CARS,
        Row::Choice(s::SNOW_MISSIONS) if !falls && !lies => if native::present() { NONE_AT_ALL } else { NO_FALL[0] },
        _ if !falls && of_fall => NO_FALL[usize::from(native::present())],
        // (A wheel that spins leaves a thin layer.)
        Row::Choice(s::WET_ASPHALT) if settings::value(s::RUTS) != 2 && !off(s::NEVER_BARE) && off(s::MARKS) && off(s::HELI) => NOTHING_BARE,
        _ => return None,
    })
}

/// Whether anything of ours can be shown in the sky; and whether it could be, at the latest with the next start.
fn can_be_seen() -> [bool; 2] {
    #[cfg(test)]
    if native::PRETEND.get() {
        return [true; 2];
    }
    [native::sights::can(), native::sights::is_known()]
}

/// Whether a row is on its page now: what only serves another option comes below it once that is on, and what needs
/// native snow is there with it only.
fn there(row: Row) -> bool {
    let on = |i: usize| settings::value(i) != 0;
    match row {
        Row::Open(Page::SnowTracks | Page::SnowMarks | Page::SnowCars | Page::Bubble)
        | Row::Choice(s::SNOW_GROUND | s::SNOW_CITY | s::SNOW_STRENGTH | s::DRY_ROOFS | s::SNOW_TYPE | s::SNOW_AMOUNT | s::SNOW_QUICK | s::SNOW_FAR | s::DRY_SEA | s::BLOOD) => native::present(),
        Row::Open(Page::Rare | Page::RareFlow) => crate::colours::present(),
        Row::Rare(which) => !wonders::ALL[which].picture || can_be_seen()[1],
        Row::Choice(s::RARE_SEASONS) => on(s::RARE),
        Row::RareComes(which) => on(s::RARE) && there(Row::Rare(which)),
        // The weather flow has chances of its own until these are to count instead.
        Row::Choice(s::FLOW_OVERRIDE) => settings::weather_flow().is_some(),
        Row::Choice(s::RAIN | s::RAIN_LENGTH | s::STORMS | s::FOG | s::CLOUDS) => !settings::flow_decides(),
        Row::Choice(s::RAIN_WHERE) => !settings::flow_decides() && on(s::RAIN),
        // Only the florida overhaul has it, for the seasons where the rain has no % of its own: with one for the rainy seasons
        // the weather flow goes by it in the others, and the title's schedule does not.
        Row::Choice(s::DRY_RAIN) => {
            let has_any = !on(s::RAIN) || on(s::RAIN_WHERE) && settings::weather_flow().is_some();
            !settings::flow_decides() && has_any && settings::value(s::MODE) == 1
        }
        Row::Open(Page::SnowDry) => on(s::SNOW_DRY),
        Row::Open(Page::SnowRain) => on(s::SNOW_RAIN),
        Row::Open(Page::SnowMissions) => on(s::SNOW_MISSIONS) || (on(s::MISSIONS) && settings::weather_flow().is_none()),
        Row::Mission(_) => settings::weather_flow().is_none(),
        Row::Choice(s::YOUR_TRACKS_STAY | s::YOUR_TRACKS_SNOWING | s::TRACKS_STAY | s::TRACKS_SNOWING | s::TRACKS_CARS | s::NEVER_BARE | s::RUTS | s::WET_ASPHALT) => on(s::TRACKS),
        Row::Choice(s::HAND_PRINTS) => on(s::FOOTPRINTS),
        Row::Choice(s::HELI_HIGH) => on(s::HELI),
        Row::Choice(s::BARE_STAYS) => on(s::HELI) || on(s::MARKS),
        Row::Choice(s::POWDER) => on(s::SNOW_CARS),
        Row::Choice(s::SUMMER_TIRES | s::TIRE_FEEL) => on(s::SNOW_GRIP),
        Row::Choice(s::BUBBLE_RADIUS | s::BUBBLE_STAY | s::BUBBLE_RADIUS_SNOWING | s::BUBBLE_STAY_SNOWING) => on(s::BUBBLE),
        _ => true,
    }
}

/// How it is with the snow now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Snowy {
    Off,
    /// Only on the days of Christmas, and it is none of them.
    Christmas,
    /// Its season is another one than this.
    NotNow(usize),
    /// No world is loaded.
    Waits,
    /// It falls, but the ground is to have none.
    Bare,
    /// The mission on now has a weather of its own.
    Mission,
    On,
}

fn snowy() -> Snowy {
    let snow = settings::snow();
    let rank = settings::season_now();
    let season = match (snow.when, rank) {
        (When::Off, _) => Some(Snowy::Off),
        (_, None) => Some(Snowy::Waits),
        (When::Winter, Some(rank)) if rank > 1 => Some(Snowy::NotNow(rank)),
        _ => None,
    };
    match season {
        Some(why) if !(snow.christmas && crate::snow::is_christmas()) => if why == Snowy::Off && snow.christmas { Snowy::Christmas } else { why },
        _ if rank.is_none() => Snowy::Waits,
        _ if native::present() && settings::value(s::SNOW_GROUND) == 0 => Snowy::Bare,
        _ if native::present() && !snow.missions && !native::lies() => Snowy::Mission,
        _ => Snowy::On,
    }
}

/// Why no snow lies now and what to choose for it, in the menu's language.
fn why_no_snow() -> Option<String> {
    let native = native::present();
    let name = tr(CHOICES[s::SNOW].label);
    Some(match snowy() {
        Snowy::Off if native => lang::fill("No snow: {} is off. Set it to every season for snow now, or to winter only.", &[name]),
        Snowy::Off => lang::fill("No snow: {} is off. Set it to winter only or every season.", &[name]),
        Snowy::Christmas => lang::fill("No snow now: it comes from 24 to 26 December. For more, set {} to every season or winter only.", &[name]),
        // Whether a winter comes at all is not up to the days: by the story, or by what is chosen for the seasons.
        Snowy::NotNow(rank) => {
            let text = if vanilla() || !has(seasons(None), 0) {
                "No snow now: it is {}. For snow now, set {} to every season."
            } else {
                "No snow now: it is {}. Set {} to every season, or wait for winter."
            };
            lang::fill(text, &[&lang::season(SEASONS[rank]), name])
        }
        Snowy::Bare => tr("No snow lies: Snow on the ground is off. Turn it on below.").to_owned(),
        Snowy::Mission => tr("No snow now: this mission has its own weather, and Snow in missions is off.").to_owned(),
        Snowy::Waits | Snowy::On => return None,
    })
}

/// The pages with rows chosen here: the rows of each but for those that [`there`] leaves out, its name, and the help of
/// the row that opens it.
const LISTS: [(Page, &[Row], &str, &str); 14] = [
    (Page::SeasonsFirst, &[
        Row::Choice(s::MODE),
        Row::Choice(s::DAYS),
        Row::Shuffle,
        Row::Open(Page::SeasonSettings),
    ], "Seasons", "How the seasons change, how long each lasts, and a new one at once."),
    // All of the rain's page but the rain fix needs native snow. Without it, that is here (see [`Menu::rows_of`]).
    (Page::WeatherFirst, &[
        Row::Choice(s::FLOW),
        Row::Open(Page::RareFlow),
        Row::Open(Page::Chances),
        Row::Open(Page::Rain),
        Row::Choice(s::RAIN_FIX),
        Row::Open(Page::Preview),
        Row::Open(Page::Extras),
    ], "Weather", "How the weather changes, how much rain and storms there are, and a preview of each weather."),
    (Page::TimeFirst, &[Row::Clock, Row::Choice(s::CLOCK_SPEED), Row::Choice(s::DAY), Row::Choice(s::NIGHT)], "Time", "What time it is now, and how long days and nights last."),
    (Page::SeasonSettings, &[
        Row::Open(Page::Weathers),
        Row::Open(Page::Seasons),
        Row::Choice(s::CHANCE),
        Row::Choice(s::AFTER),
    ], "Season settings", "Which seasons come, how often, and which weathers each of them has."),
    (Page::Chances, &[
        Row::Choice(s::FLOW_OVERRIDE),
        Row::Choice(s::RAIN),
        Row::Choice(s::RAIN_WHERE),
        Row::Choice(s::RAIN_LENGTH),
        Row::Choice(s::DRY_RAIN),
        Row::Choice(s::STORMS),
        Row::Choice(s::FOG),
        Row::Choice(s::CLOUDS),
        Row::Choice(s::HURRICANES),
    ], "Weather chances", "How much rain, storms, fog and clouds there are, and how often hurricanes come."),
    (Page::Rain, &[
        Row::Choice(s::RAIN_FIX),
        Row::Choice(s::RAIN_FAR),
        Row::Choice(s::RAIN_SEEN),
        Row::Choice(s::RAIN_QUICK),
        Row::Choice(s::WET_BY_WEATHER),
        Row::Choice(s::ROADS_WET),
        Row::Choice(s::DRY_BY_WEATHER),
        Row::Choice(s::ROADS_DRY),
    ], "Rain", "How far you see rain, how fast it falls, and how fast roads get wet and dry."),
    (Page::Menu, &[
        Row::Key(For::Menu),
        Row::Pad(For::Menu),
        Row::Choice(s::MENU_SLOW),
        Row::Key(For::Slow),
        Row::Pad(For::Slow),
        Row::Choice(s::SIZE),
        Row::Choice(s::PLACE),
        Row::Choice(s::PICTURE),
        Row::Choice(s::OPACITY),
        Row::Choice(s::CLOCK),
        Row::Choice(s::LANGUAGE),
        Row::Choice(s::CHECK_UPDATES),
        Row::Reset,
    ], "Settings", "The key that opens this menu, its size, place and look, and a reset."),
    // Snow lies all its season and falls where a rain turns to snow or a dry weather brings it.
    (Page::Snow, &[
        Row::Choice(s::SNOW),
        Row::Choice(s::SNOW_GROUND),
        Row::Choice(s::SNOW_CITY),
        Row::Choice(s::SNOW_STRENGTH),
        Row::Choice(s::DRY_ROOFS),
        Row::Open(Page::SnowFall),
        Row::Open(Page::SnowCars),
        Row::Open(Page::SnowTracks),
        Row::Open(Page::SnowMarks),
        Row::Open(Page::Bubble),
        Row::Open(Page::SnowExtras),
    ], "Snow", "When snow lies and falls, how much of it, and the tracks in it."),
    (Page::SnowExtras, &[
        Row::Choice(s::CHRISTMAS),
        Row::Choice(s::SNOW_DRY),
        Row::Open(Page::SnowDry),
        Row::Choice(s::SNOW_MISSIONS),
        Row::Open(Page::SnowMissions),
        Row::Choice(s::DRY_SEA),
    ], "Off by default", "Extras that are off until you turn them on: White Christmas, snow in missions and more."),
    (Page::SnowFall, &[
        Row::Choice(s::SNOW_TYPE),
        Row::Choice(s::SNOW_AMOUNT),
        Row::Choice(s::SNOW_QUICK),
        Row::Choice(s::SNOW_FAR),
        Row::Choice(s::SNOW_RAIN),
        Row::Open(Page::SnowRain),
    ], "Falling snow", "What kind of snow falls, how much, how fast and how far around you."),
    (Page::SnowTracks, &[
        Row::Choice(s::TRACKS),
        Row::Choice(s::YOUR_TRACKS_STAY),
        Row::Choice(s::YOUR_TRACKS_SNOWING),
        Row::Choice(s::TRACKS_STAY),
        Row::Choice(s::TRACKS_SNOWING),
        Row::Choice(s::TRACKS_CARS),
        Row::Choice(s::NEVER_BARE),
        Row::Choice(s::RUTS),
        Row::Choice(s::WET_ASPHALT),
    ], "Tire tracks", "How far you see the tracks of wheels in the snow, and how long they stay."),
    (Page::SnowMarks, &[
        Row::Choice(s::FOOTPRINTS),
        Row::Choice(s::HAND_PRINTS),
        Row::Choice(s::MARKS),
        Row::Choice(s::HELI),
        Row::Choice(s::HELI_HIGH),
        Row::Choice(s::BARE_STAYS),
    ], "Footprints and marks", "Footprints, bare ground under parked cars and fires, and the wind of helicopters."),
    (Page::SnowCars, &[
        Row::Choice(s::SNOW_GRIP),
        Row::Choice(s::TIRE_FEEL),
        Row::Choice(s::SUMMER_TIRES),
        Row::Choice(s::SNOW_FROM_WHEELS),
        Row::Choice(s::SNOW_CARS),
        Row::Choice(s::POWDER),
    ], "Cars", "How slippery snow is, and the snow that flies up behind wheels, lies on cars and blows off them."),
    (Page::Bubble, &[
        Row::Choice(s::BUBBLE),
        Row::Choice(s::BUBBLE_RADIUS),
        Row::Choice(s::BUBBLE_STAY),
        Row::Choice(s::BUBBLE_RADIUS_SNOWING),
        Row::Choice(s::BUBBLE_STAY_SNOWING),
    ], "Bubble around you", CHOICES[s::BUBBLE].help),
];
/// The other pages by name, but for those of single weathers.
const OTHERS: [(Page, &str, &str); 9] = [
    (Page::Seasons, "Season chances", "Which of the eight seasons come. On: as often as Season mode has it. %: this often. Over 100% in all, each gets less."),
    (Page::Weathers, "Weathers of each season", "Choose which weathers winter, spring, summer and autumn can have."),
    (Page::Preview, "Weather preview", "Pick a weather and see it at once. It stays until you switch it off here."),
    (Page::Rare, "Rare weather", "An eclipse, northern lights, silent lightning and more: weathers the game does not have."),
    (Page::RareFlow, "Rare weather", "Weathers the game does not have: let them come now and then, and choose which. To see one now: Weather preview."),
    (Page::Extras, "Off by default", "Extras that are off until you turn them on: blood rain and the missions' weathers."),
    (Page::SnowDry, "Dry weathers", "Which of the dry weathers can bring snow."),
    (Page::SnowRain, "Rainy weathers", "Which rains can turn into snow."),
    (Page::SnowMissions, "Mission weathers", "Which mission weathers can have snow."),
];

/// Said to be experimental: snow as a whole and the tracks in it, and the weathers that the game does not have.
const EXPERIMENTAL: [Row; 5] = [Row::Choice(s::SNOW), Row::Open(Page::SnowTracks), Row::Choice(s::TRACKS), Row::Open(Page::RareFlow), Row::Open(Page::Rare)];

const OF_A_SEASON: &str = "See each of the game's weathers for this season.";
/// The weather preview's pages of single weather types: what each has, its name and help.
const TYPE_PAGES: [(Page, Group, &str, &str); 7] = [
    (Page::Winter, Group::Winter, "Winter", OF_A_SEASON),
    (Page::Spring, Group::Spring, "Spring", OF_A_SEASON),
    (Page::Summer, Group::Summer, "Summer", OF_A_SEASON),
    (Page::Autumn, Group::Autumn, "Autumn", OF_A_SEASON),
    (Page::Missions, Group::Missions, "Mission weathers", "See each weather made for a mission."),
    (Page::NoSeason, Group::NoSeason, "Without a season", "Weathers made for no season. Winter 1 has some of them."),
    (Page::Basic, Group::Basic, "Basic weathers", "Simple ones no season has, such as hail and a sandstorm."),
];

/// The pages under "Weathers of each season", in the order of the settings' lists.
const SEASON_PAGES: [(Page, &str); 4] =
    [(Page::InWinter, "Winter"), (Page::InSpring, "Spring"), (Page::InSummer, "Summer"), (Page::InAutumn, "Autumn")];

/// The name of a page, and the help of the row that opens it.
fn about(page: Page) -> (&'static str, &'static str) {
    let lists = LISTS.iter().map(|p| (p.0, p.2, p.3));
    let types = TYPE_PAGES.iter().map(|p| (p.0, p.2, p.3));
    let seasons = SEASON_PAGES.iter().map(|p| (p.0, p.1, "Which weathers this season can have, and whether it comes at all."));
    let mut all = lists.chain(OTHERS).chain(types).chain(seasons);
    all.find(|p| p.0 == page).map_or(("", ""), |p| (p.1, p.2))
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

/// Shortest time between two Shuffles.
const SHUFFLE_GAP: Duration = Duration::from_millis(1500);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Do {
    Up,
    Down,
    Left,
    Right,
    Ok,
    Back,
    Default,
    /// The section before, or the next one.
    Section(i32),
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
    /// The section selected last.
    main_sel: usize,
    top: usize,
    dirty: bool,
    /// When something was last done in it.
    done: Option<Instant>,
    /// The choice selected, since when, and whether it was changed since.
    on: Option<(usize, Instant, bool)>,
    /// Lost its mark in this session: its new default is still told.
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
    /// L1 or R1 pressed, and since when: a tap goes to another section.
    tap: Option<(u32, Instant)>,
    /// The weather's sign shown last.
    sky: Sign,
    /// The game's window was in front since the menu was opened.
    front: bool,
    /// Frames with the menu closed.
    frames: u32,
    /// The last Shuffle: the next only after `SHUFFLE_GAP`.
    shuffled: Option<Instant>,
    /// Waits for a new key or pad combination to be pressed.
    asks: Option<Asks>,
}

/// A key (or, with `pad`, a pad combination) for something is to be pressed now.
struct Asks {
    of: For,
    pad: bool,
    until: Instant,
    /// Nothing is held any more from before.
    ready: bool,
    /// The buttons held, in the order they were pressed.
    held: Vec<u32>,
}

/// So long it waits for that.
const ASKS_FOR: Duration = Duration::from_secs(8);
const UNCHANGED: &str = "Nothing was changed.";
/// For each [`For`].
const SAVED: [&str; 2] = ["Saved. It opens and closes the menu from now on.", "Saved. It turns slow motion off and on in this menu."];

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
    tap: None,
    sky: Sign::Sun,
    front: false,
    frames: 0,
    shuffled: None,
    asks: None,
};

impl Menu {
    fn rows(&self) -> Vec<Row> {
        Self::rows_of(self.page)
    }

    /// The rows of `page` that are there now.
    fn rows_of(page: Page) -> Vec<Row> {
        let native = native::present();
        let mut rows = Self::all_rows(page);
        rows.retain(|&r| match r {
            Row::Open(Page::Rain) => native,
            Row::Choice(s::RAIN_FIX) if page == Page::WeatherFirst => !native,
            _ => there(r),
        });
        rows
    }

    fn all_rows(page: Page) -> Vec<Row> {
        match page {
            Page::Main => SECTIONS.iter().map(|p| Row::Open(p.0)).collect(),
            Page::Start => (0..STARTS.len()).map(Row::Start).collect(),
            Page::Seasons => (0..8).map(Row::Season).collect(),
            Page::Preview => {
                // Never an empty page: they come once the world is loaded, as the kinds do.
                let pages = TYPE_PAGES.iter().filter(|p| !settings::types_for(p.1).is_empty());
                [Row::PreviewOff, Row::Open(Page::Rare)]
                    .into_iter()
                    .chain(pages.map(|p| Row::Open(p.0)))
                    .chain(settings::kinds().into_iter().map(|(k, n)| Row::Kind(k, n)))
                    .collect()
            }
            Page::Rare => (0..wonders::ALL.len()).map(Row::Rare).collect(),
            Page::RareFlow => [s::RARE, s::RARE_SEASONS].into_iter().map(Row::Choice).chain((0..wonders::ALL.len()).map(Row::RareComes)).collect(),
            Page::Winter | Page::Spring | Page::Summer | Page::Autumn | Page::Missions | Page::NoSeason | Page::Basic => {
                TYPE_PAGES.iter().filter(|p| p.0 == page).flat_map(|p| settings::types_for(p.1)).map(Row::Type).collect()
            }
            Page::Weathers => std::iter::once(Row::Choice(s::WEATHERS_FROM)).chain(SEASON_PAGES.iter().map(|p| Row::Open(p.0))).collect(),
            Page::InWinter | Page::InSpring | Page::InSummer | Page::InAutumn => {
                let season = SEASON_PAGES.iter().position(|p| p.0 == page).unwrap_or(0);
                std::iter::once(Row::Comes(season)).chain(settings::season_kinds().into_iter().map(|k| Row::ComesIn(season, k.0))).collect()
            }
            Page::SnowDry | Page::SnowRain => {
                let wet = page == Page::SnowRain;
                settings::snow_kinds().into_iter().filter(|k| k.2 == wet).map(|k| Row::SnowKind(k.0)).collect()
            }
            Page::SnowMissions => settings::missions().into_iter().map(|m| Row::SnowMission(m.0)).collect(),
            Page::Extras => {
                let missions = settings::mission_weathers().then(settings::missions).unwrap_or_default();
                [s::BLOOD, s::MISSIONS].map(Row::Choice).into_iter().chain(missions.into_iter().map(|m| Row::Mission(m.0))).collect()
            }
            Page::SeasonsFirst | Page::WeatherFirst | Page::TimeFirst | Page::SeasonSettings | Page::Chances | Page::Rain | Page::Menu | Page::Snow | Page::SnowExtras | Page::SnowFall | Page::SnowTracks
            | Page::SnowMarks | Page::SnowCars | Page::Bubble => LISTS.iter().filter(|p| p.0 == page).flat_map(|p| p.1.iter().copied()).collect(),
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
        const FROM: [Page; 8] =
            [Page::SeasonsFirst, Page::WeatherFirst, Page::SeasonSettings, Page::Snow, Page::SnowExtras, Page::SnowFall, Page::Preview, Page::Weathers];
        FROM.into_iter().find(|&from| Self::all_rows(from).contains(&Row::Open(page))).unwrap_or(Page::Main)
    }

    /// The section that is selected or that the open page belongs to, as an index into [`SECTIONS`].
    fn section(&self) -> usize {
        if self.page == Page::Main {
            return self.sel.min(SECTIONS.len() - 1);
        }
        let mut page = self.page;
        while Self::parent(page) != Page::Main {
            page = Self::parent(page);
        }
        SECTIONS.iter().position(|s| s.0 == page).unwrap_or(0)
    }

    /// Whether a weather is picked on this page to see it come.
    fn shows_weather(page: Page) -> bool {
        matches!(page, Page::Preview | Page::Rare) || TYPE_PAGES.iter().any(|p| p.0 == page)
    }

    /// Whether the preview shows this row's weather now, or one of the page it opens.
    fn previewed(row: Row) -> bool {
        match row {
            Row::Kind(kind, _) => settings::preview_kind() == Some(kind),
            Row::Type(ty) => settings::preview_type() == Some(ty as i32),
            Row::Rare(which) => wonders::on() == Some(which),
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
        if self.page == Page::Start {
            self.begin();
        }
        self.land(Instant::now());
        (self.repeat, self.asks, self.front) = (None, None, false);
        if std::mem::take(&mut self.dirty) {
            settings::save();
        }
    }

    /// From the first page to the main one.
    fn begin(&mut self) {
        (self.page, self.sel, self.main_sel, self.top) = (Page::Main, 0, 0, 0);
    }

    fn act(&mut self, what: Do) {
        if what == Do::Toggle {
            if self.open {
                self.close();
            } else {
                self.open = true;
                if settings::first_start() {
                    (self.page, self.sel, self.top) = (Page::Start, 0, 0);
                    // Kept as soon as the menu closes: it is not asked again.
                    self.dirty = true;
                }
                settings::not_first();
            }
            return;
        }
        if !self.open {
            return;
        }
        self.said = "";
        self.done = Some(Instant::now());
        let language = settings::value(s::LANGUAGE);
        let sure = std::mem::take(&mut self.sure);
        let rows = self.rows();
        self.sel = self.sel.min(rows.len() - 1);
        // Mirrored, what comes next stands at the left.
        let what = match what {
            Do::Left if lang::rtl() => Do::Right,
            Do::Right if lang::rtl() => Do::Left,
            _ => what,
        };
        let by = if what == Do::Left { -1 } else { 1 };
        // Among the sections, which stand side by side.
        let what = match what {
            Do::Left | Do::Right if self.page == Page::Main => Do::Section(by),
            Do::Down if self.page == Page::Main => Do::Ok,
            _ => what,
        };
        match what {
            Do::Section(_) if self.page == Page::Start => {}
            Do::Up if self.page == Page::Main => {}
            Do::Section(by) => {
                let to = (self.section() as i32 + by).rem_euclid(SECTIONS.len() as i32) as usize;
                if self.page == Page::Main { self.sel = to } else { self.go(SECTIONS[to].0) }
            }
            Do::Up => self.sel = (self.sel + rows.len() - 1) % rows.len(),
            Do::Down => self.sel = (self.sel + 1) % rows.len(),
            Do::Back if self.page == Page::Main => self.close(),
            Do::Back if self.page == Page::Start => self.begin(),
            Do::Back => {
                let from = self.page;
                self.go(Self::parent(from));
                // On the row it was opened from.
                self.sel = self.rows().iter().position(|r| *r == Row::Open(from)).unwrap_or(self.sel);
            }
            Do::Default | Do::Left | Do::Right | Do::Ok if idle(rows[self.sel]).is_some() => self.said = idle(rows[self.sel]).unwrap_or_default(),
            Do::Default => {
                let changed = match rows[self.sel] {
                    Row::Choice(i) => settings::to_default(i),
                    Row::Key(of) => inputs::set_key(of, inputs::defaults(of).0),
                    Row::Pad(of) => inputs::set_pad(of, inputs::defaults(of).1),
                    Row::Season(rank) => settings::season_to_default(rank),
                    Row::Mission(hash) => settings::tick_to_default(settings::Ticks::Missions, hash),
                    Row::SnowKind(hash) => settings::tick_to_default(settings::Ticks::SnowKinds, hash),
                    Row::SnowMission(hash) => settings::tick_to_default(settings::Ticks::SnowMissions, hash),
                    Row::RareComes(which) => settings::tick_to_default(settings::Ticks::Rare, wonders::key(which)),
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
                Row::Choice(i) => {
                    settings::step(i, by);
                    self.dirty = true;
                    self.touched();
                }
                row @ (Row::Key(of) | Row::Pad(of)) if what == Do::Ok => {
                    self.asks = Some(Asks { of, pad: row == Row::Pad(of), until: Instant::now() + ASKS_FOR, ready: false, held: Vec::new() });
                }
                row @ (Row::Key(of) | Row::Pad(of)) => {
                    if row == Row::Key(of) { inputs::step_key(of, by) } else { inputs::step_pad(of, by) }
                    self.dirty = true;
                }
                Row::Clock if what == Do::Ok => crate::clock::set(),
                Row::Clock => crate::clock::pick(by),
                Row::Season(rank) => {
                    self.dirty = true;
                    if !settings::step_season(rank, by) {
                        self.said = "One season has to stay on.";
                    }
                }
                Row::Start(way) if what == Do::Ok => {
                    if way < 3 {
                        settings::choose(s::MODE, u8::from(way > 0));
                    }
                    if way == 2 {
                        settings::choose(s::SNOW, 2);
                    }
                    self.dirty = true;
                    self.begin();
                    if way < 3 {
                        self.touched();
                        self.said = "Done. You can change everything here.";
                    }
                }
                Row::Start(_) => {}
                Row::Shuffle if what == Do::Ok => {
                    if self.shuffled.is_some_and(|t| t.elapsed() < SHUFFLE_GAP) {
                        // Each one switches the title's season tables: not many a second.
                        self.said = "Wait a moment before the next shuffle.";
                    } else {
                        self.shuffled = Some(Instant::now());
                        settings::shuffle();
                        self.said = "A new season is on its way.";
                    }
                }
                Row::Open(page) if what != Do::Left => self.go(page),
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
                Row::Rare(which) if what == Do::Ok => {
                    settings::set_preview_kind(None);
                    settings::set_preview_type(None);
                    wonders::toggle(which);
                }
                Row::PreviewOff if what == Do::Ok => {
                    wonders::stop();
                    settings::set_preview_kind(None);
                    settings::set_preview_type(None);
                }
                Row::Type(ty) if what == Do::Ok => {
                    // Picked again: back to the schedule.
                    let again = settings::preview_type() == Some(ty as i32);
                    wonders::stop();
                    settings::set_preview_kind(None);
                    settings::set_preview_type((!again).then_some(ty as i32));
                }
                Row::Kind(kind, _) if what == Do::Ok => {
                    // Picked again: back to the schedule.
                    wonders::stop();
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
                Row::RareComes(which) => {
                    settings::toggle(settings::Ticks::Rare, wonders::key(which));
                    self.dirty = true;
                }
                Row::Comes(season) => {
                    let on = settings::season_comes(season as u8);
                    if settings::let_season_come(season as u8, !on) {
                        self.dirty = true;
                    } else {
                        self.said = "One season has to stay on.";
                    }
                }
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
        // Save immediately, including when the language is reset while the menu is open.
        if settings::value(s::LANGUAGE) != language {
            self.dirty = false;
            settings::save();
        }
    }

    /// The answer to [`Asks`], or that there is none.
    fn answered(&mut self, name: Result<String, &'static str>, now: Instant) {
        let Some(asks) = &mut self.asks else { return };
        self.done = Some(now);
        match name {
            Ok(name) => {
                let _ = if asks.pad { inputs::set_pad(asks.of, &name) } else { inputs::set_key(asks.of, &name) };
                self.said = SAVED[asks.of as usize];
                self.asks = None;
                self.dirty = false;
                settings::save();
            }
            // It goes on waiting for another one.
            Err(why) => {
                (asks.until, asks.ready) = (now + ASKS_FOR, false);
                asks.held.clear();
                self.said = why;
            }
        }
    }

    fn cancel_ask(&mut self) {
        self.asks = None;
        self.said = UNCHANGED;
    }

    /// A key that went down while the menu waits for one, or for the pad.
    fn asked_key(&mut self, key: u32, now: Instant) {
        match &self.asks {
            _ if key == VK_ESCAPE => self.cancel_ask(),
            Some(asks) if !asks.pad => self.answered(inputs::name_of_key(asks.of, key), now),
            _ => {}
        }
    }

    /// The pad while the menu waits, each frame. A combination is all that was held when the first of its buttons is let
    /// go, the last one pressed being the one to press.
    fn asked_pad(&mut self, held: u32, now: Instant) {
        let Some(asks) = &mut self.asks else { return };
        if asks.held.is_empty() && now >= asks.until {
            self.cancel_ask();
        } else if !asks.ready {
            asks.ready = held == 0;
        } else if !asks.pad {
            if held & pad::B != 0 {
                self.cancel_ask();
            }
        } else if asks.held.iter().any(|b| held & b == 0) {
            let name = inputs::name_of_pad(asks.of, &asks.held);
            self.answered(name, now);
        } else {
            let new = (0..31).map(|i| 1 << i).filter(|b| held & b != 0 && !asks.held.contains(b)).collect::<Vec<u32>>();
            asks.held.extend(new);
        }
    }

    /// Whether the menu is to close: the game's window was in front and is not any more, or no script ran for a while (`passed`). Both times the
    /// game's own menu comes up. Then no script runs, so what is drawn last stays on the screen and nobody looks at what is pressed.
    fn is_left(&mut self, front: bool, passed: Duration) -> bool {
        const STOOD: Duration = Duration::from_secs(1);
        let left = self.front && !front || passed >= STOOD;
        self.front |= front;
        self.open && left
    }

    /// The menu's slow motion goes off, or on again.
    fn toggle_slow(&mut self) {
        settings::toggle_slow();
        (self.dirty, self.done) = (true, Some(Instant::now()));
    }

    /// The pad: presses, and a held direction repeating.
    fn pad(&mut self, pressed: u32, held: u32, now: Instant) {
        if self.asks.is_some() {
            self.asked_pad(held, now);
            return;
        }
        if pressed & pad::TOGGLE != 0 {
            self.act(Do::Toggle);
            return;
        }
        if pressed & pad::SLOW != 0 {
            self.toggle_slow();
            return;
        }
        // It would open the game's own menu over this one. (Not where it is a part of what opens this one.)
        let (hold, press) = inputs::pad(For::Menu).1;
        if self.open && pressed & pad::OPTIONS & !(hold | press) != 0 {
            self.close();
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
        self.tapped(pressed, held, now);
        if let Some((bit, at)) = self.repeat {
            if held & bit == 0 || !self.open {
                self.repeat = None;
            } else if now >= at {
                self.repeat = Some((bit, now + Duration::from_millis(90)));
                self.again(WHAT.iter().find(|w| w.0 == bit).map_or(Do::Up, |w| w.1));
            }
        }
    }

    /// L1 and R1 go to another section as they are let go, if nothing else was pressed meanwhile: held, they can be part
    /// of what closes the menu.
    fn tapped(&mut self, pressed: u32, held: u32, now: Instant) {
        const TAP: Duration = Duration::from_millis(500);
        for (bit, by) in [(pad::L1, -1), (pad::R1, 1)] {
            if pressed == bit && self.open {
                self.tap = Some((bit, now));
            }
            match self.tap {
                Some((tap, _)) if !self.open || pressed & !tap != 0 => self.tap = None,
                Some((tap, since)) if tap == bit && held & bit == 0 => {
                    self.tap = None;
                    if now.saturating_duration_since(since) < TAP {
                        self.act(Do::Section(by));
                    }
                }
                _ => {}
            }
        }
    }

    /// A held direction once more: round the end of the list, or of the sections, only on a new press.
    fn again(&mut self, what: Do) {
        let ends = match (self.page, lang::rtl()) {
            (Page::Main, false) => [Do::Left, Do::Right],
            (Page::Main, true) => [Do::Right, Do::Left],
            _ => [Do::Up, Do::Down],
        };
        if !(what == ends[0] && self.sel == 0 || what == ends[1] && self.sel + 1 >= self.rows().len()) {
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

    /// What the row that opens `page` tells of it, in the menu's language, whether anything there is not as at first, and
    /// whether nothing is on there.
    fn on_page(&self, page: Page) -> (String, bool, bool) {
        let changed = || Self::rows_of(page).into_iter().filter(|&r| self.label(r).3).count();
        let count = |n: usize| (if n == 0 { String::new() } else { lang::fill("{} set", &[&n.to_string()]) }, n != 0, false);
        let set = |i: usize| tr(CHOICES[i].choices[usize::from(settings::value(i))]).to_owned();
        let on = |i: &usize| settings::value(*i) != 0;
        let some = |n: usize| if n == 0 { tr("None on").to_owned() } else { lang::fill("{} on", &[&n.to_string()]) };
        match page {
            Page::Menu => (String::new(), false, false),
            // Those that are about one option above all say how that is set.
            Page::SnowFall if native::present() => (set(s::SNOW_TYPE), changed() != 0, false),
            Page::SnowCars => (lang::fill("Slippery: {}", &[&set(s::SNOW_GRIP)]), changed() != 0, false),
            Page::SnowTracks => (set(s::TRACKS), changed() != 0, !on(&s::TRACKS)),
            Page::Bubble => (set(if on(&s::BUBBLE) { s::BUBBLE_RADIUS } else { s::BUBBLE }), changed() != 0, !on(&s::BUBBLE)),
            Page::SnowMarks => {
                const ALL: [usize; 3] = [s::FOOTPRINTS, s::MARKS, s::HELI];
                let n = ALL.iter().filter(|i| on(i)).count();
                let value = if n == ALL.len() { tr("on").to_owned() } else if n == 0 { tr("off").to_owned() } else { some(n) };
                (value, changed() != 0, n == 0)
            }
            Page::Extras | Page::SnowExtras => {
                let n = Self::rows_of(page).into_iter().filter(|r| matches!(r, Row::Choice(i) if on(i)) && idle(*r).is_none()).count();
                (some(n), changed() != 0, n == 0)
            }
            Page::Seasons => {
                let on = settings::seasons_allowed().count_ones();
                (lang::fill("{} of 8 on", &[&on.to_string()]), (0..8).any(|r| settings::season(r) != 0), false)
            }
            Page::Weathers => {
                let from = settings::value(s::WEATHERS_FROM) != CHOICES[s::WEATHERS_FROM].default;
                let kinds = |season| settings::season_kinds().iter().filter(|k| !settings::comes_as_at_first(season, k.0)).count();
                count(usize::from(from) + (0..SEASON_PAGES.len()).map(kinds).sum::<usize>())
            }
            Page::InWinter | Page::InSpring | Page::InSummer | Page::InAutumn => {
                let season = SEASON_PAGES.iter().position(|p| p.0 == page).unwrap_or(0);
                let kinds: Vec<_> = settings::season_kinds().into_iter().filter(|k| can_come(season, k.0)).collect();
                let on = kinds.iter().filter(|k| settings::comes_in(season, k.0)).count();
                match settings::season_comes(season as u8) || vanilla() {
                    false => (tr("off").to_owned(), true, true),
                    // They come once the world is loaded.
                    true if kinds.is_empty() => (String::new(), false, false),
                    true => (
                        lang::fill("{} of {} on", &[&on.to_string(), &kinds.len().to_string()]),
                        kinds.iter().any(|k| !settings::comes_as_at_first(season, k.0)),
                        false,
                    ),
                }
            }
            Page::Preview => {
                let rare = wonders::on().is_some() && !wonders::came_by_itself();
                let on = settings::preview_kind().is_some() || settings::preview_type().is_some() || rare;
                (if on { tr("on").to_owned() } else { String::new() }, on, false)
            }
            Page::Rare => {
                let on = wonders::on().is_some();
                (if on { tr("now").to_owned() } else { String::new() }, on, false)
            }
            Page::RareFlow => {
                let all: Vec<bool> = Self::rows_of(page).into_iter().filter_map(|r| if let Row::RareComes(w) = r { Some(wonders::comes(w)) } else { None }).collect();
                let some = all.iter().filter(|c| **c).count();
                let value = if some == all.len() { set(s::RARE) } else { lang::fill("{} of {} on", &[&some.to_string(), &all.len().to_string()]) };
                (value, changed() != 0, !on(&s::RARE) || some == 0)
            }
            page if TYPE_PAGES.iter().any(|p| p.0 == page) => {
                let on = Self::previewed(Row::Open(page));
                (if on { tr("now").to_owned() } else { String::new() }, on, false)
            }
            _ => count(changed()),
        }
    }

    /// Whether what a row says is that nothing is on.
    fn is_off(&self, row: Row) -> bool {
        match row {
            Row::Choice(i) => matches!(CHOICES[i].choices[usize::from(settings::value(i))], "off" | "0%"),
            Row::Season(rank) => settings::SEASON_CHANCES[usize::from(settings::season(rank))] == "off",
            Row::Comes(season) => !settings::season_comes(season as u8),
            Row::ComesIn(season, kind) => !settings::comes_in(season, kind),
            Row::Mission(hash) => !settings::mission_on(hash),
            Row::SnowKind(hash) => !settings::ticked(settings::Ticks::SnowKinds, hash),
            Row::SnowMission(hash) => !settings::ticked(settings::Ticks::SnowMissions, hash),
            Row::RareComes(which) => !wonders::comes(which),
            Row::Open(page) => self.on_page(page).2,
            Row::Clock => crate::clock::says().is_none(),
            Row::Key(of) => inputs::key(of).1 == 0,
            Row::Pad(of) => inputs::pad(of).1 == (0, 0),
            _ => false,
        }
    }

    /// Label, value and help in the menu's language, and whether the value is not the default: of a row that changes
    /// nothing now ([`idle`]), "-" and why.
    fn label(&self, row: Row) -> (String, String, String, bool) {
        let (label, value, help, changed) = self.as_set(row);
        match idle(row) {
            Some(why) => (label, "-".into(), tr(why).to_owned(), false),
            None => (label, value, help, changed),
        }
    }

    /// The same of what is set there.
    fn as_set(&self, row: Row) -> (String, String, String, bool) {
        let all = |label: &str, value: String, help: &str, changed| (tr(label).to_owned(), value, tr(help).to_owned(), changed);
        let shown = |v: &str| tr(v).to_owned();
        match row {
            // Native snow: the same choices, said as they work there.
            Row::Choice(i @ (s::SNOW | s::SNOW_RAIN)) if native::present() => {
                let c = &CHOICES[i];
                let v = settings::value(i);
                let (label, help) = if i == s::SNOW {
                    (c.label, "When snow lies on the ground. Winter only: Winter 1 and 2. Every season: from now on, all year.")
                } else {
                    ("Rain falls as snow", "How often a rain in the snow season is snow instead. 100%: every time. It falls only where rain would: see Rain fix.")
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
                all(c.label, value, settings::help(i), v != c.default)
            }
            Row::Key(of) => {
                let now = inputs::key(of).0;
                let changed = now != inputs::defaults(of).0;
                let (label, help) = match of {
                    For::Menu => ("Menu key", "Opens this menu. Choose it, then press the key you want. Left and right: a few common ones."),
                    For::Slow => ("Slow motion key", "Turns slow motion off and on in this menu. Choose it, then press the key you want. Left and right: a few common ones."),
                };
                match self.asks {
                    Some(Asks { pad: false, of: asked, .. }) if asked == of => all(label, shown("press a key"), "Press the new key now. Esc: leave it as it is.", changed),
                    _ => all(label, if now == "off" { shown("off") } else { now }, help, changed),
                }
            }
            Row::Pad(of) => {
                let now = inputs::pad(of).0;
                let changed = now != inputs::defaults(of).1;
                let (label, asks, press, help) = match of {
                    For::Menu => (
                        "Menu on the pad",
                        "press the buttons",
                        "Hold one or two buttons, press one more, let go. Esc: leave it as it is.",
                        "Hold the first, press the last. Choose it, then press your own. Left and right: a few common ones.",
                    ),
                    For::Slow => (
                        "Slow motion on the pad",
                        "press the button",
                        "Press the new button now. Esc: leave it as it is.",
                        "Turns slow motion off and on in this menu. Choose it, then press the button you want. Left and right: a few common ones.",
                    ),
                };
                match self.asks {
                    Some(Asks { pad: true, of: asked, .. }) if asked == of => all(label, shown(asks), press, changed),
                    _ => all(label, if now == "off" { shown("off") } else { now }, help, changed),
                }
            }
            Row::Clock => {
                let is = crate::clock::says().unwrap_or_else(|| "-".into());
                let value = crate::clock::picked().map_or(is.clone(), |to| format!("{is} {} {to}", arrow_on()));
                all("Time of day", value, "Left and right: pick a time. Then choose it to set the clock. Past midnight the date changes too.", false)
            }
            Row::Start(way) => all(STARTS[way].0, String::new(), STARTS[way].1, false),
            Row::Shuffle => all("Shuffle season", shown("shuffle"), "A new season now, with another day's weather.", false),
            Row::Open(page) => {
                let (label, help) = about(page);
                let (value, changed, _) = self.on_page(page);
                all(label, value, help, changed)
            }
            Row::Comes(season) => {
                let on = settings::season_comes(season as u8);
                let help = "Off: this season never comes. How often it comes: see Season chances in Season settings.";
                all(SEASON_PAGES[season].1, shown(if on { "on" } else { "off" }), help, !on)
            }
            Row::ComesIn(season, kind) => {
                let name = settings::season_kinds().into_iter().find(|k| k.0 == kind).and_then(|k| k.1).map_or_else(|| format!("{kind:08X}"), |n| tr(n).to_owned());
                let help = if is_its_own(season, kind) { "On: it can come in this season." } else { "On: it can come in this season. The game itself has none then." };
                let on = settings::comes_in(season, kind);
                let (_, value, help, changed) = all("", shown(if on { "on" } else { "off" }), help, !settings::comes_as_at_first(season, kind));
                (name, value, help, changed)
            }
            Row::Mission(hash) => {
                // The name in English, as the game's.
                let on = settings::mission_on(hash);
                let name = settings::missions().into_iter().find(|m| m.0 == hash).map_or_else(|| format!("{hash:08X}"), |m| m.1);
                let (_, value, help, _) = all("", shown(if on { "on" } else { "off" }), "On: it can come in free roam.", !on);
                (name, value, help, !on)
            }
            Row::SnowKind(hash) | Row::SnowMission(hash) => {
                // The name in English, as the game's.
                let (list, name) = match row {
                    Row::SnowKind(_) => (settings::Ticks::SnowKinds, settings::snow_kinds().into_iter().find(|k| k.0 == hash).map(|k| k.1)),
                    _ => (settings::Ticks::SnowMissions, settings::missions().into_iter().find(|m| m.0 == hash).map(|m| m.1)),
                };
                let on = settings::ticked(list, hash);
                let (_, value, help, _) = all("", shown(if on { "on" } else { "off" }), "On: it can bring snow.", !on);
                (name.unwrap_or_else(|| format!("{hash:08X}")), value, help, !on)
            }
            Row::Reset => all("Reset everything", shown("reset"), "All settings of this mod back to their defaults.", false),
            Row::Season(rank) => {
                let v = settings::season(rank);
                let (_, value, help, changed) = all("", shown(settings::SEASON_CHANCES[usize::from(v)]), ABOUT[usize::from(rank)], v != 0);
                (lang::season(SEASONS[usize::from(rank)]), value, help, changed)
            }
            Row::PreviewOff => {
                let off = settings::preview_kind().is_none() && settings::preview_type().is_none() && wonders::on().is_none();
                all(
                    "Off: the schedule's weather",
                    if off { shown("now") } else { String::new() },
                    "Back to the normal weather. A mission does this too.",
                    false,
                )
            }
            Row::Rare(which) => {
                let on = wonders::on() == Some(which);
                all(wonders::ALL[which].name, if on { shown("now") } else { String::new() }, wonders::ALL[which].help, on)
            }
            Row::RareComes(which) => {
                let (on, one) = (wonders::comes(which), &wonders::ALL[which]);
                all(one.name, shown(if on { "on" } else { "off" }), if settings::rare_in_any_season() { one.help } else { one.comes }, !on)
            }
            Row::Kind(kind, name) => {
                let on = settings::preview_kind() == Some(kind);
                let name = name.map_or_else(|| format!("{kind:08X}"), |n| tr(n).to_owned());
                let (_, value, help, _) =
                    all("", if on { shown("now") } else { String::new() }, "Choose it to see it at once. It stays until you switch it off.", on);
                (name, value, help, on)
            }
            Row::Type(ty) => {
                // The name in English, as the game's.
                let on = settings::preview_type() == Some(ty as i32);
                let name = settings::type_name(ty).unwrap_or_else(|| format!("#{ty}"));
                let (_, value, help, _) =
                    all("", if on { shown("now") } else { String::new() }, "Choose it to see it at once. It stays until you switch it off.", on);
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
    if menu.open && menu.asks.is_some() {
        if !down {
            menu.asked_key(key, Instant::now());
        }
        return;
    }
    menu.key_down(key, down, Instant::now());
    if key == inputs::key(For::Menu).1 {
        if !down {
            device::key();
            menu.act(Do::Toggle);
        }
        return;
    }
    if !menu.open {
        return;
    }
    if key == inputs::key(For::Slow).1 {
        if !down {
            device::key();
            menu.toggle_slow();
        }
        return;
    }
    let what = match key {
        // It would open the game's own menu over this one.
        VK_ESCAPE if !down => Do::Toggle,
        VK_UP | VK_DOWN | VK_LEFT | VK_RIGHT => {
            let Some(what) = arrow(key) else { return };
            what
        }
        VK_RETURN if !down => Do::Ok,
        VK_Q if !down => Do::Section(-1),
        VK_E if !down => Do::Section(1),
        VK_BACK if !down => Do::Back,
        VK_DELETE if !down => Do::Default,
        _ => return,
    };
    // Not for every key: ViceHook tells the buttons of a pad as keys too.
    device::key();
    menu.act(what);
}

pub(crate) fn set_problem(problem: Option<Problem>) {
    MENU.lock().unwrap_or_else(|e| e.into_inner()).problem = problem;
}

/// Once per frame, from the script.
pub(crate) fn frame(api: &Api) {
    /// When the last one was.
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let passed = LAST.lock().unwrap_or_else(|e| e.into_inner()).replace(Instant::now()).map_or(Duration::ZERO, |last| last.elapsed());
    let mut menu = MENU.lock().unwrap_or_else(|e| e.into_inner());
    if menu.open && menu.is_left(panel::in_front(), passed) {
        menu.close();
    }
    let combos = || pad::Combos { menu: inputs::pad(For::Menu).1, slow: inputs::pad(For::Slow).1 };
    pad::set(menu.open, combos());
    let (pressed, held) = pad::poll(api);
    menu.pad(pressed, held, Instant::now());
    let first = if api.hook_version() < NO_REPEATS { FIRST_OLD } else { FIRST };
    // SAFETY: a plain query.
    menu.held_key(Instant::now(), first, |key| unsafe { GetAsyncKeyState(key as i32) } < 0);
    pad::set(menu.open, combos());
    if !menu.open {
        menu.prepare(api);
    }
    if menu.open {
        api.block(&[VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_RETURN, VK_BACK, VK_DELETE, VK_ESCAPE, VK_Q, VK_E].map(|k| k as i32));
        if let Some(slow) = Some(inputs::key(For::Slow).1).filter(|key| *key != 0) {
            api.block(&[slow as i32]);
        }
        if menu.asks.is_some() {
            // Any of them may be pressed now, and none is for the game.
            api.block(&std::array::from_fn::<i32, 0xF7, _>(|k| k as i32 + 0x08));
        }
        panel::draw(api, stand(menu.page), device::last(), &menu.view());
        // Not only when it is closed: some quit the game with it open.
        if menu.save_open(Instant::now()) {
            settings::save();
        }
    }
    crate::clock::frame(api, menu.open, menu.rows().get(menu.sel) == Some(&Row::Clock));
    crate::slow::frame(api, menu.open, Menu::shows_weather(menu.page));
}

/// What stands between something and what comes after it.
fn arrow_on() -> &'static str {
    if lang::rtl() { "\u{2190}" } else { "\u{2192}" }
}

/// The weather now with what comes next, and the season with the time.
fn now() -> [Vec<String>; 2] {
    let line = settings::world_line();
    let mut parts = line.split(['\n']).flat_map(|l| l.split("   "));
    let arrow = arrow_on();
    let mut weather = vec![match parts.next().and_then(|p| p.strip_prefix("Weather: ")) {
        // A rare one goes by its own name: the game knows only the weather it is made of.
        Some(now) if !now.starts_with("waiting") => match wonders::on() {
            Some(which) => tr(wonders::ALL[which].name).to_owned(),
            None => capital(&weather_now(now)).replace("->", arrow),
        },
        _ => tr("Weather: waiting for the world").to_owned(),
    }];
    let season = parts.next().and_then(|p| p.strip_prefix("Season: ")).map(lang::season);
    // The in-game time ("Time: 01:30"), the PC's, or both.
    let clock = settings::value(s::CLOCK);
    let game = line.split(['\n']).flat_map(|l| l.split("   ")).find_map(|p| p.strip_prefix("Time: ")).filter(|_| clock & 1 != 0).map(str::to_owned);
    let real = (clock & 2 != 0).then(|| {
        // SAFETY: fills the struct it is given.
        let now = unsafe {
            let mut st = std::mem::zeroed::<windows_sys::Win32::Foundation::SYSTEMTIME>();
            windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut st);
            st
        };
        format!("{:02}:{:02}", now.wHour, now.wMinute)
    });
    let times = [game, real].into_iter().flatten().collect::<Vec<_>>().join(" / ");
    if let Some(next) = settings::next_season() {
        weather.push(lang::fill("Next: {} (waits)", &[&lang::season(SEASONS[next])]));
    }
    if line.contains("Hurricane!") {
        weather.push(format!("{}!", tr("Hurricane")));
    }
    [weather, season.into_iter().chain(Some(times)).filter(|t| !t.is_empty()).collect()]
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

/// What the menu says while the mod is not running.
fn why_not(p: Problem, by: Option<&str>) -> String {
    let text = match p {
        Problem::Taken => {
            // A mod's file is taken out; anything else is the launcher's.
            let text = match by {
                Some(file) if file.to_ascii_lowercase().ends_with(".asi") => "Not running: {} already changes the weather.|Take that mod out, then start the game again.",
                Some(_) => "Not running: {} already changes the weather.|In the launcher, turn off Dynamic Weather Fix and Rain Fix, then restart.",
                None => "Not running: another weather fix is on.|In the launcher, turn off Dynamic Weather Fix and Rain Fix, then restart.",
            };
            let short = |file: &str| if file.chars().count() > 30 { format!("{}...", file.chars().take(27).collect::<String>()) } else { file.to_owned() };
            return lang::fill(text, &[&by.map_or(String::new(), short)]);
        }
        Problem::OtherBuild => "Not running: this is not game build 1.0.2.1,|the only one this mod knows.",
        Problem::Failed => "Not running: see DynamicWeatherSeasons.log|next to ViceHook.dll.",
    };
    tr(text).to_owned()
}

/// Where the menu stands: the first page always in the middle.
fn stand(page: Page) -> Stand {
    let place = if page == Page::Start { 2 } else { settings::value(s::PLACE) };
    Stand { size: settings::menu_size(), place, alpha: settings::menu_alpha() }
}

/// With a capital first letter, but for "x1.5" and the like.
fn capital(text: &str) -> String {
    let mut chars = text.chars();
    match (chars.next(), chars.clone().next()) {
        (Some(a), next) if !next.is_some_and(|c| c.is_ascii_digit()) => lang::upper(a) + chars.as_str(),
        _ => text.to_owned(),
    }
}

/// For a choice whose values are on a scale: how many of its tubes are lit, and of how many. "off" and "0%" light none.
fn scale(i: usize) -> Option<Scale> {
    const LEVELS: [&str; 9] = ["off", "rare", "less", "low", "normal", "more", "high", "most", "ultra"];
    /// Seconds, minutes and hours as seconds; anything else by its number.
    fn amount(value: &str) -> Option<f32> {
        if value == "off" {
            return Some(0.0);
        }
        let number = value.trim_start_matches('x');
        let end = number.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(number.len());
        let unit = match number[end..].trim() {
            u if u.starts_with("min") => 60.0,
            u if u.starts_with("hour") => 3600.0,
            _ => 1.0,
        };
        number[..end].parse::<f32>().ok().map(|n| n * unit)
    }
    let choices = CHOICES[i].choices;
    let rises = |of: &dyn Fn(&str) -> Option<f32>| {
        let all: Vec<_> = choices.iter().map(|c| of(c)).collect();
        all.iter().all(Option::is_some) && all.windows(2).all(|w| w[0] < w[1])
    };
    let level = |v: &str| LEVELS.iter().position(|l| *l == v).map(|at| at as f32);
    if choices.len() < 3 || !(rises(&amount) || rises(&level)) {
        return None;
    }
    let none = matches!(choices[0], "off" | "0%");
    let at = usize::from(settings::value(i));
    let widest = choices.iter().map(|c| panel::wide(&capital(tr(c)))).fold(0.0, f32::max);
    let (lit, many) = if none { (at, choices.len() - 1) } else { (at + 1, choices.len()) };
    Some(Scale { lit, many, widest })
}

/// The sign of the weather in the world's line: of the one it goes to once that is half there.
fn sky(line: &str) -> Option<Sign> {
    let now = line.split(['\n']).flat_map(|l| l.split("   ")).find_map(|p| p.strip_prefix("Weather: "))?;
    let now = now.split(" (held: ").next().unwrap_or(now);
    let name = match now.split_once(" -> ") {
        Some((from, to)) => {
            let part = to.rsplit_once(' ').and_then(|(_, p)| p.trim_end_matches('%').parse::<u32>().ok()).unwrap_or(100);
            if part < 50 { from } else { to }
        }
        None => now,
    }
    .to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    Some(match () {
        _ if has(&["waiting"]) => return None,
        _ if has(&["snow", "blizzard", "sleet"]) => Sign::Snow,
        _ if has(&["sand", "dust"]) => Sign::Fog,
        _ if has(&["thunder", "storm", "hurricane"]) => Sign::Storm,
        _ if has(&["rain", "shower", "drizzle", "hail"]) => Sign::Rain,
        // Snow lies: whatever the sky is like.
        _ if native::present() && native::lies() => if has(&["cloud", "overcast"]) { Sign::Cloud } else { Sign::Snow },
        _ if has(&["fog", "mist", "haze", "smog"]) => Sign::Fog,
        _ if has(&["cloud", "overcast", "cirro"]) => Sign::Cloud,
        _ => Sign::Sun,
    })
}

/// Whether the device used last has keys for "default" and for the sections: the keyboard always has.
fn more_keys() -> bool {
    device::last() == device::Device::Keyboard || device::more_buttons()
}

/// What the keys do in the selected row, besides going back. That a value is changed is said by the arrows beside it.
fn does(row: Row) -> Vec<(Use, String)> {
    let one = |text: &str| vec![(Use::Ok, capital(tr(text)))];
    match row {
        _ if idle(row).is_some() => Vec::new(),
        Row::Open(_) => one("open"),
        Row::Kind(..) | Row::Type(_) | Row::Rare(_) | Row::PreviewOff | Row::Start(_) => one("choose"),
        Row::Shuffle => one("shuffle"),
        Row::Clock if crate::clock::picked().is_some() => one("set the clock"),
        Row::Clock => Vec::new(),
        Row::Reset => one("reset"),
        _ if more_keys() => vec![(Use::Default, capital(tr("default")))],
        _ => one("change"),
    }
}

impl Menu {
    fn star(&self, row: Row) -> Option<Star> {
        self.mark(row).map(|m| if m == Mark::New { Star::New } else { Star::Changed })
    }

    /// A row as the panel shows it.
    fn line(&self, row: Row) -> Line {
        let (label, value, help, _) = self.label(row);
        let asleep = idle(row).is_some();
        let kind = match row {
            Row::Open(_) => Kind::Opens,
            Row::Choice(_) | Row::Season(_) | Row::Key(_) | Row::Pad(_) | Row::Clock | Row::Mission(_) | Row::SnowKind(_) | Row::SnowMission(_)
            | Row::Comes(_) | Row::ComesIn(..) | Row::RareComes(_) => Kind::Choice,
            _ => Kind::Plain,
        };
        let start = matches!(row, Row::Start(_));
        Line {
            label,
            note: if EXPERIMENTAL.contains(&row) { format!("({})", tr("experimental")) } else { String::new() },
            star: self.star(row),
            under: if start { help } else { String::new() },
            value: if value == "-" { "\u{2013}".to_owned() } else { capital(&value) },
            kind,
            off: !asleep && self.is_off(row),
            asleep,
            scale: if let Row::Choice(i) = row { scale(i) } else { None },
        }
    }

    /// All that the panel shows now.
    fn view(&mut self) -> View {
        let start = self.page == Page::Start;
        let choosing = self.page == Page::Main;
        let own = self.rows();
        self.sel = self.sel.min(own.len() - 1);
        self.land(Instant::now());
        self.sky = sky(&settings::world_line()).unwrap_or(self.sky);
        // Below the sections stands the page of the selected one.
        let page = if choosing { SECTIONS[self.sel].0 } else { self.page };
        let rows = if choosing { Self::rows_of(page) } else { own.clone() };
        let said = match self.problem {
            _ if start => Some((tr(START_ASKS[1]).to_owned(), Tone::Dim)),
            Some(p) => Some((why_not(p, crate::weather::taken_by().as_deref()), Tone::Warn)),
            None => why_no_snow().filter(|_| page == Page::Snow).map(|why| (why, Tone::Warn)),
        };
        let fits = if start { rows.len() } else { panel::fits(stand(page), said.as_ref().map(|s| s.0.as_str()), rows.len()) };
        let sel = if choosing { 0 } else { self.sel };
        self.top = self.top.clamp(sel.saturating_sub(fits - 1), sel).min(rows.len() - fits);
        let row = own[self.sel];
        // A changed default, while it is looked at: a line more under the help.
        let more = match row {
            Row::Choice(i) if self.said.is_empty() && (self.noted[i] || settings::mark(i).is_some()) && settings::marked(i) == Some(Mark::Changed) => {
                let d = CHOICES[i].default;
                let value = if i == s::LANGUAGE { lang::name(d) } else { capital(tr(CHOICES[i].choices[usize::from(d)])) };
                Some((lang::fill(NEW_DEFAULT, &[&value]), Tone::Lit))
            }
            _ => None,
        };
        let mut hints = does(row);
        hints.push((Use::Back, capital(tr(if choosing { "close" } else { "back" }))));
        if !start && more_keys() {
            hints.push((Use::Sections, capital(tr("section"))));
        }
        View {
            sections: if start { Vec::new() } else { SECTIONS.iter().map(|s| Section { name: tr(s.1).to_owned(), star: self.star(Row::Open(s.0)) }).collect() },
            section: if start { 0 } else { self.section() },
            choosing,
            status: if start { Default::default() } else { now() },
            sign: (!start).then_some(self.sky),
            neon: settings::value(s::PICTURE) != 0,
            title: if start { tr(START_ASKS[0]).to_owned() } else { tr(about(page).0).to_owned() },
            said,
            rows: rows.iter().skip(self.top).take(fits).map(|&r| self.line(r)).collect(),
            whole: rows.len() <= fits,
            sel: (!choosing).then(|| self.sel - self.top),
            place: (rows.len() > fits && !choosing).then_some((self.sel + 1, rows.len())),
            help: if self.said.is_empty() { (if start { String::new() } else { self.label(row).2 }, None) } else { (tr(self.said).to_owned(), Some(Tone::Warn)) },
            more,
            hints,
            slow: (!start).then(|| Slow {
                name: tr(CHOICES[s::MENU_SLOW].label).to_owned(),
                on: settings::value(s::MENU_SLOW) != 0,
                key: Some(inputs::key(For::Slow).0).filter(|key| key != "off").unwrap_or_default(),
                button: if more_keys() { inputs::pad(For::Slow).1.1 } else { 0 },
            }),
            next: rows.iter().filter_map(|r| if let Row::Open(page) = r { Some(tr(about(*page).0).to_owned()) } else { None }).collect(),
        }
    }

    /// While the menu is closed: has the pictures made that it opens with, now and then, and in between those of its sections,
    /// one after the other.
    fn prepare(&mut self, api: &Api) {
        const EVERY: u32 = 64;
        self.frames = self.frames.wrapping_add(1);
        if self.frames % EVERY != 0 {
            return;
        }
        let turn = (self.frames / EVERY) as usize;
        let other = |page, sel| Menu { page, sel, sky: self.sky, ..CLOSED };
        let view = match turn % 2 {
            0 => {
                let (sel, inside) = (turn / 4 % SECTIONS.len(), turn % 4 == 0);
                Some(if inside { other(SECTIONS[sel].0, 0) } else { other(Page::Main, sel) })
            }
            _ => settings::first_start().then(|| other(Page::Start, 0)),
        };
        let (page, view) = view.map_or_else(|| (self.page, self.view()), |mut m| (m.page, m.view()));
        panel::prepare(api, stand(page), &view);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::art::tests::AT_ONCE;
    use crate::device::Device;
    use crate::panel::tests::{WINDOW, faults};
    use crate::vh::fake;

    fn press(keys: &[u32]) {
        for &k in keys {
            key(k, false, false);
            key(k, true, true);
        }
    }

    /// The settings and all else that the menu shows, held for one test and left as at first after it.
    struct Held(#[allow(dead_code)] std::sync::MutexGuard<'static, ()>);

    impl Drop for Held {
        fn drop(&mut self) {
            settings::tests::ALL.set(None);
            settings::tests::start_with(None);
            settings::reset();
            settings::set_kinds(Vec::new());
            settings::set_seasons_own(Default::default());
            settings::set_type_names(Vec::new());
            settings::set_missions(Vec::new());
            settings::set_snow_kinds(Vec::new());
            settings::set_world_line(String::new());
            settings::set_next_season(None);
            native::TOLD.set((false, false, 0));
            MENU.clear_poison();
            *MENU.lock().unwrap() = CLOSED;
        }
    }

    /// An ini of 0.8.3 read at the start, native snow on, nothing of the menu used yet.
    fn updated() -> (Held, Menu) {
        let one = settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        settings::reset();
        settings::not_first();
        device::key();
        native::PRETEND.set(true);
        crate::colours::PRETEND.set(true);
        settings::tests::start_with(Some("falling_snow = winter only\r\n"));
        (Held(one), CLOSED)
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
    /// Switches on all that rows below it wait for.
    fn all_there() {
        settings::choose(s::FLOW_OVERRIDE, 1);
        for i in [s::SNOW, s::SNOW_DRY, s::SNOW_MISSIONS, s::RARE] {
            settings::choose(i, 1);
        }
    }
    /// An open menu of its own at the first section.
    fn at_top() -> Menu {
        Menu { open: true, ..CLOSED }
    }
    /// `from` and every page that can be come to from it.
    fn pages(from: Page) -> Vec<Page> {
        let under = Menu::rows_of(from).into_iter().filter_map(|r| if let Row::Open(page) = r { Some(page) } else { None });
        std::iter::once(from).chain(under.flat_map(pages)).collect()
    }
    fn page_of(row: Row) -> Page {
        pages(Page::Main).into_iter().find(|&p| Menu::rows_of(p).contains(&row)).unwrap()
    }
    fn at(page: Page, row: Row) -> usize {
        Menu::rows_of(page).iter().position(|r| *r == row).unwrap()
    }
    fn select(m: &mut Menu, i: usize, now: Instant) {
        let page = page_of(Row::Choice(i));
        if m.page != page {
            m.go(page);
        }
        m.sel = at(page, Row::Choice(i));
        m.land(now);
    }

    /// The first page comes as the menu is opened for the first time and never again, whatever is done there; its choices
    /// set what they say.
    #[test]
    fn the_first_page_comes_once() {
        let (_held, _) = updated();
        let asked = |keys: &[Do]| {
            settings::reset();
            settings::tests::first();
            let mut m = CLOSED;
            m.act(Do::Toggle);
            assert!(m.page == Page::Start && !settings::first_start() && m.dirty);
            let v = m.view();
            assert_eq!((v.title.as_str(), v.said.as_ref().map(|s| s.0.as_str())), (START_ASKS[0], Some(START_ASKS[1])));
            assert_eq!(v.rows.iter().map(|r| (r.label.as_str(), r.under.as_str())).collect::<Vec<_>>(), STARTS);
            assert!(v.sections.is_empty() && v.sel == Some(0) && v.hints.iter().map(|h| h.0).eq([Use::Ok, Use::Back]));
            keys.iter().for_each(|&k| m.act(k));
            assert!(m.page == Page::Main);
            let is = (settings::value(s::MODE), settings::value(s::SNOW), m.open);
            if m.open {
                m.act(Do::Toggle);
            }
            m.act(Do::Toggle);
            assert!(m.page == Page::Main, "not again");
            is
        };
        assert_eq!(asked(&[Do::Ok]), (0, 0, true));
        assert_eq!(asked(&[Do::Down, Do::Ok]), (1, 0, true));
        assert_eq!(asked(&[Do::Down, Do::Left, Do::Down, Do::Right, Do::Ok]), (1, 2, true));
        assert_eq!(asked(&[Do::Up, Do::Ok]), (1, 0, true));
        assert_eq!(asked(&[Do::Section(1), Do::Down, Do::Section(-1), Do::Section(-1), Do::Down, Do::Ok]), (1, 2, true), "no way to a section");
        assert_eq!(asked(&[Do::Down, Do::Down, Do::Back]), (1, 0, true));
        assert_eq!(asked(&[Do::Down, Do::Down, Do::Toggle]), (1, 0, false));
        settings::choose(s::PLACE, 4);
        assert_eq!([Page::Start, Page::Main].map(|p| stand(p).place), [2, 4], "it stands in the middle");
    }

    /// From one section to the next, round their end: among them the selection moves, on a page of one the next one's first
    /// page opens.
    #[test]
    fn the_sections_go_round() {
        let (_held, mut m) = updated();
        world();
        all_there();
        const N: usize = SECTIONS.len();
        m.act(Do::Toggle);
        for (by, sels) in [(1, [1, 2, 3, 4, 0, 1]), (-1, [0, 4, 3, 2, 1, 0])] {
            for sel in sels {
                m.act(Do::Section(by));
                assert_eq!((m.page, m.sel, m.section(), m.view().section), (Page::Main, sel, sel, sel));
            }
        }
        let mut all = vec![Page::Main];
        for (i, (first, _)) in SECTIONS.into_iter().enumerate() {
            for page in pages(first) {
                all.push(page);
                for (by, to) in [(1, (i + 1) % N), (-1, (i + N - 1) % N)] {
                    let mut m = Menu { page, sel: Menu::rows_of(page).len() - 1, ..at_top() };
                    assert_eq!((m.section(), m.view().section), (i, i), "{page:?}");
                    m.act(Do::Section(by));
                    assert_eq!((m.page, m.sel, m.section()), (SECTIONS[to].0, 0, to), "from {page:?}");
                    m.act(Do::Back);
                    assert_eq!((m.page, m.sel), (Page::Main, to));
                }
            }
        }
        assert_eq!(all, pages(Page::Main));
        // The preview's own page is where it was left: on the weather it shows.
        settings::set_preview_type(Some(Menu::rows_of(Page::Winter).iter().find_map(|r| if let Row::Type(ty) = r { Some(*ty as i32) } else { None }).unwrap()));
        m = Menu { page: Page::SeasonsFirst, ..at_top() };
        m.act(Do::Section(1));
        assert_eq!((m.page, m.rows()[m.sel]), (Page::WeatherFirst, Row::Open(Page::Preview)));
        let preview = m.sel;
        // Q and E, not again while they are held.
        let now = || { let m = MENU.lock().unwrap(); (m.page, m.sel) };
        *MENU.lock().unwrap() = at_top();
        press(&[VK_E, VK_E, VK_Q]);
        assert_eq!(now(), (Page::Main, 1));
        press(&[VK_Q, VK_Q]);
        assert_eq!(now(), (Page::Main, 4));
        key(VK_E, false, false);
        (0..5).for_each(|_| key(VK_E, true, false));
        assert_eq!(now(), (Page::Main, 0));
        press(&[VK_RETURN, VK_DOWN, VK_E]);
        assert_eq!(now(), (Page::WeatherFirst, preview));
        // Closed, they are the game's.
        MENU.lock().unwrap().open = false;
        press(&[VK_E]);
        assert_eq!(now(), (Page::WeatherFirst, preview));
    }

    /// Among the sections, which stand side by side, Left and Right go to the one before and the next one, round their end;
    /// Down and OK go into the rows, Up does nothing and Back closes. Mirrored, Left and Right follow what is seen, there and
    /// in the rows.
    #[test]
    fn the_sections_are_side_by_side() {
        let (_held, _) = updated();
        let after = |sel: usize, keys: &[Do]| {
            let mut m = Menu { sel, ..at_top() };
            keys.iter().for_each(|&k| m.act(k));
            (m.open, m.page, m.sel)
        };
        const MAIN: Page = Page::Main;
        use Do::{Back, Default, Down, Left, Ok, Right, Up};
        assert_eq!([0, 3, 4].map(|sel| after(sel, &[Right])), [(true, MAIN, 1), (true, MAIN, 4), (true, MAIN, 0)]);
        assert_eq!([0, 1, 4].map(|sel| after(sel, &[Left])), [(true, MAIN, 4), (true, MAIN, 0), (true, MAIN, 3)]);
        for (sel, (page, _)) in SECTIONS.into_iter().enumerate() {
            assert_eq!([Down, Ok].map(|key| after(sel, &[key])), [(true, page, 0); 2]);
            assert_eq!([Up, Default].map(|key| after(sel, &[key])), [(true, MAIN, sel); 2]);
            assert_eq!((after(sel, &[Down, Down, Back]), after(sel, &[Back])), ((true, MAIN, sel), (false, MAIN, sel)));
        }
        // With the keys, with the pad, and held: not round the end, and on down the rows.
        let now = || { let m = MENU.lock().unwrap(); (m.open, m.page, m.sel) };
        *MENU.lock().unwrap() = at_top();
        press(&[VK_RIGHT, VK_RIGHT, VK_LEFT, VK_UP]);
        assert_eq!(now(), (true, MAIN, 1));
        press(&[VK_DOWN, VK_DOWN]);
        assert_eq!(now(), (true, Page::WeatherFirst, 1));
        let held = |bit: u32| {
            let (mut m, t0) = (Menu { sel: 2, ..at_top() }, Instant::now());
            (0..2000).step_by(10).for_each(|ms| m.pad(if ms == 0 { bit } else { 0 }, bit, t0 + Duration::from_millis(ms)));
            (m.open, m.page, m.sel)
        };
        assert_eq!([pad::RIGHT, pad::LEFT, pad::UP].map(held), [(true, MAIN, 4), (true, MAIN, 0), (true, MAIN, 2)]);
        assert_eq!(held(pad::DOWN), (true, Page::TimeFirst, Menu::rows_of(Page::TimeFirst).len() - 1));
        settings::choose(s::LANGUAGE, lang::CODES.iter().position(|c| *c == "ar").unwrap() as u8);
        assert_eq!([Left, Right, Down].map(|key| after(1, &[key])), [(true, MAIN, 2), (true, MAIN, 0), (true, Page::WeatherFirst, 0)]);
        assert_eq!([pad::RIGHT, pad::LEFT].map(held), [(true, MAIN, 0), (true, MAIN, 4)]);
        let mut m = Menu { page: Page::Snow, sel: at(Page::Snow, Row::Choice(s::SNOW)), ..at_top() };
        m.act(Left);
        assert_eq!(settings::value(s::SNOW), 1, "the next one stands at the left");
        m.sel = at(Page::Snow, Row::Open(Page::SnowFall));
        m.act(Right);
        assert_eq!(m.page, Page::Snow);
        m.act(Left);
        assert_eq!(m.page, Page::SnowFall, "so does the arrow of a row that opens a page");
    }

    /// L1 and R1 count as they are let go, soon after and with nothing else pressed meanwhile: held with Right, R1 opens and
    /// closes the menu.
    #[test]
    fn a_tap_on_l1_or_r1_goes_to_another_section() {
        use pad::{DOWN, L1, R1, RIGHT, TOGGLE};
        let (_held, _) = updated();
        let t0 = Instant::now();
        // For each frame: what is pressed in it, what is held, and when it is.
        let after = |mut m: Menu, frames: &[(u32, u32, u64)]| {
            frames.iter().for_each(|&(pressed, held, ms)| m.pad(pressed, held, t0 + Duration::from_millis(ms)));
            assert!(m.tap.is_none());
            (m.open, m.page, m.sel)
        };
        let on = |page, sel| Menu { page, sel, ..at_top() };
        const MAIN: Page = Page::Main;
        assert_eq!(after(on(MAIN, 1), &[(R1, R1, 0), (0, R1, 100), (0, 0, 200)]), (true, MAIN, 2));
        assert_eq!(after(on(MAIN, 1), &[(L1, L1, 0), (0, 0, 490)]), (true, MAIN, 0));
        assert_eq!(after(on(Page::SnowTracks, 1), &[(R1, R1, 0), (0, 0, 16)]), (true, Page::Menu, 0));
        assert_eq!(after(on(Page::SnowTracks, 1), &[(L1, L1, 0), (0, 0, 16)]), (true, Page::TimeFirst, 0));
        assert_eq!(after(on(MAIN, 1), &[(R1, R1, 0), (0, R1, 400), (0, 0, 510)]), (true, MAIN, 1), "held for long");
        // What closes the menu, and opens it.
        let combination = [(R1, R1, 0), (TOGGLE, R1 | RIGHT, 50), (0, R1 | RIGHT, 100), (0, R1, 150), (0, 0, 200)];
        assert_eq!(after(on(MAIN, 1), &combination), (false, MAIN, 1));
        assert_eq!(after(Menu { sel: 1, ..CLOSED }, &combination), (true, MAIN, 1));
        let twice = [(R1, R1, 0), (TOGGLE, R1 | RIGHT, 50), (0, R1, 100), (TOGGLE, R1 | RIGHT, 150), (0, 0, 200)];
        assert_eq!(after(on(MAIN, 1), &twice), (true, MAIN, 1), "closed and opened again");
        // Another button pressed meanwhile does what it does.
        assert_eq!(after(on(Page::Menu, 1), &[(R1, R1, 0), (DOWN, R1 | DOWN, 50), (0, R1, 100), (0, 0, 150)]), (true, Page::Menu, 2));
        assert_eq!(after(on(MAIN, 1), &[(RIGHT, RIGHT, 0), (R1, R1 | RIGHT, 50), (0, RIGHT, 100), (0, 0, 150)]), (true, MAIN, 3), "one held before counts for itself");
        assert_eq!(after(on(MAIN, 1), &[(R1, R1, 0), (L1, L1 | R1, 50), (0, R1, 100), (0, 0, 150)]), (true, MAIN, 0), "the last of the two");
        assert_eq!(after(on(MAIN, 1), &[(L1 | R1, L1 | R1, 0), (0, 0, 50)]), (true, MAIN, 1));
        // Not from the first page.
        assert_eq!(after(on(Page::Start, 1), &[(R1, R1, 0), (0, 0, 100)]), (true, Page::Start, 1));
    }

    /// A section or a page has a star until it is opened, and while a page that opens from it has one.
    #[test]
    fn a_page_is_marked_until_it_is_opened() {
        let (_held, mut m) = updated();
        settings::choose(s::SNOW, 1);
        let on = |m: &Menu, page| Menu::rows_of(page).into_iter().filter(|&r| m.mark(r).is_some()).collect::<Vec<_>>();
        let marks = |m: &mut Menu| {
            let stars: Vec<_> = m.view().sections.into_iter().map(|s| s.star).collect();
            let all = on(m, Page::Main);
            assert!(Menu::rows_of(Page::Main).iter().zip(&stars).all(|(r, star)| *star == all.contains(r).then_some(Star::New)), "{all:?} {stars:?}");
            all
        };
        let flow = Row::Choice(s::FLOW);
        let [seasons, snow, weather, time, menu] = [Page::SeasonsFirst, Page::Snow, Page::WeatherFirst, Page::TimeFirst, Page::Menu].map(Row::Open);
        let [chances, rain, rare, extras] = [Page::Chances, Page::Rain, Page::RareFlow, Page::Extras].map(Row::Open);
        assert_eq!(marks(&mut m), [seasons, weather, time, snow, menu]);
        assert_eq!(m.mark(Row::Open(Page::Main)), Some(Mark::New), "through the pages that open from one");
        native::PRETEND.set(false);
        assert_eq!((marks(&mut m), on(&m, Page::WeatherFirst)), (vec![seasons, weather, time, menu], vec![flow, rare, chances]), "nothing new of the snow and among the extras, and no rain");
        native::PRETEND.set(true);
        m.act(Do::Toggle);
        m.sel = at(Page::Main, weather);
        m.act(Do::Ok);
        assert_eq!((m.page, on(&m, Page::WeatherFirst)), (Page::WeatherFirst, vec![flow, rare, chances, rain, extras]));
        for (page, new) in [(Page::Chances, 1), (Page::Rain, 7), (Page::RareFlow, 1), (Page::Extras, 1)] {
            assert!(marks(&mut m).contains(&weather));
            m.sel = at(Page::WeatherFirst, Row::Open(page));
            m.act(Do::Ok);
            assert_eq!((m.page, on(&m, page).len()), (page, new));
            m.act(Do::Back);
        }
        assert_eq!((m.page, on(&m, Page::WeatherFirst)), (Page::WeatherFirst, vec![flow]));
        m.act(Do::Back);
        assert_eq!((m.page, marks(&mut m)), (Page::Main, vec![seasons, time, snow, menu]));
        m.sel = at(Page::Main, time);
        m.act(Do::Ok);
        assert_eq!((m.page, on(&m, Page::TimeFirst)), (Page::TimeFirst, vec![Row::Choice(s::CLOCK_SPEED)]));
        m.act(Do::Back);
        assert_eq!((m.page, marks(&mut m)), (Page::Main, vec![seasons, snow, menu]));
        m.sel = at(Page::Main, snow);
        m.act(Do::Ok);
        let behind = [Page::SnowFall, Page::SnowCars, Page::SnowTracks, Page::SnowMarks, Page::Bubble, Page::SnowExtras];
        let mut left = [s::SNOW_CITY, s::SNOW_STRENGTH, s::DRY_ROOFS].map(Row::Choice).into_iter().chain(behind.map(Row::Open)).collect::<Vec<_>>();
        assert_eq!((m.page, on(&m, Page::Snow)), (Page::Snow, left.clone()));
        // Opened, but not the pages behind it: marked until these are opened too.
        for (page, new) in behind.into_iter().zip([3, 6, 9, 6, 5, 1]) {
            m.act(Do::Back);
            assert_eq!((m.page, marks(&mut m)), (Page::Main, vec![seasons, snow, menu]), "{page:?}");
            m.act(Do::Ok);
            m.sel = at(Page::Snow, Row::Open(page));
            m.act(Do::Ok);
            assert_eq!((m.page, on(&m, page).len()), (page, new));
            m.act(Do::Back);
            left.retain(|r| *r != Row::Open(page));
            assert_eq!((m.page, on(&m, Page::Snow)), (Page::Snow, left.clone()));
        }
        m.act(Do::Back);
        assert_eq!((m.page, marks(&mut m)), (Page::Main, vec![seasons, menu]));
        assert_eq!(marks(&mut at_top()), [seasons, weather, time, snow, menu], "again after the next start, for what is still unseen");
        // Both: the new ones first.
        settings::tests::ALL.set(Some(Mark::Changed));
        assert_eq!(CLOSED.mark(snow), Some(Mark::Changed));
        settings::tests::ALL.set(None);
        settings::tests::start_with(None);
        assert_eq!(marks(&mut at_top()), []);
    }

    #[test]
    fn a_choice_is_marked_until_it_was_looked_at_and_left() {
        let (_held, mut m) = updated();
        settings::choose(s::SNOW, 1);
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
        // mark in the menu, but is not new again if the game is quit now.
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
    }

    /// A line after the help tells the new default of a choice that had another one, for as long as the menu is there. In
    /// the row a star says that it changed.
    #[test]
    fn a_changed_default_is_told() {
        let (_held, mut m) = updated();
        settings::tests::start_with(Some("version = 0.9.1\r\n"));
        settings::choose(s::SNOW, 1);
        m.act(Do::Toggle);
        let mut shows = |i: usize, ms: u64| {
            select(&mut m, i, Instant::now());
            if let Some(on) = &mut m.on {
                on.1 -= Duration::from_millis(ms);
            }
            let v = m.view();
            (v.rows[v.sel.unwrap()].star, v.more)
        };
        let told = |value: &str| Some((format!("New default: {value}"), Tone::Lit));
        assert_eq!(shows(s::SNOW_CARS, 0), (None, None));
        assert_eq!(shows(s::SNOW_QUICK, 0), (Some(Star::New), None));
        assert_eq!(shows(s::TRACKS, 2000), (Some(Star::Changed), told("Normal")));
        // Seen by now.
        assert_eq!(shows(s::POWDER, 0), (Some(Star::Changed), told("5%")));
        assert_eq!(shows(s::TRACKS, 0), (None, told("Normal")));
        assert_eq!(shows(s::POWDER, 0), (Some(Star::Changed), told("5%")));
        m.act(Do::Default);
        assert_eq!((m.view().help, m.view().more), (("Back to the default.".to_owned(), Some(Tone::Warn)), None), "not together with an answer");
    }

    #[test]
    fn every_option_is_on_one_page_and_only_long_lists_scroll() {
        let (_held, _) = updated();
        world();
        all_there();
        let all = pages(Page::Main);
        assert!(all.len() == PAGES && all.iter().enumerate().all(|(i, page)| !all[..i].contains(page)), "{all:?}");
        let times = |row: Row| pages(Page::Main).into_iter().flat_map(Menu::rows_of).filter(|r| *r == row).count();
        // The rain has a % of its own, or the dry season rain counts: one of the two is there.
        for rain in [0, 1] {
            settings::choose(s::RAIN, rain);
            for (i, c) in CHOICES.iter().enumerate() {
                let missing = i == if rain == 0 { s::RAIN_WHERE } else { s::DRY_RAIN };
                assert_eq!(times(Row::Choice(i)), usize::from(!missing), "{}", c.key);
            }
        }
        settings::choose(s::RAIN, 0);
        assert_eq!([Row::Key(For::Menu), Row::Pad(For::Menu), Row::Reset, Row::PreviewOff, Row::Shuffle].map(times), [1; 5]);
        // Those with rows chosen here are seen whole, the snow's also below the longest line that says why there is none.
        WINDOW.set(Some((1920.0, 1080.0)));
        for (page, ..) in LISTS {
            let n = Menu::rows_of(page).len();
            let said = (page == Page::Snow).then_some("No snow now: it comes from 24 to 26 December. For more, set Snow to every season or winter only.");
            assert!(n >= 2 && panel::fits(stand(page), said, n) == n, "{page:?}: {n}");
        }
        // Right below each of these is the time that its help speaks of.
        for (it, time) in [(s::WET_BY_WEATHER, s::ROADS_WET), (s::DRY_BY_WEATHER, s::ROADS_DRY)] {
            assert_eq!(at(Page::Rain, Row::Choice(time)), at(Page::Rain, Row::Choice(it)) + 1);
        }
        // Without native snow what is only for it is nowhere, the rest as ever, the rain fix on the weather's first page.
        native::PRETEND.set(false);
        let gone = [Page::SnowTracks, Page::SnowMarks, Page::SnowCars, Page::Bubble, Page::Rain];
        let theirs = [s::SNOW_GROUND, s::SNOW_CITY, s::SNOW_STRENGTH, s::DRY_ROOFS, s::SNOW_TYPE, s::SNOW_AMOUNT, s::SNOW_QUICK, s::SNOW_FAR, s::DRY_SEA, s::BLOOD, s::RAIN_WHERE];
        for (i, c) in CHOICES.iter().enumerate() {
            let missing = theirs.contains(&i) || (i != s::RAIN_FIX && LISTS.iter().any(|l| gone.contains(&l.0) && l.1.contains(&Row::Choice(i))));
            assert_eq!(times(Row::Choice(i)), usize::from(!missing), "{}", c.key);
        }
        assert_eq!(page_of(Row::Choice(s::RAIN_FIX)), Page::WeatherFirst);
        assert_eq!(pages(Page::Snow), [Page::Snow, Page::SnowFall, Page::SnowRain, Page::SnowExtras, Page::SnowDry, Page::SnowMissions]);
    }

    /// Of a list with more rows than there is room for, the ones around the selected one are seen, and where that is among
    /// all of them.
    #[test]
    fn a_long_list_scrolls_with_the_selection() {
        let (_held, _) = updated();
        world();
        let mut m = Menu { page: Page::Autumn, ..at_top() };
        let all: Vec<_> = m.rows().into_iter().map(|r| m.label(r).0).collect();
        let n = all.len();
        WINDOW.set(Some((1920.0, 1080.0)));
        for (problem, size) in [(None, 3), (Some(Problem::Failed), 3), (None, 6)] {
            m.problem = problem;
            settings::choose(s::SIZE, size);
            let said = problem.map(|p| why_not(p, None));
            let fits = panel::fits(stand(Page::Autumn), said.as_deref(), n);
            assert!(n > 2 * fits && fits > 5);
            let mut top = 0;
            for sel in (0..n).chain((0..n).rev()) {
                m.sel = sel;
                let v = m.view();
                top = top.clamp(sel.saturating_sub(fits - 1), sel);
                assert_eq!((v.sel, v.place), (Some(sel - top), Some((sel + 1, n))));
                assert!(v.rows.iter().map(|r| &r.label).eq(&all[top..top + fits]), "{sel}");
            }
        }
        m.problem = None;
        settings::choose(s::SIZE, 3);
        // From the end round to the beginning.
        m.sel = n - 1;
        m.act(Do::Down);
        let v = m.view();
        assert_eq!((v.sel, v.place, v.rows[0].label.as_str()), (Some(0), Some((1, n)), all[0].as_str()));
        // One that is seen whole says nothing of it, neither does what stands below the sections.
        for page in [Page::Menu, Page::Seasons, Page::SnowCars] {
            m.go(page);
            assert_eq!((m.view().place, m.view().rows.len()), (None, m.rows().len()));
        }
        settings::choose(s::SIZE, 6);
        m = Menu { sel: at(Page::Main, Row::Open(Page::Menu)), ..at_top() };
        let v = m.view();
        assert!(v.choosing && !v.whole && v.sel.is_none() && v.place.is_none() && v.rows.len() < Menu::rows_of(Page::Menu).len());
    }

    /// Below the sections stands the page of the selected one, with the help of the row that opens it.
    #[test]
    fn the_selected_sections_page_is_seen() {
        let (_held, _) = updated();
        for (sel, (page, name)) in SECTIONS.into_iter().enumerate() {
            let v = Menu { sel, ..at_top() }.view();
            let own = Menu { page, ..at_top() }.view();
            assert!(v.choosing && !own.choosing);
            assert_eq!((v.section, own.section, v.title.as_str(), own.title.as_str()), (sel, sel, name, name));
            assert_eq!(format!("{:?}", v.rows), format!("{:?}", own.rows));
            assert_eq!(v.help, (about(page).1.to_owned(), None));
            let hints = |v: &View| v.hints.iter().map(|h| h.1.clone()).collect::<Vec<_>>();
            assert_eq!(hints(&v), ["Open", "Close", "Section"]);
            assert_eq!(hints(&own)[hints(&own).len() - 2..], ["Back", "Section"]);
        }
    }

    /// A row as the panel gets it: what it says, how, and what the keys do there.
    #[test]
    fn a_row_says_what_it_is() {
        let (_held, m) = updated();
        settings::tests::start_with(None);
        settings::choose(s::SNOW, 1);
        let is = |row| {
            let l = m.line(row);
            let does = does(row).into_iter().map(|d| d.1).collect::<Vec<_>>().join(", ");
            (l.label, l.note, l.value, l.kind, (l.off, l.asleep), l.scale.map(|s| (s.lit, s.many)), does)
        };
        let s_ = str::to_owned;
        assert_eq!(is(Row::Choice(s::SNOW)), (s_("Snow"), s_("(experimental)"), s_("Winter only"), Kind::Choice, (false, false), None, s_("Default")));
        assert_eq!(is(Row::Choice(s::TRACKS)), (s_("Tire tracks"), s_("(experimental)"), s_("Normal"), Kind::Choice, (false, false), Some((2, 4)), s_("Default")));
        assert_eq!(is(Row::Choice(s::RAIN_LENGTH)), (s_("Rain length"), s_(""), s_("x1"), Kind::Choice, (false, false), Some((1, 4)), s_("Default")));
        assert_eq!(is(Row::Choice(s::FLOW)).2, "Eventful (recommended)");
        settings::choose(s::HELI, 0);
        settings::choose(s::MARKS, 0);
        assert_eq!(is(Row::Open(Page::SnowMarks)), (s_("Footprints and marks"), s_(""), s_("1 on"), Kind::Opens, (false, false), None, s_("Open")));
        settings::choose(s::SNOW, 0);
        assert_eq!(is(Row::Open(Page::SnowMarks)), (s_("Footprints and marks"), s_(""), s_("\u{2013}"), Kind::Opens, (false, true), None, s_("")));
        assert_eq!((is(Row::Choice(s::SNOW_STRENGTH)).2, is(Row::Choice(s::SNOW_STRENGTH)).4), (s_("\u{2013}"), (false, true)));
        assert_eq!((is(Row::Shuffle).2, is(Row::Shuffle).3, is(Row::Shuffle).6), (s_("Shuffle"), Kind::Plain, s_("Shuffle")));
        assert_eq!((is(Row::Reset).2, is(Row::Reset).3, is(Row::Reset).6), (s_("Reset"), Kind::Plain, s_("Reset")));
        assert_eq!((is(Row::PreviewOff).2, is(Row::PreviewOff).3, is(Row::PreviewOff).6), (s_("Now"), Kind::Plain, s_("Choose")));
        assert_eq!([Row::Key(For::Menu), Row::Pad(For::Menu)].map(|r| (is(r).2, is(r).3)), [(s_("F12"), Kind::Choice), (s_("R1 + Right"), Kind::Choice)]);
    }

    /// A row that opens a page says what that is set to: by its main option where it has one, else how much there is changed.
    /// What says that nothing is on is marked so.
    #[test]
    fn a_row_says_what_its_page_is_set_to() {
        let (_held, m) = updated();
        settings::choose(s::SNOW, 2);
        let says = |page| { let l = m.line(Row::Open(page)); (l.value, l.off) };
        let is = |value: &str, off| (value.to_owned(), off);
        assert_eq!([Page::SnowFall, Page::SnowCars, Page::SnowTracks, Page::SnowMarks, Page::Bubble, Page::SnowExtras].map(says), [
            is("Auto", false), is("Slippery: light", false), is("Normal", false), is("On", false), is("50 m", false), is("None on", true),
        ]);
        for (page, changes) in [
            (Page::SnowFall, &[((s::SNOW_TYPE, 3), "Blizzard", false)][..]),
            (Page::SnowCars, &[((s::SNOW_GRIP, 3), "Slippery: icy", false), ((s::SNOW_CARS, 0), "Slippery: icy", false), ((s::SNOW_GRIP, 0), "Slippery: off", false)]),
            (Page::SnowMarks, &[((s::HELI, 0), "2 on", false), ((s::FOOTPRINTS, 0), "1 on", false), ((s::MARKS, 0), "Off", true)]),
            (Page::Bubble, &[((s::BUBBLE_RADIUS, 3), "100 m", false), ((s::BUBBLE, 0), "Off", true)]),
            (Page::SnowExtras, &[((s::CHRISTMAS, 1), "1 on", false), ((s::DRY_SEA, 1), "2 on", false), ((s::SNOW_DRY, 4), "3 on", false)]),
            (Page::SnowTracks, &[((s::TRACKS, 4), "Ultra", false), ((s::TRACKS, 0), "Off", true)]),
            (Page::Extras, &[((s::BLOOD, 0), "None on", true), ((s::BLOOD, 2), "1 on", false), ((s::MISSIONS, 1), "1 on", false), ((s::FLOW, 0), "2 on", false)]),
            (Page::Chances, &[((s::STORMS, 3), "1 set", false)]),
        ] {
            for &((i, to), value, off) in changes {
                settings::choose(i, to);
                assert_eq!(says(page), is(value, off), "{}", CHOICES[i].key);
            }
        }
        // Without tracks nothing is said of what needs them.
        assert_eq!([Page::SnowMarks, Page::Bubble].map(says), [is("\u{2013}", false), is("\u{2013}", false)]);
        // Without native snow there is no kind of it to choose.
        native::PRETEND.set(false);
        assert_eq!(says(Page::SnowFall), is("", false));
    }

    /// "Off", "0%" and what is not ticked say that nothing is on, whatever the language.
    #[test]
    fn a_value_that_is_off_is_marked_so() {
        let (_held, m) = updated();
        world();
        settings::choose(s::SNOW, 2);
        settings::choose(s::FLOW, 0);
        for (language, off) in [(0, "Off"), (lang::CODES.iter().position(|c| *c == "de").unwrap() as u8, "Aus")] {
            settings::choose(s::LANGUAGE, language);
            for (i, c) in CHOICES.iter().enumerate().filter(|(i, _)| ![s::LANGUAGE, s::FLOW, s::SNOW, s::SNOW_GROUND].contains(i)) {
                let was = settings::value(i);
                for v in 0..c.choices.len() {
                    settings::choose(i, v as u8);
                    let l = m.line(Row::Choice(i));
                    assert!(l.asleep || l.off == (l.value == off || l.value == "0%"), "{}: {}", c.key, l.value);
                }
                settings::choose(i, was);
            }
            assert!([Row::Season(3), Row::Comes(1), Row::ComesIn(3, 1), Row::Mission(1), Row::SnowMission(1), Row::Reset].iter().all(|&r| !m.line(r).off));
            settings::step_season(3, 1);
            settings::toggle(settings::Ticks::Missions, 1);
            assert!([Row::Season(3), Row::Mission(1)].iter().all(|&r| { let l = m.line(r); l.off && l.value == off }));
            settings::season_to_default(3);
            settings::toggle(settings::Ticks::Missions, 1);
        }
    }

    /// The line at the bottom has "default" and the sections where the device in use has keys for them.
    #[test]
    fn only_keys_that_can_be_used_are_told() {
        let (_held, _) = updated();
        let uses = || Menu { page: Page::Rain, ..at_top() }.view().hints.into_iter().map(|h| h.0).collect::<Vec<_>>();
        const ALL: [Use; 3] = [Use::Default, Use::Back, Use::Sections];
        assert_eq!((device::last(), uses()), (Device::Keyboard, ALL.to_vec()));
        device::pad(&fake::api(), true);
        assert_eq!((device::last(), uses()), (Device::PlayStation, ALL.to_vec()));
        device::pad_shared();
        assert_eq!((device::last(), uses()), (Device::PlayStation, vec![Use::Ok, Use::Back]));
        press(&[VK_DOWN]);
        assert_eq!(device::last(), Device::PlayStation, "closed, the arrows are the game's");
        MENU.lock().unwrap().open = true;
        press(&[VK_DOWN]);
        assert_eq!((device::last(), uses()), (Device::Keyboard, ALL.to_vec()));
    }

    /// Values and what the keys do begin with a capital letter, numbers and "x1.5" stay as they are.
    #[test]
    fn values_begin_with_a_capital_letter() {
        let (_held, _) = updated();
        assert_eq!(["winter only", "x1.5", "5%", "", "o", "Fog"].map(capital), ["Winter only", "x1.5", "5%", "", "O", "Fog"]);
        for (code, small, large) in [("tr", "ilk", "İlk"), ("tr", "ılık", "Ilık"), ("pl", "śnieg", "Śnieg"), ("ru", "ливень", "Ливень"), ("de", "über", "Über"), ("ja", "雪", "雪")] {
            settings::choose(s::LANGUAGE, lang::CODES.iter().position(|c| *c == code).unwrap() as u8);
            assert_eq!(capital(small), large, "{code}");
        }
    }

    /// Bars only where the values rise, one more with each of them: from none for "off" and "0%", from one for others.
    #[test]
    fn the_bars_of_a_scale_rise_with_its_values() {
        let (_held, _) = updated();
        let mut without = Vec::new();
        for (i, c) in CHOICES.iter().enumerate() {
            let n = c.choices.len();
            let all: Vec<_> = (0..n).map(|v| { settings::choose(i, v as u8); scale(i).map(|s| (s.lit, s.many)) }).collect();
            if n > 2 && all.iter().any(Option::is_some) {
                let least = usize::from(!["off", "0%"].contains(&c.choices[0]));
                assert!(all.iter().enumerate().all(|(v, is)| *is == Some((v + least, n - 1 + least))), "{}: {all:?}", c.key);
            } else {
                assert!(all.iter().all(Option::is_none), "{}: {all:?}", c.key);
                without.extend((n > 2).then_some(i));
            }
        }
        // Names, and lists that begin or end with something else than a number.
        assert_eq!(without, [
            s::MODE, s::CHANCE, s::HURRICANES, s::FOG, s::CLOUDS, s::PLACE, s::RAIN, s::STORMS, s::LANGUAGE, s::AFTER, s::CLOCK, s::SNOW,
            s::YOUR_TRACKS_STAY, s::YOUR_TRACKS_SNOWING, s::SNOW_TYPE, s::BLOOD, s::BUBBLE_STAY, s::BUBBLE_STAY_SNOWING, s::FLOW, s::MENU_SLOW, s::RUTS, s::CLOCK_SPEED,
            s::SNOW_GRIP, s::SUMMER_TIRES, s::RARE,
        ]);
    }

    /// Every weather the game can have, by its name, has the sign that goes with it.
    #[test]
    fn each_weather_has_its_sign() {
        const SIGNS: [(Sign, &[&str]); 6] = [
            (Sign::Sun, &["Extra sunny", "Sunny", "Clear", "Clearing", "Fair", "High pressure", "Windy", "Wind", "Frost", "Cold", "Leaves", "Heat wave", "Hot", "Halloween", "Neutral"]),
            (Sign::Cloud, &["Scattered clouds", "Clouds", "Cloudy", "Light overcast", "Overcast", "Dark overcast", "Partly cloudy", "High pressure (cloudy)", "Cirrocumulus"]),
            (Sign::Fog, &["Haze", "Smog", "Misty", "Mist", "Fog", "Foggy", "Dust", "Sandstorm"]),
            (Sign::Rain, &["Drizzle", "Shower", "Showers", "Rain", "Heavy rain", "Hail"]),
            (Sign::Storm, &["Thunder", "Storm", "Thunderstorm", "Thunder & lightning", "Tropical storm", "Hurricane"]),
            (Sign::Snow, &["Light snow", "Snow", "Heavy snow", "Blizzard", "Christmas snow"]),
        ];
        let (_held, _) = updated();
        let of = |weather: &str| sky(&format!("Weather: {weather}   Season: Spring 1   Time: 10:30"));
        let named = |name: &str| SIGNS.iter().find(|s| s.1.contains(&name)).map(|s| s.0);
        for name in crate::sky::tests::names() {
            assert_eq!((of(name), name), (named(name), name));
        }
        // What falls as snow has the weather's own name behind it.
        for snow in &CHOICES[s::SNOW_TYPE].choices[1..] {
            assert_eq!(["Rain", "Fog", "Thunder & lightning"].map(|own| of(&format!("{snow} ({own})"))), [Some(Sign::Snow); 3], "{snow}");
        }
        // Of two the one that is more than half there; the one held says nothing more.
        assert_eq!([1, 49, 50, 99].map(|part| of(&format!("Sunny -> Rain {part}%"))), [Sign::Sun, Sign::Sun, Sign::Rain, Sign::Rain].map(Some));
        assert_eq!((of("heavy snow (Rain) -> Thunder 7% (held: Fog)"), of("Fog (held: Rain)")), (Some(Sign::Snow), Some(Sign::Fog)));
        // Snow lies: with it any dry sky is a snowy one.
        native::TOLD.set((true, false, 0));
        assert_eq!(["Sunny", "Fog", "Cloudy", "Rain"].map(of), [Sign::Snow, Sign::Snow, Sign::Cloud, Sign::Rain].map(Some));
        // Not known: what was shown last stays.
        assert_eq!([sky(""), sky("Weather: waiting for the world (load a save)")], [None; 2]);
        let mut m = at_top();
        settings::set_world_line("Weather: Drizzle   Season: Spring 1".into());
        assert_eq!((m.view().sign, m.view().neon), (Some(Sign::Rain), true));
        // A rare weather goes by its own name, not by that of the game's which it is made of.
        assert_eq!(now()[0][0], "Drizzle");
        wonders::toggle(1);
        assert_eq!(now()[0][0], wonders::ALL[1].name);
        wonders::toggle(1);
        assert_eq!(now()[0][0], "Drizzle");
        settings::set_world_line(String::new());
        settings::choose(s::PICTURE, 0);
        assert_eq!((m.view().sign, m.view().neon), (Some(Sign::Rain), false));
    }

    /// What only serves another option is there once that is on, below it.
    #[test]
    fn what_serves_another_option_comes_with_it() {
        let (_held, _) = updated();
        world();
        settings::choose(s::SNOW, 2);
        let rows = |page| Menu::rows_of(page);
        for (page, switch, off, on) in [
            (Page::SnowTracks, s::TRACKS, 1, 9),
            (Page::Bubble, s::BUBBLE, 1, 5),
            (Page::SnowCars, s::SNOW_CARS, 5, 6),
            (Page::SnowCars, s::SNOW_GRIP, 4, 6),
            (Page::SnowMarks, s::HELI, 5, 6),
            (Page::SnowMarks, s::FOOTPRINTS, 5, 6),
            (Page::SnowExtras, s::SNOW_DRY, 4, 5),
            (Page::SnowExtras, s::SNOW_MISSIONS, 4, 5),
            (Page::SnowFall, s::SNOW_RAIN, 5, 6),
        ] {
            let was = settings::value(switch);
            settings::choose(switch, 0);
            let without = rows(page);
            settings::choose(switch, 1);
            let with = rows(page);
            assert_eq!((without.len(), with.len()), (off, on), "{page:?}");
            // In the same order, and the selection stays on the switch.
            let of = Row::Choice(switch);
            let place = |all: &[Row]| all.iter().position(|r| *r == of).unwrap();
            assert_eq!(place(&without), place(&with));
            assert!(with.iter().filter(|r| without.contains(r)).eq(&without) && with.iter().position(|r| !without.contains(r)).unwrap() > place(&with));
            settings::choose(switch, was);
        }
    }

    /// With the snow off, all that is chosen of it says so, stays as it is and opens nothing; White Christmas can be
    /// switched on, and all is there then. Without snow on the ground, or without tracks, so is what needs these.
    #[test]
    fn what_needs_the_snow_sleeps_without_it() {
        let (_held, _) = updated();
        world();
        let set = |snow, christmas, ground, tracks| [(s::SNOW, snow), (s::CHRISTMAS, christmas), (s::SNOW_GROUND, ground), (s::TRACKS, tracks)].iter().for_each(|&(i, v)| settings::choose(i, v));
        let asleep = |m: &Menu| m.rows().into_iter().filter(|&r| m.label(r).1 == "-").collect::<Vec<_>>();
        let of = Menu::rows_of;
        set(0, 0, 1, 2);
        let mut m = Menu { page: Page::Snow, ..at_top() };
        let behind: Vec<Row> = of(Page::Snow).into_iter().filter(|r| ![Row::Choice(s::SNOW), Row::Open(Page::SnowExtras)].contains(r)).collect();
        assert_eq!((asleep(&m), behind.len()), (behind.clone(), 9));
        let before = settings::tests::ini();
        for row in behind {
            m.sel = at(Page::Snow, row);
            for what in [Do::Ok, Do::Right, Do::Left] {
                m.act(what);
                assert_eq!((m.page, m.said, m.label(row).2.as_str()), (Page::Snow, NO_SNOW, NO_SNOW));
            }
        }
        assert_eq!(settings::tests::ini(), before);
        m.go(Page::SnowExtras);
        assert_eq!(asleep(&m), [s::SNOW_DRY, s::SNOW_MISSIONS, s::DRY_SEA].map(Row::Choice));
        m.act(Do::Ok);
        assert_eq!((settings::value(s::CHRISTMAS), asleep(&m)), (1, vec![Row::Choice(s::SNOW_DRY)]), "that is for the snow's season only");
        m.go(Page::Snow);
        assert_eq!(asleep(&m), []);
        set(2, 0, 1, 2);
        assert_eq!(asleep(&m), []);
        set(2, 0, 0, 2);
        let ground = [s::SNOW_CITY, s::SNOW_STRENGTH, s::DRY_ROOFS].map(Row::Choice).into_iter().chain([Page::SnowCars, Page::SnowTracks, Page::SnowMarks, Page::Bubble].map(Row::Open)).collect::<Vec<_>>();
        assert_eq!(asleep(&m), ground);
        assert!(ground.iter().all(|&r| m.label(r).2 == NO_GROUND));
        set(2, 0, 1, 0);
        assert_eq!(asleep(&m), [ground[2], ground[5], ground[6]]);
        assert!(asleep(&m).iter().all(|&r| m.label(r).2 == NO_TRACKS));
        m.go(Page::SnowCars);
        assert_eq!(asleep(&m), [Row::Choice(s::SUMMER_TIRES), Row::Choice(s::POWDER)], "tyres slip and throw up snow without them, too, and what falls gathers on cars");
        m.go(Page::SnowExtras);
        assert_eq!(asleep(&m), [Row::Choice(s::DRY_SEA)]);
    }

    /// Goes over all combinations of these choices (which one, and the values it is to have); `look` gets the values chosen.
    fn combinations(of: &[(usize, &[u8])], look: &mut dyn FnMut(&dyn Fn(usize) -> u8)) {
        for n in 0..of.iter().map(|c| c.1.len()).product::<usize>() {
            of.iter().fold(n, |n, (i, values)| {
                settings::choose(*i, values[n % values.len()]);
                n / values.len()
            });
            look(&settings::value);
        }
    }

    /// Over all that can be chosen of when snow lies and falls and of what is on of it, a row is locked exactly while it lacks
    /// something of what is told here, and says the first it lacks. A new option has to be put in here. Whether any snow falls
    /// is asked of what the weather goes by.
    #[test]
    fn a_row_of_the_snow_is_locked_exactly_while_it_lacks_something() {
        #[derive(Clone, Copy)]
        enum Needs { Season, Snow, Ground, Tracks, TracksOrFall, Fall, Cars }
        use Needs::{Cars, Fall, Ground, Season, Snow, Tracks, TracksOrFall};
        const NEEDS: [(&[usize], &[Page], &[Needs]); 10] = [
            (&[s::SNOW, s::CHRISTMAS], &[Page::SnowExtras], &[]),
            (&[s::SNOW_DRY, s::SNOW_RAIN], &[], &[Season]),
            (&[s::SNOW_GROUND, s::SNOW_MISSIONS], &[Page::SnowFall, Page::SnowDry, Page::SnowRain], &[Snow]),
            (&[s::SNOW_TYPE, s::SNOW_AMOUNT, s::SNOW_QUICK, s::SNOW_FAR], &[Page::SnowMissions], &[Snow, Fall]),
            (&[s::SNOW_CITY, s::SNOW_STRENGTH, s::SNOW_GRIP, s::TIRE_FEEL, s::SNOW_FROM_WHEELS, s::TRACKS, s::TRACKS_STAY, s::TRACKS_CARS, s::YOUR_TRACKS_STAY, s::NEVER_BARE, s::RUTS, s::WET_ASPHALT],
                &[Page::SnowCars, Page::SnowTracks], &[Snow, Ground]),
            (&[s::TRACKS_SNOWING, s::YOUR_TRACKS_SNOWING], &[], &[Snow, Ground, Fall]),
            (&[s::SNOW_CARS], &[], &[Snow, Ground, TracksOrFall]),
            (&[s::POWDER, s::DRY_SEA, s::DRY_ROOFS, s::SUMMER_TIRES, s::FOOTPRINTS, s::MARKS, s::HELI, s::HELI_HIGH, s::BARE_STAYS, s::BUBBLE, s::BUBBLE_RADIUS, s::BUBBLE_STAY], &[Page::SnowMarks, Page::Bubble], &[Snow, Ground, Tracks]),
            (&[s::BUBBLE_RADIUS_SNOWING, s::BUBBLE_STAY_SNOWING], &[], &[Snow, Ground, Tracks, Fall]),
            (&[s::HAND_PRINTS], &[], &[Snow, Ground, Tracks, Cars]),
        ];
        let of = |row: Row| match row {
            Row::SnowKind(_) => &[Snow][..],
            Row::SnowMission(_) => &[Snow, Fall],
            _ => NEEDS.iter().find(|n| n.0.iter().any(|&i| row == Row::Choice(i)) || n.1.iter().any(|&p| row == Row::Open(p))).unwrap_or_else(|| panic!("{row:?} is not in the list")).2,
        };
        let (_held, _) = updated();
        world();
        let m = at_top();
        let mut locked = HashSet::new();
        for winter in [true, false] {
            settings::let_season_come(0, winter);
            combinations(&[(s::SNOW, &[0, 1, 2]), (s::CHRISTMAS, &[0, 1]), (s::SNOW_GROUND, &[0, 1]), (s::TRACKS, &[0, 2]), (s::SNOW_DRY, &[0, 1, 8]), (s::SNOW_RAIN, &[0, 8]), (s::SNOW_MISSIONS, &[0, 1]), (s::SNOW_CARS, &[0, 1])], &mut |v| {
                let (season, christmas) = (v(s::SNOW) == 2 || v(s::SNOW) == 1 && winter, v(s::CHRISTMAS) == 1);
                let all = |christmas: bool| {
                    use crate::snow::{Sky, snows};
                    [Sky::Dry, Sky::Wet].into_iter().flat_map(|sky| (0..100).map(move |roll| snows(sky, &settings::snow(), roll, season, christmas))).collect::<Vec<_>>()
                };
                let falls = all(christmas).contains(&true);
                let lacks = |need: Needs| {
                    let (there, why) = match need {
                        Season => (season, if v(s::SNOW) == 0 { NO_SNOW } else { NO_WINTER }),
                        Snow => (season || christmas, if v(s::SNOW) == 0 { NO_SNOW } else { NO_WINTER }),
                        Ground => (v(s::SNOW_GROUND) == 1, NO_GROUND),
                        Tracks => (v(s::TRACKS) != 0, NO_TRACKS),
                        TracksOrFall => (v(s::TRACKS) != 0 || falls, NO_TRACKS),
                        Fall => (falls, NO_FALL[1]),
                        Cars => (v(s::SNOW_CARS) == 1, NO_CARS),
                    };
                    (!there).then_some(why)
                };
                for row in pages(Page::Snow).into_iter().flat_map(Menu::rows_of) {
                    let why = of(row).iter().find_map(|need| lacks(*need)).or(match row {
                        // It changes nothing where all weathers of all seasons bring snow as well without it.
                        Row::Choice(s::CHRISTMAS) if v(s::SNOW) == 2 && all(false) == all(true) => Some(ALWAYS_SNOWS),
                        Row::Choice(s::SNOW_MISSIONS) if v(s::SNOW_GROUND) == 0 && !falls => Some(NONE_AT_ALL),
                        _ => None,
                    });
                    assert_eq!(idle(row), why, "{row:?} {winter} {:?}", settings::snow());
                    let l = m.line(row);
                    assert!(l.asleep == why.is_some() && (!l.asleep || (l.value.as_str(), l.off) == ("\u{2013}", false) && m.label(row).2 == why.unwrap() && does(row).is_empty()), "{row:?}");
                    locked.extend(why);
                }
            });
        }
        assert_eq!(locked.len(), 8, "{locked:?}");
        // What is wet is what is bare.
        settings::reset();
        settings::choose(s::SNOW, 2);
        combinations(&[(s::RUTS, &[0, 1, 2]), (s::NEVER_BARE, &[0, 1]), (s::MARKS, &[0, 1]), (s::HELI, &[0, 1])], &mut |v| {
            let bares = v(s::RUTS) == 2 || v(s::NEVER_BARE) == 0 || v(s::MARKS) == 1 || v(s::HELI) == 1;
            assert_eq!(idle(Row::Choice(s::WET_ASPHALT)), (!bares).then_some(NOTHING_BARE));
        });
        // Without native snow nothing lies, and the chance of a rain has another name.
        settings::reset();
        native::PRETEND.set(false);
        settings::choose(s::SNOW, 2);
        settings::choose(s::SNOW_MISSIONS, 1);
        for (rain, why) in [(8, None), (0, Some(NO_FALL[0]))] {
            settings::choose(s::SNOW_RAIN, rain);
            assert_eq!([Row::Choice(s::SNOW_MISSIONS), Row::Open(Page::SnowMissions)].map(idle), [why; 2]);
        }
        assert!(WHY.iter().any(|w| NO_FALL[0] == *w) && CHOICES[s::SNOW_RAIN].label == "Snow instead of rain" && NO_FALL[0].contains(CHOICES[s::SNOW_RAIN].label));
        native::PRETEND.set(true);
        assert!(NO_FALL[1].contains(&m.label(Row::Choice(s::SNOW_RAIN)).0) && NO_FALL.iter().all(|w| w.contains(CHOICES[s::SNOW_DRY].label)));
    }

    /// The same of the sections of the weather, the time and the menu itself, with all seasons on: nothing else is ever locked.
    #[test]
    fn a_row_of_the_weather_is_locked_exactly_while_another_one_decides() {
        let (_held, _) = updated();
        settings::set_missions(vec![(1, "Airport Finale 1".into())]);
        let mut locked = HashSet::new();
        combinations(&[
            (s::FLOW, &[0, 1, 2]), (s::FLOW_OVERRIDE, &[0, 1]), (s::RAIN, &[0, 1, 5]), (s::RAIN_WHERE, &[0, 1]), (s::STORMS, &[0, 1, 5]), (s::HURRICANES, &[0, 1, 3]), (s::MISSIONS, &[0, 1]),
            (s::WET_BY_WEATHER, &[0, 1]), (s::DRY_BY_WEATHER, &[0, 1]), (s::MODE, &[0, 1, 2]),
        ], &mut |v| {
            let is_0 = |i: usize| CHOICES[i].choices[usize::from(v(i))] == "0%";
            let rains = !is_0(s::RAIN) || v(s::RAIN_WHERE) == 1 || !is_0(s::STORMS) || v(s::FLOW) == 0 && v(s::HURRICANES) != 0;
            for row in [Page::WeatherFirst, Page::TimeFirst, Page::Menu].into_iter().flat_map(pages).flat_map(Menu::rows_of) {
                let why = match row {
                    Row::Choice(s::MISSIONS) if v(s::FLOW) != 0 => Some(NO_MISSIONS),
                    Row::Choice(s::RAIN_LENGTH) if !rains => Some(NO_RAIN),
                    Row::Choice(s::ROADS_WET) if v(s::WET_BY_WEATHER) == 1 => Some(BY_WEATHER[0]),
                    Row::Choice(s::ROADS_DRY) if v(s::DRY_BY_WEATHER) == 1 => Some(BY_WEATHER[1]),
                    Row::Rare(which) if wonders::ALL[which].snow.is_some() => Some(NO_SNOW),
                    _ => None,
                };
                assert_eq!(idle(row), why, "{row:?}");
                locked.extend(why);
            }
        });
        assert_eq!(locked.len(), 5);
        // Each names the switch that decides instead.
        assert!([s::WET_BY_WEATHER, s::DRY_BY_WEATHER].iter().zip(BY_WEATHER).all(|(i, why)| why.contains(CHOICES[*i].label)));
    }

    /// The same of the seasons, where it goes by which of them come: with the choices of each season (by rank, which of
    /// [`settings::SEASON_CHANCES`]), the rainy season chance and the season now, these are locked, for these reasons.
    #[test]
    fn a_row_of_the_seasons_is_locked_exactly_while_the_seasons_decide() {
        const RAIN: u32 = 0x54A6_9840;
        const LENGTHS: [Row; 3] = [Row::Choice(s::DAYS), Row::Choice(s::AFTER), Row::Shuffle];
        const CHANCE: Row = Row::Choice(s::CHANCE);
        const FOR_DRY: [Row; 2] = [Row::Choice(s::RAIN_WHERE), Row::Choice(s::DRY_RAIN)];
        let (_held, _) = updated();
        settings::set_kinds(vec![(RAIN, Some("Rain")), (settings::HURRICANE_KIND, Some("Hurricane"))]);
        settings::set_seasons_own(std::array::from_fn(|_| vec![RAIN]));
        let rows: Vec<Row> = LENGTHS.into_iter().chain([CHANCE, Row::Open(Page::Seasons), Row::Season(0)]).chain(FOR_DRY)
            .chain((0..4).flat_map(|season| [Row::Comes(season), Row::ComesIn(season, RAIN)])).collect();
        let all = |some: &[Row], why: &str| some.iter().map(|r| format!("{r:?}: {why}")).collect::<Vec<_>>();
        let never = |some: &[usize], [comes, comes_in]: [Option<&str>; 2]| {
            let of = |n: usize| [comes.map(|why| all(&[Row::Comes(n)], why)), comes_in.map(|why| all(&[Row::ComesIn(n, RAIN)], why))];
            some.iter().flat_map(|&n| of(n)).flatten().flatten().collect::<Vec<_>>()
        };
        const OFF: [Option<&str>; 2] = [None, Some(SEASON_OFF)];
        const NOT: [Option<&str>; 2] = [Some(NEVER); 2];
        for (mode, seasons, chance, now, locked) in [
            (1, [0; 8], 0, None, vec![]),
            (2, [0; 8], 5, Some(3), vec![]),
            // The story's: whatever else is chosen.
            (0, [1, 1, 1, 0, 1, 1, 1, 1], 1, None, [all(&LENGTHS, STORY), all(&[CHANCE, Row::Open(Page::Seasons), Row::Season(0)], STORY), all(&[0, 1, 2, 3].map(Row::Comes), STORY)].concat()),
            // Only Winter 1 is on, or comes always.
            (1, [0, 1, 1, 1, 1, 1, 1, 1], 0, None, [all(&LENGTHS, ONE_SEASON), all(&[CHANCE], ONE_SEASON), never(&[1, 2, 3], OFF)].concat()),
            (2, [6, 0, 0, 0, 0, 0, 0, 0], 0, Some(0), [all(&LENGTHS, ONE_SEASON), all(&[CHANCE], ONE_SEASON), never(&[1, 2, 3], NOT)].concat()),
            // It is still another one: how long that lasts, and a new one at once, count.
            (1, [6, 0, 0, 0, 0, 0, 0, 0], 0, Some(5), [all(&[CHANCE], NO_DRAW), never(&[1, 3], NOT)].concat()),
            // Nothing is left of 100% for the others.
            (1, [4, 0, 0, 0, 0, 4, 0, 0], 0, None, [all(&[CHANCE], NO_DRAW), never(&[1, 3], NOT)].concat()),
            // Neither of the rainy ones is left to the chance, but at 0% it leaves out others, too.
            (1, [0, 0, 0, 0, 0, 1, 1, 0], 4, None, all(&[CHANCE], NO_DRAW)),
            (2, [0, 0, 0, 0, 0, 3, 1, 0], 0, None, all(&[CHANCE], NO_DRAW)),
            (1, [0, 0, 0, 0, 0, 1, 1, 0], 1, None, never(&[2, 3], NOT)),
            // Only the rainy ones come.
            (1, [1, 1, 1, 1, 1, 0, 0, 1], 0, None, [all(&[CHANCE], NO_DRAW), all(&FOR_DRY, ONLY_RAINY), never(&[0, 1], OFF)].concat()),
            (1, [0; 8], 11, None, [all(&FOR_DRY, ONLY_RAINY), never(&[0, 1], NOT)].concat()),
            // And none of them.
            (1, [0; 8], 1, None, never(&[2, 3], NOT)),
            (1, [0; 8], 1, Some(6), never(&[2], NOT)),
            // Winter is off.
            (1, [1, 1, 0, 0, 0, 0, 0, 0], 0, None, never(&[0], OFF)),
        ] {
            settings::reset();
            settings::choose(s::MODE, mode);
            settings::choose(s::CHANCE, chance);
            for (rank, to) in seasons.into_iter().enumerate() {
                (0..to).for_each(|_| _ = settings::step_season(rank as u8, 1));
                assert_eq!(settings::season(rank as u8), to);
            }
            settings::set_world_line(now.map_or(String::new(), |rank: usize| format!("Weather: Sunny   Season: {}", SEASONS[rank])));
            let is: HashSet<String> = rows.iter().filter_map(|&r| Some(all(&[r], idle(r)?))).flatten().collect();
            assert_eq!(is, locked.into_iter().collect(), "{mode} {seasons:?} {chance} {now:?}");
        }
        // Hurricanes come by their own option, and what the game has not in a season by another one.
        settings::reset();
        settings::set_world_line(String::new());
        settings::set_kinds(vec![(RAIN, Some("Rain")), (7, Some("Thunderstorm")), (settings::HURRICANE_KIND, Some("Hurricane"))]);
        settings::set_seasons_own([vec![RAIN], vec![RAIN], vec![RAIN, 7], vec![RAIN, 7]]);
        combinations(&[(s::HURRICANES, &[0, 1, 3]), (s::WEATHERS_FROM, &[0, 1]), (s::MODE, &[0, 1])], &mut |v| {
            for season in 0..4 {
                let every = v(s::WEATHERS_FROM) == 1;
                let storm = (!every && season < 2).then_some(NOT_THEN);
                let hurricane = if v(s::HURRICANES) == 0 { Some(NO_HURRICANES) } else { (v(s::HURRICANES) == 1 && !every && season < 2).then_some(NOT_THEN) };
                assert_eq!([RAIN, 7, settings::HURRICANE_KIND].map(|kind| idle(Row::ComesIn(season, kind))), [None, storm, hurricane]);
            }
        });
    }

    /// Whatever is pressed on a locked row changes nothing, opens nothing and is answered with why. On any other one with
    /// choices a step changes it.
    #[test]
    fn a_locked_row_stays_as_it_is() {
        let (_held, _) = updated();
        world();
        settings::set_type_names(Vec::new());
        const STATES: [&[(usize, u8)]; 9] = [
            &[],
            &[(s::SNOW, 2)],
            &[(s::SNOW, 2), (s::SNOW_GROUND, 0)],
            &[(s::SNOW, 2), (s::TRACKS, 0)],
            &[(s::SNOW, 2), (s::SNOW_RAIN, 0), (s::SNOW_MISSIONS, 1)],
            &[(s::SNOW, 2), (s::SNOW_DRY, 8), (s::RUTS, 1), (s::MARKS, 0), (s::HELI, 0)],
            &[(s::MODE, 0), (s::FLOW, 0), (s::HURRICANES, 0), (s::CHRISTMAS, 1)],
            &[(s::FLOW_OVERRIDE, 1), (s::RAIN, 1), (s::STORMS, 1), (s::WET_BY_WEATHER, 0), (s::DRY_BY_WEATHER, 0)],
            &[(s::FLOW, 0), (s::MISSIONS, 1), (s::RAIN, 5), (s::CHANCE, 11), (s::WEATHERS_FROM, 1)],
        ];
        let mut why = HashSet::new();
        for state in STATES {
            settings::reset();
            state.iter().for_each(|&(i, v)| settings::choose(i, v));
            for page in pages(Page::Main) {
                for (sel, row) in Menu::rows_of(page).into_iter().enumerate() {
                    let mut m = Menu { page, sel, ..at_top() };
                    let before = settings::tests::ini();
                    if let Some(says) = idle(row) {
                        for what in [Do::Ok, Do::Left, Do::Right, Do::Default] {
                            m.act(what);
                            assert_eq!((m.page, m.sel, m.said, m.dirty), (page, sel, says, false), "{row:?} {what:?}");
                        }
                        assert_eq!(settings::tests::ini(), before, "{row:?}");
                        why.insert(says);
                    } else if let Row::Choice(i) = row {
                        m.act(Do::Right);
                        assert!(settings::tests::ini() != before && m.dirty == (i != s::LANGUAGE) && m.said.is_empty(), "{}", CHOICES[i].key);
                        m.act(Do::Left);
                        assert_eq!(settings::tests::ini(), before, "{}", CHOICES[i].key);
                    }
                }
            }
        }
        assert_eq!(why.len(), 14, "{why:?}");
    }

    /// With the keys, then with the pad: past the sections, down every page and round its end, into each page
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
                go(if page == Page::Main { Do::Right } else { Do::Down });
            }
            assert_eq!(now(), (page, 0), "round the end");
            n
        }
        let keys = |what| press(&[match what { Do::Ok => VK_RETURN, Do::Back => VK_BACK, Do::Right => VK_RIGHT, _ => VK_DOWN }]);
        let pad = |what| {
            let bit = match what { Do::Ok => pad::A, Do::Back => pad::B, Do::Right => pad::RIGHT, _ => pad::DOWN };
            let mut m = MENU.lock().unwrap();
            m.pad(bit, bit, Instant::now());
            m.pad(0, 0, Instant::now());
        };
        let (_held, _) = updated();
        world();
        all_there();
        for (native, n) in [(true, PAGES), (false, PAGES - 5)] {
            native::PRETEND.set(native);
            for go in [&keys as &dyn Fn(Do), &pad] {
                *MENU.lock().unwrap() = at_top();
                assert_eq!(walk(go), n);
                go(Do::Back);
                assert!(!MENU.lock().unwrap().open);
            }
        }
    }

    #[test]
    fn the_preview_has_every_type_once_and_finds_the_one_it_shows() {
        let (_held, _) = updated();
        world();
        let all: Vec<Row> = TYPE_PAGES.iter().flat_map(|p| Menu::rows_of(p.0)).collect();
        assert!(all.len() == 168 && (0..168).all(|ty| all.contains(&Row::Type(ty))));
        assert!(TYPE_PAGES.iter().all(|p| Menu::rows_of(p.0).len() >= 13));
        let open = || {
            let mut m = Menu { page: Page::WeatherFirst, sel: at(Page::WeatherFirst, Row::Open(Page::Preview)), ..at_top() };
            m.act(Do::Ok);
            m
        };
        let says = |m: &Menu| m.rows().into_iter().filter(|&r| m.label(r).1 == "now").collect::<Vec<_>>();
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
        // A kind is on the preview's own page; one with no known name is there by its hash.
        settings::set_kinds(vec![(18, Some("Fog")), (19, Some("Rain")), (0xABCD_1234, None)]);
        settings::set_preview_kind(Some(19));
        let mut m = open();
        assert_eq!((m.page, says(&m)), (Page::Preview, vec![m.rows()[m.sel]]));
        assert!(matches!(m.rows()[m.sel], Row::Kind(19, _)) && m.label(Row::Open(Page::Preview)).1 == "on");
        m.act(Do::Down);
        assert_eq!(m.label(m.rows()[m.sel]).0, "ABCD1234");
        m.act(Do::Ok);
        assert_eq!(settings::preview_kind(), Some(0xABCD_1234));
        m.act(Do::Ok);
        assert_eq!((settings::preview_kind(), says(&m)), (None, vec![Row::PreviewOff]));
        settings::set_preview_type(Some(3));
        m.sel = 0;
        m.act(Do::Ok);
        assert_eq!(settings::preview_type(), None, "off with its first row, too");
        // One of our own is picked there as well.
        let says = |m: &Menu| [Page::Preview, Page::Rare].map(|page| m.label(Row::Open(page)).1);
        assert_eq!(says(&m), ["", ""]);
        wonders::toggle(1);
        assert_eq!(says(&m), ["on", "now"]);
        m.sel = 0;
        m.act(Do::Ok);
        assert_eq!((wonders::on(), says(&m)), (None, ["", ""].map(str::to_owned)));
        // Before the world is loaded only the weathers of our own are there.
        settings::set_type_names(Vec::new());
        settings::set_kinds(Vec::new());
        assert_eq!(Menu::rows_of(Page::Preview), [Row::PreviewOff, Row::Open(Page::Rare)]);
    }

    const SAID: [&str; 11] = [
        "Done. You can change everything here.",
        "Back to the default.",
        "One season has to stay on.",
        "A new season is on its way.",
        "Wait a moment before the next shuffle.",
        "Everything is as on the first start.",
        "Press again to reset all settings of this mod.",
        "One weather has to stay on.",
        UNCHANGED,
        SAVED[0],
        SAVED[1],
    ];
    /// Why a row is locked: all that [`idle`] can say.
    const WHY: [&str; 26] = [
        STORY, ONE_SEASON, NO_DRAW, ONLY_RAINY, SEASON_OFF, NEVER, NO_HURRICANES, NOT_THEN, NO_MISSIONS, NO_RAIN, BY_WEATHER[0], BY_WEATHER[1], NO_SNOW, NO_WINTER, NO_GROUND, NO_TRACKS, NO_CARS,
        NO_FALL[0], NO_FALL[1], NONE_AT_ALL, ALWAYS_SNOWS, NOTHING_BARE, NOT_LOADED, NOT_SO_YET, NO_PICTURE, NO_SNOW_NOW,
    ];

    /// Goes over every page with every season mode, weather flow and state of the snow, waiting for a key and not: `look`
    /// gets the menu with each row selected, of the lists of the game's 168 types only the last one on each screen.
    fn every_state(look: &mut dyn FnMut(&mut Menu)) {
        let line = |season: &str| settings::set_world_line(format!("Weather: Sunny   Season: {season}   Time: 10:30"));
        for state in 0..12u8 {
            settings::reset();
            // Vanilla, florida, random; off, natural, eventful; the three of a new season.
            [(s::MODE, 2), (s::FLOW, 1), (s::AFTER, 1)].iter().for_each(|&(i, by)| settings::step(i, by + i32::from(state % 3)));
            if state > 8 {
                settings::step(s::MISSIONS, 1);
                settings::step(s::RAIN, i32::from(state - 9));
                settings::step(s::FLOW_OVERRIDE, 1);
            }
            native::PRETEND.set(state % 2 == 0);
            line(if state == 4 { "Winter 1" } else { "Spring 1" });
            native::TOLD.set((state == 4, false, 0));
            // Off, Christmas only, in winter, every season; then with a bare ground and in a mission.
            settings::step(s::SNOW, [0, 0, 1, 1, 1, 2, 2, 1, 2, 0, 2, 2][usize::from(state)]);
            if state == 1 {
                settings::step(s::CHRISTMAS, 1);
            }
            if state == 6 {
                settings::step(s::SNOW_GROUND, 1);
            }
            if state == 8 {
                settings::step(s::TRACKS, 3);
            }
            // The rows that wait for others, and those that others lock.
            if state % 3 == 0 {
                [s::SNOW_DRY, s::SNOW_MISSIONS].iter().for_each(|&i| settings::choose(i, 1));
            }
            if state % 4 == 2 {
                [s::WET_BY_WEATHER, s::DRY_BY_WEATHER].iter().for_each(|&i| settings::choose(i, 0));
                (inputs::set_key(For::Slow, "Page Down"), inputs::set_pad(For::Slow, "Touchpad")).0;
            }
            for page in pages(Page::Main) {
                let mut m = Menu { page, ..at_top() };
                let rows = m.rows();
                for (sel, row) in rows.iter().enumerate() {
                    let last = sel + 1 == rows.len() || (sel + 1) % panel::fits(stand(page), None, rows.len()) == 0;
                    if matches!(row, Row::Type(_)) && !last {
                        continue;
                    }
                    m.sel = sel;
                    look(&mut m);
                    if let Row::Key(of) | Row::Pad(of) = *row {
                        m.asks = Some(Asks { of, pad: *row == Row::Pad(of), until: Instant::now(), ready: false, held: Vec::new() });
                        look(&mut m);
                        m.asks = None;
                    }
                }
            }
        }
        native::PRETEND.set(true);
        native::TOLD.set((false, false, 0));
        settings::set_world_line(String::new());
        settings::reset();
    }

    /// Chooses of every choice the value with the widest text; of one that rows wait for, the widest with which they are there.
    fn longest() {
        crate::clock::tests::pretend(Some(23 * 3600));
        crate::clock::pick(-4);
        const WAITED_FOR: [usize; 14] = [
            s::MODE, s::FLOW, s::FLOW_OVERRIDE, s::RAIN, s::SNOW, s::SNOW_GROUND, s::SNOW_DRY, s::SNOW_RAIN, s::SNOW_MISSIONS, s::TRACKS, s::HELI,
            s::MARKS, s::SNOW_CARS, s::BUBBLE,
        ];
        for (i, c) in CHOICES.iter().enumerate().filter(|(i, _)| ![s::LANGUAGE, s::SIZE, s::PICTURE].contains(i)) {
            let wide = |v: &usize| (panel::wide(&capital(tr(c.choices[*v]))) * 1000.0) as u32;
            let to = (usize::from(WAITED_FOR.contains(&i))..c.choices.len()).max_by_key(wide).unwrap();
            settings::choose(i, to as u8);
        }
    }

    /// Whether the selected row shows, or its page says above the rows, what none of `seen` did. The pages of the four seasons
    /// count as one. From ten rows on they are lower.
    fn is_new(seen: &mut HashSet<String>, m: &Menu) -> bool {
        let page = if SEASON_PAGES.iter().any(|p| p.0 == m.page) { Page::InWinter } else { m.page };
        let said = if page == Page::Snow { why_no_snow() } else { None };
        let rows = m.rows();
        seen.insert(format!("{page:?} {} {:?} {said:?}", rows.len().max(9), m.label(rows[m.sel])))
    }

    #[test]
    fn language_switches_in_the_settings_menu() {
        let (_held, _) = updated();
        let mut m = at_top();
        select(&mut m, s::LANGUAGE, Instant::now());
        assert_eq!(m.page, Page::Menu);
        for (action, code) in [(Do::Right, "en"), (Do::Left, "auto"), (Do::Ok, "en"), (Do::Default, "auto")] {
            m.act(action);
            assert!(m.open && !m.dirty);
            assert_eq!(lang::CODES[usize::from(settings::value(s::LANGUAGE))], code);
            assert!(settings::tests::ini().lines().any(|line| line == format!("menu_language = {code}")));
        }
    }

    /// Nothing the menu shows is left in English, but for what awaits its translation and for names.
    #[test]
    fn every_text_is_there_in_every_language() {
        let (_held, _) = updated();
        world();
        settings::tests::start_with(None);
        // French stands for all: they have the same texts.
        let french = lang::CODES.iter().position(|c| *c == "fr").unwrap() as u8;
        lang::MISSING.lock().unwrap().clear();
        let mut seen = HashSet::new();
        every_state(&mut |m| {
            settings::choose(s::LANGUAGE, french);
            if is_new(&mut seen, m) {
                let _ = m.view();
            }
            settings::choose(s::LANGUAGE, 0);
        });
        assert!(seen.len() > 200, "{}", seen.len());
        settings::choose(s::LANGUAGE, french);
        let _ = Menu { page: Page::Start, ..at_top() }.view();
        settings::tests::ALL.set(Some(Mark::Changed));
        settings::tests::start_with(Some(""));
        select(&mut at_top(), s::DAYS, Instant::now());
        let _ = Menu { page: Page::SeasonsFirst, sel: 1, ..at_top() }.view();
        settings::set_next_season(Some(5));
        settings::set_world_line("Weather: heavy snow (Rain) -> Fog 45% (held: Mist)   Season: Autumn 2\nHurricane!".into());
        let _ = at_top().view();
        SAID.iter().chain(&WHY).chain(&inputs::REFUSED).chain(&crate::update::HELLOS).for_each(|t| _ = tr(t));
        CHOICES.iter().flat_map(|c| c.choices.iter().chain([&c.help])).for_each(|t| _ = tr(t));
        ["{} is out, yours is {}", "Menu: {} or {}", "NOT running"].iter().for_each(|t| _ = tr(t));
        [None, Some("Launcher.exe"), Some("Other.asi")].iter().for_each(|by| _ = why_not(Problem::Taken, *by));
        [Problem::OtherBuild, Problem::Failed].iter().for_each(|p| _ = why_not(*p, None));
        let mut missing = std::mem::take(&mut *lang::MISSING.lock().unwrap());
        missing.sort();
        missing.dedup();
        let known = |t: &str| t.len() < 3 || t == "florida overhaul" || t.starts_with(|c: char| c.is_ascii_digit()) || (t.starts_with('x') && t.len() == 4) || lang::CODES.contains(&t);
        missing.retain(|t| !known(t) && !lang::AWAITING.contains(&t.as_str()));
        assert!(missing.is_empty(), "{missing:#?}");
    }

    /// Every page, in every state, with the longest values and with marks, in every window and in three sizes, with light and
    /// without, with pictures and without them: no text leaves its place on the card, runs into another one or is too small to
    /// be read, and nothing is left out. All of that in English; in the other languages a part of the states, and every page
    /// with the longest values.
    #[test]
    fn every_text_has_its_room() {
        const WINDOWS: [(f32, f32); 4] = [(1280.0, 720.0), (1920.0, 1080.0), (3440.0, 1440.0), (1280.0, 960.0)];
        const DEVICES: [Device; 4] = [Device::Keyboard, Device::PlayStation, Device::Xbox, Device::Nintendo];
        /// As choices of the menu's size: 100%, 130% and 70%.
        const SIZES: [u8; 3] = [3, 6, 0];
        let (_held, _) = updated();
        world();
        AT_ONCE.set(true);
        let hooks = [fake::api(), fake::without_pictures()];
        let mut wrong = Vec::new();
        // Draws a view as it is in each language, and in each window and size if `whole`. `turn` is another one each time: by it
        // one in three goes on to the other languages, there in one of the windows and sizes and one in four without pictures, too.
        let mut look = |turn: usize, whole: bool, view: &mut dyn FnMut() -> (Page, View)| {
            for (code, name) in lang::CODES.iter().enumerate().skip(1) {
                let (all, from) = (*name == "en" || whole, turn + code);
                if !all && from % 3 != 0 {
                    continue;
                }
                settings::choose(s::LANGUAGE, code as u8);
                for (i, size) in SIZES.into_iter().enumerate().filter(|(i, _)| all || from / 3 % 3 == *i) {
                    settings::choose(s::SIZE, size);
                    WINDOW.set(Some(WINDOWS[(from + i) % 4]));
                    let (page, v) = view();
                    for n in from + i..from + i + if all { WINDOWS.len() } else { 1 } {
                        let (window, device) = (WINDOWS[n % 4], DEVICES[n / 4 % 4]);
                        WINDOW.set(Some(window));
                        let v = View { neon: n % 5 != 0, ..v.clone() };
                        for (i, api) in hooks.iter().enumerate().take(if *name == "en" || (n + n / 4) % 4 == 0 { 2 } else { 1 }) {
                            let faults = faults(api, stand(page), device, &v);
                            wrong.extend(faults.into_iter().map(|f| format!("{name} {page:?} {:?} {size} {window:?} {device:?} {i}: {f}", v.sel)));
                        }
                    }
                }
                lang::MISSING.lock().unwrap().clear();
            }
            settings::choose(s::LANGUAGE, 0);
            settings::choose(s::SIZE, 3);
        };
        // What there is to say of a changed default is one line more.
        settings::tests::ALL.set(Some(Mark::Changed));
        settings::tests::start_with(Some(""));
        let mut seen = HashSet::new();
        every_state(&mut |m| {
            if is_new(&mut seen, m) {
                look(seen.len(), false, &mut || (m.page, m.view()));
                m.on = None;
            }
        });
        assert!(seen.len() > 200, "{}", seen.len());
        let lists = || LISTS.into_iter().map(|l| l.0).chain(SEASON_PAGES.map(|p| p.0)).chain([Page::Seasons, Page::Weathers]);
        settings::set_world_line("Weather: Sunny   Season: Autumn 1   Time: 10:30".into());
        for (turn, page) in lists().enumerate() {
            look(turn, true, &mut || {
                longest();
                (page, Menu { page, ..at_top() }.view())
            });
        }
        settings::reset();
        // Without stars there is more to read in some values.
        settings::tests::ALL.set(None);
        settings::tests::start_with(None);
        settings::choose(s::SNOW, 2);
        for (turn, page) in lists().enumerate() {
            look(turn, false, &mut || (page, Menu { page, ..at_top() }.view()));
        }
        // What is answered in the help's place, why the mod does not run, and the first page.
        for (turn, said) in SAID.into_iter().chain(WHY).chain(inputs::REFUSED).enumerate() {
            look(turn, false, &mut || (Page::Rain, Menu { page: Page::Rain, said, ..at_top() }.view()));
        }
        let by = ["AProgramWithAVeryLongNameIndeed.exe", "SomeOtherModForTheWeather.asi"].map(Some);
        for (turn, (problem, by)) in [(Problem::Taken, None), (Problem::Taken, by[0]), (Problem::Taken, by[1]), (Problem::OtherBuild, None), (Problem::Failed, None)].into_iter().enumerate() {
            look(turn, false, &mut || {
                let mut v = Menu { page: Page::Menu, problem: Some(problem), ..at_top() }.view();
                v.said = Some((why_not(problem, by), Tone::Warn));
                (Page::Menu, v)
            });
        }
        for sel in 0..STARTS.len() {
            look(sel, false, &mut || (Page::Start, Menu { page: Page::Start, sel, ..at_top() }.view()));
        }
        // The most there is to say of the weather and the season.
        settings::set_next_season(Some(7));
        settings::choose(s::CLOCK, 3);
        for (turn, weather) in [
            "ground blizzard (Thunder & lightning) -> ground blizzard (Tropical storm) 45%",
            "Thunder & lightning -> Scattered clouds 45% (held: Thunder & lightning)",
        ].into_iter().enumerate() {
            settings::set_world_line(format!("Weather: {weather}\nSeason: Autumn 2   Time: 10:30\nHurricane!"));
            look(turn, true, &mut || (Page::Main, at_top().view()));
        }
        assert!(wrong.is_empty(), "{} {:#?}", wrong.len(), &wrong[..wrong.len().min(40)]);
    }

    /// What turns slow motion off and on is said beside a weather, a season and a time as they usually are, in every language and on every device.
    #[test]
    fn slow_motion_is_told_beside_the_weather() {
        let (_held, _) = updated();
        WINDOW.set(Some((1920.0, 1080.0)));
        AT_ONCE.set(true);
        let api = fake::api();
        for (code, name) in lang::CODES.iter().enumerate().skip(1) {
            settings::choose(s::LANGUAGE, code as u8);
            for (weather, season) in [("light snow", "Winter 1"), ("Partly cloudy", "Summer 2"), ("Overcast", "Autumn 2")] {
                settings::set_world_line(format!("Weather: {weather}   Season: {season}   Time: 10:30"));
                for device in [Device::Keyboard, Device::PlayStation, Device::Xbox, Device::Nintendo] {
                    let m = &mut Menu { page: Page::Snow, ..at_top() };
                    assert!(panel::tests::tells_slow(&api, stand(m.page), device, &m.view()), "{name} {weather} {device:?}");
                }
            }
        }
        settings::set_world_line(String::new());
        settings::reset();
    }

    /// Vanilla seasons: what is only for the mod's own says so, stays as it is and opens nothing.
    #[test]
    fn vanilla_seasons_switch_off_what_is_for_the_others() {
        let (_held, _) = updated();
        world();
        let seasons = [Row::Choice(s::DAYS), Row::Shuffle, Row::Open(Page::Seasons), Row::Choice(s::CHANCE), Row::Choice(s::AFTER)];
        let mut m = at_top();
        assert!(seasons.iter().all(|&r| m.label(r).1 != "-"));
        settings::step(s::MODE, -1);
        assert_eq!(settings::weather_seasons(), Some(1));
        let before = (settings::tests::ini(), settings::season_shuffles());
        for row in seasons {
            assert_eq!((m.label(row).1.as_str(), m.label(row).2.as_str(), m.label(row).3), ("-", STORY, false));
            let page = page_of(row);
            m.go(page);
            m.sel = at(page, row);
            for what in [Do::Ok, Do::Right, Do::Left] {
                m.act(what);
                assert_eq!((m.page, m.said), (page, STORY));
            }
        }
        m.go(Page::InWinter);
        m.act(Do::Ok);
        assert_eq!((m.said, m.label(Row::Comes(0)).1.as_str()), (STORY, "-"));
        assert_eq!((settings::tests::ini(), settings::season_shuffles()), before);
        settings::choose(s::FLOW, 0);
        assert!(!Menu::rows_of(Page::Chances).contains(&Row::Choice(s::DRY_RAIN)), "only the florida overhaul has it");
        // A season switched off for the other modes is not off here.
        settings::let_season_come(0, false);
        assert!(m.label(Row::Open(Page::InWinter)).1.ends_with(" on"));
    }

    #[test]
    fn the_snow_page_says_why_no_snow_lies() {
        let (_held, _) = updated();
        let line = |season: &str| settings::set_world_line(format!("Weather: Sunny   Season: {season}   Time: 10:30"));
        // Above its rows, and the same beside the sections. Not on the pages that open from it.
        let shows = |season: &str| {
            line(season);
            let said = Menu { page: Page::Snow, ..at_top() }.view().said;
            assert_eq!(Menu { sel: at(Page::Main, Row::Open(Page::Snow)), ..at_top() }.view().said, said);
            assert_eq!([Page::SnowExtras, Page::WeatherFirst].map(|page| Menu { page, ..at_top() }.view().said), [None, None]);
            assert!(said.as_ref().is_none_or(|s| s.1 == Tone::Warn));
            said.map(|s| s.0).unwrap_or_default()
        };
        assert_eq!(shows("Spring 1"), "No snow: Snow is off. Set it to every season for snow now, or to winter only.");
        settings::step(s::SNOW, 1);
        assert_eq!(shows("Spring 1"), "No snow now: it is Spring 1. Set Snow to every season, or wait for winter.");
        // No waiting for a winter that never comes, or only with the story.
        settings::let_season_come(0, false);
        assert_eq!(shows("Autumn 2"), "No snow now: it is Autumn 2. For snow now, set Snow to every season.");
        settings::let_season_come(0, true);
        settings::step(s::MODE, -1);
        assert_eq!(shows("Autumn 2"), "No snow now: it is Autumn 2. For snow now, set Snow to every season.");
        settings::step(s::MODE, 1);
        settings::choose(s::SNOW_MISSIONS, 0);
        assert_eq!(shows("Winter 2"), "No snow now: this mission has its own weather, and Snow in missions is off.");
        native::TOLD.set((true, false, 0));
        assert_eq!(shows("Winter 2"), "", "it lies");
        settings::step(s::SNOW_GROUND, 1);
        assert_eq!(shows("Winter 1"), "No snow lies: Snow on the ground is off. Turn it on below.");
        settings::set_world_line(String::new());
        assert_eq!((snowy(), why_no_snow()), (Snowy::Waits, None));
        native::PRETEND.set(false);
        settings::choose(s::SNOW, 0);
        assert_eq!(shows("Winter 1"), "No snow: Snow is off. Set it to winter only or every season.");
    }

    #[test]
    fn the_key_and_the_pad_are_set_by_pressing_them() {
        let (_held, _) = updated();
        let open = |row| *MENU.lock().unwrap() = Menu { page: Page::Menu, sel: at(Page::Menu, row), ..at_top() };
        let said = || { let m = MENU.lock().unwrap(); (m.said, m.asks.is_some(), m.open) };
        let t0 = Instant::now();
        let pad = |held: u32, ms: u64| MENU.lock().unwrap().pad(0, held, t0 + Duration::from_millis(ms));
        const F8: u32 = 0x77;
        open(Row::Key(For::Menu));
        press(&[VK_RETURN]);
        assert_eq!(said(), ("", true, true));
        assert_eq!(MENU.lock().unwrap().label(Row::Key(For::Menu)).1, "press a key");
        // The menu's own are refused, and it goes on waiting.
        for key in [VK_DOWN, VK_RETURN, VK_BACK, VK_DELETE] {
            press(&[key]);
            assert_eq!((said(), inputs::key(For::Menu).0), ((inputs::REFUSED[0], true, true), "F12".to_owned()));
        }
        assert_eq!(MENU.lock().unwrap().sel, at(Page::Menu, Row::Key(For::Menu)));
        press(&[F8]);
        assert_eq!((said(), inputs::key(For::Menu)), ((SAVED[0], false, true), ("F8".to_owned(), F8)));
        press(&[0x7B]);
        assert!(said().2, "the old one is none any more");
        press(&[F8]);
        assert!(!said().2);
        // Esc, or a while without an answer: as it was.
        open(Row::Key(For::Menu));
        press(&[VK_RETURN, VK_ESCAPE, VK_RETURN]);
        assert_eq!((said().1, inputs::key(For::Menu).0.as_str()), (true, "F8"));
        pad(0, 1000);
        assert!(said().1);
        pad(0, 60_000);
        assert_eq!(said(), (UNCHANGED, false, true));
        // The pad: held from before does not count, one of the menu's alone neither.
        open(Row::Pad(For::Menu));
        press(&[VK_RETURN]);
        assert_eq!(MENU.lock().unwrap().label(Row::Pad(For::Menu)).1, "press the buttons");
        for (held, waits) in [(pad::A, true), (0, true), (pad::LEFT, true), (0, true)] {
            pad(held, 100);
            assert_eq!(said().1, waits);
        }
        assert_eq!(said().0, inputs::REFUSED[3]);
        for held in [0, pad::L1, pad::L1 | pad::Y] {
            pad(held, 200);
        }
        assert!(said().1);
        pad(pad::Y, 300);
        assert_eq!((said(), inputs::pad(For::Menu)), ((SAVED[0], false, true), ("L1 + Triangle".to_owned(), (pad::L1, pad::Y))));
        // Without pressing one: the next of a few, and back to the first.
        open(Row::Key(For::Menu));
        inputs::set_key(For::Menu, "F12");
        press(&[VK_RIGHT, 0x7B]);
        assert!(said().2 && inputs::key(For::Menu).0 == "F3", "F12 is none any more");
        press(&[VK_DELETE, VK_DOWN, VK_DELETE]);
        assert_eq!((inputs::key(For::Menu).1, inputs::pad(For::Menu).0.as_str()), (0x7B, "R1 + Right"));
    }

    /// Left and right only pick a time. It is set by choosing it, and gone with the selection.
    #[test]
    fn the_clock_is_set_once_the_time_is_chosen() {
        let (_held, _) = updated();
        crate::clock::tests::pretend(Some(17 * 3600 + 47 * 60));
        let mut m = Menu { page: Page::TimeFirst, sel: at(Page::TimeFirst, Row::Clock), ..at_top() };
        let says = |m: &Menu| (m.label(Row::Clock).1, does(Row::Clock).into_iter().map(|d| d.1).collect::<String>());
        assert_eq!(says(&m), ("17:47".to_owned(), String::new()));
        m.act(Do::Ok);
        (m.act(Do::Right), m.act(Do::Right)).0;
        assert_eq!((says(&m), crate::clock::tests::asked()), (("17:47 \u{2192} 18:30".to_owned(), "Set the clock".to_owned()), None));
        m.act(Do::Ok);
        assert_eq!((says(&m), crate::clock::tests::asked()), (("18:30".to_owned(), String::new()), Some("18:30".to_owned())));
        crate::clock::tests::pretend(None);
        assert_eq!(says(&m).0, "-");
    }

    /// One press on any page, with the pad and with the keyboard. It comes back as slow as it was, and the closed menu has nothing to do with it.
    #[test]
    fn slow_motion_goes_off_and_on_from_every_page() {
        let (_held, _) = updated();
        let is = || (settings::value(s::MENU_SLOW), MENU.lock().unwrap().view().slow.map(|slow| (slow.on, slow.key, slow.button)));
        let key = inputs::key(For::Slow).1;
        for (n, page) in pages(Page::Main).into_iter().filter(|&page| !Menu::rows_of(page).is_empty()).enumerate() {
            *MENU.lock().unwrap() = Menu { page, sel: 0, ..at_top() };
            let how = (page, MENU.lock().unwrap().sel);
            let press_it = |pad: bool| if pad { MENU.lock().unwrap().pad(pad::SLOW, pad::Y, Instant::now()) } else { press(&[key]) };
            for (at, on) in [(0, false), (4, true)] {
                press_it(n % 2 == 0);
                assert_eq!(is(), (at, Some((on, "T".to_owned(), pad::Y))), "{page:?}");
            }
            let m = MENU.lock().unwrap();
            assert!(m.dirty && m.open && (m.page, m.sel) == how, "{page:?}");
        }
        settings::choose(s::MENU_SLOW, 2);
        press(&[key, key]);
        assert_eq!(is().0, 2, "as slow as it was");
        *MENU.lock().unwrap() = CLOSED;
        press(&[key]);
        assert_eq!(settings::value(s::MENU_SLOW), 2);
        // Another key and button, or none of them.
        assert!(inputs::set_key(For::Slow, "off") && inputs::set_pad(For::Slow, "L3"));
        *MENU.lock().unwrap() = at_top();
        assert_eq!(is().1, Some((true, String::new(), pad::L3)));
        assert!(settings::tests::ini().contains("\r\nmenu_slow_motion_key = off\r\nmenu_slow_motion_pad = L3\r\n"));
        settings::reset();
    }

    /// The menu is gone before the game's own one comes over it: as another window comes to the front, with the keys that open that one, and at the latest once
    /// scripts run again.
    #[test]
    fn the_menu_makes_way_for_the_games_own() {
        let (_held, _) = updated();
        const FRAME: Duration = Duration::from_millis(16);
        let mut m = at_top();
        assert!(!m.is_left(false, FRAME), "it was never in front: another one shows the game");
        assert!(!m.is_left(true, FRAME) && !m.is_left(true, FRAME * 30) && m.is_left(false, FRAME));
        m.close();
        assert!(!m.is_left(false, FRAME) && !m.front, "it is closed");
        assert!(at_top().is_left(true, Duration::from_secs(5)));
        let t0 = Instant::now();
        for (pressed, open) in [(pad::OPTIONS, false), (pad::Y, true)] {
            let mut m = at_top();
            m.pad(pressed, pressed, t0);
            assert_eq!(m.open, open, "{pressed}");
        }
        let mut m = CLOSED;
        m.pad(pad::OPTIONS, pad::OPTIONS, t0);
        assert!(!m.open, "it opens nothing");
        // Where it is a part of what opens the menu it is only that.
        assert!(inputs::set_pad(For::Menu, "Options + Cross"));
        let mut m = at_top();
        m.pad(pad::OPTIONS, pad::OPTIONS, t0);
        assert!(m.open);
        settings::reset();
        *MENU.lock().unwrap() = at_top();
        press(&[VK_ESCAPE]);
        assert!(!MENU.lock().unwrap().open);
        press(&[VK_ESCAPE]);
        assert!(!MENU.lock().unwrap().open);
    }

    /// With the weather flow the chances are there only once they are to count instead of its own; what one of them
    /// decides leaves the others that say the same.
    #[test]
    fn the_weather_flow_has_chances_of_its_own() {
        let (_held, _) = updated();
        let mut m = Menu { page: Page::Chances, ..at_top() };
        let has = |i: usize| Menu::rows_of(Page::Chances).contains(&Row::Choice(i));
        let says = |m: &Menu| m.label(Row::Open(Page::Chances)).1;
        // Off (it is eventful by default): there is nothing to be instead of.
        settings::choose(s::FLOW, 0);
        assert!(settings::weather_flow().is_none() && !has(s::FLOW_OVERRIDE) && !has(s::RAIN_WHERE) && has(s::DRY_RAIN));
        assert_eq!((m.rows().len(), says(&m)), (7, String::new()));
        settings::choose(s::RAIN, 5);
        assert!(has(s::RAIN_WHERE) && !has(s::DRY_RAIN) && m.rows().iter().all(|&r| m.label(r).1 != "-"));
        assert_eq!(says(&m), "1 set");
        // On: what was set counts for nothing, is not there and is kept.
        settings::choose(s::FLOW, 1);
        assert_eq!((m.rows(), says(&m)), ([s::FLOW_OVERRIDE, s::HURRICANES].map(Row::Choice).to_vec(), String::new()));
        m.act(Do::Right);
        assert_eq!((settings::value(s::FLOW_OVERRIDE), settings::value(s::RAIN), m.sel, m.rows().len()), (1, 5, 0, 8));
        assert_eq!(says(&m), "2 set");
        // A % of rain for the rainy seasons only: in the dry ones the flow goes by the dry season rain, the title's schedule by
        // its own.
        settings::choose(s::RAIN_WHERE, 1);
        assert!(has(s::RAIN_WHERE) && has(s::DRY_RAIN));
        settings::choose(s::FLOW, 0);
        assert!(has(s::RAIN_WHERE) && !has(s::DRY_RAIN));
    }

    /// Holds the down arrow from 0 ms to `up`, a frame every `frame` ms until `end`; `tell`:
    /// its going up is told; `reads`: it reads as down while held; `own`: from when and how
    /// often ViceHook repeats it itself. The steps made, with their times.
    fn hold(first: Duration, frame: u64, up: u64, end: u64, tell: bool, reads: bool, own: Option<(u64, u64)>) -> Vec<u64> {
        let (mut m, t0) = (Menu { page: Page::Autumn, ..at_top() }, Instant::now());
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
        let (_held, _) = updated();
        world();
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
        let (_held, _) = updated();
        world();
        // VISE up to 0.9.7: from 425 ms, every 33 ms; or as Windows is set.
        for own in [(425, 33), (500, 33), (590, 33)] {
            for frame in [7, 16, 33, 100] {
                for tell in [true, false] {
                    let s = hold(FIRST_OLD, frame, 1000, 2000, tell, true, Some(own));
                    assert_eq!(s[0], 0);
                    assert!(s[1] >= own.0, "{own:?} {frame}: {s:?}");
                    let its = (0..1000).step_by(frame as usize).scan(own.0, |at, t| Some(if t >= *at { *at += own.1; 1 } else { 0 })).sum::<usize>();
                    assert_eq!(s.len(), 1 + its, "{own:?} {frame}: only its own: {s:?}");
                }
            }
        }
    }

    #[test]
    fn a_held_arrow_stops_with_another_key_and_at_the_end() {
        let (_held, _) = updated();
        let (mut m, t0) = (Menu { page: Page::Menu, ..at_top() }, Instant::now());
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

    /// A direction held on the pad: once more after 400 ms, then every 90 ms, to the end of the list and not round it.
    #[test]
    fn a_held_direction_of_the_pad_repeats() {
        let (_held, _) = updated();
        let t0 = Instant::now();
        let at = |ms| t0 + Duration::from_millis(ms);
        let mut m = Menu { page: Page::Menu, ..at_top() };
        m.pad(pad::DOWN, pad::DOWN, at(0));
        let mut steps = Vec::new();
        for ms in (10..3000).step_by(10) {
            let was = m.sel;
            m.pad(0, pad::DOWN, at(ms));
            steps.extend((was != m.sel).then_some(ms));
        }
        let n = m.rows().len();
        assert_eq!((m.sel, steps), (n - 1, (0..n as u64 - 2).map(|i| 400 + 90 * i).collect()));
        // Let go and pressed anew it goes round.
        m.pad(0, 0, at(3010));
        m.pad(pad::DOWN, pad::DOWN, at(3020));
        assert_eq!(m.sel, 0);
        m.pad(0, 0, at(3030));
        m.pad(0, pad::DOWN, at(9000));
        assert_eq!((m.sel, m.repeat.is_none()), (0, true), "held is not pressed");
        // What opens a page or closes the menu is done once.
        m = at_top();
        m.pad(pad::A, pad::A, at(0));
        (1..30).for_each(|i| m.pad(0, pad::A, at(i * 100)));
        assert_eq!((m.page, m.sel), (Page::SeasonsFirst, 0));
        // The menu closed with a direction held: that is the game's.
        m.pad(pad::DOWN, pad::DOWN, at(3000));
        m.pad(pad::TOGGLE, pad::DOWN, at(3010));
        m.pad(0, pad::DOWN, at(4000));
        assert!(!m.open && m.sel == 1 && m.repeat.is_none());
    }

    /// What a step to the right or left on a row chooses, and what brings its default back.
    #[test]
    fn the_rows_change_the_settings() {
        let (_held, _) = updated();
        world();
        let mut m = at_top();
        let mut on = |row, keys: &[Do]| {
            let page = page_of(row);
            (m.page, m.sel, m.dirty) = (page, at(page, row), false);
            keys.iter().for_each(|&k| m.act(k));
            (m.dirty, m.said)
        };
        use Do::{Default, Left, Ok, Right};
        const BACK: (bool, &str) = (true, "Back to the default.");
        assert_eq!((on(Row::Choice(s::DAYS), &[Right]), settings::season_days()), ((true, ""), Some(3)));
        assert_eq!((on(Row::Choice(s::DAYS), &[Default]), settings::season_days()), (BACK, Some(2)));
        assert_eq!(on(Row::Choice(s::DAYS), &[Default]), (false, BACK.1), "nothing to save");
        assert_eq!((on(Row::Choice(s::DAY), &[Left, Left]), settings::day_night_length()), ((true, ""), (0.5, 1.0)));
        assert_eq!((on(Row::Choice(s::DAY), &[Left]), settings::day_night_length()), ((true, ""), (4.0, 1.0)), "round the end");
        assert_eq!((on(Row::Choice(s::RAIN_FIX), &[Ok]), settings::rain_fix()), ((true, ""), false));
        assert_eq!((on(Row::Choice(s::RAIN_FIX), &[Default]), settings::rain_fix()), (BACK, true));
        // The chances instead of the flow's own.
        on(Row::Choice(s::FLOW_OVERRIDE), &[Right]);
        on(Row::Choice(s::RAIN), &[Right, Right, Right]);
        on(Row::Choice(s::RAIN_WHERE), &[Right]);
        on(Row::Choice(s::HURRICANES), &[Left, Left]);
        let types = settings::weather_types();
        assert_eq!((types.rain, types.rain_wet_season, settings::hurricanes()), (Some(25), true, settings::Hurricanes::Chance(100)));
        // Off, 10% and so on for a season; all but the last one can be off.
        for rank in 0..7 {
            assert_eq!(on(Row::Season(rank), &[Right]), (true, ""));
        }
        assert_eq!((on(Row::Season(7), &[Right]), settings::seasons_allowed()), ((true, "One season has to stay on."), 1 << 7));
        on(Row::Season(6), &[Left, Left, Left]);
        assert_eq!(settings::season_shares()[6..], [Some(75), Some(10)]);
        assert_eq!((on(Row::Season(6), &[Default]), on(Row::Season(6), &[Default])), (BACK, (false, BACK.1)));
        assert_eq!([Page::Seasons, Page::Chances].map(|p| m.label(Row::Open(p)).1), ["2 of 8 on", "4 set"]);
        // A page and what is done once have no steps.
        for row in [Row::Open(Page::Chances), Row::Reset, Row::PreviewOff] {
            let before = settings::tests::ini();
            m.page = page_of(row);
            m.sel = at(m.page, row);
            let was = m.page;
            m.act(Do::Left);
            m.act(Do::Default);
            assert_eq!((m.page, m.said, settings::tests::ini()), (was, "", before));
        }
    }

    /// A new season is asked for at once, the next one not before a while; none with vanilla seasons.
    #[test]
    fn a_shuffle_waits_for_the_one_before() {
        let (_held, _) = updated();
        let mut m = Menu { page: Page::SeasonsFirst, sel: at(Page::SeasonsFirst, Row::Shuffle), ..at_top() };
        let first = settings::season_shuffles();
        let does = |m: &mut Menu, what| {
            m.act(what);
            (settings::season_shuffles().wrapping_sub(first), m.said)
        };
        assert_eq!(does(&mut m, Do::Right), (0, ""));
        assert_eq!(does(&mut m, Do::Ok), (1, "A new season is on its way."));
        assert_eq!(does(&mut m, Do::Ok), (1, "Wait a moment before the next shuffle."));
        m.shuffled = m.shuffled.map(|t| t - SHUFFLE_GAP);
        assert_eq!(does(&mut m, Do::Ok), (2, "A new season is on its way."));
        m.shuffled = None;
        settings::choose(s::MODE, 0);
        assert_eq!(does(&mut m, Do::Ok), (2, STORY));
    }

    /// Once to be asked, then again to do it; anything else in between takes the first press back.
    #[test]
    fn a_reset_asks_first() {
        let (_held, _) = updated();
        let change = || {
            settings::choose(s::MODE, 0);
            settings::choose(s::HURRICANES, 0);
            settings::step_season(3, 1);
            inputs::set_key(For::Menu, "F8");
        };
        change();
        let changed = settings::tests::ini();
        let mut m = Menu { page: Page::Menu, sel: at(Page::Menu, Row::Reset), ..at_top() };
        const ASKED: &str = "Press again to reset all settings of this mod.";
        for between in [&[Do::Up, Do::Down][..], &[Do::Left], &[Do::Default]] {
            m.act(Do::Ok);
            assert_eq!((m.said, m.sure), (ASKED, true));
            between.iter().for_each(|&k| m.act(k));
            assert!(!m.sure && m.said.is_empty() && m.page == Page::Menu, "{between:?}");
        }
        assert_eq!(settings::tests::ini(), changed);
        m.dirty = false;
        m.act(Do::Ok);
        m.act(Do::Ok);
        assert_eq!((m.said, m.dirty, inputs::key(For::Menu).0.as_str()), ("Everything is as on the first start.", true, "F12"));
        assert_eq!((settings::weather_seasons(), settings::seasons_allowed(), settings::season_days()), (Some(2), 0xFF, Some(2)));
        // The florida overhaul, its own weather in every season, rare hurricanes.
        let florida = settings::Types { florida: true, ..settings::Types::default() };
        assert_eq!((settings::weather_types(), settings::hurricanes()), (florida, settings::Hurricanes::Rare));
        change();
        m.act(Do::Ok);
        assert_eq!((m.said, settings::tests::ini()), (ASKED, changed), "asked again the next time");
    }

    /// The lists of weathers that can bring snow and of the missions' weathers: each one is ticked for itself, and how many
    /// are not stands beside the row that opens the list.
    #[test]
    fn the_lists_are_ticked_one_by_one() {
        use settings::Ticks::{Missions, SnowKinds, SnowMissions};
        let (_held, _) = updated();
        settings::set_missions(vec![(0x1111, "Kidnap".into()), (0x2222, "Fair #158".into())]);
        settings::set_snow_kinds(vec![(0xA, "Fair".into(), false), (0xB, "Rain".into(), true)]);
        for i in [s::SNOW, s::SNOW_DRY, s::SNOW_MISSIONS] {
            settings::choose(i, 1);
        }
        let mut m = at_top();
        // The missions' for the snow and those for free roam have the same names, but are apart.
        settings::choose(s::FLOW, 0);
        settings::choose(s::MISSIONS, 1);
        for (page, row, list, hash, name) in [
            (Page::SnowDry, Row::SnowKind(0xA), SnowKinds, 0xA, "Fair"),
            (Page::SnowRain, Row::SnowKind(0xB), SnowKinds, 0xB, "Rain"),
            (Page::SnowMissions, Row::SnowMission(0x2222), SnowMissions, 0x2222, "Fair #158"),
            (Page::Extras, Row::Mission(0x1111), Missions, 0x1111, "Kidnap"),
        ] {
            let others = |m: &Menu| m.rows().into_iter().filter(|r| *r != row).map(|r| m.label(r).1).collect::<Vec<_>>();
            let from = Menu::parent(page);
            (m.page, m.sel) = (from, at(from, Row::Open(page)));
            let none = m.label(Row::Open(page)).1;
            m.act(Do::Ok);
            assert_eq!((m.page, m.label(row).0.as_str(), m.label(row).1.as_str(), settings::ticked(list, hash)), (page, name, "on", true));
            let was = others(&m);
            m.sel = at(page, row);
            for (what, on) in [(Do::Ok, false), (Do::Left, true), (Do::Right, false), (Do::Default, true), (Do::Ok, false)] {
                m.dirty = false;
                m.act(what);
                assert_eq!((settings::ticked(list, hash), m.label(row).1.as_str(), m.dirty), (on, if on { "on" } else { "off" }, true));
            }
            assert_eq!(others(&m), was);
            m.act(Do::Back);
            assert_eq!((m.page, m.sel), (from, at(from, Row::Open(page))));
            // (Among the extras it is said that the missions' weathers come.)
            assert_eq!((none.as_str(), m.label(Row::Open(page)).1.as_str()), if page == Page::Extras { ("1 on", "1 on") } else { ("", "1 set") });
        }
        assert_eq!([Missions, SnowKinds, SnowMissions].map(settings::off_count), [1, 2, 1]);
        // The weather flow has none of the missions' weathers: neither the list nor a way to switch them on.
        settings::choose(s::FLOW, 1);
        settings::choose(s::MISSIONS, 0);
        m.go(Page::Extras);
        assert_eq!(m.rows(), [s::BLOOD, s::MISSIONS].map(Row::Choice));
        m.sel = 1;
        m.act(Do::Ok);
        assert!(!settings::mission_weathers() && m.said.starts_with("Weather flow has no mission weathers."));
        // Before the world is loaded the lists are empty, and are not opened.
        settings::set_missions(Vec::new());
        settings::set_snow_kinds(Vec::new());
        for page in [Page::SnowDry, Page::SnowRain, Page::SnowMissions] {
            let from = Menu::parent(page);
            (m.page, m.sel) = (from, at(from, Row::Open(page)));
            m.act(Do::Ok);
            assert_eq!((m.page, m.said), (from, "The list comes once the world is loaded."));
        }
    }

    /// Which weathers come in which season: from the seasons over one of them to each kind.
    #[test]
    fn each_season_has_a_page_of_its_weathers() {
        let (_held, _) = updated();
        let [rain, storm, hurricane] = [0x54A6_9840, 0x7C1C_4A13, settings::HURRICANE_KIND];
        settings::set_kinds(vec![(rain, Some("Rain")), (storm, Some("Thunderstorm")), (hurricane, Some("Hurricane")), (0xABCD, Some("Fair"))]);
        // (No season has the hurricane by itself: it comes by its own option, and is on the pages all the same.)
        settings::set_seasons_own([vec![rain], vec![rain], vec![rain, storm], vec![rain, storm]]);
        let mut m = at_top();
        let label = |m: &Menu, row| { let l = m.label(row); (l.0, l.1, l.3) };
        let shows = |m: &Menu, row| { let l = m.label(row); (l.1, l.3) };
        m.act(Do::Ok);
        m.sel = at(Page::SeasonsFirst, Row::Open(Page::SeasonSettings));
        m.act(Do::Ok);
        m.sel = at(Page::SeasonSettings, Row::Open(Page::Weathers));
        assert_eq!(label(&m, Row::Open(Page::Weathers)), ("Weathers of each season".into(), String::new(), false));
        m.act(Do::Ok);
        let seasons = [Page::InWinter, Page::InSpring, Page::InSummer, Page::InAutumn].map(Row::Open);
        assert_eq!((m.page, m.rows()), (Page::Weathers, [&[Row::Choice(s::WEATHERS_FROM)][..], &seasons].concat()));
        // No kind that no season has ("Fair"). At first each has its own, all on, and hurricanes only in summer and autumn.
        assert_eq!(seasons.map(|r| m.label(r).1), ["1 of 1 on", "1 of 1 on", "3 of 3 on", "3 of 3 on"]);
        // With those of every season there are all in each, and all are on, hurricanes in winter too.
        assert_eq!(m.sel, 0);
        m.act(Do::Right);
        assert_eq!((settings::every_season(), seasons.map(|r| m.label(r).1)), (true, ["3 of 3 on"; 4].map(str::to_owned)));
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
        assert_eq!((shows(&m, seasons[0]), settings::let_season_come(1, false) && settings::let_season_come(2, false)), (("off".into(), true), true));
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
        assert_eq!((settings::every_season(), m.label(seasons[0]).1), (false, "1 of 1 on".into()));
        m.go(Page::InWinter);
        m.sel = 2;
        m.act(Do::Ok);
        assert_eq!((m.said, m.label(storms).1, m.label(hurricanes).1), ("The game has none in this season. For it, set Weathers from to every season.", "-".into(), "-".into()));
        settings::step(s::HURRICANES, 1);
        assert_eq!([rains, storms, hurricanes].map(|r| m.label(r).1), ["on", "-", "on"]);
        settings::step(s::HURRICANES, -2);
        m.sel = 3;
        m.act(Do::Ok);
        assert_eq!((m.said, m.label(hurricanes).1), ("Hurricanes are off. Turn them on in Weather, Weather chances.", "-".into()));
        m.act(Do::Back);
        m.act(Do::Back);
        assert_eq!((m.page, m.sel), (Page::SeasonSettings, at(Page::SeasonSettings, Row::Open(Page::Weathers))));
    }

    /// Snow by its own name in the line below the title, with the weather's behind it.
    #[test]
    fn the_weather_now_is_named() {
        let (_held, _) = updated();
        for now in [
            "Rain",
            "heavy snow (Rain)",
            "Overcast -> light snow (Drizzle) 45%",
            "blizzard (held: Thunderstorm)",
            "heavy snow (Rain) -> blizzard (Thunder) 7% (held: Fog)",
        ] {
            assert_eq!(weather_now(now), now);
        }
    }

    /// Below the title: the weather with what comes next, and the season with the game's time, the PC's, both or none.
    #[test]
    fn the_weather_and_the_season_are_told() {
        let (_held, mut m) = updated();
        let mut tells = || m.view().status;
        let parts = |now: &[&str], when: &[&str]| [now, when].map(|all| all.iter().map(|&t| t.to_owned()).collect::<Vec<_>>());
        assert_eq!(tells(), parts(&["Weather: waiting for the world"], &[]));
        settings::set_world_line("Weather: waiting for the world (load a save)".into());
        assert_eq!(tells()[0], ["Weather: waiting for the world"]);
        settings::set_world_line("Weather: light snow (Drizzle)   Season: Winter 1   Time: 10:30".into());
        assert_eq!(tells(), parts(&["Light snow (Drizzle)"], &["Winter 1", "10:30"]));
        settings::set_world_line("Weather: Sunny -> Thunderstorm 45%   Season: Spring 1   Time: 10:30\nDynamic Weather & Seasons   Hurricane!".into());
        settings::set_next_season(Some(5));
        assert_eq!(tells(), parts(&["Sunny \u{2192} Thunderstorm 45%", "Next: Summer 2 (waits)", "Hurricane!"], &["Spring 1", "10:30"]));
        settings::set_next_season(None);
        // The line is broken where it gets too long.
        settings::set_world_line("Weather: Thunder & lightning -> Scattered clouds 45% (held: Hurricane)\nSeason: Autumn 1   Time: 01:05\nDynamic Weather & Seasons   Hurricanes on".into());
        assert_eq!(tells(), parts(&["Thunder & lightning \u{2192} Scattered clouds 45% (held: Hurricane)"], &["Autumn 1", "01:05"]));
        let is_time = |t: &str| t.len() == 5 && t.char_indices().all(|(i, c)| if i == 2 { c == ':' } else { c.is_ascii_digit() });
        for (clock, game) in [(2, ""), (3, "01:05 / ")] {
            settings::choose(s::CLOCK, clock);
            let [_, when] = tells();
            assert!(when.len() == 2 && when[0] == "Autumn 1" && when[1].strip_prefix(game).is_some_and(is_time), "{when:?}");
        }
        settings::choose(s::CLOCK, 0);
        assert_eq!(tells()[1], ["Autumn 1"]);
        settings::choose(s::CLOCK, 1);
        settings::choose(s::LANGUAGE, lang::CODES.iter().position(|c| *c == "ar").unwrap() as u8);
        assert!(tells()[0][0].contains(" \u{2190} "), "from right to left");
    }

    /// Why the mod does not run is said on every page, before anything else.
    #[test]
    fn a_problem_is_told_on_every_page() {
        let (_held, _) = updated();
        world();
        for problem in [Problem::Taken, Problem::OtherBuild, Problem::Failed] {
            set_problem(Some(problem));
            for page in pages(Page::Main) {
                let mut m = MENU.lock().unwrap();
                (m.page, m.sel) = (page, 0);
                assert_eq!(m.view().said, Some((why_not(problem, None), Tone::Warn)), "{page:?}");
            }
        }
        set_problem(None);
        assert!(MENU.lock().unwrap().problem.is_none());
        let taken = |by| why_not(Problem::Taken, by);
        assert!(taken(None).starts_with("Not running: another weather fix is on.|In the launcher,"));
        assert!(taken(Some("Other.ASI")).starts_with("Not running: Other.ASI already changes the weather.|Take that mod out,"));
        assert!(taken(Some("Launcher.exe")).starts_with("Not running: Launcher.exe already changes the weather.|In the launcher,"));
        assert!(taken(Some("AProgramWithAVeryLongNameIndeed.exe")).starts_with("Not running: AProgramWithAVeryLongNameIn... already"));
    }

    /// While the menu is closed the pictures are made that it opens with, and those of the sections: the first frame of each
    /// has all of them.
    #[test]
    fn the_pictures_are_there_as_the_menu_opens() {
        let (_held, _) = updated();
        WINDOW.set(Some((1280.0, 720.0)));
        let api = fake::api();
        // Where each picture is and how large. Which one it is cannot be seen from its file.
        let pictures = |m: &mut Menu, device| {
            fake::DRAWN.lock().unwrap().clear();
            panel::draw(&api, stand(m.page), device, &m.view());
            let all = fake::DRAWN.lock().unwrap();
            all.iter().filter(|l| l.starts_with('I')).map(|l| l.splitn(8, ' ').take(7).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>()
        };
        let mut views: Vec<Menu> = vec![at_top()];
        views.extend((0..SECTIONS.len()).map(|sel| Menu { sel, ..at_top() }));
        views.extend(SECTIONS.map(|section| Menu { page: section.0, ..at_top() }));
        AT_ONCE.set(true);
        let all: Vec<_> = views.iter_mut().map(|m| [Device::PlayStation, Device::Keyboard].map(|device| pictures(m, device))).collect();
        AT_ONCE.set(false);
        let mut m = CLOSED;
        (0..64 * 4 * SECTIONS.len()).for_each(|_| m.prepare(&api));
        crate::art::tests::settle();
        for (m, all) in views.iter_mut().zip(all) {
            for (device, all) in [Device::PlayStation, Device::Keyboard].into_iter().zip(all) {
                assert_eq!(pictures(m, device), all, "{:?} {} {device:?}", m.page, m.sel);
            }
        }
        // The first page comes with all of its own, too.
        settings::tests::first();
        (0..128).for_each(|_| m.prepare(&api));
        crate::art::tests::settle();
        let start = || Menu { page: Page::Start, ..at_top() };
        AT_ONCE.set(true);
        let all = pictures(&mut start(), Device::Xbox);
        AT_ONCE.set(false);
        assert_eq!(pictures(&mut start(), Device::Xbox), all);
        settings::not_first();
        assert!(all.len() > 10, "the light, seven parts of the tube, the title, the tube of the selected row and two keys: {}", all.len());
    }

    /// A frame of the script, from the pad to the picture.
    #[test]
    fn the_menu_is_drawn_while_it_is_open() {
        let (_held, _) = updated();
        AT_ONCE.set(true);
        WINDOW.set(Some((1920.0, 1080.0)));
        let api = fake::api();
        // How many texts there are.
        let shot = || {
            fake::DRAWN.lock().unwrap().clear();
            frame(&api);
            let all = fake::DRAWN.lock().unwrap();
            all.iter().filter(|l| l.starts_with('T')).count()
        };
        // What was pressed before is of other tests.
        pad::poll(&api);
        assert_eq!(shot(), 0);
        press(&[inputs::key(For::Menu).1]);
        assert!(shot() > 15);
        press(&[VK_RIGHT, VK_RETURN]);
        assert!(shot() > 15 && MENU.lock().unwrap().page == Page::WeatherFirst);
        press(&[inputs::key(For::Menu).1]);
        assert_eq!(shot(), 0);
    }
}
