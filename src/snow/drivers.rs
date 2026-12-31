//! Where on a lane its drivers go, for [`super`]. Nobody keeps just to its middle, but most stay near it, where others went before: they stray from there by
//! a hand's breadth over some 100 m, and only some by more. No two kinds of vehicle have their wheels just as far apart. So what they wear is no even
//! groove: it lies where the lane is all the way, wider here and narrower there, with soft edges, and beside it are the tracks of single ones. All of it
//! goes by the place on the map and by which lane of the street it is, so it is the same each time it is laid out, and wherever a lane begins that is known.

use std::sync::OnceLock;

use super::*;

/// One of those who drive there: how far beside his middle his wheels are and half how wide a tyre is (m); how far he strays (m, mostly) and how many go as
/// he does, on a street with traffic and on a quiet one.
struct Driver {
    wheels: f32,
    tyre: f32,
    strays: [f32; 2],
    many: [f32; 2],
}

const fn driver(wheels: f32, tyre: f32, strays: [f32; 2], many: [f32; 2]) -> Driver {
    Driver { wheels, tyre, strays, many }
}

/// On a street with traffic nearly all keep to where others went; some of them are vans and lorries. Where few drive there are hardly any ruts to keep to,
/// and each of the first of these is seen for himself.
const MOST: usize = 12;
const ALL: [Driver; MOST] = [
    driver(0.75, 0.11, [0.05, 0.13], [3.0, 2.4]),
    driver(0.78, 0.11, [0.06, 0.17], [2.8, 1.9]),
    driver(0.73, 0.12, [0.07, 0.22], [2.4, 1.4]),
    driver(0.94, 0.16, [0.14, 0.16], [1.4, 1.0]),
    driver(0.80, 0.12, [0.30, 0.34], [1.0, 0.9]),
    driver(0.81, 0.12, [0.08; 2], [2.0, 0.0]),
    driver(0.77, 0.12, [0.15; 2], [1.8, 0.0]),
    driver(0.71, 0.11, [0.19; 2], [1.6, 0.0]),
    driver(0.85, 0.13, [0.18; 2], [1.5, 0.0]),
    driver(0.79, 0.12, [0.24; 2], [1.4, 0.0]),
    driver(0.74, 0.11, [0.42; 2], [0.7, 0.0]),
    driver(0.82, 0.12, [0.34; 2], [0.9, 0.0]),
];
/// A street is quiet with no more traffic than the first of these, and not at all from the second on.
const QUIET: [f32; 2] = [3.5, 6.5];
/// So far all of them stray together (m, mostly), and of those the snow is worn as much as it gets where so many of all went: with traffic and without. No
/// vehicle's own track is farther beside its wheels than the last (m).
const TOGETHER: [f32; 2] = [0.05, 0.08];
const FAR_ASIDE: f32 = 0.45;
const ENOUGH: [f32; 2] = [0.36, 0.42];
/// Where more went than that it is told, too, up to so many times as many: there no streak and no lump makes the snow less worn. And what is enough is
/// more or less by such a part (mostly) from place to place, for each of the two ruts on its own: so they are wider and narrower.
const MORE_THAN: f32 = 1.7;
const UNEVENLY: f32 = 0.34;
/// The snow at a tyre's side is pressed over so much (m): more than the points are apart, so that its edge is even between them.
const EDGES: f32 = 0.18;
/// Where so many of all went it is as dirty as where most did.
const DIRTIES_IT: f32 = 0.06;

