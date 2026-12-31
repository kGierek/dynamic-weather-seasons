//! The panel as it is drawn: what the tests of the menu use, and tests of its own.

use super::*;

thread_local! {
    /// The window's size for a test.
    pub(crate) static WINDOW: std::cell::Cell<Option<(f32, f32)>> = const { std::cell::Cell::new(None) };
}

/// A text as it was drawn, or a picture by what it is, in units of the card. Where the card is mirrored, the places are as
/// if it were not.
#[derive(Clone, PartialEq, Debug)]
struct Piece {
    text: String,
    picture: String,
    left: f32,
    right: f32,
    mid: f32,
    /// The size of its font, or the picture's height: of what is seen in it, without the light around that.
    size: f32,
}

impl Piece {
    fn is(&self, picture: &str) -> bool {
        self.picture.starts_with(picture)
    }
}

/// How wide and high that is which a picture shows, but for the large ones that others stand on or beside.
fn seen(picture: &str) -> Option<(f32, f32)> {
    let number = || picture.split(|c: char| !c.is_ascii_digit()).find_map(|n| n.parse::<f32>().ok());
    Some(match picture.split('(').next()? {
        "Bar" => (5.5, 21.0),
        "Dot" => (7.0, 7.0),
        "ArrowLeft" | "ArrowRight" => (11.0, 16.0),
        "Chevron" => (9.5, 16.5),
        "Button" => (22.6, 22.6),
        "Cap" => (number()?, art::CAP),
        "Sign" => (number()?, number()?),
        _ => return None,
    })
}

/// Draws `view` in a window of [`WINDOW`]'s size: its texts, without their shadows and their light, and its pictures.
fn drawn(api: &Api, stand: Stand, device: Device, view: &View) -> Vec<Piece> {
    let (w, h) = WINDOW.get().unwrap();
    let (card, mirror) = (Card::new(stand, (w, h), super::high(view)), lang::rtl());
    crate::vh::fake::DRAWN.lock().unwrap().clear();
    draw(api, stand, device, view);
    let all = std::mem::take(&mut *crate::vh::fake::DRAWN.lock().unwrap());
    let mut parts = all.iter().filter(|l| !l.starts_with('R')).map(|l| l.splitn(8, ' ').collect::<Vec<_>>()).peekable();
    let mut out = Vec::new();
    while let Some(p) = parts.next() {
        let n = |i: usize| p[i].parse::<f32>().unwrap();
        let (x, y) = ((n(2) * w - card.x) / card.k, (n(3) * h - card.y) / card.k);
        let (text, picture, left, wide, mid, size) = if p[0] == "I" {
            let (wide, high) = (n(4) * w / card.k, n(5) * h / card.k);
            let (w, h) = seen(p[7]).unwrap_or((wide, high));
            (String::new(), p[7].to_owned(), x + (wide - w) / 2.0, w, y + high / 2.0, h)
        } else {
            let shadow = p[5] == format!("{INK:06x}ff") && parts.peek().is_some_and(|next| next[0] == "T" && next[7] == p[7]);
            if shadow || !p[5].ends_with("ff") {
                continue;
            }
            let (text, size) = (p[7].trim_matches(['\u{202B}', '\u{202C}']), n(4) * h / card.k);
            let wide = wide(text) * size;
            (text.to_owned(), String::new(), x - wide * n(6) / 2.0, wide, y + 0.665 * size, size)
        };
        let left = if mirror { card.wide / card.k - left - wide } else { left };
        out.push(Piece { text, picture, left, right: left + wide, mid, size });
    }
    out
}

