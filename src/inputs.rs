//! What opens the menu, and what turns its slow motion off and on while it is open: a key each, and a pad combination or a
//! button, by the names they have in `DynamicWeatherSeasons.ini`. The menu offers a few; the file takes any.

use std::sync::Mutex;

use crate::pad::*;

/// What a key or a combination is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum For {
    Menu,
    Slow,
}

impl For {
    fn other(self) -> For {
        if self == For::Menu { For::Slow } else { For::Menu }
    }
}

/// Offered by the menu for each of them, the default first; one only the file has is kept beside them.
const KEYS: [&[&str]; 2] = [&["F12", "F3", "Home", "End", "Page Down"], &["T", "Tab", "F2", "F4", "off"]];
const PADS: [&[&str]; 2] = [&["R1 + Right", "R1 + Left", "R1 + Down", "L1 + Left", "off"], &["Triangle", "L3", "R3", "Touchpad", "off"]];

const KEY_NAMES: &[(&str, u32)] = &[
    ("off", 0), ("Backspace", 0x08), ("Tab", 0x09), ("Enter", 0x0D), ("Pause", 0x13), ("Caps Lock", 0x14), ("Space", 0x20),
    ("Page Up", 0x21), ("Page Down", 0x22), ("End", 0x23), ("Home", 0x24), ("Left", 0x25), ("Up", 0x26), ("Right", 0x27),
    ("Down", 0x28), ("Insert", 0x2D), ("Delete", 0x2E), ("Num *", 0x6A), ("Num +", 0x6B), ("Num -", 0x6D), ("Num .", 0x6E),
    ("Num /", 0x6F), ("Scroll Lock", 0x91),
];
/// The keys that work the menu: they cannot open it too.
const TAKEN: [u32; 6] = [0x08, 0x0D, 0x25, 0x26, 0x27, 0x28];
/// Delete, E and Q work it too. A file that has one of them already keeps it.
const ALSO: [u32; 3] = [0x2E, 0x45, 0x51];
const ESC: u32 = 0x1B;
/// Shift, Ctrl, Alt and the Windows keys: held together with others, by the game and by Windows.
const HELD_ONES: [u32; 11] = [0x10, 0x11, 0x12, 0x5B, 0x5C, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5];

/// Pad buttons, each with its Xbox name.
const BUTTONS: &[(&str, u32)] = &[
    ("Up", UP), ("Down", DOWN), ("Left", LEFT), ("Right", RIGHT), ("Cross", A), ("A", A), ("Circle", B), ("B", B),
    ("Square", X), ("X", X), ("Triangle", Y), ("Y", Y), ("L1", L1), ("LB", L1), ("R1", R1), ("RB", R1), ("L2", L2), ("LT", L2),
    ("R2", R2), ("RT", R2), ("L3", L3), ("LS", L3), ("R3", R3), ("RS", R3), ("Create", SHARE), ("Share", SHARE), ("View", SHARE),
    ("Options", OPTIONS), ("Menu", OPTIONS), ("Touchpad", TOUCH),
];

/// The buttons that cannot open the menu alone: the menu itself uses them, so each step in it would close it. L1 and R1
/// can, though it uses them too: the one that opens it then only closes it.
const NOT_ALONE: u32 = UP | DOWN | LEFT | RIGHT | A | B | X;
/// Slow motion has one button alone: of those that the menu does not use, and that can be kept from the game whole.
const FOR_SLOW: u32 = Y | L3 | R3 | SHARE | TOUCH;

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
fn combo(of: For, name: &str) -> Option<(u32, u32)> {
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
    let fits = match of {
        For::Menu => hold & press == 0 && bits.len() <= 2 && (hold != 0 || press & NOT_ALONE == 0),
        For::Slow => bits.is_empty() && press & FOR_SLOW != 0,
    };
    fits.then_some((hold, press))
}

