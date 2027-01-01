//! The menu's choices: set by the menu on ViceHook's script thread, read by the
//! weather code on the title's own threads, kept in `DynamicWeatherSeasons.ini`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI8, AtomicI32, AtomicU8, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use crate::inputs::{self, For};
use crate::names::Group;

pub(crate) struct Choice {
    pub key: &'static str,
    pub label: &'static str,
    /// Empty where it goes by what is chosen ([`BY_VALUE`]).
    pub help: &'static str,
    pub choices: &'static [&'static str],
    pub default: u8,
}

const fn choice(key: &'static str, label: &'static str, choices: &'static [&'static str], default: u8, help: &'static str) -> Choice {
    Choice { key, label, help, choices, default }
}

const SWITCH: &[&str] = &["off", "on"];
/// How much snow lies, of what is some on all that does not stand upright.
const STRENGTHS: &[&str] = &["25%", "50%", "75%", "100%", "125%", "150%", "200%", "300%"];
/// How much of the weather is of a kind: the game's, or this part of it.
const SHARE: &[&str] = &["default", "0%", "10%", "25%", "50%", "75%", "100%"];
const SHARE_LESS: &[&str] = &["default", "less", "0%", "10%", "25%", "50%", "75%", "100%"];
/// How often in 100 a weather brings snow.
const SNOW_SHARE: &[&str] = &["0%", "5%", "10%", "15%", "25%", "35%", "50%", "75%", "100%"];
/// How far the bubble reaches.
const RADII: &[&str] = &["25 m", "50 m", "75 m", "100 m"];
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

/// Whether the menu glows, with the weather's sign beside its titles.
pub(crate) const PICTURE: usize = 14;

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
/// Tire tracks in the snow: off, or how far they show.
pub(crate) const TRACKS: usize = 29;
/// How long they stay, of all but the player.
pub(crate) const TRACKS_STAY: usize = 30;
/// From how far cars leave them.
pub(crate) const TRACKS_CARS: usize = 31;
/// How long they stay while snow falls.
pub(crate) const TRACKS_SNOWING: usize = 32;
/// People leave them too.
pub(crate) const FOOTPRINTS: usize = 33;
/// Vehicles that stood, explosions and fires.
pub(crate) const MARKS: usize = 34;
/// Snow on the paint of vehicles.
pub(crate) const SNOW_CARS: usize = 35;
/// Helicopters blow the snow away, and from how high.
pub(crate) const HELI: usize = 36;
pub(crate) const HELI_HIGH: usize = 37;
/// The heights of its choices (m).
pub(crate) const HELI_HIGHS: [f32; 6] = [6.0, 9.0, 12.0, 15.0, 20.0, 30.0];
/// The same as [`TRACKS_STAY`] and [`TRACKS_SNOWING`] for the player's own, which can be as those.
pub(crate) const YOUR_TRACKS_STAY: usize = 38;
pub(crate) const YOUR_TRACKS_SNOWING: usize = 39;
/// How far around snow is seen to fall.
pub(crate) const SNOW_FAR: usize = 40;
/// How much snow lies on trees, roofs and slopes, and how well it covers: elsewhere than in the city, which has [`SNOW_CITY`].
pub(crate) const SNOW_STRENGTH: usize = 41;
/// How many flakes fall.
pub(crate) const SNOW_AMOUNT: usize = 42;
/// How thick the snow is that flies off cars.
pub(crate) const POWDER: usize = 43;
/// What kind of snow falls: by the weather, or always the same.
pub(crate) const SNOW_TYPE: usize = 44;
/// Whether GitHub is asked for a newer version.
pub(crate) const CHECK_UPDATES: usize = 45;
/// How long the ground stays bare where nobody left a track: helicopters, fires, explosions.
pub(crate) const BARE_STAYS: usize = 46;
/// Falling snow and rain that look like blood: neither, the one, the other, both.
pub(crate) const BLOOD: usize = 47;
/// The bubble about the camera where all that is left in the snow stays longer: whether there is one, how far
/// it reaches and how long all stays in it, then the same while snow falls.
pub(crate) const BUBBLE: usize = 48;
pub(crate) const BUBBLE_RADIUS: usize = 49;
pub(crate) const BUBBLE_STAY: usize = 50;
pub(crate) const BUBBLE_RADIUS_SNOWING: usize = 51;
pub(crate) const BUBBLE_STAY_SNOWING: usize = 52;
/// How far around rain is seen to fall.
pub(crate) const RAIN_FAR: usize = 53;
/// The weather goes from one to the next along a map of the mod's own.
pub(crate) const FLOW: usize = 54;
/// Whether the menu's chances of rain, storms, fog and clouds count there too.
pub(crate) const FLOW_OVERRIDE: usize = 55;
/// No snow on what is under the sea.
pub(crate) const DRY_SEA: usize = 56;
/// Tires take no snow, however often they roll there; only those that spin do.
pub(crate) const NEVER_BARE: usize = 57;
/// How well rain is seen, near and far.
pub(crate) const RAIN_SEEN: usize = 58;
/// How fast rain falls.
pub(crate) const RAIN_QUICK: usize = 59;
/// How fast snow falls.
pub(crate) const SNOW_QUICK: usize = 60;
/// How long roads take to get wet in the rain, and to dry after it, by the game's clock ([`roads`]).
pub(crate) const ROADS_WET: usize = 61;
pub(crate) const ROADS_DRY: usize = 62;
/// The minutes of their choices. (The game's own road is dry in a quarter of an hour of the frames' time.)
const ROADS_WETS: [u16; 10] = [1, 2, 3, 5, 10, 15, 20, 30, 45, 60];
const ROADS_DRIES: [u16; 10] = [5, 10, 15, 20, 30, 45, 60, 90, 120, 180];
/// Whether the weather decides that instead, by how hard it rains and by the sky after it: from the defaults of these two.
pub(crate) const WET_BY_WEATHER: usize = 63;
pub(crate) const DRY_BY_WEATHER: usize = 64;
/// How fast the game goes on while the menu is open ([`crate::slow`]).
pub(crate) const MENU_SLOW: usize = 65;
/// Streets are worn by their traffic.
pub(crate) const RUTS: usize = 66;
/// What tracks bared is wet from the snow that melted there.
pub(crate) const WET_ASPHALT: usize = 67;
/// How fast the clock runs to the time of day that is chosen in the menu ([`crate::clock`]).
pub(crate) const CLOCK_SPEED: usize = 68;
/// How slippery the snow is to tyres ([`crate::snow`]).
pub(crate) const SNOW_GRIP: usize = 69;
/// How much snow wheels throw up ([`crate::snow`]).
pub(crate) const SNOW_FROM_WHEELS: usize = 70;
/// Hands leave prints on vehicles ([`crate::snow`]).
pub(crate) const HAND_PRINTS: usize = 71;
/// No snow lies below roofs, awnings and bridges ([`crate::snow`]).
pub(crate) const DRY_ROOFS: usize = 72;
/// The same as [`SNOW_STRENGTH`] in the city.
pub(crate) const SNOW_CITY: usize = 73;
/// How many cars still have summer tyres as winter begins ([`crate::snow`]). Only where snow is slippery ([`SNOW_GRIP`]).
pub(crate) const SUMMER_TIRES: usize = 74;
/// How often a weather of our own comes by itself ([`crate::wonders`]).
pub(crate) const RARE: usize = 75;
/// How tyres of the player's let go on snow ([`crate::snow`]). Only where snow is slippery ([`SNOW_GRIP`]).
pub(crate) const TIRE_FEEL: usize = 76;
/// Whether the rare weathers come only in the seasons they fit ([`rare_in_any_season`]).
pub(crate) const RARE_SEASONS: usize = 77;
/// The same as numbers.
pub(crate) const FROM_WHEELS: [f32; 8] = [0.0, 0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0];

