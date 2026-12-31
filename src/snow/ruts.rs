//! What traffic does to the snow on a street over the hours: in each lane it wears two ruts, on a busy street down to the
//! asphalt; a quiet one has the tracks of those who went there last ([`wheels`]), and where nobody drives there are none. They are not made of the tracks of
//! the vehicles about, which are few and only near the camera, but laid out from the game's road network ([`super::roads`]) as
//! far as the pictures reach, once for each part of the ground ([`Laid`]). In the same way people leave trails on a pavement
//! ([`super::paths`], [`trails`]) and press the snow under these. How much is left of the snow goes by how much traffic the game gives a
//! street and how many people a pavement, by the hour, and by the snow that falls ([`Traffic`]); so it is the same for all
//! with as much of that, and changes without anything being laid out again. And with them it is laid out where a roof or a bridge keeps the snow off
//! ([`roofs`]).

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

use super::paths::{self, Cell, Pavements};
use super::roads::{Network, Road, Turn, Wide};
use super::streets::{Lane, lanes};
use super::*;

#[path = "trails.rs"]
mod trails;
#[path = "drivers.rs"]
mod drivers;
#[path = "roofs.rs"]
mod roofs;
#[path = "wheels.rs"]
mod wheels;

/// How much traffic a road has: from 0, none, in the game's own steps. From the second on it is how many people walk on a pavement, in
/// steps of the game's, too.
pub(super) const KINDS: usize = 24;
pub(super) const PEOPLE: usize = 16;

/// Points on the side of a plot, and blocks of 4 x 4 of them across it; it is as large as those of [`layer`].
const SIDE: usize = 64;
const ACROSS: usize = SIDE / 4;
const SPAN: f32 = SIDE as f32 * STEP;
/// So many plots across are laid out at once.
const MANY: usize = 8;
const PART: f32 = MANY as f32 * SPAN;
const NONE: u16 = u16::MAX;

/// How far beside the middle of its lane most vehicles' wheels are (m). So far to both sides of that the ground is as dirty as it gets beside what is
/// worn; from there on it is less and less so over so many m more.
const WHEELS: f32 = 0.77;
const HALF_RUT: f32 = 0.46;
const BESIDE_IT: f32 = 0.85;
/// All between a lane's two ruts is as dirty as what is so far from where the wheels go (m).
const BETWEEN: f32 = 0.42;
/// How far from its middle something of a lane is at the most (m).
pub(super) const REACH: f32 = 2.2;
/// How much a place of a lane is worn, from 0 to 1: up to the first of these it only lies beside where wheels go, the nearer the more; from there on it is how
/// many of all who drive there go over it ([`drivers`]).
const LOW: f32 = 0.38;
/// A lane's shape is worked out anew after so many m; between those places it goes over from the one to the other.
const SHAPES: f32 = 3.0;
/// Streaks along the way make it more or less by such a part, the more of all go there, and by a little more where few do; on a quiet street, where the snow
/// is only pressed, by less. What lies beside it is more or less by the first of the last, but no less than such a part of it.
const STREAKY: [f32; 2] = [0.30, 0.12];
const STREAKY_LOW: f32 = 0.10;
const STREAKY_BESIDE: [f32; 2] = [0.22, 0.6];
/// And single lumps by such a part, so that no edge is a clean line.
const LUMPY_EDGES: f32 = 0.10;

/// 4 x 4 points of the ground, or just the height beside some.
struct Block {
    /// How high it lies, as [`height_key`] has it.
    z: u16,
    points: u16,
    /// How much traffic they have; from [`MIXED`] on which one of those that say it for each of theirs.
    kind: u16,
    /// Which one says how much of the snow its points have by what is over them, if that is not all of it.
    kept: u16,
}
const MIXED: u16 = 256;

/// From the south-west corner on to the east and then north, how much each is worn ([`LOW`], of 255; 0: not at all), or how much traffic it has.
type Points = [u8; 16];

/// A square of the ground.
pub(super) struct Plot {
    /// Which one: counted from the middle of the map, east and north.
    at: [i32; 2],
    index: [u16; ACROSS * ACROSS],
    blocks: Vec<Block>,
    points: Vec<Points>,
    mixed: Vec<Points>,
    kept: Vec<Points>,
    /// Those of people on its pavements, by their rank.
    prints: Vec<trails::Print>,
    /// Those of single vehicles on its streets.
    tracks: Vec<wheels::Track>,
}

impl Plot {
    fn bytes(&self) -> usize {
        size_of::<Plot>() + self.blocks.capacity() * size_of::<Block>() + (self.points.capacity() + self.mixed.capacity() + self.kept.capacity()) * size_of::<Points>() + self.prints.capacity() * size_of::<trails::Print>() + self.tracks.capacity() * size_of::<wheels::Track>()
    }

    /// How much traffic a point has, and how much it is worn by that.
    fn point(&self, b: &Block, k: usize) -> Option<(u8, u8)> {
        let near = self.points.get(usize::from(b.points))?[k];
        let kind = if b.kind < MIXED { b.kind as u8 } else { self.mixed.get(usize::from(b.kind - MIXED))?[k] };
        (near > 0).then_some((kind, near))
    }
}

/// A soft pattern for where people's trails are, -1 to 1: it goes from the one to the other over some 11 m.
fn wanders(p: [f32; 2], seed: u32) -> f32 {
    const LUMPS: usize = 96;
    const WHOLE: usize = LUMPS * 32;
    lumps(p.map(|v| (v / STEP).floor().rem_euclid(WHOLE as f32) as usize), [WHOLE; 2], [LUMPS; 2], seed)
}

/// Points and blocks across what is laid out at once, with a block more all round: the heights beside a rut go by those.
const DOTS: usize = MANY * SIDE + 8;
const ROW: usize = DOTS / 4;

/// So many levels of roads, pavements and ground below something are laid out over each other, as in a car park: first the uppermost road there is, and where
/// that is over or below something else, that for itself, and so on.
const FLOORS: usize = 6;

/// How high the blocks are of what is laid out on one level, by those laid out before it.
struct Floor<'a> {
    before: &'a [Vec<f32>],
    highs: Vec<f32>,
    /// Something is left for the next one.
    more: bool,
}

impl Floor<'_> {
    /// Whether something so high in this block is not on a level before this one, nor on none yet.
    fn is_left(&self, block: usize, z: f32) -> bool {
        self.before.iter().all(|highs| (highs[block] - z).abs() > LEVELS)
    }

    /// Takes out what this one has of what lies below something: in each block what is as high as the road there, or where there is none the uppermost.
    fn takes(&mut self, roofed: &mut HashMap<usize, Vec<roofs::Roofed>>) -> HashMap<usize, Points> {
        let mut kept = HashMap::new();
        roofed.retain(|&block, levels| {
            levels.retain(|l| self.is_left(block, l.z));
            let had = self.highs[block];
            let off = |l: &roofs::Roofed| if had.is_nan() { -l.z } else { (l.z - had).abs() };
            let its = (0..levels.len()).min_by(|a, b| off(&levels[*a]).total_cmp(&off(&levels[*b]))).filter(|i| had.is_nan() || off(&levels[*i]) <= LEVELS);
            if let Some(level) = its.map(|i| levels.remove(i)) {
                if had.is_nan() {
                    self.highs[block] = level.z;
                }
                kept.extend(level.kept.map(|k| (block, k)));
            }
            self.more |= !levels.is_empty();
            !levels.is_empty()
        });
        kept
    }
}

/// The plots of a part of the ground (`at`: which one, counted as the plots are) with these lanes and pavements, of each level.
fn plots(at: [i32; 2], lanes: &[(&Lane, std::ops::Range<usize>)], paved: &[&Cell], walk: &dyn Fn(u8) -> u8) -> [Vec<Plot>; FLOORS] {
    let (mut before, mut more) = (Vec::new(), true);
    let mut roofed = roofs::roofed(first_of_all(at), paved);
    std::array::from_fn(|_| {
        if !more {
            return Vec::new();
        }
        let mut floor = Floor { before: &before, highs: vec![f32::NAN; ROW * ROW], more: false };
        let plots = plots_of(at, lanes, paved, walk, &mut roofed, &mut floor);
        let highs;
        (highs, more) = (floor.highs, floor.more);
        before.push(highs);
        plots
    })
}

/// The first point of a part, with the block beside it, as they are counted from the middle of the map.
fn first_of_all(at: [i32; 2]) -> [i64; 2] {
    at.map(|v| i64::from(v) * (MANY * SIDE) as i64 - 4)
}

/// `roofed`: what no level had yet of that.
fn plots_of(at: [i32; 2], lanes: &[(&Lane, std::ops::Range<usize>)], paved: &[&Cell], walk: &dyn Fn(u8) -> u8, roofed: &mut HashMap<usize, Vec<roofs::Roofed>>, floor: &mut Floor) -> Vec<Plot> {
    let first = first_of_all(at);
    let corner = first.map(|v| v as f64 * f64::from(STEP));
    let mut dots = vec![0u16; DOTS * DOTS];
    lanes.iter().for_each(|(lane, pieces)| draw(&mut dots, floor, corner, lane, pieces.clone()));
    let mut tracks: Vec<Vec<wheels::Track>> = (0..MANY * MANY).map(|_| Vec::new()).collect();
    wheels::laid(floor, first, lanes).into_iter().for_each(|(plot, track)| tracks[usize::from(plot)].push(track));
    // Of each plot in turn those of people who walk there.
    let mut prints: Vec<Vec<trails::Print>> = vec![Vec::new(); MANY * MANY];
    let walked = if paved.is_empty() { Vec::new() } else { tread(&mut dots, floor, first, paved, walk) };
    walked.into_iter().for_each(|(plot, print)| prints[usize::from(plot)].push(print));
    let kept = floor.takes(roofed);
    let highs = &floor.highs;
    // Beside those that have something the height is needed, too.
    let there: Vec<usize> = (0..ROW * ROW).filter(|i| !highs[*i].is_nan()).collect();
    let mut beside = highs.clone();
    for i in there {
        let [x, y] = [i % ROW, i / ROW];
        for n in (y.saturating_sub(1)..(y + 2).min(ROW)).flat_map(|y| (x.saturating_sub(1)..(x + 2).min(ROW)).map(move |x| y * ROW + x)) {
            if beside[n].is_nan() {
                beside[n] = highs[i];
            }
        }
    }
    let mut one = |x: usize, y: usize| {
        let mut prints = std::mem::take(&mut prints[y * MANY + x]);
        prints.sort_by(|a, b| a.rank().total_cmp(&b.rank()));
        prints.shrink_to_fit();
        let mut tracks = std::mem::take(&mut tracks[y * MANY + x]);
        tracks.shrink_to_fit();
        let mut plot = Plot { at: [at[0] * MANY as i32 + x as i32, at[1] * MANY as i32 + y as i32], index: [NONE; ACROSS * ACROSS], blocks: Vec::new(), points: Vec::new(), mixed: Vec::new(), kept: Vec::new(), prints, tracks };
        for b in 0..ACROSS * ACROSS {
            let [bx, by] = [1 + x * ACROSS + b % ACROSS, 1 + y * ACROSS + b / ACROSS];
            let high = beside[by * ROW + bx];
            if !high.is_nan() {
                let all: [u16; 16] = std::array::from_fn(|k| dots[(by * 4 + k / 4) * DOTS + bx * 4 + k % 4]);
                let (mut points, mut kind) = (NONE, 0);
                if let Some(some) = all.iter().find(|p| **p != 0) {
                    (points, kind) = (plot.points.len() as u16, some >> 8);
                    plot.points.push(all.map(|p| p as u8));
                    if all.iter().any(|p| *p != 0 && p >> 8 != kind) {
                        kind = MIXED + plot.mixed.len() as u16;
                        plot.mixed.push(all.map(|p| (p >> 8) as u8));
                    }
                }
                // (Most have none of the snow: those share one.)
                let kept = kept.get(&(by * ROW + bx)).map_or(NONE, |k| {
                    let had = plot.kept.iter().position(|h| h == k).filter(|_| *k == [0; 16]);
                    had.unwrap_or_else(|| {
                        plot.kept.push(*k);
                        plot.kept.len() - 1
                    }) as u16
                });
                plot.index[b] = plot.blocks.len() as u16;
                plot.blocks.push(Block { z: height_key(high, 0) as u16, points, kind, kept });
            }
        }
        (plot.blocks.shrink_to_fit(), plot.points.shrink_to_fit(), plot.mixed.shrink_to_fit(), plot.kept.shrink_to_fit()).0;
        plot
    };
    (0..MANY * MANY).map(|i| one(i % MANY, i / MANY)).filter(|p| !p.blocks.is_empty()).collect()
}

/// How much what wears a point counts, by how much traffic its road has and by how much it is worn: a point has what counts the most.
/// (Between the ruts of a busy street the snow is thinner than in those of a quiet one.) No rut ends where the snow beside another one is dirty; but
/// those of up to so much traffic, where there are only the tracks of single vehicles and the snow stays clean, do so on any street with more: clean snow would be there in strips. On one
/// with at least as much as the second all of it is dirty by day, but for the outermost part of that, and counts more than the edge of another rut.
const FEW_DRIVE: usize = 4;
const SLUSHY: usize = 7;
const OUTERMOST: f32 = 0.10;
static COUNTS: LazyLock<[[f32; 256]; PEOPLE]> = LazyLock::new(|| {
    std::array::from_fn(|kind| {
        let much = 8.0 + (kind as f32).powi(2);
        std::array::from_fn(|n| {
            let worn = n as f32 / 255.0;
            let by = ((worn - LOW) / (1.0 - LOW)).max(0.0);
            if kind <= FEW_DRIVE {
                return (worn + by * 18.0) * much * 1e-4;
            }
            worn * much + by * (5000.0 + 600.0 * kind as f32) + if kind >= SLUSHY && worn >= OUTERMOST { 1000.0 } else { 0.0 }
        })
    })
});

/// With no more traffic than this there are only tracks in the snow. Where a lane goes over from that to more its wear begins with nothing: up to the first of these (m)
/// farther on it gets as dirty as it is between its ruts, on the whole of its width, and from there on to the second they wear down. Streaks have that begin by about so much
/// sooner or later. So no line goes across the lane, and no clean snow lies next to what is worn.
const FEW: f32 = FEW_DRIVE as f32 + 0.5;
const BEGINS_IN: [f32; 2] = [3.5, 6.0];
const IN_TONGUES: f32 = 0.6;

/// Where along a lane its traffic goes over from few to more, or back: how far on each of its points is and each such place (m).
struct Begins {
    far: Vec<f32>,
    there: Vec<f32>,
}

impl Begins {
    fn of(lane: &Lane) -> Begins {
        let mut to = Begins { far: vec![0.0], there: Vec::new() };
        for (p, worn) in lane.points.windows(2).zip(lane.worn.windows(2)) {
            let (from, long) = (to.far[to.far.len() - 1], (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]));
            let [a, b] = [worn[0] - FEW, worn[1] - FEW];
            if (a > 0.0) != (b > 0.0) {
                to.there.push(from + long * a / (a - b));
            }
            to.far.push(from + long);
        }
        to
    }

    /// How far on from the nearest of them it is (m, if that is no more than twice what is needed) where so many drive; less than nothing where these are few.
    fn on(&self, far: f32, traffic: f32) -> f32 {
        let off = self.there.iter().fold(BEGINS_IN[1] * 2.0, |least, there| least.min((far - there).abs()));
        if traffic > FEW { off } else { -off }
    }
}

