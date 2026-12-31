//! The menu's panel: a card with a tube of light around it and a title that stands over its edge as a sign. Where
//! everything stands on it and how it is drawn. What it shows comes from the menu, as a [`View`].

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, GetForegroundWindow, GetWindowThreadProcessId};

use crate::art::{self, Hue, Image, Mark, Part, Picture, Sign};
use crate::device::Device;
use crate::vh::Api;
use crate::{lang, pad};

// Lengths are in units of the card: at a size of 100% the window is 900 of them high.

/// The card's size. It is less high where the window has no room for all of it.
const WIDE: f32 = art::CARD;
const HIGH: f32 = 806.0;
/// How far the title reaches above it.
const ABOVE: f32 = 36.0;
/// What stays free beside it, in 900ths of the window's height; above the title and below the card, and the least of that.
const BESIDE: f32 = 40.0;
const FREE: [f32; 2] = [30.0, 28.0];
const LEAST_FREE: [f32; 2] = [16.0, 20.0];

/// Where texts begin and end, and where the values end: behind them is room for an arrow.
const LEFT: f32 = 34.0;
const RIGHT: f32 = WIDE - LEFT;
const VALUES: f32 = 442.0;
/// How far what is selected stands out of these on both sides.
const OUT: f32 = 14.0;
/// The middle of the line of the weather, and of the sections.
const STATUS: f32 = 138.0;
const TABS: f32 = 177.0;
/// Where the rows begin, and on a card without sections.
const TOP: f32 = 202.0;
const TOP_ALONE: f32 = 142.0;
/// Where they end, from the lower edge of the card; where the help begins and ends there, and the middle of the keys.
const BOTTOM: f32 = 129.0;
const BOTTOM_ALONE: f32 = 76.0;
const HELP: [f32; 2] = [124.0, 62.0];
const KEYS: f32 = 44.0;

/// The height of a row, of one that opens a page below the others, the least of the first, and that of one in a list that
/// scrolls.
const ROW: f32 = 42.0;
const ROW_OPENS: f32 = 39.0;
const ROW_LEAST: f32 = 32.5;
const ROW_LISTED: f32 = 38.0;
/// What the selected one is higher, and what the line takes before those that open pages.
const MORE: f32 = 14.0;
const RULE: f32 = 17.0;
/// The height of the tube around it, and where the rows are low.
const PILL: u16 = 50;
const PILL_LOW: u16 = 46;
/// The size of the rows' texts.
const TEXT: f32 = 19.0;
/// No text is smaller than this.
const SMALLEST: f32 = 12.5;

/// Where the first tube of a scale stands at least, the distance of its tubes at most and at least, and how far the last one
/// is from the first at most.
const SCALES: f32 = 248.0;
const BAR: f32 = 12.0;
const BAR_LEAST: f32 = 7.5;
const BARS: f32 = 84.0;

/// Colours as 0xRRGGBB.
const INK: u32 = 0x080A1E;
const WHITE: u32 = 0xFFFFFF;
const LABEL: u32 = 0xEEF0FF;
const AQUA: u32 = 0xA6F6F4;
const TUBE: u32 = 0x1FCFD6;
const PINK: u32 = 0xFFE1F4;
const PINK_LIGHT: u32 = 0xFF2EAA;
const LAVENDER: u32 = 0x9AA3D0;
const TAB: u32 = 0x8D96C4;
const CALM: u32 = 0xB9C0E6;
const UNLIT: u32 = 0x6F78A8;
const UNLIT_BAR: u32 = 0x4A527F;
const LINE: u32 = 0x343B66;

/// The colours of what is said.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Tone {
    Plain,
    Dim,
    Lit,
    Warn,
}

impl Tone {
    fn rgb(self) -> u32 {
        match self {
            Tone::Plain => 0xD5DAF6,
            Tone::Dim => CALM,
            Tone::Lit => AQUA,
            Tone::Warn => 0xFFC65C,
        }
    }
}

/// The mark of what is new, or has another default than before.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Star {
    New,
    Changed,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Section {
    pub name: String,
    pub star: Option<Star>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Kind {
    /// One of several values: with arrows beside it while the row is selected.
    Choice,
    /// Opens a page; its value says something about that page.
    Opens,
    #[default]
    Plain,
}

/// For values on a scale: how many of how many tubes are lit, and the widest value there is, in parts of the font's size.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Scale {
    pub lit: usize,
    pub many: usize,
    pub widest: f32,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Line {
    pub label: String,
    /// A small word after the label.
    pub note: String,
    pub star: Option<Star>,
    /// Below the label, in one line or two. The row is higher then.
    pub under: String,
    pub value: String,
    pub kind: Kind,
    /// The value says that nothing is on.
    pub off: bool,
    /// Has no effect now.
    pub asleep: bool,
    pub scale: Option<Scale>,
}

/// What a key does, for the line at the bottom.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Use {
    Ok,
    Default,
    Back,
    Sections,
}

/// The menu's slow motion: its name, whether it is on, and the key and the pad's button that turn it off and on (none: empty, 0).
#[derive(Clone, Debug, Default)]
pub(crate) struct Slow {
    pub name: String,
    pub on: bool,
    pub key: String,
    pub button: u32,
}

/// All that the panel shows.
#[derive(Clone, Debug, Default)]
pub(crate) struct View {
    /// The sections side by side, and the one that is open.
    pub sections: Vec<Section>,
    pub section: usize,
    /// The selection is among the sections, not in the rows.
    pub choosing: bool,
    /// The weather with what comes next, and the season with the time, each in parts that stand side by side.
    pub status: [Vec<String>; 2],
    /// Beside the title.
    pub sign: Option<Sign>,
    /// With light and the sign; else plain lines.
    pub neon: bool,
    pub title: String,
    /// Above the rows; a `|` begins a new line.
    pub said: Option<(String, Tone)>,
    /// The rows on the screen, whether these are all, and the selected one of them.
    pub rows: Vec<Line>,
    pub whole: bool,
    pub sel: Option<usize>,
    /// Where the selected one is among all, if not all are on the screen.
    pub place: Option<(usize, usize)>,
    /// Below the rows, and what stands in lines of its own after that.
    pub help: (String, Option<Tone>),
    pub more: Option<(String, Tone)>,
    pub hints: Vec<(Use, String)>,
    /// Beside the line of the weather.
    pub slow: Option<Slow>,
    /// The titles of the pages that open from here.
    pub next: Vec<String>,
}

/// How the panel stands in the window: its size as a factor, its place (top left, bottom left, middle, top right, bottom
/// right), and how solid its background is (0 to 255).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Stand {
    pub size: f32,
    pub place: u8,
    pub alpha: u32,
}

/// How many of `total` rows are on the screen at once, below what is said before them.
pub(crate) fn fits(stand: Stand, said: Option<&str>, total: usize) -> usize {
    let card = Card::new(stand, measured().unwrap_or(USUAL), HIGH);
    let room = card.high / card.k - BOTTOM - TOP - said_high(said.unwrap_or_default());
    if total as f32 * ROW_LEAST + MORE + RULE <= room { total } else { total.min(((room - MORE) / ROW_LISTED).max(1.0) as usize) }
}

// ---- Texts ------------------------------------------------------------------

