//! The ground below something, as a roof, an awning or a bridge: no snow falls there. The mesh the game's pedestrians find their way on ([`super::paths`])
//! says of each of its polygons whether something is over it. By that it is worked out how much of the snow there is at each of the pictures' points
//! ([`roofed`]): all of it where nothing is over it, and from there on in less and less within some 1.6 m, as some of it is blown in. Where such ground ends at a
//! wall there is no edge, and what stands on it, as a pillar or a row of pumps, leaves no snow in its place.

use super::*;

/// How much of the snow is there so far in from where the roof ends (m), as a cover: the pass has all of it from [`WHOLE`] on and none below [`EDGE`]. From where it
/// is [`NOT_DRY`] on the ground is dry, too, more and more up to [`DRY`].
const BY: [[f32; 2]; 5] = [[0.0, 1.0], [0.35, WHOLE], [0.65, EDGE], [0.9, NOT_DRY as f32 / 255.0], [DRY, 0.0]];
const DRY: f32 = 1.6;
/// The edge of the snow lies farther in or out by up to so much (m).
const UNEVEN: f32 = 0.25;
/// Where the mesh has nothing, as along a wall, the ground is taken for what is beside it: up to so far from it (m), and with more and more of the snow there.
const BESIDE: f32 = 1.6;
/// Such a place between two that are below something, no farther from each other than this (m), is below the same.
const BETWEEN: f32 = 4.0;
const _: () = assert!(BESIDE <= BETWEEN * 0.5);
/// Two parts of the ground are on one level if the one is no higher than this over the other (m): nobody could walk between them.
const HEADROOM: f32 = 1.6;

/// Polygons are looked up by squares of so many m: from a place in one all within [`BETWEEN`] of it are in that and those about it.
const SQUARE: f32 = 4.5;
const SQUARES: usize = (DOTS as f32 * STEP / SQUARE) as usize + 3;
/// Half of a block's diagonal (m).
const CORNER: f32 = 2.0 * STEP * std::f32::consts::SQRT_2;

/// Of a block one level that is below something: how high it is, and how much of the snow its points have, in the order of [`Points`]; 0: none, and they are dry.
/// Or none of this for what lies open over such a one.
pub(super) struct Roofed {
    pub(super) z: f32,
    pub(super) kept: Option<Points>,
}

/// One side of a polygon: where it begins, how far it goes from there, and 1 over the square of how long it is.
struct Side {
    a: [f32; 2],
    d: [f32; 2],
    over: f32,
}

/// A polygon of the mesh.
struct Ground {
    below: bool,
    sides: Vec<Side>,
    least: [f32; 2],
    most: [f32; 2],
    /// How high it is where its first side begins, and how much higher it gets for each m, east and north.
    z: f32,
    slope: [f32; 2],
}

impl Ground {
    fn new(corners: &[[f32; 3]], below: bool) -> Option<Ground> {
        let flat: Vec<[f32; 2]> = corners.iter().map(|c| [c[0], c[1]]).collect();
        // It is flat: how high it is goes by three of its corners that are not in a line.
        let k = (1..corners.len().max(2) - 1).max_by(|i, k| area(&flat, *i).total_cmp(&area(&flat, *k)))?;
        if area(&flat, k) < 1e-3 {
            return None;
        }
        let [u, v] = [k, k + 1].map(|k| [0, 1, 2].map(|i| corners[k][i] - corners[0][i]));
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let of = |by: fn(f32, f32) -> f32, from: f32| [0, 1].map(|i| flat.iter().fold(from, |all, c| by(all, c[i])));
        let sides = flat.iter().enumerate().map(|(i, a)| {
            let b = flat[(i + 1) % flat.len()];
            let d = [b[0] - a[0], b[1] - a[1]];
            Side { a: *a, d, over: 1.0 / (d[0] * d[0] + d[1] * d[1]).max(1e-9) }
        });
        Some(Ground { below, sides: sides.collect(), least: of(f32::min, f32::MAX), most: of(f32::max, f32::MIN), z: corners[0][2], slope: [-n[0] / n[2], -n[1] / n[2]] })
    }