pub(crate) const CHOICES: [Choice; 78] = [
    choice("season_mode", "Season mode", &["vanilla seasons", "florida overhaul", "random seasons"], 1,
        ""),
    choice("season_length", "Season length", &["1 day", "2 days", "3 days", "5 days", "7 days"], 1,
        "In-game days until a new season. It is picked at 06:00 and comes at night, in a sleep or on a load."),
    choice("rain_chance", "Rainy season chance",
        &["default", "0%", "10%", "20%", "30%", "40%", "50%", "60%", "70%", "80%", "90%", "100%"], 0,
        "How likely the next season is a rainy one, Summer 2 or Autumn 1. 0%: only Winter 1 to Spring 1 come. A % in Season chances goes first."),
    choice("rain_length", "Rain length", &["x1", "x1.5", "x2", "x3"], 0, "Makes every rain last this many times longer."),
    choice("hurricanes", "Hurricanes", &["off", "rare", "10%", "25%", "50%", "75%", "100%"], 1,
        "Rare: now and then, most in Autumn 1. %: the chance each day. Per season: see Weathers of each season."),
    choice("fog", "Fog", SHARE_LESS, 0, "How much of the time is foggy. Default: unchanged. Less: about half. Over 100% in all, each gets less."),
    choice("clouds", "Cloudy", SHARE_LESS, 0, "How much of the time is cloudy. Default: unchanged. Less: about half. Over 100% in all, each gets less."),
    choice("rain_where", "Rain % applies in", &["all seasons", "rainy seasons only"], 0,
        "Where the Rain % above counts. Rainy seasons: Summer 2 and Autumn 1. The others keep their own rain."),
    choice("day_length", "Day length", TIMES, 2, "How long the day (06:00 to 20:00) lasts. 50%: half as long. 200%: twice as long."),
    choice("night_length", "Night length", TIMES, 2, "How long the night (20:00 to 06:00) lasts. 50%: half as long. 200%: twice as long."),
    choice("rain_fix", "Rain fix", SWITCH, 1, "On: rain falls in every wet weather, and gets stronger and weaker. Off: only where the game or your launcher has it. With this on, turn your launcher's Rain Fix off."),
    choice("menu_size", "Size", &["70%", "80%", "90%", "100%", "110%", "120%", "130%"], 3, "How big this menu is."),
    choice("menu_place", "Place", &["top left", "bottom left", "middle", "top right", "bottom right"], 4, "Where this menu is on the screen."),
    choice("menu_opacity", "Background", &["40%", "60%", "75%", "90%", "100%"], 3, "How solid the menu's background is."),
    choice("menu_picture", "Neon lights", SWITCH, 1, "On: this menu glows like a neon sign. Off: only thin, plain lines, which is lighter for slow PCs."),
    choice("rain", "Rain", SHARE, 0, "How much of the time it rains. Default: unchanged. Over 100% in all, each gets less."),
    choice("storms", "Thunderstorms", SHARE, 0, "How much of the time there are storms. Default: unchanged. Over 100% in all, each gets less."),
    choice("menu_language", "Language", crate::lang::CODES, 0, "The menu's language. Auto: the language of Windows."),
    choice("new_season_after", "New season after", &["restart", "every load", "its days only"], 2, ""),
    choice("menu_clock", "Clock", &["off", "game", "real life", "both"], 1, "The clock at the top of this menu: the game's time, your PC's, or both."),
    choice("dry_season_rain", "Dry season rain", &["0%", "50%", "100%", "150%", "200%", "300%"], 2,
        "Rain outside the two rainy seasons. 100%: winter 5%, spring 7-10%, Summer 1 15% of the time."),
    choice("falling_snow", "Snow", &["off", "winter only", "every season"], 0,
        "When snow can fall. Winter only: in Winter 1 and Winter 2."),
    choice("snow_in_dry_weather", "Snow in dry weather", SNOW_SHARE, 0, "How often a dry or cloudy weather brings snow. 0%: never."),
    choice("snow_instead_of_rain", "Snow instead of rain", SNOW_SHARE, 8,
        "How often a rain is snow instead: no rain falls or sounds, only drops stay on the ground."),
    choice("white_christmas", "White Christmas", SWITCH, 0, "Snow all day on 24, 25 and 26 December by your PC's date, in every weather and also with Snow off."),
    choice("snow_in_missions", "Snow in missions", SWITCH, 0, "On: missions and cutscenes with a weather of their own get snow too. Off: they stay as they are."),
    choice("weathers_from", "Weathers from", &["their season", "every season"], 0,
        "Their season: each season has the weathers the game gives it. Every season: storms in winter too."),
    choice("mission_weathers", "Mission weathers", SWITCH, 0, "On: weathers made for missions come in free roam too. Switch each one on or off below."),
    choice("snow_on_the_ground", "Snow on the ground", SWITCH, 1,
        "White ground for the whole snow season, not only in snowfall."),
    choice("tire_tracks", "Tire tracks", &["off", "low", "normal", "high", "ultra"], 2,
        "Wheels leave tracks in snow. You see them about 100, 150, 200 or 300 m far. Memory: 40, 65, 100 or 200 MB."),
    choice("tire_tracks_stay", "Others' tracks stay", &["15 seconds", "30 seconds", "1 minute", "2 minutes", "5 minutes"], 0,
        "How long the tracks of others stay, while no snow falls. Close to you, Bubble can keep them longer. Shorter is lighter for slow PCs."),
    choice("tire_tracks_bubble", "Cars leave tracks", &["100 m", "200 m", "300 m", "500 m", "700 m"], 1,
        "Cars this close to you leave tracks. Less is lighter for slow PCs."),
    choice("tire_tracks_snowing", "Others' tracks, snowing", &["5 seconds", "10 seconds", "15 seconds", "30 seconds", "1 minute", "2 minutes", "5 minutes"], 1,
        "How long the tracks of others stay, while snow falls. Close to you, Bubble can keep them longer."),
    choice("footprints", "Footprints", SWITCH, 1, "You, people and animals leave footprints, and marks where they lie. Sidewalks also get some by Worn streets."),
    choice("other_marks", "Other marks", SWITCH, 1, "Bare ground where cars were parked or slid on their roof, and where it burned."),
    choice("snow_on_cars", "Snow on cars", SWITCH, 1, "Parked cars are as white as the ground, others get snow as it falls. Driving blows it off. Without tire tracks all cars are alike."),
    choice("helicopter_wind", "Helicopter wind", SWITCH, 1, "Low helicopters blow the snow away."),
    choice("helicopter_height", "Wind height", &["6 m", "9 m", "12 m", "15 m", "20 m", "30 m"], 2,
        "How low a helicopter must be to blow snow away. The lower it is, the stronger it blows."),
    choice("your_tracks_stay", "Your tracks stay", &["as others", "15 seconds", "30 seconds", "1 minute", "2 minutes", "5 minutes", "10 minutes"], 0,
        "How long your own tracks stay, while no snow falls. As others: see Others' tracks stay. Close to you, Bubble can keep them longer."),
    choice("your_tracks_snowing", "Your tracks, snowing",
        &["as others", "5 seconds", "10 seconds", "15 seconds", "30 seconds", "1 minute", "2 minutes", "5 minutes", "10 minutes"], 0,
        "How long your own tracks stay, while snow falls. As others: see Others' tracks, snowing. Close to you, Bubble can keep them longer."),
    choice("snowfall_distance", "Snowfall distance", &["27 m", "43 m", "54 m", "68 m", "86 m", "108 m"], 4,
        "How far around you snow is seen to fall. Less is lighter for slow PCs. More may need a restart."),
    choice("snow_strength", "Snow elsewhere", STRENGTHS, 2, "How much snow lies outside the city. The more, the whiter trees, fields and slopes get."),
    choice("snowfall_amount", "Snowfall amount", &["less", "normal", "more", "most"], 1,
        "How many flakes fall. Fewer is lighter for slow PCs. More may reach less far until a restart."),
    choice("snow_off_cars", "Snow blown off cars", &["off", "2%", "3%", "5%", "10%", "15%", "20%"], 3,
        "How much snow flies off cars as they drive. The less snow is left on them, the less flies off."),
    choice("snowfall_type", "Snowfall type", &["auto", "light snow", "heavy snow", "blizzard", "blizzard 2", "ground blizzard", "sleet"], 0,
        "Auto: by the weather. Drizzle: light snow. Rain: heavy snow. Storm: blizzard. Hurricane: blizzard 2."),
    choice("check_updates", "Check for updates", &["off", "on"], 1,
        "Asks GitHub once at each start if a newer version is out. Nothing is downloaded."),
    choice("bare_ground_stays", "Bare ground stays", &["30 seconds", "1 minute", "2 minutes", "5 minutes", "10 minutes"], 1,
        "How long ground stays bare that a helicopter, a fire or an explosion cleared of snow. Close to you, Bubble can keep it longer."),
    choice("blood", "Blood", &["off", "snowfall", "rain", "snowfall and rain"], 0,
        "Falling snow or rain turns blood red, with rain the puddles too. Snow on the ground stays white."),
    choice("tracks_bubble", "Bubble", SWITCH, 1, "Tracks, footprints and bare ground close to you stay longer than elsewhere."),
    choice("bubble_radius", "Radius", RADII, 1, "How far around you tracks stay longer, while no snow falls."),
    choice("bubble_stay", "Tracks stay", &["5 min", "10 min", "20 min", "30 min", "until you leave"], 4, "How long tracks close to you stay, while no snow falls. Where they stay longer anyway, that counts."),
    choice("bubble_radius_snowing", "Radius in snowfall", RADII, 1, "How far around you tracks stay longer, while snow falls."),
    choice("bubble_stay_snowing", "Tracks stay in snowfall", &["1 min", "2 min", "5 min", "10 min", "until you leave"], 2, "How long tracks close to you stay, while snow falls. Where they stay longer anyway, that counts."),
    choice("rain_distance", "Rain distance", &["20 m", "40 m", "60 m", "90 m"], 2,
        "How far around you rain falls."),
    choice("weather_flow", "Weather flow", &["off", "natural", "eventful"], 2,
        ""),
    choice("weather_flow_override", "Your own chances", SWITCH, 0,
        "On: you set how much rain, storms, fog and clouds there are. Off: Weather flow does."),
    choice("no_snow_under_sea", "No snow under the sea", SWITCH, 0, "On: no snow on the bottom of the sea near you."),
    choice("tracks_never_bare", "Tracks stay snowy", SWITCH, 1, "On: tires only press the snow, however often they pass. Off: passing more than once clears it. Worn streets can clear busy streets either way."),
    choice("rain_visibility", "Rain visibility", &["low", "normal", "high", "ultra"], 1,
        "How well you see the rain, near and far. Low: as the game has it."),
    choice("rain_speed", "Rain speed", &["50%", "60%", "70%", "80%", "90%", "100%", "110%", "120%", "135%", "150%"], 1,
        "How fast the rain falls. 100%: near you as fast as in the game."),
    choice("snowfall_speed", "Snowfall speed", &["10%", "15%", "20%", "25%", "30%", "40%", "50%", "60%", "70%", "80%", "90%", "100%"], 6,
        "How fast the snow falls and how fast the wind carries it. 100%: about as the game has it."),
    choice("roads_wet_in", "Roads get wet in", &["1 min", "2 min", "3 min", "5 min", "10 min", "15 min", "20 min", "30 min", "45 min", "1 hour"], 3,
        "In-game time until a rain has made the roads all wet, the same in every rain. Puddles take 2.5 times as long to fill."),
    choice("roads_dry_in", "Roads dry in", &["5 min", "10 min", "15 min", "20 min", "30 min", "45 min", "1 hour", "1.5 hours", "2 hours", "3 hours"], 4,
        "In-game time until roads are dry after rain, the same in every weather and in a sleep. Puddles take 2.5 times as long."),
    choice("wetting_by_weather", "Wetting by weather", SWITCH, 1,
        "On: roads are wet after 5 in-game minutes of rain, 3 in heavy rain and storms, 15 in showers. Off: always after the time below."),
    choice("drying_by_weather", "Drying by weather", SWITCH, 1,
        "On: roads are dry after 30 in-game minutes in the sun, and up to an hour under clouds and at night. Off: always after the time below."),
    choice("menu_slow_motion", "Slow motion", &["off", "75% speed", "50% speed", "25% speed", "10% speed"], 4,
        "How fast the game goes on while this menu is open. Rain and snow in weather previews still fall at normal speed."),
    choice("worn_streets", "Worn streets", &["off", "packed snow", "bare asphalt"], 2, ""),
    choice("wet_asphalt", "Wet asphalt and slush", SWITCH, 1, "On: ground that is cleared of snow is dark and wet, and beside busy streets the snow is gray slush. Off: the ground is dry and the snow stays white."),
    choice("time_transition", "Transition speed", &["instant", "fast", "normal", "slow", "very slow"], 2, ""),
    choice("snow_grip", "Slippery snow", &["off", "light", "medium", "icy"], 1,
        "Tires hold less on snow. Fresh snow slows you down but stops a slide, packed snow is slicker, and in worn lanes they hold nearly as usual. Off-road tires hold better. Other drivers brake earlier and take bends slower."),
    choice("snow_from_wheels", "Snow from wheels", &["off", "25%", "50%", "75%", "100%", "150%", "200%", "300%"], 4,
        "How much snow flies up behind wheels. In deep snow it is a lot, on roads only a little, and in slush hardly any."),
    choice("hand_prints", "Show hand prints", SWITCH, 0, "Hands leave prints in the snow on cars you climb, each finger where it lay."),
    choice("dry_under_roofs", "Dry under roofs", SWITCH, 1, "On: no snow lies under roofs, awnings and bridges."),
    choice("snow_strength_city", "Snow in the city", STRENGTHS, 2, "How much snow lies in the city. From 150% on walls turn white, too."),
    choice("summer_tires", "Cars on summer tires", &["off", "few", "many"], 1,
        "Winter surprises some drivers: a few cars still have summer tires and slide on snow, fewer each day. Not in missions or while the police are after you."),
    choice("rare_weather", "They come by themselves", &["off", "rarely", "sometimes", "often"], 0,
        "How often one of them comes by itself, each at its own time of day. Rarely: about every 3 hours you play."),
    choice("snow_handling", "Snow handling", &["soft", "precise"], 0,
        "Soft: tires answer late and let go little by little. Precise: they answer at once, and in deep snow they hold best while they slide."),
    choice("rare_seasons", "When they come", &["fitting seasons", "any season"], 0,
        "Fitting seasons: northern lights in winter, dust from the Sahara in summer, and so on. Any season: all of them all year. Either way each comes only out of weather it goes with."),
];

