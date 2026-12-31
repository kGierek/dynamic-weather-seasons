//! The tracks of single vehicles on quiet streets. Where few drive the snow is worn to no ruts, but has the tracks of those who went there last: each with its
//! tyres' pattern, as those of the vehicles about, and all of them over each other where most keep to. They are laid out with the lanes ([`super`]), and seen by how
//! much of the snow is worn there: the last one as soon as any is, those before it only while the snow that fell since has not filled them.

use super::*;

/// So many vehicles' tracks are laid out at the most: one more than a street has traffic.
pub(super) const MANY: usize = drivers::FEW;
/// A track ends where its street gets busy: from so much traffic on down to nothing at the second. But it goes on until the snow is as dirty as it gets there
/// ([`BEGINS_IN`]), and ends over as many m more: so no tracks end side by side before that hides them.
const TO_BUSY: [f32; 2] = [FEW, 6.0];
/// How deep the tracks are, that of the last vehicle first (of 1).
const DEEP: [f32; MANY] = [1.0, 0.9, 0.8, 0.72, 0.64];
/// The last one is there once such a part of what can be worn is, the ones before it each so much later, and wholly after as much more.
const FIRST: f32 = 0.06;
const EACH: f32 = 0.17;
/// In a bend a track is made of straight pieces that are no farther beside the lane's way than this (m).
const BESIDE: f32 = 0.015;
/// A place is kept in so many parts of a m, which a point's place on the map has room for, too.
const FINELY: f32 = 2048.0;

/// A straight piece of the track of one wheel.
#[derive(Clone, Copy, Debug)]
pub(super) struct Track {
    /// From where to where it goes: from its plot's south-west corner to the east and north, in parts of a m ([`FINELY`]).
    ends: [[i16; 2]; 2],
    /// How high it lies in the middle (see [`high`]).
    z: i16,
    /// How far its tyre's pattern had come at both ends (see [`FINE`]).
    come: [u16; 2],
    /// How much of it there is by the street's traffic there, in the lowest 8 bits (of 255). Over them which one it is of those who drove there (3 bits), the last one
    /// first, and how much traffic the street has.
    says: u16,
}

/// The pieces of such tracks on a part of the ground.
struct Laying<'a> {
    floor: &'a Floor<'a>,
    /// The part's first point, as they are counted from the middle of the map, with the block beside it.
    first: [i64; 2],
    to: Vec<(u16, Track)>,
}

/// A place on a lane: how high it is, how much traffic it has, how far on it is from where that is of few ([`Begins`]) and from the lane's beginning (m), and for each vehicle
/// where both its wheels were (m).
struct Station {
    z: f32,
    traffic: f32,
    on: f32,
    far: f64,
    wheels: [[[f32; 2]; 2]; MANY],
}

/// The tracks on the pieces of the lanes that are on this part of the ground, each with the number of its plot. `first`: see [`first_of_all`].
pub(super) fn laid(floor: &Floor, first: [i64; 2], lanes: &[(&Lane, std::ops::Range<usize>)]) -> Vec<(u16, Track)> {
    let mut laying = Laying { floor, first, to: Vec::new() };
    lanes.iter().for_each(|(lane, pieces)| laying.lane(lane, pieces.clone()));
    laying.to
}

