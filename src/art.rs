//! The pictures of the menu. ViceHook scales a picture without filtering it down, so each one is made at the size it is
//! shown in, once: on a thread of its own, into a PNG file, whose path ViceHook gets. The files are kept in the temporary
//! folder and used again by the next start.
//! The same file is part of Dynamic Weather & Seasons and of Enhanced DualSense; [`files`] has the pictures of each.

mod files;

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard, Once};
use std::thread::{Builder, JoinHandle};
use std::time::{Duration, SystemTime};

use miniz_oxide::deflate::compress_to_vec_zlib;
use miniz_oxide::inflate::decompress_to_vec_zlib;
use ttf_parser::{Face, GlyphId, OutlineBuilder};

use crate::vh::Api;
use files::FILES;

/// A picture to show.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Picture {
    /// A file of `src/art` by its name, and whether it is mirrored.
    File(&'static str, bool),
    /// A text in the font of the titles, with its shadow. Its height is that of [`TITLE_HIGH`].
    Title(String),
}

/// A picture that can be drawn: its number in ViceHook, and its size in pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Image {
    pub texture: i32,
    pub wide: u32,
    pub high: u32,
}

/// A title's picture in parts of the font's size: the space left of the text, the baseline's distance from the top, and
/// the whole height.
pub(crate) const TITLE_LEFT: f32 = 0.14;
pub(crate) const TITLE_BASE: f32 = 1.10;
pub(crate) const TITLE_HIGH: f32 = 1.56;
/// The space right of the text, for its shadow and for letters that reach past their width.
const TITLE_RIGHT: f32 = 0.18;
/// The shadow's distance, right and down.
const SHADOW: f32 = 0.0385;
const PINK: [f32; 3] = [255.0, 150.0, 225.0];
const INK: [f32; 3] = [11.0, 16.0, 54.0];

/// Damion with more accented letters (OFL, see THIRD-PARTY.txt).
const FONT: &[u8] = include_bytes!("art/title.ttf");

static FACE: LazyLock<Option<Face<'static>>> = LazyLock::new(|| Face::parse(FONT, 0).ok());

/// Whether the font of the titles has every letter of `text`.
pub(crate) fn writes(text: &str) -> bool {
    FACE.as_ref().is_some_and(|f| text.chars().all(|c| f.glyph_index(c).is_some()))
}

/// The width of `text` in the font of the titles, in parts of the font's size.
pub(crate) fn title_width(text: &str) -> f32 {
    FACE.as_ref().map_or(0.0, |face| placed(face, text).1)
}

/// How far `text` reaches above the baseline in that font, in parts of the font's size: with an accent on a capital letter
/// further than without.
pub(crate) fn title_top(text: &str) -> f32 {
    let Some(face) = FACE.as_ref() else { return 0.0 };
    let top = |c: char| face.glyph_bounding_box(face.glyph_index(c)?).map(|b| f32::from(b.y_max));
    text.chars().filter_map(top).fold(0.0, f32::max) / f32::from(face.units_per_em())
}

/// The glyphs of `text` with their places, and its width, in parts of the font's size.
fn placed(face: &Face, text: &str) -> (Vec<(GlyphId, f32)>, f32) {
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
    (out, x)
}

// ---- What there is ----------------------------------------------------------

enum State {
    Making,
    /// The file is written; ViceHook does not know it yet.
    Made(PathBuf, u32, u32),
    Ready(Image),
    Failed,
}

type Key = (Picture, u32);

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