/// The widths of the letters from U+0020 to U+007E and from U+00A0 to U+017F, in 250ths of the font's size.
#[rustfmt::skip]
const WIDTHS: [u8; 319] = [
    69, 78, 115, 148, 141, 213, 208, 68, 87, 87, 111, 175, 63, 101, 63, 106, 141, 141, 141, 141, 141, 141, 141, 141, 141, 141, 63, 63, 175, 175, 175, 110,
    239, 171, 155, 156, 181, 131, 127, 176, 187, 75, 104, 156, 124, 234, 194, 189, 149, 189, 159, 138, 141, 178, 163, 245, 158, 147, 149, 87, 104, 87, 175, 104,
    75, 132, 152, 119, 152, 134, 90, 152, 147, 68, 68, 135, 68, 224, 148, 151, 152, 152, 95, 109, 93, 148, 130, 193, 130, 130, 118, 87, 74, 87, 175, 69,
    78, 142, 141, 139, 141, 74, 118, 111, 220, 96, 139, 175, 101, 220, 104, 95, 175, 98, 98, 74, 150, 123, 63, 53, 95, 104, 139, 234, 238, 243, 110, 171,
    171, 171, 171, 171, 171, 228, 156, 131, 131, 131, 131, 75, 75, 75, 75, 181, 194, 189, 189, 189, 189, 189, 175, 189, 178, 178, 178, 178, 147, 149, 150, 132,
    132, 132, 132, 132, 132, 207, 119, 134, 134, 134, 134, 68, 68, 68, 68, 146, 148, 151, 151, 151, 151, 151, 175, 151, 148, 148, 148, 148, 130, 152, 130, 171,
    132, 171, 132, 171, 132, 156, 119, 156, 119, 156, 119, 156, 119, 181, 176, 181, 152, 131, 134, 131, 134, 131, 134, 131, 134, 131, 134, 176, 152, 176, 152, 176,
    152, 176, 152, 187, 147, 187, 148, 75, 68, 75, 68, 75, 68, 75, 68, 75, 68, 179, 136, 104, 68, 156, 135, 135, 124, 68, 124, 68, 124, 92, 124, 92,
    126, 72, 194, 148, 194, 148, 194, 148, 170, 187, 148, 189, 151, 189, 151, 189, 151, 234, 231, 159, 95, 159, 95, 159, 95, 138, 109, 138, 109, 138, 109, 138,
    109, 141, 93, 141, 108, 141, 93, 178, 148, 178, 148, 178, 148, 178, 148, 178, 148, 178, 148, 245, 193, 147, 130, 147, 149, 118, 149, 118, 149, 118, 90,
];

/// The width of `text` in parts of its size; of letters not in [`WIDTHS`], about that.
pub(crate) fn wide(text: &str) -> f32 {
    text.chars()
        .map(|c| match c as usize {
            n @ 0x20..=0x7E => f32::from(WIDTHS[n - 0x20]) / 250.0,
            n @ 0xA0..=0x17F => f32::from(WIDTHS[n - 0xA0 + 95]) / 250.0,
            _ => lang::width(c.encode_utf8(&mut [0; 4])),
        })
        .sum()
}

/// `size`, or less where `text` would not fit into `room`.
fn fit(text: &str, size: f32, room: f32) -> f32 {
    size.min(room / wide(text).max(0.1))
}

/// `text` in lines of at most `room` at this size; a `|` begins a new line.
fn flow(text: &str, size: f32, room: f32) -> Vec<String> {
    let most = room / size * 0.985;
    // A line can end at a space and, where words have none, after any letter that is not followed by a closing mark.
    let dense = |c: char| c >= '\u{2E80}';
    let mut lines = Vec::new();
    for part in text.split('|') {
        let (mut from, mut at, mut width, mut last) = (0, None, 0.0, ' ');
        for (i, c) in part.char_indices() {
            if c == ' ' || (dense(last) && dense(c) && !"。、，．：）？！".contains(c)) {
                at = Some(i).filter(|&i| i > from);
            }
            width += wide(c.encode_utf8(&mut [0; 4]));
            if width > most
                && let Some(end) = at.take()
            {
                lines.push(part[from..end].to_owned());
                from = end + usize::from(part[end..].starts_with(' '));
                width = wide(&part[from..i + c.len_utf8()]);
            }
            last = c;
        }
        if from < part.len() {
            lines.push(part[from..].to_owned());
        }
    }
    lines
}

/// `text` in as many lines as it takes at this size, or at a smaller one at which these are not higher than `high`: with the
/// distance of the lines `step` times their size. The lines and their size.
fn flow_in(text: &str, size: f32, room: f32, high: f32, step: f32) -> (Vec<String>, f32) {
    let mut size = size;
    loop {
        let lines = flow(text, size, room);
        if lines.len() as f32 * size * step <= high || size <= SMALLEST {
            return (lines, size);
        }
        size = (size - 0.5).max(SMALLEST);
    }
}

// ---- Drawing ----------------------------------------------------------------

/// The window until its size is known.
const USUAL: (f32, f32) = (1920.0, 1080.0);

/// Whether the window in front is the game's.
pub(crate) fn in_front() -> bool {
    let mut pid = 0;
    // SAFETY: only queries.
    unsafe {
        let window = GetForegroundWindow();
        !window.is_null() && GetWindowThreadProcessId(window, &mut pid) != 0 && pid == GetCurrentProcessId()
    }
}

/// The size of the game's window in pixels. While another window is in front, what it was before; `None` until it was.
fn measured() -> Option<(f32, f32)> {
    static LAST: Mutex<Option<(f32, f32)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    #[cfg(test)]
    if tests::WINDOW.get().is_some() {
        return tests::WINDOW.get();
    }
    // SAFETY: only queries.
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
            *last = Some((r.right as f32, r.bottom as f32));
        }
    }
    *last
}

/// Where the card stands in the window, in pixels, and how many of these a unit has.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Card {
    x: f32,
    y: f32,
    wide: f32,
    high: f32,
    k: f32,
}

impl Card {
    /// `most`: the height it has where there is room for it.
    fn new(stand: Stand, (w, h): (f32, f32), most: f32) -> Self {
        let part = h / 900.0;
        // Never wider than the window.
        let k = ((stand.size * part).min(w / (WIDE + 2.0 * BESIDE)) * 1024.0).floor() / 1024.0;
        let [above, below] = LEAST_FREE.map(|free| free * part);
        let (wide, high) = ((WIDE * k).round(), (most * k).min(h - ABOVE * k - above - below).floor());
        let left = (BESIDE * part).min((w - wide) / 2.0);
        let free = h - ABOVE * k - high;
        let top = ABOVE * k + (FREE[0] * part).min(free - below);
        let bottom = h - high - (FREE[1] * part).min(free - above);
        let (x, y) = match stand.place {
            1 => (left, bottom),
            2 => ((w - wide) / 2.0, (top + bottom) / 2.0),
            3 => (w - wide - left, top),
            4 => (w - wide - left, bottom),
            _ => (left, top),
        };
        Self { x: x.round(), y: y.round(), wide, high, k }
    }
}

