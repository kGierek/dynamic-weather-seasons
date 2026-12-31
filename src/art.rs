//! The pictures of the menu: titles as signs of light, the tubes around the card and around what is selected, and small
//! marks. ViceHook scales a picture without filtering it down, so each one is drawn at the size it is shown in, once: on a
//! thread of its own, into a PNG file, whose path ViceHook gets. The files are kept in the temporary folder and used again
//! by the next start.

mod draw;

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard, Once};
use std::thread::{Builder, JoinHandle};
use std::time::{Duration, SystemTime};

use miniz_oxide::deflate::compress_to_vec_zlib;
use ttf_parser::{Face, GlyphId};

use crate::vh::Api;
use draw::{Bitmap, Cover, Lines, Outline, arc, path, reach};

/// A picture to show. Lengths are in units of the panel, but for the size of a title. A `bool`, or `glow`: with its light.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Picture {
    /// A text in the font of the titles, a new line after each `|`, with this size in tenths of a unit. It hangs at the
    /// beginning of its first line, on the line it is written on.
    Title(String, u16, bool),
    /// A part of the tube around the card, which hangs at the corner or the edge it is for.
    Frame(Part, bool),
    /// The light behind the title. It hangs at the card's corner.
    Light,
    /// The tube around what is selected. It hangs at its corner.
    Pill { wide: u16, high: u16, lit: bool, glow: bool },
    /// The weather's sign, this wide, about its middle.
    Sign(Sign, u16),
    /// A tube of a scale, and the light around it, about its middle.
    Bar(Hue),
    Around(Hue),
    /// The dot after what is new, about its middle.
    Dot(Hue),
    /// The light behind a text, to be stretched to the text's size.
    Haze(Hue),
    /// The arrows beside a value, and that of a row that opens a page, in this colour, about their middle.
    ArrowLeft,
    ArrowRight,
    Chevron(u32),
    /// A pad's round button with what is on it, and the outline of a cap, this wide, about their middle.
    Button(Mark),
    Cap(u16),
}

/// The colours of a tube: lit in one of two, or not lit.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Hue {
    Aqua,
    Pink,
    Unlit,
}

/// The corners and sides of the tube around the card. The upper ones have an end, this far from their corner.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Part {
    TopLeft(u16),
    TopRight(u16),
    BottomLeft,
    BottomRight,
    /// These are the same all along: they are to be stretched.
    Left,
    Right,
    Bottom,
}

/// What the weather is like.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Sign {
    Sun,
    Cloud,
    Fog,
    Rain,
    Storm,
    Snow,
}

/// What is on a pad's button. The letters are written over it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Mark {
    Cross,
    Square,
    Circle,
    Triangle,
    Letter,
}

/// A picture that can be drawn: its number in ViceHook, its size, and how far from its corner the point is that it hangs
/// at, in pixels. (Of one that is mirrored: from the corner that was the left one.)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Image {
    pub texture: i32,
    pub wide: u32,
    pub high: u32,
    pub left: i32,
    pub top: i32,
}

/// The card's width, the rounding of its corners and how far inside its edge the tube runs.
pub(crate) const CARD: f32 = 500.0;
pub(crate) const ROUND: f32 = 36.0;
const INSIDE: f32 = 2.0;
/// The height of a cap, and the colour of its edge and of a button's.
pub(crate) const CAP: f32 = 24.0;
const EDGE: u32 = 0x7780B4;

/// A tube of light: its glass and the light in it as strokes (width and colour), and what falls off from both (the blur's
/// standard deviation, colour and strength), each from the innermost on.
struct Tube {
    strokes: &'static [(f32, u32)],
    glows: &'static [(f32, u32, f32)],
}

const HALO: u32 = 0x1FCFD6;
const NEON: Tube = Tube { strokes: &[(3.2, 0xDDFFFE), (5.44, HALO)], glows: &[(4.0, HALO, 1.0), (14.0, HALO, 0.85)] };
const PLAIN: Tube = Tube { strokes: &[(1.8, 0x46C4CB)], glows: &[] };
/// How far that light is seen, and how long a corner is until the tube is as straight as without it.
const FAR: f32 = 40.0;
const STRAIGHT: f32 = ROUND + 44.0;

/// The colours of a title, and its light at a size of [`FULL`], as in [`Tube::glows`].
const TITLE: u32 = 0xFFF0FA;
const TITLE_GLOWS: [(f32, u32, f32); 4] = [(1.5, 0xFF9ADB, 1.0), (4.5, 0xFF49BB, 1.0), (11.0, PINK, 1.0), (26.0, PINK, 0.85)];
const FULL: f32 = 158.0;
const PINK: u32 = 0xFF2EAA;
/// The distance of a title's lines, in parts of its size.
pub(crate) const TITLE_LINE: f32 = 0.72;

/// Damion with more accented letters (OFL, see THIRD-PARTY.txt).
const FONT: &[u8] = include_bytes!("art/title.ttf");

static FACE: LazyLock<Option<Face<'static>>> = LazyLock::new(|| Face::parse(FONT, 0).ok());

/// Whether the font of the titles has every letter of `text`.
pub(crate) fn writes(text: &str) -> bool {
    FACE.as_ref().is_some_and(|f| text.chars().all(|c| f.glyph_index(c).is_some()))
}