/// A place on a lane, how much traffic there is, how far on that is from where it is that of few ([`Begins`]), and how it wears the snow across the lane.
struct Place {
    at: [f32; 3],
    traffic: f32,
    on: f32,
    across: drivers::Across,
}

/// Draws pieces of a lane into the points: each has what wears it most.
fn draw(dots: &mut [u16], floor: &mut Floor, corner: [f64; 2], lane: &Lane, pieces: std::ops::Range<usize>) {
    let (p, reach) = (&lane.points, f64::from(REACH) + 0.5);
    let on = |a: [f32; 3], b: [f32; 3]| (0..2).all(|i| f64::from(a[i].min(b[i])) - reach < corner[i] + DOTS as f64 * f64::from(STEP) && f64::from(a[i].max(b[i])) + reach > corner[i]);
    let (begins, mut last) = (Begins::of(lane), None::<(usize, Place)>);
    for i in pieces {
        let (a, b, long) = (p[i], p[i + 1], (p[i + 1][0] - p[i][0]).hypot(p[i + 1][1] - p[i][1]));
        if long <= 0.0 || !on(a, b) {
            continue;
        }
        let (parts, way) = ((long / SHAPES).ceil().max(1.0) as usize, [(b[0] - a[0]) / long, (b[1] - a[1]) / long]);
        let place = |k: usize| {
            let t = k as f32 / parts as f32;
            let between = |v: &[f32]| v[i] + (v[i + 1] - v[i]) * t;
            let (at, traffic) = ([0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * t), between(&lane.worn));
            let across = drivers::across([at[0], at[1]], way, between(&lane.which), drivers::quiet(traffic));
            Place { at, traffic, on: begins.on(between(&begins.far), traffic), across }
        };
        let mut from = last.take().filter(|l| l.0 == i).map_or_else(|| place(0), |l| l.1);
        for k in 1..=parts {
            let to = place(k);
            if on(from.at, to.at) {
                draw_piece(dots, floor, corner, &from, &to);
            }
            from = to;
        }
        last = Some((i + 1, from));
    }
}

/// The same between two places so near to each other that the lane is straight there.
fn draw_piece(dots: &mut [u16], floor: &mut Floor, corner: [f64; 2], from: &Place, last: &Place) {
    let to = |p: [f32; 3]| [0, 1].map(|i| ((f64::from(p[i]) - corner[i]) / f64::from(STEP) - 0.5) as f32);
    let (p, q) = (to(from.at), to(last.at));
    let d = [q[0] - p[0], q[1] - p[1]];
    let long = d[0].hypot(d[1]);
    let (way, reach) = ([d[0] / long, d[1] / long], REACH / STEP);
    let (streaks, quietness, even) = (drivers::Streaks::along(way), [from, last].map(|p| drivers::quiet(p.traffic)), from.traffic == last.traffic && from.traffic.fract() == 0.0);
    let first = [0, 1].map(|i| ((corner[i] / f64::from(STEP)).round() as i64).rem_euclid(GRAIN as i64) as usize);
    let rows = |v: f32| v.clamp(0.0, DOTS as f32 - 1.0) as usize;
    let reaches = [0, 1].map(|i| reach * way[1 - i].abs() + 2.0);
    for y in rows(p[1].min(q[1]) - reaches[1])..=rows(p[1].max(q[1]) + reaches[1]) {
        // Where this row is no farther beside the lane than that, and between the piece's ends: a point beyond them the next one has it, with a little of both.
        let up = y as f32 - p[1];
        let (mut lo, mut hi) = (-p[0], DOTS as f32 - 1.0 - p[0]);
        for (by, least, most) in [(way[1], up * way[0] - reach, up * way[0] + reach), (way[0], -1.0 - up * way[1], long + 1.0 - up * way[1])] {
            if by.abs() > 1e-4 {
                let ends = [least / by, most / by];
                (lo, hi) = (lo.max(ends[0].min(ends[1])), hi.min(ends[0].max(ends[1])));
            } else if least > 0.0 || most < 0.0 {
                hi = f32::MIN;
            }
        }
        let (lo, hi) = ((p[0] + lo).ceil(), (p[0] + hi).floor());
        if lo > hi {
            continue;
        }
        let row = (y + first[1]) % GRAIN * GRAIN;
        for x in rows(lo)..=rows(hi) {
            let off = x as f32 - p[0];
            let t = ((off * way[0] + up * way[1]) / long).clamp(0.0, 1.0);
            let beside = (off * way[1] - up * way[0]) * STEP;
            let (ground, traffic) = (row + (x + first[0]) % GRAIN, from.traffic + (last.traffic - from.traffic) * t);
            let (streak, quiet) = (streaks.at(ground), quietness[0] + (quietness[1] - quietness[0]) * t);
            let worn = drivers::between([&from.across, &last.across], beside, t);
            // Beside where they go on a quiet street nothing is to be known of the ground.
            let on = from.on + (last.on - from.on) * t + IN_TONGUES * streak;
            let is_pressed = on <= 0.0;
            if is_pressed && worn <= LOW {
                continue;
            }
            let most = if is_pressed { 1.0 } else if on < BEGINS_IN[0] { LOW * on / BEGINS_IN[0] } else { LOW + (1.0 - LOW) * (on - BEGINS_IN[0]) / (BEGINS_IN[1] - BEGINS_IN[0]) };
            let worn = uneven(worn, streak, EDGE_LUMPS[ground], quiet).min(most);
            // Between two of the game's steps some places have the one and some the other; but nowhere is it both dirty and only pressed.
            let kind = if even { traffic } else { (traffic + UNEVEN_STEPS[ground]).round() }.clamp(0.0, PEOPLE as f32 - 1.0);
            let kind = if is_pressed { kind.min(FEW_DRIVE as f32) } else { kind.max(FEW_DRIVE as f32 + 1.0) } as u16;
            let by = (worn * 255.0) as u16;
            let least = if is_pressed { (LOW * 255.0) as u16 + 4 } else { 4 };
            if kind == 0 || by < least {
                continue;
            }
            let (block, z) = (y / 4 * ROW + x / 4, from.at[2] + (last.at[2] - from.at[2]) * t);
            if !floor.is_left(block, z) {
                continue;
            }
            let had = floor.highs[block];
            if (had - z).abs() > LEVELS {
                floor.more = true;
            }
            if had - z > LEVELS {
                continue; // another road over it
            }
            if had.is_nan() || z - had > LEVELS {
                floor.highs[block] = z;
                let first = y / 4 * 4 * DOTS + x / 4 * 4;
                (0..4).for_each(|k| dots[first + k * DOTS..first + k * DOTS + 4].fill(0));
            }
            let dot = &mut dots[y * DOTS + x];
            let weight = |v: u16| COUNTS[usize::from(v >> 8) % PEOPLE][usize::from(v & 255)];
            let new = kind << 8 | by;
            if weight(new) > weight(*dot) {
                *dot = new;
            }
        }
    }
}

/// How much a place is worn with the streaks and the lumps there, both mostly from -1 to 1.
fn uneven(worn: f32, streak: f32, lump: f32, quiet: f32) -> f32 {
    let by = (worn - LOW) / (1.0 - LOW);
    if by <= 0.0 {
        return (worn * (1.0 + STREAKY_BESIDE[0] * streak).max(STREAKY_BESIDE[1])).min(LOW);
    }
    let much = STREAKY[0] + (STREAKY[1] - STREAKY[0]) * quiet;
    LOW + (1.0 - LOW) * (by * (1.0 + much * streak + LUMPY_EDGES * lump) + STREAKY_LOW * much * streak).clamp(0.0, 1.0)
}

/// Small lumps, of 0.35 m and less: mostly -1 to 1.
static EDGE_LUMPS: LazyLock<Vec<f32>> = LazyLock::new(|| {
    let of = |i: usize, size: usize, seed: u32| lumps([i % GRAIN, i / GRAIN], [GRAIN; 2], [size; 2], seed);
    (0..GRAIN * GRAIN).map(|i| (of(i, 4, 71) + of(i, 2, 72)) * 0.8).collect()
});

/// How far from the edge of a pavement nobody goes out of the way of what is beside it (points): as far in it counts as its middle. So many points
/// are looked at all round, for the edges there and the ways of those who walk along them.
const FREE: usize = 24;
const ROUND_IT: usize = FREE * 2;
const WIDE: usize = DOTS + ROUND_IT * 2;
/// Where a lane's wheels go about so near (m) nobody walks, nor anywhere between them. (Farther off is only the dirty snow beside them.)
#[cfg(test)]
const NO_WALK: f32 = 0.8;
const ON_LANE: u16 = (LOW * STREAKY_BESIDE[1] * 255.0) as u16 - 1;
/// Of a pavement's point: its block has the height of a road over it or below it, so the pavement is on another level there.
const OTHER: u8 = 0x80;

/// Has the points of these pavements trodden where no lane is: each says after how many walkers it is packed, in the steps of a rank ([`trails`]).
/// `first`: the first of the points, as they are counted from the middle of the map; `walk`: how many people there are where so many are said to be. The
/// prints of those who walk there, each with the number of its plot.
fn tread(dots: &mut [u16], floor: &mut Floor, first: [i64; 2], paved: &[&Cell], walk: &dyn Fn(u8) -> u8) -> Vec<(u16, trails::Print)> {
    let corner = first.map(|v| v as f64 * f64::from(STEP));
    let to = |p: [f32; 3]| [0, 1].map(|i| ((f64::from(p[i]) - corner[i]) / f64::from(STEP) - 0.5) as f32 + ROUND_IT as f32);
    // How many people there are, from 1 on, and how far the edge is (in points).
    let (mut mask, mut far) = (vec![0u8; WIDE * WIDE], vec![0.0f32; WIDE * WIDE]);
    let mut c: Vec<[f32; 2]> = Vec::new();
    for (people, corners) in paved.iter().flat_map(|c| c.pavements()) {
        let people = walk(people);
        c.clear();
        c.extend(corners.iter().map(|c| to(*c)));
        let [[x0, x1], [y0, y1]] = [0, 1].map(|i| c.iter().fold([f32::MAX, f32::MIN], |[lo, hi], c| [lo.min(c[i]), hi.max(c[i])]));
        if x1 < 0.0 || y1 < 0.0 || x0 > WIDE as f32 - 1.0 || y0 > WIDE as f32 - 1.0 {
            continue;
        }
        // It is flat: how high it is goes by three of its corners that are not in a line.
        let (a, high) = (corners[0], (1..c.len() - 1).max_by(|i, k| area(&c, *i).total_cmp(&area(&c, *k))).unwrap_or(1));
        let (u, v) = ([0, 1, 2].map(|i| corners[high][i] - a[i]), [0, 1, 2].map(|i| corners[high + 1][i] - a[i]));
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let slope = if n[2].abs() > 1e-4 { [-n[0] / n[2], -n[1] / n[2]] } else { [0.0; 2] };
        for y in y0.ceil().max(0.0) as usize..=(y1.floor().min(WIDE as f32 - 1.0)) as usize {
            // Where the row crosses its sides; it has no dents.
            let (mut lo, mut hi) = (f32::MAX, f32::MIN);
            for (i, a) in c.iter().enumerate() {
                let (b, at) = (c[(i + 1) % c.len()], y as f32);
                if (a[1] <= at) != (b[1] <= at) || a[1] == at {
                    let x = if a[1] == b[1] { a[0] } else { a[0] + (at - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) };
                    (lo, hi) = (lo.min(x), hi.max(x));
                }
            }
            // (A little more, so that nothing is left out between two of them.)
            let (lo, hi) = ((lo - 0.05).ceil().max(0.0), (hi + 0.05).floor().min(WIDE as f32 - 1.0));
            if lo > hi {
                continue;
            }
            for x in lo as usize..=hi as usize {
                let (i, mut says) = (y * WIDE + x, people + 1);
                let own = |v: usize| v.checked_sub(ROUND_IT).filter(|v| *v < DOTS);
                if let (Some(dx), Some(dy)) = (own(x), own(y)) {
                    let block = dy / 4 * ROW + dx / 4;
                    let by = [0, 1].map(|i| (corner[i] + ([dx, dy][i] as f64 + 0.5) * f64::from(STEP)) as f32 - a[i]);
                    let z = a[2] + slope[0] * by[0] + slope[1] * by[1];
                    if !floor.is_left(block, z) {
                        says |= OTHER;
                    } else if floor.highs[block].is_nan() {
                        floor.highs[block] = z;
                    } else if (floor.highs[block] - z).abs() > LEVELS {
                        (says, floor.more) = (says | OTHER, true);
                    }
                }
                far[i] = FREE as f32;
                if says < OTHER || mask[i] == 0 {
                    mask[i] = says;
                }
            }
        }
    }
    no_gaps(&mut mask, &mut far);
    // All that are pavement, but for those on the outermost rows: most of the ground is none.
    let mut there: Vec<usize> = Vec::new();
    for from in (1..WIDE - 1).flat_map(|y| (0..WIDE).step_by(8).map(move |x| y * WIDE + x)).filter(|i| mask[*i..i + 8] != [0; 8]) {
        there.extend((from..from + 8).filter(|i| mask[*i] > 0 && (1..WIDE - 1).contains(&(i % WIDE))));
    }
    if there.is_empty() {
        return Vec::new();
    }
    // There and back over all of it, each from those it has looked at. (Beyond the points nothing is known: that is no edge.)
    let step = |far: &mut [f32], i: usize, of: [(isize, f32); 4]| {
        far[i] = of.iter().fold(far[i], |least, (by, d)| least.min(far[(i as isize + by) as usize] + d));
    };
    let (row, across) = (WIDE as isize, std::f32::consts::SQRT_2);
    there.iter().for_each(|i| step(&mut far, *i, [(-1, 1.0), (-row, 1.0), (-row - 1, across), (-row + 1, across)]));
    there.iter().rev().for_each(|i| step(&mut far, *i, [(1, 1.0), (row, 1.0), (row + 1, across), (row - 1, across)]));
    let own = |v: usize| v.checked_sub(ROUND_IT).filter(|v| *v < DOTS);
    for i in there {
        let (Some(x), Some(y)) = (own(i % WIDE), own(i / WIDE)) else { continue };
        let dot = &mut dots[y * DOTS + x];
        if mask[i] < OTHER && *dot & 255 <= ON_LANE {
            *dot = (PEOPLE as u16 + u16::from(mask[i]) - 1) << 8 | 255;
        }
    }
    let on = |[x, y]: [usize; 2]| (dots[own(y)? * DOTS + own(x)?] >> 8).checked_sub(PEOPLE as u16).map(|people| people as u8);
    let laid = trails::laid(&far, WIDE, first.map(|v| v - ROUND_IT as i64), ROUND_IT + 4, &on);
    for (i, dot) in dots.iter_mut().enumerate().filter(|(_, dot)| usize::from(**dot >> 8) >= PEOPLE) {
        if let (Some(x), Some(y)) = ((i % DOTS).checked_sub(4), (i / DOTS).checked_sub(4)) && x.max(y) < MANY * SIDE {
            *dot = *dot & 0xFF00 | u16::from(laid.packed_at([x, y]));
        }
    }
    laid.prints
}