/// Draws in units from the card's top left corner, on whole pixels.
struct Pen<'a> {
    api: &'a Api,
    window: (f32, f32),
    card: Card,
    /// Mirrored, for a language written from right to left.
    mirror: bool,
    /// Tubes and texts give light.
    neon: bool,
    /// How much more of the game's picture is seen through the card than texts bear as they are: from there on they have a
    /// shadow, and are this much nearer to white.
    clear: f32,
    /// Draws nothing: only has the pictures made that it would show.
    dry: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Align {
    Left,
    Middle,
    Right,
}

impl<'a> Pen<'a> {
    fn new(api: &'a Api, stand: Stand, window: (f32, f32), view: &View) -> Self {
        let card = Card::new(stand, window, high(view));
        const SOLID: f32 = 224.0;
        let clear = (1.0 - stand.alpha as f32 / SOLID).max(0.0) * 0.9;
        Self { api, window, card, mirror: lang::rtl(), neon: view.neon, clear, dry: false }
    }

    /// The card's height.
    fn high(&self) -> f32 {
        self.card.high / self.card.k
    }

    /// As many whole pixels.
    fn px(&self, units: f32) -> f32 {
        (units * self.card.k).round()
    }

    /// A rectangle in pixels of the card.
    fn fill(&self, x: f32, y: f32, w: f32, h: f32, rgba: u32) {
        if !self.dry && w > 0.0 && h > 0.0 {
            let ((ww, wh), card) = (self.window, self.card);
            let x = if self.mirror { card.wide - x - w } else { x };
            self.api.rect((card.x + x) / ww, (card.y + y) / wh, w / ww, h / wh, rgba);
        }
    }

    fn rect(&self, x: f32, y: f32, w: f32, h: f32, rgb: u32, alpha: u32) {
        let (l, t) = (self.px(x), self.px(y));
        self.fill(l, t, (self.px(x + w) - l).max(1.0), (self.px(y + h) - t).max(1.0), rgb << 8 | alpha);
    }

    /// The four sides of a rectangle, as wide as this many units.
    fn edges(&self, x: f32, y: f32, w: f32, h: f32, line: f32, rgb: u32) {
        for (x, y, w, h) in [(x, y, w, line), (x, y + h - line, w, line), (x, y + line, line, h - 2.0 * line), (x + w - line, y + line, line, h - 2.0 * line)] {
            self.rect(x, y, w, h, rgb, 0xFF);
        }
    }

    fn get(&self, picture: &Picture) -> Option<Image> {
        // Letters are never mirrored.
        art::get(self.api, picture, self.card.k, self.mirror && !matches!(picture, Picture::Title(..)))
    }

    /// A picture in this rectangle, in pixels of the card.
    fn stretched(&self, image: Image, x: f32, y: f32, w: f32, h: f32, opacity: f32) {
        if !self.dry && w > 0.0 && h > 0.0 {
            let ((ww, wh), card) = (self.window, self.card);
            let x = if self.mirror { card.wide - x - w } else { x };
            self.api.image(image.texture, (card.x + x) / ww, (card.y + y) / wh, w / ww, h / wh, opacity);
        }
    }

    /// A picture whose point to hang at is there. `false` while there is none.
    fn show(&self, picture: &Picture, x: f32, y: f32, opacity: f32) -> bool {
        let Some(image) = self.get(picture) else { return false };
        self.stretched(image, self.px(x) - image.left as f32, self.px(y) - image.top as f32, image.wide as f32, image.high as f32, opacity);
        true
    }

    /// The light behind a text of this width whose middle is there.
    fn haze(&self, x: f32, mid: f32, wide: f32, high: f32, hue: Hue, opacity: f32) {
        if self.neon
            && let Some(image) = self.get(&Picture::Haze(hue))
        {
            // Two thirds of the picture are as wide as the text.
            let (w, h) = (self.px(1.5 * wide.max(30.0)), self.px(high));
            self.stretched(image, self.px(x) - (w / 2.0).round(), self.px(mid + 1.0) - (h / 2.0).round(), w, h, opacity);
        }
    }

    /// A line of text whose middle is at the height `mid`, this many pixels to the right and down.
    fn bare(&self, text: &str, x: f32, mid: f32, size: f32, rgba: u32, align: Align, off: (f32, f32)) {
        if self.dry || text.is_empty() {
            return;
        }
        let (k, card) = (self.card.k, self.card);
        // ViceHook takes the top of the line, which is 1.33 of the size high.
        let y = (card.y + mid * k - 0.665 * size * k).round() + off.1;
        let (x, align) = if self.mirror { (WIDE - x, 2 - align as i32) } else { (x, align as i32) };
        let x = (card.x + x * k).round() + off.0;
        // Marked, so that numbers and names in it keep their order.
        let marked = self.mirror.then(|| format!("\u{202B}{text}\u{202C}"));
        self.api.text(marked.as_deref().unwrap_or(text), x / self.window.0, y / self.window.1, size * k / self.window.1, rgba, align);
    }

    fn text(&self, text: &str, x: f32, mid: f32, size: f32, rgb: u32, align: Align) {
        if self.clear > 0.0 {
            let off = (1.4 * self.card.k).round().max(1.0);
            self.bare(text, x, mid, size, INK << 8 | 0xFF, align, (off, off));
        }
        let light = |at: u32| ((rgb >> at & 0xFF) as f32 * (1.0 - self.clear) + 255.0 * self.clear).round() as u32;
        self.bare(text, x, mid, size, light(16) << 24 | light(8) << 16 | light(0) << 8 | 0xFF, align, (0.0, 0.0));
    }

    /// Faint copies of a text around it, this many units off: its light where that is no picture.
    fn around(&self, text: &str, x: f32, mid: f32, size: f32, rgb: u32, alpha: u32, align: Align, off: f32) {
        if self.neon {
            let off = (off * self.card.k).max(1.0);
            for i in 0..8u8 {
                let (sin, cos) = (f32::from(i) * std::f32::consts::FRAC_PI_4).sin_cos();
                self.bare(text, x, mid, size, rgb << 8 | alpha, align, ((off * cos).round(), (off * sin).round()));
            }
        }
    }
}

/// A key's mark: a cap with its name, or a round button with a letter or a drawing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Key<'a> {
    Cap(&'a str),
    Letter(&'static str),
    Shape(Mark),
}

/// The keys of a device that do this. On a Nintendo pad the button at the bottom is B, on the others it is A.
fn keys(device: Device, what: Use) -> &'static [Key<'static>] {
    use Key::*;
    match (device, what) {
        (Device::Keyboard, Use::Ok) => &[Cap("Enter")],
        (Device::Keyboard, Use::Default) => &[Cap("Del")],
        (Device::Keyboard, Use::Back) => &[Cap("Backspace")],
        (Device::Keyboard, Use::Sections) => &[Cap("Q"), Cap("E")],
        (Device::PlayStation, Use::Ok) => &[Shape(Mark::Cross)],
        (Device::PlayStation, Use::Default) => &[Shape(Mark::Square)],
        (Device::PlayStation, Use::Back) => &[Shape(Mark::Circle)],
        (Device::PlayStation, Use::Sections) => &[Cap("L1"), Cap("R1")],
        (Device::Xbox, Use::Ok) | (Device::Nintendo, Use::Back) => &[Letter("A")],
        (Device::Xbox, Use::Back) | (Device::Nintendo, Use::Ok) => &[Letter("B")],
        (Device::Xbox, Use::Default) => &[Letter("X")],
        (Device::Nintendo, Use::Default) => &[Letter("Y")],
        (Device::Xbox, Use::Sections) => &[Cap("LB"), Cap("RB")],
        (Device::Nintendo, Use::Sections) => &[Cap("L"), Cap("R")],
    }
}