/// How far the outlines of a text in the font of the titles reach between two heights, in parts of the font's size: from
/// and to where from its beginning, and how high. `None` where nothing is. Heights go up from the line it is written on.
pub(crate) fn title_ink(text: &str, from: f32, to: f32) -> Option<[f32; 3]> {
    let face = FACE.as_ref()?;
    let mut ink: Option<[f32; 3]> = None;
    for (id, x) in placed(face, text) {
        let mut outline = Outline::new(x, 0.0, 1.0 / f32::from(face.units_per_em()));
        _ = face.outline_glyph(id, &mut outline);
        for (x, y) in outline.lines.iter().map(|l| (l[0], -l[1])).filter(|p| (from..=to).contains(&p.1)) {
            let [left, right, top] = ink.unwrap_or([x, x, y]);
            ink = Some([left.min(x), right.max(x), top.max(y)]);
        }
    }
    ink
}

/// The glyphs of `text` with their places, in parts of the font's size.
fn placed(face: &Face, text: &str) -> Vec<(GlyphId, f32)> {
    let unit = f32::from(face.units_per_em());
    let closer = |a: GlyphId, b: GlyphId| {
        let tables = face.tables().kern.into_iter().flat_map(|k| k.subtables);
        tables.filter(|t| t.horizontal).find_map(|t| t.glyphs_kerning(a, b)).map_or(0.0, f32::from)
    };
    let (mut out, mut x, mut last) = (Vec::new(), 0.0, None);
    for id in text.chars().filter_map(|c| face.glyph_index(c)) {
        x += last.map_or(0.0, |l| closer(l, id)) / unit;
        out.push((id, x));
        x += face.glyph_hor_advance(id).map_or(0.0, f32::from) / unit;
        last = Some(id);
    }
    out
}

// ---- What there is ----------------------------------------------------------

enum State {
    Making,
    /// The file is written; ViceHook does not know it yet.
    Made(PathBuf),
    Ready(Image),
    Failed,
}

/// A picture with the pixels of 1024 units, and whether it is mirrored.
type Key = (Picture, u32, bool);

#[derive(Default)]
struct Shelf {
    all: HashMap<Key, State>,
    todo: VecDeque<Key>,
    /// The thread that makes them, and whether it still takes what is in `todo`: it ends when nothing is left.
    worker: Option<JoinHandle<()>>,
    working: bool,
}

static SHELF: LazyLock<Mutex<Shelf>> = LazyLock::new(Mutex::default);

fn shelf() -> MutexGuard<'static, Shelf> {
    SHELF.lock().unwrap_or_else(|e| e.into_inner())
}

/// `picture` where a unit has `k` pixels. While it is being made, before all that was asked for earlier, the same one of the
/// closest other size that there is, to be scaled. `None` without any, and where it cannot be shown.
pub(crate) fn get(api: &Api, picture: &Picture, k: f32, mirror: bool) -> Option<Image> {
    if !api.has_images() {
        return None;
    }
    let key = (picture.clone(), (k * 1024.0).round() as u32, mirror);
    let shown = |texture: i32| image(&key).map(|image| Image { texture, ..image });
    #[cfg(test)]
    if tests::AT_ONCE.get() {
        return shown(tests::at_once(picture));
    }
    let mut shelf = shelf();
    match shelf.all.get(&key) {
        Some(&State::Ready(image)) => return Some(image),
        Some(State::Made(path)) => {
            let texture = path.to_str().map_or(-1, |p| api.texture(p));
            let image = Some(texture).filter(|&t| t >= 0).and_then(shown);
            shelf.all.insert(key, image.map_or(State::Failed, State::Ready));
            return image;
        }
        Some(State::Failed) => return None,
        Some(State::Making) => shelf.hurry(&key),
        None => {
            shelf.all.insert(key.clone(), State::Making);
            shelf.todo.push_back(key.clone());
            shelf.start();
        }
    }
    shelf.near(&key).and_then(shown)
}

/// Whether `picture` is being made in this size, so that [`get`] will have it soon.
pub(crate) fn coming(api: &Api, picture: &Picture, k: f32, mirror: bool) -> bool {
    api.has_images() && matches!(shelf().all.get(&(picture.clone(), (k * 1024.0).round() as u32, mirror)), Some(State::Making | State::Made(..)))
}

impl Shelf {
    /// Starts the thread, unless it runs.
    fn start(&mut self) {
        if self.working && self.worker.as_ref().is_some_and(|w| !w.is_finished()) {
            return;
        }
        // One that has nothing left to do ends at once, without this lock.
        if let Some(last) = self.worker.take() {
            let _ = last.join();
        }
        self.worker = Builder::new().name("menu-art".into()).spawn(work).ok();
        self.working = self.worker.is_some();
    }

    /// Puts one that is asked for again before the others.
    fn hurry(&mut self, key: &Key) {
        if let Some(at) = self.todo.iter().position(|k| k == key)
            && let Some(key) = self.todo.remove(at)
        {
            self.todo.push_front(key);
        }
    }

    fn near(&self, (picture, k, mirror): &Key) -> Option<i32> {
        let ready = self.all.iter().filter_map(|((of, size, way), state)| match state {
            State::Ready(image) if of == picture && way == mirror => Some((size.abs_diff(*k), image.texture)),
            _ => None,
        });
        ready.min().map(|r| r.1)
    }
}

/// Makes what is to be made, one after the other.
fn work() {
    let dir = std::env::temp_dir().join(crate::NAME);
    static FIRST: Once = Once::new();
    FIRST.call_once(|| {
        let _ = std::fs::create_dir_all(&dir);
        clear(&dir);
    });
    let next = || {
        let mut shelf = shelf();
        let key = shelf.todo.pop_front();
        shelf.working = key.is_some();
        key
    };
    while let Some(key) = next() {
        let made = make(&dir, &key);
        if made.is_none() {
            tracing::warn!("menu: {:?} at {}/1024 could not be made", key.0, key.1);
        }
        shelf().all.insert(key, made.map_or(State::Failed, State::Made));
    }
}

