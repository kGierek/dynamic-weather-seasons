//! What one who falls or is dead leaves in the snow: each part of him by itself, once it touches the ground.
//!
//! The game says that he falls and where his bones are, but not what he touches. Whom nothing carries falls as a
//! stone does, however he turns about his middle. So that is looked at ([`flies`]), by the game's own time: as the
//! player dies all goes several times as slowly. Whom something carries lies on it with the lowest of him, and with
//! what is hardly higher ([`touching`]). What touches while he moves leaves a trail as wide as it is, not as deep. And
//! where he comes to lie all of him that touches is pressed in, the deeper the heavier it is ([`shape`]).

use std::collections::VecDeque;

use super::{Line, Whose, high, stay};

pub(super) type Place = [f32; 3];

/// His joints, the left one of two first: where a foot, a hand, his pelvis, his neck, his head, a shoulder, an elbow,
/// a hip and a knee begin, and his toes.
pub(super) const JOINTS: usize = 17;
pub(super) type Joints = [Place; JOINTS];
const FOOT: usize = 0;
const HAND: usize = 2;
pub(super) const PELVIS: usize = 4;
pub(super) const NECK: usize = 5;
const HEAD: usize = 6;
const SHOULDER: usize = 7;
const ELBOW: usize = 9;
const HIP: usize = 11;
const KNEE: usize = 13;
const TOES: usize = 15;
/// What lies on the ground lies so far under its joint (m).
const UNDER: [f32; JOINTS] = [0.05, 0.05, 0.03, 0.03, 0.1, 0.1, 0.1, 0.075, 0.075, 0.045, 0.045, 0.09, 0.09, 0.055, 0.055, 0.03, 0.03];
/// Of all his weight what is about each of them. (The pelvis has the belly's, the neck the chest's.)
const WEIGHS: [f32; JOINTS] = [0.03, 0.03, 0.014, 0.014, 0.21, 0.21, 0.08, 0.035, 0.035, 0.02, 0.02, 0.075, 0.075, 0.07, 0.07, 0.006, 0.006];
/// The middle of his head is so far on from where it begins (m).
const FACE: f32 = 0.105;
/// Fingers are so long, with the palm (m).
const FINGERS: f32 = 0.13;

/// The first number of `tread` in a line of his. The second says how deep it is, as the pass sees it (of 255, the
/// high bits), and how wide it is at its end (of its width where it begins, of 255).
pub(super) const BODY: u16 = 2;
/// Its edge is as uneven as the first of these (m), by a pattern of the ground. A trail's is as the second, and it is
/// so much deeper here and shallower there (a part of its depth), as he only brushes over the snow.
const UNEVEN: [f32; 2] = [0.014, 0.035];
const BRUSHES: f32 = 0.13;

/// What a line of his says besides where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Part {
    /// How deep it is, as the pass sees it (0 to 1), and how wide at its end (of its width where it begins).
    pub(super) deep: f32,
    narrows: f32,
}

impl Part {
    pub(super) fn of(l: &Line) -> Option<Part> {
        let of = |v: u16| f32::from(v) / 255.0;
        (l.pressed && l.tread[0] == BODY).then(|| Part { deep: of(l.tread[1] >> 8), narrows: of(l.tread[1] & 255) })
    }

    /// Half how wide it is so far along it (0 to 1), and how much of its depth it has there, with this `grain` (-1 to
    /// 1). `half`: as the line has it (m).
    pub(super) fn at(self, half: f32, along: f32, grain: f32) -> (f32, f32) {
        let trail = self.deep <= TRAIL + 0.01;
        (half * (1.0 + (self.narrows - 1.0) * along) + UNEVEN[usize::from(trail)] * grain, if trail { 1.0 + BRUSHES * grain } else { 1.0 })
    }

    /// No farther out than this is anything of it uneven (m).
    pub(super) const MOST: f32 = UNEVEN[1];
}

/// So many looks at him are kept: enough where all goes twenty times as slowly.
const MOST_LOOKS: usize = 150;
/// So long (s, the game's) he is looked at to tell whether he falls freely, and if his middle gets faster downwards
/// by more than this (m/s each second) he does. (9.8 is all of it. The rest is for looks that come a frame late.)
const WATCHED: f64 = 0.17;
const LEAST: (usize, f64) = (4, 0.1);
const FREE: f64 = -5.5;
/// Going slower than the first of these to the side (m/s) he is watched by the time, faster than the second by the way
/// he goes, and between them by both. Slower than the first, he falls or rises if that is faster than this (m/s).
const ASIDE: [f32; 2] = [1.0, 3.0];
const FALLS: f32 = 1.0;
/// He is taken for lying on something once that is so for so long (s), at each look, and the lowest of him was as low at
/// the last two of them.
const CARRIED: f64 = 0.03;
/// Nor does he where the ground about him is known, and the highest of it is farther below him than this (m); up to
/// the second, as farther down it may be another road's.
const OVER: [f32; 2] = [0.3, 2.5];
const SQUARE: f32 = 4.0;
/// He lies still if none of him moved farther than this (m) for so long (s, the game's), and elsewhere if some of
/// him is so far (m) from where it lay.
const STILL: f32 = 0.03;
const SETTLES: f64 = 0.25;
const MOVED: f32 = 0.07;
/// Something carries him, too, if the lowest of him kept within so many m for the first of these (ms) while the
/// game's time went on for so long (s), or for the second, however little that says of the time: whom nothing carries
/// is as high for no longer than that, even where he turns from rising to falling.
const AS_HIGH: f32 = 0.035;
const STAYS: [u64; 2] = [250, 1500];
const GOES: f64 = 0.24;
/// What touches and goes no faster than this (m/s) is pressed in once he takes it away, by more than the second of these
/// (m), if it was there for so long (ms): who gets up at once never lies still. It is not pressed in again so near (m)
/// to where it was.
const SLOW: f32 = 0.35;
const LEAVES: f32 = 0.1;
const PRESSED: u64 = 80;
const AGAIN: f32 = 0.15;
/// Then he is looked at only this often (ms).
const LOOK_LYING: u64 = 120;
/// What touches is no more than this over the lowest of him (m), and for each m beside it so much more.
const LEVEL: f32 = 0.09;
const SLOPE: f32 = 0.08;
/// Where he lies still his upper and his lower half each lie on something, as on a kerb: up to so much higher (m).
const HALVES: [&[usize]; 2] = [&[HAND, HAND + 1, HEAD, SHOULDER, SHOULDER + 1, ELBOW, ELBOW + 1], &[FOOT, FOOT + 1, HIP, HIP + 1, KNEE, KNEE + 1, TOES, TOES + 1]];
const KERB: f32 = 0.35;
/// An animal's trunk is no farther over the lowest of it than this if it touches (m).
const THICK: f32 = 0.35;
/// A trail is drawn on after so many m, and as deep as this.
const GOES_ON: f32 = 0.2;
const TRAIL: f32 = 0.385;