    fn high(&self, p: [f32; 2]) -> f32 {
        let a = self.sides[0].a;
        self.z + self.slope[0] * (p[0] - a[0]) + self.slope[1] * (p[1] - a[1])
    }

    /// Whether it may reach within so much of a place (m).
    fn is_near(&self, p: [f32; 2], by: f32) -> bool {
        (0..2).all(|i| p[i] >= self.least[i] - by && p[i] <= self.most[i] + by)
    }

    /// Whether a place is on it: it has no dents, so that is on the same side of all of its own.
    fn holds(&self, p: [f32; 2]) -> bool {
        let (mut left, mut right) = (false, false);
        for s in &self.sides {
            let side = s.d[0] * (p[1] - s.a[1]) - s.d[1] * (p[0] - s.a[0]);
            (left, right) = (left | (side > 0.0), right | (side < 0.0));
        }
        !(left && right)
    }

    /// Its place nearest to another one, and how far that is: 0 if it is on it.
    fn nearest(&self, p: [f32; 2]) -> ([f32; 2], f32) {
        if self.holds(p) {
            return (p, 0.0);
        }
        let mut best = (p, f32::MAX);
        for s in &self.sides {
            let by = [p[0] - s.a[0], p[1] - s.a[1]];
            let t = ((by[0] * s.d[0] + by[1] * s.d[1]) * s.over).clamp(0.0, 1.0);
            let off = (by[0] - s.d[0] * t).powi(2) + (by[1] - s.d[1] * t).powi(2);
            if off < best.1 {
                best = ([s.a[0] + s.d[0] * t, s.a[1] + s.d[1] * t], off);
            }
        }
        (best.0, best.1.sqrt())
    }

    /// How far it is from a place that is not on it along this way (of length 1), if it lies there.
    fn along(&self, p: [f32; 2], way: [f32; 2]) -> Option<f32> {
        let hits = self.sides.iter().filter_map(|&Side { a, d, .. }| {
            let (by, over) = ([a[0] - p[0], a[1] - p[1]], way[0] * d[1] - way[1] * d[0]);
            let (t, s) = ((by[0] * d[1] - by[1] * d[0]) / over, (by[0] * way[1] - by[1] * way[0]) / over);
            (over.abs() > 1e-6 && t >= 0.0 && (-0.001..=1.001).contains(&s)).then_some(t)
        });
        hits.min_by(f32::total_cmp)
    }
}

/// How much of the snow is there so far in, as a point keeps it.
fn cover(far_in: f32) -> u8 {
    let Some([a, b]) = BY.array_windows().find(|[_, b]| far_in < b[0]) else { return 0 };
    ((a[1] + (far_in - a[0]).max(0.0) / (b[0] - a[0]) * (b[1] - a[1])) * 255.0) as u8
}

/// The look of a point ([`Looks`]) with so much of the snow kept off it: where the ground is bare nothing is pressed or dirty.
pub(super) fn below([cover, press, dirt]: [u8; 3], kept: u8) -> [u8; 3] {
    let is = |least: f32| f32::from(kept) >= least * 255.0;
    [cover.min(kept), if is(WHOLE) { press } else { 255 }, if is(EDGE) { dirt } else { 0 }]
}

/// By how much the edge lies farther in at a point (of [`UNEVEN`]): soft lumps, and small ones.
static EDGES: LazyLock<Vec<f32>> = LazyLock::new(|| (0..GRAIN * GRAIN).map(|i| (soft(i, [0.5, 0.45, 0.35], 33) + 0.2 * EDGE_LUMPS[i]).clamp(-1.0, 1.0)).collect());

/// Works out the pattern, which takes a while.
pub(super) fn makes_ready() {
    LazyLock::force(&EDGES);
}

/// A polygon near a block: which one, how far it is, and how high where it is nearest.
struct Near {
    which: u32,
    off: f32,
    z: f32,
}