/// Removes files that no start has made or used for a month.
fn clear(dir: &Path) {
    const MONTH: Duration = Duration::from_secs(30 * 24 * 3600);
    let old = |t: SystemTime| t.elapsed().is_ok_and(|age| age > MONTH);
    for file in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if file.metadata().and_then(|m| m.modified()).is_ok_and(old) {
            let _ = std::fs::remove_file(file.path());
        }
    }
}

/// FNV-1a, on from an earlier sum.
const fn sum(mut sum: u64, bytes: &[u8]) -> u64 {
    let mut i = 0;
    while i < bytes.len() {
        sum = (sum ^ bytes[i] as u64).wrapping_mul(0x100_0000_01B3);
        i += 1;
    }
    sum
}

/// Two sums of all that decides how a picture is drawn: this code and the font.
const DRAWN_BY: [u64; 2] = [drawn_by(0xCBF2_9CE4_8422_2325), drawn_by(0x6C62_272E_07BB_0142)];

const fn drawn_by(from: u64) -> u64 {
    sum(sum(sum(from, include_bytes!("art.rs")), include_bytes!("art/draw.rs")), FONT)
}

/// The file of a picture: an earlier one of the same content, or a new one.
fn make(dir: &Path, key: &Key) -> Option<PathBuf> {
    let name = DRAWN_BY.map(|by| format!("{:016x}", sum(by, format!("{key:?}").as_bytes()))).concat();
    let path = dir.join(name + ".png");
    // Written under another name first, so that a file with this name is a whole one.
    if std::fs::read(&path).is_ok_and(|png| is_whole(&png)) {
        let _ = std::fs::File::options().append(true).open(&path).and_then(|f| f.set_modified(SystemTime::now()));
        return Some(path);
    }
    let part = path.with_extension("part");
    std::fs::write(&part, write_png(&drawn(key)?)).ok()?;
    std::fs::rename(&part, &path).ok()?;
    Some(path)
}

// ---- What they look like ----------------------------------------------------

/// The size of a picture and where in it the point is that it hangs at, as if it were not mirrored. Without a texture yet.
fn image((picture, k, _): &Key) -> Option<Image> {
    let k = *k as f32 / 1024.0;
    let [left, top, right, bottom] = room(picture)?.map(|units| (units * k).ceil() as i32);
    // What is to be stretched is the same all along.
    let [left, right] = if let Picture::Frame(Part::Bottom, _) = picture { [0, 4] } else { [left, right] };
    let [top, bottom] = if let Picture::Frame(Part::Left | Part::Right, _) = picture { [0, 4] } else { [top, bottom] };
    let [wide, high] = [left + right, top + bottom].map(|size| size as u32);
    ((1..=4096).contains(&wide) && (1..=4096).contains(&high)).then_some(Image { texture: -1, wide, high, left, top })
}

/// How far a picture reaches from the point it hangs at: to the left, up, to the right and down.
fn room(picture: &Picture) -> Option<[f32; 4]> {
    let about = |wide: f32, high: f32| [wide / 2.0, high / 2.0, wide / 2.0, high / 2.0];
    Some(match *picture {
        Picture::Title(ref text, size, glow) => {
            let size = f32::from(size) / 10.0;
            let far = if glow { 62.0 * light(size) } else { 2.0 };
            let mut out = [f32::MIN; 4];
            for (i, line) in text.split('|').enumerate() {
                let base = TITLE_LINE * size * i as f32;
                let ink = title_ink(line, f32::MIN, f32::MAX)?;
                let low = title_ink(line, f32::MIN, 0.0).map_or(0.0, |_| lowest(line));
                let one = [-ink[0] * size, ink[2] * size - base, ink[1] * size, base - low * size];
                out = std::array::from_fn(|i| out[i].max(one[i] + far));
            }
            out
        }
        Picture::Frame(part, glow) => {
            let (far, near, straight) = if glow { (FAR, FAR + 4.0, STRAIGHT) } else { (1.0, 4.0, ROUND + 2.0) };
            match part {
                Part::TopLeft(end) => [far, far, f32::from(end) + near, straight],
                Part::TopRight(end) => [f32::from(end) + near, far, far, straight],
                Part::BottomLeft => [far, straight, straight, far],
                Part::BottomRight => [straight, straight, far, far],
                Part::Left => [far, 0.0, near, 0.0],
                Part::Right => [near, 0.0, far, 0.0],
                Part::Bottom => [0.0, near, 0.0, far],
            }
        }
        Picture::Light => [0.0, 0.0, CARD, 182.0],
        Picture::Pill { wide, high, lit, glow } => {
            let far = if lit && glow { 27.0 } else { 2.0 };
            [far, far, f32::from(wide) + far, f32::from(high) + far]
        }
        Picture::Sign(_, size) => about(f32::from(size) + 80.0, f32::from(size) + 80.0),
        Picture::Bar(_) => about(8.0, 26.0),
        Picture::Around(_) => about(34.0, 52.0),
        Picture::Dot(_) => about(26.0, 26.0),
        Picture::Haze(_) => about(96.0, 40.0),
        Picture::ArrowLeft | Picture::ArrowRight => about(15.0, 20.0),
        Picture::Chevron(_) => about(13.0, 20.0),
        Picture::Button(_) => about(26.0, 26.0),
        Picture::Cap(wide) => about(f32::from(wide) + 2.0, CAP + 2.0),
    })
}