impl Laying<'_> {
    fn lane(&mut self, lane: &Lane, pieces: std::ops::Range<usize>) {
        let (p, begins) = (&lane.points, Begins::of(lane));
        let is_quiet = |i: usize| lane.worn[i] > 0.0 && (lane.worn[i] < TO_BUSY[1] || begins.on(begins.far[i], lane.worn[i]) < BEGINS_IN[0] * 2.0);
        if !(pieces.start..=pieces.end).any(is_quiet) {
            return;
        }
        let (mut from, mut far) = (0, 0.0f64);
        // From its beginning on, so that each part of the ground has the same pieces of it.
        while from + 1 < p.len() && from < pieces.end {
            let by = |i: usize| [p[i][0] - p[from][0], p[i][1] - p[from][1]];
            let is_straight = |to: usize| {
                let d = by(to);
                let long = d[0].hypot(d[1]);
                long <= SHAPES && (from + 1..to).all(|i| (by(i)[0] * d[1] - by(i)[1] * d[0]).abs() < BESIDE * long)
            };
            let to = (from + 2..p.len()).take_while(|to| is_straight(*to)).last().unwrap_or(from + 1);
            let long = by(to)[0].hypot(by(to)[1]);
            if to > pieces.start && long > 0.0 && (is_quiet(from) || is_quiet(to)) {
                self.pieces(lane, &begins, [from, to], far);
            }
            (from, far) = (to, far + f64::from(long));
        }
    }

    /// A lane from one of its points to another, between which it goes straight; `far`: how far on that begins (m).
    fn pieces(&mut self, lane: &Lane, begins: &Begins, [a, b]: [usize; 2], far: f64) {
        let p = &lane.points;
        let way = |i: usize, k: usize| {
            let d = [p[k][0] - p[i][0], p[k][1] - p[i][1]];
            let long = d[0].hypot(d[1]).max(1e-6);
            d.map(|v| v / long)
        };
        let own = way(a, b);
        // At a point it goes half round from the one way to the other, so that the pieces before it and behind it end at the same places.
        let at_a_point = |i: usize| {
            let [u, v] = [if i > 0 { way(i - 1, i) } else { own }, if i + 1 < p.len() { way(i, i + 1) } else { own }];
            let (x, y) = (u[0] + v[0], u[1] + v[1]);
            let long = x.hypot(y);
            if long > 0.1 { [x / long, y / long] } else { own }
        };
        let long = (p[b][0] - p[a][0]).hypot(p[b][1] - p[a][1]);
        let parts = (long / SHAPES).ceil().max(1.0) as usize;
        let station = |k: usize| {
            let t = k as f32 / parts as f32;
            let between = |from: f32, to: f32| from + (to - from) * t;
            let way = match k {
                0 => at_a_point(a),
                _ if k == parts => at_a_point(b),
                _ => own,
            };
            let at = [between(p[a][0], p[b][0]), between(p[a][1], p[b][1])];
            let wheels = drivers::singles(at, way, between(lane.which[a], lane.which[b])).map(|sides| sides.map(|off| [at[0] + way[1] * off, at[1] - way[0] * off]));
            let traffic = between(lane.worn[a], lane.worn[b]);
            Station { z: between(p[a][2], p[b][2]), traffic, on: begins.on(between(begins.far[a], begins.far[b]), traffic), far: far + f64::from(long * t), wheels }
        };
        let mut from = station(0);
        for k in 1..=parts {
            let to = station(k);
            self.piece(&from, &to);
            from = to;
        }
    }

    fn piece(&mut self, from: &Station, to: &Station) {
        let (traffic, z) = ((from.traffic + to.traffic) * 0.5, (from.z + to.z) * 0.5);
        let busy = ((TO_BUSY[1] - traffic) / (TO_BUSY[1] - TO_BUSY[0])).max(2.0 - (from.on + to.on) * 0.5 / BEGINS_IN[0]).clamp(0.0, 1.0);
        for nth in 0..MANY {
            let part = (traffic + 1.0 - nth as f32).clamp(0.0, 1.0) * busy * (traffic * 2.0).min(1.0);
            if part <= SEEN {
                break;
            }
            let come = [from.far, to.far].map(|far| (far * f64::from(FINE / TREAD) + nth as f64 * 7919.0).rem_euclid(65536.0) as u16);
            for side in 0..2 {
                // In parts of a m from the first point on.
                let ends = [from, to].map(|s| [0, 1].map(|i| ((f64::from(s.wheels[nth][side][i]) - self.first[i] as f64 * f64::from(STEP)) * f64::from(FINELY)).round() as i64));
                let Some((plot, corner)) = self.plot([0, 1].map(|i| (ends[0][i] + ends[1][i]) / 2), z) else { continue };
                let ends = ends.map(|p| [0, 1].map(|i| (p[i] - corner[i]) as i16));
                let kind = (traffic.round() as u16).clamp(1, FEW_DRIVE as u16);
                self.to.push((plot, Track { ends, z: high(z), come, says: kind << 11 | (nth as u16) << 8 | (part * 255.0) as u16 }));
            }
        }
    }

    /// The plot a place (in parts of a m from the first point on) is on, if that is of this part of the ground, and its corner. And it has to be on this level: where the
    /// ground is not known to be worn by any road it is on the first one.
    fn plot(&self, p: [i64; 2], z: f32) -> Option<(u16, [i64; 2])> {
        const POINT: i64 = (STEP * FINELY) as i64;
        let [x, y] = p.map(|v| v.div_euclid(POINT));
        let own = |v: i64| usize::try_from(v - 4).ok().filter(|v| *v < super::MANY * SIDE).map(|v| v / SIDE);
        let (px, py) = (own(x)?, own(y)?);
        let (block, corner) = (y as usize / 4 * ROW + x as usize / 4, [px, py].map(|v| (v * SIDE + 4) as i64 * POINT));
        let is_other = (self.floor.highs[block] - z).abs() > LEVELS;
        (!is_other && self.floor.is_left(block, z)).then_some(((py * super::MANY + px) as u16, corner))
    }
}