/// The levels of each block that are below something, and those over them, the uppermost first; by the blocks' places as [`Floor::highs`] has them.
/// `first`: the first of the points, as they are counted from the middle of the map.
pub(super) fn roofed(first: [i64; 2], cells: &[&Cell]) -> HashMap<usize, Vec<Roofed>> {
    let mut out = HashMap::new();
    if !cells.iter().any(|c| c.has_shelter()) {
        return out;
    }
    let from = first.map(|v| (v as f64 * f64::from(STEP)) as f32 - SQUARE);
    let mut all: Vec<Ground> = Vec::new();
    let mut squares: Vec<Vec<u32>> = vec![Vec::new(); SQUARES * SQUARES];
    for (corners, below) in [true, false].into_iter().flat_map(|below| cells.iter().flat_map(move |c| c.ground(below).map(move |g| (g, below)))) {
        let Some(g) = Ground::new(corners, below) else { continue };
        let on = |v: f32, i: usize| ((v - from[i]) / SQUARE).floor();
        let [[x0, x1], [y0, y1]] = [0, 1].map(|i| [on(g.least[i], i), on(g.most[i], i)]);
        let last = SQUARES as f32 - 1.0;
        if x1 < 0.0 || y1 < 0.0 || x0 > last || y0 > last {
            continue;
        }
        let to = |v: f32| v.clamp(0.0, last) as usize;
        for y in to(y0)..=to(y1) {
            squares[y * SQUARES + to(x0)..=y * SQUARES + to(x1)].iter_mut().for_each(|s| s.push(all.len() as u32));
        }
        all.push(g);
    }
    // Of each square all that is in it or in one beside it: what is below something, and if there is any the rest.
    let mut about: HashMap<usize, [Vec<u32>; 2]> = HashMap::new();
    let (mut near, mut levels): (Vec<Near>, Vec<f32>) = Default::default();
    for (by, bx) in (0..ROW).flat_map(|y| (0..ROW).map(move |x| (y, x))) {
        let mid = [0, 1].map(|i| ((first[i] + [bx, by][i] as i64 * 4 + 2) as f64 * f64::from(STEP)) as f32);
        let [x, y] = [0, 1].map(|i| ((mid[i] - from[i]) / SQUARE) as usize);
        let [below, open] = about.entry(y * SQUARES + x).or_insert_with(|| {
            let mut those: Vec<u32> = (0..9).filter_map(|k| squares.get((y + k / 3 - 1) * SQUARES + x + k % 3 - 1)).flatten().copied().collect();
            those.sort_unstable();
            those.dedup();
            let (below, open): (Vec<u32>, Vec<u32>) = those.into_iter().partition(|i| all[*i as usize].below);
            if below.is_empty() { Default::default() } else { [below, open] }
        });
        // No farther from it than the half of what may be between two of these a point is below the same.
        const REACHES: f32 = BETWEEN * 0.5 + CORNER;
        if !below.iter().any(|i| all[*i as usize].is_near(mid, REACHES)) {
            continue;
        }
        near.clear();
        for &which in below.iter().chain(open.iter()) {
            let g = &all[which as usize];
            if g.is_near(mid, BETWEEN + CORNER) {
                let (at, off) = g.nearest(mid);
                near.extend((off <= BETWEEN + CORNER).then(|| Near { which, off, z: g.high(at) }));
            }
        }
        levels.clear();
        near.sort_by(|a, b| a.off.total_cmp(&b.off));
        for n in near.iter().filter(|n| all[n.which as usize].below && n.off < REACHES) {
            if levels.iter().all(|z| (z - n.z).abs() > HEADROOM) {
                levels.push(n.z);
            }
        }
        if levels.is_empty() {
            continue;
        }
        let mut here: Vec<Roofed> = Vec::new();
        for &z in &levels {
            let over = |n: &&Near, by: std::ops::RangeInclusive<f32>| !all[n.which as usize].below && n.off <= CORNER && by.contains(&(n.z - z));
            // Of what is over it by less than the pictures tell apart that is seen.
            if near.iter().any(|n| over(&n, HEADROOM..=LEVELS)) {
                continue;
            }
            let mut on_it = About::of(&all, near.iter().filter(|n| (n.z - z).abs() <= HEADROOM));
            on_it.lower.extend(near.iter().filter(|n| over(n, f32::MIN..=-HEADROOM)).map(|n| &all[n.which as usize]));
            let kept: Points = std::array::from_fn(|k| on_it.point([first[0] + (bx * 4 + k % 4) as i64, first[1] + (by * 4 + k / 4) as i64]));
            if kept == [255; 16] {
                continue;
            }
            here.push(Roofed { z, kept: Some(kept) });
            for n in near.iter().filter(|n| over(n, LEVELS..=f32::MAX)) {
                if here.iter().all(|h| (h.z - n.z).abs() > LEVELS) {
                    here.push(Roofed { z: n.z, kept: None });
                }
            }
        }
        if !here.is_empty() {
            here.sort_by(|a, b| b.z.total_cmp(&a.z));
            out.insert(by * ROW + bx, here);
        }
    }
    out
}