/// The help of those that say what the one chosen now does.
const BY_VALUE: [(usize, &[&str]); 5] = [
    (MODE, &[
        "The story changes the season, as in the game. The weather still changes by itself.",
        "This mod brings a new season every few days, mostly a neighbouring one. It can rain in all of them.",
        "This mod brings a new season every few days, any of the eight.",
    ]),
    (FLOW, &[
        "The weather follows the game's own schedule. Weather chances can change it.",
        "Weather as in Florida: calm winters, and showers that grow into storms on rainy season afternoons.",
        "Something happens between any two clear skies: rain, a storm, fog or wind.",
    ]),
    (AFTER, &[
        "Each start of the game brings a new season, and so does the end of its days.",
        "Each load of a save brings a new season, and so does the end of its days.",
        "A season lasts all its days, also when you restart the game or load a save.",
    ]),
    (RUTS, &[
        "The snow is whole wherever nobody left tracks near you.",
        "Cars pack the snow on busy streets and people leave footprints on sidewalks. Snow at night covers both again.",
        "Cars wear busy streets down to the asphalt and people leave footprints on sidewalks. Snow at night covers both again.",
    ]),
    (CLOCK_SPEED, &[
        "The time of day you choose is there at once.",
        "The clock runs to the time of day you choose, an hour in half a second.",
        "The clock runs to the time of day you choose, an hour in 2 seconds. Close the menu to watch the sky.",
        "The clock runs to the time of day you choose, an hour in 5 seconds. Close the menu to watch the sky.",
        "The clock runs to the time of day you choose, an hour in 10 seconds. Close the menu to watch the sky.",
    ]),
];

/// The help of choice `i` as it is set now.
pub(crate) fn help(i: usize) -> &'static str {
    let by_value = BY_VALUE.iter().find(|b| b.0 == i).and_then(|b| b.1.get(usize::from(value(i))));
    by_value.copied().unwrap_or(CHOICES[i].help)
}

static VALUES: [AtomicU8; CHOICES.len()] = {
    let mut v = [const { AtomicU8::new(0) }; CHOICES.len()];
    let mut i = 0;
    while i < CHOICES.len() {
        v[i] = AtomicU8::new(CHOICES[i].default);
        i += 1;
    }
    v
};

// ---- New and changed, for whoever comes from an older version -------------

/// A choice marked in the menu until it is looked at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mark {
    New,
    /// Its default (or what its choices mean) changed: an older ini keeps the old value.
    Changed,
}

/// What each release added or changed against the one before (0.9.0 against
/// 0.8.3), oldest first. An ini written by an older version than the release
/// shows the mark; a first start shows none.
const RELEASES: [(usize, Mark, &str); 55] = [
    (FLOW, Mark::New, "0.9.0"),
    (FLOW_OVERRIDE, Mark::New, "0.9.0"),
    (RAIN_FAR, Mark::New, "0.9.0"),
    (SNOW_STRENGTH, Mark::New, "0.9.0"),
    (BLOOD, Mark::New, "0.9.0"),
    (SNOW_FAR, Mark::New, "0.9.0"),
    (SNOW_AMOUNT, Mark::New, "0.9.0"),
    (TRACKS, Mark::New, "0.9.0"),
    (YOUR_TRACKS_STAY, Mark::New, "0.9.0"),
    (YOUR_TRACKS_SNOWING, Mark::New, "0.9.0"),
    (TRACKS_STAY, Mark::New, "0.9.0"),
    (TRACKS_SNOWING, Mark::New, "0.9.0"),
    (TRACKS_CARS, Mark::New, "0.9.0"),
    (NEVER_BARE, Mark::New, "0.9.0"),
    (FOOTPRINTS, Mark::New, "0.9.0"),
    (MARKS, Mark::New, "0.9.0"),
    (DRY_SEA, Mark::New, "0.9.0"),
    (HELI, Mark::New, "0.9.0"),
    (HELI_HIGH, Mark::New, "0.9.0"),
    (BARE_STAYS, Mark::New, "0.9.0"),
    (BUBBLE, Mark::New, "0.9.0"),
    (BUBBLE_RADIUS, Mark::New, "0.9.0"),
    (BUBBLE_STAY, Mark::New, "0.9.0"),
    (BUBBLE_RADIUS_SNOWING, Mark::New, "0.9.0"),
    (BUBBLE_STAY_SNOWING, Mark::New, "0.9.0"),
    (SNOW_CARS, Mark::New, "0.9.0"),
    (POWDER, Mark::New, "0.9.0"),
    (CHECK_UPDATES, Mark::New, "0.9.0"),
    (RAIN_SEEN, Mark::New, "0.9.1"),
    (RAIN_QUICK, Mark::New, "0.9.1"),
    (RAIN_FAR, Mark::Changed, "0.9.1"),
    (SNOW_FAR, Mark::Changed, "0.9.1"),
    (SNOW_QUICK, Mark::New, "0.9.2"),
    (WEATHERS_FROM, Mark::New, "0.9.2"),
    (ROADS_WET, Mark::New, "0.9.2"),
    (ROADS_DRY, Mark::New, "0.9.2"),
    (WET_BY_WEATHER, Mark::New, "0.9.2"),
    (DRY_BY_WEATHER, Mark::New, "0.9.2"),
    (TRACKS, Mark::Changed, "0.9.2"),
    (POWDER, Mark::Changed, "0.9.5"),
    (SNOW_STRENGTH, Mark::Changed, "0.9.6"),
    (MENU_SLOW, Mark::New, "0.9.5"),
    (PICTURE, Mark::New, "0.9.5"),
    (RUTS, Mark::New, "0.9.6"),
    (WET_ASPHALT, Mark::New, "0.9.6"),
    (CLOCK_SPEED, Mark::New, "0.9.6"),
    (SNOW_GRIP, Mark::New, "0.9.6"),
    (SNOW_FROM_WHEELS, Mark::New, "0.9.6"),
    (HAND_PRINTS, Mark::New, "0.9.6"),
    (DRY_ROOFS, Mark::New, "0.9.6"),
    (SNOW_CITY, Mark::New, "0.9.6"),
    (SUMMER_TIRES, Mark::New, "0.9.6"),
    (RARE, Mark::New, "0.9.6"),
    (TIRE_FEEL, Mark::New, "0.9.6"),
    (RARE_SEASONS, Mark::New, "0.9.6"),
];

