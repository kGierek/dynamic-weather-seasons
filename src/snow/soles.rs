//! The prints of shoes near the camera. For more than a dent the small picture's points are too coarse, so
//! there it says each print in words, and the pass draws the sole ([`super::super::patch`]): the points about
//! one say which of those on their patch of ground it is, and where that lies and how it is turned is in the
//! picture's last rows, farther off than it is used. All that is put in for a picture that is handed over, and
//! taken out again: kept is only the dent, as it is seen from farther off.
//!
//! On a vehicle the points of its tile name those there, hands as well, and say their places on it ([`Mark`]).

use super::{Line, PRESS, STEP, coats};

/// The line of a sole has this for the first number of its `tread`, with RIGHT for a right one and LARGE for that
/// of a large shoe. Its middle is that of the sole.
pub(super) const SOLE: u16 = 4;
pub(super) const RIGHT: u16 = 1;
pub(super) const LARGE: u16 = 2;
/// A hand's on a vehicle has this instead, with RIGHT for the right one.
pub(super) const HAND: u16 = 8;
/// A paw's or a hoof's has this instead, and its size in the two lowest bits ([`paw_of`]).
pub(super) const PAW: u16 = 16;
/// A small shoe and a large one are so long (m).
pub(super) const LONG: [f32; 2] = [0.255, 0.295];
/// So far from the camera they are said (m), and looked at again once it went on by the second or after the
/// third (ms).
pub(super) const FAR: f32 = 13.6;
const ON: f32 = 0.75;
const AGAIN: u64 = 400;
/// Of more than so many only the nearest are.
const MOST: usize = 900;

/// The points of a patch on its side, how many patches before they are counted from the first again, and how
/// many prints one has: as many as a green can say. The pass has these numbers too.
const PATCH: usize = 16;
const PATCHES: usize = 16;
const NAMES: usize = 64;
/// The words of each: two points for a print, eight patches in a row, in the last of the rows.
const WORDS: usize = 2;
const ROWS: usize = PATCHES * PATCHES * NAMES * WORDS / super::NEAR_SIDE;
/// Of a word the lowest bits, so many, are not for the place. How new snow fills it has so many steps.
const LOW: u16 = 64;
const FULL: f32 = 15.0;
/// Half as wide as this is a hull about a sole (m). Points this far about it name it, those farther off from
/// the camera (m, from the one to the other) as far as the second, as it is seen as the wider dent there. Where
/// two reach, of a chessboard's squares the ones are a right shoe's first and the others a left one's, so that
/// those of a pair both have some about each place; else a point is its who is nearer, or came later.
const HULL: f32 = 0.05;
const ABOUT: [f32; 2] = [0.142, 0.175];
const PLAIN: [f32; 2] = [7.0, 11.0];
/// How far the farthest points about its middle are that name it (m).
const REACHES: f32 = LONG[1] * 0.5 + ABOUT[1];
/// A hand as the pass draws it, from the middle of its length and with the thumb to the right (m). Its palm: where
/// its middle is, half a box in it along and across, and how far it goes round that. Its fingers: how far they are
/// apart, how much more for each m on, how long the longest is, the others' loss with the square of how far they are
/// from there (in fingers, and where that is), and half their width. Its thumb goes off by 45 degrees: from where,
/// how far each way, and half its width.
const PALM: [f32; 4] = [-0.046, 0.026, 0.0245, 0.022];
const FINGERS: [f32; 6] = [0.0228, 2.6, 0.085, 0.0075, 0.4, 0.011];
const THUMB: [f32; 4] = [-0.056, 0.03, 0.049, 0.0122];
/// A paw is round, half as wide as the first of these, and for each size so much more than the last (m). The hips of
/// an animal with the next one's are so high at least (m).
#[cfg(test)]
const PAWS: [f32; 2] = [0.02, 0.017];
const TALL: [f32; 3] = [0.35, 0.9, 1.15];
/// Once new snow has filled so much of one it is gone, as it is too small to say how full it is.
const PAW_GONE: f32 = 0.6;
/// How new snow fills a print on a vehicle has so many steps.
const FILLED: f32 = 31.0;

/// A print as it is said: its middle in points from the origin of the world (east, north), which way it points,
/// whether it is of a large shoe and of a right one, how much new snow is in it (up to [`FULL`]), and how far its
/// dent goes from its line (m), which is half so long.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Sole {
    mid: [f64; 2],
    ahead: [f32; 2],
    large: bool,
    right: bool,
    full: u16,
    paw: bool,
    dent: [f32; 2],
}

/// The kind of an animal's print, by how high its hips are over its feet (m).
pub(super) fn paw_of(hips: f32) -> u16 {
    PAW | TALL.iter().filter(|t| hips >= **t).count() as u16
}

impl Sole {
    /// Of a line, if it is one; `full`: how much new snow is in it.
    pub(super) fn of(l: &Line, full: f32) -> Option<Sole> {
        let d = [l.b[0] - l.a[0], l.b[1] - l.a[1]];
        let long = d[0].hypot(d[1]);
        let paw = l.is_paw();
        // Full is what no shoe's print is that is still said: that stands for a paw. It has no dent.
        (l.is_sole() && long > 0.0 && !(paw && full >= PAW_GONE)).then(|| Sole {
            mid: [0, 1].map(|i| (f64::from(l.a[i]) + f64::from(l.b[i])) * 0.5 / f64::from(STEP)),
            ahead: d.map(|v| v / long),
            large: l.tread[0] & LARGE != 0,
            right: l.tread[0] & RIGHT != 0,
            full: if paw { FULL as u16 } else { (full.clamp(0.0, 1.0) * FULL).round() as u16 },
            paw,
            dent: if paw { [0.0; 2] } else { [l.half + PRESS * 0.5, long * 0.5] },
        })
    }

    /// Whether its dent is there: so far ahead of its middle, and to its side (m).
    fn dents(&self, ahead: f32, aside: f32) -> bool {
        (ahead.abs() - self.dent[1]).max(0.0).hypot(aside) < self.dent[0]
    }

    fn off(&self, p: [f32; 2]) -> f32 {
        let d = [0, 1].map(|i| (self.mid[i] * f64::from(STEP) - f64::from(p[i])) as f32);
        d[0].hypot(d[1])
    }

    /// Its words on a picture from this point of the ground (west, north; in points): where it is on its patch, first
    /// to the east, then to the south, and in the lowest bits of the first one its turn, of the second all else.
    fn words(&self, from: [f64; 2]) -> [u16; WORDS] {
        let turn = f64::from(self.ahead[1]).atan2(f64::from(self.ahead[0])) / std::f64::consts::TAU;
        let low = [(turn * f64::from(LOW)).round().rem_euclid(f64::from(LOW)) as u16, self.full << 2 | u16::from(self.large) << 1 | u16::from(self.right)];
        let at = [self.mid[0] - from[0], from[1] - self.mid[1]].map(|v| v / PATCH as f64 * 65536.0);
        // Those bits are taken for some of the way, too.
        [0, 1].map(|i| (((at[i] - f64::from(low[i])) / f64::from(LOW)).round() as i64 * i64::from(LOW)) as u16 | low[i])
    }
}

fn colour(red: u16, green: u16, blue: u16) -> u16 {
    red << 11 | green << 5 | blue
}

/// What is put into a picture that lies so (its south-west corner): the blocks to be drawn without the dents,
/// the prints, and their words, each with its place.
#[derive(Debug, Default)]
pub(super) struct Said {
    pub(super) from: [f32; 2],
    pub(super) blocks: Vec<usize>,
    pub(super) prints: Vec<Print>,
    pub(super) words: Vec<(usize, u16)>,
}