/// What is wrong with a view as it is drawn: a text, a mark or a tube that leaves its place on the card or runs into
/// another one, a text too small to be read or cut off, a title or a key's mark that is not there or in the way of others.
pub(crate) fn faults(api: &Api, stand: Stand, device: Device, view: &View) -> Vec<String> {
    /// The least room between two on a line, and how exact pixels are.
    const GAP: f32 = 3.0;
    const PIXEL: f32 = 1.0;
    let window = WINDOW.get().unwrap();
    let card = Card::new(stand, window, super::high(view));
    let high = card.high / card.k;
    let every = drawn(api, stand, device, view);
    // What stands on the card for itself: texts, marks and tubes.
    let (all, large): (Vec<_>, Vec<_>) = every.into_iter().partition(|p| !p.text.is_empty() || seen(&p.picture).is_some());
    let mut out = Vec::new();
    let mut say = |what: &str, of: &[&Piece]| out.push(format!("{what}: {of:?}"));
    let titles = if api.has_images() { Head::new(&view.title, view.sign.is_some() && view.neon, lang::rtl()) } else { Head::plain(&view.title, false) };
    let of_the_title = |p: &Piece| !titles.drawn && titles.lines.contains(&p.text) && p.mid < STATUS - 20.0;
    let of_the_keys = |p: &Piece| (p.mid - (high - KEYS)).abs() < 3.0;
    let of_the_sections = |p: &Piece| !view.sections.is_empty() && (p.mid - TABS).abs() < 4.0;
    let of_the_help = |p: &Piece| p.mid > high - BOTTOM + 1.0 && !of_the_keys(p) && !view.sections.is_empty();
    for (i, p) in all.iter().enumerate() {
        let half = p.size / 2.0;
        // Only an arrow, a mark after the last section and the sign stand beside the texts' column.
        let (left, right) = if p.text.is_empty() || ["<", ">", "\u{203A}"].contains(&p.text.as_str()) { (LEFT - OUT, RIGHT + OUT) } else { (LEFT, RIGHT) };
        if p.left < left - PIXEL || p.right > right + PIXEL || p.mid + half > high - 20.0 || p.mid - half < 0.0 && !of_the_title(p) {
            say("outside", &[p]);
        }
        if !p.text.is_empty() && p.size < SMALLEST - 0.01 {
            say("too small", &[p]);
        }
        for o in all[..i].iter().filter(|o| (o.mid - p.mid).abs() < 0.8 * (half + o.size / 2.0)) {
            // The tubes of a scale belong together, and so do a mark and its letter.
            let one = p.is("Bar") && o.is("Bar") || [(p, o), (o, p)].iter().any(|(a, b)| (a.is("Cap") || a.is("Button")) && b.left > a.left && b.right < a.right);
            if !one && p.left < o.right + GAP && o.left < p.right + GAP {
                say("one over the other", &[o, p]);
            }
        }
        if of_the_help(p) && (p.mid - half < high - HELP[0] - 3.0 || p.mid + half > high - HELP[1] + 3.0) {
            say("the help leaves its place", &[p]);
        }
    }
    // The tubes of a scale stand apart, and what is selected is inside of its tube.
    for (a, b) in all.iter().zip(&all[1..]).filter(|(a, b)| a.is("Bar") && b.is("Bar") && (a.mid - b.mid).abs() < 1.0) {
        if b.left - a.left < 6.0 {
            say("tubes too close", &[a, b]);
        }
    }
    for pill in large.iter().filter(|p| p.is("Pill")) {
        let high = pill.picture.split("high: ").nth(1).and_then(|h| h.split(',').next()?.parse::<f32>().ok()).unwrap();
        for p in all.iter().filter(|p| (p.mid - pill.mid).abs() < high / 2.0) {
            if (p.mid - pill.mid).abs() + p.size / 2.0 > high / 2.0 - 3.0 || !of_the_sections(p) && (p.left < LEFT - PIXEL || p.right > RIGHT + PIXEL) {
                say("not in the tube", &[pill, p]);
            }
        }
    }
    // What is broken into lines is there to its end: the line of the weather, what is said above the rows, and the help.
    let letters = |text: &str| text.chars().filter(|c| !" |".contains(*c)).collect::<String>();
    // The hint for slow motion ends the line of the weather, or is left out whole.
    let slow = view.slow.as_ref().and_then(|slow| slow_key(device, slow).map(|key| (slow.name.as_str(), key)));
    let of_the_slow = |p: &Piece| {
        let named = |key: Key| matches!(key, Key::Cap(name) | Key::Letter(name) if name == p.text) || p.text == "\u{25B3}";
        (p.mid - STATUS).abs() < 12.0 && slow.is_some_and(|(name, key)| p.text == name && p.right > RIGHT - 1.0 || !p.text.is_empty() && named(key) && p.left > LEFT + 200.0)
    };
    let read = |from: f32, to: f32| {
        let mut lines: Vec<_> = all.iter().filter(|p| p.mid > from && p.mid < to && !of_the_title(p) && !of_the_slow(p)).collect();
        lines.sort_by(|a, b| (a.mid.round(), a.left).partial_cmp(&(b.mid.round(), b.left)).unwrap());
        lines.iter().map(|p| letters(&p.text)).collect::<String>()
    };
    let said = view.said.as_ref().map_or("", |s| &s.0);
    let more = view.more.as_ref().map_or("", |m| &m.0);
    let status = view.status.concat().concat();
    for (text, from, to) in [
        (status.as_str(), 100.0, TABS - 12.0),
        (said, top(view), top(view) + said_high(said) - 4.0),
        (&format!("{}{more}", view.help.0), high - BOTTOM + 1.0, high - KEYS - 6.0),
    ] {
        if !text.is_empty() && read(from, to) != letters(text) {
            out.push(format!("cut off: {text}: {}", read(from, to)));
        }
    }
    for row in &view.rows {
        let there = |text: &str| text.is_empty() || all.iter().any(|p| p.text == text);
        if !there(&row.label) || !there(&row.value) || !there(&row.note) {
            out.push(format!("a row that is not whole: {row:?}"));
        }
    }
    // The title is there, within the window, above everything else and apart from the sign and the tube.
    let pictures = large.iter().filter(|p| p.is("Title")).count();
    let words = all.iter().filter(|p| of_the_title(p)).map(|p| letters(&p.text)).collect::<String>();
    if pictures != usize::from(titles.drawn) || pictures == 0 && words != letters(&view.title) {
        out.push(format!("no title: {} {words}", view.title));
    }
    if titles.drawn {
        let inks = titles.lines.iter().enumerate().map(|(i, l)| (art::title_ink(l, f32::MIN, f32::MAX).unwrap(), titles.base + art::TITLE_LINE * titles.size * i as f32));
        for (ink, base) in inks {
            let above = (base - ink[2] * titles.size) * card.k + card.y;
            let ends = titles.x + ink[1] * titles.size;
            let limit = TITLE_ENDS[usize::from(titles.sign.is_none())];
            let more = if titles.size == TITLE { TITLE_MORE } else { 0.0 };
            if above < 16.0 * window.1 / 900.0 - 1.0 || ends > limit + more + PIXEL || titles.size < 40.0 || base > STATUS - 20.0 {
                out.push(format!("the title has no room: {titles:?} {above}"));
            }
        }
    }
    let marks: usize = view.hints.iter().map(|h| keys(device, h.0).len()).sum();
    let there = all.iter().filter(|p| of_the_keys(p) && p.text.is_empty()).count();
    let texts = all.iter().filter(|p| of_the_keys(p) && !p.text.is_empty() && p.size != 14.0).count();
    if api.has_images() && there != marks || view.hints.iter().any(|h| !all.iter().any(|p| of_the_keys(p) && p.text == h.1)) {
        out.push(format!("a key without its mark: {there} of {marks}, {texts}, {:?}", view.hints));
    }
    if let Some((at, of)) = view.place
        && !all.iter().any(|p| p.text == format!("{at} / {of}"))
    {
        out.push("not said where in the list".into());
    }
    // ViceHook keeps 64 pictures: with more at once it would load them anew all the time.
    let pictures: std::collections::HashSet<&str> = all.iter().chain(&large).map(|p| p.picture.as_str()).collect();
    if pictures.len() > 40 {
        out.push(format!("too many pictures at once: {}", pictures.len()));
    }
    // All of the card is in the window.
    if card.x < 0.0 || card.y < 0.0 || card.x + card.wide > window.0 || card.y + card.high > window.1 {
        out.push(format!("the card leaves the window: {card:?}"));
    }
    out
}