const SEEN: u8 = 0;
const UNSEEN: u8 = 1;
/// Looked at, but still selected: the menu shows its mark, the ini has it as seen.
const LOOKED: u8 = 2;
static LEFT: [AtomicU8; CHOICES.len()] = [const { AtomicU8::new(SEEN) }; CHOICES.len()];
/// Which of them are marked as changed. The others are new.
static CHANGED: [AtomicBool; CHOICES.len()] = [const { AtomicBool::new(false) }; CHOICES.len()];

/// What `i` is marked as, seen or not.
pub(crate) fn marked(i: usize) -> Option<Mark> {
    #[cfg(test)]
    if tests::ALL.get().is_some() {
        return tests::ALL.get();
    }
    RELEASES.iter().any(|m| m.0 == i).then(|| if CHANGED[i].load(Relaxed) { Mark::Changed } else { Mark::New })
}

/// Its mark while it is not seen yet.
pub(crate) fn mark(i: usize) -> Option<Mark> {
    if LEFT[i].load(Relaxed) == SEEN { None } else { marked(i) }
}

/// Looked at in the menu and left: whether it had its mark until now.
pub(crate) fn see(i: usize) -> bool {
    LEFT[i].swap(SEEN, Relaxed) != SEEN
}

/// Looked at in the menu, but not left yet: whether that is new to the ini.
pub(crate) fn look(i: usize) -> bool {
    LEFT[i].compare_exchange(UNSEEN, LOOKED, Relaxed, Relaxed).is_ok()
}

/// What an ini says of the version that wrote it.
#[derive(Default, PartialEq, Debug)]
struct Wrote {
    /// None: before 0.9.0, which wrote none.
    version: Option<[u32; 3]>,
    unseen: Vec<(usize, Mark)>,
}

fn wrote(text: &str) -> Wrote {
    let mut out = Wrote::default();
    for (key, val) in text.lines().filter_map(|l| l.split_once('=')) {
        match key.trim() {
            "version" => out.version = version(val.trim()),
            "unseen" => {
                let one = |k: &str| {
                    let (key, mark) = k.strip_suffix('*').map_or((k, Mark::New), |k| (k, Mark::Changed));
                    Some((CHOICES.iter().position(|c| c.key == key)?, mark))
                };
                out.unseen = val.split(',').filter_map(|k| one(k.trim())).collect();
            }
            _ => {}
        }
    }
    out
}

/// "1.2.3", "v1.2" or "1": the numbers, missing ones 0. Nothing after them ("-rc1").
pub(crate) fn version(tag: &str) -> Option<[u32; 3]> {
    let tag = tag.strip_prefix(['v', 'V']).unwrap_or(tag);
    let mut out = [0; 3];
    let mut parts = tag.split('.');
    for slot in &mut out {
        match parts.next() {
            Some(p) if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) => *slot = p.parse().ok()?,
            Some(_) => return None,
            None => break,
        }
    }
    parts.next().is_none().then_some(out)
}

/// Which marks are to be seen. No ini: none, it is a first start. An ini: those of
/// releases newer than the version that wrote it, and those it keeps as unseen.
/// What is new to it is not marked as changed, whatever it was in between.
fn pending(wrote: Option<&Wrote>) {
    for (i, (left, changed)) in LEFT.iter().zip(&CHANGED).enumerate() {
        let mark = wrote.filter(|_| RELEASES.iter().any(|m| m.0 == i)).and_then(|w| {
            let newer = |is: &Mark| RELEASES.iter().any(|(m, mark, since)| *m == i && mark == is && version(since) > Some(w.version.unwrap_or_default()));
            [Mark::New, Mark::Changed].into_iter().find(newer).or_else(|| w.unseen.iter().find(|u| u.0 == i).map(|u| u.1))
        });
        changed.store(mark == Some(Mark::Changed), Relaxed);
        left.store(if mark.is_some() { UNSEEN } else { SEEN }, Relaxed);
    }
}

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
/// The menu was never opened since the mod was installed: no settings yet at this start, or [`NEVER_OPENED`] in them.
static FIRST: AtomicBool = AtomicBool::new(false);
const NEVER_OPENED: &str = "menu_opened = no";
/// The mission weathers switched off (their own name hashes), kept in the ini.
static MISSIONS_OFF: Mutex<Vec<u32>> = Mutex::new(Vec::new());
/// The kinds of weather that never bring snow (their hashes), kept in the ini.
static SNOW_KINDS_OFF: Mutex<Vec<u32>> = Mutex::new(Vec::new());
/// The mission weathers that never have snow (own name hashes), kept in the ini.
static SNOW_MISSIONS_OFF: Mutex<Vec<u32>> = Mutex::new(Vec::new());
static RARE_OFF: Mutex<Vec<u32>> = Mutex::new(Vec::new());
/// The kinds of weather switched on and off for winter, spring, summer and autumn (their hashes), where that is not as
/// at first ([`at_first`]). Kept in the ini.
static SEASON_ON: [Mutex<Vec<u32>>; 4] = [const { Mutex::new(Vec::new()) }; 4];
static SEASON_OFF_KINDS: [Mutex<Vec<u32>>; 4] = [const { Mutex::new(Vec::new()) }; 4];
/// The kinds of weather the game itself has in each of these.
static SEASONS_OWN: Mutex<[Vec<u32>; 4]> = Mutex::new([const { Vec::new() }; 4]);
/// The kinds of weather for the snow lists: hash, name, wet.
static SNOW_KINDS: Mutex<Vec<(u32, String, bool)>> = Mutex::new(Vec::new());
/// The weather type the preview holds (-1: none). Not kept.
static PREVIEW_TYPE: AtomicI32 = AtomicI32::new(-1);
/// Every weather type with its name and what it is for, for the preview.
static TYPE_NAMES: Mutex<Vec<(usize, String, Group)>> = Mutex::new(Vec::new());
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
    // (A rare weather that came by itself is no choice of the menu's: that one goes by itself.)
    if !crate::wonders::came_by_itself() {
        crate::wonders::stop();
    }
    for (_, t) in LIST_KEYS {
        lock(list(t)).clear();
    }
    for of in [For::Menu, For::Slow] {
        let (key, pad) = inputs::defaults(of);
        (inputs::set_key(of, key), inputs::set_pad(of, pad)).0;
    }
}

/// The menu's size, as a factor.
pub(crate) fn menu_size() -> f32 {
    0.7 + 0.1 * f32::from(value(SIZE))
}

/// The menu background's alpha, 0 to 255.
pub(crate) fn menu_alpha() -> u32 {
    [102, 153, 191, 230, 255][usize::from(value(OPACITY)).min(4)]
}

/// Chooses one of its choices by its place.
pub(crate) fn choose(i: usize, to: u8) {
    VALUES[i].store(to.min(CHOICES[i].choices.len() as u8 - 1), Relaxed);
}

/// The menu's slow motion goes off, or on again as slow as it was last ([`MENU_SLOW`]).
pub(crate) fn toggle_slow() {
    static LAST: AtomicU8 = AtomicU8::new(0);
    let is = value(MENU_SLOW);
    if is != 0 {
        LAST.store(is, Relaxed);
        return choose(MENU_SLOW, 0);
    }
    let last = LAST.load(Relaxed);
    choose(MENU_SLOW, if last != 0 { last } else { CHOICES[MENU_SLOW].default });
}

