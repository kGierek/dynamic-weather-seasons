//! The wind of a helicopter low over the ground. It is no line: what it left of the snow is
//! kept point by point, on squares of the ground, and gets less the longer it blows, but a thin
//! layer always stays. Both pictures draw those squares beside the lines.

use std::sync::{Arc, LazyLock};

use super::{GRAIN, STEP, Stay, grain_row, is_in, lumps};

/// A square's points on its side (7.5 m), and its blocks of 4 x 4 points.
pub(super) const SIDE: usize = 64;
const BLOCKS: usize = SIDE / 4;
/// All the snow, as it is kept.
const WHOLE: u16 = u16::MAX;
/// A helicopter blows with all it has up to this part of the height from which on it does
/// not at all.
const LOW: f32 = 1.0 / 3.0;
/// The wind is strongest this far from the middle (m), in the middle this part of it, and
/// gone at the last (m); beyond the ring it falls to half within FALLS m.
const RING: f32 = 3.2;
const MIDDLE: f32 = 0.68;
const ENDS: f32 = 12.0;
const FALLS: f32 = 3.5;
/// The snow gives way from a wind of HOLDS (1: the strongest), all that may go at BARES: between
/// them less of it goes. The pattern of the ground moves both by UNEVEN.
const HOLDS: f32 = 0.13;
const BARES: f32 = 0.5;
const UNEVEN: f32 = 0.09;
/// This much of the snow stays however long and strong it blows, as bare ground looks wrong there:
/// THIN on the whole, more or less by up to about twice STREAKY in streaks away from the hub, and
/// never less than LEAST, which is 14 of the pictures' 31 steps of cover. With less the pass' own
/// grain has bare spots in it on a road, and a lawn is more green than white.
const THIN: f32 = 0.46;
const STREAKY: f32 = 0.32;
const LEAST: f32 = 0.44;
/// The lowest bit of what is left, too little to be seen: the wind can still take some there. Else it
/// is down to what stays and is left alone, or a helicopter that moves about would wipe out its streaks.
const MORE: u16 = 1;
/// How much of the snow the strongest wind takes in a second.
const TAKES: f32 = 2.2;
/// The wind has streaks: some that stay where they are about the hub, some that run
/// outwards this fast (m/s), and how much they add or take.
const RUNS: f32 = 5.0;
const STILL: f32 = 0.3;
const RUNNING: f32 = 0.6;
/// The pattern of the ground turns them by up to this many steps, so they are not straight.
const BENT: f32 = 8.0;
/// The streaks' pattern: directions, and steps outwards of FINE m.
const TURNS: usize = 512;
const OUT: usize = 128;
const FINE: f32 = 0.125;
/// The air about the hub is kept for this many points each way.
const AIR: i32 = (ENDS / STEP) as i32 + 1;

/// The wind for a moment: about where, how strong (0 to 1), for how long (s), and when.
#[derive(Clone, Copy, Debug)]
pub(super) struct Gust {
    pub(super) mid: [f32; 2],
    /// The helicopter.
    pub(super) by: usize,
    /// How high the ground is there.
    pub(super) z: f32,
    pub(super) wind: f32,
    pub(super) passed: f32,
    pub(super) now: u64,
}

/// How strong the wind is on the ground, by how fast the rotor turns (0 to 1), how high it is,
/// and from how high it is not felt (m).
pub(super) fn strength(turns: f32, high: f32, reach: f32) -> f32 {
    let t = ((high / reach - LOW) / (1.0 - LOW)).clamp(0.0, 1.0);
    turns * turns * (1.0 - t * t * (3.0 - 2.0 * t))
}

impl Gust {
    /// Whether it is felt at all.
    pub(super) fn blows(&self) -> bool {
        self.wind * (1.0 + STILL + RUNNING) > HOLDS - UNEVEN
    }

    /// How much of what may go of the snow it can take at a place (0 to 1), on average.
    pub(super) fn felt(&self, at: [f32; 2]) -> f32 {
        let [x, y] = [0, 1].map(|i| ((at[i] - self.mid[i]) / STEP).round() as i32);
        if x.abs().max(y.abs()) > AIR {
            return 0.0;
        }
        let air = AIRS[((y + AIR) * (AIR * 2 + 1) + x + AIR) as usize];
        ((self.wind * air.speed - HOLDS) / (BARES - HOLDS)).clamp(0.0, 1.0)
    }

