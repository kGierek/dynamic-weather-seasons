//! Where the sea is, for the small picture ([`super`]): the pass leaves out the snow on what is below it.
//!
//! The game keeps its sea and lakes as flat pieces, rectangles and triangles with a height, in a list by
//! squares of 512 m. Only what is as low as the sea counts here: beside a lake or a river there may be
//! something dry that lies lower. How high the water stands is said for cells of 8 m about the picture, in
//! points of it that lie farther out than it is ever used.

use super::super::{rd, rd_all};

const RVA_WATER: usize = 0x92D_B3B0;
/// How much higher all of it stands now (m).
const RVA_FLOOD: usize = 0xA91_D744;
/// The squares: how many there are each way, where they begin (m), and how many of its pieces one can have.
const SQUARES: [usize; 2] = [60, 68];
const FIRST: [f32; 2] = [-19456.0, -17408.0];
const SQUARE: f32 = 512.0;
const LIST: usize = 0x140;
const MOST: usize = 2048;
/// Cells each way, and how large they are (m). The pass has these numbers, too, and [`BANDS`].
pub(super) const CELLS: usize = 96;
pub(super) const CELL: f32 = 8.0;
/// So many rows of cells are beside each other in the picture, the next as many to the right of them, from
/// this column and row on. Only every other row has them: each block's first point says whose vehicle's it is.
const BANDS: usize = 12;
const AT: [usize; 2] = [128, 5];
/// The rows they are in.
#[cfg(test)]
pub(super) const ROWS: std::ops::Range<usize> = AT[1]..AT[1] + BANDS * 2;
/// A word is how far below the first of these the water is (m), down to the second: a white point, as all that
/// nobody touched, is none.
const TOP: f32 = 1100.0;
const LOW: f32 = -200.0;
const NONE: u16 = u16::MAX;
/// Water no higher than this is the sea's. Its shore's cells have it as well, as what is dry there is higher.
const SEA: f32 = 1.5;
/// How often it is looked at while the picture stays where it is (ms).
const EVERY: u64 = 2000;

/// A piece of water: from and to (m), how its slanting side goes, its height and its kind.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Piece {
    from: [i16; 2],
    to: [i16; 2],
    _colours: [u32; 2],
    slope: f32,
    off: f32,
    z: f32,
    kind: u8,
    _more: [u8; 12],
    flags: u8,
    _rest: [u8; 2],
}
/// The flag of water that is only there for what is no more than so far under it (m): there may be something dry
/// farther down.
const SHALLOW: u8 = 2;
const DOWN: f32 = 6.0;
const _: () = assert!(size_of::<Piece>() == 0x2C);

impl Piece {
    /// As the game asks for it.
    fn holds(&self, x: f32, y: f32) -> bool {
        let inside = |v: f32, i: usize| v >= f32::from(self.from[i]) && v <= f32::from(self.to[i]);
        if !inside(x, 0) || !inside(y, 1) {
            return false;
        }
        if self.kind == 0 || self.slope == 0.0 {
            return true;
        }
        let side = self.slope * x + self.off;
        if (self.kind < 3) == (self.slope < 0.0) { y <= side + 0.001 } else { y >= side }
    }
}

#[derive(Default)]
pub(super) struct Water {
    /// The picture's south-west corner the cells are for.
    from: Option<[f32; 2]>,
    next: u64,
    cells: Vec<u16>,
}

impl Water {
    /// Looks how the water stands about the picture (its corner, and how large it is) for a camera so high up; true if the picture is
    /// to have other words now.
    pub(super) fn look(&mut self, base: usize, on: bool, (from, span): ([f32; 2], f32), high: f32, now: u64) -> bool {
        if !on {
            return !std::mem::take(self).cells.is_empty();
        }
        if self.from == Some(from) && now < self.next {
            return false;
        }
        (self.from, self.next) = (Some(from), now + EVERY);
        let cells = about(base, north_west(from, span), high).unwrap_or_default();
        let new = cells != self.cells;
        self.cells = cells;
        new
    }

    /// Whether there is any for a picture that lies there.
    pub(super) fn is(&self, from: [f32; 2]) -> bool {
        !self.cells.is_empty() && self.from == Some(from)
    }

    /// Puts the words in, and what was there in their place: a second time it is as before.
    pub(super) fn swap(&mut self, picture: &mut [u16], side: usize) {
        for (row, cells) in self.cells.chunks_exact_mut(CELLS).enumerate() {
            let at = (AT[1] + row % BANDS * 2) * side + AT[0] + row / BANDS * CELLS;
            picture[at..at + CELLS].swap_with_slice(cells);
        }
    }
}

/// The cells' corner for a picture there.
fn north_west(from: [f32; 2], span: f32) -> [f32; 2] {
    let more = (CELLS as f32 * CELL - span) * 0.5;
    [from[0] - more, from[1] + span + more]
}

fn word(z: f32) -> u16 {
    ((TOP - z) / (TOP - LOW) * 65535.0).round().clamp(0.0, 65534.0) as u16
}