/// The polygons about a block that are on one level.
#[derive(Default)]
struct About<'a> {
    all: Vec<&'a Ground>,
    /// Of those the open ones that are near enough to count, and those below something that may be in the block or are not far from it.
    open: Vec<&'a Ground>,
    in_it: Vec<&'a Ground>,
    beside: Vec<&'a Ground>,
    /// What lies open below that level in the block.
    lower: Vec<&'a Ground>,
}

impl<'a> About<'a> {
    fn of<'b>(all: &'a [Ground], near: impl Iterator<Item = &'b Near>) -> About<'a> {
        let mut level = About::default();
        for (n, g) in near.map(|n| (n, &all[n.which as usize])) {
            level.all.push(g);
            if !g.below {
                level.open.extend((n.off <= DRY + UNEVEN + CORNER).then_some(g));
            } else {
                level.in_it.extend((n.off <= CORNER).then_some(g));
                level.beside.push(g);
            }
        }
        level
    }

    /// How much of the snow a point of the block has.
    fn point(&self, dot: [i64; 2]) -> u8 {
        let p = dot.map(|v| ((v as f64 + 0.5) * f64::from(STEP)) as f32);
        let open = self.open.iter().map(|g| g.nearest(p).1).fold(f32::MAX, f32::min);
        let far_in = if self.in_it.iter().any(|g| g.holds(p)) {
            open
        } else if self.lower.iter().any(|g| g.holds(p)) {
            return 255; // the level ends there, and the ground below it has its snow
        } else {
            let own = self.beside.iter().map(|g| g.nearest(p)).fold((p, f32::MAX), |a, b| if b.1 < a.1 { b } else { a });
            if open > 0.0 && self.is_between(p, own.0) { open } else { open.min(BESIDE - own.1) }
        };
        if far_in <= 0.0 {
            return 255;
        }
        if far_in >= DRY + UNEVEN {
            return 0;
        }
        let [x, y] = dot.map(|v| v.rem_euclid(GRAIN as i64) as usize);
        let kept = cover(far_in + UNEVEN * EDGES[y * GRAIN + x]);
        // (There are only two steps from wet to dry: single points have the one or the other.)
        if kept < NOT_DRY { (f32::from(kept) + chance(x as u32, y as u32, 34) * 4.0).clamp(0.0, f32::from(NOT_DRY)) as u8 } else { kept }
    }

    /// Whether a place where the mesh has nothing lies between ground below something, on two sides of it that face each other; `to`: the nearest of that.
    fn is_between(&self, p: [f32; 2], to: [f32; 2]) -> bool {
        let d = [to[0] - p[0], to[1] - p[1]];
        let long = d[0].hypot(d[1]);
        if long < 1e-3 {
            return true;
        }
        let way = [d[0] / long, d[1] / long];
        // The first of all along that way, if it is below something.
        let first = |way: [f32; 2]| {
            let all = self.all.iter().filter_map(|g| Some((g.along(p, way)?, g.below)));
            all.min_by(|a, b| a.0.total_cmp(&b.0)).filter(|f| f.1).map(|f| f.0)
        };
        [way, [-way[1], way[0]]].into_iter().any(|w| first(w).zip(first([-w[0], -w[1]])).is_some_and(|(a, b)| a + b <= BETWEEN))
    }
}