/// What turns the menu's slow motion off and on, on this device. None: nothing on it does.
fn slow_key<'a>(device: Device, slow: &'a Slow) -> Option<Key<'a>> {
    use Key::*;
    Some(match (device, slow.button) {
        (Device::Keyboard, _) => return Some(Cap(&slow.key)).filter(|_| !slow.key.is_empty()),
        (Device::PlayStation, pad::Y) => Shape(Mark::Triangle),
        (Device::Xbox, pad::Y) => Letter("Y"),
        (Device::Nintendo, pad::Y) => Letter("X"),
        (Device::PlayStation, pad::L3) => Cap("L3"),
        (Device::PlayStation, pad::R3) => Cap("R3"),
        (_, pad::L3) => Cap("LS"),
        (_, pad::R3) => Cap("RS"),
        (Device::PlayStation, pad::SHARE) => Cap("Create"),
        (Device::Xbox, pad::SHARE) => Cap("View"),
        (Device::Nintendo, pad::SHARE) => Cap("\u{2212}"),
        (Device::PlayStation, pad::TOUCH) => Cap("Touchpad"),
        _ => return None,
    })
}

/// Has the pictures of a view made, with the keys of every device, so that they are there when the menu opens. Not before
/// the size of the game's window is known.
pub(crate) fn prepare(api: &Api, stand: Stand, view: &View) {
    let Some(window) = measured() else { return };
    let pen = Pen { dry: true, ..Pen::new(api, stand, window, view) };
    paint(&pen, stand.alpha, Device::Keyboard, view);
    for device in [Device::PlayStation, Device::Xbox, Device::Nintendo] {
        status(&pen, view, device);
        foot(&pen, view, device);
    }
}

pub(crate) fn draw(api: &Api, stand: Stand, device: Device, view: &View) {
    /// The title shown last, its size and whether it gave light.
    static LAST: Mutex<(String, f32, bool)> = Mutex::new((String::new(), 0.0, false));
    let pen = Pen::new(api, stand, measured().unwrap_or(USUAL), view);
    paint(&pen, stand.alpha, device, view);
    // The titles of the pages that can be opened from this one are made ahead.
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if (last.0.as_str(), last.1, last.2) != (view.title.as_str(), pen.card.k, pen.neon) {
        *last = (view.title.clone(), pen.card.k, pen.neon);
        let pen = Pen { dry: true, ..pen };
        view.next.iter().for_each(|title| head(&pen, title, view.sign));
    }
}

fn paint(pen: &Pen, alpha: u32, device: Device, view: &View) {
    ground(pen, alpha);
    head(pen, &view.title, view.sign);
    status(pen, view, device);
    sections(pen, view);
    said(pen, view);
    rows(pen, view);
    help(pen, view);
    foot(pen, view, device);
}

/// The card itself. The steps of its corners are below the tube.
fn ground(pen: &Pen, alpha: u32) {
    let (w, h, round) = (pen.card.wide, pen.card.high, pen.px(art::ROUND));
    let rgba = INK << 8 | alpha;
    let step = pen.card.k.round().max(1.0);
    let steps = (round / step).ceil();
    for i in 0..steps as u32 {
        let (from, to) = (i as f32 * step, ((i + 1) as f32 * step).min(round));
        let off = (round - (round * round - (round - (from + to) / 2.0).powi(2)).max(0.0).sqrt()).round();
        pen.fill(off, from, w - 2.0 * off, to - from, rgba);
        pen.fill(off, h - to, w - 2.0 * off, to - from, rgba);
    }
    pen.fill(0.0, round, w, h - 2.0 * round, rgba);
}

// ---- The title --------------------------------------------------------------

/// How a title stands on the card's edge.
#[derive(Clone, PartialEq, Debug)]
struct Head {
    /// Its lines, their size, where the first one begins and the line it is written on.
    lines: Vec<String>,
    size: f32,
    x: f32,
    base: f32,
    /// In the font of the titles.
    drawn: bool,
    /// The ends of the tube on both sides of it, from the card's left edge.
    gap: [f32; 2],
    /// The width of the sign beside it.
    sign: Option<u16>,
}

/// The largest size of a title, where it is and that of one in two lines.
const TITLE: f32 = 158.0;
const TITLE_BASE: f32 = 79.0;
const TITLE_TWO: f32 = 84.0;
/// Where its first letter begins, and where the last one ends at most: beside the sign, and without it.
const TITLE_LEFT: f32 = 68.0;
const TITLE_ENDS: [f32; 2] = [387.0, 438.0];
/// How much further one may go that has its full size then.
const TITLE_MORE: f32 = 6.0;
/// The middle of the sign and its width.
const SIGN: (f32, f32, u16) = (434.8, 58.8, 66);
/// The least distance of a letter from the ends of the tube.
const APART: f32 = 18.0;

impl Head {
    /// The best of the ways to write it: in one line or two, with the sign or without.
    fn new(title: &str, sign: bool, mirror: bool) -> Self {
        if !art::writes(title) {
            return Self::plain(title, sign);
        }
        let breaks = title.match_indices(' ').map(|(at, _)| vec![&title[..at], &title[at + 1..]]);
        let ways = std::iter::once(vec![title]).chain(breaks);
        let mut best: Option<(f32, Self)> = None;
        for lines in ways {
            let inks: Vec<_> = lines.iter().filter_map(|l| art::title_ink(l, f32::MIN, f32::MAX)).collect();
            if inks.len() < lines.len() {
                continue;
            }
            let two = lines.len() > 1;
            let wide = inks.iter().map(|ink| ink[1] - inks[0][0]).fold(0.1, f32::max);
            for beside in [true, false] {
                if beside && !sign {
                    continue;
                }
                let room = TITLE_ENDS[usize::from(!beside)] - TITLE_LEFT;
                // The first line reaches as far above the card as there is room.
                let (most, more) = if two { (TITLE_TWO, 0.0) } else { (TITLE, TITLE_MORE) };
                let size = if most * wide <= room + more { most } else { room / wide };
                let base = if two { 26.0 } else { TITLE_BASE - 0.36 * (TITLE - size) };
                let size = size.min((base + ABOVE) / inks[0][2].max(0.1));
                let worth = size * if beside { 1.25 } else { 1.0 } * if two { 0.87 } else { 1.0 };
                if best.as_ref().is_none_or(|b| worth > b.0) {
                    let lines: Vec<String> = lines.iter().map(|&l| l.to_owned()).collect();
                    let (x, gap) = (TITLE_LEFT - inks[0][0] * size, [0.0; 2]);
                    best = Some((worth, Self { lines, size, x, base, drawn: true, gap, sign: beside.then_some(SIGN.2) }));
                }
            }
        }
        let Some((_, mut head)) = best else { return Self::plain(title, sign) };
        head.gap = head.gap(mirror);
        head
    }

