//! The panel as it is drawn: what the tests of the menu use, and tests of its own.

use super::*;

thread_local! {
    /// The window's size for a test.
    pub(crate) static WINDOW: std::cell::Cell<Option<(f32, f32)>> = const { std::cell::Cell::new(None) };
}

/// A text as it was drawn, or a picture (its text is empty), in the panel's units. Where the panel is mirrored, the
/// places are as if it were not.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Piece {
    pub(crate) text: String,
    pub(crate) left: f32,
    pub(crate) right: f32,
    pub(crate) mid: f32,
    /// The size of its font, or the picture's height.
    pub(crate) size: f32,
}

/// Draws `view` in a window of [`WINDOW`]'s size: its texts, without their shadows, and its pictures.
pub(crate) fn drawn(api: &Api, stand: Stand, device: Device, view: &View) -> Vec<Piece> {
    let pen = Pen::new(api, stand, WINDOW.get().unwrap());
    let (w, h) = pen.window;
    crate::vh::fake::DRAWN.lock().unwrap().clear();
    draw(api, stand, device, view);
    let all = std::mem::take(&mut *crate::vh::fake::DRAWN.lock().unwrap());
    let mut parts = all.iter().filter(|l| !l.starts_with('R')).map(|l| l.splitn(8, ' ').collect::<Vec<_>>()).peekable();
    let mut out = Vec::new();
    while let Some(p) = parts.next() {
        let n = |i: usize| p[i].parse::<f32>().unwrap();
        let (x, y) = ((n(2) * w - pen.x) / pen.k, (n(3) * h - pen.y) / pen.k);
        let (text, left, wide, mid, size) = if p[0] == "I" {
            let high = n(5) * h / pen.k;
            (String::new(), x, n(4) * w / pen.k, y + high / 2.0, high)
        } else {
            let shadow = p[5] == format!("{INK:06x}ff");
            if shadow && parts.peek().is_some_and(|next| next[0] == "T" && next[7] == p[7]) {
                continue;
            }
            let (text, size) = (p[7].trim_matches(['\u{202B}', '\u{202C}']), n(4) * h / pen.k);
            let wide = wide(text) * size;
            (text.to_owned(), x - wide * n(6) / 2.0, wide, y + 0.665 * size, size)
        };
        let left = if pen.mirror { WIDE - left - wide } else { left };
        out.push(Piece { text, left, right: left + wide, mid, size });
    }
    out
}

/// What is wrong with a view as it is drawn: a text or a small picture that leaves the panel or runs into another one
/// on its line, a text too small to be read or cut off, a help that leaves its place, a title or a key's mark that is
/// not there.
pub(crate) fn faults(api: &Api, stand: Stand, device: Device, view: &View) -> Vec<String> {
    /// The smallest font, and the least room between two on a line.
    const SMALLEST: f32 = 11.5;
    const GAP: f32 = 3.0;
    /// Pictures from this height on stand behind texts or apart from them.
    const LARGE: f32 = 26.0;
    /// The middle of the line of the keys, and half its height.
    const KEYS: (f32, f32) = (718.0, 14.0);
    let (large, all): (Vec<_>, Vec<_>) = drawn(api, stand, device, view).into_iter().partition(|p| p.text.is_empty() && p.size > LARGE);
    let of_the_keys = |p: &Piece| p.left >= LEFT - 1.0 && (p.mid - KEYS.0).abs() < 5.0;
    let mut out = Vec::new();
    let mut say = |what: &str, of: &[&Piece]| out.push(format!("{what}: {of:?}"));
    for (i, p) in all.iter().enumerate() {
        let half = p.size / 2.0;
        if p.left < 0.0 || p.right > WIDE || p.mid - half < 0.0 || p.mid + half > HIGH {
            say("outside", &[p]);
        }
        if !p.text.is_empty() && p.size < SMALLEST {
            say("too small", &[p]);
        }
        for o in all[..i].iter().filter(|o| (o.mid - p.mid).abs() < 0.8 * (half + o.size / 2.0)) {
            if p.left < o.right + GAP && o.left < p.right + GAP {
                say("one over the other", &[o, p]);
            }
        }
        let of_the_help = view.graph.is_none() && p.left >= LEFT - 1.0 && p.mid > BOTTOM && !of_the_keys(p);
        if of_the_help && (p.mid - half < BOTTOM || p.mid + half > KEYS.0 - KEYS.1) {
            say("the help leaves its place", &[p]);
        }
    }
    // What is broken into lines is there to its end: above the title, above the rows and below them.
    let letters = |text: &str| text.chars().filter(|c| !" |".contains(*c)).collect::<String>();
    let read = |from: f32, to: f32| all.iter().filter(|p| p.left >= LEFT - 1.0 && p.mid > from && p.mid < to).map(|p| letters(&p.text)).collect::<String>();
    let said = view.said.as_ref().map_or("", |s| &s.0);
    for (text, from, to) in [(view.crumb.as_str(), 20.0, 60.0), (said, 160.0, 215.0), (&view.help.0, BOTTOM, KEYS.0 - 5.0)] {
        if view.graph.is_none() && !read(from, to).starts_with(&letters(text)) {
            out.push(format!("cut off: {text}: {}", read(from, to)));
        }
    }
    if !all.iter().any(|p| p.text == view.title) && !large.iter().any(|p| p.left > COLUMN && p.left < LEFT) {
        out.push(format!("no title: {}", view.title));
    }
    let marks: usize = view.hints.iter().map(|h| keys(device, h.0).len()).sum();
    let there = all.iter().filter(|p| of_the_keys(p)).count();
    if there != marks + view.hints.len() + usize::from(view.place.is_some()) {
        out.push(format!("a key without its mark: {there} of {marks}, {:?}", view.hints));
    }
    out
}

#[test]
fn many_rows_fit_and_the_rest_scrolls() {
    assert_eq!([5, 9, 11, 12, 168].map(|n| fits(n, false, false)), [5, 9, 11, 11, 11]);
    assert_eq!([5, 9, 11].map(|n| fits(n, true, false)), [5, 9, 9]);
    assert_eq!(fits(12, false, true), 6);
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

/// The panel is within the window at every place, in windows of every shape.
#[test]
fn the_panel_is_in_the_window() {
    let api = crate::vh::fake::api();
    for window in [(1920.0, 1080.0), (3440.0, 1440.0), (1280.0, 960.0), (1280.0, 800.0), (5120.0, 1440.0), (800.0, 600.0)] {
        for (size, place) in (0..5).flat_map(|p| [0.7, 1.0, 1.3].map(|s| (s, p))) {
            let pen = Pen::new(&api, Stand { size, place, alpha: 255 }, window);
            assert!(pen.x >= 0.0 && pen.y >= 0.0, "{window:?} {size} {place}");
            assert!(pen.x + WIDE * pen.k <= window.0 + 1.0 && pen.y + HIGH * pen.k <= window.1 + 1.0, "{window:?} {size} {place}");
        }
    }
}
