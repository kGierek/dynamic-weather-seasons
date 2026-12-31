//! The streets farther off than the large picture reaches. Its outer 16th on each side says nothing of the ground that lies there, but of all
//! beyond, the farther the closer together: the snow pass looks there for it in the same way. So from the air the streets that traffic wore go on
//! as far as the game knows its roads, and do not end in a square of white. A point there is no place on the ground but some metres of it, and how
//! dark it is goes by how much of that is worn ([`Beyond::of`]). Tracks off the streets and pavements are too fine for it: before the band begins they
//! thin out ([`Beyond::blend`]).

use std::sync::LazyLock;

use super::roads::Reach;
use super::ruts::{self, KINDS, Left, PEOPLE, Piece, REACH};
use super::{STEP, WHITE, green, height_key, pack};

/// So much of the picture's side is the band, on each side, and so much of what it says is as far from the middle as the band begins. (The pass
/// has these numbers too.)
const BAND: usize = 16;
const INNER: f32 = 0.5 - 1.0 / BAND as f32;
/// Over this part of the side before it all but the streets ends.
const ZONE: usize = 20;
/// The ground a point is for reaches as far as to the next one on each side of it, so that nothing falls between them; but no less than the first
/// of these (m) and the second part of how far off that is: from there less is not seen.
const WIDE: f32 = 1.0;
const LEAST: [f32; 2] = [0.25, 0.0015];
/// The streets end over so much (m) before the roads that are not known, and what is known anew comes into sight by so much with each picture.
const ENDS: f32 = 128.0;
const COMES: f32 = 96.0;
/// The most of the light that is missing on lanes beside each other. Where others cross them it is as much again of what is left.
const MOST: f32 = 0.8;
/// Of two roads over each other by more than this (m) the upper one is seen.
const OVER: f32 = 2.5;

/// The darkest a point there is said to be (as a cover): below that the pass has it all bare here and all of the snow there.
const DARKEST: u8 = 25;
/// So dark (of 255) a place is a street, on which the tracks go on up to the band.
const STREET: f32 = 14.0;