/// How far the light of a title of this size falls, against that of [`TITLE_GLOWS`]: less than the letters get smaller.
fn light(size: f32) -> f32 {
    (size / FULL).sqrt()
}

/// How far a text in the font of the titles reaches below the line it is written on, in parts of the font's size.
fn lowest(text: &str) -> f32 {
    let Some(face) = FACE.as_ref() else { return 0.0 };
    let low = text.chars().filter_map(|c| face.glyph_bounding_box(face.glyph_index(c)?)).map(|b| f32::from(b.y_min));
    low.fold(0.0, f32::min) / f32::from(face.units_per_em())
}

/// A sheet of pixels on which a picture is drawn, in units from the point it hangs at.
struct Sheet {
    out: Bitmap,
    x: f32,
    y: f32,
    k: f32,
}

impl Sheet {
    fn new(wide: usize, high: usize, x: f32, y: f32, k: f32) -> Self {
        Self { out: Bitmap::new(wide, high), x, y, k }
    }

    fn lines(&self, lines: &[[f32; 4]], width: f32) -> Cover {
        let lines: Lines = lines.iter().map(|l| [l[0] * self.k + self.x, l[1] * self.k + self.y, l[2] * self.k + self.x, l[3] * self.k + self.y]).collect();
        Cover::lines(self.out.wide, self.out.high, &lines, width * self.k)
    }

    /// Each pixel by how many units its middle is inside of something.
    fn inside(&self, of: impl Fn(f32, f32) -> f32) -> Cover {
        Cover::by(self.out.wide, self.out.high, |x, y| of((x - self.x) / self.k, (y - self.y) / self.k) * self.k + 0.5)
    }

    /// As strong as `of` says at each pixel's middle.
    fn shade(&self, of: impl Fn(f32, f32) -> f32) -> Cover {
        Cover::by(self.out.wide, self.out.high, |x, y| of((x - self.x) / self.k, (y - self.y) / self.k))
    }

    /// Lays the light that falls off from `cover` below it: each blur is that of the one before with what it is around.
    fn glow(&mut self, cover: &Cover, glows: &[(f32, u32, f32)]) {
        let mut all: Vec<(Cover, u32)> = Vec::new();
        for &(sigma, rgb, strength) in glows {
            let from = all.iter().fold(None, |sum: Option<Cover>, (one, _)| Some(sum.map_or_else(|| cover.over(one), |sum| sum.over(one))));
            all.push((from.as_ref().unwrap_or(cover).blurred(sigma * self.k).times(strength), rgb));
        }
        all.iter().rev().for_each(|(one, rgb)| self.out.lay(one, *rgb));
    }

    fn tube(&mut self, lines: &[[f32; 4]], tube: &Tube) {
        let strokes: Vec<_> = tube.strokes.iter().map(|&(width, rgb)| (self.lines(lines, width), rgb)).collect();
        if let Some((widest, _)) = strokes.last() {
            self.glow(widest, tube.glows);
        }
        strokes.iter().rev().for_each(|(stroke, rgb)| self.out.lay(stroke, *rgb));
    }
}

/// How far a point is inside a box with round corners, which begins at 0.
fn in_box(x: f32, y: f32, wide: f32, high: f32, round: f32) -> f32 {
    let (dx, dy) = ((x - wide / 2.0).abs() - wide / 2.0 + round, (y - high / 2.0).abs() - high / 2.0 + round);
    round - dx.max(0.0).hypot(dy.max(0.0)) - dx.max(dy).min(0.0)
}

/// Draws a picture.
fn drawn(key: &Key) -> Option<Bitmap> {
    let Image { wide, high, left, top, .. } = image(key)?;
    let k = key.1 as f32 / 1024.0;
    let (wide, high) = (wide as usize, high as usize);
    // The light of what goes on beyond the picture falls into it, too.
    let spare = match key.0 {
        Picture::Frame(_, true) => NEON.glows.iter().map(|g| reach(g.0 * k)).sum(),
        _ => 0,
    };
    let mut sheet = Sheet::new(wide + 2 * spare, high + 2 * spare, (left + spare as i32) as f32, (top + spare as i32) as f32, k);
    paint(&mut sheet, &key.0)?;
    let out = if spare > 0 { sheet.out.part(spare, spare, wide, high) } else { sheet.out };
    Some(if key.2 { out.mirrored() } else { out })
}