/// Between pavements there is no gap that is no wider than this (points): people walk over it.
const GAP: usize = 5;

/// Has the points in such a gap be as those before it, along each row and each column.
fn no_gaps(mask: &mut [u8], far: &mut [f32]) {
    for by in [1, WIDE] {
        for from in (0..WIDE * WIDE).step_by(8) {
            // Eight at once, as hardly any of them is the last before a gap.
            if from + by + 8 > mask.len() || mask[from..from + 8] == mask[from + by..from + by + 8] {
                continue;
            }
            for i in from..from + 8 {
                let on = if by == 1 { WIDE - 1 - i % WIDE } else { WIDE - 1 - i / WIDE };
                if on > 0 && mask[i] > 0 && mask[i + by] == 0 && let Some(ends) = (2..=on.min(GAP + 1)).find(|k| mask[i + k * by] > 0) {
                    (1..ends).for_each(|k| (mask[i + k * by], far[i + k * by]) = (mask[i], FREE as f32));
                }
            }
        }
    }
}

/// Twice the area between the first corner and two that follow each other.
fn area(c: &[[f32; 2]], i: usize) -> f32 {
    ((c[i][0] - c[0][0]) * (c[i + 1][1] - c[0][1]) - (c[i][1] - c[0][1]) * (c[i + 1][0] - c[0][0])).abs()
}

// ---- How much is left of the snow there -----------------------------------------------------------------------------------

/// How much of the snow is left in the ruts, by how much traffic a road has, and on pavements: 255 as it fell, 0 worn down to the ground.
/// And whether the ground is seen there then, or the snow only pressed all the way down; and whether that beside it is dirty where it is. The last: none
/// lies below a roof.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Left(pub(super) [u8; KINDS], [bool; 2], bool);

impl Default for Left {
    fn default() -> Left {
        Left([255; KINDS], [false; 2], false)
    }
}

impl Left {
    /// Whether what was drawn with this looks another way than it would with that.
    pub(super) fn differs(&self, from: &Left) -> bool {
        (self.1, self.2) != (from.1, from.2) || self.0.iter().zip(from.0).any(|(a, b)| a.abs_diff(b) >= 3)
    }

    /// The same with snow below roofs or without.
    pub(super) fn roofs(self, none: bool) -> Left {
        Left(self.0, self.1, none)
    }

    /// Whether the pass shows how dirty snow is.
    pub(super) fn slush(&self) -> bool {
        self.1[1]
    }
}

/// How much of it an hour of the day's traffic takes on the busiest roads (of 1), and how it goes with less.
const TAKES: f32 = 6.0;
const LESS: f32 = 1.7;
/// Few cars only pack the snow: so much of it stays with each kind of road, whatever they do. It is more by this much for the least,
/// and none from the second kind on.
const STAYS: [f32; 2] = [0.78, 9.0];
/// The same of people on pavements, where it is the part nobody trod on: where the game puts none so much of it stays, and from this much with the
/// fewest people on down to nothing with the most. At night there are fewer of them than there is traffic, by this power of it.
const PEOPLE_TAKE: f32 = 2.2;
const FEWER: f32 = 1.2;
const NOBODY_LEAVES: f32 = 0.92;
const PEOPLE_LEAVE: f32 = 0.72;
const BY_DAY: f32 = 1.5;
/// How much traffic there is at each hour, against the most.
const HOURS: [f32; 24] = [0.14, 0.10, 0.08, 0.08, 0.10, 0.22, 0.55, 0.95, 1.0, 0.9, 0.85, 0.9, 0.95, 0.95, 0.95, 1.0, 1.0, 1.0, 0.95, 0.8, 0.65, 0.5, 0.35, 0.22];
/// So much of the snow that is missing comes back with each hour of snowfall, by how hard it snows (1: heavy snow). Before it is known
/// how long it has lain there it is as if it had snowed for the first part of the time.
const FALLS: f32 = 0.30;
const BEFORE: f32 = 0.35;
/// The game's clock is followed in steps of no more than this (s). Over more than the second it is begun again.
const MINUTES: i64 = 10 * 60;
const JUMPS: i64 = 3 * 24 * 3600;
/// Within so long (s) nobody sees the clock move: the night was slept through. It snows then.
const SLEPT: i64 = 2 * 3600;
const AT_NIGHT: f32 = 0.8;

/// The traffic on all roads, by the game's clock.
#[derive(Default)]
pub(super) struct Traffic {
    left: Option<[f32; KINDS]>,
    clock: i64,
}

impl Traffic {
    /// Of the snow that fell on a road with so much traffic this much stays.
    fn stays(kind: usize) -> f32 {
        match kind {
            0 => 1.0,
            PEOPLE => NOBODY_LEAVES,
            PEOPLE.. => PEOPLE_LEAVE * (1.0 - (kind - PEOPLE) as f32 / (KINDS - PEOPLE - 1) as f32),
            _ => STAYS[0] * (1.0 - (kind as f32 - 1.0) / (STAYS[1] - 1.0)).max(0.0),
        }
    }

    /// So much of the rest goes in an hour (of 1) with so `much` traffic against the most.
    fn takes(kind: usize, much: f32) -> f32 {
        if kind < PEOPLE {
            TAKES * (kind as f32 / (PEOPLE - 1) as f32).powf(LESS) * much
        } else {
            PEOPLE_TAKE * ((kind - PEOPLE + 1) as f32 / (KINDS - PEOPLE) as f32).powf(FEWER) * much.powf(BY_DAY)
        }
    }

    /// So many seconds go by from this time on.
    fn passes(left: &mut [f32; KINDS], clock: i64, seconds: i64, snows: f32) {
        let hour = clock.rem_euclid(24 * 3600) as f32 / 3600.0;
        let (h, on) = (hour as usize % 24, hour.fract());
        let much = HOURS[h] + (HOURS[(h + 1) % 24] - HOURS[h]) * on;
        let hours = seconds as f32 / 3600.0;
        for (kind, left) in left.iter_mut().enumerate() {
            let (takes, stays) = (Self::takes(kind, much), Self::stays(kind));
            let falls = FALLS * snows;
            // What it would come to, and how fast it goes there.
            let all = takes + falls;
            if all <= 0.0 {
                continue;
            }
            let to = ((takes * stays.min(*left) + falls) / all).clamp(0.0, 1.0);
            *left = to + (*left - to) * (-all * hours).exp();
        }
    }

    /// Looked at now and then: it is this late in the game (s), and snows so hard (1: heavy snow, 0: not at all). How much is left; `looks`: whether
    /// the ground is seen where that is nothing, and whether the snow beside it is dirty then.
    pub(super) fn goes_on(&mut self, clock: i64, snows: f32, looks: [bool; 2]) -> Left {
        let since = clock - self.clock;
        let left = match &mut self.left {
            Some(left) if (0..JUMPS).contains(&since) => {
                let snows = if since > SLEPT { snows.max(AT_NIGHT) } else { snows };
                let mut at = self.clock;
                while at < clock {
                    let by = (clock - at).min(MINUTES);
                    Self::passes(left, at, by, snows);
                    at += by;
                }
                left
            }
            left => {
                // As if it had lain there for a day.
                let mut all = [1.0; KINDS];
                (0..24 * 6).for_each(|i| Self::passes(&mut all, clock - (24 * 6 - i) * MINUTES, MINUTES, snows.max(BEFORE)));
                left.insert(all)
            }
        };
        self.clock = clock;
        Left(left.map(|v| (v * 255.0).round() as u8), looks, false)
    }

    /// No snow lies any more: the next is new.
    pub(super) fn ends(&mut self) {
        self.left = None;
    }
}

// ---- How it looks ---------------------------------------------------------------------------------------------------------

/// How much a point is worn, and the pattern of the ground, in so many steps.
const WEARS: usize = 128;
const PATTERN: usize = 16;
/// Of the snow where all drive so much is left; where fewer do it is that to the power of their part. With less of it than the first of these the ground is
/// bare, up to the second the snow is thin, and with more it covers the ground, as from a cover of [`NOT_THIN`] on. (In the small picture that goes on rising
/// up to this, by so much for all of it: so the edge is where it is also between two points, and not in steps of them.)
const BARE: [f32; 2] = [0.24, 0.52];
const RISES: f32 = 0.77;
const NOT_THIN: f32 = 0.49;
const WHOLE_AT: f32 = 0.75;
/// Where snow is not to look dirty, or not to be worn to the ground, it is only pressed: from the second of these parts of all on and wholly at the first, by the first of
/// the others (of 1) and by up to the second more where nothing is left of it, and more or less by the third by the pattern. It is so deep once such a part
/// of all the snow is gone.
const PRESSED: [f32; 2] = [0.75, 0.08];
const DEPTH: [f32; 3] = [0.55, 0.45, 0.05];
const IS_PRESSED: f32 = 0.09;
/// Else it is dirty, the more the more of it is gone, wholly with so much of it: about so much of [`DIRTS`] where it lies beside what is worn, by up to the
/// second more where most of all drive, and more or less by the third by the pattern. In the small picture it is in lumps, more or less by the last.
/// Once that is slush what rolls there leaves no dent ([`ALL_SLUSH`]), on the whole of a lane at once: from the first of the next parts of what lies beside what is
/// worn on, and wholly from the second on.
const DIRTY_AT: f32 = 0.6;
const SLUSH_FROM: [f32; 2] = [0.3, 0.8];
const DIRT: [f32; 3] = [0.80, 0.35, 0.24];
const LUMPY: f32 = 0.25;
/// It is on a street with more traffic than [`FEW_DRIVE`], at once so much that it is slush, and the more the more there is: from none at the first of these on
/// to all of it at the second.
const DIRTIES: [f32; 2] = [3.0, 9.0];
/// Soft lumps at a point of a pattern that repeats after [`GRAIN`] of them, about -1 to 1. Three patterns with corners turned another way each make
/// it up, the first with lumps of 1.9 m, the next ones smaller by 1.4 and 2.2: none of its edges goes along the points.
fn soft(i: usize, by: [f32; 3], seed: u32) -> f32 {
    let (x, y) = (i % GRAIN, i / GRAIN);
    let turned = [[x, y], [x + y, x + GRAIN - y], [x + 2 * y, 2 * x + GRAIN - y]];
    (0..3).map(|k| lumps(turned[k].map(|v| v % GRAIN), [GRAIN; 2], [16; 2], seed + k as u32) * by[k]).sum()
}

/// The step of that pattern at a place: lumps, as finer ones would have the edges uneven by as much as the points are apart. It repeats every 30 m.
static PATTERNS: LazyLock<Vec<u8>> = LazyLock::new(|| (0..GRAIN * GRAIN).map(|i| ((soft(i, [0.4, 0.55, 0.45], 7).clamp(-1.0, 0.999) + 1.0) * 0.5 * PATTERN as f32) as u8).collect());

/// How much more or less of a step of traffic counts at a place: lumps of 2 m.
static UNEVEN_STEPS: LazyLock<Vec<f32>> = LazyLock::new(|| (0..GRAIN * GRAIN).map(|i| (soft(i, [0.35, 0.3, 0.2], 61) * 0.9).clamp(-0.49, 0.49)).collect());

/// The cover of a point, how it is pressed and how dirty it is ([`DIRTS`]), by the kind of its road, by how much it is worn, and by the pattern.
struct Looks(Vec<[u8; 3]>);

/// What the snow of a point looks like in the large picture, where that is no thin snow for the pass near by: by the red of its cover, from the first that is none on to the one
/// from which on all of the snow is there, and by how dirty it is, one of the large picture's own steps ([`dirty`]). Each is that whose light is nearest to what the pass gives back
/// near by for the same place, seen by the same angle and as large, with the snow's usual strength.
const WHOLE_FAR: u16 = 17;
const LIKE: [[u8; DIRTS as usize + 1]; 7] = [
    [5, 5, 5, 5, 5, 6, 6, 6, 6, 6, 7, 7, 8, 8, 8, 8],
    [3, 3, 3, 4, 4, 4, 5, 5, 5, 6, 6, 6, 6, 7, 8, 8],
    [2, 2, 2, 3, 3, 4, 4, 4, 5, 5, 5, 6, 6, 6, 7, 8],
    [1, 1, 2, 2, 3, 3, 4, 4, 4, 5, 5, 5, 6, 6, 7, 7],
    [0, 1, 2, 2, 3, 3, 3, 4, 4, 5, 5, 5, 6, 6, 6, 7],
    [0, 1, 2, 2, 3, 3, 3, 4, 4, 5, 5, 5, 6, 6, 6, 7],
    [0, 1, 2, 2, 3, 3, 3, 4, 4, 5, 5, 5, 6, 6, 6, 7],
];
/// Thin snow has the cover of bare ground there, and beside that the second of these for each step that its own is over the first; dirt takes up to such a part of that as the third
/// says (of 1). In all it is no more than the last.
const THIN_LIKE: [f32; 4] = [101.0, 1.19, 0.40, 130.0];
/// So much of a point is slush where the track of a wheel is thin snow near by ([`as_seen`]): with less it is a dent.
const SLUSH_FAR: u8 = 10 << 4;
/// The same for the large picture: its cover says how dark it looks. And whether it is thin or bare beside that: of such a point half the cover is told as its block is packed, as
/// of all where the snow is pressed ([`afar`]). Thin snow is taken for clean there, so it is thinner by as much as it would be darker; its cover is odd where it is slush. The last
/// one: whether it is thin, or slush where it is not.
pub(super) fn from_far([cover, press, dirt]: [u8; 3]) -> ([u8; 2], bool) {
    let (dirt, slush, red) = (dirt & DIRTS, dirt >= SLUSH_FAR, red_of(cover));
    if red >= WHOLE_FAR {
        return ([dirty(LIKE[usize::from(red - WHOLE_FAR).min(LIKE.len() - 1)][usize::from(dirt)]), press], slush);
    }
    let [from, more, dark, most] = THIN_LIKE;
    let more = (f32::from(cover) - from).max(0.0) * more * (1.0 - dark * f32::from(dirt) / f32::from(DIRTS));
    let thin = (f32::from(cover).min(EDGE * 255.0) + more).min(most) as u8;
    ([thin & !1 | u8::from(slush), if dirt == 0 { press } else { 255 }], true)
}

impl Looks {
    /// With so much of the snow left where all drive (0 to 1), of a place worn so much, by the pattern (-1 to 1). `bare`: whether the ground is ever seen
    /// there, and `dirty`: how dirty it is at the most (of 1); where it is not at all it is pressed. (A point is only one of both.)
    fn of(left: f32, worn: f32, pattern: f32, bare: bool, dirty: f32) -> [u8; 3] {
        let went = ((worn - LOW) / (1.0 - LOW)).clamp(0.0, 1.0);
        let here = left.max(0.001).powf(went);
        let cover = if here < BARE[1] { EDGE + (here - BARE[0]) / (BARE[1] - BARE[0]) * (NOT_THIN - EDGE) } else { NOT_THIN + (here - BARE[1]) * RISES };
        let cover = if !bare || cover > WHOLE_AT { 255 } else { (cover.max(0.06) * 255.0) as u8 };
        if dirty <= 0.0 || !bare {
            let deep = ((went - PRESSED[1]) / (PRESSED[0] - PRESSED[1])).clamp(0.0, 1.0) * (DEPTH[0] + DEPTH[1] * (1.0 - left) + DEPTH[2] * pattern) * ((1.0 - left) / IS_PRESSED).min(1.0);
            let is_thin = f32::from(cover) < NOT_THIN * 255.0;
            return if is_thin { [cover, 255, 0] } else { [255, 255 - (deep.clamp(0.0, 1.0) * 255.0) as u8, 0] };
        }
        let all = dirty * ((1.0 - left) / DIRTY_AT).min(1.0);
        let dirt = all * (worn / LOW).min(1.0) * (DIRT[0] + DIRT[1] * (1.0 - here) + DIRT[2] * pattern);
        let is_slush = all * DIRT[0] * f32::from(DIRTS) >= f32::from(SLUSH);
        let slush = if is_slush { slush((worn / LOW - SLUSH_FROM[0]) / (SLUSH_FROM[1] - SLUSH_FROM[0])) } else { 0 };
        [cover, 255, (dirt.clamp(0.0, 1.0) * f32::from(DIRTS)).round() as u8 | slush]
    }

