//! The menu's languages. The texts in the code are English and are the keys of
//! `lang/*.txt` (`English = translation`, a `|` where a new line starts); a text
//! that is not there stays English. The ini and the log are always English.

use std::collections::HashMap;
use std::sync::OnceLock;

/// What the ini calls each language (and "auto" first), as `menu_language`'s choices.
pub(crate) const CODES: &[&str] =
    &["auto", "en", "fr", "de", "es", "pt-BR", "it", "pl", "cs", "hu", "uk", "ru", "tr", "ar", "zh-CN", "ja", "ko"];
/// Their own names, for the menu.
const NAMES: [&str; 17] = [
    "auto", "English", "Français", "Deutsch", "Español", "Português (Brasil)", "Italiano", "Polski", "Čeština", "Magyar", "Українська",
    "Русский", "Türkçe", "العربية", "简体中文", "日本語", "한국어",
];
/// From "fr" on.
const TEXTS: [&str; 15] = [
    include_str!("lang/fr.txt"),
    include_str!("lang/de.txt"),
    include_str!("lang/es.txt"),
    include_str!("lang/pt-BR.txt"),
    include_str!("lang/it.txt"),
    include_str!("lang/pl.txt"),
    include_str!("lang/cs.txt"),
    include_str!("lang/hu.txt"),
    include_str!("lang/uk.txt"),
    include_str!("lang/ru.txt"),
    include_str!("lang/tr.txt"),
    include_str!("lang/ar.txt"),
    include_str!("lang/zh-CN.txt"),
    include_str!("lang/ja.txt"),
    include_str!("lang/ko.txt"),
];
const EN: usize = 1;
/// Only add a code here after its translation has been reviewed. The first two
/// choices stay in place. Keep CODES stable so existing ini values round-trip.
const OFFERED: &[&str] = &["auto", "en"];

pub(crate) fn has_choice() -> bool {
    OFFERED.len() > 2
}

fn available(index: usize, offered: &[&str]) -> usize {
    if CODES.get(index).is_some_and(|code| offered.contains(code)) { index } else { EN }
}

fn next_in(current: u8, by: i32, offered: &[&str]) -> u8 {
    let code = CODES[available(usize::from(current), offered)];
    let pos = offered.iter().position(|&c| c == code).unwrap_or(EN);
    let next = (pos as i32 + by).rem_euclid(offered.len() as i32) as usize;
    CODES.iter().position(|&c| c == offered[next]).unwrap_or(EN) as u8
}

pub(crate) fn next_language(current: u8, by: i32) -> u8 {
    next_in(current, by, OFFERED)
}

/// Windows' own language, as an index into [`CODES`].
fn of_windows() -> usize {
    #[cfg(test)]
    return EN;
    #[cfg(not(test))]
    {
        static FOUND: OnceLock<usize> = OnceLock::new();
        // SAFETY: a plain query.
        *FOUND.get_or_init(|| from_id(unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() }))
    }
}

/// By the primary language of a Windows language id.
fn from_id(id: u16) -> usize {
    let code = match id & 0x3FF {
        0x0C => "fr",
        0x07 => "de",
        0x0A => "es",
        0x16 => "pt-BR",
        0x10 => "it",
        0x15 => "pl",
        0x05 => "cs",
        0x0E => "hu",
        0x22 => "uk",
        0x19 => "ru",
        0x1F => "tr",
        0x01 => "ar",
        0x04 => "zh-CN",
        0x11 => "ja",
        0x12 => "ko",
        _ => "en",
    };
    CODES.iter().position(|&c| c == code).unwrap_or(EN)
}

/// The language now, as an index into [`CODES`], never "auto".
fn now() -> usize {
    let selected = match usize::from(crate::settings::value(crate::settings::LANGUAGE)) {
        0 => of_windows(),
        n => n,
    };
    // Keep the existing tests for the older, incomplete tables and their layouts.
    if cfg!(test) { selected } else { available(selected, OFFERED) }
}

/// Written from right to left.
pub(crate) fn rtl() -> bool {
    CODES[now()] == "ar"
}