/// Whether the hint for slow motion is there.
pub(crate) fn tells_slow(api: &Api, stand: Stand, device: Device, view: &View) -> bool {
    let name = &view.slow.as_ref().unwrap().name;
    drawn(api, stand, device, view).iter().any(|p| p.text == *name && (p.mid - STATUS).abs() < 12.0 && (p.right - RIGHT).abs() < 1.0)
}

const USUALLY: Stand = Stand { size: 1.0, place: 4, alpha: 230 };

#[test]
fn many_rows_fit_and_the_rest_scrolls() {
    WINDOW.set(Some((1920.0, 1080.0)));
    let fits = |size: f32, said: Option<&str>, n: usize| fits(Stand { size, ..USUALLY }, said, n);
    assert_eq!([5, 11, 13, 14, 168].map(|n| fits(1.0, None, n)), [5, 11, 13, 12, 12]);
    assert_eq!([5, 11, 13].map(|n| fits(1.0, Some("one line|another one"), n)), [5, 11, 10]);
    assert_eq!([1.1, 1.2, 1.3].map(|size| fits(size, None, 168)), [10, 8, 7], "larger, there are fewer at once");
    assert_eq!(fits(0.7, None, 168), 12);
}

#[test]
fn widths_are_those_of_the_font() {
    assert!((wide("Snow") - 2.51).abs() < 0.02, "{}", wide("Snow"));
    assert!((wide("\u{0142}\u{017F}") - (72.0 + 90.0) / 250.0).abs() < 0.001);
    assert!(wide("\u{96EA}") > 0.9);
}

