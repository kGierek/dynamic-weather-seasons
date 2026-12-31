//! What an explosion leaves in the snow: a ragged hole down to the ground, thin snow about it that is black with soot, and beyond
//! that soot on the snow, which gets less in streaks and in rays of all lengths, with small clods of earth between them.
//!
//! One number says all of that for a point: how much of the explosion it got ([`Blast::at`]). It goes by the place of the
//! explosion and that of the point on the ground, and by nothing else. So each picture shows the same, wherever it lies and
//! however often it is drawn, and no two explosions look alike.
//!
//! A flash, smoke or a flare leaves none of this but some spots with a rough edge ([`super::SPOT`]).

use super::*;

/// So many directions round the middle are worked out; between two of them it is between both.
const SIDES: usize = 256;
/// A ray is about so wide where the hole ends (m), and there are at least so many round it. The streaks are finer: twice and four
/// times as many, each about so long (m).
const WIDE: f32 = 0.36;
const FEWEST: u32 = 9;
const STREAKS: [f32; 2] = [0.6, 0.33];
/// How much more or less a point gets by these two, and by itself.
const ROUGH: [f32; 3] = [0.5, 0.55, 0.3];
/// They are not evenly wide, but as if turned to and fro by such a part of a turn.
const TURNS: f32 = 0.05;
/// How far the hole goes from the middle: so many times the size of the explosion, more or less by the second, and farther by the
/// third where a long ray begins.
const HOLE: [f32; 3] = [0.8, 0.15, 0.16];
/// Beyond it the points get less and less, and nothing after so much more of the size: from the first to the first two, and all three for the
/// few longest rays. Nothing at all is farther from the middle than [`MOST`] times the size, which is 2.5 times as far as the hole goes.
const FALLS: [f32; 3] = [0.46, 0.48, 0.92];
pub(super) const MOST: f32 = 2.3;
/// A ray is one of those where the lumps of the directions come to more than the first of these (of 1), and as long as can be with the second more.
const LONG: [f32; 2] = [0.66, 0.22];
/// Within the hole the points get more so many times as fast as they get less beyond it.
const STEEPER: f32 = 2.6;
/// With 1 or more a point is bare. With less there is thin snow down to this much, and below it all of the snow is there. All of what is
/// thin is black with soot, and that gets less with the rest. Close about the hole no point gets less than such a part of
/// what it would without the streaks, so there is no clean snow.
const THIN: f32 = 0.5;
const LEAST: f32 = 0.85;
/// But no point is bare or thin for its streaks alone far from the hole: next to it they get no more than the first of these, less and less by
/// the second for each time the size farther off, and more or less by the third with the streaks, so that this makes no ring. All of the soot
/// may lie farther out, less by the last there. Of what is over that a part is left, for the streaks to go on.
const RING: [f32; 4] = [1.35, 2.0, 0.5, 0.1];
const OVER: f32 = 0.3;
/// The thin snow has such a cover (of 1) next to the hole, and such a one where it ends, most of it nearer to the first. The pass shows the
/// ground through it: with the soot that is a tenth to a quarter as bright as clean snow. (All of the snow with all of the soot is half as
/// bright.)
const COVERS: [f32; 2] = [EDGE + 0.003, 0.49];
/// Of the points next to the hole such a part has a clod of earth, fewer and fewer farther off.
const CLODS: f32 = 0.045;
/// New snow covers a point, first a little and then more and more, till there is nothing left of it after this part of the time in which it does that,
/// sooner or later by the second with the streaks.
const COVERED: [f32; 2] = [0.8, 0.15];

/// One of the directions: how far the hole goes there, and how much farther what the points get falls to nothing (both as parts
/// of the size), how much was thrown that way (0 to 1), and where it is among the streaks (parts of a turn).
#[derive(Clone, Copy)]
struct Side {
    hole: f32,
    falls: f32,
    much: f32,
    turn: f32,
}

/// An explosion, for the points of a picture.
pub(super) struct Blast {
    /// Its middle, and how large it is (m).
    mid: [f64; 2],
    size: f32,
    /// What its pattern goes by, and how many rays there are.
    seed: u32,
    rays: u32,
    /// How far the snow has closed in on it (0 to 1).
    late: f32,
    /// The directions, the first one once more at the end.
    sides: Vec<Side>,
}

