//! What the pictures are drawn with: lines and shapes as coverage of pixels, a blur for their light, and colours laid over
//! each other.

use ttf_parser::OutlineBuilder;

/// Red, green and blue times alpha, and alpha, all from 0 to 1.
pub(super) type Pixel = [f32; 4];

pub(super) struct Bitmap {
    pub(super) wide: usize,
    pub(super) high: usize,
    pub(super) pixels: Vec<Pixel>,
}

/// How much of each pixel is covered, from 0 to 1.
pub(super) struct Cover {
    wide: usize,
    at: Vec<f32>,
}

/// Straight lines from one point to another.
pub(super) type Lines = Vec<[f32; 4]>;

impl Bitmap {
    pub(super) fn new(wide: usize, high: usize) -> Self {
        Self { wide, high, pixels: vec![[0.0; 4]; wide * high] }
    }

    /// Lays a colour over what is there, as strong as `cover` says.
    pub(super) fn lay(&mut self, cover: &Cover, rgb: u32) {
        let [r, g, b] = [16, 8, 0].map(|at| (rgb >> at & 0xFF) as f32 / 255.0);
        for (under, &a) in self.pixels.iter_mut().zip(&cover.at).filter(|(_, a)| **a > 0.0) {
            *under = std::array::from_fn(|i| [r, g, b, 1.0][i] * a + under[i] * (1.0 - a));
        }
    }

    /// The part of it that begins at this pixel.
    pub(super) fn part(&self, x: usize, y: usize, wide: usize, high: usize) -> Self {
        let rows = self.pixels.chunks_exact(self.wide).skip(y).take(high);
        Self { wide, high, pixels: rows.flat_map(|row| row[x..x + wide].iter().copied()).collect() }
    }

    pub(super) fn mirrored(mut self) -> Self {
        self.pixels.chunks_exact_mut(self.wide).for_each(<[_]>::reverse);
        self
    }
}

impl Cover {
    /// Each pixel by the distance of its middle: `of` gives how far that is inside.
    pub(super) fn by(wide: usize, high: usize, of: impl Fn(f32, f32) -> f32) -> Self {
        let at = (0..wide * high).map(|i| of((i % wide) as f32 + 0.5, (i / wide) as f32 + 0.5).clamp(0.0, 1.0)).collect();
        Self { wide, at }
    }

    /// Lines with round ends and this width.
    pub(super) fn lines(wide: usize, high: usize, lines: &[[f32; 4]], width: f32) -> Self {
        let mut at = vec![0.0f32; wide * high];
        let reach = width / 2.0 + 0.5;
        // One thinner than a pixel covers no more of it than its width.
        let most = width.min(1.0);
        for &[x0, y0, x1, y1] in lines {
            let range = |a: f32, b: f32, end: usize| ((a.min(b) - reach).floor().max(0.0) as usize)..((a.max(b) + reach).ceil().max(0.0) as usize).min(end);
            let (dx, dy) = (x1 - x0, y1 - y0);
            let long = (dx * dx + dy * dy).max(1e-6);
            for y in range(y0, y1, high) {
                for x in range(x0, x1, wide) {
                    let (px, py) = (x as f32 + 0.5 - x0, y as f32 + 0.5 - y0);
                    let on = ((px * dx + py * dy) / long).clamp(0.0, 1.0);
                    let one = &mut at[y * wide + x];
                    *one = one.max((reach - (px - on * dx).hypot(py - on * dy)).clamp(0.0, most));
                }
            }
        }
        Self { wide, at }
    }

    /// What outlines wind around, each for itself.
    pub(super) fn shapes(wide: usize, high: usize, shapes: &[Lines]) -> Self {
        let mut at = vec![0.0f32; wide * high];
        shapes.iter().for_each(|lines| fill(lines, &mut at, wide));
        Self { wide, at }
    }

    pub(super) fn times(mut self, by: f32) -> Self {
        self.at.iter_mut().for_each(|a| *a *= by);
        self
    }

    /// Both together, pixel by pixel.
    pub(super) fn with(&self, other: &Self, how: impl Fn(f32, f32) -> f32) -> Self {
        Self { wide: self.wide, at: self.at.iter().zip(&other.at).map(|(&a, &b)| how(a, b)).collect() }
    }

    /// One laid over the other.
    pub(super) fn over(&self, other: &Self) -> Self {
        self.with(other, |a, b| a + b * (1.0 - a))
    }

    /// Blurred with this standard deviation (in pixels): the mean of a row of pixels, whose two ends count in part, taken
    /// three times along both sides. It reaches [`reach`] pixels far.
    pub(super) fn blurred(&self, sigma: f32) -> Self {
        let once = |from: &Self| {
            let (wide, high) = (from.wide, from.at.len() / from.wide);
            let mut rows = from.at.clone();
            rows.chunks_exact_mut(wide).for_each(|row| (0..3).for_each(|_| smooth(row, sigma)));
            // Turned over its diagonal, so that the other side is the next.
            Self { wide: high, at: (0..wide * high).map(|i| rows[i % high * wide + i / high]).collect() }
        };
        once(&once(self))
    }
}