    /// Where the tube has to end on both sides: apart from all letters that cross it.
    fn gap(&self, mirror: bool) -> [f32; 2] {
        const TUBE: f32 = 2.0;
        let ink = |from: f32, to: f32| {
            let of = |(i, line): (usize, &String)| {
                let base = self.base + art::TITLE_LINE * self.size * i as f32;
                let ink = art::title_ink(line, (base - to) / self.size, (base - from) / self.size)?;
                Some([self.x + ink[0] * self.size, self.x + ink[1] * self.size])
            };
            self.lines.iter().enumerate().filter_map(of).reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])])
        };
        let all = ink(f32::MIN, f32::MAX).unwrap_or([TITLE_LEFT; 2]);
        // Mirrored, the tube is, and the letters are not: apart from all of them.
        let near = if mirror { Some(all) } else { ink(TUBE - APART, TUBE + APART) }.unwrap_or([all[0] + APART, all[0]]);
        let end = near[1].max(all[1] - APART - 34.0 * self.size / TITLE) + APART;
        [near[0] - APART, end].map(|x| x.clamp(art::ROUND + 6.0, WIDE - art::ROUND - 6.0).round())
    }

    /// In the font of all other texts.
    fn plain(title: &str, sign: bool) -> Self {
        let room = TITLE_ENDS[usize::from(!sign)] - TITLE_LEFT;
        let one = fit(title, 74.0, room);
        let (lines, size) = if one >= 36.0 { (vec![title.to_owned()], one) } else { flow_in(title, 46.0, room, 94.0, 1.0) };
        let wide = lines.iter().map(|l| wide(l) * size).fold(0.0, f32::max);
        let base = if lines.len() > 1 { 12.0 } else { 18.0 };
        Self { lines, size, x: TITLE_LEFT - 4.0, base, drawn: false, gap: [TITLE_LEFT - 4.0 - APART, TITLE_LEFT + wide.min(room) + 4.0].map(f32::round), sign: sign.then_some(SIGN.2) }
    }
}

/// The light behind the title, the tube around the card, the title and the sign.
fn head(pen: &Pen, title: &str, sign: Option<Sign>) {
    type Known = HashMap<(String, bool, bool), Arc<Head>>;
    static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);
    let sign = sign.filter(|_| pen.neon);
    let head = if pen.api.has_images() {
        let of = (title.to_owned(), sign.is_some(), pen.mirror);
        KNOWN.lock().unwrap_or_else(|e| e.into_inner()).entry(of).or_insert_with(|| Arc::new(Head::new(title, sign.is_some(), pen.mirror))).clone()
    } else {
        Arc::new(Head::plain(title, false))
    };
    if pen.neon {
        pen.show(&Picture::Light, 0.0, 0.0, 1.0);
    }
    tube(pen, head.gap);
    if let (Some(sign), Some(size)) = (sign, head.sign) {
        pen.show(&Picture::Sign(sign, size), SIGN.0, SIGN.1, 1.0);
    }
    if head.drawn {
        let picture = Picture::Title(head.lines.join("|"), (head.size * 10.0) as u16, pen.neon);
        // Until it is made there is none. Where it cannot be, it is a text as all others.
        if pen.show(&picture, head.x, head.base, 1.0) || art::coming(pen.api, &picture, pen.card.k, false) {
            return;
        }
    }
    let plain = if head.drawn { &Head::plain(title, sign.is_some()) } else { &*head };
    for (i, line) in plain.lines.iter().enumerate() {
        let (x, mid) = (plain.x, plain.base + plain.size * i as f32);
        let width = wide(line) * plain.size;
        pen.haze(x + width / 2.0, mid, width, 2.6 * plain.size, Hue::Pink, 0.6);
        pen.around(line, x, mid, plain.size, PINK_LIGHT, 0x24, Align::Left, 4.0);
        pen.around(line, x, mid, plain.size, 0xFF49BB, 0x50, Align::Left, 1.8);
        pen.text(line, x, mid, plain.size, PINK, Align::Left);
    }
}

/// The parts of the tube around the card: its corners, the upper two with their ends, and the sides between them.
fn parts(pen: &Pen, gap: [f32; 2]) -> Option<([Image; 4], [Image; 3])> {
    let get = |part| pen.get(&Picture::Frame(part, pen.neon));
    // All of them are asked for, also where one is not there yet.
    let corners = [Part::TopLeft(gap[0] as u16), Part::TopRight((WIDE - gap[1]) as u16), Part::BottomLeft, Part::BottomRight].map(get);
    let sides = [Part::Left, Part::Right, Part::Bottom].map(get);
    let ([Some(a), Some(b), Some(c), Some(d)], [Some(left), Some(right), Some(bottom)]) = (corners, sides) else { return None };
    Some(([a, b, c, d], [left, right, bottom]))
}

/// The tube around the card, open between these two places at the top. Until that is made it stays as it was before.
fn tube(pen: &Pen, gap: [f32; 2]) {
    static LAST: Mutex<Option<[f32; 2]>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let now = parts(pen, gap);
    if pen.dry {
        return;
    }
    if now.is_some() {
        *last = Some(gap);
    }
    let Some(([a, b, c, d], [left, right, bottom])) = now.or_else(|| parts(pen, (*last)?)) else {
        return outline(pen, gap);
    };
    let (w, h) = (pen.card.wide, pen.card.high);
    for (image, x, y) in [(a, 0.0, 0.0), (b, w, 0.0), (c, 0.0, h), (d, w, h)] {
        pen.stretched(image, x - image.left as f32, y - image.top as f32, image.wide as f32, image.high as f32, 1.0);
    }
    let below = |image: Image| image.high as f32 - image.top as f32;
    pen.stretched(left, -left.left as f32, below(a), left.wide as f32, h - c.top as f32 - below(a), 1.0);
    pen.stretched(right, w - right.left as f32, below(b), right.wide as f32, h - d.top as f32 - below(b), 1.0);
    let from = c.wide as f32 - c.left as f32;
    pen.stretched(bottom, from, h - bottom.top as f32, w - d.left as f32 - from, bottom.high as f32, 1.0);
}

/// The same as a plain line, without pictures.
fn outline(pen: &Pen, gap: [f32; 2]) {
    let (w, h, round) = (pen.card.wide, pen.card.high, pen.px(art::ROUND));
    let line = pen.px(2.0).max(1.0);
    let rgba = TUBE << 8 | 0xFF;
    let off = |i: f32| (round - (round * round - (round - i - 0.5).powi(2)).max(0.0).sqrt()).round();
    for i in 0..round as u32 {
        let i = i as f32;
        // As far as the line above ends, so that there is no gap between them.
        let wide = if i < 1.0 { round - off(i) } else { (off(i - 1.0) - off(i)).max(line) };
        for (x, y) in [(off(i), i), (w - off(i) - wide, i), (off(i), h - i - 1.0), (w - off(i) - wide, h - i - 1.0)] {
            pen.fill(x, y, wide, 1.0, rgba);
        }
    }
    let [from, to] = gap.map(|x| pen.px(x));
    for (x, y, wide, high) in [(round, 0.0, from - round, line), (to, 0.0, w - round - to, line), (round, h - line, w - 2.0 * round, line), (0.0, round, line, h - 2.0 * round), (w - line, round, line, h - 2.0 * round)] {
        pen.fill(x, y, wide, high, rgba);
    }
}