#[test]
fn texts_flow_into_lines() {
    let lines = |text: &str, room: f32| flow(text, 10.0, room);
    assert_eq!(lines("one two three", 1000.0), ["one two three"]);
    assert_eq!(lines("one two three", 45.0), ["one two", "three"]);
    assert_eq!(lines("one|two three", 1000.0), ["one", "two three"]);
    assert_eq!(lines("unbreakable word", 20.0), ["unbreakable", "word"]);
    assert_eq!(lines("雪が降る。雪", 41.0), ["雪が降", "る。雪"]);
    assert_eq!(lines("", 10.0), [""; 0]);
}

/// The card is within the window at every place, in windows of every shape, and so is what stands above it. At 100% it
/// has its own size.
#[test]
fn the_panel_is_in_the_window() {
    for window in [(1920.0, 1080.0), (3440.0, 1440.0), (1280.0, 960.0), (1280.0, 800.0), (5120.0, 1440.0), (800.0, 600.0), (3840.0, 2160.0)] {
        for (size, place) in (0..5).flat_map(|p| [0.7, 0.8, 0.9, 1.0, 1.1, 1.2, 1.3].map(|s| (s, p))) {
            let (card, part) = (Card::new(Stand { size, place, alpha: 255 }, window, HIGH), window.1 / 900.0);
            let above = card.y - ABOVE * card.k;
            assert!(card.x >= 0.0 && above >= 16.0 * part - 1.0, "{window:?} {size} {place}: {card:?}");
            assert!(card.x + card.wide <= window.0 && card.y + card.high <= window.1 - 20.0 * part + 1.0, "{window:?} {size} {place}: {card:?}");
            assert!(size > 1.0 || (card.high / card.k - HIGH).abs() < 1.5, "{window:?} {size} {place}: {card:?}");
            assert!((card.high / card.k) > 610.0);
        }
    }
    let card = Card::new(USUALLY, (1600.0, 900.0), HIGH);
    assert_eq!((card.x, card.y, card.wide, card.high, card.k), (1060.0, 66.0, 500.0, 806.0, 1.0));
}