/// Half as wide (m) are his chest, his waist and his hips as he lies on his back, and on his side.
const TRUNK: [[f32; 2]; 3] = [[0.15, 0.115], [0.125, 0.1], [0.145, 0.12]];
/// His limbs: from which joint to which, half as wide there and there (m), and how deep.
const LIMBS: [(usize, usize, [f32; 2], f32); 5] = [
    (HIP, KNEE, [0.085, 0.065], 0.8),
    (KNEE, FOOT, [0.062, 0.055], 0.65),
    (FOOT, TOES, [0.055, 0.055], 0.6),
    (SHOULDER, ELBOW, [0.06, 0.055], 0.62),
    (ELBOW, HAND, [0.055, 0.055], 0.58),
];

/// What leaves a trail: chest, waist, hips, head, elbows, hands, knees and feet.
const POINTS: usize = 12;

struct Look {
    /// By the game's own time (s).
    when: f64,
    /// By the clock (ms).
    now: u64,
    joints: Joints,
    /// Whether its trail is drawn.
    done: bool,
}

/// What of him touches where he hardly moves, and since when (ms).
struct Pose {
    joints: Joints,
    touch: [bool; JOINTS],
    since: u64,
}

/// What was seen of him, for the log.
#[derive(Default)]
pub(super) struct Seen {
    looks: u32,
    /// How many of them said that something carries him: by the way he goes, and as he was as high for long.
    carried: [u32; 2],
    /// How many said that he is well above the ground that is known there, and the least that the lowest of him was over
    /// that (m).
    high: u32,
    over: Option<f32>,
    /// How many of his joints touched at the most, and how many lines were left of him: trails and marks.
    touch: usize,
    left: [usize; 2],
    /// When it is logged while he is down (ms).
    next: u64,
}

impl std::fmt::Display for Seen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let over = self.over.map_or("over no known ground".into(), |o| format!("{o:.2} m over the known ground at the least"));
        write!(f, "{} looks, {} carried by his way and {} by his height, {} too high; the lowest limb {over}; {} of {JOINTS} joints touch at the most; ", self.looks, self.carried[0], self.carried[1], self.high, self.touch)?;
        write!(f, "{} lines of a trail and {} of a mark left", self.left[0], self.left[1])
    }
}

/// One who falls, or lies as he fell.
#[derive(Default)]
pub(super) struct Body {
    looks: VecDeque<Look>,
    /// Since when something carries him (s).
    carried: Option<f64>,
    /// Where the trail of each of his [`POINTS`] is drawn to, and where that is now, on the ground.
    trail: [Option<[Place; 2]>; POINTS],
    /// Where he lies, his mark there, and when it was left last; and when he is looked at next.
    lies: Option<(Joints, Vec<Line>, u64)>,
    next: u64,
    /// What is to be pressed in once he moves on, and where each of his joints was last.
    pose: Option<Pose>,
    pressed: [Option<Place>; JOINTS],
    pub(super) seen: Seen,
}

fn off(a: Place, b: Place) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn beside(a: Place, b: Place) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// So far on the way from the one to the other.
fn between(a: Place, b: Place, by: f32) -> Place {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * by)
}

fn lower(p: Place, by: f32) -> Place {
    [p[0], p[1], p[2] - by]
}

/// All his joints, with those that are not known where they can be thought to be. None without his trunk.
pub(super) fn whole(known: &[Option<Place>; JOINTS]) -> Option<Joints> {
    let (pelvis, neck) = (known[PELVIS]?, known[NECK]?);
    let mut out = [pelvis; JOINTS];
    out[NECK] = neck;
    let long = off(pelvis, neck).max(0.1);
    out[HEAD] = known[HEAD].unwrap_or(between(pelvis, neck, 1.0 + 0.11 / long));
    for side in 0..2 {
        let is = |joint: usize| known[joint + side];
        let (shoulder, hip) = (is(SHOULDER).unwrap_or(neck), is(HIP).unwrap_or(pelvis));
        let (hand, foot) = (is(HAND).or(is(ELBOW)).unwrap_or(shoulder), is(FOOT).or(is(KNEE)).unwrap_or(hip));
        let elbow = is(ELBOW).unwrap_or(between(shoulder, hand, 0.5));
        let knee = is(KNEE).unwrap_or(between(hip, foot, 0.5));
        for (joint, p) in [(SHOULDER, shoulder), (ELBOW, elbow), (HAND, hand), (HIP, hip), (KNEE, knee), (FOOT, foot), (TOES, is(TOES).unwrap_or(foot))] {
            out[joint + side] = p;
        }
    }
    Some(out)
}

/// How high the lowest of him is.
fn lowest(j: &Joints, of: &[usize]) -> Option<(f32, Place)> {
    let all = of.iter().map(|&i| (j[i][2] - UNDER[i], j[i]));
    all.min_by(|a, b| a.0.total_cmp(&b.0))
}

/// Whether nothing carries him, by how his middle moved at these looks; none if there are too few.
fn flies(looks: &VecDeque<Look>) -> Option<bool> {
    let last = looks.back()?.when;
    let mid = |l: &Look| [0, 1, 2].map(|i| l.joints.iter().zip(WEIGHS).map(|(p, w)| p[i] * w).sum::<f32>());
    let all: Vec<(f64, Place)> = looks.iter().filter(|l| last - l.when <= WATCHED).map(|l| (l.when - last, mid(l))).collect();
    let long = -all[0].0;
    if all.len() < LEAST.0 || long < LEAST.1 {
        return None;
    }
    // A look sees the last frame there was, so its time is not that of what it sees. But whom nothing carries goes on as
    // fast to the side as ever: the way he went tells the time, too, the better the faster he goes.
    let (from, to) = (all[0].1, all[all.len() - 1].1);
    let way = [to[0] - from[0], to[1] - from[1]];
    let far = way[0].hypot(way[1]);
    let aside = far / long as f32;
    let gone = |a: &(f64, Place)| long * f64::from(((a.1[0] - from[0]) * way[0] + (a.1[1] - from[1]) * way[1]) / (far * far));
    let [before, .., now] = all[all.len() - 3..] else { return None };
    // Up or down there is no telling by the time alone how fast that changes.
    let up_or_down = ((now.1[2] - before.1[2]) / (now.0 - before.0).max(0.02) as f32).abs() > FALLS;
    let by_time = || falls_faster(all.iter().map(|a| (a.0, f64::from(a.1[2]))).collect());
    let by_way = || falls_faster(all.iter().map(|a| (gone(a), f64::from(a.1[2]))).collect());
    Some(if aside < ASIDE[0] { up_or_down || by_time() < FREE } else { by_way() < FREE || aside < ASIDE[1] && by_time() < FREE })
}

/// How much faster these get in a second (m/s): the curve of the second degree through them, (s, m) each, as near to
/// all as can be.
fn falls_faster(all: Vec<(f64, f64)>) -> f64 {
    let n = all.len() as f64;
    let mid = all.iter().map(|a| a.0).sum::<f64>() / n;
    let sum = |of: &dyn Fn(f64, f64) -> f64| all.iter().map(|(t, z)| of(t - mid, *z)).sum::<f64>();
    let [s2, s3, s4] = [2, 3, 4].map(|k| sum(&|t, _| t.powi(k)));
    let [z0, z1, z2] = [0, 1, 2].map(|k| sum(&|t, z| t.powi(k) * z));
    let faster = 2.0 * (s2 * (n * z2 - s2 * z0) - n * s3 * z1) / (s2 * (n * s4 - s2 * s2) - n * s3 * s3);
    if faster.is_finite() { faster } else { 0.0 }
}