/// How bright the ground is on the whole, of 255, for each red of the large picture and for each of its band: with each strength of the snow, and from
/// the fourth on the same. First where all of it is clean, and then with dirty snow beside what is bare.
const BRIGHT: [[[[u8; 32]; 2]; 4]; 2] = [
    [
        [
            [41, 41, 41, 41, 41, 41, 41, 41, 42, 48, 61, 82, 115, 152, 172, 172, 172, 172, 174, 189, 212, 235, 252, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [41, 41, 41, 41, 41, 41, 41, 43, 45, 47, 50, 54, 59, 65, 72, 80, 90, 101, 114, 128, 144, 161, 179, 197, 215, 231, 245, 253, 255, 255, 255, 255],
        ],
        [
            [34, 34, 34, 34, 34, 34, 35, 45, 65, 100, 145, 169, 169, 169, 169, 169, 169, 169, 171, 187, 210, 235, 252, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [35, 37, 40, 45, 51, 59, 68, 79, 92, 108, 125, 144, 165, 187, 208, 228, 244, 254, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [30, 30, 30, 30, 30, 30, 40, 70, 118, 164, 168, 168, 168, 168, 168, 168, 168, 168, 170, 185, 209, 234, 252, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [41, 50, 62, 77, 94, 115, 138, 162, 188, 213, 235, 250, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [30, 30, 30, 30, 30, 32, 55, 107, 161, 168, 168, 168, 168, 168, 168, 168, 168, 168, 170, 185, 209, 234, 252, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [61, 78, 100, 125, 153, 183, 211, 235, 251, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
    ],
    [
        [
            [41, 25, 25, 25, 25, 25, 27, 37, 43, 49, 60, 82, 122, 177, 161, 172, 172, 172, 174, 189, 212, 235, 252, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [25, 28, 31, 34, 36, 39, 41, 42, 43, 45, 46, 49, 52, 55, 58, 63, 68, 75, 84, 94, 106, 120, 136, 153, 172, 191, 208, 223, 234, 242, 251, 255],
        ],
        [
            [34, 18, 18, 18, 18, 18, 22, 41, 75, 86, 112, 144, 174, 197, 158, 169, 169, 169, 171, 187, 210, 235, 252, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [19, 23, 28, 34, 40, 47, 53, 59, 65, 72, 79, 87, 95, 102, 110, 116, 125, 137, 146, 155, 164, 172, 181, 190, 198, 207, 216, 224, 233, 242, 250, 255],
        ],
        [
            [30, 13, 13, 13, 13, 13, 28, 67, 140, 120, 122, 142, 172, 196, 156, 168, 168, 168, 170, 185, 209, 234, 252, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [22, 30, 40, 50, 61, 72, 82, 91, 100, 109, 115, 120, 122, 122, 122, 122, 126, 135, 144, 153, 162, 171, 179, 188, 197, 206, 215, 224, 233, 241, 250, 255],
        ],
        [
            [30, 13, 13, 13, 13, 15, 45, 105, 189, 122, 122, 142, 172, 196, 156, 168, 168, 168, 170, 185, 209, 234, 252, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [34, 47, 60, 73, 86, 98, 108, 116, 121, 122, 122, 122, 122, 122, 122, 122, 126, 135, 144, 153, 162, 171, 179, 188, 197, 206, 215, 224, 233, 241, 250, 255],
        ],
    ],
];

/// How dark (of 255) the ground is with each cover, and the cover for each darkness: of one within the picture and of one in its band.
struct Dark {
    of: [u8; 256],
    cover: [u8; 256],
}
static DARK: LazyLock<[[[Dark; 2]; 4]; 2]> = LazyLock::new(|| {
    BRIGHT.map(|all| all.map(|with| {
        with.map(|bright| {
            let of = std::array::from_fn(|cover| {
                let red = cover as f32 * 31.0 / 255.0;
                let (at, part) = ((red as usize).min(30), red - (red as usize).min(30) as f32);
                255 - (f32::from(bright[at]) * (1.0 - part) + f32::from(bright[at + 1]) * part).round() as u8
            });
            // The most cover that is as dark.
            let cover = std::array::from_fn(|dark| (0..=255u8).rev().find(|c| usize::from(of[usize::from(*c)]) >= dark).unwrap_or(0));
            Dark { of, cover }
        })
    }))
});

/// How finely the cross-section of a lane is known (m), and how many steps are to its side.
const FINE: f32 = 0.02;
const STEPS: usize = (REACH / FINE) as usize + 1;

/// The streets about as far as the game knows them.
pub(super) struct Streets {
    pub(super) pieces: Vec<Piece>,
    pub(super) reach: Reach,
}

impl Streets {
    /// For the log.
    pub(super) fn says(&self, cam: [f32; 2]) -> String {
        format!("{} pieces of lanes, known for {:.0} m from the camera ({})", self.pieces.len(), self.reach.about(cam), self.reach.says())
    }
}

/// The place of a point or a cell of two, by how far it is from the picture's middle (in sides), and the other way round.
fn out_of(a: f32) -> f32 {
    let t = (a - INNER) * BAND as f32;
    if t <= 0.0 { a } else { INNER + 0.5 * t / (1.0 - t).max(1.0e-4) }
}
fn into(out: f32) -> f32 {
    let x = out - INNER;
    if x <= 0.0 { out } else { INNER + x / (x + 0.5) / BAND as f32 }
}
/// By how much more of the ground a point there is for than one within.
fn more(a: f32) -> f32 {
    let t = (a - INNER) * BAND as f32;
    if t <= 0.0 { 1.0 } else { 0.5 * BAND as f32 / (1.0 - t).max(1.0e-2).powi(2) }
}

/// What the outer part of a large picture shows of the streets, on its north, south, west and east side: how dark the ground is, of 255, by points from
/// within outwards and in each by cells of two points along the side; and in blocks how high it lies.
pub(super) struct Beyond {
    side: usize,
    deep: usize,
    /// Which of [`DARK`] it goes by.
    by: &'static [Dark; 2],
    dark: [Vec<u8>; 4],
    height: [Vec<u16>; 4],
}

impl Beyond {
    /// `mid`: the picture's middle; `known`: how far from it streets are shown (m); `strength`: which of its choices the snow's is.
    pub(super) fn of(side: usize, mid: [f32; 2], streets: Option<&Streets>, known: f32, left: &Left, strength: usize) -> Beyond {
        let (band, zone) = (side / BAND, side / 4 / ZONE * 4);
        let deep = band + zone;
        let by = &DARK[usize::from(left.slush())][strength.min(BRIGHT[0].len() - 1)];
        let mut to = Beyond { side, deep, by, dark: std::array::from_fn(|_| vec![0; deep * (side / 2)]), height: std::array::from_fn(|_| vec![0; deep / 4 * (side / 4)]) };
        let Some(streets) = streets else { return to };
        // For each kind of road how much of the snow's light is missing from the middle of a lane to so far beside it, summed up.
        let dark = ruts::darker::<STEPS>(left, FINE, |cover| f32::from(by[0].of[usize::from(cover)]) / 255.0);
        let sums: Vec<[f32; STEPS + 1]> = dark.iter().map(|d| {
            let mut sum = 0.0;
            std::array::from_fn(|i| if i == 0 { 0.0 } else { sum += d[i - 1] * FINE; sum })
        }).collect();
        debug_assert!(sums.len() == PEOPLE && PEOPLE < KINDS);
        let own = Strip::new(side, band, deep);
        // For lanes that go more to the east or west, and for the others.
        let mut dots = [0; 2].map(|_| vec![0.0f32; deep * (side / 2)]);
        let mut heights = vec![[0.0f32; 2]; deep / 4 * (side / 4)];
        for k in 0..4 {
            dots.iter_mut().for_each(|d| d.fill(0.0));
            heights.fill([0.0; 2]);
            for p in streets.pieces.iter().filter(|p| sums[usize::from(p.kind) % PEOPLE][STEPS] > 0.0) {
                let ends = p.ends.map(|e| {
                    let (east, south) = (e[0] - mid[0], mid[1] - e[1]);
                    let [out, along] = [[-south, east], [south, east], [-east, south], [east, south]][k];
                    [out, along, e[2]]
                });
                own.draw(&mut dots, &mut heights, ends, &sums[usize::from(p.kind) % PEOPLE], known, k < 2);
            }
            for (to, (a, b)) in to.dark[k].iter_mut().zip(dots[0].iter().zip(&dots[1])) {
                *to = ((1.0 - (1.0 - a.min(MOST)) * (1.0 - b.min(MOST))) * 255.0) as u8;
            }
            for (to, [z, much]) in to.height[k].iter_mut().zip(&heights) {
                *to = if *much > 0.0 { height_key(z / much, 0) as u16 } else { 0 };
            }
        }
        to
    }

    /// In which side's part a block is, how far out and how far along; the corners are of the north and the south side.
    fn place(&self, bx: usize, by: usize) -> Option<(usize, usize, usize)> {
        let (row, deep) = (self.side / 4, self.deep / 4);
        let out = |b: usize| if b < deep { Some((0, deep - 1 - b)) } else { b.checked_sub(row - deep).map(|out| (1, out)) };
        out(by).map(|(k, i)| (k, i, bx)).or_else(|| out(bx).map(|(k, i)| (k + 2, i, by)))
    }

    /// How dark a point of a block is.
    fn dark_at(&self, (k, out, along): (usize, usize, usize), i: usize) -> u8 {
        let (x, y) = (i % 4, i / 4);
        let (across, on) = if k < 2 { (y, x) } else { (x, y) };
        let across = if k % 2 == 0 { 3 - across } else { across };
        self.dark[k][(out * 4 + across) * (self.side / 2) + along * 2 + on / 2]
    }

    /// Whether a block says something of what lies beyond.
    pub(super) fn is_band(side: usize, bx: usize, by: usize) -> bool {
        let (row, band) = (side / 4, side / BAND / 4);
        [bx, by].iter().any(|b| *b < band || *b >= row - band)
    }

    /// Whether a block is where all but the streets ends, or beyond that.
    pub(super) fn is_outer(side: usize, bx: usize, by: usize) -> bool {
        let (row, deep) = (side / 4, side / BAND / 4 + side / 4 / ZONE);
        [bx, by].iter().any(|b| *b < deep || *b >= row - deep)
    }

    /// All of those.
    pub(super) fn outer(side: usize) -> impl Iterator<Item = (usize, usize)> {
        let (row, deep) = (side / 4, side / BAND / 4 + side / 4 / ZONE);
        (0..row).flat_map(move |by| {
            let all = by < deep || by >= row - deep;
            (0..if all { row } else { deep }).chain(if all { row } else { row - deep }..row).map(move |bx| (bx, by))
        })
    }

    /// Such a block of the band.
    pub(super) fn block(&self, bx: usize, by: usize) -> u64 {
        let Some(at) = self.place(bx, by) else { return WHITE };
        let points: [u8; 16] = std::array::from_fn(|i| self.by[1].cover[usize::from(self.dark_at(at, i))].max(DARKEST));
        let key = |bx: usize, by: usize| self.place(bx, by).map_or(0, |(k, out, along)| self.height[k][out * (self.side / 4) + along]);
        // One beside a street has its height, too: without any the pass takes what reaches into it from there for the shade of a groove.
        let beside = || (0..9).map(|i| (bx + i % 3, by + i / 3)).filter(|(x, y)| (1..=self.side / 4).contains(x) && (1..=self.side / 4).contains(y)).map(|(x, y)| key(x - 1, y - 1)).max();
        let key = Some(key(bx, by)).filter(|k| *k != 0).or_else(beside).unwrap_or(0);
        if key == 0 { WHITE } else { pack(points, green(u64::from(key))) }
    }

    /// The points of a block before the band: towards that all but the streets thins out. `shade`: they say the shade of grooves alone.
    pub(super) fn blend(&self, bx: usize, by: usize, points: &mut [u8; 16], shade: bool) {
        let Some(at) = self.place(bx, by) else { return };
        let (band, zone, dark) = ((self.side / BAND) as f32, (self.deep - self.side / BAND) as f32, &self.by[0]);
        let part = |b: usize| {
            let on = 1.0 - ((b.min(self.side - 1 - b) as f32 + 0.5 - band) / zone).clamp(0.0, 1.0);
            on * on * (3.0 - 2.0 * on)
        };
        for (i, p) in points.iter_mut().enumerate().filter(|(_, p)| **p < 255) {
            let street = (f32::from(self.dark_at(at, i)) / STREET).min(1.0);
            let left = 1.0 - part(bx * 4 + i % 4).max(part(by * 4 + i / 4)) * (1.0 - street);
            if shade {
                *p = 255 - (f32::from(255 - *p) * left) as u8;
            } else if left < 1.0 {
                *p = dark.cover[(f32::from(dark.of[usize::from(*p)]) * left) as usize];
            }
        }
    }
}

/// The places of one side's points: by how far out they are (m) and what ground each is for (half as wide), and the same along the side.
struct Strip {
    side: usize,
    band: usize,
    deep: usize,
    out: Vec<[f32; 2]>,
    along: Vec<[f32; 2]>,
}

impl Strip {
    fn new(side: usize, band: usize, deep: usize) -> Strip {
        let whole = side as f32 * STEP;
        let zone = (deep - band) as f32;
        let out = (0..deep).map(|i| {
            let a = (side / 2 - deep + i) as f32 + 0.5;
            let wide = more(a / side as f32).max(more(INNER + 1.0e-4) * ((i as f32 + 0.5) / zone).min(1.0));
            [out_of(a / side as f32) * whole, wide * STEP * WIDE]
        });
        let along = (0..side / 2).map(|j| {
            let a = (j * 2 + 1) as f32 / side as f32 - 0.5;
            [out_of(a.abs()).copysign(a) * whole, more(a.abs()) * STEP * 2.0 * WIDE]
        });
        Strip { side, band, deep, out: out.collect(), along: along.collect() }
    }

    /// Adds what a piece of a lane takes of the light. `sums`: how much is missing from its middle to so far beside it; `corners`: this side has them.
    fn draw(&self, dots: &mut [Vec<f32>; 2], heights: &mut [[f32; 2]], [a, b]: [[f32; 3]; 2], sums: &[f32; STEPS + 1], known: f32, corners: bool) {
        let whole = self.side as f32 * STEP;
        let least = |out: f32| (out * LEAST[1]).max(LEAST[0]);
        // The rows it reaches.
        let row = |out: f32| into(out.max(0.0) / whole) * self.side as f32 - (self.side / 2 - self.deep) as f32 - 0.5;
        let beside = REACH + least(a[0].max(b[0]));
        let [first, last] = [row(a[0].min(b[0]) - beside) - 1.0, row(a[0].max(b[0]) + beside) + 1.0];
        if last < 0.0 || a[0].min(b[0]) > known {
            return;
        }
        let long = (b[0] - a[0]).hypot(b[1] - a[1]).max(0.01);
        let way = [(b[0] - a[0]) / long, (b[1] - a[1]) / long];
        let (cells, half, whose) = (self.side / 2, self.band / 2, usize::from(way[0].abs() > way[1].abs()));
        let up_to = |off: f32| sums[((off.abs() / FINE + 0.5) as usize).min(STEPS)].copysign(off);
        let rises = (b[2] - a[2]) / long;
        // `part`: of the ground of a point, on this much of the lane's way and across it, as much as is one of 1 m x 1 m.
        let mut put = |i: usize, j: usize, along: f32, [on, beside]: [f32; 2], part: f32| {
            let (x, y) = (self.out[i][0] - a[0], along - a[1]);
            let (s, d) = (x * way[0] + y * way[1], x * way[1] - y * way[0]);
            let dark = ((s + on).min(long) - (s - on).max(0.0)).max(0.0) * (up_to(d + beside) - up_to(d - beside)) * part;
            if dark > 0.0 {
                let z = a[2] + rises * s.clamp(0.0, long);
                let [sum, much] = &mut heights[i / 4 * (self.side / 4) + j / 2];
                if (z - OVER) * *much > *sum {
                    // It lies over what is there.
                    (*sum, *much) = (0.0, 0.0);
                    (0..8).for_each(|n| dots[n / 4][(i / 4 * 4 + n % 4) * cells + j / 2 * 2..][..2].fill(0.0));
                }
                (*sum, *much) = (*sum + z * dark, *much + dark);
                dots[whose][i * cells + j] += dark;
            }
        };
        for i in (first.max(0.0) as usize)..=(last.max(0.0) as usize).min(self.deep - 1) {
            let [out, wide] = self.out[i];
            let least = least(out);
            let ends = |far: f32| ((known - far) / ENDS).clamp(0.0, 1.0);
            // On how much of the lane's way and across it the ground of a point is, this wide outwards and that wide along the side.
            let spread = |wide: f32, along: f32| [(way[0] * wide).hypot(way[1] * along), (way[1] * wide).hypot(way[0] * along)];
            let wide = wide.max(least);
            let [on, beside] = spread(wide, least);
            let of = |[on, beside]: [f32; 2], ends: f32| ends / (on * beside * 4.0);
            // Where both the lane and its ends are near enough.
            let x = out - a[0];
            let mut to = [f32::MIN, f32::MAX];
            let mut within = |at: f32, by: f32, lo: f32, hi: f32| {
                // lo <= at + y * by <= hi
                if by.abs() > 1.0e-4 {
                    let [p, q] = [(lo - at) / by, (hi - at) / by];
                    to = [to[0].max(p.min(q)), to[1].min(p.max(q))];
                } else if !(lo..=hi).contains(&at) {
                    to = [0.0, -1.0];
                }
            };
            within(x * way[1], -way[0], -REACH - beside, REACH + beside);
            within(x * way[0], way[1], -on, long + on);
            let ends_here = ends(out);
            if to[0] <= to[1] && ends_here > 0.0 {
                let cell = |y: f32| (y + a[1]) / (STEP * 2.0) + (cells / 2) as f32 - 0.5;
                let ends_at = if corners { [half, cells - half] } else { [self.deep / 2, cells - self.deep / 2] };
                let (from, till) = (cell(to[0]).ceil().max(ends_at[0] as f32) as usize, cell(to[1]).floor().min(ends_at[1] as f32 - 1.0));
                for j in from..(till + 1.0).max(0.0) as usize {
                    put(i, j, self.along[j][0], [on, beside], of([on, beside], ends_here));
                }
            }
            if corners {
                let reach = [a[1].min(b[1]), a[1].max(b[1])];
                for j in (0..half).chain(cells - half..cells) {
                    let [along, broad] = self.along[j];
                    let far = REACH + broad.max(least) + least;
                    if along + far > reach[0] && along - far < reach[1] {
                        let spread = spread(wide, broad.max(least));
                        put(i, j, along, spread, of(spread, ends(out.max(along.abs()))));
                    }
                }
            }
        }
    }
}

/// How far streets are shown from the middle of the next picture (m), after so far in the last one.
pub(super) fn known(streets: Option<&Streets>, mid: [f32; 2], last: Option<f32>) -> f32 {
    let all = streets.map_or(0.0, |s| s.reach.about(mid));
    last.map_or(all, |last| all.min(last + COMES))
}

#[cfg(test)]
mod tests {
    use super::super::roads::{Network, Road};
    use super::super::ruts::made::left_at;
    use super::*;

    const SIDE: usize = 2048;
    const WHOLE: f32 = SIDE as f32 * STEP;

    /// Snow that is worn everywhere alike is as bright in the large picture as in the small one, whatever is left of it and however dirty it is: what the pass gives back
    /// for the reds 13 to 23 of that one, as a part of all of the snow, seen by the same angle and as large. (Of thin snow by the mean of the two reds it goes to and fro between.)
    #[test]
    fn worn_snow_is_as_bright_as_near_by() {
        let near = [
            (0, [0.20, 0.30, 0.42, 0.56, 0.71, 0.85, 0.95, 0.99, 1.00, 1.00, 1.00]),
            (3, [0.19, 0.28, 0.40, 0.52, 0.65, 0.78, 0.86, 0.90, 0.91, 0.91, 0.91]),
            (6, [0.18, 0.27, 0.37, 0.47, 0.59, 0.69, 0.76, 0.79, 0.80, 0.80, 0.80]),
            (9, [0.17, 0.25, 0.34, 0.43, 0.52, 0.60, 0.66, 0.69, 0.69, 0.69, 0.69]),
            (12, [0.16, 0.23, 0.31, 0.38, 0.45, 0.52, 0.56, 0.58, 0.59, 0.59, 0.59]),
            (15, [0.15, 0.21, 0.27, 0.33, 0.39, 0.43, 0.46, 0.47, 0.48, 0.48, 0.48]),
        ];
        for (dirt, all) in near {
            for (i, near) in all.into_iter().enumerate() {
                let cover = ((i as u32 + 13) * 255 / 31) as u8;
                let ([cover, press], thin) = ruts::from_far([cover, 255, dirt]);
                let far = 1.0 - f32::from(DARK[1][2][0].of[usize::from(super::super::afar(press, u16::MAX, cover, thin))]) / 255.0;
                assert!((near - far).abs() < 0.1, "red {} dirt {dirt}: {near} near by, {far} far off", i + 13);
            }
        }
    }

    /// A road with so many lanes there and back and so much traffic, in ten parts.
    fn road(from: [f32; 3], to: [f32; 3], lanes: [u8; 2], traffic: u8) -> Vec<Road> {
        let on = |i: usize| [0, 1, 2].map(|k| from[k] + (to[k] - from[k]) * i as f32 / 10.0);
        let part = |i: usize| {
            let mut r = Road::made(on(i), on(i + 1), lanes);
            // Each goes on in the next one.
            let first = (from[0].to_bits() ^ from[1].to_bits().rotate_left(7) ^ from[2].to_bits().rotate_left(13)).wrapping_mul(0x9E37_79B9);
            (r.busy, r.ends) = ([traffic; 2], [first + i as u32, first + i as u32 + 1]);
            r
        };
        (0..10).map(part).collect()
    }

    /// The streets of these roads, known all about.
    fn streets(roads: &[Road]) -> Streets {
        Streets { pieces: ruts::from_afar(&Network::made(roads)), reach: Reach::all([0.0; 2]) }
    }

    /// How dark it is at a place, as the band has it, and how high.
    fn at(b: &Beyond, x: f32, y: f32) -> (f32, u16) {
        let point = |v: f32| ((into(v.abs() / WHOLE).copysign(v) + 0.5) * SIDE as f32) as usize;
        let (x, y) = (point(x), point(-y));
        let place = b.place(x / 4, y / 4).unwrap();
        (f32::from(b.dark_at(place, y % 4 * 4 + x % 4)) / 255.0, b.height[place.0][place.1 * (SIDE / 4) + place.2])
    }

    #[test]
    fn a_place_beyond_is_found_again() {
        for a in (0..500).map(|i| i as f32 / 1000.0) {
            assert!((into(out_of(a)) - a).abs() < 1.0e-5, "{a}");
        }
        assert!(out_of(0.4999) > 100.0 && out_of(INNER + 0.5 / BAND as f32) == INNER + 0.5);
        // The blocks of the outer part, each once.
        let outer: Vec<_> = Beyond::outer(SIDE).collect();
        let row = SIDE / 4;
        let is: Vec<_> = (0..row * row).map(|i| (i % row, i / row)).filter(|(x, y)| Beyond::is_outer(SIDE, *x, *y)).collect();
        assert_eq!(outer, is);
    }

    /// As much of the light is missing over a street far off as over one near, wherever it goes, and none beside it.
    #[test]
    fn streets_far_off_are_as_dark_as_they_are() {
        let noon = left_at(12.0, [0.0; 2], 0.0);
        let dark = ruts::darker::<STEPS>(&noon, FINE, |c| f32::from(DARK[1][2][0].of[usize::from(c)]) / 255.0);
        let its: f32 = dark[10].iter().sum::<f32>() * FINE * 2.0;
        assert!((1.5..2.8).contains(&its), "{its}");
        let along = || road([-500.0, 40.0, 5.0], [500.0, 40.0, 5.0], [1, 0], 10);
        for (r, over) in [(along(), false), (road([40.0, -500.0, 5.0], [40.0, 500.0, 5.0], [1, 0], 10), true)] {
            let middle = 40.0 + r[0].middles().next().unwrap() * if over { 1.0 } else { -1.0 };
            let b = Beyond::of(SIDE, [0.0; 2], Some(&streets(&r)), 1000.0, &noon, 2);
            for on in [-440.0, -300.0, -140.0, 140.0, 300.0, 440.0] {
                let seen = |by: f32| if over { at(&b, middle + by, on) } else { at(&b, on, middle + by) };
                let sum: f32 = (-400..400).map(|i| seen(i as f32 * 0.05).0 * 0.05).sum();
                assert!((-0.12..0.05).contains(&(sum / its - 1.0)), "{on}: {sum} for {its}");
                assert!(seen(0.0).0 > 0.1 && seen(9.0).0 == 0.0 && seen(-9.0).0 == 0.0 && u64::from(seen(0.0).1) == height_key(5.0, 0) & 0xFFFF);
            }
        }
        // Not where nobody knows of it.
        let b = Beyond::of(SIDE, [0.0; 2], Some(&streets(&along())), 400.0, &noon, 2);
        let seen = |on: f32| (-30..30).map(|i| at(&b, on, 40.0 + i as f32 * 0.1).0).fold(0.0, f32::max);
        assert!(seen(260.0) > 0.1 && seen(350.0) < seen(260.0) && seen(420.0) == 0.0, "{} {}", seen(260.0), seen(350.0));
    }

    /// Of two over each other the upper one is there; and one that crosses another does not take what that has left.
    #[test]
    fn streets_cross_as_they_are() {
        let noon = left_at(12.0, [0.0; 2], 0.0);
        let low = || road([-500.0, 0.0, 5.0], [500.0, 0.0, 5.0], [2, 2], 12);
        let across = |z: f32| road([300.0, -500.0, z], [300.0, 500.0, z], [2, 2], 12);
        let b = Beyond::of(SIDE, [0.0; 2], Some(&streets(&[across(13.0), low()].concat())), 1000.0, &noon, 2);
        // (Along a rut of the first one.)
        let rut = -low()[0].middles().next().unwrap() - 0.77;
        assert_eq!([at(&b, 300.0, rut).1, at(&b, 340.0, rut).1].map(u64::from), [13.0, 5.0].map(|z| height_key(z, 0) & 0xFFFF));
        assert!((at(&b, 300.0, rut).0 - at(&b, 300.0, 60.0).0).abs() < 0.05);
        let b = Beyond::of(SIDE, [0.0; 2], Some(&streets(&[across(5.0), low()].concat())), 1000.0, &noon, 2);
        let [one, other, both] = [at(&b, 340.0, rut), at(&b, 300.0, 60.0), at(&b, 300.0, rut)].map(|a| a.0);
        assert!(one > 0.2 && other > 0.2 && (both - (1.0 - (1.0 - one) * (1.0 - other))).abs() < 0.05, "{one} {other} {both}");
    }

    /// What is as dark in the band as within has the cover for that, and what is beside a street has its height.
    #[test]
    fn the_band_says_brightness() {
        for with in DARK.iter().flatten() {
            assert!(with[1].of.is_sorted_by(|a, b| a >= b) && with[1].cover[0] == 255);
            for dark in 40..150 {
                let cover = with[1].cover[dark];
                assert!(cover <= DARKEST || usize::from(with[1].of[usize::from(cover)]).abs_diff(dark) <= 6, "{dark}: {cover}");
            }
        }
        let its = streets(&road([300.0, -500.0, 5.0], [300.0, 500.0, 5.0], [1, 1], 10));
        let b = Beyond::of(SIDE, [0.0; 2], Some(&its), 1000.0, &left_at(12.0, [0.0; 2], 0.0), 2);
        let row: Vec<u64> = (SIDE / 4 - SIDE / BAND / 4..SIDE / 4).map(|x| b.block(x, SIDE / 8)).collect();
        let first = row.iter().position(|b| *b != WHITE).unwrap();
        let key = green(height_key(5.0, 0) & 0xFFFF);
        assert!(row[first..].iter().take_while(|b| **b != WHITE).count() >= 3 && row[first] == pack([255; 16], key) && row[first + 1] >> 5 & 63 == key);
        // Nothing without streets.
        let none = Beyond::of(SIDE, [0.0; 2], None, 0.0, &left_at(12.0, [0.0; 2], 0.0), 2);
        assert!(Beyond::outer(SIDE).filter(|(x, y)| Beyond::is_band(SIDE, *x, *y)).all(|(x, y)| none.block(x, y) == WHITE));
    }

    /// What is known anew comes into sight little by little.
    #[test]
    fn far_streets_come_little_by_little() {
        let all = streets(&[]);
        assert_eq!((known(Some(&all), [0.0; 2], None), known(None, [0.0; 2], Some(700.0))), (1024.0, 0.0));
        assert_eq!((known(Some(&all), [0.0; 2], Some(500.0)), known(Some(&all), [600.0, 0.0], Some(1000.0))), (500.0 + COMES, 936.0));
    }
}