/// Of one the points that name it, and whether they are under it; and those of its dent.
#[derive(Debug, Default)]
pub(super) struct Print {
    pub(super) names: Vec<(usize, u16, bool)>,
    pub(super) dent: Vec<usize>,
}

/// All of them (`all`: the newest first) near the camera, on a picture so many points wide.
fn said(from: [f32; 2], side: usize, cam: [f32; 2], all: &[Sole]) -> Said {
    // How far they are said: as far as all are known.
    let far = if all.len() < MOST { FAR } else { all.iter().map(|s| s.off(cam)).fold(0.0, f32::max).min(FAR) };
    // Points from here are the picture's, x east and y south.
    let corner = [f64::from(from[0]) / f64::from(STEP), f64::from(from[1]) / f64::from(STEP) + side as f64];
    let to = |p: [f64; 2]| [p[0] - corner[0] - 0.5, corner[1] - p[1] - 0.5];
    let eye = to(cam.map(|v| f64::from(v) / f64::from(STEP)));
    // Whole blocks, about the camera; the pictures' last rows are farther off.
    let wide = (far / STEP / 4.0) as usize * 2 + 4;
    let first = eye.map(|v| (v / 4.0).floor() as i64 - wide as i64 / 2);
    let mut out = Said { from, ..Said::default() };
    let mut on = vec![false; wide * wide];
    // Which one is nearest to each point, and how near (0: it is under it, and more if it is first there; in .1 mm).
    const NONE: (i16, u16) = (i16::MIN, u16::MAX);
    let mut nearest = vec![NONE; wide * wide * 16];
    let inside = |i: i64, k: usize| i >= first[k] * 4 && i < (first[k] + wide as i64) * 4 && i >= 0 && i < side as i64;
    let at = |x: i64, y: i64| (y - first[1] * 4) as usize * wide * 4 + (x - first[0] * 4) as usize;
    let block = |x: i64, y: i64| (y - first[1] * 4) as usize / 4 * wide + (x - first[0] * 4) as usize / 4;
    // What there is of the points about each: how far ahead of its middle and to its side (m).
    let about = |s: &Sole, by: f32, to_do: &mut dyn FnMut(i64, i64, f32, f32)| {
        let (mid, by) = (to(s.mid), f64::from(by / STEP));
        for y in (mid[1] - by).ceil() as i64..=(mid[1] + by).floor() as i64 {
            for x in (mid[0] - by).ceil() as i64..=(mid[0] + by).floor() as i64 {
                if inside(x, 0) && inside(y, 1) {
                    let p = [(x as f64 - mid[0]) as f32 * STEP, (mid[1] - y as f64) as f32 * STEP];
                    to_do(x, y, p[0] * s.ahead[0] + p[1] * s.ahead[1], p[1] * s.ahead[0] - p[0] * s.ahead[1]);
                }
            }
        }
    };
    for (n, s) in all.iter().enumerate().take(usize::from(u16::MAX)) {
        let plain = ((s.off(cam) - PLAIN[0]) / (PLAIN[1] - PLAIN[0])).clamp(0.0, 1.0);
        let (names, half) = (ABOUT[0] + (ABOUT[1] - ABOUT[0]) * plain, if s.paw { 0.0 } else { LONG[usize::from(s.large)] * 0.5 - HULL });
        about(s, REACHES.max(s.dent[0] + s.dent[1]), &mut |x, y, ahead, aside| {
            let off = (ahead.abs() - half).max(0.0).hypot(aside) - HULL;
            if off < names || s.dents(ahead, aside) {
                on[block(x, y)] = true;
            }
            let first = if (x + y) % 2 == i64::from(s.right) { ABOUT[0] } else { 0.0 };
            let near = (((first - off.max(0.0)) * 10_000.0) as i16, n as u16);
            // One that is full has nothing left to be seen.
            if off < names && (s.paw || s.full < FULL as u16) && near.0 > nearest[at(x, y)].0 {
                nearest[at(x, y)] = near;
            }
        });
    }
    let near = |bx: usize, by: usize| {
        let mid = [bx, by].into_iter().zip(first).map(|(b, f)| ((b as i64 + f) * 4) as f64 + 1.5);
        mid.zip(eye).map(|(m, e)| (m - e).powi(2)).sum::<f64>().sqrt() < f64::from(far / STEP)
    };
    for (i, on) in on.iter_mut().enumerate().filter(|(_, on)| **on) {
        *on = near(i % wide, i / wide);
        if *on {
            out.blocks.push((first[1] as usize + i / wide) * (side / 4) + first[0] as usize + i % wide);
        }
    }
    // The newest of a patch have the words, if there are more.
    let mut used = [0usize; PATCHES * PATCHES];
    for (n, s) in all.iter().enumerate().take(usize::from(u16::MAX)) {
        let mut names: Vec<(usize, usize)> = Vec::new();
        let mut print = Print::default();
        about(s, REACHES.max(s.dent[0] + s.dent[1]), &mut |x, y, ahead, aside| {
            let i = y as usize * side + x as usize;
            if on[block(x, y)] && s.dents(ahead, aside) {
                print.dent.push(i);
            }
            // A block's first two points say other things.
            if nearest[at(x, y)].1 != n as u16 || !on[block(x, y)] || y % 4 == 0 && x % 4 < 2 {
                return;
            }
            let patch = y as usize / PATCH % PATCHES * PATCHES + x as usize / PATCH % PATCHES;
            let name = names.iter().find(|(p, _)| *p == patch).map(|(_, i)| *i).or_else(|| {
                let i = used[patch];
                (i < NAMES).then(|| {
                    used[patch] += 1;
                    names.push((patch, i));
                    let to = (side - ROWS) * side + (patch * NAMES + i) * WORDS;
                    out.words.extend(s.words(corner).into_iter().enumerate().map(|(k, w)| (to + k, w)));
                    i
                })
            });
            if let Some(name) = name {
                print.names.push((i, colour(31, name as u16, coats::EVEN), ahead.abs() < if s.paw { HULL } else { LONG[0] * 0.5 } && aside.abs() < HULL));
            }
        });
        out.prints.extend(Some(print).filter(|p| !p.names.is_empty()));
    }
    out
}

/// Those near the camera as they were last looked at.
#[derive(Default)]
pub(super) struct Soles {
    all: Vec<Sole>,
    /// Where the camera was then, and when to look again.
    looked: [f32; 2],
    next: u64,
    /// What is said of them, on the picture it was last asked for, and about where.
    said: Option<Said>,
    cam: [f32; 2],
}

impl Soles {
    /// Looks for them once the camera went on or `new` ones came, and now and then for the snow that falls into
    /// them. `find` gives those so far about a place, the newest first. Whether the picture is another one by that.
    pub(super) fn look(&mut self, cam: [f32; 2], new: bool, now: u64, find: impl FnOnce([f32; 2], f32) -> Vec<Sole>) -> bool {
        let on = |from: [f32; 2]| (cam[0] - from[0]).hypot(cam[1] - from[1]) > ON;
        if !new && !on(self.looked) && now < self.next {
            return false;
        }
        (self.looked, self.next) = (cam, now + AGAIN);
        let mut all = find(cam, FAR + REACHES);
        if all.len() > MOST {
            let mut off: Vec<f32> = all.iter().map(|s| s.off(cam)).collect();
            let most = *off.select_nth_unstable_by(MOST - 1, f32::total_cmp).1;
            all.retain(|s| s.off(cam) <= most);
        }
        if all == self.all && (all.is_empty() || !on(self.cam)) {
            return false;
        }
        (self.all, self.cam, self.said) = (all, cam, None);
        true
    }