/// Which of him touch what he lies on. `on`: whether a place is on a vehicle: that is not for here, nor is what hangs
/// down from one. `still`: he lies there, with both his halves.
fn touching(j: &Joints, on: impl Fn(Place) -> bool, still: bool) -> [bool; JOINTS] {
    let mut out = [false; JOINTS];
    if [PELVIS, NECK].iter().any(|&i| on(j[i])) {
        return out;
    }
    let all = [&HALVES[0][..], HALVES[1]].concat();
    let Some((ground, at)) = lowest(j, &all) else { return out };
    for half in HALVES {
        let own = lowest(j, half).filter(|own| still && own.0 - ground < KERB + SLOPE * beside(own.1, at));
        let (low, there) = own.unwrap_or((ground, at));
        for &i in half {
            out[i] = j[i][2] - UNDER[i] - low < LEVEL + SLOPE * beside(j[i], there) && !on(j[i]);
        }
    }
    out
}

/// How much he lies on his side: 0 on his back or his belly, to 1.
fn aside(j: &Joints, of: usize) -> f32 {
    let wide = off(j[of], j[of + 1]);
    if wide < 0.05 { 0.0 } else { ((j[of][2] - j[of + 1][2]).abs() / wide).min(1.0) }
}

fn half_of(j: &Joints, part: usize) -> f32 {
    let by = [aside(j, SHOULDER), (aside(j, SHOULDER) + aside(j, HIP)) * 0.5, aside(j, HIP)][part];
    TRUNK[part][0] + (TRUNK[part][1] - TRUNK[part][0]) * by
}

/// The middle of his chest, of his waist and of his hips, on the ground `low` (m) under him.
fn trunk(j: &Joints) -> [Place; 3] {
    let [chest, hips] = [SHOULDER, HIP].map(|i| {
        let under = (j[i][2] - UNDER[i]).min(j[i + 1][2] - UNDER[i + 1]);
        let mid = between(j[i], j[i + 1], 0.5);
        [mid[0], mid[1], under]
    });
    [between(chest, hips, 0.2), between(chest, hips, 0.58), hips]
}

/// The middle of his head, from above.
fn face(j: &Joints) -> Place {
    let long = off(j[NECK], j[HEAD]).max(0.05);
    lower(between(j[NECK], j[HEAD], 1.0 + FACE / long), UNDER[HEAD])
}

/// A line of his, on the ground.
fn press(a: Place, b: Place, half: [f32; 2], deep: f32, now: u64, whose: Whose) -> Line {
    let (a, b, half) = if half[1] > half[0] { (b, a, [half[1], half[0]]) } else { (a, b, half) };
    let part = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u16;
    Line { a: [a[0], a[1]], b: [b[0], b[1]], at: now, half: half[0], z: [high(a[2]), high(b[2])], whose, pressed: true, pass: 0, tread: [BODY, part(deep) << 8 | part(half[1] / half[0])] }
}

/// The mark of one who lies there: all of him that touches.
fn shape(j: &Joints, touch: &[bool; JOINTS], now: u64, whose: Whose) -> Vec<Line> {
    let mut out = Vec::new();
    let mut to = |a: Place, b: Place, half: [f32; 2], deep: f32| out.push(press(a, b, half, deep, now, whose));
    let ([chest, waist, hips], wide) = (trunk(j), [0, 1, 2].map(|i| half_of(j, i)));
    let [up, down] = [SHOULDER, HIP].map(|i| touch[i] || touch[i + 1]);
    match (up, down) {
        (true, true) => {
            to(chest, waist, [wide[0], wide[1]], 1.0);
            to(waist, hips, [wide[1], wide[2]], 1.0);
        }
        (true, false) => to(chest, between(chest, waist, 0.4), [wide[0], wide[1]], 1.0),
        (false, true) => to(between(hips, waist, 0.4), hips, [wide[1], wide[2]], 1.0),
        _ => {}
    }
    let under = |i: usize| lower(j[i], UNDER[i]);
    // His shoulders are broader than his chest, and his hips than his waist.
    for (joint, half) in [(SHOULDER, 0.062), (HIP, 0.088)] {
        match (touch[joint], touch[joint + 1]) {
            (true, true) => to(under(joint), under(joint + 1), [half; 2], 0.95),
            (true, _) => to(under(joint), under(joint), [half; 2], 0.95),
            (_, true) => to(under(joint + 1), under(joint + 1), [half; 2], 0.95),
            _ => {}
        }
    }
    if touch[HEAD] {
        let head = face(j);
        to(head, between(head, under(HEAD), 0.2), [0.088; 2], 0.85);
    }
    for side in 0..2 {
        for (from, till, half, deep) in LIMBS {
            let (from, till) = (from + side, till + side);
            let (a, b) = (under(from), under(till));
            // Of one that only begins or ends there the part that is as low, up to its round end.
            let rises = (LEVEL / (a[2] - b[2]).abs().max(LEVEL) - half[1] / beside(a, b).max(half[1])).max(0.0);
            match (touch[from], touch[till]) {
                (true, true) => to(a, b, half, deep),
                (true, _) => to(a, between(a, b, rises), [half[0], half[0] + (half[1] - half[0]) * rises], deep),
                (_, true) => to(between(b, a, rises), b, [half[1] + (half[0] - half[1]) * rises, half[1]], deep),
                _ => {}
            }
        }
        if touch[HAND + side] {
            let (wrist, elbow) = (under(HAND + side), under(ELBOW + side));
            let long = beside(elbow, wrist);
            let on = |by: f32| if long < 0.05 { wrist } else { [wrist[0] + (wrist[0] - elbow[0]) / long * by, wrist[1] + (wrist[1] - elbow[1]) / long * by, wrist[2]] };
            to(on(0.05), on(FINGERS), [0.06, 0.055], 0.58);
        }
    }
    out
}

/// Where his [`POINTS`] are, on the ground, half how wide they are (m), and whether they touch. `wide`: so much is an
/// animal's trunk, all of it.
fn points(j: &Joints, touch: &[bool; JOINTS], wide: Option<f32>) -> [(Place, f32, bool); POINTS] {
    let under = |i: usize| lower(j[i], UNDER[i]);
    let (mid, [up, down]) = (trunk(j), [SHOULDER, HIP].map(|i| touch[i] || touch[i + 1]));
    let limb = |i: usize, half: f32| (under(i), half, touch[i] && wide.is_none_or(|w| w > half * 2.0));
    let half = |part: usize| wide.unwrap_or_else(|| half_of(j, part));
    [
        (mid[0], half(0), up),
        (mid[1], half(1), up && down),
        (mid[2], half(2), down),
        (face(j), 0.085, touch[HEAD] && wide.is_none()),
        limb(ELBOW, 0.055),
        limb(ELBOW + 1, 0.055),
        limb(HAND, 0.06),
        limb(HAND + 1, 0.06),
        limb(KNEE, 0.062),
        limb(KNEE + 1, 0.062),
        limb(FOOT, 0.058),
        limb(FOOT + 1, 0.058),
    ]
}