// ---- The lines below it -----------------------------------------------------

/// The weather and the season, in as few lines as there is room for, and at their end what turns slow motion off and on: lit while it is on.
fn status(pen: &Pen, view: &View, device: Device) {
    const SIZE: f32 = 17.0;
    const SMALL: f32 = 14.5;
    const GAP: f32 = 22.0 / SIZE;
    /// The size of the hint, its cap's name, and what is free before it and after its mark.
    const HINT: f32 = 15.0;
    const NAME: f32 = 14.0;
    const BEFORE: f32 = 18.0;
    const AFTER: f32 = 7.0;
    let room = RIGHT - LEFT;
    let wide_of = |parts: &[String]| parts.iter().map(|p| wide(p)).sum::<f32>() + GAP * parts.len().saturating_sub(1) as f32;
    let line = |parts: &[String], mid: f32, size: f32| {
        parts.iter().fold(LEFT, |x, part| {
            pen.text(part, x, mid, size, CALM, Align::Left);
            x + (wide(part) + GAP) * size
        });
    };
    let [now, when] = &view.status;
    let all = [now.as_slice(), when].concat();
    let slow = view.slow.as_ref().and_then(|slow| slow_key(device, slow).map(|key| (slow, key)));
    let mark = slow.map_or(0.0, |(_, key)| if let Key::Cap(name) = key { (wide(name) * NAME + 14.0).max(25.0).round() } else { 24.0 });
    let taken = slow.map_or(0.0, |(slow, _)| BEFORE + mark + AFTER + wide(&slow.name) * HINT);
    let hint = |mid: f32| {
        let Some((slow, key)) = slow else { return };
        let x = RIGHT - taken + BEFORE;
        hint(pen, key, x, mid, mark, NAME);
        if slow.on {
            pen.haze(RIGHT - wide(&slow.name) * HINT / 2.0, mid, wide(&slow.name) * HINT + 8.0, 40.0, Hue::Aqua, 0.4);
        }
        pen.text(&slow.name, RIGHT, mid, HINT, if slow.on { AQUA } else { UNLIT }, Align::Right);
    };
    let fits = |parts: &[String], taken: f32| (room - taken) / wide_of(parts).max(0.1);
    let (one, two) = (fits(&all, taken), fits(now, 0.0).min(fits(when, taken)));
    if one >= if slow.is_some() { SMALL } else { SIZE } {
        line(&all, STATUS, one.min(SIZE));
        hint(STATUS);
    } else if two >= SMALL {
        let size = two.min(SIZE - 1.0);
        line(now, STATUS - 9.5, size);
        line(when, STATUS + 9.5, size);
        hint(STATUS + 9.5);
    } else if fits(&all, 0.0) >= SIZE {
        line(&all, STATUS, SIZE);
    } else if fits(now, 0.0).min(fits(when, 0.0)) >= SMALL {
        let size = fits(now, 0.0).min(fits(when, 0.0)).min(SIZE - 1.0);
        line(now, STATUS - 9.5, size);
        line(when, STATUS + 9.5, size);
    } else {
        let (lines, size) = flow_in(&all.join("   "), SMALL, room, 48.0, 1.25);
        let first = STATUS + 1.0 - 0.625 * size * (lines.len() as f32 - 1.0);
        for (i, text) in lines.iter().enumerate() {
            pen.text(text.trim(), LEFT, first + 1.25 * size * i as f32, fit(text, size, room), CALM, Align::Left);
        }
    }
}

/// The sections side by side, the open one lit. Where the selection is among them, it stands in the tube.
fn sections(pen: &Pen, view: &View) {
    const SIZE: f32 = 18.0;
    /// The least room between two, that of a mark after one, and the height of the tube around the one selected.
    const BETWEEN: f32 = 14.0;
    const DOT: f32 = 14.0;
    const PILL: u16 = 34;
    let Some(gaps) = view.sections.len().checked_sub(1) else { return };
    let dot = |s: &Section| if s.star.is_some() { DOT } else { 0.0 };
    let (names, dots) = view.sections.iter().fold((0.0, 0.0), |(names, dots), s| (names + wide(&s.name), dots + dot(s)));
    let size = SIZE.min((RIGHT - LEFT - dots - BETWEEN * gaps as f32) / names.max(0.1));
    let gap = (RIGHT - LEFT - dots - names * size) / gaps.max(1) as f32;
    let mut x = LEFT;
    for (i, section) in view.sections.iter().enumerate() {
        let (open, width) = (i == view.section, wide(&section.name) * size);
        if open && view.choosing {
            let out = OUT.min(gap * 0.6);
            tubed(pen, x - out, TABS, width + dot(section) + 2.0 * out, PILL, true);
        }
        if open {
            pen.haze(x + width / 2.0, TABS, width + 8.0, 50.0, Hue::Pink, 0.5);
            pen.around(&section.name, x, TABS, size, PINK_LIGHT, 0x14, Align::Left, 1.8);
            pen.around(&section.name, x, TABS, size, 0xFF5CC0, 0x28, Align::Left, 0.8);
        }
        pen.text(&section.name, x, TABS, size, if open { 0xFFE6F6 } else { TAB }, Align::Left);
        if let Some(star) = section.star {
            mark(pen, star, x + width + 9.0, TABS);
        }
        x += width + dot(section) + gap;
    }
}

/// The tube around what is selected, or what stands in its place while there is no picture.
fn tubed(pen: &Pen, x: f32, mid: f32, wide: f32, high: u16, lit: bool) {
    let (top, wide) = (mid - f32::from(high) / 2.0, wide.round());
    if !pen.show(&Picture::Pill { wide: wide as u16, high, lit, glow: pen.neon }, x, top, 1.0) {
        let high = f32::from(high);
        if lit {
            pen.rect(x, top, wide, high, PINK_LIGHT, 0x30);
        }
        pen.edges(x, top, wide, high, 2.0, if lit { PINK } else { UNLIT });
    }
}

/// The dot after what is new or changed.
fn mark(pen: &Pen, star: Star, x: f32, mid: f32) {
    let (hue, rgb) = if star == Star::New { (Hue::Aqua, 0xE6FFFE) } else { (Hue::Pink, 0xFF7ACB) };
    if !pen.show(&Picture::Dot(hue), x, mid + 1.0, 1.0) {
        pen.rect(x - 3.0, mid - 2.0, 6.0, 6.0, rgb, 0xFF);
    }
}

/// Where the first line of the rows' part begins.
fn top(view: &View) -> f32 {
    if view.sections.is_empty() { TOP_ALONE } else { TOP }
}

/// The height of the card: without sections only as much as its rows need.
fn high(view: &View) -> f32 {
    if view.sections.is_empty() {
        let rows: f32 = view.rows.iter().map(|r| natural(r, false)).sum();
        (from(view) + rows + MORE + BOTTOM_ALONE).min(HIGH)
    } else {
        HIGH
    }
}

/// Where the rows begin.
fn from(view: &View) -> f32 {
    top(view) + view.said.as_ref().map_or(0.0, |s| said_high(&s.0))
}