/// `picture` at a height of `high` pixels. While it is being made, the closest other height that there is, to be scaled:
/// its size is then that of the one asked for. `None` without any, and where it cannot be shown.
pub(crate) fn get(api: &Api, picture: &Picture, high: u32) -> Option<Image> {
    if high == 0 || high > 4096 || !api.has_images() {
        return None;
    }
    #[cfg(test)]
    if tests::AT_ONCE.get() {
        return tests::at_once(picture, high);
    }
    let mut shelf = shelf();
    let key = (picture.clone(), high);
    match shelf.all.get(&key) {
        Some(&State::Ready(image)) => return Some(image),
        Some(State::Made(path, wide, high)) => {
            let (wide, high) = (*wide, *high);
            let texture = path.to_str().map_or(-1, |p| api.texture(p));
            let image = Image { texture, wide, high };
            shelf.all.insert(key, if texture < 0 { State::Failed } else { State::Ready(image) });
            return (texture >= 0).then_some(image);
        }
        Some(State::Failed) => return None,
        Some(State::Making) => {}
        None => {
            shelf.all.insert(key.clone(), State::Making);
            shelf.todo.push_back(key);
            shelf.start();
        }
    }
    shelf.near(picture, high)
}

/// Whether `picture` is being made at this height, so that [`get`] will have it soon.
pub(crate) fn coming(api: &Api, picture: &Picture, high: u32) -> bool {
    api.has_images() && matches!(shelf().all.get(&(picture.clone(), high)), Some(State::Making | State::Made(..)))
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

    fn near(&self, picture: &Picture, high: u32) -> Option<Image> {
        let ready = self.all.iter().filter_map(|((of, _), state)| match state {
            State::Ready(image) if of == picture => Some(image),
            _ => None,
        });
        let near = ready.min_by_key(|image| image.high.abs_diff(high))?;
        Some(Image { wide: (near.wide * high + near.high / 2) / near.high, high, ..*near })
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
        let made = make(&dir, &key.0, key.1);
        if made.is_none() {
            tracing::warn!("menu: {:?} at {} px could not be made", key.0, key.1);
        }
        shelf().all.insert(key, made.map_or(State::Failed, |(path, wide, high)| State::Made(path, wide, high)));
    }
}