/// Ground with something over a part of it, for the tests.
#[cfg(test)]
pub(super) mod made {
    use super::super::paths::made::{GROUND, ROOFED};

    /// Squares with sides of so many m over this part of the ground (from, to), as high as that; `is`: of the middle of one whether it is there, and whether
    /// something is over it.
    pub(in super::super::super) fn squares([from, to]: [[f32; 2]; 2], side: f32, z: f32, is: impl Fn([f32; 2]) -> Option<bool>) -> Vec<(u8, Vec<[f32; 3]>)> {
        let many = [0, 1].map(|i| ((to[i] - from[i]) / side).round() as usize);
        let one = |n: usize| {
            let at = [n % many[0], n / many[0]];
            let [x, y] = [0, 1].map(|i| [from[i] + at[i] as f32 * side, from[i] + (at[i] + 1) as f32 * side]);
            let below = is([(x[0] + x[1]) * 0.5, (y[0] + y[1]) * 0.5])?;
            Some((GROUND | if below { ROOFED } else { 0 }, vec![[x[0], y[0], z], [x[1], y[0], z], [x[1], y[1], z], [x[0], y[1], z]]))
        };
        (0..many[0] * many[1]).filter_map(one).collect()
    }

    /// A yard about this place with a roof of 14 m x 10 m on two rows of pumps, each 1 m wide and 6 m long; beside it on the east side is a wall.
    pub(in super::super::super) fn station(at: [f32; 2], z: f32) -> Vec<(u8, Vec<[f32; 3]>)> {
        let from = |p: [f32; 2]| [p[0] - at[0], p[1] - at[1]];
        squares([at.map(|v| v - 25.0), at.map(|v| v + 25.0)], 1.0, z, |p| {
            let [x, y] = from(p);
            let pumps = x.abs() < 3.0 && (y.abs() - 2.5).abs() < 0.6;
            (!pumps && x < 7.0).then_some(x.abs() < 7.0 && y.abs() < 5.0)
        })
    }

    /// A deck 10 m wide that goes from west to east over the ground, 6 m higher; no road is on it.
    pub(in super::super::super) fn bridge(at: [f32; 2], z: f32) -> Vec<(u8, Vec<[f32; 3]>)> {
        let ends = |wide: f32| [[at[0] - 30.0, at[1] - wide], [at[0] + 30.0, at[1] + wide]];
        [squares(ends(20.0), 2.5, z, |p| Some((p[1] - at[1]).abs() < 5.0)), squares(ends(5.0), 2.5, z + 6.0, |_| Some(false))].concat()
    }
}

#[cfg(test)]
mod tests {
    use super::super::made::{paved, street};
    use super::made::{bridge, squares, station};
    use super::*;

    /// How much of the snow a place has on this level, and how high it is there.
    fn at(r: &Ruts, level: usize, p: [f32; 2]) -> Option<(u8, f32)> {
        let dot = p.map(|v| (v / STEP).floor() as i64);
        let [x, y] = dot.map(|v| v.rem_euclid(SIDE as i64) as usize);
        let p = r.plots[level].get(&dot.map(|v| v.div_euclid(SIDE as i64) as i32))?;
        let b = p.blocks.get(usize::from(p.index[y / 4 * ACROSS + x / 4]))?;
        Some((p.kept.get(usize::from(b.kept)).map_or(255, |k| k[y % 4 * 4 + x % 4]), (f32::from(b.z) - 6300.0) * STEP_UP))
    }