/// The size of what is said above the rows, and the distance of its lines in parts of that.
const SAID: f32 = 16.0;
const SAID_STEP: f32 = 1.3;

fn said_lines(text: &str) -> (Vec<String>, f32) {
    flow_in(text, SAID, RIGHT - LEFT, 4.0 * SAID * SAID_STEP, SAID_STEP)
}

/// How much room is taken by what is said above the rows.
fn said_high(text: &str) -> f32 {
    let (lines, size) = said_lines(text);
    if lines.is_empty() { 0.0 } else { lines.len() as f32 * size * SAID_STEP + 8.0 }
}

fn said(pen: &Pen, view: &View) {
    let Some((text, tone)) = &view.said else { return };
    let (lines, size) = said_lines(text);
    for (i, line) in lines.iter().enumerate() {
        pen.text(line, LEFT, top(view) + (i as f32 + 0.5) * size * SAID_STEP, fit(line, size, RIGHT - LEFT), tone.rgb(), Align::Left);
    }
}

// ---- The rows ---------------------------------------------------------------

/// The distance of the lines below a label, in parts of their size.
const UNDER: f32 = 1.3;

/// What stands below a label, and the size of these lines.
fn under(text: &str) -> (Vec<String>, f32) {
    flow_in(text, 16.0, RIGHT - LEFT, 2.0 * 16.0 * UNDER, UNDER)
}

/// The height of a row where there is room for all. `page`: it is one of those below the line.
fn natural(row: &Line, page: bool) -> f32 {
    match page {
        _ if !row.under.is_empty() => 52.0 + under(&row.under).0.len() as f32 * 16.0 * UNDER,
        true => ROW_OPENS,
        false => ROW,
    }
}

/// The middle and the height of each row, and where a line stands before those that open pages.
fn places(view: &View, from: f32, to: f32) -> (Vec<(f32, f32)>, Option<f32>) {
    let n = view.rows.len();
    // The pages below everything else.
    let pages = n - view.rows.iter().rev().take_while(|r| r.kind == Kind::Opens).count();
    let rule = Some(pages).filter(|&at| view.whole && at > 0 && at < n);
    let sel = view.sel.filter(|_| !view.choosing);
    let natural = |i: usize| natural(&view.rows[i], rule.is_some_and(|at| i >= at));
    let spare = MORE + rule.map_or(0.0, |_| RULE);
    let all: f32 = (0..n).map(natural).sum();
    let part = ((to - from - spare) / all.max(1.0)).min(1.0);
    let (mut y, mut line) = (from, None);
    let places = (0..n).map(|i| {
        if rule == Some(i) {
            line = Some(y + RULE / 2.0);
            y += RULE;
        }
        let high = natural(i) * part;
        let whole = high + if sel == Some(i) { MORE } else { 0.0 };
        y += whole;
        (y - whole / 2.0, high)
    });
    (places.collect(), line)
}

fn rows(pen: &Pen, view: &View) {
    let (places, rule) = places(view, from(view), pen.high() - if view.sections.is_empty() { BOTTOM_ALONE } else { BOTTOM });
    if let Some(y) = rule {
        pen.rect(LEFT, y, RIGHT - LEFT, 1.0, LINE, 0xFF);
    }
    let scales = scales(view);
    // What stands below the labels has the same size in all rows.
    let unders: Vec<_> = view.rows.iter().map(|r| under(&r.under)).collect();
    let small = unders.iter().map(|u| u.1).fold(f32::MAX, f32::min);
    for (i, (row, &(mid, high))) in view.rows.iter().zip(&places).enumerate() {
        let sel = view.sel == Some(i) && !view.choosing;
        let lines = &unders[i].0;
        if sel {
            let pill = if lines.is_empty() { if high >= ROW - 5.5 { PILL } else { PILL_LOW } } else { (high + 6.0) as u16 };
            tubed(pen, LEFT - OUT, mid, WIDE - 2.0 * (LEFT - OUT), pill, !row.asleep);
        }
        let step = small * UNDER;
        let label = mid - step * lines.len() as f32 / 2.0;
        line(pen, row, label, scales, sel);
        for (n, text) in lines.iter().enumerate() {
            pen.text(text, LEFT, label + 24.0 + step * n as f32, fit(text, small, RIGHT - LEFT), if sel { 0xF3D3E7 } else { TAB }, Align::Left);
        }
    }
}

/// Where the scales of all rows begin: behind the longest label of one that has a scale, if they have room there.
fn scales(view: &View) -> f32 {
    let ends = view.rows.iter().filter(|r| r.scale.is_some()).map(|r| LEFT + after(r) + wide(&r.label) * TEXT + BEFORE_BARS);
    ends.filter(|&end| end < SCALES + 46.0).fold(SCALES, f32::max)
}

/// The least distance of the first tube of a scale from what stands before it.
const BEFORE_BARS: f32 = 10.0;
/// The size of the small word after a label.
const NOTE: f32 = 14.0;

/// The room of what stands behind a label.
fn after(row: &Line) -> f32 {
    let note = if row.note.is_empty() { 0.0 } else { wide(&row.note) * NOTE + 9.0 };
    note + if row.star.is_some() { 19.0 } else { 0.0 }
}

fn line(pen: &Pen, row: &Line, mid: f32, scales: f32, sel: bool) {
    // An arrow stands on both sides of a value that can be changed.
    let arrow = if row.kind == Kind::Choice { 24.0 } else { 0.0 };
    let gap = if row.value.is_empty() { 0.0 } else { 14.0 };
    let room = VALUES - LEFT - after(row) - arrow - gap;
    let size = TEXT.min(room / (wide(&row.label) + wide(&row.value)).max(0.1));
    let value = VALUES - wide(&row.value) * size;
    let asleep = if sel { TAB } else { UNLIT };
    let label = match (row.asleep, sel) {
        (true, _) => asleep,
        (_, true) => WHITE,
        _ => LABEL,
    };
    pen.text(&row.label, LEFT, mid, size, label, Align::Left);
    let mut x = LEFT + wide(&row.label) * size;
    if !row.note.is_empty() {
        pen.text(&row.note, x + 9.0, mid + 2.0, NOTE, if row.asleep { asleep } else if sel { 0xE9B9D8 } else { TAB }, Align::Left);
        x += 9.0 + wide(&row.note) * NOTE;
    }
    if let Some(star) = row.star {
        mark(pen, star, x + 15.5, mid);
        x += 19.0;
    }
    if let Some(scale) = row.scale.filter(|_| !row.asleep) {
        bars(pen, scale, x, mid, scales, sel);
    }
    let lit = !row.asleep && !row.off;
    if lit && !sel && row.kind != Kind::Opens && !row.value.is_empty() {
        pen.haze(value + wide(&row.value) * size / 2.0, mid, wide(&row.value) * size, 40.0, Hue::Aqua, 0.26);
    }
    let tone = match (row.kind, sel) {
        _ if row.asleep => asleep,
        (_, true) => if lit { WHITE } else { 0xC99BBC },
        _ if row.off => UNLIT,
        (Kind::Opens, _) => LAVENDER,
        _ => AQUA,
    };
    pen.text(&row.value, VALUES, mid, size, tone, Align::Right);
    match row.kind {
        Kind::Opens => {
            let rgb = if row.asleep { UNLIT_BAR } else if sel { PINK } else { LAVENDER };
            if !pen.show(&Picture::Chevron(rgb), RIGHT - 5.0, mid + 1.0, 1.0) {
                pen.text("\u{203A}", RIGHT - 5.0, mid - 2.0, 26.0, rgb, Align::Middle);
            }
        }
        Kind::Choice if sel && !row.asleep => {
            for (picture, sign, x) in [(Picture::ArrowLeft, "<", value - 18.5), (Picture::ArrowRight, ">", VALUES + 18.5)] {
                if !pen.show(&picture, x, mid + 1.0, 1.0) {
                    pen.text(sign, x, mid, TEXT, PINK, Align::Middle);
                }
            }
        }
        _ => {}
    }
}