/// Why a key or a combination pressed in the menu is not taken.
pub(crate) const REFUSED: [&str; 8] = [
    "The menu itself uses this key. Press another one, or Esc.",
    "Shift, Ctrl, Alt and Windows cannot be used here. Press another key, or Esc.",
    "This key cannot be used here. Press another one, or Esc.",
    "The menu itself uses this button. Hold another one with it, such as R1.",
    "Three buttons at most. Try again, or press Esc.",
    "This opens the menu already. Press something else, or Esc.",
    "This is for slow motion already. Press something else, or Esc.",
    "This takes one button that the menu does not use itself. Press another one, or Esc.",
];

fn taken_by(other: For) -> &'static str {
    REFUSED[if other == For::Menu { 5 } else { 6 }]
}

/// The name of a key that was pressed, as [`set_key`] takes it, or why it cannot be the one for that.
pub(crate) fn name_of_key(of: For, code: u32) -> Result<String, &'static str> {
    if code != 0 && key(of.other()).1 == code {
        return Err(taken_by(of.other()));
    }
    if TAKEN.contains(&code) || ALSO.contains(&code) {
        return Err(REFUSED[0]);
    }
    if HELD_ONES.contains(&code) {
        return Err(REFUSED[1]);
    }
    let name = match code {
        _ if code != 0 && KEY_NAMES.iter().any(|k| k.1 == code) => KEY_NAMES.iter().find(|k| k.1 == code).map(|k| k.0.to_owned()).unwrap_or_default(),
        0x70..=0x87 => format!("F{}", code - 0x6F),
        0x60..=0x69 => format!("Num {}", code - 0x60),
        0x30..=0x39 | 0x41..=0x5A => char::from(code as u8).to_string(),
        _ => format!("0x{code:02X}"),
    };
    if key_code(&name) == Some(code) { Ok(name) } else { Err(REFUSED[2]) }
}

/// The name of the combination of `buttons`, held in this order, as [`set_pad`] takes it, or why it cannot be the one for
/// that.
pub(crate) fn name_of_pad(of: For, buttons: &[u32]) -> Result<String, &'static str> {
    if buttons.len() > 3 {
        return Err(REFUSED[4]);
    }
    let name = |bit: &u32| BUTTONS.iter().find(|b| b.1 == *bit).map_or("", |b| b.0);
    let name = buttons.iter().map(name).collect::<Vec<_>>().join(" + ");
    match combo(of, &name) {
        None => Err(REFUSED[if of == For::Menu { 3 } else { 7 }]),
        Some(bits) if bits == pad(of.other()).1 => Err(taken_by(of.other())),
        Some(_) => Ok(name),
    }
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

const NOT_YET: Inputs = Inputs { key: String::new(), code: 0, pad: String::new(), combo: (0, 0), own_key: None, own_pad: None };
static INPUTS: Mutex<[Inputs; 2]> = Mutex::new([NOT_YET; 2]);

fn with<R>(of: For, f: impl FnOnce(&mut Inputs) -> R) -> R {
    let mut all = INPUTS.lock().unwrap_or_else(|e| e.into_inner());
    let i = &mut all[of as usize];
    if i.key.is_empty() {
        let (key, pad) = defaults(of);
        (i.key, i.code) = (key.to_owned(), key_code(key).unwrap_or(0));
        (i.pad, i.combo) = (pad.to_owned(), combo(of, pad).unwrap_or((0, 0)));
    }
    f(i)
}

/// Takes a key by name; false (and no change) when it is not one.
pub(crate) fn set_key(of: For, name: &str) -> bool {
    let Some(code) = key_code(name).filter(|code| of == For::Menu || !ALSO.contains(code) && *code != ESC) else { return false };
    with(of, |i| {
        let offered = KEYS[of as usize].iter().find(|k| plain(k) == plain(name));
        i.key = offered.map_or_else(|| name.trim().to_owned(), |k| (*k).to_owned());
        i.code = code;
        if offered.is_none() {
            i.own_key = Some(i.key.clone());
        }
    });
    true
}