/// The words of the cells from there on to the east and south; None if there is no water in any.
fn about(base: usize, corner: [f32; 2], high: f32) -> Option<Vec<u16>> {
    let water = rd::<usize>(base + RVA_WATER).filter(|&w| w > 0x10000)?;
    let list = rd::<usize>(water).filter(|&w| w > 0x10000)?;
    let flood = rd::<f32>(base + RVA_FLOOD).filter(|f| f.abs() < 100.0)?;
    let size = CELLS as f32 * CELL;
    let square = |v: f32, i: usize| (((v - FIRST[i]) / SQUARE).floor().max(0.0) as usize).min(SQUARES[i] - 1);
    let mut at = vec![(0.0f32, false); CELLS * CELLS];
    for cx in square(corner[0], 0)..=square(corner[0] + size, 0) {
        for cy in square(corner[1] - size, 1)..=square(corner[1], 1) {
            let Some([many, first]) = rd::<[i16; 2]>(water + LIST + (cx * SQUARES[1] + cy) * 12) else { continue };
            if many <= 0 || first < 0 || many as usize > MOST {
                continue;
            }
            let mut pieces = vec![Piece::default(); many as usize];
            if !rd_all(list + first as usize * size_of::<Piece>(), &mut pieces) {
                continue;
            }
            // The first one of a square that holds a place is its water, but one that is not there for all below it
            // only where there is no other, and not for a camera down there.
            let [x0, y0] = [FIRST[0] + cx as f32 * SQUARE, FIRST[1] + cy as f32 * SQUARE];
            let shallow = |p: &&Piece| p.flags & SHALLOW != 0;
            let there = pieces.iter().rev().filter(shallow).filter(|p| high >= p.z + flood - DOWN).chain(pieces.iter().rev().filter(|p| !shallow(p)));
            for p in there.filter(|p| p.z <= SEA && p.z + flood > LOW + 1.0) {
                let to_cell = |v: f32| ((v / CELL).ceil().max(0.0) as usize).min(CELLS);
                let (west, east) = (f32::from(p.from[0]).max(x0), f32::from(p.to[0]).min(x0 + SQUARE));
                let (south, north) = (f32::from(p.from[1]).max(y0), f32::from(p.to[1]).min(y0 + SQUARE));
                for row in to_cell(corner[1] - north - CELL)..to_cell(corner[1] - south) {
                    for i in to_cell(west - corner[0] - CELL)..to_cell(east - corner[0]) {
                        let (x, y) = (corner[0] + (i as f32 + 0.5) * CELL, corner[1] - (row as f32 + 0.5) * CELL);
                        if x >= west && x <= east && y >= south && y <= north && p.holds(x, y) {
                            at[row * CELLS + i] = (p.z + flood, true);
                        }
                    }
                }
            }
        }
    }
    if at.iter().all(|c| !c.1) {
        return None;
    }
    let sea = |row: usize, i: usize| {
        let near = |v: usize| v.saturating_sub(1)..(v + 2).min(CELLS);
        near(row).flat_map(|r| near(i).map(move |c| r * CELLS + c)).map(|n| at[n]).find(|c| c.1)
    };
    let of = |n: usize| if at[n].1 { Some(at[n]) } else { sea(n / CELLS, n % CELLS) };
    Some((0..at.len()).map(|n| of(n).map_or(NONE, |c| word(c.0))).collect())
}

#[cfg(test)]
mod tests {
    use super::super::super::there;
    use super::*;

    const BASE: usize = 0x71_0000_0000;
    const MANAGER: usize = 0x72_0000_0000;
    const PIECES: usize = 0x73_0000_0000;

    /// The game's water: for each square its pieces.
    fn water(squares: &[(usize, usize, &[Piece])]) {
        there(BASE + RVA_WATER, MANAGER);
        there(BASE + RVA_FLOOD, 0.0f32);
        there(MANAGER, PIECES);
        for cx in 0..SQUARES[0] {
            (0..SQUARES[1]).for_each(|cy| there(MANAGER + LIST + (cx * SQUARES[1] + cy) * 12, [0i16; 2]));
        }
        let mut n = 0;
        for &(cx, cy, pieces) in squares {
            there(MANAGER + LIST + (cx * SQUARES[1] + cy) * 12, [pieces.len() as i16, n as i16]);
            for p in pieces {
                there(PIECES + n * size_of::<Piece>(), *p);
                n += 1;
            }
        }
    }

    fn piece(from: [i16; 2], to: [i16; 2], z: f32) -> Piece {
        Piece { from, to, z, ..Piece::default() }
    }

    /// The height a cell has for the place.
    fn at(cells: &[u16], corner: [f32; 2], p: [f32; 2]) -> Option<f32> {
        let [i, row] = [(p[0] - corner[0]) / CELL, (corner[1] - p[1]) / CELL].map(|v| v as usize);
        Some(cells[row * CELLS + i]).filter(|w| *w != NONE).map(|w| TOP - f32::from(w) / 65535.0 * (TOP - LOW))
    }