    /// Below a roof the ground is dry, also about what stands there and up to a wall; from its open sides some snow lies in. Outside all of it is there.
    #[test]
    fn no_snow_lies_below_a_roof() {
        let r = paved(&[], &station([100.0, 100.0], 4.0), [100.0; 2], 60.0);
        let is = |x: f32, y: f32| at(&r, 0, [100.0 + x, 100.0 + y]).map_or(255, |v| v.0);
        let all = |xs: [f32; 2], ys: [f32; 2]| (0..=60).flat_map(move |i| (0..=60).map(move |k| [i, k])).map(move |[i, k]| is(xs[0] + (xs[1] - xs[0]) * i as f32 / 60.0, ys[0] + (ys[1] - ys[0]) * k as f32 / 60.0));
        assert!(all([-5.1, 6.95], [-3.1, 3.1]).all(|v| v == 0), "where the pumps are, too");
        assert!(at(&r, 0, [100.0; 2]).is_some_and(|v| (v.1 - 4.0).abs() < STEP_UP));
        // Three sides are open.
        assert!(all([-24.0, 6.9], [5.05, 24.0]).chain(all([-24.0, 6.9], [-24.0, -5.05])).chain(all([-24.0, -7.05], [-24.0, 24.0])).all(|v| v == 255));
        let mean = |by: f32| (0..200).map(|i| f32::from(is(-5.0 + i as f32 * 0.05, 5.0 - by))).sum::<f32>() / 200.0 / 255.0;
        let ins: Vec<f32> = [0.06, 0.3, 0.6, 0.9, 1.2, 1.6].map(mean).to_vec();
        println!("{ins:?}");
        assert!(ins.is_sorted_by(|a, b| a > b) && ins[0] > 0.8 && ins[1] > 0.5 && (0.25..0.6).contains(&ins[2]) && ins[3] < 0.25 && ins[5] < 0.01, "{ins:?}");
        // Behind the wall it goes on a little; nothing is farther in there.
        assert!(all([7.0, 7.3], [-3.0, 3.0]).all(|v| f32::from(v) < EDGE * 255.0) && all([8.7, 12.0], [-3.0, 3.0]).all(|v| v == 255));
        // It is no straight line.
        let edge = |x: f32| (0..40).map(|k| 5.0 - k as f32 * 0.05).find(|y| f32::from(is(x, *y)) < EDGE * 255.0).unwrap();
        let edges: Vec<f32> = (0..100).map(|i| edge(-5.0 + i as f32 * 0.1)).collect();
        let [lo, hi] = edges.iter().fold([f32::MAX, f32::MIN], |[lo, hi], v| [lo.min(*v), hi.max(*v)]);
        assert!(hi - lo > 0.2 && hi - lo < 0.7, "{lo} {hi}");
    }

    /// Beside a terrace with a roof the open ground some way below it has all its snow: the terrace ends there.
    #[test]
    fn open_ground_below_a_terrace_keeps_its_snow() {
        for z in [1.8, 2.2, 3.0, 12.0] {
            let (yard, terrace) = (squares([[-20.0, -12.0], [20.0, 0.0]], 1.0, 0.0, |_| Some(false)), squares([[-20.0, 0.0], [20.0, 3.0]], 1.0, z, |_| Some(true)));
            let r = paved(&[], &[yard, terrace].concat(), [0.0; 2], 60.0);
            let is = |y: f32| (0..FLOORS).filter_map(|level| at(&r, level, [0.3, y])).map(|v| v.0).min().unwrap_or(255);
            assert!((1..60).all(|i| is(i as f32 * -0.1) == 255) && (1..29).all(|i| is(i as f32 * 0.1) == 0), "{z}: {:?}", [-1.5, -1.0, -0.5, -0.1, 0.1, 1.0].map(is));
        }
    }