fn table(lang: usize) -> Option<&'static HashMap<&'static str, &'static str>> {
    static TABLES: [OnceLock<HashMap<&'static str, &'static str>>; TEXTS.len()] = [const { OnceLock::new() }; TEXTS.len()];
    let i = lang.checked_sub(EN + 1)?;
    Some(TABLES.get(i)?.get_or_init(|| TEXTS[i].lines().filter_map(|l| l.split_once(" = ")).collect()))
}

/// Additional keys after the common base. Draft tables may append any subset
/// in this order. A language offered to players must have all of them.
#[cfg(test)]
pub(crate) const AWAITING: &[&str] = &[
    "When they come",
    "fitting seasons",
    "any season",
    "Fitting seasons: northern lights in winter, dust from the Sahara in summer, and so on. Any season: all of them all year. Either way each comes only out of weather it goes with.",
    "On clear afternoons, in every season.",
    "On clear nights in winter.",
    "On clear nights, in every season.",
    "On dry nights in summer.",
    "In summer and autumn, out of a storm or dark clouds.",
    "On spring afternoons, out of dark clouds.",
    "In summer and autumn, out of a storm.",
    "On nights and mornings from late autumn to early spring.",
    "On fair days in summer.",
    "On dry days in spring.",
    "Late in the day in summer and autumn, as a shower goes.",
    "On clear days in winter, or while snow lies.",
    "While snow falls.",
    "Snow handling",
    "soft",
    "precise",
    "Soft: tires answer late and let go little by little. Precise: they answer at once, and in deep snow they hold best while they slide.",
    "Rare weather",
    "An eclipse, northern lights, silent lightning and more: weathers the game does not have.",
    "They come by themselves",
    "rarely",
    "sometimes",
    "often",
    "How often one of them comes by itself, each at its own time of day. Rarely: about every 3 hours you play.",
    "Weathers the game does not have: let them come now and then, and choose which. To see one now: Weather preview.",
    "This needs the mod's own snow, which is not there.",
    "No snow falls at this time of the year. To use this, set Snow to every season.",
    "This is drawn by the mod's own shader, which the launcher does not have yet. Start the game twice.",
    "Meteor shower",
    "Shooting stars all over the sky, and now and then a green fireball.",
    "Polaris",
    "Look north: all the stars slowly circle around the North Star.",
    "Sun shower",
    "It rains while the low sun shines. Turn away from the sun: a double rainbow.",
    "Three suns",
    "Ice crystals in the cold air: a ring around the sun, and two more suns beside it.",
    "Solar eclipse",
    "The moon covers the sun. For a minute it is night at noon.",
    "Northern lights",
    "Curtains of green light over the city, on a clear and cold night.",
    "Silent lightning",
    "A hot, still night. Far out over the sea the clouds light up, but no thunder comes.",
    "Lightning storm",
    "Bolt after bolt, and some of them strike close to you.",
    "Green sky",
    "The wind dies and the sky turns green. Then the hail comes.",
    "Eye of the hurricane",
    "In the middle of a hurricane it is calm. Then the other wall comes.",
    "Blood moon",
    "The moon goes through the shadow of the earth, large and red.",
    "Ghost fog",
    "Thick fog from the sea swallows the city and its lights.",
    "Sahara dust",
    "Dust from Africa: a milky sky, a pale sun and a golden sunset.",
    "Wildfire smoke",
    "The Grassrivers burn. The day is dark and orange.",
    "Thundersnow",
    "A snowstorm with lightning. The whole white city lights up.",
    "Whiteout",
    "Snow and wind until you see nothing. Then the sun comes out over fresh snow.",
    "The snow is whole wherever nobody left tracks near you.",
    "Cars pack the snow on busy streets and people leave footprints on sidewalks. Snow at night covers both again.",
    "Cars wear busy streets down to the asphalt and people leave footprints on sidewalks. Snow at night covers both again.",
    "packed snow",
    "bare asphalt",
    "Worn streets",
    "Wet asphalt and slush",
    "Transition speed",
    "instant",
    "fast",
    "slow",
    "very slow",
    "The time of day you choose is there at once.",
    "The clock runs to the time of day you choose, an hour in half a second.",
    "The clock runs to the time of day you choose, an hour in 2 seconds. Close the menu to watch the sky.",
    "The clock runs to the time of day you choose, an hour in 5 seconds. Close the menu to watch the sky.",
    "The clock runs to the time of day you choose, an hour in 10 seconds. Close the menu to watch the sky.",
    "Slippery snow",
    "light",
    "medium",
    "icy",
    "Tires hold less on snow. Fresh snow slows you down but stops a slide, packed snow is slicker, and in worn lanes they hold nearly as usual. Off-road tires hold better. Other drivers brake earlier and take bends slower.",
    "How slippery snow is, and the snow that flies up behind wheels, lies on cars and blows off them.",
    "Cars on summer tires",
    "few",
    "many",
    "Winter surprises some drivers: a few cars still have summer tires and slide on snow, fewer each day. Not in missions or while the police are after you.",
    "Snow from wheels",
    "Dry under roofs",
    "On: no snow lies under roofs, awnings and bridges.",
    "Show hand prints",
    "Hands leave prints in the snow on cars you climb, each finger where it lay.",
    "Snow on cars is off. To use this, turn it on in Cars.",
    "How much snow flies up behind wheels. In deep snow it is a lot, on roads only a little, and in slush hardly any.",
    "How do you want to play?",
    "Pick one. You can change everything later in this menu.",
    "Normal seasons",
    "The story changes the season. The weather changes by itself.",
    "Changing seasons",
    "A new season every 2 in-game days, each with its own weather.",
    "Snow now",
    "Changing seasons, and snow on the ground all year.",
    "I set it up myself",
    "Changes nothing and opens all settings.",
    "Done. You can change everything here.",
    "A season lasts all its days, also when you restart the game or load a save.",
    "Auto: by the weather. Drizzle: light snow. Rain: heavy snow. Storm: blizzard. Hurricane: blizzard 2.",
    "Cars this close to you leave tracks. Less is lighter for slow PCs.",
    "Choose which weathers winter, spring, summer and autumn can have.",
    "Dynamic Weather & Seasons: press {} or {} to open the menu",
    "Dynamic Weather & Seasons: press {} to open the menu",
    "Each load of a save brings a new season, and so does the end of its days.",
    "Falling snow or rain turns blood red, with rain the puddles too. Snow on the ground stays white.",
    "Footprints, bare ground under parked cars and fires, and the wind of helicopters.",
    "Snow elsewhere",
    "How much snow lies outside the city. The more, the whiter trees, fields and slopes get.",
    "Snow in the city",
    "How much snow lies in the city. From 150% on walls turn white, too.",
    "Hold one or two buttons, press one more, let go. Esc: leave it as it is.",
    "How far around you snow is seen to fall. Less is lighter for slow PCs. More may need a restart.",
    "How far around you tracks stay longer, while no snow falls.",
    "How far around you tracks stay longer, while snow falls.",
    "How far you see rain, how fast it falls, and how fast roads get wet and dry.",
    "How far you see the tracks of wheels in the snow, and how long they stay.",
    "How fast the rain falls. 100%: near you as fast as in the game.",
    "How long the day (06:00 to 20:00) lasts. 50%: half as long. 200%: twice as long.",
    "How long the night (20:00 to 06:00) lasts. 50%: half as long. 200%: twice as long.",
    "How low a helicopter must be to blow snow away. The lower it is, the stronger it blows.",
    "How many flakes fall. Fewer is lighter for slow PCs. More may reach less far until a restart.",
    "How much of the time is cloudy. Default: unchanged. Less: about half. Over 100% in all, each gets less.",
    "How much of the time is foggy. Default: unchanged. Less: about half. Over 100% in all, each gets less.",
    "How much of the time it rains. Default: unchanged. Over 100% in all, each gets less.",
    "How much of the time there are storms. Default: unchanged. Over 100% in all, each gets less.",
    "How much rain, storms, fog and clouds there are, and how often hurricanes come.",
    "How much snow flies off cars as they drive. The less snow is left on them, the less flies off.",
    "In-game days until a new season. It is picked at 06:00 and comes at night, in a sleep or on a load.",
    "Makes every rain last this many times longer.",
    "No snow lies: Snow on the ground is off. Turn it on below.",
    "No snow now: it comes from 24 to 26 December. For more, set {} to every season or winter only.",
    "No snow now: it is {}. For snow now, set {} to every season.",
    "No snow now: it is {}. Set {} to every season, or wait for winter.",
    "No snow now: this mission has its own weather, and Snow in missions is off.",
    "No snow: {} is off. Set it to every season for snow now, or to winter only.",
    "No snow: {} is off. Set it to winter only or every season.",
    "Not running: another weather fix is on.|In the launcher, turn off Dynamic Weather Fix and Rain Fix, then restart.",
    "Not running: {} already changes the weather.|In the launcher, turn off Dynamic Weather Fix and Rain Fix, then restart.",
    "Not running: {} already changes the weather.|Take that mod out, then start the game again.",
    "Nothing was changed.",
    "On: missions and cutscenes with a weather of their own get snow too. Off: they stay as they are.",
    "On: weathers made for missions come in free roam too. Switch each one on or off below.",
    "Pick a weather and see it at once. It stays until you switch it off here.",
    "Press the new key now. Esc: leave it as it is.",
    "Rare: now and then, most in Autumn 1. %: the chance each day. Per season: see Weathers of each season.",
    "Saved. It opens and closes the menu from now on.",
    "See each of the game's weathers for this season.",
    "See each weather made for a mission.",
    "Shift, Ctrl, Alt and Windows cannot be used here. Press another key, or Esc.",
    "Something happens between any two clear skies: rain, a storm, fog or wind.",
    "The clock at the top of this menu: the game's time, your PC's, or both.",
    "The game has none in this season. For it, set Weathers from to every season.",
    "The menu itself uses this button. Hold another one with it, such as R1.",
    "The menu itself uses this key. Press another one, or Esc.",
    "The menu's language. Auto: the language of Windows.",
    "The story changes the season, as in the game. The weather still changes by itself.",
    "The weather follows the game's own schedule. Weather chances can change it.",
    "Their season: each season has the weathers the game gives it. Every season: storms in winter too.",
    "This key cannot be used here. Press another one, or Esc.",
    "This opens the menu already. Press something else, or Esc.",
    "This is for slow motion already. Press something else, or Esc.",
    "This takes one button that the menu does not use itself. Press another one, or Esc.",
    "Saved. It turns slow motion off and on in this menu.",
    "Slow motion key",
    "Slow motion on the pad",
    "Turns slow motion off and on in this menu. Choose it, then press the key you want. Left and right: a few common ones.",
    "Turns slow motion off and on in this menu. Choose it, then press the button you want. Left and right: a few common ones.",
    "press the button",
    "Press the new button now. Esc: leave it as it is.",
    "This mod brings a new season every few days, any of the eight.",
    "This mod brings a new season every few days, mostly a neighbouring one. It can rain in all of them.",
    "Three buttons at most. Try again, or press Esc.",
    "Tracks, footprints and bare ground close to you stay longer than elsewhere.",
    "Vanilla seasons: the story changes the season, not this. To use this, choose another Season mode.",
    "Weather as in Florida: calm winters, and showers that grow into storms on rainy season afternoons.",
    "Weather flow has no mission weathers. To use this, turn Weather flow off.",
    "Wheels leave tracks in snow. You see them about 100, 150, 200 or 300 m far. Memory: 40, 65, 100 or 200 MB.",
    "When snow can fall. Winter only: in Winter 1 and Winter 2.",
    "When snow lies on the ground. Winter only: Winter 1 and 2. Every season: from now on, all year.",
    "Where the Rain % above counts. Rainy seasons: Summer 2 and Autumn 1. The others keep their own rain.",
    "Which weathers this season can have, and whether it comes at all.",
    "White ground for the whole snow season, not only in snowfall.",
    "press a key",
    "press the buttons",
    "Bare ground where cars were parked or slid on their roof, and where it burned.",
    "Each start of the game brings a new season, and so does the end of its days.",
    "Extras that are off until you turn them on: White Christmas, snow in missions and more.",
    "Extras that are off until you turn them on: blood rain and the missions' weathers.",
    "Low helicopters blow the snow away.",
    "Off by default",
    "On: no snow on the bottom of the sea near you.",
    "On: you set how much rain, storms, fog and clouds there are. Off: Weather flow does.",
    "Season settings",
    "Snow is off. To use this, set Snow to every season or to winter only.",
    "Snow on the ground is off. To use this, turn it on.",
    "Tire tracks are off. To use this, turn them on.",
    "What kind of snow falls, how much, how fast and how far around you.",
    "Which of the dry weathers can bring snow.",
    "Which seasons come, how often, and which weathers each of them has.",
    "Your own chances",
    "open",
    "How likely the next season is a rainy one, Summer 2 or Autumn 1. 0%: only Winter 1 to Spring 1 come. A % in Season chances goes first.",
    "How long ground stays bare that a helicopter, a fire or an explosion cleared of snow. Close to you, Bubble can keep it longer.",
    "How long the tracks of others stay, while no snow falls. Close to you, Bubble can keep them longer. Shorter is lighter for slow PCs.",
    "How long the tracks of others stay, while snow falls. Close to you, Bubble can keep them longer.",
    "How long tracks close to you stay, while no snow falls. Where they stay longer anyway, that counts.",
    "How long tracks close to you stay, while snow falls. Where they stay longer anyway, that counts.",
    "How long your own tracks stay, while no snow falls. As others: see Others' tracks stay. Close to you, Bubble can keep them longer.",
    "How long your own tracks stay, while snow falls. As others: see Others' tracks, snowing. Close to you, Bubble can keep them longer.",
    "How often a rain in the snow season is snow instead. 100%: every time. It falls only where rain would: see Rain fix.",
    "In-game time until a rain has made the roads all wet, the same in every rain. Puddles take 2.5 times as long to fill.",
    "In-game time until roads are dry after rain, the same in every weather and in a sleep. Puddles take 2.5 times as long.",
    "It never rains now: Rain and Thunderstorms are at 0%. To use this, raise one of them.",
    "It snows in every weather all year now. To use this, lower Snow in dry weather.",
    "No snow falls now. To use this, raise Rain falls as snow or Snow in dry weather.",
    "No snow falls now. To use this, raise Snow instead of rain or Snow in dry weather.",
    "No snow lies or falls now. To use this, turn Snow on the ground on.",
    "Nothing clears the asphalt now. To use this, set Worn streets to bare asphalt.",
    "On: ground that is cleared of snow is dark and wet, and beside busy streets the snow is gray slush. Off: the ground is dry and the snow stays white.",
    "On: rain falls in every wet weather, and gets stronger and weaker. Off: only where the game or your launcher has it. With this on, turn your launcher's Rain Fix off.",
    "On: roads are dry after 30 in-game minutes in the sun, and up to an hour under clouds and at night. Off: always after the time below.",
    "On: roads are wet after 5 in-game minutes of rain, 3 in heavy rain and storms, 15 in showers. Off: always after the time below.",
    "On: tires only press the snow, however often they pass. Off: passing more than once clears it. Worn streets can clear busy streets either way.",
    "Only one season comes now. To use this, let others come in Season chances.",
    "Only rainy seasons come now. To use this, change Season chances or Rainy season chance.",
    "Parked cars are as white as the ground, others get snow as it falls. Driving blows it off. Without tire tracks all cars are alike.",
    "Season chances decides alone now. To use this, set a rainy and a dry season to on there, with less than 100% in all.",
    "Snow all day on 24, 25 and 26 December by your PC's date, in every weather and also with Snow off.",
    "Snow is for winter only, and no winter comes. To use this, set Snow to every season.",
    "The weather decides this. To choose a time, turn Drying by weather off.",
    "The weather decides this. To choose a time, turn Wetting by weather off.",
    "This season is off. To use this, turn it on.",
    "This season never comes now. To use this, change Season chances or Rainy season chance.",
    "Which of the eight seasons come. On: as often as Season mode has it. %: this often. Over 100% in all, each gets less.",
    "You, people and animals leave footprints, and marks where they lie. Sidewalks also get some by Worn streets.",
    "Rain outside the two rainy seasons. 100%: winter 5%, spring 7-10%, Summer 1 15% of the time.",
    "Slow motion",
    "75% speed",
    "50% speed",
    "25% speed",
    "10% speed",
    "How fast the game goes on while this menu is open. Rain and snow in weather previews still fall at normal speed.",
    "A new season now, with another day's weather.",
    "Choose it to see it at once. It stays until you switch it off.",
    "Hold the first, press the last. Choose it, then press your own. Left and right: a few common ones.",
    "What time it is now, and how long days and nights last.",
    "Time of day",
    "Left and right: pick a time. Then choose it to set the clock. Past midnight the date changes too.",
    "set the clock",
    "How the seasons change, how long each lasts, and a new one at once.",
    "How the weather changes, how much rain and storms there are, and a preview of each weather.",
    "Hurricanes are off. Turn them on in Weather, Weather chances.",
    "Off: this season never comes. How often it comes: see Season chances in Season settings.",
    "On: it can bring snow.",
    "On: it can come in free roam.",
    "Opens this menu. Choose it, then press the key you want. Left and right: a few common ones.",
    "Neon lights",
    "Settings",
    "The key that opens this menu, its size, place and look, and a reset.",
    "On: this menu glows like a neon sign. Off: only thin, plain lines, which is lighter for slow PCs.",
    "Slippery: {}",
    "None on",
    "{} on",
    "When snow lies and falls, how much of it, and the tracks in it.",
    "reset",
    "section",
    "shuffle",
];