/// Waits until that thread has ended, so that this library can be unloaded. Nothing may be asked for afterwards.
#[allow(dead_code)]
pub(crate) fn join() {
    let mut shelf = shelf();
    shelf.todo.clear();
    let worker = shelf.worker.take();
    drop(shelf);
    if let Some(worker) = worker {
        let _ = worker.join();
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

/// The file of `picture` at this height, with its size: an earlier one of the same content, or a new one.
fn make(dir: &Path, picture: &Picture, high: u32) -> Option<(PathBuf, u32, u32)> {
    let how = format!("1 {high} {picture:?} {TITLE_LEFT} {TITLE_BASE} {TITLE_HIGH} {TITLE_RIGHT} {SHADOW}");
    let of = match picture {
        Picture::File(name, _) => file(name)?,
        Picture::Title(_) => FONT,
    };
    // Named by all that decides what is in it (two sums as FNV-1a makes them).
    let sum = |from: u64| how.as_bytes().iter().chain(of).fold(from, |sum, &b| (sum ^ u64::from(b)).wrapping_mul(0x100_0000_01B3));
    let path = dir.join(format!("{:016x}{:016x}.png", sum(0xCBF2_9CE4_8422_2325), sum(0x6C62_272E_07BB_0142)));
    // Written under another name first, so that a file with this name is a whole one.
    if let Some((wide, high)) = std::fs::read(&path).ok().as_deref().and_then(size_of_png) {
        let _ = std::fs::File::options().append(true).open(&path).and_then(|f| f.set_modified(SystemTime::now()));
        return Some((path, wide, high));
    }
    let drawn = match picture {
        Picture::File(name, mirrored) => {
            let from = read_png(file(name)?)?;
            let wide = ((from.wide * high) as f32 / from.high as f32).round().max(1.0) as u32;
            let mut to = from.scaled(wide, high);
            if *mirrored {
                to.pixels.chunks_exact_mut(wide as usize).for_each(<[_]>::reverse);
            }
            to
        }
        Picture::Title(text) => title(text, high)?,
    };
    let part = path.with_extension("part");
    std::fs::write(&part, write_png(&drawn)).ok()?;
    std::fs::rename(&part, &path).ok()?;
    Some((path, drawn.wide, drawn.high))
}

fn file(name: &str) -> Option<&'static [u8]> {
    FILES.iter().find(|f| f.0 == name).map(|f| f.1)
}

// ---- Pixels -----------------------------------------------------------------

/// Red, green and blue times alpha, and alpha, all from 0 to 255.
type Pixel = [f32; 4];

struct Bitmap {
    wide: u32,
    high: u32,
    pixels: Vec<Pixel>,
}

impl Bitmap {
    fn new(wide: u32, high: u32) -> Self {
        Self { wide, high, pixels: vec![[0.0; 4]; (wide * high) as usize] }
    }

    /// The same picture in another size. Each new pixel is the mean of the area it covers.
    fn scaled(&self, wide: u32, high: u32) -> Self {
        let mut rows = Self::new(wide, self.high);
        for (x, parts) in shares(self.wide, wide).enumerate() {
            for y in 0..self.high as usize {
                let row = &self.pixels[y * self.wide as usize..];
                rows.pixels[y * wide as usize + x] = mean(&parts, |i| row[i]);
            }
        }
        let mut out = Self::new(wide, high);
        for (y, parts) in shares(self.high, high).enumerate() {
            for x in 0..wide as usize {
                out.pixels[y * wide as usize + x] = mean(&parts, |i| rows.pixels[i * wide as usize + x]);
            }
        }
        out
    }
}

/// For each of `to` pixels in a row, which of `from` pixels it covers and how much of each. Enlarged, it takes the nearest.
fn shares(from: u32, to: u32) -> impl Iterator<Item = Vec<(usize, f32)>> {
    let step = from as f32 / to as f32;
    (0..to).map(move |i| {
        let (a, b) = (i as f32 * step, (i + 1) as f32 * step);
        let last = from as usize - 1;
        (a as usize..=(b.ceil() as usize).saturating_sub(1).min(last))
            .map(|p| (p, (b.min(p as f32 + 1.0) - a.max(p as f32)).max(0.0)))
            .collect()
    })
}

fn mean(parts: &[(usize, f32)], at: impl Fn(usize) -> Pixel) -> Pixel {
    let whole = parts.iter().map(|p| p.1).sum::<f32>().max(f32::EPSILON);
    let mut out = [0.0; 4];
    for &(i, share) in parts {
        let p = at(i);
        (0..4).for_each(|k| out[k] += p[k] * share / whole);
    }
    out
}

/// The outline of a glyph as straight lines, in pixels.
struct Outline {
    lines: Vec<[f32; 4]>,
    start: (f32, f32),
    at: (f32, f32),
    /// The glyph's place, and the pixels of one of the font's units.
    x: f32,
    base: f32,
    k: f32,
}

impl Outline {
    fn place(&self, x: f32, y: f32) -> (f32, f32) {
        (self.x + x * self.k, self.base - y * self.k)
    }
    fn to(&mut self, to: (f32, f32)) {
        self.lines.push([self.at.0, self.at.1, to.0, to.1]);
        self.at = to;
    }
    /// A curve in short lines: `on` gives its points, from 0 to 1.
    fn curve(&mut self, on: impl Fn(f32) -> (f32, f32)) {
        const PARTS: u8 = 12;
        (1..=PARTS).for_each(|i| self.to(on(f32::from(i) / f32::from(PARTS))));
    }
}

impl OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.at = self.place(x, y);
        self.start = self.at;
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.to(self.place(x, y));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, b, c) = (self.at, self.place(x1, y1), self.place(x, y));
        self.curve(|t| {
            let [p, q, r] = [(1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t];
            (a.0 * p + b.0 * q + c.0 * r, a.1 * p + b.1 * q + c.1 * r)
        });
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, c, d) = (self.at, self.place(x1, y1), self.place(x2, y2), self.place(x, y));
        self.curve(|t| {
            let u = 1.0 - t;
            let [p, q, r, s] = [u * u * u, 3.0 * t * u * u, 3.0 * t * t * u, t * t * t];
            (a.0 * p + b.0 * q + c.0 * r + d.0 * s, a.1 * p + b.1 * q + c.1 * r + d.1 * s)
        });
    }
    fn close(&mut self) {
        self.to(self.start);
    }
}