/// How much of the track of one of them there is (of 1) on a street with so much traffic, with so much left of the snow.
fn there(left: &Left, kind: usize, nth: usize) -> f32 {
    let worn = (1.0 - f32::from(left.0[kind]) / 255.0) / (1.0 - Traffic::stays(kind));
    ((worn - FIRST - EACH * nth as f32) / EACH).clamp(0.0, 1.0) * DEEP[nth.min(MANY - 1)]
}

impl Track {
    fn kind(self) -> usize {
        usize::from(self.says >> 11)
    }

    fn nth(self) -> usize {
        usize::from(self.says >> 8 & 7)
    }

    /// How much of it there is by the street's traffic (of 1).
    fn part(self) -> f32 {
        f32::from(self.says as u8) / 255.0
    }
}

/// How much darker the ground is on the average on a street with so much traffic, so far beside the middle of a lane (in steps of `step` m); `dark`: how much darker than
/// all of the snow it is where it is pressed so far (of 1).
pub(super) fn darker<const N: usize>(left: &Left, kind: usize, step: f32, dark: &dyn Fn(u8) -> f32) -> [f32; N] {
    const LOOKS: usize = 40;
    let there: Vec<(usize, f32)> = (0..MANY.min(kind + 1)).map(|nth| (nth, there(left, kind, nth))).filter(|t| t.1 > SEEN).map(|(nth, there)| (nth, there * fades_afar(there))).collect();
    if there.is_empty() {
        return [0.0; N];
    }
    let mut all = [0.0; N];
    for look in 0..LOOKS {
        // Places farther apart than anything goes on for.
        let wheels = drivers::singles([look as f32 * 61.7, 0.0], [1.0, 0.0], (look % 3) as f32);
        for (i, to) in (0..N).flat_map(|i| [(i, 1.0), (i, -1.0)]) {
            let at = (i as f32 + 0.5) * step * to;
            let deep = there.iter().flat_map(|&(nth, there)| wheels[nth].map(|wheel| pressed_at((at - wheel).abs() - drivers::tyre(nth), there))).min();
            all[i] += deep.filter(|deep| *deep < 255).map_or(0.0, dark) * 0.5 / LOOKS as f32;
        }
    }
    all
}