/// A wave over the map: how many turns it has in a m to the east and to the north, and where in its turn it is at the middle of the map for each of those it
/// is of, in the leftmost lane of a street, and how much farther on in the next one (both in turns). And how much farther on it is for who goes east, and
/// for who goes north: else the leftmost lanes of both directions, which lie beside each other, would be each other's mirror image.
struct Wave<const N: usize> {
    turns: [f64; 2],
    at: [f32; N],
    beside: [f32; N],
    going: [[f32; 2]; N],
}
/// That is no more than this, as a lane that bends gets from the one to the other.
const GOING: f32 = 0.35;
/// The waves of which the drivers' ways are made: for each of them, and for all together. They are so long (m) in all directions: nobody swerves, and a lane
/// that bends is no other than a straight one. And those for how wide the two ruts are.
const WHO: usize = MOST + 1;
const SLOWLY: [f32; 2] = [75.0, 180.0];
const WIDELY: [f32; 2] = [15.0, 44.0];

/// A number from 0 to 1 by chance, always the same for these two.
fn chance(i: usize, seed: u32) -> f32 {
    let mut n = (i as u32).wrapping_mul(0x9E37_79B1) ^ seed.wrapping_mul(0xC2B2_AE3D);
    n = (n ^ n >> 15).wrapping_mul(0x2C1B_3C6D);
    n = (n ^ n >> 12).wrapping_mul(0x297A_2D39);
    ((n ^ n >> 15) & 0xFFFF) as f32 / 65535.0
}

