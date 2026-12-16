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

/// [`tr`] in capitals, for a heading.
pub(crate) fn heading(text: &str) -> String {
    let text = tr(text);
    if CODES[now()] == "tr" { text.replace('i', "İ").to_uppercase() } else { text.to_uppercase() }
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

/// `text` in at most two lines, the first no wider than `most` (as [`width`]).
pub(crate) fn wrap(text: &str, most: f32) -> [String; 2] {
    if let Some((a, b)) = text.split_once('|') {
        return [a.to_owned(), b.to_owned()];
    }
    if width(text) <= most {
        return [text.to_owned(), String::new()];
    }
    // The last place to break at that still fits: a space, or after any
    // character where words have none.
    let wide = |c: char| c >= '\u{2E80}';
    let mut at = None;
    let mut last = None;
    for (i, c) in text.char_indices() {
        if width(&text[..i]) > most {
            break;
        }
        let no_start = "。、,.:)?!".contains(c);
        if c == ' ' || (i > 0 && !no_start && wide(c) && last.is_some_and(wide)) {
            at = Some(i);
        }
        last = Some(c);
    }
    match at {
        Some(i) => [text[..i].to_owned(), text[i..].trim_start().to_owned()],
        None => [text.to_owned(), String::new()],
    }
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

    #[test]
    fn windows_languages_are_known() {
        for (id, code) in [(0x040C, "fr"), (0x0C0C, "fr"), (0x0415, "pl"), (0x0409, "en"), (0x0416, "pt-BR"), (0x040E, "hu"), (0x0804, "zh-CN"), (0x041D, "en")] {
            assert_eq!(CODES[from_id(id)], code);
        }
    }

    #[test]
    fn long_texts_wrap() {
        assert_eq!(wrap("short", 10.0), ["short", ""]);
        assert_eq!(wrap("one|two", 1.0), ["one", "two"]);
        let [a, b] = wrap("a text that is rather long for it", 12.0);
        assert!(width(&a) <= 12.0 && format!("{a} {b}") == "a text that is rather long for it");
        let [a, b] = wrap("天気を選んですぐに確認できます。", 8.0);
        assert_eq!((a.chars().count(), format!("{a}{b}")), (8, "天気を選んですぐに確認できます。".to_owned()));
    }
}