#[cfg(test)]
pub(crate) static MISSING: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// `text` in the menu's language.
pub(crate) fn tr(text: &str) -> &str {
    #[cfg(test)]
    if table(now()).is_some_and(|t| !t.contains_key(text)) {
        MISSING.lock().unwrap().push(text.to_owned());
    }
    table(now()).and_then(|t| t.get(text).copied()).unwrap_or(text)
}

/// [`tr`] of a text with `{}` in it, filled in order.
pub(crate) fn fill(text: &str, with: &[&str]) -> String {
    let mut out = String::new();
    let mut with = with.iter();
    for (i, part) in tr(text).split("{}").enumerate() {
        if i > 0 {
            out.push_str(with.next().copied().unwrap_or_default());
        }
        out.push_str(part);
    }
    out
}

/// "Summer 2" and the like.
pub(crate) fn season(english: &str) -> String {
    match english.rsplit_once(' ') {
        Some((name, n)) => format!("{} {n}", tr(name)),
        None => tr(english).to_owned(),
    }
}

/// A letter in upper case, by the rules of the menu's language.
pub(crate) fn upper(letter: char) -> String {
    if letter == 'i' && CODES[now()] == "tr" { "İ".to_owned() } else { letter.to_uppercase().collect() }
}

/// The name of choice `v` of the language itself.
pub(crate) fn name(v: u8) -> String {
    match usize::from(v) {
        0 => format!("{} ({})", tr("auto"), NAMES[available(of_windows(), OFFERED)]),
        n => NAMES[available(n, OFFERED)].to_owned(),
    }
}

