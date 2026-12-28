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
/// Whether the menu is in English whatever `menu_language` says, and does not offer the choice. As long as many texts have
/// no translation, any other language would be a mixture of two. The value in the ini is kept; tests have all languages.
const ENGLISH_ONLY: bool = !cfg!(test);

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
    if ENGLISH_ONLY {
        return EN;
    }
    match usize::from(crate::settings::value(crate::settings::LANGUAGE)) {
        0 => of_windows(),
        n => n.min(CODES.len() - 1),
    }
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

/// Texts that are in English in every language until they are translated.
#[cfg(test)]
pub(crate) const AWAITING: &[&str] = &[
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
    "Hold one or two buttons, press one more, let go. Esc: leave it as it is.",
    "How far around you snow is seen to fall. Less is lighter for slow PCs. More may need a restart.",
    "How far around you tracks stay longer, while no snow falls.",
    "How far around you tracks stay longer, while snow falls.",
    "How far you see rain, how fast it falls, and how fast roads get wet and dry.",
    "How far you see the tracks of wheels in the snow, and how long they stay.",
    "How fast the rain falls. 100%: near you as fast as in the game.",
    "How likely the next season is one of the two rainy ones: Summer 2 or Autumn 1.",
    "How long ground stays bare that a helicopter, a fire or an explosion cleared of snow.",
    "How long the day (06:00 to 20:00) lasts. 50%: half as long. 200%: twice as long.",
    "How long the night (20:00 to 06:00) lasts. 50%: half as long. 200%: twice as long.",
    "How long the tracks of others stay until snow covers them. Shorter is lighter for slow PCs.",
    "How long the tracks of others stay while snow falls.",
    "How long tracks close to you stay, while no snow falls.",
    "How long tracks close to you stay, while snow falls.",
    "How long your own tracks stay while snow falls. As others: see Others' tracks, snowing.",
    "How long your own tracks stay, on foot and in a vehicle. As others: see Others' tracks stay.",
    "How low a helicopter must be to blow snow away. The lower it is, the stronger it blows.",
    "How many flakes fall. Fewer is lighter for slow PCs. More may reach less far until a restart.",
    "How much of the time is cloudy. Default: unchanged. Less: about half. Over 100% in all, each gets less.",
    "How much of the time is foggy. Default: unchanged. Less: about half. Over 100% in all, each gets less.",
    "How much of the time it rains. Default: unchanged. Over 100% in all, each gets less.",
    "How much of the time there are storms. Default: unchanged. Over 100% in all, each gets less.",
    "How much rain, storms, fog and clouds there are, and how often hurricanes come.",
    "How much snow flies off cars as they drive. The less snow is left on them, the less flies off.",
    "How often a rain in the snow season is snow instead. 100%: every time.",
    "In-game days until a new season. It is picked at 06:00 and comes at night, in a sleep or on a load.",
    "In-game time until a rain has made the roads all wet. Puddles take 2.5 times as long to fill.",
    "In-game time until roads are dry after rain, also in a sleep. Puddles take 2.5 times as long.",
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
    "On: the time above is for sunny weather. Clouds take up to 1.5 times as long, the rest and night twice.",
    "On: tires only press the snow, however often they pass. Off: passing more than once clears it.",
    "On: weathers made for missions come in free roam too. Switch each one on or off below.",
    "Pick a weather and see it at once, at normal speed. It stays until you switch it off here.",
    "Press the new key now. Esc: leave it as it is.",
    "Rain falls in every wet weather, and gets stronger and weaker. Turn your launcher's Rain Fix off.",
    "Rare: now and then, most in Autumn 1. %: the chance each day. Per season: see Weathers of each season.",
    "Saved. It opens and closes the menu from now on.",
    "See each of the game's weathers for this season.",
    "See each weather made for a mission.",
    "Shift, Ctrl, Alt and Windows cannot open the menu. Press another key, or Esc.",
    "Something happens between any two clear skies: rain, a storm, fog or wind.",
    "The clock at the top of this menu: the game's time, your PC's, or both.",
    "The game has none in this season. For it, set Weathers from to every season.",
    "The menu itself uses this button. Hold another one with it, such as R1.",
    "The menu itself uses this key. Press another one, or Esc.",
    "The menu's language. Auto: the language of Windows.",
    "The story changes the season, as in the game. The weather still changes by itself.",
    "The weather follows the game's own schedule. Weather chances can change it.",
    "Their season: each season has the weathers the game gives it. Every season: storms in winter too.",
    "This key cannot open the menu. Press another one, or Esc.",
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
    "Which of the eight seasons come, and how often.",
    "Which weathers this season can have, and whether it comes at all.",
    "White ground for the whole snow season, not only in snowfall. It shows after about half a minute.",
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
    "Parked cars are as white as the ground, others get snow as it falls. Driving blows it off.",
    "Season settings",
    "Snow is off. To use this, set Snow to every season or to winter only.",
    "Snow on 24, 25 and 26 December by your PC's date, also with Snow off.",
    "Snow on the ground is off. To use this, turn it on.",
    "Tire tracks are off. To use this, turn them on.",
    "What kind of snow falls, how much, how fast and how far around you.",
    "Which of the dry weathers can bring snow.",
    "Which seasons come, how often, and which weathers each of them has.",
    "You, people and animals leave footprints, and marks where they lie.",
    "Your own chances",
    "open",
    "Slow motion",
    "75% speed",
    "50% speed",
    "25% speed",
    "10% speed",
    "How fast the game goes on while this menu is open. Weather previews always run at normal speed.",
    "A new season now, with another day's weather.",
    "Choose it to see it at once. It stays until you switch it off.",
    "Hold the first, press the last. Choose it, then press your own. Left and right: a few common ones.",
    "How long days and nights last.",
    "How the seasons change, how long each lasts, and a new one at once.",
    "How the weather changes, how much rain and storms there are, and a preview of each weather.",
    "Hurricanes are off. Turn them on in Weather, Weather chances.",
    "Off: this season never comes. How often it comes: see Season chances in Season settings.",
    "On: it can bring snow.",
    "On: it can come in free roam.",
    "Opens this menu. Choose it, then press the key you want. Left and right: a few common ones.",
    "Picture",
    "Settings",
    "The key that opens this menu, its size, place and picture, and a reset.",
    "The picture at the left of this menu. It shows the weather.",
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
        0 => format!("{} ({})", tr("auto"), NAMES[of_windows()]),
        n => NAMES[n.min(NAMES.len() - 1)].to_owned(),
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
    fn every_language_has_every_text() {
        assert_eq!((CODES.len(), NAMES.len(), TEXTS.len()), (17, 17, 15));
        let keys: Vec<&str> = TEXTS[0].lines().map(|l| l.split_once(" = ").unwrap().0).collect();
        for (i, text) in TEXTS.iter().enumerate() {
            let code = CODES[i + 2];
            let lines: Vec<_> = text.lines().map(|l| l.split_once(" = ").unwrap()).collect();
            assert_eq!(lines.iter().map(|l| l.0).collect::<Vec<_>>(), keys, "{code}");
            assert_eq!(table(i + 2).unwrap().len(), keys.len(), "{code}");
            for (en, to) in lines {
                assert!(!to.trim().is_empty() && to.trim() == to, "{code}: {en}");
                for mark in ["{}", "|"] {
                    assert_eq!(en.matches(mark).count(), to.matches(mark).count(), "{code}: {en}");
                }
            }
        }
        assert!(table(0).is_none() && table(1).is_none());
    }

    /// One that nothing says any more is to leave the files.
    #[test]
    fn every_text_is_said() {
        let said = [
            include_str!("menu.rs"), include_str!("settings.rs"), include_str!("inputs.rs"), include_str!("update.rs"), include_str!("lib.rs"), include_str!("sky.rs"),
        ];
        for (text, _) in TEXTS[0].lines().filter_map(|l| l.split_once(" = ")) {
            assert!(said.iter().any(|s| s.contains(&format!("\"{text}\""))), "{text}");
        }
    }

    /// One that was translated, or that nothing says any more, is to leave the list.
    #[test]
    fn what_awaits_translation_is_said_and_in_english() {
        let said = [include_str!("menu.rs"), include_str!("settings.rs"), include_str!("inputs.rs"), include_str!("update.rs")];
        for (i, text) in AWAITING.iter().enumerate() {
            assert!(!AWAITING[..i].contains(text) && said.iter().any(|s| s.contains(&format!("\"{text}\""))), "{text}");
            assert!((0..CODES.len()).filter_map(table).all(|t| !t.contains_key(text)), "{text}");
        }
    }

    #[test]
    fn windows_languages_are_known() {
        for (id, code) in [(0x040C, "fr"), (0x0C0C, "fr"), (0x0415, "pl"), (0x0409, "en"), (0x0416, "pt-BR"), (0x040E, "hu"), (0x0804, "zh-CN"), (0x041D, "en")] {
            assert_eq!(CODES[from_id(id)], code);
        }
    }
}