    fn new(left: &Left) -> Looks {
        let part = |i: usize, of: usize| (i as f32 + 0.5) / of as f32;
        let one = |i: usize| {
            let (kind, worn, pattern) = (i / (WEARS * PATTERN), i / PATTERN % WEARS, i % PATTERN);
            let (worn, pattern, much) = (part(worn, WEARS), part(pattern, PATTERN), f32::from(left.0[kind]) / 255.0);
            let dirty = if left.1[1] && kind > FEW_DRIVE { ((kind as f32 - DIRTIES[0]) / (DIRTIES[1] - DIRTIES[0])).clamp(0.0, 1.0) } else { 0.0 };
            match kind {
                // (Where few drive there are the tracks of single ones instead, and where people walk their prints.)
                0..=FEW_DRIVE | PEOPLE.. => [255, 255, 0],
                _ => Looks::of(much, worn, pattern * 2.0 - 1.0, left.1[0], dirty),
            }
        };
        Looks((0..KINDS * WEARS * PATTERN).map(one).collect())
    }

    /// `ground`: the point's place on the pattern.
    fn at(&self, (kind, near): (u8, u8), ground: [i64; 2]) -> [u8; 3] {
        let [x, y] = ground.map(|v| v.rem_euclid(GRAIN as i64) as usize);
        self.0[(usize::from(kind) % KINDS * WEARS + usize::from(near) * WEARS / 256) * PATTERN + usize::from(PATTERNS[y * GRAIN + x])]
    }
}

/// With what a picture was drawn, and which of its pieces have something of it.
#[derive(Default)]
pub(super) struct Drawn {
    left: Left,
    looks: Option<Looks>,
    pieces: Vec<bool>,
}

impl Drawn {
    pub(super) fn none_at(&mut self, piece: usize) {
        self.pieces.get_mut(piece).into_iter().for_each(|p| *p = false);
    }

    /// The picture is moved on by so many pieces.
    pub(super) fn shift(&mut self, across: usize, dx: isize, dy: isize) {
        if !self.pieces.is_empty() {
            shift(&mut self.pieces, across, dx, dy, false);
        }
    }
}

impl Sheet {
    /// So much is left of the snow in the ruts now: where that looks another way those pieces that have some are drawn anew.
    pub(super) fn wear(&mut self, left: Left) {
        if self.ruts.looks.is_some() && !left.differs(&self.ruts.left) {
            return;
        }
        (self.ruts.left, self.ruts.looks) = (left, None);
        let mut any = false;
        for i in (0..self.ruts.pieces.len()).filter(|&i| self.ruts.pieces[i]).collect::<Vec<_>>() {
            (self.dues[i], self.looks[i], any) = (0, 0, true);
        }
        if any {
            (self.due, self.hurry) = (self.due.min(self.now), parts(self.fade).pow(2));
        }
    }

    /// Something was laid out on this square of the ground (its south-west corner and its side, m): the pieces there are drawn anew.
    pub(super) fn laid(&mut self, from: [f32; 2], span: f32) {
        let (size, across) = self.piece();
        let long = size as f32 * STEP;
        let at = |v: f32| (v / long).floor().clamp(-1.0, across as f32) as i32;
        let (x, north) = (from[0] - self.from[0], self.from[1] + self.span() - from[1]);
        let ([left, right], [top, bottom]) = ([at(x), at(x + span)], [at(north - span), at(north)]);
        for i in (top.max(0)..=bottom.min(across as i32 - 1)).flat_map(|y| (left.max(0)..=right.min(across as i32 - 1)).map(move |x| y as usize * across + x as usize)) {
            (self.dues[i], self.looks[i], self.any) = (0, 0, true);
            (self.due, self.hurry) = (self.due.min(self.now), parts(self.fade).pow(2));
        }
    }

    /// Draws the ruts within the clip, below all that is drawn after them. `pack`: the blocks it changes are packed at once.
    pub(super) fn wears(&mut self, plots: &[Arc<Plot>], pack: bool) {
        if plots.is_empty() {
            return;
        }
        let (side, row, (size, across)) = (self.side, self.side / 4, self.piece());
        let mut others = Vec::new();
        let looks = self.ruts.looks.take().unwrap_or_else(|| Looks::new(&self.ruts.left));
        self.ruts.pieces.resize(across * across, false);
        let corner = self.from.map(|v| (v / (STEP * 4.0)).round() as i64);
        let [left, right, top, bottom] = self.clip.map(|v| v as i64 / 4);
        let (north, last) = (corner[1] + row as i64 - 1, ACROSS as i64 - 1);
        for p in plots {
            let at = p.at.map(|v| i64::from(v) * ACROSS as i64);
            let (x0, x1) = ((left + corner[0] - at[0]).max(0), (right + corner[0] - at[0]).min(last));
            // Its rows go north, the picture's south.
            let (y0, y1) = ((north - bottom - at[1]).max(0), (north - top - at[1]).min(last));
            for (y, x) in (y0..=y1).flat_map(|y| (x0..=x1).map(move |x| (y, x))) {
                let Some(b) = p.blocks.get(usize::from(p.index[(y * ACROSS as i64 + x) as usize])) else { continue };
                let (bx, by) = ((x + at[0] - corner[0]) as usize, (north - y - at[1]) as usize);
                let block = by * row + bx;
                let (key, had) = (u64::from(b.z), self.height[block]);
                match self.on_another(block, key) {
                    Some(false) => continue,
                    Some(true) => {
                        self.clear(block, None);
                        self.height[block] = key;
                    }
                    None => self.height[block] = had.max(key),
                }
                self.ruts.pieces[by * 4 / size * across + bx * 4 / size] = true;
                let mut changed = green(self.height[block]) != green(had);
                let kept = p.kept.get(usize::from(b.kept)).filter(|_| self.ruts.left.2);
                for k in 0..16 {
                    let (point, kept) = (p.point(b, k), kept.map_or(255, |all| all[k]));
                    if point.is_none() && kept == 255 {
                        continue;
                    }
                    let ground = [(corner[0] + bx as i64) * 4 + k as i64 % 4, (corner[1] + (row - 1 - by) as i64) * 4 + k as i64 / 4];
                    let look = roofs::below(point.map_or([255, 255, 0], |point| looks.at(point, ground)), kept);
                    let i = (by * 4 + 3 - k / 4) * side + bx * 4 + k % 4;
                    self.sole.get_mut(i).filter(|_| point.is_some()).into_iter().for_each(|s| *s &= !1);
                    if look == [255, 255, 0] {
                        continue;
                    }
                    let ([cover, press], dirt) = if self.dirt.is_empty() {
                        let (far, thin) = from_far(look);
                        self.dry[block] |= u32::from(thin) << (THIN_FAR + (3 - k / 4) * 4 + k % 4);
                        (far, 0)
                    } else {
                        let lumps = |dirt: u8| (f32::from(dirt) * (1.0 + LUMPY * grain_at(ground[0], ground[1]))).round().clamp(1.0, f32::from(DIRTS)) as u8;
                        ([look[0], look[1]], if look[2] & DIRTS == 0 { look[2] } else { look[2] & ALL_SLUSH | lumps(look[2] & DIRTS) })
                    };
                    if kept < NOT_DRY {
                        self.dry[block] |= 1 << ((3 - k / 4) * 4 + k % 4);
                        changed = true;
                    }
                    let was = self.point(i);
                    let to = (was.0.min(cover), was.1.min(press), was.2, was.3, was.4, was.5, was.6.max(dirt));
                    if to != was {
                        self.set(i, to);
                        changed = true;
                    }
                }
                if changed {
                    (self.marked[block], self.any) = (true, true);
                    others.extend(pack.then_some(block));
                }
            }
        }
        self.ruts.looks = Some(looks);
        // (Those of all plots after that: one that lies on two of them is on what both have.)
        let left = self.ruts.left;
        others.extend(self.rolled(plots, &left).into_iter().filter(|_| pack));
        others.extend(self.trodden(plots, &left).into_iter().filter(|_| pack));
        others.sort_unstable();
        others.dedup();
        others.into_iter().for_each(|block| _ = self.pack_block(block % row, block / row));
    }
}

// ---- As it is seen from far off --------------------------------------------------------------------------------------------

/// A straight piece of the middle of a lane, from one end to the other, and how much traffic it has.
pub(super) struct Piece {
    pub(super) ends: [[f32; 3]; 2],
    pub(super) kind: u8,
}

/// The lanes of these roads for [`super::afar`]: a bend in as few pieces as are within so much of it (m), the lowest ones first.
pub(super) fn from_afar(roads: &Network) -> Vec<Piece> {
    const WITHIN: f32 = 0.12;
    let mut all = Vec::new();
    for l in lanes(roads) {
        let p = &l.points;
        let mut from = 0;
        while from + 1 < p.len() {
            // As far on as all between is near the straight line there.
            let fits = |to: usize| {
                let (a, by) = (p[from], [p[to][0] - p[from][0], p[to][1] - p[from][1]]);
                let long = by[0].hypot(by[1]).max(0.01);
                p[from + 1..to].iter().all(|m| ((m[0] - a[0]) * by[1] - (m[1] - a[1]) * by[0]).abs() < WITHIN * long) && (l.worn[from] - l.worn[to]).abs() < 1.0
            };
            let to = (from + 2..p.len()).take_while(|to| fits(*to)).last().unwrap_or(from + 1);
            let kind = (l.worn[from..=to].iter().sum::<f32>() / (to - from + 1) as f32).round() as u8;
            // One without a length has no way.
            if kind > 0 && (p[to][0] - p[from][0]).hypot(p[to][1] - p[from][1]) > 0.02 {
                all.push(Piece { ends: [p[from], p[to]], kind });
            }
            from = to;
        }
    }
    let top = |p: &Piece| p.ends[0][2].max(p.ends[1][2]);
    all.sort_by(|a, b| top(a).total_cmp(&top(b)));
    all
}

/// How often of all a place so far beside the middle of a lane (in as many parts of [`REACH`]) is worn by each of the steps of [`WEARS`]: for each kind of
/// street up to the last of these, as which all with more traffic are.
const FAR_OFF: usize = 48;
const ALIKE: usize = 7;
static MOSTLY: LazyLock<Vec<[f32; WEARS]>> = LazyLock::new(|| {
    const LOOKS: usize = 120;
    let mut all = vec![[0.0; WEARS]; (ALIKE + 1) * FAR_OFF];
    let streaks = drivers::Streaks::along([1.0, 0.0]);
    for (kind, i) in (0..=ALIKE).flat_map(|kind| (0..LOOKS).map(move |i| (kind, i))) {
        // Places on a street along the map's middle, farther apart than anything goes on for.
        let quiet = drivers::quiet(kind as f32);
        let across = drivers::across([i as f32 * 21.7, 0.0], [1.0, 0.0], (i % 3) as f32, quiet);
        for k in 0..FAR_OFF * 2 {
            let ground = (i * 7919 + k * 613) % (GRAIN * GRAIN);
            let worn = uneven(drivers::between([&across; 2], ((k as f32 + 0.5) / FAR_OFF as f32 - 1.0) * REACH, 0.0), streaks.at(ground), EDGE_LUMPS[ground], quiet);
            let beside = if k < FAR_OFF { FAR_OFF - 1 - k } else { k - FAR_OFF };
            all[kind * FAR_OFF + beside][((worn * 255.0) as usize * WEARS / 256).min(WEARS - 1)] += 0.5 / LOOKS as f32;
        }
    }
    all
});

/// How much darker the ground is for each kind of road with so much of the snow left, so far beside the middle of a lane (in steps of `step` m),
/// on the whole of the pattern and of all its places; `dark`: how much darker than all of the snow it is with a cover of the large picture (of 1).
pub(super) fn darker<const N: usize>(left: &Left, step: f32, dark: impl Fn(u8) -> f32) -> [[f32; N]; PEOPLE] {
    let looks = Looks::new(left);
    std::array::from_fn(|kind| {
        let dark = &dark;
        let of = |([cover, press], thin): ([u8; 2], bool)| dark(afar(press, NO_FIRST, cover, thin));
        let of = |worn: usize| looks.0[(kind * WEARS + worn) * PATTERN..][..PATTERN].iter().map(|look| of(from_far(*look))).sum::<f32>() / PATTERN as f32;
        let of: [f32; WEARS] = std::array::from_fn(|worn| if kind <= FEW_DRIVE || worn == 0 { 0.0 } else { of(worn) });
        if (1..=FEW_DRIVE).contains(&kind) {
            return wheels::darker(left, kind, step, &|press| dark(afar(press, NO_FIRST, 255, false)));
        }
        std::array::from_fn(|i| {
            let beside = ((i as f32 + 0.5) * step / REACH * FAR_OFF as f32) as usize;
            if beside >= FAR_OFF { 0.0 } else { MOSTLY[kind.min(ALIKE) * FAR_OFF + beside].iter().zip(of).map(|(n, of)| n * of).sum() }
        })
    })
}

/// How far to the right of where it is the track of a vehicle of the traffic is to be there; `n`: which one it is.
pub(super) fn strays(p: [f32; 2], n: usize) -> f32 {
    drivers::strays(p, n)
}

/// Works out all the patterns, which takes a while: on a thread of its own, before the first snow is to be shown.
pub(super) fn makes_ready() {
    _ = std::hint::black_box(PATTERNS.len());
    [&*UNEVEN_STEPS, &*EDGE_LUMPS].into_iter().for_each(|p| _ = std::hint::black_box(p.len()));
    drivers::makes_ready();
    roofs::makes_ready();
    LazyLock::force(&COUNTS);
    LazyLock::force(&MOSTLY);
}

// ---- What is laid out -----------------------------------------------------------------------------------------------------

/// The ruts about, for both pictures.
#[derive(Default)]
pub(super) struct Ruts {
    /// Of each level ([`FLOORS`]).
    plots: [HashMap<[i32; 2], Arc<Plot>>; FLOORS],
    pub(super) left: Left,
    /// The parts of the ground laid out since the small picture and the large one were told last.
    fresh: [Vec<[i32; 2]>; 2],
}