/// The tubes of a scale: closer together where there are many or the value is wide, and none where they would not even fit
/// then or would reach over `left`.
fn bars(pen: &Pen, scale: Scale, left: f32, mid: f32, from: f32, sel: bool) {
    let room = VALUES - scale.widest * TEXT - 24.0 - 8.0 - from;
    let gaps = scale.many.saturating_sub(1).max(1) as f32;
    let step = BAR.min(room.min(BARS) / gaps);
    if step < BAR_LEAST || left + BEFORE_BARS > from + 0.1 {
        return;
    }
    // All of them the same whole pixels apart: the next lower number where the nearest one takes more than the room.
    let near = pen.px(step) / pen.card.k;
    let step = if near * gaps > room.min(BARS + 6.0) { (step * pen.card.k).floor() / pen.card.k } else { near };
    let (lit, light) = if sel { (Hue::Pink, 0xFFB0E0) } else { (Hue::Aqua, AQUA) };
    let hue = |i: usize| if i < scale.lit { lit } else { Hue::Unlit };
    if pen.neon && scale.lit > 0 {
        // Their light is below all of them. That of the lit ones falls on the others, too.
        for i in 0..scale.many {
            pen.show(&Picture::Around(lit), from + step * i as f32, mid, if i < scale.lit { 0.9 } else { 0.45 });
        }
    }
    for i in 0..scale.many {
        let x = from + step * i as f32;
        if !pen.show(&Picture::Bar(hue(i)), x, mid, 1.0) {
            pen.rect(x - 1.5, mid - 9.0, 3.0, 18.0, if i < scale.lit { light } else { UNLIT_BAR }, 0xFF);
        }
    }
}

// ---- Below the rows ---------------------------------------------------------

/// What the selected row does.
fn help(pen: &Pen, view: &View) {
    const SIZE: f32 = 16.0;
    const STEP: f32 = 23.0;
    let [from, to] = HELP.map(|up| pen.high() - up);
    let (text, tone) = &view.help;
    let mut size = SIZE;
    let lines = loop {
        let mut lines: Vec<_> = flow(text, size, RIGHT - LEFT).into_iter().map(|l| (l, tone.unwrap_or(Tone::Plain))).collect();
        lines.extend(view.more.iter().flat_map(|(text, tone)| flow(text, size, RIGHT - LEFT).into_iter().map(|l| (l, *tone))));
        if lines.len() as f32 * size * 1.26 <= to - from || size <= SMALLEST {
            break lines;
        }
        size = (size - 0.5).max(SMALLEST);
    };
    // Up to two lines begin a little lower, with more between them.
    let few = lines.len() <= 2;
    let (first, step) = if few { (from + 18.0, STEP) } else { (from + 0.5 * (to - from) / lines.len() as f32, (to - from) / lines.len() as f32) };
    for (i, (line, tone)) in lines.iter().enumerate() {
        pen.text(line, LEFT, first + step * i as f32, fit(line, size, RIGHT - LEFT), tone.rgb(), Align::Left);
    }
}

/// The keys of the device in use and what they do, and where the selection is in a long list.
fn foot(pen: &Pen, view: &View, device: Device) {
    const SIZE: f32 = 15.0;
    /// The size of a cap's name.
    const NAME: f32 = 14.0;
    /// Between two hints, at most and at least.
    const GAPS: [f32; 2] = [20.0, 9.0];
    let mid = pen.high() - KEYS;
    let place = view.place.map_or(String::new(), |(at, of)| format!("{at} / {of}"));
    let hints: Vec<_> = view.hints.iter().map(|(what, text)| (keys(device, *what), text)).collect();
    let texts: f32 = hints.iter().map(|(_, text)| wide(text)).sum();
    let gaps = hints.len().saturating_sub(1).max(1) as f32;
    // In a language with long words they stand closer, then their texts are smaller, and at last the caps narrower.
    let fitted = |least: f32, beside: f32, after: f32| {
        let width = move |key: &Key| if let Key::Cap(name) = key { (wide(name) * NAME + beside).max(least).round() } else { 24.0 };
        let marks: f32 = hints.iter().map(|(keys, _)| keys.iter().map(|k| width(k) + after).sum::<f32>()).sum();
        let room = RIGHT - LEFT - marks - if place.is_empty() { 0.0 } else { wide(&place) * NAME + 14.0 };
        let gap = ((room - texts * SIZE) / gaps).clamp(GAPS[1], GAPS[0]);
        (width, after, gap, SIZE.min((room - gap * gaps) / texts.max(0.1)))
    };
    let usual = fitted(32.0, 16.0, 8.0);
    let (width, after, gap, size) = if usual.3 < SMALLEST { fitted(25.0, 9.0, 6.0) } else { usual };
    let mut x = LEFT;
    for (keys, text) in hints {
        for key in keys {
            let w = width(key);
            hint(pen, *key, x, mid, w, NAME);
            x += w + after;
        }
        pen.text(text, x, mid, size, CALM, Align::Left);
        x += wide(text) * size + gap;
    }
    pen.text(&place, RIGHT, mid, NAME, TAB, Align::Right);
}

/// A key's mark, which begins at `x` and is this wide, with its name in this size.
fn hint(pen: &Pen, key: Key, x: f32, mid: f32, wide: f32, size: f32) {
    let middle = x + wide / 2.0;
    // What is said where there are no pictures.
    let (picture, sign, always) = match key {
        Key::Cap(name) => (Picture::Cap(wide as u16), name, true),
        Key::Letter(name) => (Picture::Button(Mark::Letter), name, true),
        Key::Shape(mark @ Mark::Cross) => (Picture::Button(mark), "\u{00D7}", false),
        Key::Shape(mark @ Mark::Square) => (Picture::Button(mark), "\u{25A1}", false),
        Key::Shape(mark @ Mark::Triangle) => (Picture::Button(mark), "\u{25B3}", false),
        Key::Shape(mark) => (Picture::Button(mark), "\u{25CB}", false),
    };
    let drawn = pen.show(&picture, middle, mid, 1.0);
    if !drawn {
        pen.edges(x, mid - art::CAP / 2.0, wide, art::CAP, 1.0, TAB);
    }
    if always || !drawn {
        pen.text(sign, middle, mid - 0.5, size, WHITE, Align::Middle);
    }
}

#[cfg(test)]
pub(crate) mod tests;
