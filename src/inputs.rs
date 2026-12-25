//! What opens the menu: a key and a pad combination, by the names they have in
//! `DynamicWeatherSeasons.ini`. The menu offers a few; the file takes any.

use std::sync::Mutex;

use crate::pad::*;

/// Offered by the menu; one only the file has is kept beside them.
const KEYS: [&str; 5] = ["F12", "F3", "Home", "End", "Page Down"];
const PADS: [&str; 5] = ["R1 + Left", "R1 + Right", "R1 + Down", "L1 + Left", "off"];

const KEY_NAMES: &[(&str, u32)] = &[
    ("off", 0), ("Backspace", 0x08), ("Tab", 0x09), ("Enter", 0x0D), ("Pause", 0x13), ("Caps Lock", 0x14), ("Space", 0x20),
    ("Page Up", 0x21), ("Page Down", 0x22), ("End", 0x23), ("Home", 0x24), ("Left", 0x25), ("Up", 0x26), ("Right", 0x27),
    ("Down", 0x28), ("Insert", 0x2D), ("Delete", 0x2E), ("Num *", 0x6A), ("Num +", 0x6B), ("Num -", 0x6D), ("Num .", 0x6E),
    ("Num /", 0x6F), ("Scroll Lock", 0x91),
];
/// The keys that work the menu: they cannot open it too.
const TAKEN: [u32; 6] = [0x08, 0x0D, 0x25, 0x26, 0x27, 0x28];

/// Pad buttons, each with its Xbox name.
const BUTTONS: &[(&str, u32)] = &[
    ("Up", UP), ("Down", DOWN), ("Left", LEFT), ("Right", RIGHT), ("Cross", A), ("A", A), ("Circle", B), ("B", B),
    ("Square", X), ("X", X), ("Triangle", Y), ("Y", Y), ("L1", L1), ("LB", L1), ("R1", R1), ("RB", R1), ("L2", L2), ("LT", L2),
    ("R2", R2), ("RT", R2), ("L3", L3), ("LS", L3), ("R3", R3), ("RS", R3), ("Create", SHARE), ("Share", SHARE), ("View", SHARE),
    ("Options", OPTIONS), ("Menu", OPTIONS), ("Touchpad", TOUCH),
];

/// `Page Down`, `pagedown` and `PAGE_DOWN` are one name.
fn plain(name: &str) -> String {
    name.chars().filter(|c| !matches!(c, ' ' | '_')).collect::<String>().to_ascii_lowercase()
}

/// The virtual-key code of a key's name (0: none), if it is one that can open the menu.
fn key_code(name: &str) -> Option<u32> {
    let want = plain(name);
    let code = if let Some(&(_, code)) = KEY_NAMES.iter().find(|(n, _)| plain(n) == want) {
        code
    } else if let Some(n) = want.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
        (1..=24).contains(&n).then_some(0x6F + n)?
    } else if let Some(n) = want.strip_prefix("num").and_then(|n| n.parse::<u32>().ok()) {
        (n <= 9).then_some(0x60 + n)?
    } else if want.len() == 1 && want.as_bytes()[0].is_ascii_alphanumeric() {
        u32::from(want.as_bytes()[0].to_ascii_uppercase())
    } else {
        want.strip_prefix("0x").and_then(|h| u32::from_str_radix(h, 16).ok()).filter(|&v| v > 6 && v < 0xFF)?
    };
    (!TAKEN.contains(&code)).then_some(code)
}

/// (held, pressed) of `R1 + Left` or of one button: the last one is pressed
/// while the others are held. `off`: never.
fn combo(name: &str) -> Option<(u32, u32)> {
    if plain(name) == "off" {
        return Some((0, 0));
    }
    let mut bits = Vec::new();
    for part in name.split('+') {
        let want = plain(part);
        bits.push(BUTTONS.iter().find(|(n, _)| plain(n) == want)?.1);
    }
    let press = bits.pop()?;
    let hold = bits.iter().fold(0, |all, b| all | b);
    // One button alone that the menu itself uses would close it at every step.
    (hold & press == 0 && bits.len() <= 2 && (hold != 0 || press & NAV == 0)).then_some((hold, press))
}

struct Inputs {
    key: String,
    code: u32,
    pad: String,
    combo: (u32, u32),
    /// The file's own, when the menu does not offer them.
    own_key: Option<String>,
    own_pad: Option<String>,
}