    /// The squares it reaches.
    pub(super) fn squares(&self) -> impl Iterator<Item = [i32; 2]> + use<> {
        let (mid, size) = (self.mid, SIDE as f32 * STEP);
        let [lo, hi] = [-ENDS, ENDS].map(|by| mid.map(|v| ((v + by) / size).floor() as i32));
        // From the middle to the nearest point of a square, one way.
        let off = move |i: usize, at: i32| mid[i] - mid[i].clamp(at as f32 * size, (at + 1) as f32 * size);
        let all = (lo[1]..=hi[1]).flat_map(move |y| (lo[0]..=hi[0]).map(move |x| [x, y]));
        all.filter(move |s| off(0, s[0]).hypot(off(1, s[1])) < ENDS)
    }
}

/// The air at a point about the hub: its speed, and where that is in the streaks' pattern.
#[derive(Clone, Copy)]
struct Air {
    speed: f32,
    /// How much of the streaks there is: near the hub less.
    streaks: f32,
    turn: u16,
    out: u16,
}

static AIRS: LazyLock<Vec<Air>> = LazyLock::new(|| {
    let at = |x: i32, y: i32| {
        let r = (x as f32).hypot(y as f32) * STEP;
        let near = (r / RING).min(1.0);
        let far = ((r - RING).max(0.0) / FALLS).powi(2);
        let end = ((ENDS - r) / 3.0).clamp(0.0, 1.0);
        let turn = (y as f32).atan2(x as f32) / std::f32::consts::TAU * TURNS as f32;
        Air {
            speed: (MIDDLE + (1.0 - MIDDLE) * near * near * (3.0 - 2.0 * near)) / (1.0 + far) * end,
            streaks: (r / RING / 1.2).min(1.0),
            turn: turn.rem_euclid(TURNS as f32) as u16 % TURNS as u16,
            out: (r / FINE) as u16,
        }
    };
    (-AIR..=AIR).flat_map(|y| (-AIR..=AIR).map(move |x| at(x, y))).collect()
});

/// The streaks, by direction and way out: long outwards, narrow across. First those that
/// stay (the same all the way out), then those that run.
static STREAKS: LazyLock<[Vec<f32>; 2]> = LazyLock::new(|| {
    let at = |i: usize| (i / OUT, i % OUT);
    let still = |i: usize| {
        let turn = at(i).0;
        (lumps([0, turn], [OUT, TURNS], [OUT, 8], 3) * 0.7 + lumps([0, turn], [OUT, TURNS], [OUT, 4], 4) * 0.6).clamp(-1.0, 1.0)
    };
    let runs = |i: usize| {
        let (turn, out) = at(i);
        (lumps([out, turn], [OUT, TURNS], [16, 8], 5) * 0.8 + lumps([out, turn], [OUT, TURNS], [8, 4], 6) * 0.7).clamp(-1.0, 1.0)
    };
    [(0..TURNS * OUT).map(still).collect(), (0..TURNS * OUT).map(runs).collect()]
});

/// The cover to draw for what is left (by its upper 8 bits). A lawn's rough ground shows
/// through where there still is much, a road only under little: so how deep it lies goes
/// down fast at first, then slowly. The last line turns the pass' rule (LEVEL there) round.
static COVER: LazyLock<[u8; 256]> = LazyLock::new(|| {
    std::array::from_fn(|i| {
        let left = i as f32 / 255.0;
        let deep = 0.07 + 0.28 * left + 0.65 * left.powi(4);
        let v = 0.25 + deep * (0.95 - 0.2 * deep);
        (v * 255.0).round() as u8
    })
});

/// What the wind left of the snow on a square of the ground.
#[derive(Clone)]
pub(super) struct Swept {
    /// Its south-west corner, in points of the ground.
    pub(super) at: [i32; 2],
    /// Row by row from the south.
    left: Vec<u16>,
    /// When the wind last blew on each block; 0: never (see [`super::IN`]). And how high the ground was.
    when: Vec<u64>,
    z: Vec<f32>,
}