fn paint(sheet: &mut Sheet, picture: &Picture) -> Option<()> {
    const WHITE: u32 = 0xFFFFFF;
    match *picture {
        Picture::Title(ref text, size, glow) => title(sheet, text, f32::from(size) / 10.0, glow)?,
        Picture::Frame(part, glow) => sheet.tube(&frame(part), if glow { &NEON } else { &PLAIN }),
        Picture::Light => {
            let card = sheet.inside(|x, y| in_box(x, y, CARD, 4.0 * ROUND + 182.0, ROUND));
            let light = sheet.shade(|x, y| 0.30 * (1.0 - ((x - 0.4 * CARD) / 420.0).hypot(y / 260.0) / 0.7).max(0.0));
            sheet.out.lay(&light.with(&card, |a, b| a * b), PINK);
        }
        Picture::Pill { wide, high, lit, glow } => pill(sheet, f32::from(wide), f32::from(high), lit, glow),
        Picture::Sign(sign, size) => {
            let part = f32::from(size) / 80.0;
            let lines: Lines = signs(sign).iter().map(|l| l.map(|v| (v - 40.0) * part)).collect();
            let strokes = [(3.0 * part, NEON.strokes[0].1), (5.1 * part, HALO)];
            let widest = sheet.lines(&lines, strokes[1].0);
            sheet.glow(&widest, NEON.glows);
            sheet.out.lay(&widest, strokes[1].1);
            sheet.out.lay(&sheet.lines(&lines, strokes[0].0), strokes[0].1);
        }
        Picture::Bar(hue) => {
            let line = [[0.0, -9.0, 0.0, 9.0]];
            let (core, halo) = match hue {
                Hue::Aqua => (0xD9FFFE, Some(0x28D8DE)),
                Hue::Pink => (0xFFE6F6, Some(0xFF3FB4)),
                Hue::Unlit => (0x4A527F, None),
            };
            if let Some(halo) = halo {
                sheet.out.lay(&sheet.lines(&line, 5.5), halo);
            }
            sheet.out.lay(&sheet.lines(&line, 3.0), core);
        }
        Picture::Around(hue) => {
            let bar = sheet.lines(&[[0.0, -9.0, 0.0, 9.0]], 5.5);
            sheet.out.lay(&bar.blurred(5.0 * sheet.k), if hue == Hue::Pink { PINK } else { HALO });
        }
        Picture::Dot(hue) => {
            let (core, around) = if hue == Hue::Pink { (0xFFE6F6, 0xFF3FB4) } else { (0xE6FFFE, 0x28D8DE) };
            let ball = |sheet: &Sheet, r: f32| sheet.inside(|x, y| r - x.hypot(y));
            sheet.out.lay(&ball(sheet, 5.5).blurred(2.5 * sheet.k), around);
            sheet.out.lay(&ball(sheet, 3.5), core);
        }
        Picture::Haze(hue) => {
            let bar = sheet.inside(|x, y| in_box(x + 32.0, y + 6.0, 64.0, 12.0, 6.0));
            sheet.out.lay(&bar.blurred(5.0 * sheet.k), if hue == Hue::Pink { PINK } else { 0x28D8DE });
        }
        Picture::ArrowLeft | Picture::ArrowRight => {
            let way = if *picture == Picture::ArrowLeft { 1.0 } else { -1.0 };
            let corners = [[5.5 * way, -8.0], [5.5 * way, 8.0], [-5.5 * way, 0.0], [5.5 * way, -8.0]];
            let lines = path(&corners.map(|[x, y]| [x * sheet.k + sheet.x, y * sheet.k + sheet.y]));
            sheet.out.lay(&Cover::shapes(sheet.out.wide, sheet.out.high, &[lines]), 0xFFE1F4);
        }
        Picture::Chevron(rgb) => sheet.out.lay(&sheet.lines(&path(&[[-3.5, -7.0], [3.5, 0.0], [-3.5, 7.0]]), 2.5), rgb),
        Picture::Button(mark) => {
            sheet.out.lay(&sheet.lines(&arc([0.0; 2], 10.6, 0.0, 360.0), 1.3), EDGE);
            let lines = match mark {
                Mark::Cross => vec![[-4.2, -4.2, 4.2, 4.2], [4.2, -4.2, -4.2, 4.2]],
                Mark::Square => path(&[[-4.6, -4.6], [4.6, -4.6], [4.6, 4.6], [-4.6, 4.6], [-4.6, -4.6]]),
                Mark::Circle => arc([0.0; 2], 5.1, 0.0, 360.0),
                Mark::Triangle => path(&[[0.0, -5.6], [5.3, 3.6], [-5.3, 3.6], [0.0, -5.6]]),
                Mark::Letter => Vec::new(),
            };
            sheet.out.lay(&sheet.lines(&lines, 2.0), WHITE);
        }
        Picture::Cap(wide) => {
            let wide = f32::from(wide);
            let edge = sheet.shade(|x, y| {
                let inside = in_box(x + wide / 2.0, y + CAP / 2.0, wide, CAP, 6.0);
                ((0.65 - (inside - 0.65).abs()) * sheet.k + 0.5).min(1.3 * sheet.k)
            });
            sheet.out.lay(&edge, EDGE);
        }
    }
    Some(())
}

/// The way of the tube around the card, from the point that this part of it hangs at. It goes on beyond the picture.
fn frame(part: Part) -> Lines {
    const ON: f32 = 400.0;
    // The turn from one side to the other, and the upright side on from there.
    let corner = |x: f32, y: f32| {
        let on = |t: f32| {
            let along = |t: f32| INSIDE + (ROUND - INSIDE) * t * t;
            [x * along(1.0 - t), y * along(t)]
        };
        let turn: Vec<_> = (0..=16u8).map(|i| on(f32::from(i) / 16.0)).collect();
        [path(&turn), vec![[x * INSIDE, y * ROUND, x * INSIDE, y * ON]]].concat()
    };
    match part {
        Part::TopLeft(end) => [corner(1.0, 1.0), vec![[ROUND, INSIDE, f32::from(end).max(ROUND), INSIDE]]].concat(),
        Part::TopRight(end) => [corner(-1.0, 1.0), vec![[-ROUND, INSIDE, -f32::from(end).max(ROUND), INSIDE]]].concat(),
        Part::BottomLeft => [corner(1.0, -1.0), vec![[ROUND, -INSIDE, ON, -INSIDE]]].concat(),
        Part::BottomRight => [corner(-1.0, -1.0), vec![[-ROUND, -INSIDE, -ON, -INSIDE]]].concat(),
        Part::Left => vec![[INSIDE, -ON, INSIDE, ON]],
        Part::Right => vec![[-INSIDE, -ON, -INSIDE, ON]],
        Part::Bottom => vec![[-ON, -INSIDE, ON, -INSIDE]],
    }
}