    #[test]
    fn each_place_has_the_water_the_game_has_there() {
        // Squares 38 and 39 (from 0 and 512 m) by 34 (from 0 m).
        let sea = piece([0, 0], [512, 200], 0.0);
        let lake = piece([100, 300], [200, 400], 20.0);
        let over = piece([0, 0], [100, 100], 1.0);
        let slant = Piece { kind: 1, slope: 1.0, off: -512.0, ..piece([512, 0], [812, 300], 1.0) };
        water(&[(38, 34, &[over, sea, lake]), (39, 34, &[slant])]);
        let from = [340.0, 180.0];
        let corner = north_west(from, 120.0);
        assert_eq!(corner, [16.0, 624.0]);
        let cells = about(BASE, corner, 10.0).unwrap();
        let is = |x: f32, y: f32| at(&cells, corner, [x, y]).map(|z| (z * 10.0).round() / 10.0);
        assert_eq!([is(300.0, 100.0), is(50.0, 50.0), is(150.0, 350.0), is(300.0, 450.0)], [Some(0.0), Some(1.0), None, None]);
        // The sea's shore has it one cell farther; a lake over the sea is none of it.
        assert_eq!([is(300.0, 205.0), is(300.0, 220.0), is(150.0, 410.0)], [Some(0.0), None, None]);
        // Of a slanting piece only the side it is on, as the game's own test has it.
        assert_eq!([is(600.0, 200.0), is(700.0, 40.0)], [Some(1.0), None]);
        // One that is not there for what is far below it: only where there is no other, and not from down there.
        let deck = Piece { flags: SHALLOW, ..piece([0, 0], [512, 500], 1.0) };
        water(&[(38, 34, &[deck, sea])]);
        let two = |high: f32| { let c = about(BASE, corner, high).unwrap(); [[300.0, 100.0], [300.0, 400.0]].map(|p| at(&c, corner, p).map(f32::round)) };
        assert_eq!((two(10.0), two(-6.0)), ([Some(0.0), Some(1.0)], [Some(0.0), None]));
        // All of it higher.
        there(BASE + RVA_FLOOD, 1.0f32);
        assert!((at(&about(BASE, corner, 10.0).unwrap(), corner, [300.0, 100.0]).unwrap() - 1.0).abs() < 0.02);
        // Far from all water, and out of the world.
        for corner in [[-9000.0, 9000.0], [90_000.0, 90_000.0], [-90_000.0, -90_000.0]] {
            assert_eq!(about(BASE, corner, 10.0), None);
        }
    }

    #[test]
    fn what_makes_no_sense_is_left_out() {
        let good = piece([0, 0], [512, 512], 0.0);
        let odd = [piece([0, 0], [512, 512], f32::NAN), piece([0, 0], [512, 512], 5000.0), piece([500, 500], [0, 0], 9.0), piece([i16::MIN; 2], [i16::MIN, i16::MAX], 9.0)];
        water(&[(38, 34, &odd)]);
        assert_eq!(about(BASE, [16.0, 624.0], 10.0), None);
        water(&[(38, 34, &[odd[0], good, odd[2]])]);
        assert!(about(BASE, [16.0, 624.0], 10.0).is_some());
        for list in [[-1i16, 0], [1, -1], [i16::MAX, 0], [5, 3000]] {
            there(MANAGER + LIST + (38 * SQUARES[1] + 34) * 12, list);
            assert_eq!(about(BASE, [16.0, 624.0], 10.0), None, "{list:?}");
        }
    }

    /// The words are in rows that no block begins with, below the records, and a second swap takes them out.
    #[test]
    fn the_picture_has_them_for_one_time() {
        water(&[(38, 34, &[piece([0, 0], [512, 512], 0.0)])]);
        let (mut w, from) = (Water::default(), [340.0, 180.0]);
        assert!(!w.look(BASE, false, (from, 120.0), 10.0, 0) && !w.is(from));
        assert!(w.look(BASE, true, (from, 120.0), 10.0, 0) && w.is(from) && !w.is([0.0; 2]));
        assert!(!w.look(BASE, true, (from, 120.0), 10.0, 100) && !w.look(BASE, true, (from, 120.0), 10.0, EVERY));
        let was: Vec<u16> = (0..1024 * 1024u32).map(|i| (i * 7 % 65521) as u16).collect();
        let (mut picture, cells) = (was.clone(), w.cells.clone());
        w.swap(&mut picture, 1024);
        for (i, _) in picture.iter().zip(&was).enumerate().filter(|(_, (a, b))| a != b) {
            assert!((5..28).contains(&(i / 1024)) && i / 1024 % 2 == 1 && (128..896).contains(&(i % 1024)), "{i}");
        }
        // As the pass finds them.
        for (row, i) in [(0, 0), (17, 5), (95, 95), (40, 64)] {
            assert_eq!(picture[(5 + 2 * (row % 12)) * 1024 + 128 + (row * 43 >> 9) * 96 + i], cells[row * CELLS + i]);
        }
        w.swap(&mut picture, 1024);
        assert!(picture == was && w.cells == cells);
        assert!(w.look(BASE, false, (from, 120.0), 10.0, 200) && !w.is(from));
        w.swap(&mut picture, 1024);
        assert!(picture == was);
    }
}