fn soft(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// So many waves of these lengths, in directions all round.
fn waves<const N: usize>(many: usize, [least, most]: [f32; 2], seed: u32) -> Vec<Wave<N>> {
    use std::f64::consts::PI;
    let one = |i: usize| {
        let (way, long) = ((i as f64 + f64::from(chance(i, seed))) * PI / many as f64, f64::from(least * (most / least).powf(chance(i * 7 % many, seed + 1))));
        let of = |k: usize, by: u32| chance(i * N + k, seed + by);
        Wave {
            turns: [way.cos() / long, way.sin() / long],
            at: std::array::from_fn(|k| of(k, 2)),
            beside: std::array::from_fn(|k| 0.25 + 0.5 * of(k, 3)),
            going: std::array::from_fn(|k| [4, 5].map(|by| GOING * (of(k, by) * 2.0 - 1.0))),
        }
    };
    (0..many).map(one).collect()
}

static WAYS_GO: LazyLock<Vec<Wave<WHO>>> = LazyLock::new(|| waves(9, SLOWLY, 21));
static WIDE: LazyLock<Vec<Wave<2>>> = LazyLock::new(|| waves(8, WIDELY, 41));

/// What the waves come to at a place in this lane of the street, which goes this way there, for each of those they are of: mostly between -1 and 1.
fn swell<const N: usize>(waves: &[Wave<N>], p: [f32; 2], way: [f32; 2], which: f32) -> [f32; N] {
    let mut to = [0.0f32; N];
    for w in waves {
        let turns = w.turns[0] * f64::from(p[0]) + w.turns[1] * f64::from(p[1]);
        let turns = (turns - turns.floor()) as f32;
        for (k, to) in to.iter_mut().enumerate() {
            *to += ((turns + w.at[k] + which * w.beside[k] + way[0] * w.going[k][0] + way[1] * w.going[k][1]) * std::f32::consts::TAU).sin();
        }
    }
    to.map(|v| v * (2.0 / waves.len() as f32).sqrt())
}

/// Of those who drive on a quiet street so many are seen for themselves ([`super::wheels`]). They stray so far (m, mostly): no two of them go quite where the other did.
pub(super) const FEW: usize = 5;
const SINGLES: [f32; FEW] = [0.12, 0.26, 0.18, 0.24, 0.42];
static THEY_GO: LazyLock<Vec<Wave<{ FEW + 1 }>>> = LazyLock::new(|| waves(7, SLOWLY, 83));

/// How far to the right of the lane's middle (m) both wheels of each of them are at this place (see [`across`]).
pub(super) fn singles(p: [f32; 2], way: [f32; 2], which: f32) -> [[f32; 2]; FEW] {
    let off = swell(&THEY_GO, p, way, which).map(|v| v.clamp(-2.4, 2.4));
    std::array::from_fn(|n| {
        let mid = off[n] * SINGLES[n] + off[FEW] * TOGETHER[1];
        [mid - ALL[n].wheels, mid + ALL[n].wheels]
    })
}

/// Half how wide a tyre of one of them is (m).
pub(super) fn tyre(n: usize) -> f32 {
    ALL[n.min(FEW - 1)].tyre
}

/// How far to the right of where it is a vehicle of the traffic would be there if one of these drove it; `n`: which one.
pub(super) fn strays(p: [f32; 2], n: usize) -> f32 {
    let (off, n) = (swell(&WAYS_GO, p, [0.0; 2], (n / MOST) as f32), n * 7 % MOST);
    let of = |v: [f32; 2]| (v[0] + v[1]) * 0.5;
    (off[n] * of(ALL[n].strays) + off[MOST] * of(TOGETHER)).clamp(-FAR_ASIDE, FAR_ASIDE)
}

/// So many places across a lane, from [`REACH`] to its left to as far to its right, are told of.
const PLACES: usize = 112;
const APART: f32 = REACH * 2.0 / (PLACES - 1) as f32;

/// How much the snow is worn at each of them (see [`LOW`]).
pub(super) type Across = [f32; PLACES];

/// The same so far to the right of the lane's middle (m), and so far (0 to 1) from the one place on it to the other.
pub(super) fn between(of: [&Across; 2], beside: f32, t: f32) -> f32 {
    let at = ((beside + REACH) * (1.0 / APART)).clamp(0.0, (PLACES - 1) as f32 - 0.001);
    let i = at as usize;
    let [a, b] = of.map(|all| all[i] + (all[i + 1] - all[i]) * (at - i as f32));
    a + (b - a) * t
}

/// How quiet a street with so much traffic is (of 1).
pub(super) fn quiet(traffic: f32) -> f32 {
    ((QUIET[1] - traffic) / (QUIET[1] - QUIET[0])).clamp(0.0, 1.0)
}

/// How the snow is worn across a lane at this place, by those who drive there; `way`: which way they go (of length 1), `which`: which lane of the street it is
/// ([`super::Lane`]), `quiet`: how quiet that is as a whole ([`quiet`]).
pub(super) fn across(p: [f32; 2], way: [f32; 2], which: f32, quiet: f32) -> Across {
    let of = |v: [f32; 2]| v[0] + (v[1] - v[0]) * quiet;
    let off = swell(&WAYS_GO, p, way, which).map(|v| v.clamp(-2.4, 2.4));
    let (mut to, mut all) = ([0.0f32; PLACES], 0.0);
    for (d, by) in ALL.iter().zip(off) {
        // (Nothing of anybody goes farther out than a lane reaches: it would end there in a line.)
        let most = REACH - d.wheels - d.tyre - EDGES * 0.5;
        let (many, mid) = (of(d.many), (by * of(d.strays) + off[MOST] * of(TOGETHER)).clamp(-most, most));
        if many <= 0.0 {
            continue;
        }
        all += many;
        for mid in [mid - d.wheels, mid + d.wheels] {
            let far = d.tyre + EDGES * 0.5;
            let [from, last] = [mid - far, mid + far].map(|v| ((v + REACH) / APART).clamp(0.0, (PLACES - 1) as f32) as usize);
            for (i, v) in to.iter_mut().enumerate().take(last + 1).skip(from) {
                let c = (i as f32 * APART - REACH - mid).abs();
                *v += many * (1.0 - soft((c - d.tyre) / EDGES + 0.5));
            }
        }
    }
    let enough = swell(&WIDE, p, way, which).map(|v| of(ENOUGH) * (1.0 + UNEVENLY * v.clamp(-2.0, 2.0)));
    for (i, v) in to.iter_mut().enumerate() {
        let (went, enough) = (*v / all.max(0.1), enough[usize::from(i * 2 >= PLACES)]);
        *v = LOW * beside(i as f32 * APART - REACH).max(soft(went / DIRTIES_IT)) + (1.0 - LOW) * (went / enough).min(MORE_THAN);
    }
    to
}

/// How near where most wheels go a place so far beside the middle of its lane (m) is: 1 there, 0 where nothing is to be seen of it.
fn beside(off: f32) -> f32 {
    let far = off.abs() - WHEELS;
    let far = if far < 0.0 { (-far).min(BETWEEN) } else { far };
    1.0 - ((far - HALF_RUT) / BESIDE_IT).clamp(0.0, 1.0)
}

/// Streaks that lie along a way, for so many ways round half a turn: a pattern of the ground's points for each, that repeats as [`GRAIN`] does. What wheels
/// throw and drag along is not even across a lane, but goes on for some m along it. In parts of [`MUCH`].
const WAYS: usize = 24;
const MUCH: f32 = 42.0;
static STREAKS: [OnceLock<Vec<i8>>; WAYS] = [const { OnceLock::new() }; WAYS];

fn streaks(way: usize) -> &'static [i8] {
    STREAKS[way].get_or_init(|| {
        use std::f32::consts::{PI, TAU};
        const MADE_OF: usize = 18;
        const PARTS: f32 = 32.0;
        // A turn in as many steps as a pattern has points, which are as many as a byte has numbers: so many of them go into one that all go on over its edges.
        const _: () = assert!(GRAIN == 256);
        let much = MUCH * PARTS / (MADE_OF as f32 * 0.5).sqrt();
        let sine: [i16; GRAIN] = std::array::from_fn(|i| ((i as f32 * TAU / GRAIN as f32).sin() * much) as i16);
        let (sin, cos) = (way as f32 * PI / WAYS as f32).sin_cos();
        let mut all = vec![0i16; GRAIN * GRAIN];
        for i in 0..MADE_OF {
            let of = |seed| chance(way * MADE_OF + i, seed);
            // 0.38 to 1 m across, and 3 m and more along it.
            let (across, along) = (30.0 * (79.0f32 / 30.0).powf(of(11)), (1.5 + 8.0 * of(12)) * if of(13) < 0.5 { -1.0 } else { 1.0 });
            let [east, north] = [across * sin + along * cos, along * sin - across * cos].map(|v| v.round().rem_euclid(GRAIN as f32) as u8);
            let mut from = (of(14) * GRAIN as f32) as u8;
            for row in all.chunks_exact_mut(GRAIN) {
                let mut at = from;
                for v in row {
                    *v += sine[usize::from(at)];
                    at = at.wrapping_add(east);
                }
                from = from.wrapping_add(north);
            }
        }
        all.into_iter().map(|v| (f32::from(v) / PARTS) as i8).collect()
    })
}