/// A title, with its light around it or plain.
fn title(sheet: &mut Sheet, text: &str, size: f32, glow: bool) -> Option<()> {
    let face = FACE.as_ref()?;
    let unit = size * sheet.k / f32::from(face.units_per_em());
    let mut shapes = Vec::new();
    for (i, line) in text.split('|').enumerate() {
        for (id, x) in placed(face, line) {
            let mut outline = Outline::new(sheet.x + x * size * sheet.k, sheet.y + TITLE_LINE * size * sheet.k * i as f32, unit);
            _ = face.outline_glyph(id, &mut outline);
            shapes.push(outline.lines);
        }
    }
    let cover = Cover::shapes(sheet.out.wide, sheet.out.high, &shapes);
    if glow {
        for (sigma, rgb, strength) in TITLE_GLOWS.into_iter().rev() {
            sheet.out.lay(&cover.blurred(sigma * light(size) * sheet.k).times(strength), rgb);
        }
    }
    sheet.out.lay(&cover, if glow { TITLE } else { 0xFF96DA });
    Some(())
}

/// The tube around what is selected. Lit, it gives its light to both sides, over a faint colour inside.
fn pill(sheet: &mut Sheet, wide: f32, high: f32, lit: bool, glow: bool) {
    let glass = if glow || !lit { 3.0 } else { 2.0 };
    let round = (high / 2.0).min(26.0);
    let all = sheet.inside(|x, y| in_box(x, y, wide, high, round));
    let inner = sheet.inside(|x, y| in_box(x - glass, y - glass, wide - 2.0 * glass, high - 2.0 * glass, round - glass));
    if !lit {
        let middle = sheet.inside(|x, y| 0.6 - (in_box(x, y, wide, high, round) - glass / 2.0).abs());
        sheet.out.lay(&all.with(&inner, |a, b| a - a * b), 0x4A527F);
        sheet.out.lay(&middle, 0x6F78A8);
        return;
    }
    let k = sheet.k;
    if glow {
        for (sigma, rgb, strength) in [(10.0, PINK, 0.8), (2.5, 0xFF4FBC, 1.0)] {
            sheet.out.lay(&all.blurred(sigma * k).with(&all, |light, a| light * strength * (1.0 - a)), rgb);
        }
    }
    sheet.out.lay(&all.with(&all, |a, _| a * 0.16), PINK);
    if glow {
        for (sigma, rgb, strength) in [(9.0, PINK, 0.45), (3.0, 0xFF4FBC, 1.0)] {
            sheet.out.lay(&inner.blurred(sigma * k).with(&inner, |dark, a| (1.0 - dark) * strength * a), rgb);
        }
    }
    sheet.out.lay(&all.with(&inner, |a, b| a - a * b), 0xFFE1F4);
}

/// The lines of the weather's signs, in a square of 80.
fn signs(sign: Sign) -> Lines {
    // A cloud: arcs from its lower left end round to its lower right one, and a straight line back. This much of its size, so
    // far down from the middle.
    let cloud = |part: f32, down: f32| {
        let arcs = [([-19.0, 5.5], 14.5, 90.0, 261.3), ([-3.5, -7.0], 17.8, 185.9, 352.4), ([18.5, 5.0], 15.0, 253.1, 450.0)];
        let mut lines: Lines = arcs.into_iter().flat_map(|(at, r, from, to)| arc(at, r, from, to)).collect();
        lines.push([18.5, 20.0, -19.0, 20.0]);
        lines.iter().map(|l| [40.0 + part * l[0], 40.0 + down + part * l[1], 40.0 + part * l[2], 40.0 + down + part * l[3]]).collect::<Lines>()
    };
    match sign {
        Sign::Snow => {
            let arm = path(&[[40.0, 6.0], [40.0, 40.0]]);
            let fork = path(&[[31.0, 11.0], [40.0, 20.0], [49.0, 11.0]]);
            let whole = [arm, fork].concat();
            (0..6).flat_map(|i| {
                let (sin, cos) = (i as f32 * 60.0).to_radians().sin_cos();
                let turned = move |x: f32, y: f32| [40.0 + (x - 40.0) * cos - (y - 40.0) * sin, 40.0 + (x - 40.0) * sin + (y - 40.0) * cos];
                whole.clone().into_iter().map(move |l| {
                    let ([a, b], [c, d]) = (turned(l[0], l[1]), turned(l[2], l[3]));
                    [a, b, c, d]
                })
            }).collect()
        }
        Sign::Sun => {
            let ray = |i: i32| {
                let (sin, cos) = (i as f32 * 45.0).to_radians().sin_cos();
                [40.0 + 24.0 * cos, 40.0 + 24.0 * sin, 40.0 + 34.0 * cos, 40.0 + 34.0 * sin]
            };
            arc([40.0; 2], 14.5, 0.0, 360.0).into_iter().chain((0..8).map(ray)).collect()
        }
        Sign::Cloud => cloud(1.0, 2.0),
        Sign::Rain => [cloud(0.86, -10.0), vec![[27.0, 57.0, 22.5, 69.0], [42.0, 57.0, 37.5, 69.0], [57.0, 57.0, 52.5, 69.0]]].concat(),
        Sign::Storm => [cloud(0.86, -10.0), path(&[[45.0, 53.0], [34.5, 64.5], [45.5, 64.5], [36.0, 76.0]])].concat(),
        Sign::Fog => [cloud(0.86, -10.0), vec![[12.0, 60.0, 59.0, 60.0], [22.0, 71.0, 68.0, 71.0]]].concat(),
    }
}