impl Sheet {
    /// Draws the tracks on these plots within the clip; the blocks that have others by that.
    pub(super) fn rolled(&mut self, plots: &[Arc<Plot>], left: &Left) -> Vec<usize> {
        let mut blocks = Vec::new();
        let deeps: [[f32; MANY]; FEW_DRIVE + 1] = std::array::from_fn(|kind| std::array::from_fn(|nth| if kind > 0 { there(left, kind, nth) } else { 0.0 }));
        let west = self.from.map(|v| (v / STEP).round() as i64);
        let near = !self.press.is_empty();
        let Sheet { side, clip, press, tread, deep, height, marked, any, .. } = self;
        let (side, row, to) = (*side, *side / 4, if near { press } else { deep });
        let [left, right, top, bottom] = clip.map(|v| v as i64);
        for p in plots.iter().filter(|p| !p.tracks.is_empty()) {
            // The picture's south-west corner, in points from the plot's. (Its rows go south.)
            let corner = [0, 1].map(|i| west[i] - i64::from(p.at[i]) * SIDE as i64);
            let north = corner[1] + side as i64 - 1;
            let (west, south) = ([left + corner[0], right + corner[0]], [north - bottom, north - top]);
            if west[1] < -32 || west[0] > SIDE as i64 + 32 || south[1] < -32 || south[0] > SIDE as i64 + 32 {
                continue;
            }
            for t in &p.tracks {
                // All in m from the plot's corner, which both have room for just as they are: so a point says the same in each picture.
                let ([a, b], half) = (t.ends.map(|p| p.map(|v| f32::from(v) / FINELY)), drivers::tyre(t.nth()));
                let reach = half + PRESS * 0.5;
                let within = |i: usize, clip: [i64; 2]| {
                    let (lo, hi) = (a[i].min(b[i]) - reach, a[i].max(b[i]) + reach);
                    ((lo / STEP - 0.5).ceil() as i64).max(clip[0])..=((hi / STEP - 0.5).floor() as i64).min(clip[1])
                };
                let (across, up) = (within(0, west), within(1, south));
                let there = deeps[t.kind().min(FEW_DRIVE)][t.nth().min(MANY - 1)] * t.part();
                if there <= SEEN || across.is_empty() || up.is_empty() {
                    continue;
                }
                let there = if near { there } else { there * fades_afar(there) };
                let on_map = |v: [f32; 2]| [0, 1].map(|i| (f64::from(p.at[i]) * f64::from(SPAN) + f64::from(v[i])) as f32);
                let lies = if near {
                    Lies::new(&Line { a: on_map(a), b: on_map(b), at: 0, half, z: [t.z; 2], whose: Whose::Others, pressed: false, pass: 31 << 11 | 1, tread: t.come })
                } else {
                    None
                };
                let d = [b[0] - a[0], b[1] - a[1]];
                let (over, z) = (1.0 / (d[0] * d[0] + d[1] * d[1]).max(1e-6), u64::from(height_key(f32::from(t.z) / PARTS, 0) as u16));
                for v in up {
                    let py = (v as f32 + 0.5) * STEP - a[1];
                    let y = (north - v) as usize;
                    for u in across.clone() {
                        let px = (u as f32 + 0.5) * STEP - a[0];
                        let on = ((px * d[0] + py * d[1]) * over).clamp(0.0, 1.0);
                        let off = [px - d[0] * on, py - d[1] * on];
                        let off = off[0] * off[0] + off[1] * off[1];
                        if off >= reach * reach {
                            continue;
                        }
                        let x = (u - corner[0]) as usize;
                        let (i, block, deep) = (y * side + x, y / 4 * row + x / 4, pressed_at(off.sqrt() - half, there));
                        let had = height[block];
                        if deep == 255 || lies_over(z, had) || lies_over(had, z) {
                            continue;
                        }
                        let mut changed = deep < to[i];
                        to[i] = deep.min(to[i]);
                        if let Some(lies) = &lies {
                            let says = lies.at([u + i64::from(p.at[0]) * SIDE as i64, v + i64::from(p.at[1]) * SIDE as i64], (x + y).is_multiple_of(2), deep);
                            changed |= says < tread[i];
                            tread[i] = says.min(tread[i]);
                        }
                        if !changed {
                            continue;
                        }
                        (marked[block], *any) = (true, true);
                        if had & 0xFFFF == 0 {
                            height[block] = z;
                        }
                        if blocks.last() != Some(&block) {
                            blocks.push(block);
                        }
                    }
                }
            }
        }
        blocks
    }
}