/// How old what the wind bared at `at` is, and how long it stays; none if nothing of it is left, or it never did.
fn aged(at: u64, now: u64, stay: Stay) -> Option<(u64, u64)> {
    let (from, stay) = stay.of(at);
    let age = (now as i64 - from).max(0) as u64;
    (at != 0 && age < stay).then_some((age, stay))
}

/// How far new snow has closed in after this time (0: not yet, 1: all).
fn back(age: u64, stay: u64) -> f32 {
    (age as f32 / stay.max(1) as f32 * 2.0 - 1.0).clamp(0.0, 1.0)
}

/// What is left with new snow on it, first where the pattern of the ground is low.
fn snowed(left: u16, back: f32, grain: f32) -> u16 {
    if back >= 1.0 {
        return WHOLE;
    }
    let more = (back * 1.3 - 0.2 - 0.2 * grain).max(0.0);
    (f32::from(left) + more * f32::from(WHOLE)) as u16 | MORE
}

impl Swept {
    pub(super) fn new(square: [i32; 2]) -> Swept {
        Swept { at: square.map(|v| v * SIDE as i32), left: vec![WHOLE; SIDE * SIDE], when: vec![0; BLOCKS * BLOCKS], z: vec![0.0; BLOCKS * BLOCKS] }
    }

    /// When the wind last blew on it, or would have, were it as far gone out of the bubble.
    pub(super) fn last(&self, now: u64, stay: Stay) -> u64 {
        self.when.iter().map(|&w| if is_in(w) { stay.turn(w, false, stay, now) } else { w }).max().unwrap_or(0)
    }

    /// Has `to` say anew when the wind blew on each block.
    pub(super) fn set_times(s: &mut Arc<Swept>, to: impl Fn(u64) -> u64) {
        if s.when.iter().any(|&w| w != 0 && to(w) != w) {
            Arc::make_mut(s).when.iter_mut().filter(|w| **w != 0).for_each(|w| *w = to(*w));
        }
    }

    /// Its south-west and its north-east corner (m).
    pub(super) fn corners(&self) -> [[f32; 2]; 2] {
        [0, SIDE as i32].map(|by| self.at.map(|v| (v + by) as f32 * STEP))
    }

    /// Whether it lies in or at a square of the ground from its south-west corner (m).
    pub(super) fn near(&self, from: [f32; 2], span: f32) -> bool {
        (0..2).all(|i| {
            let at = self.at[i] as f32 * STEP;
            at < from[i] + span && at + SIDE as f32 * STEP > from[i]
        })
    }