/// Takes a pad combination by name; false (and no change) when it is not one.
pub(crate) fn set_pad(of: For, name: &str) -> bool {
    let Some(bits) = combo(of, name) else { return false };
    with(of, |i| {
        let offered = PADS[of as usize].iter().find(|p| plain(p) == plain(name));
        i.pad = offered.map_or_else(|| name.trim().to_owned(), |p| (*p).to_owned());
        i.combo = bits;
        if offered.is_none() {
            i.own_pad = Some(i.pad.clone());
        }
    });
    true
}

/// The one after `now` among those offered and the file's own, or before it, that is `free`.
fn next(offered: &[&str], own: Option<String>, now: &str, by: i32, free: impl Fn(&str) -> bool) -> String {
    let mut all: Vec<String> = offered.iter().map(|s| (*s).to_owned()).collect();
    all.extend(own);
    let at = all.iter().position(|s| s == now).unwrap_or(0) as i32;
    let mut round = (1..=all.len() as i32).map(|i| &all[(at + by * i).rem_euclid(all.len() as i32) as usize]);
    round.find(|name| free(name)).cloned().unwrap_or_else(|| now.to_owned())
}

/// The menu's row: the next key offered.
pub(crate) fn step_key(of: For, by: i32) {
    let other = key(of.other()).1;
    let free = |name: &str| other == 0 || key_code(name) != Some(other);
    let to = with(of, |i| next(KEYS[of as usize], i.own_key.clone(), &i.key, by, free));
    set_key(of, &to);
}

pub(crate) fn step_pad(of: For, by: i32) {
    let other = pad(of.other()).1;
    let free = |name: &str| combo(of, name).is_some_and(|bits| bits == (0, 0) || bits != other);
    let to = with(of, |i| next(PADS[of as usize], i.own_pad.clone(), &i.pad, by, free));
    set_pad(of, &to);
}

pub(crate) fn key(of: For) -> (String, u32) {
    with(of, |i| (i.key.clone(), i.code))
}

pub(crate) fn pad(of: For) -> (String, (u32, u32)) {
    with(of, |i| (i.pad.clone(), i.combo))
}