/// Lays an outline over `cover`, which has for each pixel how much of it is covered. A point is inside where the outline
/// winds around it.
fn fill(lines: &[[f32; 4]], cover: &mut [f32], wide: usize) {
    /// The heights at which each row of pixels is looked at.
    const PER_ROW: usize = 16;
    let high = cover.len() / wide;
    let ys = lines.iter().flat_map(|l| [l[1], l[3]]);
    let (top, bottom) = ys.fold((f32::MAX, f32::MIN), |(a, b), y| (a.min(y), b.max(y)));
    let mut crossed: Vec<(f32, i32)> = Vec::new();
    for y in top.max(0.0) as usize..(bottom.ceil().max(0.0) as usize).min(high) {
        let mut row = vec![0.0f32; wide];
        for i in 0..PER_ROW {
            let at = y as f32 + (i as f32 + 0.5) / PER_ROW as f32;
            crossed.clear();
            crossed.extend(lines.iter().filter(|l| (l[1] <= at) != (l[3] <= at)).map(|&[x0, y0, x1, y1]| (x0 + (at - y0) * (x1 - x0) / (y1 - y0), if y1 > y0 { 1 } else { -1 })));
            crossed.sort_by(|a, b| a.0.total_cmp(&b.0));
            let (mut wound, mut from) = (0, 0.0);
            for &(x, way) in &crossed {
                if wound == 0 {
                    from = x;
                }
                wound += way;
                if wound == 0 {
                    let (a, b) = (from.clamp(0.0, wide as f32), x.clamp(0.0, wide as f32));
                    (a as usize..b.ceil() as usize).for_each(|p| row[p] += (b.min(p as f32 + 1.0) - a.max(p as f32)) / PER_ROW as f32);
                }
            }
        }
        for (all, one) in cover[y * wide..].iter_mut().zip(row) {
            *all = 1.0 - (1.0 - *all) * (1.0 - one.clamp(0.0, 1.0));
        }
    }
}

/// `text` in the font of the titles, over its shadow, `high` pixels high in all.
fn title(text: &str, high: u32) -> Option<Bitmap> {
    let face = FACE.as_ref()?;
    let size = high as f32 / TITLE_HIGH;
    let (glyphs, width) = placed(face, text);
    let wide = ((TITLE_LEFT + width + TITLE_RIGHT) * size).ceil().max(1.0) as u32;
    let mut cover = vec![0.0f32; (wide * high) as usize];
    for (id, x) in glyphs {
        let k = size / f32::from(face.units_per_em());
        let mut outline = Outline { lines: Vec::new(), start: (0.0, 0.0), at: (0.0, 0.0), x: (TITLE_LEFT + x) * size, base: TITLE_BASE * size, k };
        if face.outline_glyph(id, &mut outline).is_some() {
            fill(&outline.lines, &mut cover, wide as usize);
        }
    }
    let off = (SHADOW * size).round().max(1.0) as u32;
    let mut out = Bitmap::new(wide, high);
    for y in 0..high {
        for x in 0..wide {
            let over = cover[(y * wide + x) as usize];
            let under = if x >= off && y >= off { cover[((y - off) * wide + x - off) as usize] * (1.0 - over) } else { 0.0 };
            let mix = |k: usize| PINK[k] * over + INK[k] * under;
            out.pixels[(y * wide + x) as usize] = [mix(0), mix(1), mix(2), 255.0 * (over + under)];
        }
    }
    Some(out)
}

// ---- PNG --------------------------------------------------------------------