impl Ruts {
    /// The plots on a square of the ground from its south-west corner (m).
    pub(super) fn around(&self, from: [f32; 2], span: f32) -> Vec<Arc<Plot>> {
        let [lo, hi] = [-SLACK, span + SLACK].map(|by| from.map(|v| ((v + by) / SPAN).floor() as i32));
        let of = |plots: &HashMap<[i32; 2], Arc<Plot>>| -> Vec<_> {
            if plots.is_empty() {
                return Vec::new();
            }
            (lo[1]..=hi[1]).flat_map(|y| (lo[0]..=hi[0]).map(move |x| [x, y])).filter_map(|at| plots.get(&at).cloned()).collect()
        };
        self.plots.iter().flat_map(of).collect()
    }

    /// Whether somebody drives or walks there: so it is a street or a pavement.
    pub(super) fn is_paved(&self, p: [f32; 2]) -> bool {
        let dot = p.map(|v| (v / STEP).floor() as i64);
        let plot = dot.map(|v| v.div_euclid(SIDE as i64) as i32);
        let [x, y] = dot.map(|v| v.rem_euclid(SIDE as i64) as usize);
        let there = |p: &Plot| p.blocks.get(usize::from(p.index[y / 4 * ACROSS + x / 4])).is_some_and(|b| p.point(b, y % 4 * 4 + x % 4).is_some());
        self.plots.iter().any(|plots| plots.get(&plot).is_some_and(|p| there(p)))
    }

    /// The squares (south-west corner, side) laid out since this was last asked for that picture (0: the small one).
    pub(super) fn take(&mut self, picture: usize) -> Vec<([f32; 2], f32)> {
        std::mem::take(&mut self.fresh[picture]).into_iter().map(|at| (at.map(|v| v as f32 * PART), PART)).collect()
    }

    /// What lies on this part of the ground from now on.
    fn put(&mut self, at: [i32; 2], plots: [Vec<Plot>; FLOORS]) {
        self.clear(at);
        self.plots.iter_mut().zip(plots).for_each(|(all, new)| all.extend(new.into_iter().map(|p| (p.at, Arc::new(p)))));
        self.fresh.iter_mut().filter(|f| !f.contains(&at)).for_each(|f| f.push(at));
    }

    fn clear(&mut self, at: [i32; 2]) {
        for i in 0..(MANY * MANY) as i32 {
            let plot = [at[0] * MANY as i32 + i % MANY as i32, at[1] * MANY as i32 + i / MANY as i32];
            self.plots.iter_mut().for_each(|p| _ = p.remove(&plot));
        }
    }

    pub(super) fn bytes(&self) -> usize {
        self.plots.iter().flat_map(HashMap::values).map(|p| p.bytes()).sum()
    }
}

/// The sum of a part without lanes.
const NOTHING: u64 = 1;

/// Lays the ruts out, on a thread of its own: near the camera first.
#[derive(Default)]
pub(super) struct Laid {
    lanes: Vec<Lane>,
    /// Which pieces of which lanes are on each part of the ground.
    parts: HashMap<[i32; 2], Vec<(u32, u32)>>,
    /// By what lanes each is laid out; and those that are, with the pavements they have.
    sums: HashMap<[i32; 2], u64>,
    done: HashMap<[i32; 2], [u64; 2]>,
    pavements: Pavements,
    /// What the game's table has of the junctions.
    turns: HashMap<u32, Vec<Turn>>,
    /// Where the camera was (in [`MOVES`]) and how far it went when all was there, until something is new.
    all: Option<([i32; 2], u32)>,
    /// Since when nobody needs it.
    idle: Option<Instant>,
    /// Whether each part gave way to the game's own threads as it was laid out last.
    #[cfg(test)]
    gave_way: HashMap<[i32; 2], bool>,
    /// The roads farther off.
    wide: Wide,
}

/// What is laid out is kept for so long after it was needed last.
const KEPT: Duration = Duration::from_secs(60);

/// It is looked for what is missing once the camera is so much farther on (m).
const MOVES: f32 = 8.0;

/// A part of the ground so near the camera (m) is laid out with those pavements that are known; farther off only when all are that may be there, so
/// that it is not done again with each.
const NOT_ALL: f32 = 90.0;

/// With more parts to lay out than this several are at once, by no more threads than that and than half of what the machine has.
const MANY_PARTS: usize = 8;
const THREADS: usize = 4;
/// So far about the camera (m) all is laid out before the pictures are made for the first time. What is new so near by is seen soon: it does not wait its turn with
/// the game's threads that load.
const AT_FIRST: f32 = 120.0;

impl Laid {
    /// No snow lies, or streets are not worn. Whether that is so for so long that all of it may go.
    pub(super) fn rests(&mut self, now: Instant) -> bool {
        now.saturating_duration_since(*self.idle.get_or_insert(now)) >= KEPT && !self.done.is_empty()
    }

    /// Looks for pavements the game has now.
    pub(super) fn look(&mut self, base: usize, cam: [f32; 2], now: u64) {
        self.idle = None;
        if self.pavements.look(base, cam, now) {
            self.all = None;
        }
    }

    /// The streets as they are seen from far off, if the roads there are others than they were.
    pub(super) fn far_off(&mut self, base: usize, cam: [f32; 2], now: u64) -> Option<super::afar::Streets> {
        let (roads, reach) = self.wide.look(base, cam, now)?;
        Some(super::afar::Streets { pieces: from_afar(&roads), reach })
    }

    /// The cells with pavements that are on a part of the ground, or so near that they count there; those that are not known are none.
    fn cells(&self, at: [i32; 2]) -> impl Iterator<Item = (u32, Option<&Cell>)> {
        let beside = ROUND_IT as f32 * STEP + 1.0;
        let [x, y] = at.map(|v| [v as f32 * PART - beside, (v + 1) as f32 * PART + beside]);
        // (A cell is wider than a part: its corners are in all of them.)
        let mut all: Vec<u32> = (0..4).filter_map(|i| paths::cell_of([x[i % 2], y[i / 2]])).collect();
        all.sort_unstable();
        all.dedup();
        all.into_iter().map(|c| (c, self.pavements.cells.get(&c)))
    }

    /// By what a part is laid out, where that is another than it was.
    fn by(&self, at: [i32; 2], off: f32) -> Option<[u64; 2]> {
        let (lanes, had) = (self.sums.get(&at).copied().unwrap_or(NOTHING), self.done.get(&at));
        let all = self.cells(at).all(|c| c.1.is_some());
        let paved = self.cells(at).filter_map(|(n, c)| Some((u64::from(n) << 20 | c.map(Cell::many).filter(|m| *m > 0)? as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)));
        let now = [lanes, paved.fold(NOTHING, u64::wrapping_add)];
        (had.is_none_or(|had| had[0] != lanes) || had != Some(&now) && (all || off < NOT_ALL)).then_some(now)
    }

    /// The roads about are others.
    pub(super) fn others(&mut self, base: usize, roads: Vec<Road>) {
        let net = Network::of(roads, base, &mut self.turns);
        self.meet(&net);
    }

    fn meet(&mut self, net: &Network) {
        self.all = None;
        self.lanes = lanes(net);
        self.parts.clear();
        let beside = REACH + STEP * 8.0;
        for (n, l) in self.lanes.iter().enumerate() {
            for (i, w) in l.points.windows(2).enumerate() {
                let [x, y] = [0, 1].map(|k| [w[0][k].min(w[1][k]) - beside, w[0][k].max(w[1][k]) + beside].map(|v| (v / PART).floor() as i32));
                for at in (y[0]..=y[1]).flat_map(|y| (x[0]..=x[1]).map(move |x| [x, y])) {
                    self.parts.entry(at).or_default().push((n as u32, i as u32));
                }
            }
        }
        self.sums = self.parts.iter().map(|(at, pieces)| (*at, self.sum(pieces))).collect();
    }

    /// Lays out what is missing about the camera, the nearest first, until `ends` says so; what is no longer about goes. Whether all is there.
    pub(super) fn goes_on(&mut self, cam: [f32; 2], far: f32, to: &dyn Fn(&mut dyn FnMut(&mut Ruts)), ends: &dyn Fn() -> bool, near: &dyn Fn()) -> bool {
        let here = Some((cam.map(|v| (v / MOVES).floor() as i32), far.to_bits()));
        if self.all == here {
            return true;
        }
        let off = |at: &[i32; 2]| [0, 1].map(|i| ((at[i] as f32 + 0.5) * PART - cam[i]).abs()).into_iter().fold(0.0, f32::max) - PART * 0.5;
        let gone: Vec<[i32; 2]> = self.done.keys().filter(|at| off(at) > far + PART * 2.0).copied().collect();
        if !gone.is_empty() {
            gone.iter().for_each(|at| _ = self.done.remove(at));
            to(&mut |r| gone.iter().for_each(|at| r.clear(*at)));
        }
        let [lo, hi] = [-far, far].map(|by| cam.map(|v| ((v + by) / PART).floor() as i32));
        let mut all: Vec<([i32; 2], [u64; 2])> = (lo[1]..=hi[1]).flat_map(|y| (lo[0]..=hi[0]).map(move |x| [x, y])).filter_map(|at| Some((at, self.by(at, off(&at))?))).collect();
        all.sort_by(|a, b| off(&a.0).total_cmp(&off(&b.0)));
        // Many at once, as after a load, by several threads.
        let threads = if all.len() > MANY_PARTS { std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, THREADS)) } else { 1 };
        // (Something is laid out already while a game that loads still gets its roads.)
        let mut is_near = true;
        for parts in all.chunks(threads) {
            if ends() {
                return false;
            }
            let is_far = off(&parts[0].0) > AT_FIRST;
            if is_far && std::mem::take(&mut is_near) {
                near();
            }
            let gives_way = is_far;
            super::super::pace::to(if is_far { "far off" } else { "near by" });
            #[cfg(test)]
            self.gave_way.extend(parts.iter().map(|p| (p.0, gives_way)));
            let made: Vec<[Vec<Plot>; FLOORS]> = std::thread::scope(|s| {
                let this = &*self;
                let lay = move |at: [i32; 2]| super::super::pace::soon(gives_way, || this.lay(at));
                let others: Vec<_> = parts[1..].iter().map(|(at, _)| s.spawn(move || lay(*at))).collect();
                std::iter::once(lay(parts[0].0)).chain(others.into_iter().map(|t| t.join().unwrap_or_default())).collect()
            });
            for ((at, sum), plots) in parts.iter().zip(made) {
                let had = self.done.insert(*at, *sum).is_some();
                if had || !plots[0].is_empty() {
                    let mut plots = Some(plots);
                    to(&mut |r| r.put(*at, plots.take().unwrap_or_default()));
                }
            }
        }
        self.all = here;
        true
    }

    #[cfg(test)]
    pub(super) fn go_on(&mut self, cam: [f32; 2], far: f32, to: &dyn Fn(&mut dyn FnMut(&mut Ruts)), ends: &dyn Fn() -> bool) -> bool {
        self.goes_on(cam, far, to, ends, &|| {})
    }

    /// Whether any of the parts within so much of a place gave way as they were laid out last, and whether all did.
    #[cfg(test)]
    pub(super) fn gave_way(&self, at: [f32; 2], by: f32) -> [bool; 2] {
        let near = |p: &[i32; 2]| (0..2).all(|i| ((p[i] as f32 + 0.5) * PART - at[i]).abs() < by + PART * 0.5);
        let its: Vec<bool> = self.gave_way.iter().filter(|(p, _)| near(p)).map(|(_, gave)| *gave).collect();
        [its.contains(&true), !its.is_empty() && !its.contains(&false)]
    }

    /// The plots of a part of the ground.
    fn lay(&self, at: [i32; 2]) -> [Vec<Plot>; FLOORS] {
        let mut pieces: Vec<(&Lane, std::ops::Range<usize>)> = Vec::new();
        let mut last = u32::MAX;
        for &(n, i) in self.parts.get(&at).into_iter().flatten() {
            let i = i as usize;
            match pieces.last_mut() {
                Some((_, r)) if last == n && r.end == i => r.end = i + 1,
                _ => pieces.push((&self.lanes[n as usize], i..i + 1)),
            }
            last = n;
        }
        let paved: Vec<&Cell> = self.cells(at).filter_map(|c| c.1.filter(|c| c.many() > 0)).collect();
        plots(at, &pieces, &paved, &Pavements::walk)
    }

    /// By what a part with these pieces is laid out: the same lanes there make the same ruts.
    fn sum(&self, pieces: &[(u32, u32)]) -> u64 {
        // The order of the roads is another one each time.
        let one = |&(n, i): &(u32, u32)| {
            let l = &self.lanes[n as usize];
            let ends = [&l.points[i as usize], &l.points[i as usize + 1]];
            let mut h = 0xCBF2_9CE4_8422_2325u64;
            for v in ends.iter().flat_map(|p| p.iter()).chain(&l.worn[i as usize..=i as usize + 1]).chain(&l.which[i as usize..=i as usize + 1]) {
                h = (h ^ u64::from(v.to_bits())).wrapping_mul(0x100_0000_01B3);
            }
            h ^ h >> 29
        };
        pieces.iter().fold(NOTHING, |all, p| all.wrapping_add(one(p)))
    }

    /// For the log.
    pub(super) fn says(&self, ruts: &Ruts, base: usize, cam: [f32; 2]) -> String {
        let mut many = [0u32; KINDS];
        self.lanes.iter().for_each(|l| many[l.worn.iter().fold(0.0, |a: f32, b| a.max(*b)).round() as usize % KINDS] += 1);
        let many: Vec<String> = many.iter().enumerate().filter(|(_, n)| **n > 0).map(|(k, n)| format!("{n} of {k}")).collect();
        format!("{} lanes ({}), {} plots, {} of them below or over others, {:.1} MB; {}", self.lanes.len(), many.join(", "), ruts.plots.iter().map(HashMap::len).sum::<usize>(), ruts.plots[1..].iter().map(HashMap::len).sum::<usize>(), ruts.bytes() as f32 / 1e6, self.pavements.says(base, cam))
    }
}

/// What is laid out for made-up streets, for the tests of all that goes by it.
#[cfg(test)]
pub(super) mod made {
    use super::super::roads::Lanes;
    use super::super::roads::made::{Street, network};
    use super::*;

    pub(in super::super) const BASE: usize = 0x6100_0000_0000;

    /// The ruts of these streets, as far as that about a place (m).
    pub(in super::super) fn ruts(streets: &[Street], cam: [f32; 2], far: f32) -> Ruts {
        paved(streets, &[], cam, far)
    }

    /// The same with pavements beside them.
    pub(in super::super) fn paved(streets: &[Street], pavements: &[(u8, Vec<[f32; 3]>)], cam: [f32; 2], far: f32) -> Ruts {
        network(BASE, streets, 0.0);
        paths::made::meshes(BASE, pavements);
        let mut roads = Lanes::default();
        roads.look(BASE, [cam[0], cam[1], 2.0], 1000);
        let (mut laid, all) = (Laid::default(), std::cell::RefCell::new(Ruts::default()));
        laid.others(BASE, roads.others().unwrap());
        laid.look(BASE, cam, 1000);
        assert!(laid.go_on(cam, far, &|with| with(&mut all.borrow_mut()), &|| false));
        all.into_inner()
    }

    pub(in super::super) use super::roofs::made::{squares, station};

    impl Laid {
        /// These are the roads about.
        pub(in super::super) fn roads(&mut self, net: &Network) {
            self.meet(net);
        }
    }