/// The pixels on either side of one that count in full for its mean, and how much of the ones behind them does.
fn box_of(sigma: f32) -> (usize, f32) {
    let part = sigma * sigma / 3.0;
    let n = (((12.0 * part + 1.0).sqrt() - 1.0) / 2.0).floor();
    let next = (n + 1.0) * (n + 1.0);
    (n as usize, (2.0 * n + 1.0) * (3.0 * part - n * (n + 1.0)) / (6.0 * (next - part)))
}

/// How far a blur with this standard deviation reaches, in pixels.
pub(super) fn reach(sigma: f32) -> usize {
    3 * (box_of(sigma).0 + 1)
}

fn smooth(row: &mut [f32], sigma: f32) {
    let (n, end) = box_of(sigma);
    let whole = f64::from(2.0 * n as f32 + 1.0 + 2.0 * end);
    let mut sums = Vec::with_capacity(row.len() + 1);
    sums.push(0.0f64);
    row.iter().for_each(|&v| sums.push(sums[sums.len() - 1] + f64::from(v)));
    let at = |i: isize| sums[i.clamp(0, row.len() as isize) as usize];
    let one = |i: isize| at(i + 1) - at(i);
    let (n, end) = (n as isize, f64::from(end));
    let means: Vec<f32> = (0..row.len() as isize).map(|i| ((at(i + n + 1) - at(i - n) + end * (one(i - n - 1) + one(i + n + 1))) / whole) as f32).collect();
    row.copy_from_slice(&means);
}

/// The lines along an arc about a middle, between two angles in degrees (0: to the right, 90: down).
pub(super) fn arc([x, y]: [f32; 2], r: f32, from: f32, to: f32) -> Lines {
    let parts = ((to - from).abs() / 5.0).ceil().max(1.0) as usize;
    let on = |i: usize| {
        let (sin, cos) = (from + (to - from) * i as f32 / parts as f32).to_radians().sin_cos();
        (x + r * cos, y + r * sin)
    };
    (0..parts).map(|i| [on(i).0, on(i).1, on(i + 1).0, on(i + 1).1]).collect()
}

/// The lines from each of these points to the next.
pub(super) fn path(points: &[[f32; 2]]) -> Lines {
    points.windows(2).map(|p| [p[0][0], p[0][1], p[1][0], p[1][1]]).collect()
}

/// The outline of a glyph as straight lines, in pixels.
pub(super) struct Outline {
    pub(super) lines: Lines,
    start: (f32, f32),
    at: (f32, f32),
    /// The glyph's place, and the pixels of one of the font's units.
    x: f32,
    base: f32,
    k: f32,
}

impl Outline {
    pub(super) fn new(x: f32, base: f32, k: f32) -> Self {
        Self { lines: Vec::new(), start: (0.0, 0.0), at: (0.0, 0.0), x, base, k }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A blur keeps the sum of what it spreads, has the standard deviation asked for and ends where [`reach`] says.
    #[test]
    fn a_blur_spreads_as_far_as_asked() {
        for sigma in [0.5f32, 1.3, 2.0, 7.4, 22.0] {
            let n = 2 * reach(sigma) + 1;
            let mut one = Cover { wide: n, at: vec![0.0; n * n] };
            one.at[n * n / 2] = 1.0;
            let out = one.blurred(sigma);
            let sum = out.at.iter().sum::<f32>();
            let spread = |of: &dyn Fn(usize) -> usize| out.at.iter().enumerate().map(|(i, a)| a * (of(i) as f32 - (n / 2) as f32).powi(2)).sum::<f32>().sqrt();
            assert!((sum - 1.0).abs() < 1e-3, "{sigma}: {sum}");
            assert!([spread(&|i| i % n), spread(&|i| i / n)].iter().all(|s| (s / sigma - 1.0).abs() < 0.01), "{sigma}");
        }
    }

    #[test]
    fn lines_cover_as_much_as_they_are_wide() {
        for width in [0.6f32, 1.0, 3.0, 7.5] {
            let across = Cover::lines(20, 20, &[[-9.0, 10.2, 29.0, 10.2]], width);
            let sum = (0..20).map(|y| across.at[y * 20 + 10]).sum::<f32>();
            assert!((sum - width).abs() < 0.45, "{width}: {sum}");
        }
        assert!(Cover::lines(8, 8, &[[-50.0, -50.0, -40.0, -40.0]], 3.0).at.iter().all(|&a| a == 0.0));
    }

    #[test]
    fn colours_are_laid_over_each_other() {
        let mut out = Bitmap::new(2, 1);
        let all = Cover::by(2, 1, |x, _| if x < 1.0 { 1.0 } else { 0.5 });
        out.lay(&all, 0xFF0000);
        out.lay(&all.times(0.5), 0x0000FF);
        assert_eq!(out.pixels, [[0.5, 0.0, 0.5, 1.0], [0.375, 0.0, 0.25, 0.625]]);
        assert_eq!(out.part(1, 0, 1, 1).pixels, [[0.375, 0.0, 0.25, 0.625]]);
        assert_eq!(out.mirrored().pixels[0], [0.375, 0.0, 0.25, 0.625]);
    }
}