const PNG: [u8; 8] = [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n'];

fn be(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// The size in a PNG file's header.
fn size_of_png(png: &[u8]) -> Option<(u32, u32)> {
    (png.starts_with(&PNG) && png.ends_with(b"IEND\xAE\x42\x60\x82")).then(|| Some((be(png, 16)?, be(png, 20)?)))?
}

/// Reads a file of `src/art`: 8 bits of a palette with alpha, not interlaced.
fn read_png(png: &[u8]) -> Option<Bitmap> {
    let (wide, high) = size_of_png(png)?;
    if png.get(24..29)? != [8, 3, 0, 0, 0] {
        return None;
    }
    let (mut colours, mut alphas, mut packed) = (&[][..], &[][..], Vec::new());
    let mut at = PNG.len();
    while let Some(len) = be(png, at) {
        let data = png.get(at + 8..at + 8 + len as usize)?;
        match &png[at + 4..at + 8] {
            b"PLTE" => colours = data,
            b"tRNS" => alphas = data,
            b"IDAT" => packed.extend_from_slice(data),
            _ => {}
        }
        at += len as usize + 12;
    }
    let mut lines = decompress_to_vec_zlib(&packed).ok()?;
    let (row, high_) = (wide as usize, high as usize);
    if lines.len() != (row + 1) * high_ {
        return None;
    }
    for y in 0..high_ {
        let (before, now) = lines.split_at_mut(y * (row + 1));
        let up = y.checked_sub(1).map(|y| &before[y * (row + 1) + 1..]);
        let (how, now) = now[..row + 1].split_first_mut()?;
        for x in 0..row {
            let b = up.map_or(0, |u| i32::from(u[x]));
            let (a, c) = if x > 0 { (i32::from(now[x - 1]), up.map_or(0, |u| i32::from(u[x - 1]))) } else { (0, 0) };
            let guess = match *how {
                0 => 0,
                1 => a,
                2 => b,
                3 => (a + b) / 2,
                4 => {
                    let p = a + b - c;
                    [a, b, c].into_iter().min_by_key(|v| (p - v).abs()).unwrap_or(0)
                }
                _ => return None,
            };
            now[x] = now[x].wrapping_add(guess as u8);
        }
    }
    let colour = |i: usize| {
        let a = f32::from(alphas.get(i).copied().unwrap_or(255));
        let one = |k: usize| f32::from(colours.get(i * 3 + k).copied().unwrap_or(0)) * a / 255.0;
        [one(0), one(1), one(2), a]
    };
    let palette: [Pixel; 256] = std::array::from_fn(colour);
    let pixels = lines.chunks_exact(row + 1).flat_map(|l| l[1..].iter().map(|&i| palette[usize::from(i)])).collect();
    Some(Bitmap { wide, high, pixels })
}

/// A PNG file with 8 bits each of red, green, blue and alpha.
fn write_png(of: &Bitmap) -> Vec<u8> {
    let mut lines = Vec::with_capacity(((of.wide * 4 + 1) * of.high) as usize);
    for row in of.pixels.chunks_exact(of.wide as usize) {
        lines.push(0);
        for p in row {
            let whole = 255.0 / p[3].max(0.001);
            lines.extend([p[0] * whole, p[1] * whole, p[2] * whole, p[3]].map(|v| v.round().clamp(0.0, 255.0) as u8));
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
    let mut head = [of.wide.to_be_bytes(), of.high.to_be_bytes()].concat();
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
    use super::*;

    thread_local! {
        /// Every picture is there at once, in its size but with nothing in it.
        pub(crate) static AT_ONCE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    pub(super) fn at_once(picture: &Picture, high: u32) -> Option<Image> {
        let wide = match picture {
            Picture::File(name, _) => size_of_png(file(name)?).map(|(w, h)| ((w * high) as f32 / h as f32).round() as u32)?,
            Picture::Title(text) => ((TITLE_LEFT + title_width(text) + TITLE_RIGHT) * high as f32 / TITLE_HIGH).ceil() as u32,
        };
        let mut files = crate::vh::fake::FILES.lock().unwrap();
        if files.is_empty() {
            files.push("none".into());
        }
        Some(Image { texture: 0, wide, high })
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

    /// Every file is one that can be read, keeps its shape in another size, and has something drawn in it.
    #[test]
    fn every_file_can_be_made() {
        let dir = dir("files");
        for (name, png) in FILES {
            let whole = read_png(png).unwrap_or_else(|| panic!("{name}"));
            let (path, wide, high) = make(&dir, &Picture::File(name, false), 40).unwrap();
            assert_eq!(high, 40, "{name}");
            assert!((wide as f32 / 40.0 - whole.wide as f32 / whole.high as f32).abs() < 0.02, "{name}: {wide}");
            assert_eq!(size_of_png(&std::fs::read(path).unwrap()), Some((wide, high)));
            assert!(whole.pixels.iter().any(|p| p[3] > 250.0), "{name}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_picture_made_before_is_used_again() {
        let dir = dir("again");
        let one = make(&dir, &Picture::Title("Snow".into()), 120).unwrap();
        let first = std::fs::read(&one.0).unwrap();
        assert_eq!(make(&dir, &Picture::Title("Snow".into()), 120).unwrap(), one);
        assert_ne!(make(&dir, &Picture::Title("Time".into()), 120).unwrap().0, one.0);
        assert_ne!(make(&dir, &Picture::Title("Snow".into()), 121).unwrap().0, one.0);
        // One that is cut off is made anew.
        std::fs::write(&one.0, &first[..first.len() / 2]).unwrap();
        make(&dir, &Picture::Title("Snow".into()), 120).unwrap();
        assert_eq!(std::fs::read(&one.0).unwrap(), first);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn another_height_stands_in_for_one_that_is_being_made() {
        let api = crate::vh::fake::api();
        let picture = Picture::File("left", false);
        let ready = |high| {
            get(&api, &picture, high);
            settle();
            get(&api, &picture, high).unwrap()
        };
        assert!(!coming(&api, &picture, 61));
        let (small, large) = (ready(61), ready(240));
        assert!(!coming(&api, &picture, 61), "it is there");
        assert!(small.texture != large.texture && (small.high, large.high) == (61, 240));
        let shelf = shelf();
        let near = |high| shelf.near(&picture, high).unwrap();
        assert_eq!((near(62).texture, near(62).high), (small.texture, 62));
        assert_eq!((near(480).texture, near(480).high, near(480).wide), (large.texture, 480, 2 * large.wide));
        assert_eq!(shelf.near(&Picture::Title("none of it".into()), 61), None);
    }

    #[test]
    fn scaling_keeps_the_mean() {
        let mut from = Bitmap::new(7, 5);
        from.pixels.iter_mut().enumerate().for_each(|(i, p)| *p = [i as f32, 255.0 - i as f32, 7.0, 255.0]);
        let mean = |b: &Bitmap, k: usize| b.pixels.iter().map(|p| p[k]).sum::<f32>() / b.pixels.len() as f32;
        for (wide, high) in [(3, 2), (7, 5), (1, 1), (20, 11)] {
            let to = from.scaled(wide, high);
            assert_eq!(to.pixels.len(), (wide * high) as usize);
            assert!((0..4).all(|k| (mean(&to, k) - mean(&from, k)).abs() < 2.5), "{wide} x {high}");
        }
    }

    /// The titles' font has the letters of every language written in Latin ones.
    #[test]
    fn titles_have_their_letters() {
        for text in ["Weathers of each season", "Śnieg", "Bąbel wokół ciebie", "Roční období", "Időjárás", "Yağış", "Météo", "Größe", "Estação"] {
            assert!(writes(text), "{text}");
            assert!((2.0..12.0).contains(&title_width(text)) || text.chars().count() < 8, "{text}: {}", title_width(text));
        }
        assert!(!writes("Снег") && !writes("雪"));
    }
}