    /// What is said of them on a picture that lies so.
    pub(super) fn said(&mut self, from: [f32; 2], side: usize) -> &Said {
        self.said.take_if(|s| s.from != from);
        self.said.get_or_insert_with(|| said(from, side, self.cam, &self.all))
    }

    pub(super) fn clear(&mut self) {
        *self = Soles::default();
    }
}

/// How far in from the edge of a left sole a place is, so far ahead of its middle and to its left (m; less than 0:
/// beyond it).
fn in_sole(ahead: f32, left: f32, large: bool) -> f32 {
    let long = 0.3 / LONG[usize::from(large)];
    let (s, u) = (ahead * long, ahead * long + 0.03);
    let t = left * long + 0.75 * u * u - 0.007;
    let (a, b) = (0.0225 - s * s, 0.046 + 10.2 * u * u);
    (a * b - t * t) / ((a * 20.4 * u - 2.0 * s * b).powi(2) + 4.0 * t * t + 1e-9).sqrt()
}

/// The same for a left hand.
fn in_hand(ahead: f32, left: f32) -> f32 {
    let off = |v: f32, by: f32| v - v.clamp(-by, by);
    let palm = PALM[3] - off(ahead - PALM[0], PALM[1]).hypot(off(left, PALM[2]));
    // Side by side they are all one, the index the first from the right.
    let [apart, spread, long, less, longest, half] = FINGERS;
    let across = -left * (1.0 - spread * ahead);
    let n = ((across / apart).floor() + 0.5).clamp(-1.5, 1.5);
    let finger = half - (ahead - ahead.clamp(0.0, long - less * (n - longest).powi(2))).hypot(across - n * apart);
    let [x, y] = [ahead - THUMB[0], -left - THUMB[1]];
    let on = ((x + y) * 0.5).clamp(0.0, THUMB[2]);
    palm.max(finger).max(THUMB[3] - (x - on).hypot(y - on))
}

/// A shoe's print or a hand's on a vehicle: its middle, so far ahead of the vehicle's and to its left (m), its turn
/// from the way that faces, whose it is ([`RIGHT`], [`LARGE`] and [`HAND`]), and how much new snow is in it (0 to 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Mark {
    pub(super) mid: [f32; 2],
    turn: f32,
    kind: u16,
    pub(super) full: f32,
}

impl Mark {
    /// Of a line on a vehicle, if it is one's; `full`: how much new snow is in it.
    pub(super) fn of(l: &Line, full: f32) -> Option<Mark> {
        let mid = [0, 1].map(|i| (l.a[i] + l.b[i]) * 0.5);
        (l.tread[0] >= SOLE && !l.is_paw() && l.a != l.b).then(|| Mark { mid, turn: (l.b[1] - l.a[1]).atan2(l.b[0] - l.a[0]), kind: l.tread[0], full })
    }

    /// How far in from its edge a place on the vehicle is (m; less than 0: beyond it).
    pub(super) fn inside(&self, p: [f32; 2]) -> f32 {
        let ((sin, cos), [x, y]) = (self.turn.sin_cos(), [p[0] - self.mid[0], p[1] - self.mid[1]]);
        let (ahead, left) = (x * cos + y * sin, y * cos - x * sin);
        let left = if self.kind & RIGHT != 0 { -left } else { left };
        if self.kind & HAND != 0 { in_hand(ahead, left) } else { in_sole(ahead, left, self.kind & LARGE != 0) }
    }

    /// Its words, on one whose tile is so long and so wide (m). Red and blue are its place, along the vehicle in the
    /// first and across it in the second, with a lowest bit that says of the first whether it is a large shoe's and
    /// of the second whether it is a right one's. The first's green is its turn, the other's how full it is, and 32
    /// more for a hand's.
    pub(super) fn words(&self, tile: [f32; 2]) -> [u16; WORDS] {
        let is = |kind: u16| u16::from(self.kind & kind != 0);
        let place = |i: usize, low: u16| (((self.mid[i] / tile[i] + 0.5) * 512.0 - f32::from(low) * 0.5).round().clamp(0.0, 511.0) as u16) << 1 | low;
        let turn = (self.turn / std::f32::consts::TAU * 64.0).round().rem_euclid(64.0) as u16;
        let [along, across] = [place(0, is(LARGE)), place(1, is(RIGHT))];
        [colour(along >> 5, turn, along & 31), colour(across >> 5, is(HAND) << 5 | (self.full.clamp(0.0, 1.0) * FILLED).round() as u16, across & 31)]
    }

    /// As the pass reads them.
    #[cfg(test)]
    pub(super) fn read(words: [u16; WORDS], tile: [f32; 2]) -> Mark {
        let place = |i: usize| (f32::from(words[i] >> 11 << 5 | words[i] & 31) / 1024.0 - 0.5) * tile[i];
        let [turn, other] = words.map(|w| w >> 5 & 63);
        let kind = if other > 31 { HAND } else { SOLE } | (words[0] & 1) * LARGE | (words[1] & 1) * RIGHT;
        Mark { mid: [place(0), place(1)], turn: f32::from(turn) / 64.0 * std::f32::consts::TAU, kind, full: f32::from(other % 32) / FILLED }
    }
}

#[cfg(test)]
mod tests {
    use super::super::feet::{paw_at, print_at, sole_at};
    use super::super::wind::Gust;
    use super::super::{BLEW, HALF, HIS, LAIN, Line, NEAR_SIDE, Sheet, Stay, Store, Way, Whose, high, stays};
    use super::*;
    use Whose::{Others, Player};
    use std::collections::HashMap;

    /// A print as the pass reads it at a place: the middle of the sole (m from there, east and north), its turn (of a
    /// whole one), how full it is, and whether it is of a large shoe and of a right one.
    type Read = ([f64; 2], f64, u16, bool, bool);