// ---- PNG --------------------------------------------------------------------

const PNG: [u8; 8] = [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n'];

fn is_whole(png: &[u8]) -> bool {
    png.starts_with(&PNG) && png.ends_with(b"IEND\xAE\x42\x60\x82")
}

/// A PNG file with 8 bits each of red, green, blue and alpha.
fn write_png(of: &Bitmap) -> Vec<u8> {
    let mut lines = Vec::with_capacity((of.wide * 4 + 1) * of.high);
    for row in of.pixels.chunks_exact(of.wide) {
        lines.push(0);
        for p in row {
            let whole = 1.0 / p[3].max(1e-5);
            lines.extend([p[0] * whole, p[1] * whole, p[2] * whole, p[3]].map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8));
        }
    }
    let mut out = PNG.to_vec();
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        out.extend((data.len() as u32).to_be_bytes());
        let from = out.len();
        out.extend(kind);
        out.extend(data);
        let sum = crc(&out[from..]);
        out.extend(sum.to_be_bytes());
    };
    let mut head = [(of.wide as u32).to_be_bytes(), (of.high as u32).to_be_bytes()].concat();
    head.extend([8, 6, 0, 0, 0]);
    chunk(b"IHDR", &head);
    chunk(b"IDAT", &compress_to_vec_zlib(&lines, 3));
    chunk(b"IEND", &[]);
    out
}