impl Body {
    /// Whether he lies where his mark is and was just looked at: that is enough then.
    pub(super) fn sleeps(&self, now: u64) -> bool {
        self.lies.is_some() && now < self.next
    }

    /// Whether something carries him, as far as that is known.
    pub(super) fn is_carried(&self) -> bool {
        self.lies.is_some() || self.carried.is_some()
    }

    /// He lies still there by the looks at him so far.
    fn rests(&self) -> bool {
        let Some(last) = self.looks.back() else { return false };
        let long = self.looks.front().is_some_and(|l| last.when - l.when >= SETTLES);
        long && self.looks.iter().filter(|l| last.when - l.when <= SETTLES * 1.4).all(|l| l.joints.iter().zip(&last.joints).all(|(a, b)| off(*a, *b) < STILL))
    }

    /// What he leaves now. `when`: by the game's own time (s); `ground`: how high the ground is about a place, if that
    /// is known; `on`: whether a place is on a vehicle; `own`: of an animal, half how wide its trunk is (m), and its
    /// mark if it lies there.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn look(&mut self, joints: Joints, when: f64, now: u64, whose: Whose, ground: impl Fn([f32; 2], f32) -> Option<f32>, on: impl Fn(Place) -> bool, own: Option<(f32, Vec<Line>)>) -> Vec<Line> {
        let out = self.looks_at(joints, when, now, whose, ground, on, own);
        let trails = out.iter().filter(|l| Part::of(l).is_some_and(|p| p.deep <= TRAIL + 0.01)).count();
        self.seen.left = [self.seen.left[0] + trails, self.seen.left[1] + out.len() - trails];
        out
    }

    /// Whether it is time to log what was seen, as he is down for long.
    pub(super) fn says(&mut self, now: u64) -> bool {
        if self.seen.next == 0 {
            self.seen.next = now + 3000;
        }
        let says = now >= self.seen.next;
        if says {
            self.seen.next = u64::MAX;
        }
        says
    }

    /// Nothing of him, but what is known of where he was pressed in.
    fn anew(&mut self) {
        *self = Body { pressed: self.pressed, seen: std::mem::take(&mut self.seen), ..Body::default() };
    }

    /// Whether the lowest of him was as high for long, which nobody is whom nothing carries.
    fn stays(&self, all: &[usize]) -> bool {
        let Some(last) = self.looks.back() else { return false };
        let (mut least, mut most) = (f32::MAX, f32::MIN);
        for l in self.looks.iter().rev() {
            let Some((low, _)) = lowest(&l.joints, all) else { return false };
            (least, most) = (least.min(low), most.max(low));
            if most - least > AS_HIGH {
                return false;
            }
            let long = last.now - l.now;
            if long >= STAYS[0] && last.when - l.when >= GOES || long >= STAYS[1] {
                return true;
            }
        }
        false
    }

    /// Presses in what touched where he hardly moved, now that he takes it away. Of one who is only on his feet
    /// nothing: these leave their own prints.
    fn lifts(&mut self, now: u64, whose: Whose) -> Vec<Line> {
        let Some(p) = self.pose.take() else { return Vec::new() };
        let more = (0..JOINTS).any(|i| p.touch[i] && !(FOOT..HAND).contains(&i) && i < TOES);
        if !more || now.saturating_sub(p.since) < PRESSED {
            return Vec::new();
        }
        (0..JOINTS).filter(|&i| p.touch[i]).for_each(|i| self.pressed[i] = Some(p.joints[i]));
        shape(&p.joints, &p.touch, now, whose)
    }

    /// Notes what `touch`es now and hardly moves, and gives what he took away.
    fn presses(&mut self, touch: &[bool; JOINTS], now: u64, whose: Whose) -> Vec<Line> {
        let [.., was, is] = self.looks.make_contiguous() else { return Vec::new() };
        // The game's time, if it goes on at all.
        let real = is.now.saturating_sub(was.now) as f64 / 1000.0;
        let took = if is.when - was.when > real * 0.05 { is.when - was.when } else { real }.max(0.001) as f32;
        let (joints, slow) = (is.joints, |i: usize| off(is.joints[i], was.joints[i]) < SLOW * took);
        let rests: [bool; JOINTS] = std::array::from_fn(|i| touch[i] && slow(i));
        let left = self.pose.as_ref().is_some_and(|p| (0..JOINTS).any(|i| p.touch[i] && off(p.joints[i], joints[i]) > LEAVES));
        let out = if left { self.lifts(now, whose) } else { Vec::new() };
        match &mut self.pose {
            Some(p) => {
                for i in 0..JOINTS {
                    if !p.touch[i] {
                        (p.touch[i], p.joints[i]) = (rests[i], joints[i]);
                    }
                }
            }
            None => {
                let new = |i: usize| rests[i] && self.pressed[i].is_none_or(|p| off(p, joints[i]) > AGAIN);
                let touch = std::array::from_fn(new);
                if touch.contains(&true) {
                    self.pose = Some(Pose { joints, touch, since: now });
                }
            }
        }
        out
    }

    /// What he leaves as he stands again.
    pub(super) fn leaves(&mut self, now: u64, whose: Whose) -> Vec<Line> {
        let out = self.lifts(now, whose);
        self.seen.left[1] += out.len();
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn looks_at(&mut self, joints: Joints, when: f64, now: u64, whose: Whose, ground: impl Fn([f32; 2], f32) -> Option<f32>, on: impl Fn(Place) -> bool, own: Option<(f32, Vec<Line>)>) -> Vec<Line> {
        self.next = now + LOOK_LYING;
        self.seen.looks += 1;
        if let Some((there, left, last)) = &mut self.lies {
            if there.iter().zip(&joints).all(|(a, b)| off(*a, *b) < MOVED) {
                // New snow begins to fill it once half of its time is over.
                if now.saturating_sub(*last) <= stay(whose) / 5 * 2 {
                    return Vec::new();
                }
                // It is as new as long as he lies there.
                *last = now;
                left.iter_mut().for_each(|l| (l.at, l.whose) = (now, whose));
                return left.clone();
            }
            let (there, touch) = (*there, touching(there, &on, true));
            (0..JOINTS).filter(|&i| touch[i]).for_each(|i| self.pressed[i] = Some(there[i]));
            self.anew();
        }
        // Long out of sight, or put elsewhere: nobody knows how he got there.
        if self.looks.back().is_some_and(|l| !(0.0..0.5).contains(&(when - l.when)) || off(l.joints[PELVIS], joints[PELVIS]) > 3.0) {
            self.anew();
        }
        self.looks.push_back(Look { when, now, joints, done: false });
        while self.looks.len() > LEAST.0 && self.looks.get(1).is_some_and(|l| when - l.when >= SETTLES) || self.looks.len() > MOST_LOOKS {
            self.looks.pop_front();
        }
        let wide = own.as_ref().map(|o| o.0);
        if self.rests() {
            let touch = touching(&joints, &on, true);
            self.seen.touch = self.seen.touch.max(touch.iter().filter(|t| **t).count());
            // All of him is pressed in as he lies there.
            self.pose = None;
            let mut out = self.ends(now, whose, wide);
            let mark = own.map_or_else(|| shape(&joints, &touch, now, whose), |o| o.1);
            let mark = if touch.contains(&true) { mark } else { Vec::new() };
            out.extend(&mark);
            self.lies = Some((joints, mark, now));
            return out;
        }
        let mut over = None;
        let mut high_over = || {
            let (low, at) = lowest(&joints, &[HALVES[0], HALVES[1]].concat())?;
            let about = (-1..=1).flat_map(|x| (-1..=1).map(move |y| [at[0] + x as f32 * SQUARE, at[1] + y as f32 * SQUARE]));
            let known = about.filter_map(|p| ground(p, low)).filter(|g| (g - low).abs() < OVER[1]);
            let by = *over.insert(low - known.max_by(f32::total_cmp)?);
            Some(by > OVER[0])
        };
        // How low the lowest of him is, and whether it was as low at another look.
        let all = [HALVES[0], HALVES[1]].concat();
        let low = lowest(&joints, &all);
        let as_low = |j: &Joints| low.zip(lowest(j, &all)).is_some_and(|((is, at), (was, from))| (was - is).abs() < LEVEL * 0.5 + SLOPE * beside(at, from));
        let level = self.looks.iter().rev().take(2).all(|l| as_low(&l.joints));
        let (goes, stays) = (flies(&self.looks) == Some(false), self.stays(&all));
        let is_high = high_over() == Some(true);
        self.seen.carried = [self.seen.carried[0] + u32::from(goes), self.seen.carried[1] + u32::from(stays)];
        self.seen.high += u32::from(is_high);
        if let Some(over) = over {
            self.seen.over = Some(self.seen.over.map_or(over, |o| o.min(over)));
        }
        if !goes && !stays {
            self.carried = None;
            return self.ends(now, whose, wide);
        }
        let since = *self.carried.get_or_insert(when);
        if is_high {
            return self.ends(now, whose, wide);
        }
        if when - since < CARRIED && !stays || !level {
            return Vec::new();
        }
        let mut out = Vec::new();
        for i in 0..self.looks.len() {
            if std::mem::replace(&mut self.looks[i].done, true) {
                continue;
            }
            // Also what he touched just before that was sure.
            let j = self.looks[i].joints;
            let mut touch = if as_low(&j) { touching(&j, &on, false) } else { [false; JOINTS] };
            if wide.is_some() && touch.contains(&true) {
                // How thick an animal is nobody knows.
                [SHOULDER, SHOULDER + 1, HIP, HIP + 1].iter().for_each(|&i| touch[i] = low.is_some_and(|low| j[i][2] - low.0 < THICK));
            }
            self.seen.touch = self.seen.touch.max(touch.iter().filter(|t| **t).count());
            out.extend(self.goes_on(points(&j, &touch, wide), now, whose));
        }
        if wide.is_none() {
            let touch = touching(&joints, &on, false);
            out.extend(self.presses(&touch, now, whose));
        }
        out
    }

    /// Draws the trails on to where he is.
    fn goes_on(&mut self, points: [(Place, f32, bool); POINTS], now: u64, whose: Whose) -> Vec<Line> {
        let mut out = Vec::new();
        for (trail, (p, half, touches)) in self.trail.iter_mut().zip(points) {
            let to = |a: Place, b: Place| press(a, b, [half; 2], TRAIL, now, whose);
            match trail {
                None if touches => {
                    *trail = Some([p; 2]);
                    out.push(to(p, p));
                }
                Some([from, at]) if touches => {
                    *at = p;
                    if beside(*from, p) >= GOES_ON {
                        out.push(to(*from, p));
                        *from = p;
                    }
                }
                Some([from, at]) => {
                    if beside(*from, *at) > 0.02 {
                        out.push(to(*from, *at));
                    }
                    *trail = None;
                }
                None => {}
            }
        }
        out
    }

    /// Ends the trails where they are.
    fn ends(&mut self, now: u64, whose: Whose, wide: Option<f32>) -> Vec<Line> {
        let Some(joints) = self.looks.back().map(|l| l.joints) else { return Vec::new() };
        let mut out = self.goes_on(points(&joints, &[false; JOINTS], wide), now, whose);
        out.extend(self.lifts(now, whose));
        out
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use Whose::Others;

    /// One 1.8 m tall on his back: x to his left hand's side is less, y goes to his head and z up from the ground (m).
    /// His arms are this far from his sides (radians).
    pub(in super::super) fn back(arms: f32) -> Joints {
        let arm = |side: f32| {
            let elbow = [side * (0.18 + 0.28 * arms.sin()), 0.47 - 0.28 * arms.cos(), 0.05];
            let more = arms + 0.25;
            [elbow, [elbow[0] + side * 0.25 * more.sin(), elbow[1] - 0.25 * more.cos(), 0.035]]
        };
        let ([left, left_hand], [right, right_hand]) = (arm(-1.0), arm(1.0));
        [
            [-0.16, -0.88, 0.055], [0.19, -0.87, 0.055], left_hand, right_hand, [0.0, 0.0, 0.11], [0.0, 0.52, 0.11], [0.0, 0.6, 0.1], [-0.18, 0.47, 0.085], [0.18, 0.47, 0.085],
            left, right, [-0.095, -0.04, 0.095], [0.095, -0.04, 0.095], [-0.12, -0.46, 0.075], [0.15, -0.46, 0.075], [-0.21, -0.93, 0.19], [0.25, -0.92, 0.18],
        ]
    }

    /// The same one on his right side, with his knees and his arms before him.
    pub(in super::super) fn on_his_side() -> Joints {
        [
            [-0.12, -0.8, 0.06], [0.02, -0.66, 0.17], [0.46, 0.38, 0.035], [0.36, 0.12, 0.1], [0.0, 0.0, 0.18], [0.02, 0.52, 0.2], [0.05, 0.6, 0.15], [0.0, 0.47, 0.42], [0.05, 0.46, 0.08],
            [0.23, 0.32, 0.38], [0.27, 0.36, 0.05], [0.0, -0.04, 0.275], [0.0, -0.04, 0.09], [0.36, -0.26, 0.21], [0.24, -0.4, 0.06], [0.03, -0.84, 0.05], [0.16, -0.7, 0.12],
        ]
    }

    pub(in super::super) fn turned(j: &Joints, turn: f32, to: Place) -> Joints {
        let (sin, cos) = turn.sin_cos();
        j.map(|[x, y, z]| [x * cos - y * sin + to[0], x * sin + y * cos + to[1], z + to[2]])
    }

    fn low(j: &Joints) -> f32 {
        lowest(j, &[HALVES[0], HALVES[1]].concat()).unwrap().0
    }

    /// His middle, worked out by his limbs and not only by his joints.
    fn weight(j: &Joints) -> Place {
        let mid = |a: usize, b: usize, by: f32| between(j[a], j[b], by);
        let mut all = vec![(between(j[NECK], j[HEAD], 1.9), 0.08)];
        for side in 0..2 {
            for (a, b, by, w) in [(SHOULDER, HIP, 0.42, 0.215), (HIP, KNEE, 0.43, 0.142), (KNEE, FOOT, 0.43, 0.043), (FOOT, TOES, 0.5, 0.014), (SHOULDER, ELBOW, 0.44, 0.027), (ELBOW, HAND, 0.5, 0.022)] {
                all.push((mid(a + side, b + side, by), w));
            }
        }
        let sum: f32 = all.iter().map(|a| a.1).sum();
        [0, 1, 2].map(|i| all.iter().map(|a| a.0[i] * a.1).sum::<f32>() / sum)
    }

    /// One who is thrown: from so high (m) this fast (m/s, along x and up), turning over so fast (radians a second), who
    /// slides to a stop once he is down (m/s each second) and lies like that.
    #[derive(Clone, Copy)]
    pub(in super::super) struct Throw {
        pub(in super::super) high: f32,
        pub(in super::super) speed: [f32; 2],
        pub(in super::super) spins: f32,
        pub(in super::super) slows: f32,
        pub(in super::super) lies: Joints,
    }

    impl Throw {
        /// When he comes down, and when he stops (s).
        pub(in super::super) fn times(&self) -> [f32; 2] {
            let down = (self.speed[1] + (self.speed[1].powi(2) + 19.62 * self.high).sqrt()) / 9.81;
            [down, down + self.speed[0] / self.slows]
        }

        pub(in super::super) fn at(&self, t: f32) -> Joints {
            let ([down, stops], ends) = (self.times(), low(&self.lies));
            let slid = (t.min(stops) - down).max(0.0);
            let x = self.speed[0] * (t.min(down) + slid) - 0.5 * self.slows * slid * slid;
            // About the axis across his way, through his middle.
            let over = |by: f32| {
                let (m, (sin, cos)) = (weight(&self.lies), by.sin_cos());
                self.lies.map(|p| [m[0] + (p[0] - m[0]) * cos - (p[2] - m[2]) * sin, p[1], m[2] + (p[0] - m[0]) * sin + (p[2] - m[2]) * cos])
            };
            if t < down {
                let up = self.high + self.speed[1] * t - 4.905 * t * t;
                return over(-0.5 - self.spins * (down - t)).map(|p| [p[0] + x, p[1], p[2] - low(&over(-0.5)) + ends + up]);
            }
            // Then he falls flat, with the lowest of him on the ground.
            let j = over(-0.5 * (1.0 - (t - down) / 0.35).max(0.0).powi(2));
            j.map(|p| [p[0] + x, p[1], p[2] - low(&j) + ends])
        }
    }

    /// The looks at one who is so by the game's time (s), for so long: each some 40 ms, now and then a late one, of the
    /// last frame there was, while the game's time goes this fast. What he leaves, and when (s, the game's).
    pub(in super::super) fn looks(way: &dyn Fn(f32) -> Joints, long: f32, fps: f32, pace: f32, from: f32) -> Vec<(f32, Line)> {
        let (mut b, mut out, mut real) = (Body::default(), Vec::new(), from);
        for n in 1.. {
            real += 0.04 + if n % 7 == 0 { 0.012 } else { 0.002 * (n % 3) as f32 };
            if real * pace >= long {
                break;
            }
            let j = way((real * fps).floor() / fps * pace);
            let lines = b.look(j, f64::from(real * pace), 1_000_000 + (real * 1000.0) as u64, Others, |_, _| None, |_| false, None);
            out.extend(lines.into_iter().map(|l| (real * pace, l)));
        }
        out
    }

    fn is_trail(l: &Line) -> bool {
        Part::of(l).is_some_and(|p| p.deep <= TRAIL + 0.01)
    }

    /// How far a place is from a line's edge (m; in it less than 0).
    fn out_of(l: &Line, p: [f32; 2]) -> f32 {
        let d = [l.b[0] - l.a[0], l.b[1] - l.a[1]];
        let long = d[0] * d[0] + d[1] * d[1];
        let t = if long > 0.0 { (((p[0] - l.a[0]) * d[0] + (p[1] - l.a[1]) * d[1]) / long).clamp(0.0, 1.0) } else { 0.0 };
        (p[0] - l.a[0] - d[0] * t).hypot(p[1] - l.a[1] - d[1] * t) - Part::of(l).map_or(l.half, |b| b.at(l.half, t, 0.0).0)
    }

    /// Whichever way one is thrown, at each frame rate and in slow motion, there is nothing of him on the ground while
    /// he is in the air, and soon something once he is not.
    #[test]
    fn who_flies_leaves_nothing_till_he_lands() {
        let mut worst = 0.0f32;
        for (fps, pace) in [(30.0, 1.0), (60.0, 1.0), (120.0, 1.0), (30.0, 0.3), (60.0, 0.3), (60.0, 0.15)] {
            for n in 0..72 {
                let of = |all: [f32; 3], by: usize| all[n / by % 3];
                let lies = turned(&if n % 2 == 0 { back(1.0) } else { on_his_side() }, n as f32, [0.0; 3]);
                let t = Throw { high: of([0.5, 1.0, 2.0], 1), speed: [of([1.5, 6.0, 11.0], 3), of([0.0, 1.5, 3.0], 9)], spins: n as f32 % 10.0, slows: 6.0, lies };
                let ([down, stops], from) = (t.times(), (n % 4) as f32 * 0.01);
                let first = looks(&|s| t.at(s), stops + 0.5, fps, pace, from)[0].0;
                assert!(first > down - 0.02 && first < down + 0.2, "{n}, {fps} fps, {pace}: down after {down} s, there after {first}");
                worst = worst.max(first - down);
            }
        }
        assert!(worst > 0.0);
        // Straight down, on the spot, and shot as he stands: he sinks to his knees and falls over.
        for high in [0.3, 1.0, 3.0] {
            let t = Throw { high, speed: [0.0, 0.0], spins: 2.0, slows: 6.0, lies: back(0.8) };
            let first = looks(&|s| t.at(s), 3.0, 60.0, 1.0, 0.0)[0].0;
            assert!((t.times()[0] - 0.02..t.times()[0] + 0.3).contains(&first), "{high}: {first}");
        }
    }

    /// He slides on his back and stops: a shallow trail all along, and at its end he himself, deep and once, where he lies.
    #[test]
    fn who_slides_leaves_a_trail_and_then_himself() {
        for (turn, pace) in [(0.0, 1.0), (1.5, 1.0), (-1.2, 0.3), (0.7, 0.3)] {
            let t = Throw { high: 0.4, speed: [6.0, 0.0], spins: 1.0, slows: 6.0, lies: turned(&back(0.8), turn, [0.0; 3]) };
            let ([down, stops], all) = (t.times(), looks(&|s| t.at(s), t.times()[1] + 2.0, 60.0, pace, 0.0));
            let (trail, him): (Vec<_>, Vec<_>) = all.iter().copied().partition(|l: &(f32, Line)| is_trail(&l.1));
            let hips = |s: f32| {
                let j = t.at(s);
                [(j[HIP][0] + j[HIP + 1][0]) * 0.5, (j[HIP][1] + j[HIP + 1][1]) * 0.5]
            };
            // From when he is flat on.
            let way: Vec<[f32; 2]> = (0..100).map(|i| hips(down + 0.3 + (stops - down - 0.3) * i as f32 / 100.0)).collect();
            assert!(way.iter().all(|p| trail.iter().any(|l| out_of(&l.1, *p) < 0.0)), "{turn} {pace}");
            assert!(trail.len() < 60 * 3 && trail.iter().all(|l| l.1.half <= TRUNK[0][0]), "{}", trail.len());
            // Then all of him at once, and no more of it but the same again once some of its time is over.
            let one = him.iter().filter(|l| l.0 == him[0].0).count();
            assert!((12..22).contains(&one) && him.len() % one == 0 && him[0].0 > stops && him[0].0 < stops + 0.6, "{one} of {}", him.len());
            assert!(him.iter().enumerate().all(|(i, l)| Line { at: 0, ..l.1 } == Line { at: 0, ..him[i % one].1 }));
            let ends = t.at(stops + 1.0);
            for (i, p) in ends.iter().enumerate().filter(|(i, _)| *i < TOES) {
                assert!(him.iter().any(|l| out_of(&l.1, [p[0], p[1]]) < 0.02), "{i}");
            }
            assert!(him.iter().all(|l| ends.iter().any(|p| (l.1.a[0] - p[0]).hypot(l.1.a[1] - p[1]) < 0.3)));
        }
    }

    /// The mark of one who lies there like that.
    pub(in super::super) fn still(j: Joints) -> Vec<Line> {
        looks(&move |_| j, 1.0, 60.0, 1.0, 0.0).into_iter().map(|l| l.1).filter(|l| !is_trail(l)).collect()
    }

    /// Only what touches is pressed in: of one on his side the lower arm and leg, and no knee or hand that is up.
    #[test]
    fn each_part_is_there_only_if_it_touches() {
        let at = |l: &[Line], p: Place| l.iter().map(|l| out_of(l, [p[0], p[1]])).fold(f32::MAX, f32::min);
        let mut j = back(1.0);
        let whole = still(j);
        assert!([HEAD, SHOULDER, SHOULDER + 1, ELBOW, HAND, HAND + 1, HIP, KNEE, KNEE + 1, FOOT, FOOT + 1].iter().all(|&i| at(&whole, j[i]) < 0.0), "{whole:?}");
        // His right knee is up with the foot on the ground, his left hand on his belly.
        (j[KNEE + 1], j[FOOT + 1], j[TOES + 1]) = ([0.12, -0.36, 0.42], [0.13, -0.55, 0.08], [0.14, -0.69, 0.03]);
        (j[ELBOW], j[HAND]) = ([-0.33, 0.24, 0.05], [-0.05, 0.12, 0.24]);
        let l = still(j);
        assert!(at(&l, j[KNEE + 1]) > 0.03 && at(&l, j[FOOT + 1]) < 0.0 && at(&l, [-0.17, 0.17, 0.0]) > 0.02 && at(&l, j[ELBOW]) < 0.0, "{l:?}");
        let (side, l) = (on_his_side(), still(on_his_side()));
        assert!([HEAD, SHOULDER + 1, ELBOW + 1, HAND, HIP + 1, KNEE + 1, FOOT].iter().all(|&i| at(&l, side[i]) < 0.0) && at(&l, side[KNEE]) > 0.05, "{l:?}");
        // He is narrower like that.
        assert!(l.iter().map(|l| l.half).fold(0.0, f32::max) < 0.125 && whole.iter().map(|l| l.half).fold(0.0, f32::max) == TRUNK[0][0]);
        // Sits against a wall: his legs and his hips, and his hands beside him.
        let sits = {
            let mut j = back(0.3);
            for i in [NECK, HEAD, SHOULDER, SHOULDER + 1] {
                j[i] = [j[i][0], 0.15, j[i][1] + 0.1];
            }
            for side in 0..2 {
                (j[ELBOW + side], j[HAND + side]) = ([j[SHOULDER + side][0] * 1.4, 0.12, 0.3], [j[SHOULDER + side][0] * 1.5, 0.1, 0.04]);
            }
            j
        };
        let l = still(sits);
        assert!(at(&l, sits[KNEE]) < 0.0 && at(&l, sits[HAND]) < 0.0 && at(&l, [0.0, 0.16, 0.0]) > 0.0 && l.iter().all(|l| l.z.iter().all(|z| *z < 3)), "{l:?}");
    }

    /// On a slope, and with his upper half on a kerb, all of him is there.
    #[test]
    fn the_ground_under_him_need_not_be_level() {
        let flat = still(back(1.0)).len();
        for by in [-0.1f32, 0.05, 0.1] {
            assert_eq!(still(back(1.0).map(|p| [p[0], p[1], p[2] + p[1] * by + p[0] * by * 0.5])).len(), flat, "{by}");
        }
        let kerb = back(1.0).map(|p| [p[0], p[1], p[2] + if p[1] > 0.1 { 0.16 } else { 0.0 }]);
        assert_eq!(still(kerb).len(), flat);
        // And in motion along a slope.
        for by in [-0.12f32, 0.08] {
            let slides = |t: f32| turned(&back(1.0), 1.4, [0.0; 3]).map(|p| [p[0] + 4.0 * t, p[1], p[2] + (p[0] + 4.0 * t) * by]);
            assert!(looks(&slides, 1.0, 60.0, 1.0, 0.0).iter().filter(|l| l.1.half > 0.1).count() > 25, "{by}");
        }
    }

    /// He lies there for long: his mark is one, as young as ever, though he never is quite still. It is another where
    /// he is dragged to.
    #[test]
    fn who_lies_there_leaves_one_mark() {
        let shakes = |t: f32| back(1.0).map(|p| [p[0] + 0.004 * (t * 31.0 + p[1]).sin(), p[1] + 0.004 * (t * 23.0).cos(), p[2] + 0.004 * (t * 37.0 + p[0]).sin()]);
        let l: Vec<(f32, Line)> = looks(&shakes, 100.0, 60.0, 1.0, 0.0).into_iter().filter(|l| !is_trail(&l.1)).collect();
        let (one, again) = (l.iter().filter(|a| a.0 == l[0].0).count(), stay(Others) as f32 / 1000.0 * 0.4);
        assert!(l[0].0 < 0.4 && l.len() % one == 0 && (l.len() / one) as f32 <= 100.0 / again + 1.5, "{} {one}", l.len());
        assert!(l.chunks(one).all(|m| m.iter().zip(&l).all(|(a, b)| a.1 == Line { at: a.1.at, ..b.1 })));
        // A car takes him along by a leg for 3 m.
        let dragged = |t: f32| shakes(t).map(|p| [p[0], p[1] - (t - 2.0).clamp(0.0, 1.5) * 2.0, p[2]]);
        let l = looks(&dragged, 5.0, 60.0, 1.0, 0.0);
        let (trail, him): (Vec<_>, Vec<_>) = l.iter().copied().partition(|l: &(f32, Line)| is_trail(&l.1));
        assert!(him.len() == one * 2 && him[one].1.a[1] < him[0].1.a[1] - 2.9 && him[one].0 < 4.0, "{}", him.len());
        let way = (0..60).map(|i| [0.0, -0.1 - i as f32 * 0.05]);
        assert!(way.clone().all(|p| trail.iter().any(|l| l.0 > 2.0 && out_of(&l.1, p) < 0.0)), "{trail:?}");
    }

    /// What is on a vehicle is not for here, nor what hangs down from it.
    #[test]
    fn who_lies_on_a_vehicle_leaves_nothing_on_the_ground() {
        let up = |z: f32| back(1.0).map(|p| [p[0], p[1], p[2] + if p[1] > -0.2 { z } else { z * 0.4 }]);
        let look = |j: Joints, on: &dyn Fn(Place) -> bool| {
            let mut b = Body::default();
            (0..40).flat_map(|i| b.look(j, f64::from(i) * 0.04, 1000 + i as u64 * 40, Others, |_, _| None, on, None)).count()
        };
        assert_eq!(look(up(1.3), &|p| p[2] > 0.9), 0);
        assert!(look(up(0.0), &|p| p[2] > 0.9) > 10);
        // He slides over its roof, with the ground known under it: something carries him, but not that.
        let (mut b, ground) = (Body::default(), |_, _| Some(0.0));
        let l: Vec<bool> = (0..20).map(|i| {
            let j = up(1.3).map(|p| [p[0] + i as f32 * 0.1, p[1], p[2]]);
            b.look(j, f64::from(i) * 0.04, 1000 + i as u64 * 40, Others, ground, |_| false, None).is_empty() && b.is_carried()
        }).collect();
        assert_eq!(l.iter().position(|l| *l), Some(3), "{l:?}");
        assert!(l[3..].iter().all(|l| *l));
    }

    /// Where the ground about him is known nothing is left of one who is well above it, though the time may go
    /// slower than anybody knows.
    #[test]
    fn known_ground_tells_who_is_in_the_air() {
        let t = Throw { high: 1.0, speed: [6.0, 1.0], spins: 3.0, slows: 6.0, lies: back(1.0) };
        let first = |ground: Option<f32>| {
            let mut b = Body::default();
            // By these numbers it goes as ever, though it goes at a third of that.
            let mut left = (0..400).map(|i| i as f32 * 0.04).filter(|&s| !b.look(t.at(s / 3.0), f64::from(s), 1000 + (s * 1000.0) as u64, Others, |_, z| ground.filter(|g| (g - z).abs() < 5.0), |_| false, None).is_empty());
            left.next().unwrap() / 3.0
        };
        let high = |s: f32| low(&t.at(s));
        assert!(high(first(None)) > 0.5 && high(first(Some(0.0))) < OVER[0] + 0.02 && high(first(Some(-7.0))) > 0.5);
    }

    /// Of one who staggers, falls to his knees and lies down only that is there which is down.
    #[test]
    fn he_goes_down_part_by_part() {
        let stands = |t: f32| {
            let mut j = back(0.2).map(|p| [p[0], 0.1, p[1] + 0.93]);
            // His feet one after the other, back and forth.
            for side in 0..2 {
                let (step, up) = ((t * 3.0 + side as f32 * 0.5).fract(), side as f32 - 0.5);
                j[FOOT + side] = [up * 0.2, 0.6 * step - 0.3 - 0.9 * t, 0.08 + 0.15 * (step * std::f32::consts::PI).sin()];
                j[TOES + side] = [up * 0.2, j[FOOT + side][1] + 0.14, j[FOOT + side][2] - 0.05];
            }
            j
        };
        let l = looks(&stands, 1.5, 60.0, 1.0, 0.0);
        assert!(!l.is_empty() && l.iter().all(|l| l.1.half < 0.063 && l.1.z.iter().all(|z| *z < 3)), "{l:?}");
        let kneels = |_: f32| {
            let mut j = back(0.2).map(|p| [p[0], 0.0, p[1] + 0.5]);
            for side in 0..2 {
                let x = side as f32 * 0.24 - 0.12;
                (j[KNEE + side], j[FOOT + side], j[TOES + side]) = ([x, 0.0, 0.055], [x, -0.42, 0.07], [x, -0.52, 0.02]);
            }
            j
        };
        let l = still(kneels(0.0));
        assert!((4..7).contains(&l.len()) && l.iter().all(|l| l.half < 0.07 && l.a[1] < 0.02), "{l:?}");
    }

    /// An animal has the mark it always had, but only where it lies, and a trail as wide as it is.
    #[test]
    fn an_animal_leaves_its_own() {
        let dog = |z: f32| -> [Option<Place>; JOINTS] { std::array::from_fn(|i| [[0.2, -0.4, 0.05], [0.25, -0.3, 0.08], [0.2, 0.4, 0.05], [0.3, 0.3, 0.1], [0.0, 0.0, 0.17], [0.0, 0.5, 0.18]].get(i).map(|p| [p[0], p[1], p[2] + z])) };
        let own = press([0.0; 3], [0.0, 0.5, 0.0], [0.15; 2], 1.0, 7, Others);
        let look = |way: &dyn Fn(f32) -> [f32; 2]| {
            let mut b = Body::default();
            (0..50).map(|i| i as f32 * 0.04).flat_map(|t| b.look(whole(&dog(way(t)[1])).unwrap().map(|p| [p[0] + way(t)[0], p[1], p[2]]), f64::from(t), 1000 + (t * 1000.0) as u64, Others, |_, _| None, |_| false, Some((0.15, vec![own])))).collect::<Vec<_>>()
        };
        assert_eq!(look(&|_| [0.0; 2]).iter().filter(|l| !is_trail(l)).collect::<Vec<_>>(), [&own]);
        assert!(look(&|t| [5.0 * t, 12.0 + 5.0 * t - 4.905 * t * t]).is_empty());
        let l = look(&|t| [2.0 * t, 0.0]);
        assert!(l.len() > 20 && l.iter().all(is_trail) && l.iter().map(|l| l.half).fold(0.0, f32::max) == 0.15);
    }

    /// Without some of his bones the rest of him is worked out, and without his trunk he is nowhere.
    #[test]
    fn joints_that_are_missing_are_thought_of() {
        let j = back(1.0);
        let few = whole(&std::array::from_fn(|i| Some(j[i]).filter(|_| i < 6))).unwrap();
        assert!(few.iter().zip(&j).enumerate().all(|(i, (a, b))| off(*a, *b) < if i == TOES || i == TOES + 1 { 0.3 } else { 0.2 }), "{few:?}");
        assert!(whole(&std::array::from_fn(|i| Some(j[i]).filter(|_| i != PELVIS))).is_none() && whole(&j.map(Some)) == Some(j));
        let mark = still(few);
        assert!((8..18).contains(&mark.len()) && mark[0].half == TRUNK[0][0]);
    }

    /// What a line says is read as it was written, the wider end first.
    #[test]
    fn a_part_says_how_deep_and_how_wide_it_is() {
        let l = press([0.0, 0.0, 0.5], [1.0, 0.0, 0.0], [0.05, 0.1], 0.6, 1, Others);
        let p = Part::of(&l).unwrap();
        assert!(l.a == [1.0, 0.0] && l.half == 0.1 && l.z == [0, 8] && (p.deep - 0.6).abs() < 0.003);
        assert!((p.at(0.1, 1.0, 0.0).0 - 0.05).abs() < 0.001 && p.at(0.1, 0.0, 0.0) == (0.1, 1.0) && p.at(0.1, 0.0, 1.0).0 > 0.1);
        assert!([[0, 0], [1, 1], [4, 300]].iter().all(|&tread| Part::of(&Line { tread, ..l }).is_none()));
    }
}