/// The parts of the tube around the card touch each other and nothing else, for every title and in every size.
#[test]
fn the_tube_goes_all_around() {
    art::tests::AT_ONCE.set(true);
    let api = crate::vh::fake::api();
    for (window, size) in [((1280.0, 720.0), 1.0), ((1920.0, 1080.0), 1.1), ((1920.0, 1080.0), 0.7), ((3840.0, 2160.0), 1.3)] {
        WINDOW.set(Some(window));
        for title in ["Snow", "Seasons", "Off by default", "Weathers of each season"] {
            let view = View { neon: true, title: title.into(), sign: Some(Sign::Snow), ..View::default() };
            let stand = Stand { size, ..USUALLY };
            let (all, card) = (drawn(&api, stand, Device::Xbox, &view), Card::new(stand, window, super::high(&view)));
            let of = |name: &str| {
                let p = all.iter().find(|p| p.is(&format!("Frame({name}"))).unwrap_or_else(|| panic!("{name}"));
                [p.left, p.mid - p.size / 2.0, p.right, p.mid + p.size / 2.0].map(|v| (v * card.k).round())
            };
            let [a, b, c, d, left, right, bottom] = ["TopLeft", "TopRight", "BottomLeft", "BottomRight", "Left", "Right", "Bottom,"].map(of);
            assert_eq!((left[0], left[1], left[3]), (a[0], a[3], c[1]), "{window:?} {size} {title}");
            assert_eq!((right[2], right[1], right[3]), (b[2], b[3], d[1]), "{window:?} {size} {title}");
            assert_eq!((bottom[3], bottom[0], bottom[2]), (c[3], c[2], d[0]), "{window:?} {size} {title}");
            assert!(left[2] <= a[2] && right[0] >= b[0] && bottom[1] >= c[1]);
            // Open around the title.
            let head = Head::new(title, true, false);
            assert!(head.gap[0] < head.gap[1] - 60.0 && head.gap[1] < WIDE - art::ROUND, "{head:?}");
        }
    }
    art::tests::AT_ONCE.set(false);
}

/// The last tube of a scale stands apart from the arrow before the value, in every size and however wide the value is.
#[test]
fn a_scale_ends_before_the_arrow() {
    art::tests::AT_ONCE.set(true);
    let api = crate::vh::fake::api();
    let mut least = f32::MAX;
    for (high, size, many) in [720.0, 900.0, 1080.0, 1440.0].iter().flat_map(|h| [0.7, 0.8, 0.9, 1.0, 1.1, 1.2, 1.3].map(|s| (*h, s))).flat_map(|(h, s)| [3, 8, 10].map(|m| (h, s, m))) {
        WINDOW.set(Some((high * 16.0 / 9.0, high)));
        for value in (1..30).map(|n| "0".repeat(n)) {
            let scale = Some(Scale { lit: many, many, widest: wide(&value) });
            let row = Line { label: "Label".into(), value, kind: Kind::Choice, scale, ..Line::default() };
            let view = View { neon: true, title: "Snow".into(), rows: vec![row], sel: Some(0), whole: true, ..View::default() };
            let all = drawn(&api, Stand { size, ..USUALLY }, Device::Xbox, &view);
            let ends = all.iter().filter(|p| p.is("Bar")).map(|p| p.right).fold(f32::MIN, f32::max);
            let arrow = all.iter().find(|p| p.is("ArrowLeft")).unwrap();
            assert!(ends + 3.0 < arrow.left, "{high} {size} {many}: {ends} {arrow:?}");
            least = least.min(arrow.left - ends);
        }
    }
    assert!(least < 6.0, "the widest value that leaves room for the tubes is among them: {least}");
    art::tests::AT_ONCE.set(false);
}