    /// The ruts of these roads alone.
    pub(in super::super) fn of(net: &Network, cam: [f32; 2], far: f32) -> Ruts {
        let (mut laid, all) = (Laid::default(), std::cell::RefCell::new(Ruts::default()));
        laid.meet(net);
        assert!(laid.go_on(cam, far, &|with| with(&mut all.borrow_mut()), &|| false));
        all.into_inner()
    }

    pub(in super::super) fn street(from: [f32; 2], to: [f32; 2], lanes: [u8; 2], traffic: u8) -> Street {
        Street { from, to, lanes, width: 3.6, single: false, traffic }
    }

    /// How much is left so many hours after midnight, if it snowed from the first of these hours to the second, and how hard; it lay there
    /// for a day before.
    pub(in super::super) fn left_at(hour: f32, snowed: [f32; 2], snows: f32) -> Left {
        let day = 20_000 * 24 * 3600;
        let mut t = Traffic::default();
        (0..=(hour * 60.0) as i64).map(|m| t.goes_on(day + m * 60, if (snowed[0]..snowed[1]).contains(&(m as f32 / 60.0)) { snows } else { 0.0 }, [true; 2])).last().unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::made::{BASE, left_at, paved, ruts, street};
    use super::paths::made::along;
    use super::*;

    /// How much of its traffic wears a place (0 to 255), and of which road.
    fn at(r: &Ruts, p: [f32; 2]) -> (u8, u8) {
        let dot = p.map(|v| (v / STEP).floor() as i64);
        let plot = dot.map(|v| v.div_euclid(SIDE as i64) as i32);
        let [x, y] = dot.map(|v| v.rem_euclid(SIDE as i64) as usize);
        let Some(p) = r.plots[0].get(&plot) else { return (0, 0) };
        let point = p.blocks.get(usize::from(p.index[y / 4 * ACROSS + x / 4])).and_then(|b| p.point(b, y % 4 * 4 + x % 4));
        point.map_or((0, 0), |(kind, near)| (near, kind))
    }

    /// The same where the ground is worn most within 0.65 m of there, to this side.
    fn most(r: &Ruts, p: [f32; 2], side: [f32; 2]) -> (u8, u8) {
        let counts = |of: &(u8, u8)| COUNTS[usize::from(of.1) % PEOPLE][usize::from(of.0)];
        (-13..=13).map(|k| at(r, [0, 1].map(|i| p[i] + side[i] * k as f32 * 0.05))).max_by(|a, b| counts(a).total_cmp(&counts(b))).unwrap()
    }

    /// Hard ground is where somebody drives or walks, up to where their snow is seen worn, and there alone; the points of the small picture say so.
    #[test]
    fn streets_and_pavements_are_hard_ground() {
        let r = paved(&[street([-100.0, 0.0], [100.0, 0.0], [1, 1], 9)], &along([-100.0, -8.0], [100.0, -8.0], 3.0, 0.15, 4), [0.0; 2], 60.0);
        let hard = |y: f32| (0..200).filter(|i| r.is_paved([*i as f32 * 0.31 - 31.0, y])).count();
        assert!([-9.0, -8.0, -7.0, -1.8, 0.0, 1.8].iter().all(|y| hard(*y) == 200) && [-20.0, 12.0, 30.0].iter().all(|y| hard(*y) == 0));
        let plots = r.around([-60.0; 2], 120.0);
        let mut s = Sheet::new([0.0; 2], super::super::NEAR_SIDE, 0.0, 600_000, 1000);
        s.wears(&plots, true);
        let at = |i: usize| [s.from[0] + ((i % s.side) as f32 + 0.5) * STEP, s.from[1] + (s.side as f32 - (i / s.side) as f32 - 0.5) * STEP];
        let wrong = (0..s.sole.len()).filter(|i| i % 7 == 0 && at(*i).iter().all(|v| v.abs() < 50.0) && (s.sole[*i] & 1 == 0) != r.is_paved(at(*i))).count();
        assert_eq!(wrong, 0);
    }

    /// Each lane is worn in two strips where wheels go, with no gap in either. They lie where the lane is all the way, nobody swerves; but they get wider and
    /// narrower, each on its own. Between them the snow is only dirty, and so it is beside them; there is nothing where nobody drives.
    #[test]
    fn each_lane_has_two_ruts() {
        let r = ruts(&[street([-200.0, 0.0], [200.0, 0.0], [2, 1], 9), street([-200.0, 50.0], [200.0, 50.0], [1, 1], 0)], [0.0; 2], 100.0);
        let gone = ((LOW + (1.0 - LOW) * 0.6) * 255.0) as u8;
        for lane in [-5.4, -1.8, 1.8] {
            for side in [-WHEELS, WHEELS] {
                let (mut mid, mut wide, mut gaps) = (Vec::new(), Vec::new(), 0);
                for i in 0..1200 {
                    let x = -75.0 + i as f32 * 0.125;
                    let worn: Vec<f32> = (-12..=12).map(|k| k as f32 * 0.06).filter(|k| at(&r, [x, lane + side + k]).0 >= gone).collect();
                    assert!(most(&r, [x, lane + side], [0.0, 1.0]).1 == 9, "{x} {lane} {side}");
                    if worn.is_empty() {
                        gaps += 1;
                        continue;
                    }
                    mid.push(worn.iter().sum::<f32>() / worn.len() as f32);
                    wide.push(worn.len() as f32 * 0.06);
                }
                // Over some 5 m each: how much farther to one side 15 m on.
                let even: Vec<f32> = mid.chunks(40).map(|m| m.iter().sum::<f32>() / m.len() as f32).collect();
                let swerves = even.windows(4).map(|w| (w[3] - w[0]).abs()).fold(0.0, f32::max);
                let of = |v: &[f32]| { let mean = v.iter().sum::<f32>() / v.len() as f32; [mean, (v.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / v.len() as f32).sqrt()] };
                let (mid, wide) = (of(&mid), of(&wide));
                println!("{lane} {side}: beside {mid:?}, wide {wide:?}, swerves {swerves}, gaps {gaps}");
                assert!(mid[0].abs() < 0.1 && mid[1] < 0.11 && swerves < 0.2 && (0.3..0.75).contains(&wide[0]) && wide[1] > 0.07 && gaps < 24, "{lane} {side}: {mid:?} {wide:?} {swerves} {gaps}");
            }
            let mean = |by: f32| (0..1200).map(|i| f32::from(at(&r, [-75.0 + i as f32 * 0.125, lane + by]).0) / 255.0).sum::<f32>() / 1200.0;
            println!("{lane}: {:?}", [0.0, 0.3, 0.5, 0.77, 1.0, 1.3, 1.6, 1.8].map(mean));
            assert!((LOW * 0.8..0.6).contains(&mean(0.0)) && (LOW * 0.4..LOW * 1.2).contains(&mean(1.6)));
        }
        assert!((0..150).all(|i| (-20..=20).all(|k| at(&r, [i as f32 - 75.0, 50.0 + k as f32 * 0.4]) == (0, 0)) && at(&r, [i as f32 - 75.0, 5.4]) == (0, 0)));
        let b = r.plots[0].values().flat_map(|p| &p.blocks);
        assert!(b.clone().count() > 1000 && b.clone().all(|b| lies_over(height_key(4.0, 0), b.z.into()) && !lies_over(height_key(2.0, 0), b.z.into())));
    }

    /// The lanes of both directions that lie beside each other are no mirror images: how far to its right each of them is worn has nothing to do with the other.
    #[test]
    fn no_lane_mirrors_the_one_beside_it() {
        // Where the middle of what is worn lies on a lane there, from its left to its right.
        let mid = |p: [f32; 2], way: [f32; 2]| {
            let worn = drivers::across(p, way, 0.0, 0.0);
            let (sum, all) = worn.iter().map(|v| (v - LOW).max(0.0)).enumerate().fold((0.0, 0.0), |(sum, all), (i, v)| (sum + v * i as f32, all + v));
            sum / all
        };
        for way in [[1.0, 0.0], [0.0, 1.0], [0.6, 0.8], [-0.8, 0.6]] {
            let of = |i: usize, side: f32| {
                let (on, off) = (i as f32 * 9.0, side * 1.8);
                mid([way[0] * on + way[1] * off, way[1] * on - way[0] * off], way.map(|v| v * side))
            };
            let [there, back]: [Vec<f32>; 2] = [1.0, -1.0].map(|side| (0..900).map(|i| of(i, side)).collect());
            let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
            let [a, b] = [&there, &back].map(|v| mean(v));
            let by = |v: &[f32], w: &[f32], a: f32, b: f32| v.iter().zip(w).map(|(v, w)| (v - a) * (w - b)).sum::<f32>();
            let alike = by(&there, &back, a, b) / (by(&there, &there, a, a) * by(&back, &back, b, b)).sqrt();
            println!("{way:?}: {alike}");
            assert!(alike.abs() < 0.45, "{way:?}: {alike}");
        }
    }

    /// The snow of a pavement gets packed where people walk, sooner in its middle than at its edges and here sooner than there, however wide it is and however its
    /// polygons lie, also where two cells meet; where a lane goes over it the lane counts.
    #[test]
    fn pavements_are_packed_where_people_walk() {
        let paths = [along([-100.0, -8.0], [100.0, -8.0], 3.0, 0.15, 4), along([-60.0, 20.0], [60.0, 80.0], 1.6, 0.15, 6)].concat();
        let r = paved(&[street([0.0, -60.0], [0.0, 60.0], [1, 1], 9)], &paths, [0.0; 2], 120.0);
        // Of a pavement so many places along it and as far as that from its middle: after how many it is packed, the soonest first.
        let after = |spot: &dyn Fn(f32, f32) -> [f32; 2], aside: f32, kind: u8| {
            let mut all: Vec<u8> = (0..400).flat_map(|i| [-aside, aside].map(|side| spot(i as f32 / 400.0, side))).filter(|p| p[0].abs() > 6.0).map(|p| at(&r, p)).map(|(after, is)| {
                assert_eq!(is, PEOPLE as u8 + kind);
                after
            }).collect();
            all.sort_unstable();
            [all[all.len() / 10], all[all.len() / 2], all[all.len() * 9 / 10]]
        };
        let straight = |t: f32, side: f32| [-90.0 + 180.0 * t, -8.0 + side];
        let (sin, cos) = (30.0f32 / 67.082, 60.0f32 / 67.082);
        let slanting = |t: f32, side: f32| [-60.0 + (3.0 + 126.0 * t) * cos - side * sin, 20.0 + (3.0 + 126.0 * t) * sin + side * cos];
        for (spot, edge, kind) in [(&straight as &dyn Fn(f32, f32) -> [f32; 2], 1.4, 4), (&slanting, 0.7, 6)] {
            let (middle, beside) = (after(spot, 0.1, kind), after(spot, edge, kind));
            assert!(middle[0] > 8 && middle[1] < 150 && middle[2] > middle[0] + 30 && beside[1] > middle[1] + 25, "{middle:?} {beside:?}");
        }
        assert!((0..180).map(|i| -90.0 + i as f32).filter(|x| x.abs() > 4.0).all(|x| [-6.2, -9.8].iter().all(|y| at(&r, [x, *y]) == (0, 0))));
        assert!(at(&r, [1.8 + WHEELS, -8.0]).1 == 9 && at(&r, [4.5, -8.0]).1 == PEOPLE as u8 + 4);
    }

    /// A block is as high as the pavement is in it, which may lean both ways.
    #[test]
    fn pavements_are_as_high_as_they_are() {
        let high = |p: [f32; 2]| 3.0 + p[0] * 0.2 - p[1] * 0.1;
        let all: Vec<_> = along([10.0, 30.0], [50.0, 34.0], 3.0, 0.0, 3).into_iter().map(|(n, c)| (n, c.into_iter().map(|c| [c[0], c[1], high([c[0], c[1]])]).collect())).collect();
        let r = paved(&[], &all, [30.0; 2], 60.0);
        for i in 1..40 {
            let p = [10.0 + i as f32, 30.0 + i as f32 * 0.1];
            let block = p.map(|v| (v / STEP / 4.0).floor() as i32);
            let [x, y] = block.map(|v| v.rem_euclid(ACROSS as i32) as usize);
            let plot = &r.plots[0][&block.map(|v| v.div_euclid(ACROSS as i32))];
            let z = plot.blocks[usize::from(plot.index[y * ACROSS + x])].z;
            assert!(z.abs_diff(height_key(high(p), 0) as u16) <= 1, "{p:?} {z}");
        }
    }

    /// A road over a pavement or below it has nothing of that between its ruts, and the pavement has all of it at its own height: there, too.
    #[test]
    fn pavements_on_another_level_are_not_on_the_road() {
        let road = |from: [f32; 3], to: [f32; 3], ends: [u32; 2]| {
            let mut r = Road::made(from, to, [1, 1]);
            (r.ends, r.busy) = (ends, [9; 2]);
            r
        };
        let ways = Network::made(&[road([0.0, -90.0, 9.0], [0.0, 90.0, 9.0], [1, 2]), road([0.0, 90.0, 9.0], [0.0, -90.0, 9.0], [2, 1])]);
        for (z, is_there) in [(2.0, false), (9.15, true), (16.0, false)] {
            paths::made::meshes(BASE, &along([-60.0, 10.0], [60.0, 10.0], 3.0, z, 5));
            let (mut laid, r) = (Laid::default(), std::cell::RefCell::new(Ruts::default()));
            laid.meet(&ways);
            laid.look(BASE, [0.0; 2], 1000);
            assert!(laid.go_on([0.0; 2], 100.0, &|with| with(&mut r.borrow_mut()), &|| false));
            let r = r.into_inner();
            // How many points of the pavement are as high as it is, and as the road.
            let mut many = [0; 2];
            for (p, b) in r.plots.iter().flat_map(HashMap::values).flat_map(|p| p.blocks.iter().map(move |b| (p, b))) {
                let its = (0..16).filter(|k| p.point(b, *k).is_some_and(|(kind, _)| usize::from(kind) >= PEOPLE)).count();
                many[usize::from(b.z.abs_diff(height_key(9.0, 0) as u16) <= 1)] += its;
            }
            assert!(if is_there { many[1] > 20_000 } else { many[0] > 20_000 && many[1] == 0 }, "{z}: {many:?}");
            assert_eq!(at(&r, [2.0 + WHEELS, 10.0]).1, 9);
            // What is over the road or below it is laid out for itself, along all of its width.
            let other: Vec<u8> = (-20..=20).filter_map(|i| {
                let dot = [i as f32 * 0.25, 10.0].map(|v| (v / STEP).floor() as i64);
                let p = r.plots[1].get(&dot.map(|v| v.div_euclid(SIDE as i64) as i32))?;
                let [x, y] = dot.map(|v| v.rem_euclid(SIDE as i64) as usize);
                Some(p.point(p.blocks.get(usize::from(p.index[y / 4 * ACROSS + x / 4]))?, y % 4 * 4 + x % 4)?.0)
            }).collect();
            assert!(if is_there { other.is_empty() } else { other.len() > 10 && other.iter().all(|k| *k == PEOPLE as u8 + 5) }, "{z}: {other:?}");
            assert!(r.plots[2].is_empty());
        }
    }

    /// There is as much of a pavement wherever the parts of the ground begin that are laid out at once: on a square, and where a narrow one leads to it.
    #[test]
    fn pavements_do_not_go_by_the_parts() {
        let of = |by: f32| {
            let move_on = |p: [f32; 2]| p.map(|v| v + by);
            let square = (0..5).flat_map(|i| along(move_on([-11.03, -8.07 + i as f32 * 4.0]), move_on([11.04, -8.07 + i as f32 * 4.0]), 4.0, 0.15, 3));
            let r = paved(&[], &square.chain(along(move_on([11.04, 1.03]), move_on([33.0, 6.03]), 1.7, 0.15, 3)).collect::<Vec<_>>(), [PART; 2], 100.0);
            let near = |x: i32, y: i32| at(&r, move_on([(x as f32 + 0.5) * STEP, (y as f32 + 0.5) * STEP])).1;
            (-90..90).flat_map(|y| (-110..270).map(move |x| (x, y))).map(|(x, y)| near(x, y)).collect::<Vec<u8>>()
        };
        // What is on the line between two is in the middle of one with half a part more. (No cell of the mesh ends there.)
        let (a, b) = (of(PART), of(PART * 1.5));
        // (The corners are a mm off, and so an edge now and then a point.)
        let off = a.iter().zip(&b).filter(|(a, b)| a != b).count();
        assert!(a.iter().filter(|v| **v == PEOPLE as u8 + 3).count() > 15_000 && off < 60, "{off}");
    }

    /// Far from the camera a part of the ground is laid out anew only when all pavements that may be there are known, near it with each.
    #[test]
    fn pavements_come_as_they_are_known() {
        let walks = [([121.0, 124.0], [127.0, 124.0]), ([130.0, 124.0], [175.0, 124.0]), ([124.0, 130.0], [124.0, 175.0]), ([130.0, 150.0], [175.0, 150.0])];
        let known = |cam: [f32; 2]| {
            let (mut laid, r) = (Laid::default(), std::cell::RefCell::new(Ruts::default()));
            (1..=4).map(|n| {
                paths::made::meshes(BASE, &walks[..n].iter().flat_map(|(a, b)| along(*a, *b, 3.0, 0.15, 6)).collect::<Vec<_>>());
                laid.look(BASE, cam, n as u64 * 1000);
                assert!(laid.go_on(cam, 230.0, &|with| with(&mut r.borrow_mut()), &|| false));
                walks.map(|(a, b)| usize::from(at(&r.borrow(), [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5]).1) >= PEOPLE)
            }).collect::<Vec<_>>()
        };
        let (first, all) = ([true, false, false, false], [true; 4]);
        assert_eq!(known([-40.0, 150.0]), [first, first, first, all]);
        // Where a pavement does not say how many people there are some walk there, whatever others say.
        let kind = |of: &[u8]| {
            let all: Vec<_> = of.iter().enumerate().flat_map(|(i, p)| along([10.0, 10.0 + i as f32 * 10.0], [50.0, 10.0 + i as f32 * 10.0], 3.0, 0.15, *p)).collect();
            at(&paved(&[], &all, [30.0, 20.0], 60.0), [30.0, 10.0]).1
        };
        assert_eq!([kind(&[0, 0]), kind(&[0, 5]), kind(&[5, 0])], [PEOPLE as u8 + 3, PEOPLE as u8 + 3, PEOPLE as u8 + 5]);
        assert_eq!(known([110.0, 150.0]), [first, [true, true, false, false], [true, true, true, false], all]);
    }

    /// In a bend and over a junction no rut has a gap or a step: along the way a lane goes there is always one.
    #[test]
    fn ruts_go_on_round_bends_and_over_junctions() {
        let round = |i: usize| [(i as f32 * 0.3).sin() * 40.0, 40.0 - (i as f32 * 0.3).cos() * 40.0];
        let bend: Vec<_> = (0..5).map(|i| street(round(i), round(i + 1), [1, 1], 7)).collect();
        let r = ruts(&bend, [0.0; 2], 100.0);
        // (At its ends it begins and ends slowly.)
        for i in 0..60 {
            let turn = 0.45 + i as f32 * 0.01;
            // The lane out is on the right, so farther from the middle of the bend; its nodes are on the circle, what is between them inside.
            for off in [-1.8 - WHEELS, -1.8 + WHEELS, 1.8 - WHEELS, 1.8 + WHEELS] {
                let there = most(&r, [turn.sin() * (40.0 - off), 40.0 - turn.cos() * (40.0 - off)], [turn.sin(), -turn.cos()]).0;
                assert!(there > 115, "{turn} {off}: {there}");
            }
        }
        // A busy street and another one that crosses it: both go on, and who turns off leaves less. But the ruts of a quiet one end where the snow
        // of the busy one is dirty.
        for other in [6, 4] {
            let r = ruts(&[street([-140.0, 0.0], [140.0, 0.0], [1, 1], 9), street([0.0, -140.0], [0.0, 140.0], [1, 1], other)], [0.0; 2], 100.0);
            for (i, side) in (0..1600).flat_map(|i| [-1.8 - WHEELS, -1.8 + WHEELS, 1.8 - WHEELS, 1.8 + WHEELS].map(move |side| (i, side))) {
                let x = -80.0 + i as f32 * 0.1;
                let [along, across] = [most(&r, [x, side], [0.0, 1.0]), most(&r, [side, x], [1.0, 0.0])];
                let its = across.0 > 130 && (other as u8 - 2..=other as u8).contains(&across.1);
                let goes_on = if x.abs() > 4.8 { its } else if other == 4 { !its && across.1 > 6 || x.abs() > 3.0 } else { across.0 > 96 };
                let much = if x.abs() > 40.0 { 9..=9 } else { 6..=9 };
                assert!(along.0 > 130 && much.contains(&along.1) && goes_on, "{x} {side} {along:?} {across:?}");
            }
        }
        let r = ruts(&[street([-100.0, 0.0], [100.0, 0.0], [1, 1], 5), street([0.0, -100.0], [0.0, 100.0], [1, 1], 4)], [0.0; 2], 100.0);
        let turns = |p: &&(u8, u8)| p.1 == 2 || p.1 == 3;
        let all: Vec<(u8, u8)> = (0..4000).map(|i| at(&r, [(i % 63) as f32 * 0.25 - 8.0, (i / 63) as f32 * 0.25 - 8.0])).collect();
        assert!(all.iter().filter(turns).filter(|p| p.0 > 200).count() > 20, "{}", all.iter().filter(turns).count());
    }

    /// The more traffic the less is left. A night with snow covers the quiet streets, on the busy ones most of it is gone at any time; in
    /// the morning cars drive all of them free again as far as they do.
    #[test]
    fn streets_go_by_traffic_and_snow() {
        let noon = left_at(12.0, [0.0; 2], 0.0);
        assert!(noon.0[0] == 255 && noon.0[..PEOPLE].is_sorted_by(|a, b| a >= b) && noon.0[PEOPLE..].is_sorted_by(|a, b| a >= b), "{noon:?}");
        assert!(noon.0[PEOPLE] > 230 && (130..190).contains(&noon.0[PEOPLE + 1]) && noon.0[KINDS - 1] < 12, "{noon:?}");
        assert!(noon.0[1] > 190 && (110..200).contains(&noon.0[3]) && noon.0[8] < 40 && noon.0[12] < 12, "{noon:?}");
        let night = left_at(28.0, [20.0, 34.0], 1.0);
        assert!(night.0[3] > 215 && night.0[5] > 190 && night.0[15] < 140, "{night:?}");
        let morning = left_at(34.0, [20.0, 30.0], 1.0);
        assert!(morning.0[3] + 25 < night.0[3] && morning.0[8] < 60 && morning.0[15] < 20, "{morning:?}");
        // At night there are fewer people than there is traffic.
        let part = |kind: usize| Traffic::takes(kind, 0.25) / Traffic::takes(kind, 1.0);
        assert!((part(10) - 0.25).abs() < 0.01 && part(KINDS - 1) < 0.15);
        // Asleep from ten to eight, as the clock jumps: it snowed.
        let mut t = Traffic::default();
        let evening = t.goes_on(22 * 3600, 0.0, [true; 2]);
        let slept = t.goes_on(32 * 3600, 0.0, [true; 2]);
        assert!(slept.0[3] > evening.0[3] + 15 && slept.0[4] > evening.0[4] + 15 && slept.0[12] < 40, "{evening:?} {slept:?}");
        // Another game, or a clock put back: as if it had lain there for a day.
        let mut other = Traffic::default();
        assert_eq!((t.goes_on(12 * 3600, 0.0, [true; 2]), t.clock), (other.goes_on(12 * 3600, 0.0, [true; 2]), 12 * 3600));
    }

    /// The less is left the lower and the barer it gets, first where most of the wheels go; with all of it nothing is to be seen.
    #[test]
    fn worn_snow_looks_lower_and_then_bare() {
        let worn = |i: usize| i as f32 / 20.0;
        let (left, off) = (|i: usize| 1.0 - i as f32 / 50.0, |went: f32| LOW + (1.0 - LOW) * went);
        assert!((0..=20).all(|i| Looks::of(1.0, worn(i), 1.0, true, 1.0) == [255, 255, 0]));
        // Where few drive the snow is pressed, the deeper the more of all do, till it gets thin; beside that nothing is to be seen.
        for went in [0.2, 0.4, 0.7, 1.0f32] {
            let all: Vec<_> = (0..=50).map(|i| Looks::of(left(i), off(went), 0.0, true, 0.0)).collect();
            let is_thin = all.iter().position(|l| l[0] < 255).unwrap_or(all.len());
            assert!(all[..is_thin].is_sorted_by(|a, b| a[1] >= b[1]) && all[is_thin..].iter().all(|l| f32::from(l[0]) < NOT_THIN * 255.0 && l[1] == 255), "{went} {all:?}");
            assert!(all.is_sorted_by(|a, b| a[0] >= b[0]) && all[20][1] < 235 && all.iter().all(|l| l[2] == 0), "{went} {all:?}");
            assert!((0..=50).all(|i| { let [cover, _, dirt] = Looks::of(left(i), off(went), 1.0, false, 1.0); (cover, dirt) == (255, 0) }));
        }
        assert!((0..=50).all(|i| (0..=7).all(|k| Looks::of(left(i), worn(k), 0.0, true, 0.0) == [255, 255, 0])));
        // On a busy one it is nowhere pressed, but dirty: the more the less is left and the nearer it is. From one place to one that is worn a little more
        // there is no step in how dirty it is, so that no edge of any shape is seen there.
        for i in 0..=50 {
            let all: Vec<_> = (0..=100).map(|k| Looks::of(left(i), k as f32 / 100.0, 0.0, true, 1.0)).collect();
            let (dirt, slush) = (|l: &[u8; 3]| l[2] % 16, |l: &[u8; 3]| l[2] / 16);
            assert!(all.iter().all(|l| l[1] == 255) && all.is_sorted_by(|a, b| a[0] >= b[0] && dirt(a) <= dirt(b) && dirt(b) - dirt(a) <= 1), "{i} {all:?}");
            // Nor in how much of it is slush: that is none of it, or all of it along where the wheels go.
            assert!(all.is_sorted_by(|a, b| slush(a) <= slush(b) && slush(b) - slush(a) <= 1) && [0, 15].contains(&slush(&all[35])) && slush(&all[10]) == 0, "{i} {all:?}");
            assert!((slush(&all[35]) == 15) == (i >= 5), "{i} {all:?}");
        }
        for k in 0..=20 {
            assert!((0..50).all(|i| Looks::of(left(i), worn(k), 0.0, true, 1.0)[2] % 16 <= Looks::of(left(i + 1), worn(k), 0.0, true, 1.0)[2] % 16));
        }
        let across: Vec<u8> = (0..=20).map(|k| Looks::of(0.0, worn(k), 0.0, true, 1.0)[2] % 16).collect();
        assert!(across[0] == 0 && (5..=7).contains(&across[4]) && (11..=13).contains(&across[8]) && across[20] == DIRTS, "{across:?}");
        // The edge of a rut is all of the snow there, clean or dirty, from where on it is no longer thin.
        let far = |cover: f32, dirt: u8| from_far([(cover * 255.0) as u8, 255, dirt]);
        assert!([(0.55, 0, dirty(5)), (0.75, 0, 255), (1.0, 0, 255), (0.75, 3, dirty(2)), (0.45, 0, 114), (0.51, 0, 130)].iter().all(|(c, d, to)| far(*c, *d) == ([*to, 255], *to <= 130)));
        // With less of the snow or more dirt it is never lighter.
        assert!((0..16).all(|d| (128..255).all(|c| from_far([c, 255, d]).0[0] <= from_far([c + 1, 255, d]).0[0] && (d == 15 || from_far([c, 255, d + 1]).0[0] <= from_far([c, 255, d]).0[0]))));
        // It says as well which of it is slush, by its lowest bit where it is thin.
        assert!(far(0.75, ALL_SLUSH | 3) == ([dirty(2), 255], true) && far(0.75, 0x80 | 3) == ([dirty(2), 255], false));
        assert!([(3, 0), (0x80 | 3, 0), (ALL_SLUSH | 3, 1)].iter().all(|(d, odd)| { let ([cover, _], thin) = far(0.45, *d); thin && cover % 2 == *odd }));
        let bare = |left: f32, went: f32| f32::from(Looks::of(left, off(went), 0.0, true, 1.0)[0]) < EDGE * 255.0;
        assert!(bare(0.05, 1.0) && bare(0.05, 0.5) && !bare(0.05, 0.45) && !bare(0.3, 1.0) && bare(0.2, 0.95) && !bare(0.2, 0.8));
    }

    /// Both pictures have them, and a picture that is moved on, told that more is worn, or gets them later is as one made then.
    #[test]
    fn pictures_with_ruts_are_the_same_however_they_came_about() {
        let all = [street([-160.0, -3.0], [160.0, 40.0], [2, 2], 10), street([0.0, -140.0], [10.0, 150.0], [1, 1], 3)];
        // With pavements where few people walk, so many as on most, and the most.
        let walks = [(-14.0, 1), (-26.0, 3), (-44.0, 7)].map(|(y, people)| along([-110.0, y], [110.0, y], 2.6, 0.0, people)).concat();
        for (side, fade) in [(NEAR_SIDE, 0.0), (2048, FADE)] {
            let (now, half) = (1_000_000, side as f32 * STEP * 0.5);
            let mut store = Store { ruts: paved(&all, &walks, [0.0; 2], 160.0), ..Store::default() };
            let look = |store: &mut Store, hour: f32| store.ruts.left = left_at(hour, [0.0; 2], 0.0);
            let anew = |store: &Store, mid: [f32; 2]| {
                let mut s = None;
                Sheet::lay(&mut s, mid, side, fade, now, &store.around(mid.map(|v| v - half), half * 2.0));
                s.unwrap()
            };
            let same = |a: &Sheet, b: &Sheet, what: &str| {
                assert!(a.from == b.from && a.cover == b.cover && a.press == b.press && a.deep == b.deep && a.dirt == b.dirt, "{side} {what}: {}", a.cover.iter().zip(&b.cover).filter(|(a, b)| a != b).count());
                assert!(a.packed == b.packed && a.fine == b.fine && a.sole == b.sole, "{side} {what}");
            };
            look(&mut store, 12.0);
            let first = anew(&store, [0.0; 2]);
            assert!(fade > 0.0 || first.sole.iter().filter(|s| **s < 200).count() > 3000);
            let has = |s: &Sheet, bare: u8| s.cover.iter().filter(|c| **c < bare).count();
            assert!(first.dirt.iter().filter(|d| **d > 0).count().max(first.cover.iter().filter(|c| how_dirty(**c).is_some()).count()) > 5000);
            assert!(has(&first, 150) > 2000 && first.packed.iter().filter(|p| **p != WHITE).count() > 1000);
            // Looked at till nothing is due.
            let settle = |s: &mut Sheet, store: &Store| {
                for i in 0..400 {
                    s.now = now + i * 200;
                    s.refresh(|from, span| store.around(from, span));
                }
                s.now = now;
            };
            let mut s = anew(&store, [0.0; 2]);
            look(&mut store, 4.0);
            s.wear(store.ruts.left);
            settle(&mut s, &store);
            same(&s, &anew(&store, [0.0; 2]), "at night");
            assert!(has(&s, 150) != has(&first, 150) && has(&s, 150) > 0);
            // Chosen to be packed only: nothing is bare any more.
            let was = std::mem::replace(&mut store.ruts.left.1, [false; 2]);
            s.wear(store.ruts.left);
            settle(&mut s, &store);
            same(&s, &anew(&store, [0.0; 2]), "packed");
            // (But for prints on thin snow, which the large picture has as such.)
            assert!(was == [true; 2] && (fade > 0.0 || has(&s, 255) == 0) && s.dirt.iter().all(|d| *d == 0));
            store.ruts.left.1 = [true; 2];
            let mut s = Some(anew(&store, [0.0; 2]));
            for mid in [[14.0, 3.0], [31.0, -12.0], [20.0, -30.0]] {
                Sheet::lay(&mut s, mid, side, fade, now, &store.around(mid.map(|v| v - half), half * 2.0));
            }
            let s = s.unwrap();
            let mut there = anew(&store, s.mid());
            if fade > 0.0 {
                // Of the large one the edge fades by where it is, which is drawn when all is.
                there.packed.clone_from(&s.packed);
            }
            same(&s, &there, "moved on");
            // At first there was nothing.
            let mut empty = Store { ruts: Ruts { left: store.ruts.left, ..Ruts::default() }, ..Store::default() };
            let mut s = anew(&empty, [0.0; 2]);
            assert!(!s.any);
            empty.ruts = std::mem::take(&mut store.ruts);
            let laid = empty.ruts.take(0);
            assert!(laid.len() > 10 && empty.ruts.take(0).is_empty() && !empty.ruts.take(1).is_empty());
            laid.into_iter().for_each(|(from, span)| s.laid(from, span));
            settle(&mut s, &empty);
            same(&s, &anew(&empty, [0.0; 2]), "laid out later");
        }
    }

    /// Where the traffic of a street gets from that of few to more, in one go, bit by bit or hardly, its wear begins with nothing: no clean snow lies next to slush, wheels that
    /// roll over all that leave no dents that end from one point to the next, and some m farther on the street is as worn as any.
    #[test]
    fn wear_begins_with_nothing_where_a_street_gets_busier() {
        let street = |y: f32, first: u32, nodes: &[(f32, u8)]| {
            let one = |a: (f32, u8), b: (f32, u8), ends: [usize; 2]| {
                let mut r = Road::made([a.0, y, 5.0], [b.0, y, 5.0], [1, 1]);
                (r.ends, r.busy) = (ends.map(|e| first + e as u32), [a.1, b.1]);
                r
            };
            nodes.windows(2).enumerate().flat_map(|(i, w)| [one(w[0], w[1], [i, i + 1]), one(w[1], w[0], [i + 1, i])]).collect::<Vec<_>>()
        };
        let bit_by_bit = street(0.0, 100, &[(-90.0, 3), (-50.0, 3), (-10.0, 6), (90.0, 6)]);
        let at_once = street(14.0, 200, &[(-90.0, 2), (-8.0, 2), (0.0, 9), (90.0, 9)]);
        let hardly = street(-14.0, 300, &[(-90.0, 5), (-20.0, 4), (20.0, 5), (90.0, 4)]);
        let mut store = Store { ruts: super::made::of(&Network::made(&[bit_by_bit, at_once, hardly].concat()), [0.0; 2], 60.0), ..Store::default() };
        store.ruts.left = left_at(12.0, [0.0; 2], 0.0);
        let now = 1_000_000;
        for i in 0..40 {
            let x = i as f32 * 2.5 - 58.0;
            store.add(Line { a: [x, -20.0], b: [x + 16.0, 20.0], at: now - 1000, half: 0.12, z: [high(5.0); 2], whose: Whose::Others, pressed: false, pass: 31 << 11 | 5, tread: [0; 2] });
        }
        let mut sheet = None;
        Sheet::lay(&mut sheet, [0.0; 2], NEAR_SIDE, 0.0, now, &store.around([-NEAR_SPAN * 0.5; 2], NEAR_SPAN));
        let s = sheet.unwrap();
        let there = |i: usize| s.seen(i, s.press[i], false);
        let (slush, is_thin) = (|i: usize| s.dirt[i] >> 4, |i: usize| f32::from(there(i).0) < NOT_THIN * 255.0);
        let is_dent = |i: usize| there(i).0 >= 200 && there(i).1 < 90;
        let about: Vec<usize> = (0..s.side * s.side).filter(|i| [i % s.side, i / s.side].iter().all(|v| (90..s.side - 90).contains(v))).collect();
        let many = |is: &dyn Fn(usize) -> bool| about.iter().filter(|i| is(**i)).count();
        let beside = |i: usize| [i + 1, i - 1, i + s.side, i - s.side];
        let (steps, all) = (many(&|i| slush(i) >= 12 && beside(i).iter().any(|n| s.dirt[*n] == 0)), many(&|i| slush(i) >= 12));
        assert!(steps == 0 && all > 40_000, "{steps} of {all}");
        let (cut, all) = (many(&|i| is_dent(i) && beside(i).iter().any(|n| is_thin(*n))), many(&is_dent));
        assert!(cut * 1000 < all && all > 10_000, "{cut} of {all}");
        // The lane to the east of the second street.
        let worn = |x: i32| (-13..=13).map(|k| at(&store.ruts, [x as f32, 12.0 + k as f32 * 0.1])).max().unwrap();
        assert!((-6..=-4).all(|x| (1..160).contains(&worn(x).0)) && (0..60).all(|x| worn(x).0 > 250 && usize::from(worn(x).1) > FEW_DRIVE), "{:?}", (-14..10).map(worn).collect::<Vec<_>>());
    }

    /// Of a road over another one the picture shows the one he is on, with the tracks there: whoever left them, and in both pictures. Once he is on the
    /// other one it has all that is there, as if it were drawn anew.
    #[test]
    fn of_two_roads_over_each_other_the_one_he_is_on_is_seen() {
        let road = |from: [f32; 3], to: [f32; 3], ends: [u32; 2]| {
            let mut r = Road::made(from, to, [2, 2]);
            (r.ends, r.busy) = (ends, [10; 2]);
            r
        };
        let (mut laid, r) = (Laid::default(), std::cell::RefCell::new(Ruts::default()));
        // From south to north 10 m over the one from west to east.
        laid.meet(&Network::made(&[road([0.0, -90.0, 15.0], [0.0, 90.0, 15.0], [1, 2]), road([0.0, 90.0, 15.0], [0.0, -90.0, 15.0], [2, 1]),
            road([-90.0, 0.0, 5.0], [90.0, 0.0, 5.0], [3, 4]), road([90.0, 0.0, 5.0], [-90.0, 0.0, 5.0], [4, 3])]));
        assert!(laid.go_on([0.0; 2], 100.0, &|with| with(&mut r.borrow_mut()), &|| false));
        let mut store = Store { ruts: r.into_inner(), ..Store::default() };
        assert!(!store.ruts.plots[1].is_empty() && store.ruts.plots[2].is_empty());
        store.ruts.left = left_at(12.0, [0.0; 2], 0.0);
        let now = 1_000_000;
        // His own track and another one below, beside the lanes there; and one on the road above.
        for (y, whose) in [(20.0, Whose::Player), (30.0, Whose::Others)] {
            for i in 0..20 {
                let x = i as f32 * 2.0 - 20.0;
                store.add(Line { a: [x, y], b: [x + 2.0, y], at: now - 1000, half: 0.12, z: [high(5.0); 2], whose, pressed: false, pass: 1 << 11 | 5, tread: [0; 2] });
            }
        }
        (0..20).for_each(|i| store.add(Line { a: [0.0, i as f32 * 2.0 + 14.0], b: [0.0, i as f32 * 2.0 + 16.0], at: now - 5000, half: 0.12, z: [high(15.0); 2], whose: Whose::Others, pressed: false, pass: 1 << 11 | 6, tread: [0; 2] }));
        for (side, fade) in [(NEAR_SIDE, 0.0), (2048, FADE)] {
            let (half, mut s) = (side as f32 * STEP * 0.5, None);
            let mut all: Vec<Vec<(Point, u64)>> = Vec::new();
            for (camera, over) in [(7.0, false), (17.5, true), (60.0, true), (6.3, false)] {
                store.seen = Level::of(camera);
                let anew = s.is_none();
                if anew {
                    Sheet::lay(&mut s, [0.0; 2], side, fade, now, &store.around([-half; 2], half * 2.0));
                }
                let s = s.as_mut().unwrap();
                s.see(store.seen);
                for _ in 0..200 {
                    s.due = 0;
                    s.refresh(|from, span| store.around(from, span));
                }
                let there = |x: f32, y: f32, z: f32| {
                    let [x, y] = [(x - s.from[0]) / STEP, (s.from[1] + s.span() - y) / STEP].map(|v| v as usize);
                    s.point(y * side + x) != UNTOUCHED && (s.height[y / 4 * (side / 4) + x / 4] & 0xFFFF).abs_diff(height_key(z, 0)) <= 1
                };
                let lanes = [-6.0, -2.0, 2.0, 6.0].map(|lane| lane + WHEELS);
                let upper = lanes.iter().all(|x| there(*x, 1.0, 15.0) && there(*x, 20.0, 15.0) && there(*x, 30.0, 15.0)) && there(0.0, 20.0, 15.0);
                let lower = lanes.iter().all(|y| there(1.0, *y, 5.0) && there(-7.0, *y, 5.0)) && (-19..19).all(|x| there(x as f32, 20.0, 5.0) && there(x as f32, 30.0, 5.0));
                assert_eq!([upper, lower], [over, !over], "{side} {camera}");
                // (Beside the upper road both are there at any time.)
                let beside = |x: f32, y: f32| { let [x, y] = [(x - s.from[0]) / STEP, (s.from[1] + s.span() - y) / STEP].map(|v| v as usize); s.point(y * side + x) != UNTOUCHED };
                assert!(lanes.iter().all(|v| beside(-30.0, *v) && beside(*v, 40.0)) && [14.0, -14.0].iter().all(|x| beside(*x, 20.0) && beside(*x, 30.0)));
                all.push((0..side * side).map(|i| (s.point(i), s.height[i / side / 4 * (side / 4) + i % side / 4] & 0xFFFF)).collect());
            }
            assert!(all[1] == all[2] && all[0] == all[3], "{side}");
            assert!(all[0] != all[1]);
        }
    }

    /// The same streets are not laid out twice, those far behind go, and new ones come where he goes.
    #[test]
    fn only_what_is_about_is_kept() {
        use super::super::roads::Lanes;
        use super::super::roads::made::network;
        const AT: usize = 0x6200_0000_0000;
        network(AT, &[street([-500.0, 0.0], [500.0, 0.0], [1, 1], 5)], 5.0);
        let (mut roads, mut laid, r) = (Lanes::default(), Laid::default(), std::cell::RefCell::new(Ruts::default()));
        let mut look = |x: f32, now: u64| {
            roads.look(AT, [x, 0.0, 7.0], now);
            roads.others().into_iter().for_each(|all| laid.others(BASE, all));
            assert!(laid.go_on([x, 0.0], 100.0, &|with| with(&mut r.borrow_mut()), &|| false));
            r.borrow_mut().take(1);
            r.borrow_mut().take(0).len()
        };
        assert!(look(0.0, 1000) >= 4);
        assert_eq!((look(3.0, 3000), look(-20.0, 5000)), (0, 0));
        assert!(look(120.0, 7000) >= 1 && most(&r.borrow(), [200.0, -1.8 - WHEELS], [0.0, 1.0]).0 > 150);
        assert!(look(420.0, 9000) >= 2 && at(&r.borrow(), [0.0, -1.8 - WHEELS]) == (0, 0));
        assert!(r.borrow().bytes() < 1 << 20);
    }

    /// How long all of a town takes, and how much room.
    #[test]
    #[ignore = "takes a while"]
    fn time_of_a_town() {
        use super::super::roads::made::network;
        let all: Vec<_> = (0..24).flat_map(|i| {
            let at = i as f32 * 40.0 - 460.0;
            let (lanes, traffic) = if i % 4 == 0 { ([2, 2], 10) } else { ([1, 1], 4) };
            [street([-480.0, at], [480.0, at], lanes, traffic), street([at, -480.0], [at, 480.0], lanes, traffic)]
        }).collect();
        let from = std::time::Instant::now();
        let r = ruts(&all, [0.0; 2], 450.0);
        println!("{} plots, {:.1} MB in {:?}", r.plots[0].len(), r.bytes() as f32 / 1e6, from.elapsed());
        // The same with pavements on both sides, as far as the game has them.
        let beside = (0..24).filter(|i| (4..19).contains(i)).flat_map(|i| [-7.6, 7.6].map(|by| i as f32 * 40.0 - 460.0 + by));
        let walks: Vec<_> = beside.flat_map(|at| [along([-300.0, at], [300.0, at], 2.8, 0.1, 5), along([at, -300.0], [at, 300.0], 2.8, 0.1, 5)]).flatten().collect();
        network(BASE, &all, 0.0);
        paths::made::meshes(BASE, &walks);
        let (mut roads, mut laid, r) = (super::super::roads::Lanes::default(), Laid::default(), std::cell::RefCell::new(Ruts::default()));
        roads.look(BASE, [0.0; 3], 1000);
        laid.others(BASE, roads.others().unwrap());
        let from = std::time::Instant::now();
        laid.look(BASE, [0.0; 2], 1000);
        let read = from.elapsed();
        assert!(laid.go_on([0.0; 2], 450.0, &|with| with(&mut r.borrow_mut()), &|| false));
        let r = r.into_inner();
        println!("{} plots, {:.1} MB with pavements in {:?} and {read:?} for reading; {}", r.plots[0].len(), r.bytes() as f32 / 1e6, from.elapsed() - read, laid.says(&r, BASE, [0.0; 2]));
        let store = Store { ruts: Ruts { left: left_at(12.0, [0.0; 2], 0.0), ..r }, ..Store::default() };
        for (side, fade) in [(NEAR_SIDE, 0.0), (4096, FADE), (6144, FADE)] {
            let (from, half) = (std::time::Instant::now(), side as f32 * STEP * 0.5);
            let mut s = None;
            Sheet::lay(&mut s, [0.0; 2], side, fade, 1000, &store.around([-half; 2], half * 2.0));
            println!("{side}: {:?}, {} blocks", from.elapsed(), s.unwrap().marked.iter().filter(|m| **m).count());
        }
    }
}