/// About how wide `text` is, in its own height; rather more than less.
pub(crate) fn width(text: &str) -> f32 {
    text.chars()
        .map(|c| match c {
            '\u{1100}'..='\u{11FF}' | '\u{2E80}'..='\u{D7FF}' | '\u{F900}'..='\u{FFEF}' => 1.0,
            'i' | 'j' | 'l' | 'ı' | 'І' | 'і' | 'ї' | 'I' | 'İ' | ' ' | '.' | ',' | ':' | ';' | '|' | '!' | '\'' | '(' | ')' | '-' | '/' | 'f' | 't' | 'r' => 0.325,
            'm' | 'w' | 'M' | 'W' | '%' | 'ш' | 'щ' | 'ж' | 'ю' | 'ы' | 'Ш' | 'Щ' | 'Ж' | 'Ю' | 'М' | 'м' | 'ф' => 0.87,
            c if c.is_uppercase() => 0.71,
            _ => 0.59,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_match_the_common_keys_and_review_status() {
        assert_eq!(CODES.len(), NAMES.len());
        assert_eq!(CODES.len(), TEXTS.len() + 2);
        assert_eq!(&OFFERED[..2], &["auto", "en"]);
        for (i, code) in CODES.iter().enumerate() {
            assert!(!CODES[..i].contains(code), "duplicate language: {code}");
        }
        for (i, code) in OFFERED.iter().enumerate() {
            assert!(CODES.contains(code) && !OFFERED[..i].contains(code), "{code}");
        }
        let keys: Vec<&str> = TEXTS[0].lines().map(|l| l.split_once(" = ").unwrap().0)
            .filter(|key| !AWAITING.contains(key)).collect();
        for (i, text) in TEXTS.iter().enumerate() {
            let code = CODES[i + 2];
            let translated = table(i + 2).unwrap();
            let mut keys = keys.clone();
            keys.extend(AWAITING.iter().copied().filter(|key| OFFERED.contains(&code) || translated.contains_key(key)));
            let lines: Vec<_> = text.lines().map(|l| l.split_once(" = ").unwrap()).collect();
            assert_eq!(lines.iter().map(|l| l.0).collect::<Vec<_>>(), keys, "{code}");
            assert_eq!(translated.len(), keys.len(), "{code}");
            for (en, to) in lines {
                assert!(!to.trim().is_empty() && to.trim() == to, "{code}: {en}");
                for mark in ["{}", "|"] {
                    assert_eq!(en.matches(mark).count(), to.matches(mark).count(), "{code}: {en}");
                }
            }
        }
        assert!(table(0).is_none() && table(1).is_none());
    }

    /// One that nothing says any more is to leave the files, but for these: they do as soon as the files are gone over.
    #[test]
    fn every_text_is_said() {
        const KEPT: [&str; 1] = ["Snow strength"];
        let said = [
            include_str!("menu.rs"), include_str!("settings.rs"), include_str!("inputs.rs"), include_str!("update.rs"), include_str!("lib.rs"), include_str!("sky.rs"),
        ];
        for (text, _) in TEXTS[0].lines().filter_map(|l| l.split_once(" = ")).filter(|(t, _)| !AWAITING.contains(t)) {
            assert!(said.iter().any(|s| s.contains(&format!("\"{text}\""))) != KEPT.contains(&text), "{text}");
        }
    }

    /// Move a key to the common base once every table has it.
    #[test]
    fn additional_keys_are_unique_and_used() {
        let said = [include_str!("menu.rs"), include_str!("settings.rs"), include_str!("inputs.rs"), include_str!("update.rs"), include_str!("wonders.rs")];
        for (i, text) in AWAITING.iter().enumerate() {
            assert!(!AWAITING[..i].contains(text) && said.iter().any(|s| s.contains(&format!("\"{text}\""))), "{text}");
        }
    }

    #[test]
    fn only_reviewed_languages_are_offered() {
        let offered = &["auto", "en", "ja"];
        let ja = from_id(0x0411);
        let fr = from_id(0x040C);
        assert_eq!(available(ja, offered), ja);
        assert_eq!(available(fr, offered), EN);
        assert_eq!(available(usize::MAX, offered), EN);
        assert_eq!(next_in(0, -1, offered), ja as u8);
        assert_eq!(next_in(ja as u8, 1, offered), 0);
        assert_eq!(next_in(fr as u8, 1, offered), ja as u8);
        assert_eq!(next_in(ja as u8, -1, offered), EN as u8);
    }

    #[test]
    fn windows_languages_are_known() {
        for (id, code) in [(0x040C, "fr"), (0x0C0C, "fr"), (0x0415, "pl"), (0x0409, "en"), (0x0416, "pt-BR"), (0x040E, "hu"), (0x0804, "zh-CN"), (0x041D, "en")] {
            assert_eq!(CODES[from_id(id)], code);
        }
    }
}