#[cfg(test)]
mod tests {
    use super::super::made::{left_at, ruts, street};
    use super::*;

    /// All that are laid out, and where each begins (m).
    fn tracks(r: &Ruts) -> Vec<([f32; 2], Track)> {
        let of = |p: &Arc<Plot>| p.tracks.iter().map(|t| ([0, 1].map(|i| p.at[i] as f32 * SPAN + f32::from(t.ends[0][i]) / FINELY), *t)).collect::<Vec<_>>();
        r.plots.iter().flat_map(HashMap::values).flat_map(of).collect()
    }

    /// The small picture of this ground about a place.
    fn near(r: Ruts, left: Left, mid: [f32; 2]) -> Sheet {
        let mut store = Store { ruts: r, ..Store::default() };
        store.ruts.left = left;
        let mut sheet = None;
        Sheet::lay(&mut sheet, mid, NEAR_SIDE, 0.0, 100_000, &store.around(mid.map(|v| v - NEAR_SPAN * 0.5), NEAR_SPAN));
        sheet.unwrap()
    }

    fn point(s: &Sheet, p: [f32; 2]) -> Point {
        let [x, y] = [(p[0] - s.from[0]) / STEP, (s.from[1] + s.span() - p[1]) / STEP].map(|v| v as usize);
        s.point(y * s.side + x)
    }

    /// Along a quiet street, wherever the parts of the ground meet, each lane has the tracks of both wheels of all who went there last without a gap: with their pattern, and with all of the snow.
    #[test]
    fn tracks_go_on_without_a_gap() {
        for (from, to) in [([-110.0f32, -83.0], [105.0f32, 71.0]), ([-90.0, 3.0], [90.0, 3.0]), ([31.0, 95.0], [-24.0, -99.0])] {
            goes_on(from, to);
        }
    }

    fn goes_on(from: [f32; 2], to: [f32; 2]) {
        let long = (to[0] - from[0]).hypot(to[1] - from[1]);
        let way = [(to[0] - from[0]) / long, (to[1] - from[1]) / long];
        let s = near(ruts(&[street(from, to, [1, 1], 4)], [0.0; 2], 120.0), left_at(12.0, [0.0; 2], 0.0), [0.0; 2]);
        for (i, side) in (0..900).flat_map(|i| [(i, 1.0f32), (i, -1.0)]) {
            let on = long * 0.5 + (i as f32 - 450.0) * 0.11;
            let own = way.map(|v| v * side);
            let mid = [from[0] + way[0] * on + own[1] * 1.8, from[1] + way[1] * on - own[0] * 1.8];
            for (nth, wheels) in drivers::singles(mid, own, 0.0).into_iter().enumerate() {
                for off in wheels {
                    let p = point(&s, [mid[0] + own[1] * off, mid[1] - own[0] * off]);
                    let deep = f32::from(255 - p.1) / 255.0;
                    assert!(deep > 0.55 * DEEP[nth] - 0.02 && p.3 < SMOOTH && p.0 == 255 && p.6 == 0, "{on} {side} {nth} {off}: {deep}, {:x}, {}", p.3, p.0);
                }
            }
        }
        // Beside the lanes and between them there is nothing.
        let marked = |by: f32| (0..400).map(|i| i as f32 * 0.2 - 40.0).filter(|on| {
            let mid = [0, 1].map(|i| (from[i] + to[i]) * 0.5 + way[i] * on);
            point(&s, [mid[0] + way[1] * by, mid[1] - way[0] * by]).1 < 255
        }).count();
        assert_eq!([-5.0, 0.0, 5.0].map(marked), [0; 3]);
    }