pub(crate) fn step(i: usize, by: i32) {
    if i == LANGUAGE {
        choose(i, crate::lang::next_language(value(i), by));
        return;
    }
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

pub(crate) fn rare_in_any_season() -> bool {
    value(RARE_SEASONS) != 0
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

/// How the weather goes along the mod's own map ([`FLOW`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FlowStyle {
    /// Florida's day.
    Natural,
    /// Between two clear skies there is always rain, a storm, fog or wind.
    Eventful,
}

pub(crate) fn weather_flow() -> Option<FlowStyle> {
    [None, Some(FlowStyle::Natural), Some(FlowStyle::Eventful)][usize::from(value(FLOW)).min(2)]
}

/// Whether the weather is the flow's alone: the menu's chances count for nothing then.
pub(crate) fn flow_decides() -> bool {
    weather_flow().is_some() && value(FLOW_OVERRIDE) == 0
}

/// What the flow is to have of [`weather_types`] and [`rain_length`].
pub(crate) fn flow_types() -> (Types, f32) {
    let all = weather_types();
    if flow_decides() { (Types { florida: all.florida, ..Types::default() }, 1.0) } else { (all, rain_length()) }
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

/// How long roads take to get wet in the rain, and to dry after it (the clock's seconds): as chosen, or where the weather
/// decides ([`roads_by_weather`]) by default, for an ordinary rain and for a clear sky by day.
pub(crate) fn roads() -> [f32; 2] {
    let [wet, dry] = roads_by_weather();
    let of = |minutes: &[u16], i: usize, by_weather: bool| {
        let at = if by_weather { CHOICES[i].default } else { value(i) };
        f32::from(minutes[usize::from(at).min(minutes.len() - 1)]) * 60.0
    };
    [of(&ROADS_WETS, ROADS_WET, wet), of(&ROADS_DRIES, ROADS_DRY, dry)]
}

/// Whether the weather decides each of these.
pub(crate) fn roads_by_weather() -> [bool; 2] {
    [WET_BY_WEATHER, DRY_BY_WEATHER].map(|i| value(i) == 1)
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

/// A list of what is switched off (by hash), or on: ticks for the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ticks {
    /// The mission weathers in free roam.
    Missions,
    /// The kinds of weather that bring snow.
    SnowKinds,
    /// The mission weathers that have snow.
    SnowMissions,
    /// The weathers of our own that come by themselves ([`crate::wonders`]), by the hash of their names.
    Rare,
    /// The kinds of weather switched off and on for a season ([`comes_in`]).
    SeasonOff(usize),
    SeasonOn(usize),
}

fn list(t: Ticks) -> &'static Mutex<Vec<u32>> {
    match t {
        Ticks::Missions => &MISSIONS_OFF,
        Ticks::SnowKinds => &SNOW_KINDS_OFF,
        Ticks::SnowMissions => &SNOW_MISSIONS_OFF,
        Ticks::Rare => &RARE_OFF,
        Ticks::SeasonOff(season) => &SEASON_OFF_KINDS[season],
        Ticks::SeasonOn(season) => &SEASON_ON[season],
    }
}

/// Whether `hash` is ticked in list `t`.
pub(crate) fn ticked(t: Ticks, hash: u32) -> bool {
    !lock(list(t)).contains(&hash)
}

pub(crate) fn toggle(t: Ticks, hash: u32) {
    let mut off = lock(list(t));
    match off.iter().position(|&h| h == hash) {
        Some(i) => {
            off.remove(i);
        }
        None => off.push(hash),
    }
}

/// Back to ticked; whether that changed it.
pub(crate) fn tick_to_default(t: Ticks, hash: u32) -> bool {
    let mut off = lock(list(t));
    let was = off.len();
    off.retain(|&h| h != hash);
    off.len() != was
}

/// How many of list `t` are switched off.
#[cfg(test)]
pub(crate) fn off_count(t: Ticks) -> usize {
    lock(list(t)).len()
}

/// The hurricane's kind and the tropical storm's.
pub(crate) const HURRICANE_KIND: u32 = 0x320D_0951;
pub(crate) const TROPICAL_KIND: u32 = 0x6515_D1FA;

/// Whether weathers of this kind come in `season` (winter, spring, summer, autumn) while nobody has said so: hurricanes
/// and tropical storms only where the game has them, unless the menu wants the weathers of every season, or hurricanes on
/// any day.
fn at_first(season: usize, kind: u32) -> bool {
    season >= 2 || ![HURRICANE_KIND, TROPICAL_KIND].contains(&kind) || every_season() || matches!(hurricanes(), Hurricanes::Chance(_))
}

/// Whether weathers of this kind can come in `season`, as the menu's list of it has it.
pub(crate) fn comes_in(season: usize, kind: u32) -> bool {
    let listed = |t| !ticked(t, kind);
    listed(Ticks::SeasonOn(season)) || (at_first(season, kind) && !listed(Ticks::SeasonOff(season)))
}

/// Whether that is as at first.
pub(crate) fn comes_as_at_first(season: usize, kind: u32) -> bool {
    comes_in(season, kind) == at_first(season, kind)
}

/// Whether weathers of this kind come in `season` from now on.
pub(crate) fn let_come(season: usize, kind: u32, on: bool) {
    let (yes, no) = if on { (Ticks::SeasonOn(season), Ticks::SeasonOff(season)) } else { (Ticks::SeasonOff(season), Ticks::SeasonOn(season)) };
    tick_to_default(no, kind);
    tick_to_default(yes, kind);
    if on != at_first(season, kind) {
        toggle(yes, kind);
    }
}

/// Back to as at first; whether that changed anything.
pub(crate) fn season_kind_to_default(season: usize, kind: u32) -> bool {
    let was = comes_in(season, kind);
    tick_to_default(Ticks::SeasonOn(season), kind);
    tick_to_default(Ticks::SeasonOff(season), kind);
    was != comes_in(season, kind)
}

/// The kinds of weather the game itself has in each season.
pub(crate) fn set_seasons_own(kinds: [Vec<u32>; 4]) {
    *SEASONS_OWN.lock().unwrap_or_else(|e| e.into_inner()) = kinds;
}

/// Whether the game itself has weathers of this kind in `season`.
pub(crate) fn seasons_own(season: usize, kind: u32) -> bool {
    SEASONS_OWN.lock().unwrap_or_else(|e| e.into_inner())[season].contains(&kind)
}

/// The kinds of weather that a season's list has: all the game has in any, and the hurricane, which comes by an option
/// of its own.
pub(crate) fn season_kinds() -> Vec<(u32, Option<&'static str>)> {
    let own = SEASONS_OWN.lock().unwrap_or_else(|e| e.into_inner());
    let known = own.iter().any(|o| !o.is_empty());
    kinds().into_iter().filter(|k| own.iter().any(|o| o.contains(&k.0)) || known && k.0 == HURRICANE_KIND).collect()
}

/// Which weathers come in which season: those of every season or its own only, and what tells one set of the menu's
/// lists from another (0: as at first).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WeathersFrom {
    pub(crate) every: bool,
    pub(crate) lists: u64,
}

pub(crate) fn weathers_from() -> WeathersFrom {
    let mix = |h: u32, list: usize| (u64::from(h) | (list as u64 + 1) << 32).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let lists = SEASON_ON.iter().chain(&SEASON_OFF_KINDS).enumerate();
    let mut mark = lists.fold(0, |m, (i, l)| lock(l).iter().fold(m, |m, &h| m ^ mix(h, i)));
    if matches!(hurricanes(), Hurricanes::Chance(_)) {
        mark ^= mix(HURRICANE_KIND, 8);
    }
    WeathersFrom { every: every_season(), lists: mark }
}

/// Whether `season` (winter, spring, summer, autumn) comes: one of its halves at least.
pub(crate) fn season_comes(season: u8) -> bool {
    seasons_allowed() >> (season * 2) & 3 != 0
}