    /// What the points about a place say, each print once: the four nearest, and the two on the other sides.
    fn read(fine: &[u16], from: [f32; 2], p: [f32; 2]) -> Vec<Read> {
        let u = [f64::from(p[0] - from[0]), f64::from(from[1] + super::super::NEAR_SPAN - p[1])].map(|v| v / f64::from(STEP));
        let near = u.map(|v| [v as usize, if v.fract() < 0.5 { v as usize - 1 } else { v as usize + 1 }, if v.fract() < 0.5 { v as usize + 1 } else { v as usize - 1 }]);
        let mut out: Vec<Read> = Vec::new();
        for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1), (2, 0), (0, 2)].map(|(i, j)| (near[0][i], near[1][j])) {
            let c = fine[y * NEAR_SIDE + x];
            if c >> 11 != 31 || c & 31 != coats::EVEN || x & 2 | y & 3 == 0 {
                continue;
            }
            // Its row and its column, as one number with 10 bits for the last.
            let at = 0xF8000 | (y & 0xF0) << 7 | (x & 0xF0) << 3 | usize::from(c >> 5 & 63) * 2;
            let w = [0, 1].map(|i| fine[(at >> 10) * NEAR_SIDE + (at & 1023) + i]);
            let off = |i: usize| {
                let v = f64::from(w[i]) / 65536.0 - u[i] / PATCH as f64;
                (v - v.round()) * PATCH as f64 * f64::from(STEP)
            };
            let one = ([off(0), -off(1)], f64::from(w[0] % LOW) / f64::from(LOW), w[1] % LOW >> 2, w[1] & 2 != 0, w[1] & 1 != 0);
            if !out.contains(&one) {
                out.push(one);
            }
        }
        out
    }

    /// How far in from the edge of a sole a place is (m; less than 0: beyond it), as the pass has its outline.
    fn inside(l: &Line, p: [f32; 2]) -> f32 {
        let (m, long) = (mid(l), 0.3 / LONG[usize::from(l.tread[0] & LARGE != 0)]);
        let (d, q) = ([(l.b[0] - l.a[0]) / 0.14, (l.b[1] - l.a[1]) / 0.14], [(p[0] - m[0]) * long, (p[1] - m[1]) * long]);
        let (s, left) = (q[0] * d[0] + q[1] * d[1], q[1] * d[0] - q[0] * d[1]);
        let u = s + 0.03;
        let t = if l.tread[0] & RIGHT != 0 { -left } else { left } + 0.75 * u * u - 0.007;
        let (a, b) = (0.0225 - s * s, 0.046 + 10.2 * u * u);
        (a * b - t * t) / ((a * 20.4 * u - 2.0 * s * b).powi(2) + 4.0 * t * t + 1e-9).sqrt()
    }

    fn walk(n: usize, from: [f32; 2], turn: f32, at: u64) -> Vec<Line> {
        let (sin, cos) = turn.sin_cos();
        (0..n).map(|i| {
            let (right, by) = (i % 2 == 1, i as f32 * 0.7);
            let side = if right { -0.09 } else { 0.09 };
            let ankle = [from[0] + cos * by - sin * side, from[1] + sin * by + cos * side, 2.0];
            let out = turn + side * 1.3;
            sole_at(ankle, [out.cos(), out.sin()], if right { RIGHT } else { 0 } | if i % 3 == 0 { LARGE } else { 0 }, 0.0, at + i as u64 * 500, Others)
        }).collect()
    }

    fn sheet(mid: [f32; 2], lines: &[Line], now: u64) -> Sheet {
        let mut s = Sheet::new(mid, NEAR_SIDE, 0.0, 60_000, now);
        s.draw_all(lines.iter().copied(), &[]);
        s
    }

    /// Those lines' prints, the last one first.
    fn soles(lines: &[Line], now: u64) -> Vec<Sole> {
        lines.iter().rev().filter_map(|l| Sole::of(l, l.filled(now, Stay::from(60_000)))).collect()
    }

    fn mid(l: &Line) -> [f32; 2] {
        [0, 1].map(|i| (l.a[i] + l.b[i]) * 0.5)
    }

    /// Whether what is read at a place is this one: its middle within 2 mm.
    fn is(r: &Read, p: [f32; 2], l: &Line) -> bool {
        let m = mid(l);
        (0..2).all(|i| (r.0[i] - f64::from(m[i] - p[i])).abs() < 0.0016)
    }

    /// Evenly over a square of 1 by 1.
    fn spread(i: u64) -> [f32; 2] {
        [0.754_877_67, 0.569_840_3].map(|by: f64| (i as f64 * by).fract() as f32)
    }

    /// Places about a print, 1 cm apart.
    fn about(l: &Line) -> impl Iterator<Item = [f32; 2]> {
        let m = mid(l);
        (0..1600).map(move |i| [m[0] + (i % 40) as f32 * 0.01 - 0.195, m[1] + (i / 40) as f32 * 0.01 - 0.195])
    }

    /// On a vehicle a sole is the one on the ground. A hand there is 19 cm long and points along its line, with four
    /// fingers and the thumb towards the other hand; the right one is the left one in a mirror.
    #[test]
    fn on_a_vehicle_they_have_the_shape_of_soles_and_hands() {
        for (i, l) in walk(12, [3.0, -2.0], 0.7, 1000).iter().enumerate() {
            let m = Mark::of(l, 0.0).unwrap();
            assert!(about(l).all(|p| (m.inside(p) - inside(l, p)).abs() < 1e-3), "{i}");
        }
        let hand = |kind: u16| Mark { mid: [0.0; 2], turn: 0.0, kind: HAND | kind, full: 0.0 };
        let (left, right) = (hand(0), hand(RIGHT));
        let all: Vec<[f32; 2]> = (0..90_000).map(|i| [(i % 300) as f32 * 0.001 - 0.1495, (i / 300) as f32 * 0.001 - 0.1495]).collect();
        let on: Vec<[f32; 2]> = all.iter().copied().filter(|p| left.inside(*p) > 0.0).collect();
        let far = |i: usize, by: f32| on.iter().map(|p| p[i] * by).fold(f32::MIN, f32::max);
        assert!((far(0, 1.0) + far(0, -1.0) - 0.19).abs() < 0.01 && far(0, 1.0) > 0.09 && far(0, -1.0) > 0.09, "{} {}", far(0, 1.0), far(0, -1.0));
        assert!((0.05..0.055).contains(&far(1, 1.0)) && (0.085..0.095).contains(&far(1, -1.0)), "{} {}", far(1, 1.0), far(1, -1.0));
        assert!(all.iter().all(|&[x, y]| left.inside([x, y]) == right.inside([x, -y])));
        // Across the fingers there is snow between them, across the palm there is none.
        let parts = |x: f32| (0..160).map(|i| left.inside([x, i as f32 * 0.001 - 0.08]) > 0.0).collect::<Vec<_>>().windows(2).filter(|w| w[0] != w[1]).count() / 2;
        assert_eq!([-0.07, -0.05, 0.05, 0.06].map(parts), [1, 1, 4, 4]);
    }

    /// The pass has the same numbers for them: a hand's for both prints a point of a vehicle's tile can name, a
    /// sole's for those and the four on the ground.
    #[test]
    fn the_pass_has_the_same_shapes() {
        let tail = crate::snow::patch::SNOW_PASS.tail.chunks_exact(4).map(|w| f32::from_le_bytes(w.try_into().unwrap()));
        let words: Vec<f32> = tail.collect();
        let times = |v: f32| words.iter().filter(|w| (*w - v).abs() <= v.abs() * 1e-6).count();
        let ([_, long, wide, round], [apart, spread, most, less, longest, half], [back, aside, on, thick]) = (PALM, FINGERS, THUMB);
        let hand = [long, -long, wide, -wide, round, apart, -1.0 / apart, -spread, most, -less, -longest, half, -back, -aside, on, thick];
        assert!(hand.iter().all(|v| times(*v) == 2), "{:?}", hand.map(times));
        // The palm's middle is by chance as far from the hand's as a sole is wide where it is thinnest, in these
        // numbers.
        assert_eq!([0.0225, 10.2, 20.4, -PALM[0]].map(times), [6, 6, 6, 8]);
    }

    /// At each place on a sole and close about it one of the points names it, and says where it is, how it is turned,
    /// which kind it is of and how full of snow; wherever the picture and the ground lie.
    #[test]
    fn a_print_is_said_where_it_is_and_as_it_lies() {
        for (k, from) in [[0.0f32, 0.0], [-5326.3, 3474.7], [7411.9, -6203.4]].into_iter().enumerate() {
            let lines: Vec<Line> = (0..9).flat_map(|i| walk(9, [from[0] - 6.0 + i as f32 * 1.3, from[1] - 5.0 + i as f32 * 1.1], i as f32 * 0.7 + k as f32, 100_000 + i as u64)).collect();
            let mut s = sheet(from, &lines, 140_000);
            let all = said(s.from, NEAR_SIDE, from, &soles(&lines, 140_000));
            let was = s.say(&all);
            let mut seen = 0;
            for (n, l) in lines.iter().enumerate() {
                // Of those alone there: where others lie they may have to share the points.
                if lines.iter().enumerate().any(|(i, o)| i != n && (mid(o)[0] - mid(l)[0]).hypot(mid(o)[1] - mid(l)[1]) < 0.6) {
                    continue;
                }
                for p in about(l).filter(|p| inside(l, *p) > -0.012) {
                    let found = read(&s.fine, s.from, p);
                    assert!(found.len() == 1 && is(&found[0], p, l), "{n} {p:?} {found:?}");
                    let (_, turn, full, large, right) = found[0];
                    let is_turned = f64::from(l.b[1] - l.a[1]).atan2(f64::from(l.b[0] - l.a[0])) / std::f64::consts::TAU;
                    assert!(((turn - is_turned + 1.5).rem_euclid(1.0) - 0.5).abs() < 0.0081 && l.tread[0] == SOLE | if large { LARGE } else { 0 } | if right { RIGHT } else { 0 });
                    assert_eq!(full, (l.filled(140_000, Stay::from(60_000)) * FULL).round() as u16);
                    seen += 1;
                }
            }
            assert!(seen > 10_000, "{seen}");
            s.unsay(&all, was);
            assert!(s.fine == sheet(from, &lines, 140_000).fine);
        }
    }

    /// Farther off, and in what is kept, they are the dents they ever were; so are they all where nothing is said.
    #[test]
    fn farther_off_a_sole_is_a_dent() {
        let lines: Vec<Line> = (0..12).flat_map(|i| walk(80, [-28.0, -20.0 + i as f32 * 3.3], 0.05 * i as f32, 1000)).collect();
        let mut s = sheet([0.0; 2], &lines, 50_000);
        let plain = sheet([0.0; 2], &lines.iter().map(|l| Line { tread: [0; 2], ..*l }).collect::<Vec<_>>(), 50_000);
        assert!(s.fine == plain.fine && s.packed == plain.packed && s.height == plain.height && s.cover == plain.cover);
        let all = said(s.from, NEAR_SIDE, [1.0, 2.0], &soles(&lines, 50_000));
        let was = s.say(&all);
        let (mut near, mut dents) = (0, 0);
        for (i, (a, b)) in s.fine.iter().zip(&plain.fine).enumerate().filter(|(i, _)| *i < NEAR_SIDE * (NEAR_SIDE - ROWS)) {
            let p = [(i % NEAR_SIDE) as f32 + 0.5, NEAR_SIDE as f32 - (i / NEAR_SIDE) as f32 - 0.5].map(|v| v * STEP);
            let off = (p[0] + s.from[0] - 1.0).hypot(p[1] + s.from[1] - 2.0);
            if off > FAR + 0.4 {
                assert_eq!(a, b);
                dents += usize::from(b >> 11 < 31);
            } else if off < FAR - 0.4 {
                // No dent is left: a point has all the snow, and names a print or no car.
                assert!(a >> 11 == 31 && (a & 31 == coats::EVEN || a & 0x7E0 == b & 0x7E0 && a & 31 == 31), "{a:x} {b:x}");
                near += usize::from(a & 31 == coats::EVEN);
            }
        }
        assert!(near > 1000 && dents > 1000 && all.words.len() > 300, "{near} {dents}");
        // The words lie in the last rows, each once.
        let mut at: Vec<usize> = all.words.iter().map(|w| w.0).collect();
        at.sort_unstable();
        assert!(at.windows(2).all(|w| w[0] < w[1]) && at[0] >= NEAR_SIDE * 992 && *at.last().unwrap() < NEAR_SIDE * NEAR_SIDE);
        s.unsay(&all, was);
        assert!(s.fine == plain.fine);
    }

    /// A paw is no wider than the animal's foot: it has no dent, is only said, by the kind that no shoe has, and is gone
    /// once much new snow is in it. The pass has the same size for it.
    #[test]
    fn a_paw_is_said_as_small_as_it_is() {
        let paw = |x: f32, hips: f32| paw_at([x, 0.4, 0.0], [0.6, 0.8], hips, 0.0, 1000, Others);
        let lines = [paw(-1.5, 0.24), paw(-0.5, 0.6), paw(0.5, 1.0), paw(1.5, 1.3)];
        assert_eq!(lines.map(|l| l.tread[0] - PAW), [0, RIGHT, LARGE, LARGE | RIGHT]);
        let mut s = sheet([0.0; 2], &lines, 1000);
        assert!(s.fine.iter().all(|c| c >> 11 == 31) && lines.iter().all(|l| Mark::of(l, 0.0).is_none()));
        let all = said(s.from, NEAR_SIDE, [0.0; 2], &soles(&lines, 1000));
        s.say(&all);
        for (kind, l) in lines.iter().enumerate() {
            let found = read(&s.fine, s.from, mid(l));
            assert!(found.len() == 1 && found[0].2 == FULL as u16 && usize::from(found[0].3) * 2 + usize::from(found[0].4) == kind, "{found:?}");
        }
        assert!(soles(&lines, 59_000).is_empty());
        // By the number the pass has: full and the kind are so many of 64, and the first kind is 60 of them.
        let half = |kind: f32| (60.0 + kind) / 64.0 * (PAWS[1] * 64.0) - 1.0;
        let times = crate::snow::patch::SNOW_PASS.tail.chunks_exact(4).filter(|w| f32::from_le_bytes([w[0], w[1], w[2], w[3]]) == PAWS[1] * 64.0).count();
        assert!(times == 4 && (half(0.0) - PAWS[0]).abs() < 1e-5 && (half(3.0) - 0.071).abs() < 1e-5, "{times}");
    }

    /// Where so many lie on each other that they share the points, hardly anything of them is missing.
    #[test]
    fn trodden_ground_has_all_its_prints() {
        for (many, least) in [(100, 0.996), (320, 0.965)] {
            let lines: Vec<Line> = (0..many).map(|i| {
                let ([x, y], t) = (spread(i), i as f32 * 1.68);
                sole_at([x * 5.0 - 2.5, y * 5.0 - 2.5, 2.0], [t.cos(), t.sin()], i as u16 % 4, 0.0, 1000 + i, Player)
            }).collect();
            let mut s = sheet([0.0; 2], &lines, 2000);
            s.say(&said(s.from, NEAR_SIDE, [0.0; 2], &soles(&lines, 2000)));
            let (mut all, mut whole) = (0, 0);
            for p in (0..250_000).map(|i| [(i % 500) as f32 * 0.01 - 2.5, (i / 500) as f32 * 0.01 - 2.5]) {
                let on: Vec<&Line> = lines.iter().filter(|l| (l.b[0] - p[0]).abs() + (l.b[1] - p[1]).abs() < 0.4 && inside(l, p) > 0.0).collect();
                if !on.is_empty() {
                    all += 1;
                    // Any of them there will do, as it is as low as the others.
                    whole += usize::from(read(&s.fine, s.from, p).iter().any(|r| on.iter().any(|l| is(r, p, l))));
                }
            }
            assert!(all > 15_000 && whole as f32 > all as f32 * least, "{many}: {whole} of {all}");
        }
    }

    /// What else lies there keeps its points, and a block its first two; a print goes on up to a tyre's dent.
    #[test]
    fn a_print_takes_no_others_points() {
        let track = Line { a: [-6.0, 0.4], b: [6.0, 0.9], at: 1000, half: HALF, z: [high(2.0); 2], whose: Others, pressed: false, pass: Way::new(1).pass(), tread: [0, 21_000] };
        let body = Line { a: [-3.0, -2.0], b: [-2.4, -2.1], at: 1000, half: 0.2, z: [high(2.0); 2], whose: Others, pressed: true, pass: 0, tread: [0; 2] };
        let bare = Line { a: [2.0, -2.0], b: [3.0, -2.0], half: 0.8, pressed: false, ..body };
        let (others, paws) = ([track, body, bare], [print_at([0.0, -3.0, 2.0], [1.0, 0.0], [-0.02, 0.03], 0.0, 1000, Others)]);
        let mut lines: Vec<Line> = others.into_iter().chain(paws).collect();
        let (without, alone) = (sheet([0.0; 2], &lines, 2000), lines.len());
        lines.extend((0..14).flat_map(|i| walk(12, [-4.0 + i as f32 * 0.6, -4.0], 1.3 + i as f32 * 0.05, 1500)));
        let mut s = sheet([0.0; 2], &lines, 2000);
        let all = said(s.from, NEAR_SIDE, [0.0; 2], &soles(&lines[alone..], 2000));
        s.say(&all);
        let named = |i: usize| s.fine[i] >> 11 == 31 && s.fine[i] & 31 == coats::EVEN;
        // But for how high it is, and what is pressed so little that nothing is seen of it.
        for i in (0..NEAR_SIDE * (NEAR_SIDE - ROWS)).filter(|&i| without.fine[i] >> 11 < 25) {
            assert_eq!(s.fine[i] & !0x7E0, without.fine[i] & !0x7E0, "{i}");
        }
        let row = NEAR_SIDE / 4;
        assert!((0..row * (row - ROWS / 4)).all(|b| !named((b / row * NEAR_SIDE + b % row) * 4) && !named((b / row * NEAR_SIDE + b % row) * 4 + 1)));
        // A sole half in the track, or half under who lies there, is named up to where that is seen: so far out.
        let (mut seen, mut lacks) = ([0; 2], [0; 2]);
        for l in &lines[alone..] {
            for p in about(l).filter(|p| inside(l, *p) > 0.0) {
                let t = (p[0] + 3.0).clamp(0.0, 0.6);
                let off = [(p[1] - 0.65 - p[0] * 0.0417).abs() - HALF, (p[0] + 3.0 - t).hypot(p[1] + 2.0 + t / 6.0) - 0.2];
                for i in (0..2).filter(|&i| (0.045..0.2).contains(&off[i])) {
                    seen[i] += 1;
                    lacks[i] += usize::from(!read(&s.fine, s.from, p).iter().any(|r| is(r, p, l)));
                }
            }
        }
        assert!(seen.iter().zip(lacks).all(|(seen, lacks)| *seen > 200 && lacks * 50 < *seen), "{lacks:?} of {seen:?}");
    }

    /// Where a helicopter's wind left thin snow, and next to somebody who lies, the points say other things: a print
    /// that reaches there is the dent it was, all of it. The others are said as ever.
    #[test]
    fn where_points_say_other_things_a_print_is_a_dent() {
        let body = Line { a: [-3.0, 0.2], b: [-2.6, 0.3], at: 5000, half: 0.15, z: [high(2.2); 2], whose: Others, pressed: true, pass: 0, tread: LAIN };
        let lines: Vec<Line> = (0..9).flat_map(|i| walk(18, [-6.5, -3.5 + i as f32 * 0.8], 0.04 * i as f32, 1000)).collect();
        let mut store = Store::default();
        (0..40).for_each(|i| _ = store.blow(&Gust { by: 0, mid: [12.0, 0.0], z: 2.0, wind: 1.0, passed: 0.05, now: 6000 + i * 50 }, 60_000));
        let mut s = Sheet::new([0.0; 2], NEAR_SIDE, 0.0, 60_000, 9000);
        s.draw_all(lines.iter().copied().chain([body]), &store.swept.into_values().collect::<Vec<_>>());
        let (plain, press) = (s.fine.clone(), s.press.clone());
        let all = said(s.from, NEAR_SIDE, [0.0; 2], &soles(&lines, 9000));
        let was = s.say(&all);
        assert!(s.press == press);
        let row = NEAR_SIDE / 4;
        let his = |i: usize| s.height[i / NEAR_SIDE / 4 * row + i % NEAR_SIDE / 4] & HIS != 0;
        let (mut others, mut count) = ([0; 2], [0; 2]);
        for i in 0..NEAR_SIDE * (NEAR_SIDE - ROWS) {
            if s.blown[i] < BLEW || his(i) {
                assert_eq!(s.fine[i], plain[i], "{i}");
                others[usize::from(his(i))] += 1;
            }
        }
        for l in &lines {
            let m = mid(l);
            let named = about(l).any(|p| read(&s.fine, s.from, p).iter().any(|r| is(r, p, l)));
            if named {
                assert!(about(l).filter(|p| inside(l, *p) > 0.0).all(|p| read(&s.fine, s.from, p).iter().any(|r| is(r, p, l))), "{m:?}");
            } else {
                let [x, y] = [(m[0] - s.from[0]) / STEP, (s.from[1] + super::super::NEAR_SPAN - m[1]) / STEP].map(|v| v as usize);
                assert!((0..9).map(|i| (y + i / 3 - 1) * NEAR_SIDE + x + i % 3 - 1).all(|i| s.fine[i] == plain[i]), "{m:?}");
            }
            count[usize::from(named)] += 1;
        }
        assert!(others[0] > 2000 && others[1] > 60 && count[0] > 30 && count[1] > 70, "{others:?} {count:?}");
        s.unsay(&all, was);
        assert!(s.fine == plain);
        // Next to who lies the pass takes the points below a block's first two for these, if others pressed them.
        let mut left = 0;
        for i in 0..40 {
            let [x, y] = spread(i).map(|v| v * 1.6 - 0.8);
            let other = Line { a: [x - 2.9, y + 0.2], b: [x - 2.7, y + 0.3], z: [high(2.0); 2], tread: [0; 2], ..body };
            let mut s = sheet([0.0; 2], &[&lines[..], &[body, other]].concat(), 9000);
            s.say(&all);
            let lies = |b: usize| (0..9).any(|k| s.height[b + k / 3 * row + k % 3 - row - 1] & HIS != 0);
            for n in all.prints.iter().flat_map(|p| &p.names).map(|n| n.0).filter(|n| n % 4 < 2 && n / NEAR_SIDE % 4 == 1) {
                if lies(n / NEAR_SIDE / 4 * row + n % NEAR_SIDE / 4) && (coats::EVEN..31).contains(&(s.fine[n - NEAR_SIDE] & 31)) {
                    assert!(s.fine[n] & 31 != coats::EVEN || s.fine[n] >> 11 < 31, "{i}");
                    left += 1;
                }
            }
        }
        assert!(left > 5, "{left}");
    }

    /// A print lies where it lay to the bit as the picture moves on, and as it is drawn anew.
    #[test]
    fn a_print_stays_where_it_is() {
        let mut store = Store::default();
        let lines: Vec<Line> = (0..6).flat_map(|i| walk(20, [-5326.0, 3474.0 + i as f32 * 0.8], 0.3 * i as f32, 1000)).collect();
        lines.iter().for_each(|l| store.add(*l));
        let mut s = None;
        let mut were: Vec<Read> = Vec::new();
        let mut places = Vec::new();
        for i in 0..30 {
            let cam = [-5326.0 + i as f32 * 0.37, 3474.0 + i as f32 * 0.21];
            let at = [cam[0] - cam[0].rem_euclid(5.0), cam[1] - cam[1].rem_euclid(4.0)];
            Sheet::lay(&mut s, at, NEAR_SIDE, 0.0, 2000, &store.around([at[0] - 60.0, at[1] - 60.0], 120.0));
            let s = s.as_mut().unwrap();
            let all = said(s.from, NEAR_SIDE, cam, &store.soles(cam, FAR + REACHES, 2000));
            let was = s.say(&all);
            if places.is_empty() {
                places = lines.iter().filter(|l| (l.a[0] - cam[0]).hypot(l.a[1] - cam[1]) < 8.0).collect();
                assert!(places.len() > 40);
            }
            let are: Vec<Read> = places.iter().map(|l| *read(&s.fine, s.from, mid(l)).iter().find(|r| is(r, mid(l), l)).unwrap()).collect();
            // But for what is lost as that is counted from another corner.
            let same = |(a, b): (&Read, &Read)| (a.1, a.2, a.3, a.4) == (b.1, b.2, b.3, b.4) && a.0.iter().zip(b.0).all(|(a, b)| (a - b).abs() < 1e-9);
            assert!(were.is_empty() || are.iter().zip(&were).all(same), "{i}");
            were = are;
            s.unsay(&all, was);
        }
        assert!(s.unwrap().from != [-5386.0, 3414.0]);
    }

    /// They are looked at again once he went on, new ones came or it is time; and are another picture only if
    /// they are others, or he went on.
    #[test]
    fn they_are_said_again_when_it_matters() {
        let lines = walk(10, [0.0; 2], 0.3, 1000);
        let (mut s, asked) = (Soles::default(), std::cell::Cell::new(0));
        let mut look = |cam: f32, new: bool, now: u64, lines: &[Line]| {
            asked.set(0);
            let other = s.look([cam, 0.0], new, now, |_, _| {
                asked.set(1);
                soles(lines, now)
            });
            (asked.get() == 1, other)
        };
        assert_eq!(look(0.0, false, 1000, &[]), (true, false));
        assert_eq!(look(0.0, false, 1100, &lines), (false, false));
        assert_eq!(look(0.0, true, 1110, &lines), (true, true));
        assert_eq!(look(0.5, true, 1120, &lines), (true, false)); // one farther off
        assert_eq!(look(0.6, false, 1500, &lines), (false, false));
        assert_eq!(look(0.7, false, 1530, &lines), (true, false));
        assert_eq!(look(0.8, false, 1540, &lines), (false, false));
        assert_eq!(look(1.0, true, 1550, &lines), (true, true)); // farther from where they were said
        assert_eq!(look(1.0, false, 40_000, &lines), (true, true)); // snow fell into them
        assert_eq!(look(1.0, false, 40_100, &lines), (false, false));
        assert_eq!(look(9.0, false, 40_110, &[]), (true, true));
        assert_eq!(look(20.0, false, 40_120, &[]), (true, false));
        // Of very many the nearest.
        let many: Vec<Line> = (0..40).flat_map(|i| walk(30, [-10.0, i as f32 * 0.3 - 6.0], 0.0, 41_000)).collect();
        assert_eq!(look(0.0, true, 41_100, &many), (true, true));
        let far = (s.all.len(), s.all.iter().map(|s| s.off([0.0; 2])).fold(0.0, f32::max));
        assert!((MOST..MOST + 4).contains(&far.0) && (7.0..11.0).contains(&far.1), "{far:?}");
        let from = [-60.0, -60.0].map(|v: f32| (v / STEP).round() * STEP);
        let blocks = &s.said(from, NEAR_SIDE).blocks;
        let off = |b: usize| ((b % 256) as f32 * 4.0 * STEP + from[0] + 0.23).hypot(from[1] + 120.0 - (b / 256) as f32 * 4.0 * STEP - 0.23);
        assert!(blocks.len() > 700 && blocks.iter().all(|b| off(*b) <= far.1 + 0.01));
        s.clear();
        assert!(s.said(from, NEAR_SIDE).prints.is_empty());
    }

    /// A new print takes the place of an older one where that hardly adds to it, or where very many lie: so there
    /// are never more about a place than can be said.
    #[test]
    fn a_new_print_is_kept_for_an_old_one() {
        let mut store = Store::default();
        let l = |x: f32, y: f32, at: u64| sole_at([x, y, 1.0], [1.0, 0.0], LARGE, 0.0, at, Player);
        (0..20).for_each(|i| store.add(l(1.0 + i as f32 * 0.7, 2.0, 1000 + i)));
        store.add(Line { tread: [0; 2], pressed: false, ..l(1.0, 2.0, 900) });
        assert!(store.makes_room(&l(0.6, 2.0, 3000), false) && !store.makes_room(&l(0.6, 2.0, 3000), true) && store.all() == 21);
        assert!(store.makes_room(&l(1.75, 2.0, 3000), true));
        store.add(l(1.75, 2.0, 3000));
        assert_eq!((store.all(), store.count[1]), (21, 21));
        let ahead = 0.0835;
        let found = store.soles([1.8, 2.0], 0.3, 3000);
        assert!(found.len() == 1 && (found[0].off([1.75 + ahead, 2.0])) < 0.001, "{found:?}");
        // The newest first, and none filled up while it is new.
        let all = store.soles([5.0, 2.0], 50.0, 1000 + stays().of(Player) * 3 / 4);
        assert!(all.len() == 20 && (all[0].off([1.75 + ahead, 2.0])) < 0.001 && all[0].full < all[1].full && all[1].full > 7, "{:?}", all.iter().map(|s| s.full).collect::<Vec<_>>());
        // His last two stay, if he treads on them again: he may stand there.
        assert!(!store.makes_room(&l(14.3, 2.1, 3100), true) && store.makes_room(&l(12.9, 2.1, 3100), true) && store.all() == 20);
        // Many walk there.
        for i in 0..3000u64 {
            let [x, y] = spread(i);
            let new = l(x * 4.0 + 18.0, y * 4.0 + 18.0, 4000 + i);
            assert!(store.makes_room(&new, false));
            store.add(new);
        }
        // Away from where they end there are as many as that about each.
        let all = store.soles([20.0; 2], 4.0, 8000);
        let many = |s: &Sole| all.iter().filter(|o| o.off(s.mid.map(|v| v as f32 * STEP)) < 0.95).count();
        let about: Vec<usize> = all.iter().filter(|s| s.off([20.0; 2]) < 1.0).map(many).collect();
        let mean = about.iter().sum::<usize>() / about.len();
        assert!((25..=40).contains(&mean) && about.iter().all(|n| *n < 60) && all.len() > 180, "{mean} {about:?} {}", all.len());
        // All of those have a name on each patch they reach.
        let s = said([-40.0 / STEP, -40.0 / STEP].map(|v: f32| v.round() * STEP), NEAR_SIDE, [20.0; 2], &all);
        let mut names = HashMap::new();
        s.words.iter().for_each(|w| *names.entry(w.0 % NEAR_SIDE / (NAMES * WORDS) + w.0 / NEAR_SIDE * 8).or_insert(0) += 1);
        assert!(names.len() > 8 && names.values().all(|n| *n < NAMES * WORDS), "{:?}", names.values());
    }

    /// A picture of large and small prints, each fuller of new snow than the one before it, from none to nearly all, and
    /// between them paws of each size; to be run through the pass' program.
    #[test]
    #[ignore = "writes pictures"]
    fn prints_that_fill_up_to_look_at() {
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        let (now, stay) = (1_000_000, stays().of(Others));
        let lines: Vec<Line> = (0..16u64).map(|i| {
            let (n, small) = (i % 8, i / 8);
            let at = [n as f32 * 0.42 - 1.47, 0.35 - small as f32 * 0.7, 0.0];
            let l = sole_at(at, [1.3f32.cos(), 1.3f32.sin()], n as u16 % 2 | if small == 0 { LARGE } else { 0 }, 0.0, now, Others);
            // New snow is in it from the half of its time on.
            Line { at: now - stay / 2 - stay * n / 15, ..l }
        }).chain([0.2, 0.6, 1.0, 1.3].into_iter().zip(0u8..).map(|(hips, n)| paw_at([f32::from(n) * 0.42 - 0.63, 0.0, 0.0], [0.0, 1.0], hips, 0.0, now, Others))).collect();
        let mut s = sheet([0.0; 2], &lines, now);
        let all: Vec<Sole> = lines.iter().filter_map(|l| Sole::of(l, l.filled(now, Stay::from(stay)))).collect();
        println!("{:?}", all.iter().map(|s| s.full).collect::<Vec<_>>());
        s.say(&said(s.from, NEAR_SIDE, [0.0; 2], &all));
        std::fs::write(format!("{dir}/fills.565"), s.fine.iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
        std::fs::write(format!("{dir}/fills.txt"), super::super::tile_words(s.from, 0.0).iter().map(u32::to_string).collect::<Vec<_>>().join(" ")).unwrap();
    }

    /// What people leave, for the pass, as seen from places about (CAMERAS: "x,y x,y"), and with the dents alone: a
    /// man and a woman who go by each other, a runner, a car's track across them, one who stood about, prints that
    /// fill up, a trodden place and who lay there.
    #[test]
    #[ignore = "writes pictures"]
    fn shoes_to_look_at() {
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        let now = 1_000_000;
        let mut lines = Vec::new();
        let mut goes = |n: usize, from: [f32; 2], turn: f32, stride: f32, large: u16, used: f32| {
            for i in 0..n {
                let (right, by) = (i % 2 == 1, i as f32 * stride + (i * 7 % 5) as f32 * 0.012);
                let (side, turned) = (if right { -0.085 } else { 0.085 }, turn + 0.05 * (i as f32 * 0.4).sin());
                let ankle = [from[0] + turn.cos() * by - turn.sin() * side, from[1] + turn.sin() * by + turn.cos() * side, 0.0];
                let out = turned + side * 1.5;
                let l = sole_at(ankle, [out.cos(), out.sin()], if right { RIGHT } else { 0 } | large, 0.0, now, Others);
                lines.push(Line { at: now - (stays().of(Others) as f32 * used) as u64, ..l });
            }
        };
        goes(20, [-6.0, 0.0], 0.12, 0.74, LARGE, 0.01);
        goes(20, [7.0, 1.3], 3.2, 0.62, 0, 0.01);
        goes(12, [-7.0, -1.6], -0.03, 1.25, LARGE, 0.01);
        for (y, used) in [(-3.0, 0.65), (-3.7, 0.8), (-4.4, 0.92)] {
            goes(18, [-6.0, y], 0.0, 0.72, LARGE, used);
        }
        for i in 0..90 {
            let [x, y] = spread(i);
            goes(1, [x * 3.0 - 5.0, y * 3.0 + 3.6], i as f32 * 1.7, 0.7, i as u16 % 2 * LARGE, 0.01);
        }
        [0.0, 0.2, 0.9, 1.5].iter().for_each(|t| goes(2, [2.6 + t * 0.12, -0.7 + t * 0.2], *t, 0.05, LARGE, 0.01));
        goes(4, [2.9, 4.4], 0.5, 0.7, LARGE, 0.01);
        for y in [-0.75, 0.75] {
            let d = [0.35f32, 1.0];
            lines.push(Line { a: [0.6 + y - 9.0 * d[0], -9.0], b: [0.6 + y + 9.0 * d[0], 9.0], at: now, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: Way::new(3).pass(), tread: [0, 32_900] });
        }
        let body = |a: [f32; 2], b: [f32; 2], half: f32| Line { a, b, at: now, half, z: [0; 2], whose: Others, pressed: true, pass: 0, tread: [0; 2] };
        lines.extend([body([4.0, 5.0], [4.5, 5.1], 0.2), body([4.0, 5.0], [3.1, 4.8], 0.09), body([4.0, 5.0], [3.1, 5.2], 0.09)]);
        let write = |s: &Sheet, name: &str| {
            let all: Vec<u8> = s.fine.iter().flat_map(|c| c.to_le_bytes()).collect();
            std::fs::write(format!("{dir}/{name}.565"), all).unwrap();
        };
        let mut s = sheet([0.0; 2], &lines, now);
        let words: Vec<String> = super::super::tile_words(s.from, 0.0).iter().map(u32::to_string).collect();
        std::fs::write(format!("{dir}/shoes.txt"), words.join(" ")).unwrap();
        // As they were till now: dents where the ankles are.
        let was = |l: &Line| if l.is_sole() {
            let d = [(l.b[0] - l.a[0]) / 0.14, (l.b[1] - l.a[1]) / 0.14];
            let back = LONG[usize::from(l.tread[0] & LARGE != 0)] * 0.283;
            let (m, at) = (mid(l), l.at);
            Line { at, ..print_at([m[0] - d[0] * back, m[1] - d[1] * back, 0.0], d, [-0.03, 0.11], 0.0, now, Others) }
        } else {
            *l
        };
        let were: Vec<Line> = lines.iter().map(was).collect();
        write(&sheet([0.0; 2], &were, now), "shoes_was");
        write(&s, "shoes_dents");
        // The same where a helicopter blew, and somebody lay on a bench.
        let mut store = Store::default();
        (0..40).for_each(|i| _ = store.blow(&Gust { by: 0, mid: [8.0, 2.0], z: 0.0, wind: 1.0, passed: 0.05, now: now - 2000 + i * 50 }, 60_000));
        let swept: Vec<_> = store.swept.into_values().collect();
        let lain = Line { z: [high(0.2); 2], tread: LAIN, ..body([-4.2, -2.6], [-3.9, -2.55], 0.15) };
        let blown = |lines: &[Line]| {
            let mut s = Sheet::new([0.0; 2], NEAR_SIDE, 0.0, 60_000, now);
            s.draw_all(lines.iter().copied().chain([lain]), &swept);
            s
        };
        write(&blown(&were), "blown_was");
        let (mut with, all) = (blown(&lines), soles(&lines, now));
        write(&with, "blown_dents");
        for (i, cam) in std::env::var("CAMERAS").unwrap_or("0,0".into()).split(' ').enumerate() {
            let cam: Vec<f32> = cam.split(',').map(|v| v.parse().unwrap()).collect();
            let said = said(s.from, NEAR_SIDE, [cam[0], cam[1]], &all);
            for (s, name) in [(&mut s, "shoes"), (&mut with, "blown")] {
                let had = s.say(&said);
                write(s, &format!("{name}_{i}"));
                s.unsay(&said, had);
            }
        }
    }
}