static INPUTS: Mutex<Inputs> = Mutex::new(Inputs {
    key: String::new(),
    code: 0x7B,
    pad: String::new(),
    combo: (R1, LEFT),
    own_key: None,
    own_pad: None,
});

fn with<R>(f: impl FnOnce(&mut Inputs) -> R) -> R {
    let mut i = INPUTS.lock().unwrap_or_else(|e| e.into_inner());
    if i.key.is_empty() {
        i.key = KEYS[0].to_owned();
        i.pad = PADS[0].to_owned();
    }
    f(&mut i)
}

/// Takes a key by name; false (and no change) when it is not one.
pub(crate) fn set_key(name: &str) -> bool {
    let Some(code) = key_code(name) else { return false };
    with(|i| {
        let offered = KEYS.iter().find(|k| plain(k) == plain(name));
        i.key = offered.map_or_else(|| name.trim().to_owned(), |k| (*k).to_owned());
        i.code = code;
        if offered.is_none() {
            i.own_key = Some(i.key.clone());
        }
    });
    true
}

/// Takes a pad combination by name; false (and no change) when it is not one.
pub(crate) fn set_pad(name: &str) -> bool {
    let Some(bits) = combo(name) else { return false };
    with(|i| {
        let offered = PADS.iter().find(|p| plain(p) == plain(name));
        i.pad = offered.map_or_else(|| name.trim().to_owned(), |p| (*p).to_owned());
        i.combo = bits;
        if offered.is_none() {
            i.own_pad = Some(i.pad.clone());
        }
    });
    true
}

fn next(offered: &[&str], own: Option<String>, now: &str, by: i32) -> String {
    let mut all: Vec<String> = offered.iter().map(|s| (*s).to_owned()).collect();
    all.extend(own);
    let at = all.iter().position(|s| s == now).unwrap_or(0) as i32;
    all[(at + by).rem_euclid(all.len() as i32) as usize].clone()
}

/// The menu's row: the next key offered.
pub(crate) fn step_key(by: i32) {
    let to = with(|i| next(&KEYS, i.own_key.clone(), &i.key, by));
    set_key(&to);
}

pub(crate) fn step_pad(by: i32) {
    let to = with(|i| next(&PADS, i.own_pad.clone(), &i.pad, by));
    set_pad(&to);
}

pub(crate) fn key() -> (String, u32) {
    with(|i| (i.key.clone(), i.code))
}

pub(crate) fn pad() -> (String, (u32, u32)) {
    with(|i| (i.pad.clone(), i.combo))
}

pub(crate) fn defaults() -> (&'static str, &'static str) {
    (KEYS[0], PADS[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_read_as_people_write_them() {
        assert_eq!(key_code("F12"), Some(0x7B));
        assert_eq!(key_code(" f1 "), Some(0x70));
        assert_eq!(key_code("page_down"), Some(0x22));
        assert_eq!((key_code("k"), key_code("5"), key_code("Num 5"), key_code("num+")), (Some(0x4B), Some(0x35), Some(0x65), Some(0x6B)));
        assert_eq!((key_code("0xDC"), key_code("off")), (Some(0xDC), Some(0)));
        for bad in ["", "F25", "F0", "Enter", "left", "banana", "0x01", "0xFFF", "ż"] {
            assert_eq!(key_code(bad), None, "{bad}");
        }
        assert_eq!(combo("R1 + Left"), Some((R1, LEFT)));
        assert_eq!(combo("rb+left"), Some((R1, LEFT)));
        assert_eq!(combo("L1 + R1 + Square"), Some((L1 | R1, X)));
        assert_eq!(combo("Touchpad"), Some((0, TOUCH)));
        assert_eq!(combo("L3 + R3"), Some((L3, R3)), "the file takes it, the menu does not offer it");
        for bad in ["", "R1 +", "Left", "Cross", "R1 + R1", "R1 + Nose", "L1+R1+L2+R2"] {
            assert_eq!(combo(bad), None, "{bad}");
        }
        assert!(KEYS.iter().all(|k| key_code(k).is_some()) && PADS.iter().all(|p| combo(p).is_some()));
        assert!(!PADS.contains(&"L3 + R3"));
        // One of the file's own stays in the menu's round.
        assert_eq!(next(&PADS, Some("L2 + Up".into()), "off", 1), "L2 + Up");
        assert_eq!(next(&PADS, Some("L2 + Up".into()), "L2 + Up", 1), PADS[0]);
        assert_eq!(next(&PADS, None, PADS[0], -1), "off");
    }
}