/// The key and the combination at first.
pub(crate) fn defaults(of: For) -> (&'static str, &'static str) {
    (KEYS[of as usize][0], PADS[of as usize][0])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every key that is taken has a name that the ini reads as the same key.
    #[test]
    fn pressed_ones_get_the_names_of_the_ini() {
        let _one = crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        crate::settings::reset();
        let name_of_key = |code| super::name_of_key(For::Menu, code);
        let name_of_pad = |buttons: &[u32]| super::name_of_pad(For::Menu, buttons);
        let of = |code| name_of_key(code).unwrap();
        assert_eq!([0x7B, 0x77, 0x22, 0x4B, 0x35, 0x65, 0x6B, 0xDC].map(of), ["F12", "F8", "Page Down", "K", "5", "Num 5", "Num +", "0xDC"]);
        for code in 0..0x200 {
            match name_of_key(code) {
                Ok(name) => assert_eq!(key_code(&name), Some(code)),
                Err(why) => assert!(REFUSED.contains(&why)),
            }
        }
        for code in TAKEN.into_iter().chain(ALSO) {
            assert_eq!(name_of_key(code), Err(REFUSED[0]));
        }
        assert_eq!((name_of_key(0x10), name_of_key(0), name_of_key(1)), (Err(REFUSED[1]), Err(REFUSED[2]), Err(REFUSED[2])));
        assert_eq!(name_of_pad(&[R1, LEFT]).unwrap(), "R1 + Left");
        assert_eq!(name_of_pad(&[L1, R1, X]).unwrap(), "L1 + R1 + Square");
        assert_eq!([TOUCH, L1, R1].map(|b| name_of_pad(&[b]).unwrap()), ["Touchpad", "L1", "R1"]);
        assert_eq!((name_of_pad(&[LEFT]), name_of_pad(&[L1, R1, L2, X])), (Err(REFUSED[3]), Err(REFUSED[4])));
    }

    /// What opens the menu cannot turn its slow motion on too, nor the other way round, and what is offered leaves it out. Slow motion has one button alone.
    #[test]
    fn no_two_are_the_same() {
        let _one = crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        crate::settings::reset();
        assert_eq!([For::Menu, For::Slow].map(|of| (key(of).1, pad(of).1)), [(0x7B, (R1, RIGHT)), (0x54, (0, Y))]);
        assert_eq!((name_of_key(For::Slow, 0x7B), name_of_key(For::Slow, 0x71)), (Err(REFUSED[5]), Ok("F2".to_owned())));
        for button in [Y, L3, R3, SHARE, TOUCH] {
            assert!(name_of_pad(For::Slow, &[button]).is_ok_and(|name| combo(For::Slow, &name) == Some((0, button))));
        }
        for other in [[X].as_slice(), &[UP], &[L1], &[L2], &[OPTIONS], &[R1, Y], &[L3, R3]] {
            assert_eq!(name_of_pad(For::Slow, other), Err(REFUSED[7]), "{other:?}");
        }
        assert_eq!(name_of_pad(For::Menu, &[L1, Y]).unwrap(), "L1 + Triangle", "together with another one it is something else");
        assert!(set_key(For::Slow, "F3") && set_pad(For::Slow, "Touchpad"));
        assert_eq!((name_of_key(For::Menu, 0x72), name_of_pad(For::Menu, &[TOUCH])), (Err(REFUSED[6]), Err(REFUSED[6])));
        assert!(set_pad(For::Menu, "L3") && set_pad(For::Slow, "Triangle"));
        (step_key(For::Menu, 1), step_pad(For::Slow, 1)).0;
        assert_eq!((key(For::Menu).0.as_str(), pad(For::Slow).0.as_str()), ("Home", "R3"), "F3 and L3 are not free");
        for taken in ["Q", "E", "Delete", "0x1B", "Enter"] {
            assert!(!set_key(For::Slow, taken), "{taken}");
        }
        assert!(!set_pad(For::Slow, "R1 + Triangle") && !set_pad(For::Slow, "Square"));
        // Two that are off are no clash.
        assert!(set_key(For::Menu, "off") && set_key(For::Slow, "F4") && set_pad(For::Menu, "off") && set_pad(For::Slow, "Touchpad"));
        (step_key(For::Slow, 1), step_pad(For::Slow, 1)).0;
        assert_eq!((key(For::Slow).0.as_str(), pad(For::Slow).0.as_str()), ("off", "off"));
        crate::settings::reset();
    }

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
        assert_eq!(combo(For::Menu, "R1 + Left"), Some((R1, LEFT)));
        assert_eq!(combo(For::Menu, "rb+left"), Some((R1, LEFT)));
        assert_eq!(combo(For::Menu, "L1 + R1 + Square"), Some((L1 | R1, X)));
        assert_eq!(combo(For::Menu, "Touchpad"), Some((0, TOUCH)));
        assert_eq!(combo(For::Menu, "L3 + R3"), Some((L3, R3)), "the file takes it, the menu does not offer it");
        assert_eq!([combo(For::Menu, "L1"), combo(For::Menu, "rb")], [Some((0, L1)), Some((0, R1))], "alone, though the menu uses them");
        for bad in ["", "R1 +", "Left", "Cross", "R1 + R1", "R1 + Nose", "L1+R1+L2+R2"] {
            assert_eq!(combo(For::Menu, bad), None, "{bad}");
        }
        assert!(KEYS.concat().iter().all(|k| key_code(k).is_some()) && [For::Menu, For::Slow].iter().all(|of| PADS[*of as usize].iter().all(|p| combo(*of, p).is_some())));
        assert!(!PADS.concat().contains(&"L3 + R3"));
        // One of the file's own stays in the menu's round.
        let next = |own: Option<&str>, now: &str, by: i32| next(PADS[0], own.map(str::to_owned), now, by, |_| true);
        assert_eq!((next(Some("L2 + Up"), "off", 1).as_str(), next(Some("L2 + Up"), "L2 + Up", 1).as_str()), ("L2 + Up", PADS[0][0]));
        assert_eq!(next(None, PADS[0][0], -1), "off");
    }
}