/// The checksum of a PNG chunk.
fn crc(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0u32, |sum, &b| (0..8).fold(sum ^ u32::from(b), |s, _| if s & 1 != 0 { s >> 1 ^ 0xEDB8_8320 } else { s >> 1 }))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::draw::Pixel;
    use super::*;

    thread_local! {
        /// Every picture is there at once, in its size but with nothing in it. Its name stands for its file.
        pub(crate) static AT_ONCE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    pub(super) fn at_once(picture: &Picture) -> i32 {
        let mut files = crate::vh::fake::FILES.lock().unwrap();
        let name = format!("{picture:?}");
        let at = files.iter().position(|f| *f == name).unwrap_or_else(|| {
            files.push(name);
            files.len() - 1
        });
        at as i32
    }

    /// Waits until all that was asked for is made.
    pub(crate) fn settle() {
        while shelf().all.values().any(|s| matches!(s, State::Making)) {
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("menu-art-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
    fn at(k: f32) -> u32 {
        (k * 1024.0).round() as u32
    }
    /// The window heights of 720 to 2160 at the least, the usual and the largest size.
    const SCALES: [f32; 7] = [0.56, 0.8, 0.84, 1.2, 1.56, 2.4, 3.12];

    /// One of each kind, with and without its light.
    fn all() -> Vec<Picture> {
        let mut all = vec![Picture::Light, Picture::ArrowLeft, Picture::ArrowRight, Picture::Chevron(0x9AA3D0), Picture::Cap(32), Picture::Cap(85)];
        for glow in [true, false] {
            all.extend(["Snow", "Śnieg", "Weathers of|each season"].map(|t| Picture::Title(t.into(), 840, glow)));
            all.extend([Part::TopLeft(70), Part::TopRight(142), Part::BottomLeft, Part::BottomRight, Part::Left, Part::Right, Part::Bottom].map(|p| Picture::Frame(p, glow)));
            all.extend([true, false].map(|lit| Picture::Pill { wide: 460, high: 50, lit, glow }));
        }
        all.extend([Sign::Sun, Sign::Cloud, Sign::Fog, Sign::Rain, Sign::Storm, Sign::Snow].map(|s| Picture::Sign(s, 66)));
        all.extend([Hue::Aqua, Hue::Pink, Hue::Unlit].map(Picture::Bar));
        all.extend([Hue::Aqua, Hue::Pink].iter().flat_map(|&h| [Picture::Around(h), Picture::Dot(h), Picture::Haze(h)]));
        all.extend([Mark::Cross, Mark::Square, Mark::Circle, Mark::Triangle, Mark::Letter].map(Picture::Button));
        all
    }

    /// Every picture is made in the size that is told of it, has something in it, and is nowhere cut off: at its borders
    /// nothing is seen any more.
    #[test]
    fn every_picture_is_whole() {
        for picture in all() {
            for k in [SCALES[0], 1.2] {
                let key = (picture.clone(), at(k), false);
                let (told, is) = (image(&key).unwrap(), drawn(&key).unwrap());
                assert_eq!((told.wide as usize, told.high as usize), (is.wide, is.high), "{picture:?}");
                let light = matches!(picture, Picture::Light | Picture::Around(_) | Picture::Haze(_));
                let most = is.pixels.iter().map(|p| p[3]).fold(0.0, f32::max);
                // (The thinnest lines are less than a pixel wide in the smallest size.)
                assert!(most > if light { 0.25 } else { 0.5 }, "{picture:?} {k}: {most}");
                assert!(is.pixels.iter().all(|p| p.iter().all(|v| (0.0..=1.001).contains(v)) && p[..3].iter().all(|v| *v <= p[3] + 1e-3)), "{picture:?}");
                // Where the tube goes on into the next part it is seen at the border.
                let open = |x: usize, y: usize| match picture {
                    Picture::Frame(part, _) => match part {
                        Part::TopLeft(_) | Part::TopRight(_) => y + 1 == is.high,
                        Part::BottomLeft => y == 0 || x + 1 == is.wide,
                        Part::BottomRight => y == 0 || x == 0,
                        Part::Left | Part::Right => y == 0 || y + 1 == is.high,
                        Part::Bottom => x == 0 || x + 1 == is.wide,
                    },
                    Picture::Light => y == 0 || x == 0,
                    _ => false,
                };
                for (x, y) in (0..is.wide).flat_map(|x| [(x, 0), (x, is.high - 1)]).chain((0..is.high).flat_map(|y| [(0, y), (is.wide - 1, y)])) {
                    let a = is.pixels[y * is.wide + x][3];
                    assert!(a < 0.012 || open(x, y), "{picture:?} {k}: {a} at {x}, {y}");
                }
            }
        }
    }

    /// Where two parts of the tube around the card meet, one goes on as the other ends, in every size.
    #[test]
    fn the_parts_of_the_tube_meet_without_a_seam() {
        let row = |b: &Bitmap, y: usize| b.pixels[y * b.wide..(y + 1) * b.wide].to_vec();
        let column = |b: &Bitmap, x: usize| (0..b.high).map(|y| b.pixels[y * b.wide + x]).collect::<Vec<_>>();
        for (k, glow) in SCALES.iter().flat_map(|&k| [(k, true), (k, false)]) {
            let of = |part| drawn(&(Picture::Frame(part, glow), at(k), false)).unwrap();
            let [a, b, c, d] = [Part::TopLeft(70), Part::TopRight(142), Part::BottomLeft, Part::BottomRight].map(of);
            let [left, right, bottom] = [Part::Left, Part::Right, Part::Bottom].map(of);
            let same = |one: &[Pixel], other: &[Pixel]| one.iter().zip(other).all(|(a, b)| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1.5 / 255.0));
            // The sides are the same all along.
            assert!((1..4).all(|i| same(&row(&left, i), &row(&left, 0)) && same(&row(&right, i), &row(&right, 0)) && same(&column(&bottom, i), &column(&bottom, 0))));
            let (left, right, bottom) = (row(&left, 0), row(&right, 0), column(&bottom, 0));
            assert!(same(&row(&a, a.high - 1)[..left.len()], &left) && same(&row(&c, 0)[..left.len()], &left), "{k} {glow}: left");
            assert!(same(&row(&b, b.high - 1)[b.wide - right.len()..], &right) && same(&row(&d, 0)[d.wide - right.len()..], &right), "{k} {glow}: right");
            assert!(same(&column(&c, c.wide - 1)[c.high - bottom.len()..], &bottom) && same(&column(&d, 0)[d.high - bottom.len()..], &bottom), "{k} {glow}: bottom");
        }
    }

    /// Mirrored, a picture is the same the other way round.
    #[test]
    fn a_picture_can_be_mirrored() {
        let [one, other] = [false, true].map(|mirror| drawn(&(Picture::Chevron(0xFFFFFF), at(1.2), mirror)).unwrap());
        assert!(one.pixels != other.pixels && one.mirrored().pixels == other.pixels);
    }

    #[test]
    fn a_picture_made_before_is_used_again() {
        let dir = dir("again");
        let key = |text: &str, k: f32| (Picture::Title(text.into(), 840, true), at(k), false);
        let one = make(&dir, &key("Snow", 0.8)).unwrap();
        let first = std::fs::read(&one).unwrap();
        assert!(is_whole(&first));
        assert_eq!(make(&dir, &key("Snow", 0.8)).unwrap(), one);
        assert_ne!(make(&dir, &key("Time", 0.8)).unwrap(), one);
        assert_ne!(make(&dir, &key("Snow", 0.84)).unwrap(), one);
        // One that is cut off is made anew.
        std::fs::write(&one, &first[..first.len() / 2]).unwrap();
        make(&dir, &key("Snow", 0.8)).unwrap();
        assert_eq!(std::fs::read(&one).unwrap(), first);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn another_size_stands_in_for_one_that_is_being_made() {
        let api = crate::vh::fake::api();
        let picture = Picture::Cap(61);
        let ready = |k: f32| {
            get(&api, &picture, k, false);
            settle();
            get(&api, &picture, k, false).unwrap()
        };
        assert!(!coming(&api, &picture, 1.0, false));
        let (small, large) = (ready(1.0), ready(4.0));
        assert!(!coming(&api, &picture, 1.0, false), "it is there");
        assert!(small.texture != large.texture && (small.wide, large.wide) == (64, 252), "{small:?} {large:?}");
        let near = |k: f32, mirror: bool| shelf().near(&(picture.clone(), at(k), mirror));
        assert_eq!([near(1.1, false), near(3.0, false), near(1.0, true)], [Some(small.texture), Some(large.texture), None]);
    }

    /// The titles' font has the letters of every language written in Latin ones.
    #[test]
    fn titles_have_their_letters() {
        for text in ["Weathers of each season", "Śnieg", "Bąbel wokół ciebie", "Roční období", "Időjárás", "Yağış", "Météo", "Größe", "Estação"] {
            let [left, right, top] = title_ink(text, f32::MIN, f32::MAX).unwrap();
            assert!(writes(text) && (0.25..0.6).contains(&((right - left) / text.chars().count() as f32)) && (0.6..1.2).contains(&top), "{text}: {left} {right} {top}");
        }
        assert!(!writes("Снег") && !writes("雪"));
        // High above the line there is only what is tall.
        let [left, right, _] = title_ink("Snow", 0.6, 1.0).unwrap();
        assert!(left > 0.0 && right < title_ink("Snow", f32::MIN, f32::MAX).unwrap()[1] / 2.0);
        assert_eq!(title_ink("now", 0.6, 1.0), None);
    }
}