    /// Below a bridge the ground is dry, and on it lies all the snow: a picture shows the one he is on.
    #[test]
    fn a_bridge_keeps_its_own_snow() {
        let r = paved(&[], &bridge([0.0; 2], 2.0), [0.0; 2], 60.0);
        for x in -20..20 {
            let x = x as f32 + 0.3;
            assert!((-4..=4).all(|y| at(&r, 0, [x, y as f32 * 0.8]).is_some_and(|v| v.0 == 255 && (v.1 - 8.0).abs() < STEP_UP)), "{x}");
            assert!((-4..=4).all(|y| at(&r, 1, [x, y as f32 * 0.75]).is_some_and(|v| v.0 == 0 && (v.1 - 2.0).abs() < STEP_UP)), "{x}");
            // (At the edge of the deck, too, no block of it is left out.)
            assert!([-4.95, 4.95].iter().all(|y| at(&r, 0, [x, *y]).is_some_and(|v| v.0 == 255 && v.1 > 7.0)), "{x}");
        }
        assert!(r.plots[2].is_empty());
        let mut store = Store { ruts: r, ..Store::default() };
        store.ruts.left = Left::default().roofs(true);
        for (side, fade) in [(NEAR_SIDE, 0.0), (2048, FADE)] {
            let (half, mut s) = (side as f32 * STEP * 0.5, None);
            for (camera, below) in [(3.5, true), (10.0, false), (60.0, false), (4.0, true)] {
                store.seen = Level::of(camera);
                if s.is_none() {
                    Sheet::lay(&mut s, [0.0; 2], side, fade, 1_000_000, &store.around([-half; 2], half * 2.0));
                }
                let s: &mut Sheet = s.as_mut().unwrap();
                s.see(store.seen);
                for _ in 0..200 {
                    s.due = 0;
                    s.refresh(|from, span| store.around(from, span));
                }
                let i = |p: [f32; 2]| { let [x, y] = [(p[0] - s.from[0]) / STEP, (s.from[1] + s.span() - p[1]) / STEP].map(|v| v as usize); y * side + x };
                let is = |p: [f32; 2]| s.cover[i(p)];
                assert!((-20..20).all(|x| (-4..=4).all(|y| is([x as f32, y as f32 * 0.75]) == if below { 0 } else { 255 })), "{side} {camera}");
                assert!((-20..20).all(|x| [-7.0, 7.0].iter().all(|y| is([x as f32, *y]) == 255)));
                // The pass knows what is dry by a red of 0.
                let red = |p: [f32; 2]| { let i = i(p); unpacked(s.packed[i / side / 4 * (side / 4) + i % side / 4])[i / side % 4 * 4 + i % side % 4] >> 11 };
                assert!((-20..20).all(|x| (red([x as f32, 0.5]) == 0) == below));
            }
        }
    }

    /// A street that goes below a roof is worn down to the asphalt outside and dry inside; only there the red of both pictures is 0, and with the option off there is
    /// snow as anywhere. Nothing is pressed or dirty where the ground is dry.
    #[test]
    fn only_what_is_below_a_roof_is_dry() {
        let around = |p: [f32; 2]| Some(p[0].abs() < 12.0 && p[1].abs() < 8.0);
        let r = paved(&[street([-90.0, 0.0], [90.0, 0.0], [1, 1], 13)], &squares([[-40.0, -20.0], [40.0, 20.0]], 2.0, 0.0, around), [0.0; 2], 80.0);
        let mut store = Store { ruts: r, ..Store::default() };
        // A strip of bare ground across the street and all that is below the roof.
        for i in -9..9 {
            let y = i as f32 * 2.0;
            store.add(Line { a: [0.0, y], b: [0.0, y + 2.0], at: 999_000, half: 0.3, z: [high(0.0); 2], whose: Whose::Nobody, pressed: false, pass: 0, tread: [0; 2] });
        }
        let mut look = |roofs: bool, (side, fade): (usize, f32)| {
            store.ruts.left = super::super::made::left_at(12.0, [0.0; 2], 0.0).roofs(roofs);
            let (half, mut s) = (side as f32 * STEP * 0.5, None);
            Sheet::lay(&mut s, [0.0; 2], side, fade, 1_000_000, &store.around([-half; 2], half * 2.0));
            s.unwrap()
        };
        for at in [(NEAR_SIDE, 0.0), (1024, FADE)] {
            let [with, without] = [true, false].map(|roofs| look(roofs, at));
            let side = at.0;
            // (Of a point that is pressed the red is no cover: it has all of the snow.)
            let reds = |s: &Sheet| -> Vec<u16> {
                if s.fine.is_empty() { (0..side * side).map(|i| unpacked(s.packed[i / side / 4 * (side / 4) + i % side / 4])[i / side % 4 * 4 + i % side % 4] >> 11).collect() } else { s.fine.iter().map(|c| if (15..31).contains(&(c & 31)) { 31 } else { c >> 11 }).collect() }
            };
            let of = |i: usize| [with.from[0] + (i % side) as f32 * STEP, with.from[1] + with.span() - (i / side) as f32 * STEP].map(f32::abs);
            let (dry, is) = (reds(&with), reds(&without));
            // The bare strip has the least that is not dry.
            assert!(is.iter().all(|r| *r > 1) && [2..3, 3..13].iter().all(|r| is.iter().filter(|v| r.contains(*v)).count() > 200), "{side}");
            for i in 0..side * side {
                let [x, y] = of(i);
                match (x < 9.9 && y < 5.9, x > 12.3 || y > 8.3) {
                    (true, _) => assert!(dry[i] == 0 && (x < 1.0 || with.point(i).1 == 255) && with.dirt.get(i).is_none_or(|d| *d == 0), "{side} {x} {y}: {}", dry[i]),
                    (_, true) => assert!(dry[i] == is[i] && with.point(i) == without.point(i), "{side} {x} {y}: {} {}", dry[i], is[i]),
                    _ => assert!(dry[i] <= is[i].max(1) || at.1 > 0.0, "{side} {x} {y}: {} {}", dry[i], is[i]),
                }
            }
        }
    }