fn eased(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// The lump of so many round a circle that this part of a turn is on (at the most 1), the next one, and how far it is on the way to that.
fn between(turn: f32, many: u32) -> ([u32; 2], f32) {
    let at = turn * many as f32;
    let i = (at as u32).min(many - 1);
    ([i, if i + 1 == many { 0 } else { i + 1 }], eased(at - i as f32))
}

/// Soft lumps round a circle, -1 to 1: so many, at this part of a turn.
fn lump(turn: f32, many: u32, seed: u32) -> f32 {
    let ([i, next], t) = between(turn, many);
    chance(i, 0, seed) * (1.0 - t) + chance(next, 0, seed) * t
}

/// The same in streaks that go outwards; `out`: how far it is from the middle, in lengths of a streak.
fn streak(turn: f32, out: f32, many: u32, seed: u32) -> f32 {
    let ([i, next], u) = between(turn, many);
    let j = out as u32;
    let v = eased(out - j as f32);
    let on = |j: u32| chance(i, j, seed) * (1.0 - u) + chance(next, j, seed) * u;
    on(j) * (1.0 - v) + on(j + 1) * v
}

/// Which way that is, as a part of a turn from the east on, to a 1600th of a turn.
fn turn_of([x, y]: [f32; 2]) -> f32 {
    let (a, b) = (x.abs(), y.abs());
    let part = a.min(b) / a.max(b).max(f32::MIN_POSITIVE);
    let within = part * (0.125 + 0.0435 * (1.0 - part));
    let quarter = if a >= b { within } else { 0.25 - within };
    let half = if x < 0.0 { 0.5 - quarter } else { quarter };
    if y < 0.0 { 1.0 - half } else { half }
}

/// The cover of a point that got so much.
fn cover(got: f32) -> f32 {
    let [least, all] = COVERS;
    if got >= 1.0 {
        EDGE - (got - 1.0) * 1.2
    } else if got > THIN {
        least + (all - least) * ((1.0 - got) / (1.0 - THIN)).powi(2)
    } else {
        all + (THIN - got) * 4.0
    }
}

impl Blast {
    /// Of a line that stands for one ([`BLAST`]); `late`: how far the snow has closed in on it (0 to 1).
    pub(super) fn of(l: &Line, late: f32) -> Option<Blast> {
        l.is_blast().then(|| {
            let (size, seed) = (l.half.abs(), seed_of(l.a));
            let rays = ((std::f32::consts::TAU * size / WIDE).round() as u32).max(FEWEST);
            let side = |i: usize| {
                let turn = (i % SIDES) as f32 / SIDES as f32;
                let of = |many: u32, n: u32| lump(turn, many, seed.wrapping_add(n));
                let uneven = of(2, 0) * 0.3 + of(5, 1) * 0.4 + of(11, 2) * 0.3;
                let much = (of((rays / 3).max(5), 3) + 1.0) * 0.5;
                let ray = (((of(rays, 4) + 1.0) * 0.375 + much * 0.25 - LONG[0]) / LONG[1]).clamp(0.0, 1.0);
                let hole = HOLE[0] + HOLE[1] * uneven + HOLE[2] * ray;
                let falls = FALLS[0] + FALLS[1] * much + FALLS[2] * ray * ray.sqrt();
                Side { hole, falls: falls.min(MOST - hole), much, turn: i as f32 / SIDES as f32 + TURNS * uneven }
            };
            Blast { mid: l.a.map(f64::from), size, seed, rays, late, sides: (0..=SIDES).map(side).collect() }
        })
    }

    /// What is so far round (parts of a turn), between two of the directions.
    fn side(&self, turn: f32) -> Side {
        let turn = turn * SIDES as f32;
        let i = (turn as usize).min(SIDES - 1);
        let (a, b, t) = (&self.sides[i], &self.sides[i + 1], turn - i as f32);
        let on = |a: f32, b: f32| a + (b - a) * t;
        Side { hole: on(a.hole, b.hole), falls: on(a.falls, b.falls), much: on(a.much, b.much), turn: on(a.turn, b.turn) }
    }

    /// How much of the explosion a point got that is so far from its middle (m) on this side.
    fn got(&self, [x, y]: [u32; 2], far: f32, side: &Side) -> f32 {
        let beyond = far / self.size - side.hole;
        let off = beyond / side.falls;
        // Without the streaks it would be bare up to where the hole ends, and get less and less from there on.
        let even = (1.0 - if off < 0.0 { off * STEEPER } else { off }).min(1.5);
        if even <= 0.0 {
            return 0.0;
        }
        let turn = if side.turn < 0.0 { side.turn + 1.0 } else if side.turn > 1.0 { side.turn - 1.0 } else { side.turn };
        let of = |n: usize| streak(turn, far / STREAKS[n], self.rays * (2 << n), self.seed.wrapping_add(5 + n as u32)) * ROUGH[n];
        let more = of(0) + of(1) + chance(x, y, self.seed.wrapping_add(7)) * ROUGH[2];
        let got = (even * (1.0 + more * (1.0 + 2.5 * off).clamp(0.2, 1.0))).max(even * LEAST);
        let most = (RING[0] - RING[1] * beyond + RING[2] * more).max(THIN - RING[3] * beyond);
        let got = got.min(most + (got - most) * OVER).min(1.5);
        if self.late == 0.0 {
            return got;
        }
        let over = self.late / (COVERED[0] + COVERED[1] * more.clamp(-1.3, 1.3));
        got * (1.0 - over * over.sqrt()).max(0.0)
    }

    /// A point's cover (of 1) and how dirty it is with the clods and the spots of soot that lie about beyond the hole, so far from the middle (parts of the size).
    fn thrown(&self, [x, y]: [u32; 2], out: f32, much: f32, [mut cover, mut dirt]: [f32; 2]) -> [f32; 2] {
        let there = CLODS * ((MOST - out) / (MOST - 1.0)).min(1.0).powi(2) * (0.3 + 1.4 * much) * (1.0 - 1.8 * self.late);
        if there <= 0.0 {
            return [cover, dirt];
        }
        let part = |x: u32, y: u32, n: u32| (chance(x, y, self.seed.wrapping_add(n)) + 1.0) * 0.5 / there;
        // A clod is smaller than the points are apart: its edge is that far on the way to the next ones.
        let clod = part(x, y, 8);
        if clod < 1.0 {
            let wide = 0.12 + 0.24 * (1.0 - clod) * (1.0 - clod).sqrt();
            cover = cover.min((EDGE - wide * cover) / (1.0 - wide)).max(0.0);
        }
        // The spots are two points wide.
        let spot = part(x >> 1, y >> 1, 9);
        if spot < 1.0 {
            dirt = dirt.max(3.0 + 7.0 * (1.0 - spot));
        }
        [cover, dirt]
    }

    /// The cover of a point of the ground (from the map's middle east and north), and how dirty it is ([`DIRTS`]).
    pub(super) fn at(&self, point: [i64; 2]) -> [u8; 2] {
        let p = [0, 1].map(|i| ((point[i] as f64 + 0.5) * f64::from(STEP) - self.mid[i]) as f32);
        let far = (p[0] * p[0] + p[1] * p[1]).sqrt();
        let out = far / self.size;
        if out >= MOST {
            return [255, 0];
        }
        let (side, point) = (self.side(turn_of(p)), point.map(|v| v as u32));
        let got = self.got(point, far, &side);
        // The soot lies thick for longer than it gets less.
        let soot = (got / THIN).min(1.0);
        let is = [cover(got).clamp(0.0, 1.0), soot * (1.8 - 0.8 * soot) * f32::from(DIRTS)];
        let [cover, dirt] = if out > side.hole { self.thrown(point, out, side.much, is) } else { is };
        [(cover * 255.0) as u8, (dirt + 0.5) as u8]
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// What one of so many m leaves at a place.
    pub(in super::super) fn one(at: [f32; 2], size: f32) -> Line {
        Line { a: at, b: at, at: 1000, half: -size, z: [high(0.0); 2], whose: Whose::Nobody, pressed: false, pass: 0, tread: [BLAST, 0] }
    }

    /// The same as a hole with smaller ones about it, as a fire's: by the pattern of the ground, without soot.
    pub(in super::super) fn as_spots(at: [f32; 2], size: f32) -> Vec<Line> {
        let spot = |p: [f32; 2], half: f32| Line { a: p, b: p, half: -half, tread: [0; 2], ..one(at, size) };
        let about = (0..7u32).map(|i| {
            let ([turn, far], wide) = ([i as f32 * 0.9 + (chance(i, 0, 1) + 1.0) * 0.32, 0.73 + chance(i, 1, 1) * 0.18], 0.36 + chance(i, 2, 1) * 0.1);
            spot([at[0] + turn.cos() * size * far, at[1] + turn.sin() * size * far], size * wide)
        });
        std::iter::once(spot(at, size * 0.75)).chain(about).collect()
    }

    /// Places all over the map.
    fn places() -> impl Iterator<Item = [f32; 2]> {
        (0..24).map(|i| i as f32).map(|i| [i * 137.31 - 1500.0, 1800.0 - i * 91.7])
    }

    /// Both pictures with some lines, the small one about a place and the large one with its middle elsewhere.
    fn drawn(lines: &[Line], mid: [f32; 2], now: u64) -> [Sheet; 2] {
        [(NEAR_SIDE, 0.0, 0.0), (2048, FADE, 30.0)].map(|(side, fade, off)| {
            let mut s = Sheet::new([mid[0] + off, mid[1] - off], side, fade, 100_000, now);
            s.draw_all(lines.iter().copied(), &[]);
            s
        })
    }

    /// The point of a picture that has this one of the ground.
    fn index(s: &Sheet, p: [i64; 2]) -> usize {
        let [west, south] = s.from.map(|v| (v / STEP).round() as i64);
        (south + s.side as i64 - 1 - p[1]) as usize * s.side + (p[0] - west) as usize
    }

    /// The points of the ground so far about a place (m), each with how far it is (m) and which way (parts of a turn).
    fn points(mid: [f32; 2], far: f32) -> Vec<([i64; 2], f32, f32)> {
        let [x, y] = mid.map(|v| (v / STEP).floor() as i64);
        let by = (far / STEP) as i64 + 1;
        let all = (y - by..=y + by).flat_map(|y| (x - by..=x + by).map(move |x| [x, y]));
        let off = |p: [i64; 2]| [0, 1].map(|i| (p[i] as f32 + 0.5) * STEP - mid[i]);
        all.map(|p| (p, off(p))).map(|(p, o)| (p, o[0].hypot(o[1]), turn_of(o))).filter(|(_, off, _)| *off < far).collect()
    }

    /// In how many steps a point is dirty.
    fn steps(s: &Sheet, i: usize) -> u8 {
        s.dirt.get(i).map_or(0, |d| d & DIRTS)
    }

    /// About how bright the pass draws a point, as a part of clean snow, by what it was measured to do over dark ground.
    fn bright(cover: u8, dirt: u8) -> f32 {
        let snow = 1.0 - f32::from(dirt) / f32::from(DIRTS) * 0.52;
        0.05 + (snow - 0.05) * ((f32::from(cover) / 255.0 - EDGE) / 0.28).clamp(0.0, 1.0)
    }

    /// How far the bare ground goes from the middle in each of 180 directions, as parts of the size.
    fn edges(s: &Sheet, mid: [f32; 2], size: f32) -> Vec<f32> {
        let is_bare = |p: [f32; 2]| f32::from(s.cover[index(s, p.map(|v| (v / STEP).floor() as i64))]) < EDGE * 255.0;
        let along = |turn: f32| (1..).map(|i| i as f32 * 0.02).find(|far| !is_bare([mid[0] + turn.cos() * far * size, mid[1] + turn.sin() * far * size])).unwrap();
        (0..180).map(|i| along(i as f32 / 180.0 * std::f32::consts::TAU)).collect()
    }

    /// How large the hole is, as the radius of a circle (m), and how many times as long its edge is as that one's.
    fn hole(s: &Sheet, mid: [f32; 2], size: f32) -> (f32, f32) {
        let is_bare = |p: [i64; 2]| f32::from(s.cover[index(s, p)]) < EDGE * 255.0;
        let all: Vec<[i64; 2]> = points(mid, size * 2.5).into_iter().map(|(p, ..)| p).filter(|p| is_bare(*p)).collect();
        let edge = all.iter().map(|[x, y]| [[x + 1, *y], [x - 1, *y], [*x, y + 1], [*x, y - 1]].into_iter().filter(|p| !is_bare(*p)).count()).sum::<usize>() as f32;
        // (Along the points a circle's is as long as that of the square about it.)
        let wide = (all.len() as f32 / std::f32::consts::PI).sqrt();
        (wide * STEP, edge / (wide * 8.0))
    }

    fn mean(all: impl IntoIterator<Item = f32>) -> f32 {
        let (sum, many) = all.into_iter().fold((0.0, 0.0), |(sum, many), v| (sum + v, many + 1.0));
        sum / many
    }

    #[test]
    fn a_direction_is_found_to_a_part_of_a_turn() {
        for i in 0..5000 {
            let turn = i as f32 / 5000.0;
            let (sin, cos) = (turn * std::f32::consts::TAU).sin_cos();
            let is = turn_of([cos * 3.7, sin * 3.7]);
            assert!((0.0..=1.0).contains(&is) && ((is - turn + 0.5).rem_euclid(1.0) - 0.5).abs() < 0.0008, "{turn}: {is}");
        }
        assert!(turn_of([0.0; 2]).is_finite());
    }

    /// The edge of the hole goes in and out all the way round, where that of spots is smooth: it is much longer. The hole is about as large as they are, and
    /// farther to one side than to another.
    #[test]
    fn a_hole_is_ragged() {
        for size in [2.1, 3.5] {
            let (mut blasts, mut spots) = (Vec::new(), Vec::new());
            for at in places() {
                let [near, _] = drawn(&[one(at, size)], at, 1000);
                let [was, _] = drawn(&as_spots(at, size), at, 1000);
                let edges = edges(&near, at, size);
                let (least, most) = (edges.iter().copied().fold(9.0, f32::min), edges.iter().copied().fold(0.0, f32::max));
                assert!(most > least * 1.4 && least > 0.45, "{at:?}: from {least} to {most}");
                blasts.push(hole(&near, at, size));
                spots.push(hole(&was, at, size));
            }
            let wide = |all: &[(f32, f32)]| mean(all.iter().map(|v| v.0)) / size;
            let (least, most) = (blasts.iter().map(|v| v.1).fold(99.0, f32::min), spots.iter().map(|v| v.1).fold(0.0, f32::max));
            println!("{size}: {:.2} times as wide and {least:.1} times a circle's edge at the least; as spots {:.2}, {most:.1} at the most", wide(&blasts), wide(&spots));
            assert!(least > most * 1.4, "{size}: {least} {most}");
            assert!((0.8..1.1).contains(&(wide(&blasts) / wide(&spots))), "{size}: {} {}", wide(&blasts), wide(&spots));
        }
    }

    /// Next to the hole the soot is black, darker than the dirtiest snow of a street, and it gets less and less from there on.
    #[test]
    fn soot_gets_less_from_the_hole_on() {
        for size in [2.1, 3.5] {
            // From the hole's edge on, so many m each.
            let rings = [0.0, 0.3, 0.7, 1.2, 1.8, 2.6].map(|v| v * size / 2.1);
            let mut all = [const { Vec::new() }; 5];
            for at in places() {
                let [s, _] = drawn(&[one(at, size)], at, 1000);
                let edges = edges(&s, at, size);
                for (p, far, turn) in points(at, size * 2.6) {
                    let from = far - edges[(turn * 180.0) as usize % 180] * size;
                    if let Some(ring) = rings.array_windows().position(|[a, b]| (*a..*b).contains(&from)) {
                        let i = index(&s, p);
                        all[ring].push(bright(s.cover[i], steps(&s, i)));
                    }
                }
            }
            let is = all.map(mean);
            println!("{size}: {is:.2?}");
            assert!(is.windows(2).all(|w| w[1] > w[0] + 0.04), "{size}: {is:?}");
            assert!(is[0] < bright(255, DIRTS) * 0.6 && is[1] < 0.5 && is[2] < 0.75 && is[4] > 0.9, "{size}: {is:?}");
        }
    }

    /// In most directions the soot ends by 1.8 times as far as the hole goes, in some by 2.5 times and in none beyond; and what is bare far from the
    /// hole are single points.
    #[test]
    fn nothing_is_thrown_farther_than_that() {
        for size in [2.1, 3.5] {
            let (mut ends, mut most) = (Vec::new(), 0);
            for at in places() {
                let [s, _] = drawn(&[one(at, size)], at, 1000);
                let hole = hole(&s, at, size).0;
                // How bright it is in each of 60 directions, in steps of an eighth of the size.
                let step = size / 8.0;
                let mut cells = vec![[(0.0, 0.0); 24]; 60];
                let mut bare = HashSet::new();
                for (p, far, turn) in points(at, size * 2.9) {
                    let i = index(&s, p);
                    assert!(far < size * MOST || (s.cover[i], s.dirt[i]) == (255, 0), "{at:?}: something is {far} m off");
                    let (sum, many) = &mut cells[(turn * 60.0) as usize % 60][(far / step) as usize];
                    (*sum, *many) = (*sum + bright(s.cover[i], steps(&s, i)), *many + 1.0);
                    if far > hole * 1.6 && f32::from(s.cover[i]) < EDGE * 255.0 {
                        bare.insert(p);
                    }
                }
                ends.extend(cells.iter().map(|all| all.iter().rposition(|(sum, many)| *sum < many * 0.9).map_or(0.0, |i| (i + 1) as f32 * step / hole)));
                // The largest of what hangs together.
                while let Some(first) = bare.iter().next().copied() {
                    let (mut next, mut many) = (vec![first], 0);
                    bare.remove(&first);
                    while let Some([x, y]) = next.pop() {
                        many += 1;
                        next.extend([[x + 1, y], [x - 1, y], [x, y + 1], [x, y - 1]].into_iter().filter(|p| bare.remove(p)));
                    }
                    most = most.max(many);
                }
            }
            let part = |by: f32| ends.iter().filter(|v| **v < by).count() as f32 / ends.len() as f32;
            println!("{size}: {:.2} of the directions end by 1.8 times the hole, {:.2} by 2.2, {:.2} by 2.5; {most} points in one piece", part(1.8), part(2.2), part(2.5));
            assert!(part(1.8) > 0.6 && part(2.2) > 0.85 && part(2.5) > 0.98, "{size}: {} {} {}", part(1.8), part(2.2), part(2.5));
            assert!(most <= 4, "{size}: {most} points");
        }
    }

    /// Wherever a picture lies, and whether it was moved there, drawn anew or drawn line by line, a point of the ground is the same to the bit; in the
    /// large one it is what the small one's comes to there. And no two explosions look alike.
    #[test]
    fn each_is_the_same_in_every_picture_and_like_no_other() {
        let mut had: Option<Vec<[u8; 2]>> = None;
        for at in places().take(8) {
            let line = one([at[0] + 0.013, at[1] - 0.37], 2.1);
            let all = points(line.a, 2.1 * 2.5);
            let [near, far] = drawn(&[line], at, 1000);
            let of = |s: &Sheet| all.iter().map(|(p, ..)| index(s, *p)).map(|i| [s.cover[i], steps(s, i)]).collect::<Vec<_>>();
            let (first, large) = (of(&near), of(&far));
            for (i, by) in [[7.3, -12.1], [-31.0, 22.0], [16.0, 3.0]].into_iter().enumerate() {
                let mid = [at[0] + by[0], at[1] + by[1]];
                let [near, far] = drawn(&[line], mid, 1000);
                assert!(of(&near) == first && of(&far) == large, "{at:?} {i}: drawn elsewhere");
                // Moved there, with the line in it before or only then.
                let (side, found) = (NEAR_SIDE, || Found { lines: vec![line], ..Found::default() });
                let mut moved = None;
                Sheet::lay(&mut moved, [mid[0] - by[0] * 2.0, mid[1] + 40.0], side, 0.0, 1000, &found());
                Sheet::lay(&mut moved, mid, side, 0.0, 1000, &found());
                assert!(of(&moved.unwrap()) == first, "{at:?} {i}: moved");
            }
            let mut live = Sheet::new(at, NEAR_SIDE, 0.0, 100_000, 1000);
            assert!(live.draw(&line) && of(&live) == first, "{at:?}: drawn as it came");
            for ([cover, dirt], is) in first.iter().zip(&large) {
                let ([far, _], half) = ruts::from_far([*cover, 255, *dirt]);
                assert_eq!(is[0], if half && *dirt > 0 { far / 2 } else { far }, "{at:?}: {cover} {dirt}");
            }
            // Beside the same points of the one before.
            if let Some(had) = had.replace(first.clone()) {
                let other = had.iter().zip(&first).filter(|(a, b)| a[0].abs_diff(b[0]) > 60 || a[1].abs_diff(b[1]) > 4).count();
                assert!(other * 5 > first.len(), "{at:?}: only {other} of {} are others", first.len());
            }
        }
    }

    /// Where the small picture is bare the large one is, too, by what the pass makes of its cover; and all in all it is as dark.
    #[test]
    fn both_pictures_show_the_same_hole() {
        // How bright the pass draws the steps of the large picture, as a part of clean snow.
        const STEPS: [f32; DIRT_AFAR.len()] = [0.99, 0.92, 0.83, 0.77, 0.67, 0.55, 0.46, 0.39];
        for at in places() {
            let [near, far] = drawn(&[one(at, 2.1)], at, 1000);
            let (mut others, mut bare, mut dark) = (0, 0, [0.0; 2]);
            for (p, ..) in points(at, 5.0) {
                let (n, f) = (index(&near, p), index(&far, p));
                let afar = |cover: u8| how_dirty(cover).map_or(bright((f32::from(cover) * 2.1).min(255.0) as u8, 0), |d| STEPS[d]);
                let is = [f32::from(near.cover[n]) < EDGE * 255.0, f32::from(far.cover[f]) * 2.1 < EDGE * 255.0];
                (others, bare) = (others + u32::from(is[0] != is[1]), bare + u32::from(is[0]));
                dark = [dark[0] + 1.0 - bright(near.cover[n], steps(&near, n)), dark[1] + 1.0 - afar(far.cover[f])];
            }
            assert!(others * 12 < bare, "{at:?}: {others} of {bare} points are bare in one of them alone");
            assert!((0.85..1.15).contains(&(dark[1] / dark[0])), "{at:?}: {dark:?}");
        }
    }

    /// New snow covers it in the second half of its time: here sooner and there later, the soot too, and at the end nothing is left.
    #[test]
    fn new_snow_covers_the_hole_and_the_soot() {
        for at in places().take(6) {
            let dark = |part: f32| {
                let [s, _] = drawn(&[one(at, 2.1)], at, 1000 + (100_000.0 * part) as u64);
                let all = points(at, 5.0);
                let bare = all.iter().filter(|(p, ..)| f32::from(s.cover[index(&s, *p)]) < EDGE * 255.0).count();
                (mean(all.iter().map(|(p, ..)| index(&s, *p)).map(|i| 1.0 - bright(s.cover[i], steps(&s, i)))), bare)
            };
            let (first, half) = (dark(0.0), dark(0.5));
            assert_eq!(first, half);
            let later = [0.55, 0.6, 0.65, 0.7, 0.75, 0.8, 0.85, 0.9, 0.95].map(dark);
            assert!(later[0].0 < half.0 && later.windows(2).all(|w| w[1].0 <= w[0].0 && w[1].1 <= w[0].1), "{at:?}: {later:?}");
            assert!(later[4].0 > first.0 * 0.15 && later[8].0 < first.0 * 0.05, "{at:?}: {first:?} {later:?}");
            assert_eq!(dark(0.9999).0, 0.0);
        }
    }

    /// A flash leaves spots as large as before with softer sides and a little soot close about them: no clods, and no black.
    #[test]
    fn a_flash_leaves_soft_spots() {
        for at in places() {
            let soft: Vec<Line> = as_spots(at, 0.6).into_iter().map(|l| Line { tread: [SPOT, 0], ..l }).collect();
            let ([s, _], [was, _]) = (drawn(&soft, at, 1000), drawn(&as_spots(at, 0.6), at, 1000));
            let many = |s: &Sheet, of: &dyn Fn(usize) -> bool| points(at, 3.0).iter().map(|(p, ..)| index(s, *p)).filter(|i| of(*i)).count() as f32;
            let bare = |s: &Sheet| many(s, &|i| f32::from(s.cover[i]) < EDGE * 255.0);
            let thin = |s: &Sheet| many(s, &|i| (EDGE * 255.0..0.67 * 255.0).contains(&f32::from(s.cover[i])));
            assert!((bare(&s) / bare(&was) - 1.0).abs() < 0.06 && thin(&s) > thin(&was) * 1.8, "{at:?}: {} {}, {} {}", bare(&s), bare(&was), thin(&s), thin(&was));
            assert!((0..s.dirt.len()).all(|i| f32::from(steps(&s, i)) <= SOOT && !s.is_slush(i)) && many(&s, &|i| s.dirt[i] > 0) > 0.0 && was.dirt.iter().all(|d| *d == 0));
            assert!(points(at, 6.0).iter().filter(|(_, far, _)| *far > 2.3).all(|(p, ..)| s.dirt[index(&s, *p)] == 0 && s.cover[index(&s, *p)] == 255));
        }
    }

    /// The soot of an explosion on a bridge takes none of the tracks on the road below it, though the hole's own blocks are the bridge's.
    #[test]
    fn soot_on_a_bridge_leaves_the_road_below_alone() {
        let road: Vec<Line> = [-3.6, 0.4, 3.6].map(|y| Line { a: [-12.0, y], b: [12.0, y], half: 0.3, tread: [0; 2], whose: Whose::Others, ..one([0.0; 2], 1.0) }).into();
        let blast = Line { z: [high(6.0); 2], at: 2000, ..one([0.0; 2], 2.1) };
        let all: Vec<Line> = road.iter().copied().chain([blast]).collect();
        let [s, _] = drawn(&all, [0.0; 2], 2000);
        let [alone, _] = drawn(&road, [0.0; 2], 2000);
        let at = |x: f32, y: f32| index(&s, [x, y].map(|v| (v / STEP).floor() as i64));
        for x in [-3.0, -2.0, 0.0, 1.5, 3.0] {
            for y in [-3.6, 3.6] {
                assert_eq!((s.cover[at(x, y)], s.dirt[at(x, y)]), (alone.cover[at(x, y)], 0), "{x} {y}");
            }
        }
        assert!(s.cover[at(0.0, 1.0)] < 90 && s.height[at(0.0, 1.0) / 4 % 256 + at(0.0, 1.0) / 1024 / 4 * 256] & 0xFFFF == height_key(6.0, 0));
    }

    /// Wheels go through the soot next to the hole down to the ground, and press the snow with a little of it as they press clean snow.
    #[test]
    fn a_track_goes_on_across_it() {
        let wheel = Line { a: [-14.0, 2.6], b: [14.0, 2.6], at: 1500, half: HALF, whose: Whose::Others, pass: Way::new(3).pass(), tread: [0, 9000], ..one([0.0; 2], 1.0) };
        let [s, _] = drawn(&[one([0.0; 2], 2.1), wheel], [0.0; 2], 2000);
        let mut many = [0; 2];
        for i in 0..200 {
            let at = index(&s, [i - 100, (2.6 / STEP) as i64]);
            let (cover, press) = s.seen(at, s.press[at], true);
            assert!(s.press[at] < 60, "{i}: {}", s.press[at]);
            // (Between the two it goes over from the one into the other.)
            if f32::from(steps(&s, at)) >= SOOT_DEEP[1] - 1.0 {
                many[0] += 1;
                assert!(cover <= THINNEST && press == 255, "{i}: {cover} {press}");
            } else if f32::from(steps(&s, at)) <= SOOT_DEEP[0] {
                many[1] += usize::from(steps(&s, at) >= SLUSH);
                assert!(press < 60 && cover == s.cover[at], "{i}: {press}");
            }
        }
        assert!((5..60).contains(&many[0]) && many[1] > 2, "{many:?}");
        // Slush beside a street stays slush under some soot, and has the more of both.
        let of = |had: u8, dirt: u8| s.sooted((255, had), [255, dirt], false, false).1;
        let all = ALL_SLUSH;
        assert_eq!([of(0, 0), of(0, 4), of(4 | all, 0), of(4 | all, 3), of(4 | all, 12), of(1, 3), of(5, 3), of(5, 12)], [0, 4, 4 | all, 4 | all, 12 | all, 3, 5, 12 | all]);
        assert_eq!(of(5, 9), 9 | slush(0.5));
    }

    /// How long one takes in each picture, as it comes and in a picture that is drawn anew.
    #[test]
    #[ignore = "measures"]
    fn how_long_an_explosion_takes() {
        for (name, size) in [("grenade", 2.1), ("car", 3.5)] {
            for (side, fade) in [(NEAR_SIDE, 0.0), (4096, FADE)] {
                let mut took = [Vec::new(), Vec::new()];
                for at in places() {
                    for (took, lines) in took.iter_mut().zip([vec![one(at, size)], as_spots(at, size)]) {
                        let mut s = Sheet::new(at, side, fade, 100_000, 1000);
                        let t = Instant::now();
                        lines.iter().for_each(|l| _ = s.draw(l));
                        took.push(t.elapsed().as_nanos() as f32 / 1e6);
                    }
                }
                let [is, was] = took.map(|mut t| { t.sort_by(f32::total_cmp); t[t.len() / 2] });
                println!("made in: {name}, {side} points: {is:.3} ms, as spots {was:.3} ms");
            }
        }
    }
}