/// Both halves of `season` on or off; false if no other one is on.
pub(crate) fn let_season_come(season: u8, on: bool) -> bool {
    if !on && seasons_allowed() & !(3 << (season * 2)) == 0 {
        return false;
    }
    [season * 2, season * 2 + 1].iter().for_each(|&r| SEASONS[usize::from(r)].store(if on { 0 } else { SEASON_OFF }, Relaxed));
    true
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

pub(crate) fn set_type_names(names: Vec<(usize, String, Group)>) {
    *lock(&TYPE_NAMES) = names;
}

/// The weather types that are for `group`, in the game's order.
pub(crate) fn types_for(group: Group) -> Vec<usize> {
    lock(&TYPE_NAMES).iter().filter(|t| t.2 == group).map(|t| t.0).collect()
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

/// The season it is now, by rank; none while no world is loaded.
pub(crate) fn season_now() -> Option<usize> {
    let line = world_line();
    let season = line.split(['\n']).flat_map(|l| l.split("   ")).find_map(|p| p.strip_prefix("Season: "))?;
    crate::sky::SEASONS.iter().position(|&s| s == season)
}

/// Whether the player has not yet been told, nor found out, what opens the menu.
pub(crate) fn first_start() -> bool {
    FIRST.load(Relaxed)
}

fn never_opened(text: &str) -> bool {
    text.lines().any(|l| l.trim() == NEVER_OPENED)
}

pub(crate) fn not_first() {
    FIRST.store(false, Relaxed);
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
;   In the menu: Settings, Menu key, Enter, then the key.
;   Your launcher may use some: often F5 to F11, VIctory F1 to F3 and F7 to F9, darner F1.
; menu_pad: buttons joined with +; hold the first ones, press the last one. Or off.
;   Up Down Left Right, Cross Circle Square Triangle, L1 R1 L2 R2 L3 R3,
;   Create Options Touchpad. Xbox: A B X Y, LB RB LT RT LS RS, View Menu.
;   Examples: R1 + Right, L2 + Square, Touchpad
; menu_slow_motion_key, menu_slow_motion_pad: what turns slow motion off and on while the menu is open. Any of these keys but Q and E; one of
;   Triangle, L3, R3, Create, Touchpad. Or off.
; menu_language: auto follows Windows. Unavailable languages display English and keep their ini value.
; check_updates: on asks GitHub once at each start if a newer version is out (nothing is downloaded), off never asks.
; mission_weathers_off: the mission weathers switched off in the menu (Off by default), by their hash.
; winter_weathers_off, winter_weathers_on and the same for spring, summer and autumn: what was switched off or on for
;   that season in the menu (Weathers of each season), by its hash.
; snow_weathers_off, snow_mission_weathers_off: the weathers with no snow (Snow), by their hash.
; version: the mod's version that wrote this file. unseen: options still marked NEW or CHANGED (*) in the menu.
";

/// What the head of a file has since the file tells the version that wrote it.
const VERSION_TOLD: &str = "; version: the mod's version";

/// The text of the file for what is chosen now.
fn text() -> String {
    let mut out = HEAD.replace('\n', "\r\n");
    if first_start() {
        out.push_str(&format!("{NEVER_OPENED}\r\n"));
    }
    for (keys, of) in INPUT_KEYS {
        out.push_str(&format!("{} = {}\r\n{} = {}\r\n", keys[0], inputs::key(of).0, keys[1], inputs::pad(of).0));
    }
    out.push_str("\r\n");
    for (i, c) in CHOICES.iter().enumerate() {
        out.push_str(&format!("{} = {}\r\n", c.key, c.choices[usize::from(value(i))]));
    }
    for rank in 0..8 {
        out.push_str(&format!("{} = {}\r\n", season_key(rank), SEASON_CHANCES[usize::from(season(rank as u8))]));
    }
    out.push_str(&format!("sleep_delay_seconds = {:.2}\r\n", f64::from(sleep_delay_ms()) / 1000.0));
    for (key, t) in LIST_KEYS {
        let off: Vec<String> = lock(list(t)).iter().map(|h| format!("{h:#010x}")).collect();
        out.push_str(&format!("{key} = {}\r\n", off.join(", ")));
    }
    out.push_str(concat!("version = ", env!("CARGO_PKG_VERSION"), "\r\n"));
    let unseen: Vec<String> = (0..CHOICES.len()).filter(|&i| LEFT[i].load(Relaxed) == UNSEEN)
        .map(|i| format!("{}{}", CHOICES[i].key, if CHANGED[i].load(Relaxed) { "*" } else { "" })).collect();
    if !unseen.is_empty() {
        out.push_str(&format!("unseen = {}\r\n", unseen.join(", ")));
    }
    out
}

/// The ini's keys for what is pressed: a key, and a combination of the pad's.
const INPUT_KEYS: [([&str; 2], For); 2] = [(["menu_key", "menu_pad"], For::Menu), (["menu_slow_motion_key", "menu_slow_motion_pad"], For::Slow)];

/// The ini's keys for the lists of what is switched off or on.
const LIST_KEYS: [(&str, Ticks); 12] = [
    ("mission_weathers_off", Ticks::Missions),
    ("snow_weathers_off", Ticks::SnowKinds),
    ("snow_mission_weathers_off", Ticks::SnowMissions),
    ("rare_weathers_off", Ticks::Rare),
    ("winter_weathers_off", Ticks::SeasonOff(0)),
    ("winter_weathers_on", Ticks::SeasonOn(0)),
    ("spring_weathers_off", Ticks::SeasonOff(1)),
    ("spring_weathers_on", Ticks::SeasonOn(1)),
    ("summer_weathers_off", Ticks::SeasonOff(2)),
    ("summer_weathers_on", Ticks::SeasonOn(2)),
    ("autumn_weathers_off", Ticks::SeasonOff(3)),
    ("autumn_weathers_on", Ticks::SeasonOn(3)),
];

/// `season_winter_1` and so on.
fn season_key(rank: usize) -> String {
    format!("season_{}", crate::sky::SEASONS[rank].to_ascii_lowercase().replace(' ', "_"))
}

/// Which of a setting's choices this is, by its name now or the one older versions wrote.
fn named(i: usize, val: &str) -> Option<u8> {
    let at = |v: &str| CHOICES[i].choices.iter().position(|&c| c == v).map(|v| v as u8);
    at(val).or_else(|| {
        at(match (i, val) {
            // As versions before 0.6 named the season modes.
            (MODE, "off" | "vanilla") => "vanilla seasons",
            (MODE, "random jumps") => "random seasons",
            // As versions before 0.4 wrote them.
            (FOG | CLOUDS, "none") => "0%",
            (HURRICANES, "on") => "rare",
            // As its first test versions wrote them.
            (SNOW_FAR, "normal") => "27 m",
            (SNOW_FAR, "far") => "43 m",
            (_, "vanilla" | "normal") => "default",
            _ => return None,
        })
    })
}

/// What the file says for one setting, for what must be known before all of it is read
/// ([`load`]); its default if it says nothing.
pub(crate) fn peek(path: &std::path::Path, i: usize) -> u8 {
    let said = || said(&String::from_utf8_lossy(&std::fs::read(path).ok()?), i);
    said().unwrap_or(CHOICES[i].default)
}

fn said(text: &str, i: usize) -> Option<u8> {
    let of = |l: &str| l.split_once('=').filter(|(k, _)| k.trim() == CHOICES[i].key).and_then(|(_, v)| named(i, v.trim()));
    text.lines().filter_map(of).next_back()
}

/// Takes over what `text` chooses; anything unknown is left at its default.
fn read(text: &str) {
    SEASONS.iter().for_each(|s| s.store(0, Relaxed));
    SLEEP_DELAY_MS.store(SLEEP_DELAY_DEFAULT_MS, Relaxed);
    for (_, t) in LIST_KEYS {
        lock(list(t)).clear();
    }
    for line in text.lines().map(str::trim).filter(|l| !l.starts_with([';', '#'])) {
        let Some((key, val)) = line.split_once('=').map(|(k, v)| (k.trim(), v.trim())) else { continue };
        if let Some((keys, of)) = INPUT_KEYS.iter().find(|k| k.0.contains(&key)) {
            let ok = if key == keys[0] { inputs::set_key(*of, val) } else { inputs::set_pad(*of, val) };
            if !ok {
                tracing::warn!("settings: {key} = {val} is not known; kept the default");
            }
        } else if let Some(i) = CHOICES.iter().position(|c| c.key == key) {
            if let Some(v) = named(i, val) {
                VALUES[i].store(v, Relaxed);
            }
        } else if key == "sleep_delay_seconds" {
            match val.parse::<f64>() {
                Ok(s) if s.is_finite() => {
                    let ms = (s * 1000.0).round().clamp(0.0, f64::from(SLEEP_DELAY_MAX_MS));
                    SLEEP_DELAY_MS.store(ms as u32, Relaxed);
                }
                _ => tracing::warn!("settings: {key} = {val} is not a number of seconds; kept the default"),
            }
        } else if let Some(&(_, t)) = LIST_KEYS.iter().find(|k| k.0 == key) {
            let hashes = val.split(',').map(str::trim).filter(|v| !v.is_empty());
            let mut off = lock(list(t));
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
    // Each version since 0.9.0 says at the top of its file that its number stands at the end. Where that is missing the end was cut off, and what is left counts as it stands.
    let from = wrote(text).version;
    let cut = from.is_none() && text.contains(VERSION_TOLD);
    // From before there was a weather flow: chances somebody chose go on to count.
    let chosen = |i: usize| value(i) != CHOICES[i].default;
    if !cut && said(text, FLOW).is_none() && said(text, FLOW_OVERRIDE).is_none() && [RAIN, STORMS, FOG, CLOUDS, RAIN_LENGTH, DRY_RAIN].into_iter().any(chosen) {
        VALUES[FLOW_OVERRIDE].store(1, Relaxed);
    }
    // Till 0.9.1 the flow took each season's own weathers whatever stood there, and "every season" was what everybody
    // had: it is no choice of anybody's.
    if !cut && from < Some([0, 9, 2]) && value(FLOW) != 0 {
        to_default(WEATHERS_FROM);
    }
    // Till 0.9.4 the default was 100%, where snow clings to upright things, and 0.9.5 kept it in the files it found.
    if !cut && from < Some([0, 9, 6]) && CHOICES[SNOW_STRENGTH].choices[usize::from(value(SNOW_STRENGTH))] == "100%" {
        to_default(SNOW_STRENGTH);
    }
    // One strength was for all there is till then: the city keeps it.
    if from < Some([0, 9, 6]) && said(text, SNOW_CITY).is_none() {
        VALUES[SNOW_CITY].store(VALUES[SNOW_STRENGTH].load(Relaxed), Relaxed);
    }
}

/// Reads `path`, or the test versions' `.cfg` beside it when there is none yet.
pub(crate) fn load(path: PathBuf) {
    let old = path.with_extension("cfg");
    let from = if !path.exists() && old.exists() { &old } else { &path };
    pending(None);
    match std::fs::read(from) {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes);
            read(&text);
            pending(Some(&wrote(&text)));
            FIRST.store(never_opened(&text), Relaxed);
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => tracing::warn!("settings: {} not read: {e}", path.display()),
    }
    let first = !path.exists();
    if first {
        FIRST.store(!old.exists(), Relaxed);
    }
    let _ = FILE.set(path);
    if first {
        // There from the start, for whoever wants another key.
        save();
    }
}

/// Writes the file as the settings are now. The thread that calls it goes on at once.
pub(crate) fn save() {
    static LAST: AtomicU32 = AtomicU32::new(0);
    let Some(path) = FILE.get() else { return };
    let text = text();
    crate::place::keep(path, &LAST, "settings: a change", |path| {
        // The `debug_` lines are no setting of the menu: they are kept as the file has them.
        let is = std::fs::read(path).unwrap_or_default();
        text + &String::from_utf8_lossy(&is).lines().filter(|l| l.starts_with("debug_")).map(|l| format!("{l}\r\n")).collect::<String>()
    });
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    thread_local! {
        /// Every choice is marked as this, for how the menu looks.
        pub(crate) static ALL: std::cell::Cell<Option<Mark>> = const { std::cell::Cell::new(None) };
    }
    /// For tests that change the settings: one at a time.
    pub(crate) static ONE: Mutex<()> = Mutex::new(());

    /// As a start with this ini (or none) leaves the marks.
    pub(crate) fn start_with(ini: Option<&str>) {
        pending(ini.map(wrote).as_ref());
        if ALL.get().is_some() {
            LEFT.iter().for_each(|left| left.store(UNSEEN, Relaxed));
        }
    }
    pub(crate) fn ini() -> String {
        text()
    }
    /// As a start without an ini.
    pub(crate) fn first() {
        FIRST.store(true, Relaxed);
    }

    /// The first page and the hint what opens the menu come till it was opened once, through restarts too.
    #[test]
    fn a_menu_never_opened_is_known_after_a_restart() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        first();
        assert!(never_opened(&text()));
        super::not_first();
        assert!(!never_opened(&text()) && !never_opened("menu_key = F12\r\n"));
    }

    #[test]
    fn the_season_now_is_read_from_the_line() {
        let _one = lock(&ONE);
        for (line, rank) in [("Weather: Rain   Season: Spring 1   Time: 10:30\nMore", Some(2)), ("Weather: Rain   Season: Winter 1\nMore", Some(0)), ("Weather: waiting for the world (load a save)", None)] {
            set_world_line(line.into());
            assert_eq!(season_now(), rank, "{line}");
        }
        set_world_line(String::new());
    }

    #[test]
    fn every_choice_has_a_help() {
        assert!(CHOICES.iter().enumerate().all(|(i, c)| c.help.is_empty() == BY_VALUE.iter().any(|b| b.0 == i)));
        assert!(BY_VALUE.iter().all(|b| CHOICES[b.0].choices.len() == b.1.len()));
    }

    #[test]
    fn versions_are_read() {
        let v = version;
        assert_eq!((v("0.9.0"), v("v1.2"), v("3"), v("1.2.3.4"), v("0.9.0-rc1"), v("")), (Some([0, 9, 0]), Some([1, 2, 0]), Some([3, 0, 0]), None, None, None));
        // Those of the marks are, and none is of a later version than this one.
        assert!(RELEASES.iter().all(|m| v(m.2).is_some() && v(m.2) <= v(env!("CARGO_PKG_VERSION"))));
        assert!(RELEASES.iter().all(|m| !CHOICES[m.0].key.starts_with("test_")), "gone before the release");
    }

    #[test]
    fn marks_are_for_those_who_come_from_an_older_version() {
        let _one = lock(&ONE);
        let shown = || (0..CHOICES.len()).filter(|&i| mark(i).is_some()).collect::<Vec<_>>();
        start_with(None);
        assert!(shown().is_empty() && !text().contains("unseen ="), "a first start");
        // An ini of 0.8.3: all.
        start_with(Some("; Dynamic Weather & Seasons\r\nfalling_snow = winter only\r\n"));
        let mut all: Vec<_> = RELEASES.iter().map(|m| m.0).collect();
        all.sort();
        all.dedup();
        assert_eq!((shown(), all.len()), (all.clone(), 50));
        assert!(all.iter().all(|&i| mark(i) == Some(Mark::New)), "all is new to it, what changed since too");
        // Seen ones do not come back, the others stay. One looked at but still
        // selected is marked in the menu, but not after the next start.
        assert!(see(TRACKS) && !see(TRACKS) && !see(FOG) && look(POWDER) && !look(POWDER) && !look(TRACKS));
        assert!(mark(POWDER).is_some() && mark(TRACKS).is_none());
        let kept = text();
        assert!(kept.contains(concat!("\r\nversion = ", env!("CARGO_PKG_VERSION"), "\r\n")), "{kept}");
        start_with(Some(&kept));
        all.retain(|&i| i != TRACKS && i != POWDER);
        assert_eq!(shown(), all);
        assert_eq!(text(), kept);
        all.iter().for_each(|&i| assert!(see(i)));
        start_with(Some(&text()));
        assert!(shown().is_empty());
        // Only what is known, and marked, counts.
        assert_eq!(wrote("version = soon\r\nunseen = fog, nonsense,, tire_tracks, *, rain_distance*\r\n"),
            Wrote { version: None, unseen: vec![(FOG, Mark::New), (TRACKS, Mark::New), (RAIN_FAR, Mark::Changed)] });
        // And what is newer. That it changed is said also of one that was new there and not seen yet.
        start_with(Some("version = 0.9.0\r\nunseen = fog, tire_tracks, rain_distance\r\n"));
        assert_eq!(shown(), [PICTURE, WEATHERS_FROM, TRACKS, SNOW_FAR, SNOW_STRENGTH, POWDER, RAIN_FAR, RAIN_SEEN, RAIN_QUICK, SNOW_QUICK, ROADS_WET, ROADS_DRY, WET_BY_WEATHER, DRY_BY_WEATHER, MENU_SLOW, RUTS, WET_ASPHALT, CLOCK_SPEED, SNOW_GRIP, SNOW_FROM_WHEELS, HAND_PRINTS, DRY_ROOFS, SNOW_CITY, SUMMER_TIRES, RARE, TIRE_FEEL, RARE_SEASONS]);
        let as_changed = || shown().into_iter().filter(|&i| mark(i) == Some(Mark::Changed)).collect::<Vec<_>>();
        assert_eq!(as_changed(), [TRACKS, SNOW_FAR, SNOW_STRENGTH, POWDER, RAIN_FAR]);
        // It is still known after the next start, and once it is seen.
        assert!(text().contains("\r\nunseen = menu_picture, weathers_from, tire_tracks*, snowfall_distance*, snow_strength*, snow_off_cars*, rain_distance*, rain_visibility, rain_speed, snowfall_speed, roads_wet_in, roads_dry_in, wetting_by_weather, drying_by_weather, menu_slow_motion, worn_streets, wet_asphalt, time_transition, snow_grip, snow_from_wheels, hand_prints, dry_under_roofs, snow_strength_city, summer_tires, rare_weather, snow_handling, rare_seasons\r\n"), "{}", text());
        start_with(Some(&text()));
        assert_eq!((shown().len(), as_changed()), (27, vec![TRACKS, SNOW_FAR, SNOW_STRENGTH, POWDER, RAIN_FAR]));
        assert!(see(RAIN_FAR) && mark(RAIN_FAR).is_none() && marked(RAIN_FAR) == Some(Mark::Changed) && marked(FOG).is_none());
        start_with(Some("version = 0.9.1\r\nunseen = fog, tire_tracks\r\n"));
        assert_eq!((shown(), as_changed()), (vec![PICTURE, WEATHERS_FROM, TRACKS, SNOW_STRENGTH, POWDER, SNOW_QUICK, ROADS_WET, ROADS_DRY, WET_BY_WEATHER, DRY_BY_WEATHER, MENU_SLOW, RUTS, WET_ASPHALT, CLOCK_SPEED, SNOW_GRIP, SNOW_FROM_WHEELS, HAND_PRINTS, DRY_ROOFS, SNOW_CITY, SUMMER_TIRES, RARE, TIRE_FEEL, RARE_SEASONS], vec![TRACKS, SNOW_STRENGTH, POWDER]));
        start_with(Some("version = 1.0\r\n"));
        assert!(shown().is_empty());
        start_with(None);
    }

    /// Also one that has the name older versions had for the default ("normal").
    #[test]
    fn every_choice_is_known_by_its_name() {
        for (i, c) in CHOICES.iter().enumerate() {
            assert!(c.choices.iter().enumerate().all(|(n, v)| named(i, v) == Some(n as u8)), "{}", c.key);
        }
        assert_eq!((named(TRACKS, "normal"), named(FOG, "normal"), named(HURRICANES, "on"), named(FOG, "soon")), (Some(2), Some(0), Some(1), None));
        let far = |text: &str| said(text, SNOW_FAR);
        assert_eq!((far("a = b\r\n snowfall_distance = normal \r\n"), far("; none\r\n"), far("snowfall_distance = near\r\n")), (Some(0), None, None));
        assert_eq!((far("snowfall_distance = far\r\n"), far("snowfall_distance = 68 m\r\nsnowfall_amount = more\r\n")), (Some(1), Some(3)));
        assert_eq!((said("snowfall_amount = normal\r\n", SNOW_AMOUNT), said("snowfall_amount = far\r\n", SNOW_AMOUNT)), (Some(1), None));
    }

    #[test]
    fn language_preference_survives_a_save() {
        let _one = lock(&ONE);
        for code in crate::lang::CODES {
            read(&format!("menu_language = {code}\r\n"));
            let saved = text();
            assert_eq!(said(&saved, LANGUAGE), named(LANGUAGE, code), "{code}");
        }
        read("");
    }

    #[test]
    fn the_file_gives_back_what_was_chosen() {
        let _one = lock(&ONE);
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
        // Who chose chances before there was a weather flow goes on with them; whoever did not has the flow's own.
        for (ini, to) in [("rain = 25%\r\n", (2, 1)), ("season_length = 3 days\r\n", (2, 0)), ("rain = 25%\r\nweather_flow = natural\r\n", (1, 0))] {
            reset();
            read(ini);
            assert_eq!((value(FLOW), value(FLOW_OVERRIDE)), to, "{ini}");
        }
        reset();
        // Without it, for the rest.
        read("weather_flow = off\r\n");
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
        assert_eq!((inputs::key(For::Menu).1, day_night_length()), (0x4B, (0.5, 1.0)));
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
        assert!(text().contains("season_mode = vanilla seasons\r\n") && text().contains("rain_chance = default\r\n") && !text().contains("rain_chance = normal"));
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
        // A choice that has an older one's name is that choice.
        read("tire_tracks = normal\r\nsnowfall_distance = normal\r\nsnowfall_amount = normal\r\nfog = normal\r\n");
        assert_eq!((value(TRACKS), value(SNOW_FAR), value(SNOW_AMOUNT), value(FOG)), (2, 0, 1, 0));
        read("snowfall_distance = far\r\nsnowfall_amount = most\r\n");
        assert_eq!((value(SNOW_FAR), value(SNOW_AMOUNT)), (1, 3));
        assert!(text().contains("snowfall_distance = 43 m\r\n") && text().contains("snowfall_amount = most\r\n"));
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
        assert!(!every_season());
        read("version = 0.9.2\r\nweathers_from = every season\r\nmission_weathers = on\r\nmission_weathers_off = 0x0000abcd, nonsense, 0x1234ABCD, 0xabcd\r\n");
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
        assert!(mission_on(7) && ticked(Ticks::SnowKinds, 0x54A6_9840) && !every_season() && snow().when == crate::snow::When::Off);
        assert_eq!((snow().dry, snow().rain), (0, 100), "the defaults");
        // What an older version wrote was no choice, as it did nothing: but without the flow it did.
        for (file, every) in [("weather_flow = eventful\r\n", false), ("version = 0.9.1\r\nweather_flow = natural\r\n", false), ("version = 0.9.1\r\nweather_flow = off\r\n", true),
            ("version = 0.9.2\r\nweather_flow = eventful\r\n", true), ("version = 0.10.0\r\n", true)] {
            reset();
            read(&format!("{file}weathers_from = every season\r\n"));
            assert_eq!(every_season(), every, "{file}");
        }
        // The old default of the snow's strength goes, a choice stays.
        for (file, is) in [("snow_strength = 100%", "75%"), ("version = 0.9.4\r\nsnow_strength = 100%", "75%"), ("version = 0.9.5\r\nsnow_strength = 100%", "75%"),
            ("version = 0.9.4\r\nsnow_strength = 150%", "150%"), ("version = 0.9.4\r\nsnow_strength = 50%", "50%"), ("version = 0.9.6\r\nsnow_strength = 100%", "100%")] {
            reset();
            read(file);
            assert_eq!(CHOICES[SNOW_STRENGTH].choices[usize::from(value(SNOW_STRENGTH))], is, "{file}");
            // And the city has the same as long as there was no choice of its own.
            assert_eq!(CHOICES[SNOW_CITY].choices[usize::from(value(SNOW_CITY))], if file.contains("0.9.6") { "75%" } else { is }, "{file}");
            read(&format!("{file}\r\nsnow_strength_city = 50%"));
            assert_eq!(CHOICES[SNOW_CITY].choices[usize::from(value(SNOW_CITY))], "50%", "{file}");
        }
        reset();
    }

    /// A file whose end is missing, wherever it was cut off: all that is still told there is as it was chosen, as it is no file of a version that told no version at all.
    #[test]
    fn a_file_that_was_cut_off_keeps_what_it_has() {
        let _one = lock(&ONE);
        reset();
        (0..CHOICES.len()).for_each(|i| step(i, 1));
        let (all, chosen) = (text(), (0..CHOICES.len()).map(value).collect::<Vec<u8>>());
        assert_eq!(CHOICES[SNOW_STRENGTH].choices[usize::from(value(SNOW_STRENGTH))], "100%");
        for (end, _) in all.match_indices("\r\n") {
            reset();
            read(&all[..end]);
            for (i, c) in CHOICES.iter().enumerate().filter(|(_, c)| all[..end].contains(&format!("\n{} = ", c.key))) {
                assert_eq!(value(i), chosen[i], "{} in a file that ends with {:?}", c.key, all[..end].lines().next_back());
            }
        }
        reset();
        read(&all);
        assert!(HEAD.contains(VERSION_TOLD) && text() == all);
        reset();
    }

    /// Where the weather decides, roads take the default time whatever was chosen before, else always the one that was chosen.
    /// The helps of both switches tell the default.
    #[test]
    fn roads_take_the_weathers_time_or_the_one_that_was_chosen() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        let minutes = |of: &str| {
            let (n, unit) = of.split_once(' ').unwrap();
            n.parse::<f32>().unwrap() * if unit.starts_with("hour") { 60.0 } else { 1.0 }
        };
        for (place, switch, time) in [(0, WET_BY_WEATHER, ROADS_WET), (1, DRY_BY_WEATHER, ROADS_DRY)] {
            let own = minutes(CHOICES[time].choices[usize::from(CHOICES[time].default)]);
            assert!(CHOICES[switch].help.contains(&format!("after {own} in-game minutes")), "{}", CHOICES[switch].help);
            let other = roads()[1 - place];
            for v in 0..CHOICES[time].choices.len() {
                choose(time, v as u8);
                for (by_weather, takes) in [(1, own), (0, minutes(CHOICES[time].choices[v]))] {
                    choose(switch, by_weather);
                    assert_eq!((roads()[place], roads_by_weather()[place]), (takes * 60.0, by_weather == 1), "{} {v}", CHOICES[time].key);
                    assert_eq!((roads()[1 - place], roads_by_weather()[1 - place]), (other, true));
                }
            }
            reset();
        }
    }

    /// Which weathers each season has: as at first, as chosen, and kept in the file.
    #[test]
    fn each_season_has_a_list_of_weathers() {
        let _one = lock(&ONE);
        reset();
        let (fog, storm) = (0x111, 0x222);
        let on = |kind| [0, 1, 2, 3].map(|season| comes_in(season, kind));
        assert_eq!((on(fog), on(HURRICANE_KIND), on(TROPICAL_KIND)), ([true; 4], [false, false, true, true], [false, false, true, true]));
        assert_eq!((HURRICANE_KIND, TROPICAL_KIND), (crate::sky::joaat("hurricane"), crate::sky::joaat("tropicalstorm")));
        assert_eq!(weathers_from(), WeathersFrom { every: false, lists: 0 });
        let_come(0, fog, false);
        let_come(0, HURRICANE_KIND, true);
        let_come(3, TROPICAL_KIND, false);
        // As it is already: nothing to keep.
        let_come(1, storm, true);
        assert_eq!((on(fog), on(HURRICANE_KIND), on(TROPICAL_KIND)), ([false, true, true, true], [true, false, true, true], [false, false, true, false]));
        assert!(!comes_as_at_first(0, fog) && comes_as_at_first(1, fog) && !comes_as_at_first(0, HURRICANE_KIND) && comes_as_at_first(1, storm));
        let (kept, from) = (text(), weathers_from());
        assert!(kept.contains("winter_weathers_off = 0x00000111\r\nwinter_weathers_on = 0x320d0951\r\nspring_weathers_off = \r\n"), "{kept}");
        assert!(kept.contains("autumn_weathers_off = 0x6515d1fa\r\nautumn_weathers_on = \r\n"));
        // Each set of lists is told from another, also with the same weather in another one.
        let_come(0, fog, true);
        let_come(1, fog, false);
        assert!(from.lists != 0 && weathers_from() != from);
        read(&kept);
        assert_eq!((weathers_from(), text()), (from, kept));
        assert!(season_kind_to_default(0, fog) && !season_kind_to_default(0, fog) && on(fog) == [true; 4]);
        reset();
        assert_eq!((weathers_from().lists, on(HURRICANE_KIND)), (0, [false, false, true, true]));
        // A chance of hurricanes a day: in every season, unless one is without. That is kept when it changes again.
        step(HURRICANES, 1);
        assert_eq!((hurricanes(), on(HURRICANE_KIND)), (Hurricanes::Chance(10), [true; 4]));
        let_come(0, HURRICANE_KIND, false);
        let_come(1, HURRICANE_KIND, true);
        assert_eq!(on(HURRICANE_KIND), [false, true, true, true]);
        step(HURRICANES, -1);
        assert_eq!(on(HURRICANE_KIND), [false, false, true, true]);
        let_come(1, HURRICANE_KIND, true);
        step(HURRICANES, 1);
        assert_eq!(on(HURRICANE_KIND), [false, true, true, true]);
        // The weathers of every season: all in each, but for those somebody has switched off.
        reset();
        let_come(2, fog, false);
        step(WEATHERS_FROM, 1);
        assert_eq!((on(fog), on(HURRICANE_KIND), on(TROPICAL_KIND)), ([true, true, false, true], [true; 4], [true; 4]));
        assert!(comes_as_at_first(0, HURRICANE_KIND));
        let_come(0, HURRICANE_KIND, false);
        assert_eq!(on(HURRICANE_KIND), [false, true, true, true]);
        step(WEATHERS_FROM, 1);
        assert_eq!((on(HURRICANE_KIND), on(TROPICAL_KIND)), ([false, false, true, true], [false, false, true, true]));
        reset();
        // Whole seasons.
        assert!(season_comes(0) && let_season_come(0, false) && !season_comes(0) && seasons_allowed() == 0b1111_1100);
        assert!(step_season(1, 1) && season_comes(0) && seasons_allowed() == 0b1111_1110, "with one half it comes");
        assert!([0, 1, 2].iter().all(|&s| let_season_come(s, false)) && !let_season_come(3, false) && season_comes(3));
        assert!(let_season_come(2, true) && let_season_come(3, false) && seasons_allowed() == 0b0011_0000);
        reset();
    }
}