    /// The more traffic a quiet street has the more of them there are, and a busy one has none. The snow that falls fills the older ones first, and the last one last; nothing is seen with all of the snow.
    #[test]
    fn the_last_one_stays_longest() {
        for traffic in 1..=4u8 {
            let r = ruts(&[street([-60.0, 5.0], [60.0, 5.0], [1, 1], traffic), street([-60.0, 45.0], [60.0, 45.0], [2, 2], 9)], [0.0; 2], 100.0);
            // (Where a street ends it gets quiet.)
            let all: Vec<_> = tracks(&r).into_iter().filter(|t| t.0[0].abs() < 40.0).collect();
            assert!(!all.is_empty() && all.iter().all(|t| t.0[1].abs() < 12.0), "{traffic}");
            let most = all.iter().filter(|t| t.1.part() > 0.8).map(|t| t.1.nth()).max().unwrap();
            assert_eq!(most, usize::from(traffic).min(MANY - 1), "{traffic}");
            let mut was = [0.0f32; MANY];
            for left in (0..=255u8).rev() {
                let left = Left([left; KINDS], [true; 2], false);
                let now: [f32; MANY] = std::array::from_fn(|nth| there(&left, usize::from(traffic), nth));
                assert!(now.is_sorted_by(|a, b| a >= b) && now.iter().zip(was).all(|(a, b)| *a >= b), "{traffic}: {now:?} after {was:?}");
                was = now;
            }
            assert!(there(&Left::default(), traffic.into(), 0) == 0.0 && was[usize::from(traffic)] == DEEP[usize::from(traffic)]);
            // At noon after a dry day all are there, and after a night with snow only the last ones.
            let seen = |left: &Left| (0..=usize::from(traffic)).filter(|nth| there(left, traffic.into(), *nth) > SEEN).count();
            let (noon, night) = (seen(&left_at(12.0, [0.0; 2], 0.0)), seen(&left_at(28.0, [20.0, 34.0], 1.0)));
            println!("{traffic}: {noon} at noon, {night} after a night with snow");
            assert!(noon == usize::from(traffic) + 1 && night < noon, "{traffic}: {noon} {night}");
        }
    }

    /// Who drives over them leaves his own track, and takes no snow yet, as on ground nobody drove on.
    #[test]
    fn a_vehicle_goes_over_them() {
        let mut s = near(ruts(&[street([-60.0, 0.0], [60.0, 0.0], [1, 1], 4)], [0.0; 2], 80.0), left_at(12.0, [0.0; 2], 0.0), [0.0; 2]);
        let wheel = drivers::singles([0.0, -1.8], [1.0, 0.0], 0.0)[0][0];
        let at = [0.1, -1.8 - wheel];
        let had = point(&s, at);
        s.draw(&Line { a: [-3.0, at[1]], b: [3.0, at[1]], at: 100_000, half: HALF, z: [0; 2], whose: Whose::Others, pressed: false, pass: Way::new(3).pass(), tread: [0, 9000] });
        let now = point(&s, at);
        assert!(had.1 < 120 && now.1 <= had.1 && now.0 == 255 && now.3 < had.3, "{had:?} {now:?}");
    }

    /// Seen from far off the ground is darker where wheels go, the more the more traffic there is, and is not without tracks.
    #[test]
    fn streets_are_dark_from_afar() {
        let noon = left_at(12.0, [0.0; 2], 0.0);
        let of = |left: &Left, kind| darker::<24>(left, kind, 0.1, &|press| f32::from(255 - press) / 255.0);
        let all: Vec<f32> = (1..=4).map(|kind| of(&noon, kind).iter().sum()).collect();
        assert!(all.is_sorted_by(|a, b| a < b) && all[0] > 1.0, "{all:?}");
        let by = of(&noon, 3);
        assert!(by[7] > by[2] * 1.5 && by[7] > by[13] * 2.0 && by[22] < 0.01, "{by:?}");
        assert_eq!(of(&Left::default(), 3), [0.0; 24]);
    }
}