    /// It is the same wherever the parts of the ground begin that are laid out at once.
    #[test]
    fn roofs_do_not_go_by_the_parts() {
        let of = |by: f32| {
            let r = paved(&[], &station([by; 2], 4.0), [PART; 2], 100.0);
            (-120..120).flat_map(|y| (-120..120).map(move |x| [x, y])).map(|p| at(&r, 0, p.map(|v| by + (v as f32 + 0.5) * STEP)).map_or(255, |v| v.0)).collect::<Vec<u8>>()
        };
        // (Half a part farther on the pattern of the edge is the same.)
        let (a, b) = (of(PART), of(PART * 1.5));
        let off = a.iter().zip(&b).filter(|(a, b)| a.abs_diff(**b) > 12).count();
        assert!(a.iter().filter(|v| **v == 0).count() > 6000 && off < 60, "{off}");
    }

    /// Levels over each other, as in a car park, are each below the next one; the uppermost has its snow.
    #[test]
    fn each_level_of_a_car_park_is_known() {
        let decks: Vec<_> = (0..5).flat_map(|n| squares([[-20.0, -15.0], [20.0, 15.0]], 2.5, n as f32 * 3.0, move |_| Some(n < 4))).collect();
        let r = paved(&[], &decks, [0.0; 2], 60.0);
        for n in 0..5 {
            assert!((-10..10).all(|x| at(&r, n, [x as f32, 3.0]).is_some_and(|v| (v.0 == 255) == (n == 0) && (v.1 - (4 - n) as f32 * 3.0).abs() < STEP_UP)), "{n}");
        }
    }

    /// How long a part of a town takes where much of it is below roofs, and how much room.
    #[test]
    #[ignore = "takes a while"]
    fn time_of_many_roofs() {
        use super::super::made::BASE;
        let town = squares([[-200.0, -200.0], [200.0, 200.0]], 2.5, 0.0, |p| Some(p.iter().any(|v| v.rem_euclid(40.0) < 5.0)));
        paths::made::meshes(BASE, &town);
        let mut laid = Laid::default();
        laid.look(BASE, [0.0; 2], 1000);
        makes_ready();
        for at in [[0, 0], [1, 0], [0, 1]] {
            let cells: Vec<&Cell> = laid.cells(at).filter_map(|c| c.1).collect();
            let (from, polygons) = (Instant::now(), cells.iter().map(|c| c.many()).sum::<usize>());
            let many = roofed(first_of_all(at), &cells).len();
            println!("{at:?}: {many} blocks of {polygons} polygons in {:?}", from.elapsed());
            let from = Instant::now();
            let all = laid.lay(at);
            println!("  all of it in {:?}, {} KB", from.elapsed(), all.iter().flatten().map(Plot::bytes).sum::<usize>() / 1000);
        }
    }
}