/// All of these, which takes some ms: before they are needed.
pub(super) fn makes_ready() {
    (LazyLock::force(&WAYS_GO), LazyLock::force(&WIDE), LazyLock::force(&THEY_GO)).0;
    (0..WAYS).for_each(|way| _ = streaks(way));
}

/// The streaks of what goes this way.
pub(super) struct Streaks {
    of: [&'static [i8]; 2],
    by: [f32; 2],
}

impl Streaks {
    pub(super) fn along(way: [f32; 2]) -> Streaks {
        let turn = way[1].atan2(way[0]).rem_euclid(std::f32::consts::PI) / std::f32::consts::PI * WAYS as f32;
        let (first, part) = (turn as usize % WAYS, turn.fract());
        let of = |i: usize| streaks(i % WAYS);
        // Two patterns that have nothing to do with each other: their sum is to be as strong as one.
        let by = 1.0 / (MUCH * ((1.0 - part).powi(2) + part.powi(2)).sqrt());
        Streaks { of: [of(first), of(first + 1)], by: [(1.0 - part) * by, part * by] }
    }

    /// At a point of the pattern: mostly between -1 and 1.
    pub(super) fn at(&self, i: usize) -> f32 {
        f32::from(self.of[0][i]) * self.by[0] + f32::from(self.of[1][i]) * self.by[1]
    }
}