    /// The wind blows on it; whether it took any snow. `stay`: how long bare ground stays (ms).
    pub(super) fn blow(&mut self, g: &Gust, stay: Stay) -> bool {
        let (airs, [still, runs]) = (&*AIRS, &*STREAKS);
        let mid = [0, 1].map(|i| (g.mid[i] / STEP).round() as i32 - self.at[i]);
        // How far out the running streaks are, in steps of their pattern.
        let run = ((g.now % 1_000_000) as f32 / 1000.0 * RUNS / FINE) as usize % OUT;
        let mut took = false;
        let row = (AIR * 2 + 1) as usize;
        for b in 0..BLOCKS * BLOCKS {
            let from = [b % BLOCKS * 4, b / BLOCKS * 4];
            let off = [0, 1].map(|i| from[i] as i32 - mid[i]);
            if off.iter().any(|v| *v < -AIR || v + 3 > AIR) {
                continue;
            }
            let first = (off[1] + AIR) as usize * row + (off[0] + AIR) as usize;
            let felt = g.wind * airs[first + row + 1].speed;
            let closed = if self.when[b] == 0 { 0.0 } else { aged(self.when[b], g.now, stay).map_or(1.0, |(age, stay)| back(age, stay)) };
            // Too weak a wind takes nothing, and does not hold new snow back.
            if felt * (1.0 + STILL + RUNNING) < HOLDS - UNEVEN || closed > 0.0 && felt < HOLDS {
                continue;
            }
            let grains: [&[f32]; 4] = std::array::from_fn(|y| grain_row(i64::from(self.at[1]) + (from[1] + y) as i64));
            let grain = |x: usize, y: usize| grains[y][(i64::from(self.at[0]) + (from[0] + x) as i64).rem_euclid(GRAIN as i64) as usize];
            let mut here = false;
            for y in 0..4 {
                for x in 0..4 {
                    let left = &mut self.left[(from[1] + y) * SIDE + from[0] + x];
                    let grain = grain(x, y);
                    if closed > 0.0 {
                        *left = snowed(*left, closed, grain);
                    }
                    if *left & MORE == 0 {
                        continue;
                    }
                    let a = airs[first + y * row + x];
                    let i = (i32::from(a.turn) + (grain * BENT) as i32).rem_euclid(TURNS as i32) as usize * OUT;
                    let streak = a.streaks * (STILL * still[i] + RUNNING * runs[i + (usize::from(a.out) + OUT - run) % OUT]);
                    let wind = g.wind * a.speed * (1.0 + streak);
                    let lies = a.streaks * (still[i] + runs[i + usize::from(a.out) % OUT]) + 0.3 * grain;
                    let least = (THIN + STREAKY * lies).clamp(LEAST, 1.0);
                    let stays = ((BARES + UNEVEN * grain - wind) / (BARES - HOLDS)).clamp(least, 1.0);
                    let had = f32::from(*left) / f32::from(WHOLE);
                    if had > stays {
                        let takes = TAKES * wind * (wind + 0.3) / 1.3 * (1.0 - 0.35 * grain) * g.passed;
                        let to = (had - takes).max(stays);
                        let to = (to * f32::from(WHOLE)) as u16 & !MORE | if to > least { MORE } else { 0 };
                        here |= to != *left;
                        *left = to;
                    }
                }
            }
            // While it blows, no new snow stays.
            if here || felt >= HOLDS {
                (self.when[b], self.z[b]) = (g.now, g.z);
            }
            took |= here;
        }
        took
    }

    /// Gives the covers of a part of a row (points from its south-west corner), each with
    /// its place, when the wind blew there and how high it is; none where the snow is as it was.
    pub(super) fn row(&self, y: usize, x: std::ops::Range<usize>, now: u64, stay: Stay, mut to: impl FnMut(usize, u8, u64, f32)) {
        let (covers, grains) = (&*COVER, grain_row(i64::from(self.at[1]) + y as i64));
        let when = &self.when[y / 4 * BLOCKS..];
        let mut x = x;
        while x.start < x.end {
            let end = (x.start / 4 * 4 + 4).min(x.end);
            let part = x.start..end;
            let (at, z) = (when[x.start / 4], self.z[y / 4 * BLOCKS + x.start / 4]);
            x.start = end;
            let Some((age, stay)) = aged(at, now, stay) else { continue };
            let at = if is_in(at) { now.saturating_sub(age) } else { at };
            let closed = back(age, stay);
            for x in part {
                let mut left = self.left[y * SIDE + x];
                if closed > 0.0 {
                    left = snowed(left, closed, grains[(i64::from(self.at[0]) + x as i64).rem_euclid(GRAIN as i64) as usize]);
                }
                to(x, covers[usize::from(left >> 8)], at, z);
            }
        }
    }

    /// When the wind last blew on what of it is bare for longest, out of the bubble and in it: from then on
    /// goes the time till new snow closes in. None: nothing is.
    pub(super) fn first(&self, now: u64, stay: Stay) -> [Option<u64>; 2] {
        [false, true].map(|is| self.when.iter().copied().filter(|&w| is_in(w) == is && aged(w, now, stay).is_some()).min())
    }

    /// Whether new snow closes in on it as fast as it does out of the bubble.
    pub(super) fn closing(&self, now: u64, stay: Stay) -> bool {
        self.when.iter().any(|&w| !is_in(w) && aged(w, now, stay).is_some_and(|(age, stay)| age >= stay / 2))
    }
}
