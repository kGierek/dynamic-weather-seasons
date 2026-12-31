//! What people leave in the snow on a vehicle besides their footprints: a hand where they hold on to
//! it as they climb or get over it, and all of those who sit or lie there, or fell on it.

use super::soles::{HAND, Pose, RIGHT};
use super::{HALF_THIN, Line, Whose, high, stay};

/// A hand holds on while it stays this near to where it took hold (m), for so long at least (s), and its body goes up
/// or down, by so much since then (m); one that swings beside a walker stands still for a moment, too. How fast it
/// moves from one look to the next does not say it: it slides a little, and trembles by some cm as it is read while
/// the game moves its body on. Its lower foot goes the same way, by half of that at least: who gets in or out has one
/// on the ground. Its next mark is so far from its last (m).
const HOLDS: f32 = 0.09;
const HELD: f32 = 0.1;
const CLIMBS: f32 = 0.12;
const NEXT: f32 = 0.12;
/// One that let go before that held on, too, if within so long (ms) one of his feet is on the vehicle, so much
/// higher than his lower one was (m).
const SOON: u64 = 900;
const GETS_UP: f32 = 0.25;
/// Meanwhile it may slide and turn. Its mark is as it lay for the longest time: while its wrist and the tip of its middle finger stayed this near to where they
/// were on the whole since then (m). It covers its mark, so that comes once it lets go.
const LIES_STILL: f32 = 0.025;
/// Its mark reaches so far to both sides of the knuckle of the middle finger (m): so far is that from the wrist of a hand of the usual size, too.
const HALF_LONG: f32 = 0.095;
const HALF_HAND: f32 = 0.05;
/// A finger has a bone inside the hand, too, if the first of them is nearer to the wrist than this (m).
const IN_HAND: f32 = 0.06;
/// From the knuckles to the tips of the fingers it is so far, and from the wrist to the tip of the thumb (m, at the usual size): what the bones do not reach
/// of it, by the second at most, goes on as the last of them does.
const TO_TIPS: [f32; 5] = [0.140, 0.095, 0.104, 0.097, 0.076];
const TIP: f32 = 0.04;
/// From the wrist to the knuckle of the middle finger, and from a knuckle along the bones of a finger to the last of them, it is so far at least and at most (m). A finger whose
/// bones say anything else counts as one that is not known; without the middle one all of the hand does.
const TO_KNUCKLE: [f32; 2] = [0.065, 0.125];
const ALONG: [f32; 2] = [0.03, 0.14];
/// So far apart from above are the wrist and the knuckles of a hand that lies (m), else it points as its fingers do.
const FLAT: f32 = 0.03;
/// Who moves less than this (m/s) is still.
const STILL: f32 = 0.3;
/// One whose hips are no more than this over his feet (m) does not stand on them.
const SITS: f32 = 0.3;
/// Half as wide as this are a trunk, a leg, and who sits there (m), and all is so far under its bones.
const TRUNK: f32 = 0.2;
const LEG: f32 = 0.09;
const SEAT: f32 = 0.17;
const UNDER: f32 = 0.1;
/// One whose legs hang down from his hips, no farther to a side than this part of how far down, stands beside it, or
/// hangs from it as he climbs: the vehicle's box is as wide as its mirrors, so who is close to a van has his hips in it.
const UPRIGHT: f32 = 0.45;
/// Who gets over it is still for a moment, too: he sits or lies there after so long (ms).
const RESTS: u64 = 600;
/// One that lies is drawn again once it moved so far (m).
const MOVED: f32 = 0.15;

type Place = [f32; 3];
/// Where the bones of a hand are: its wrist, then those of the thumb and of the four fingers, four each from the wrist on.
pub(super) const BONES: usize = 1 + 5 * 4;
pub(super) type Bones = [Option<Place>; BONES];
/// The last one of the middle finger.
const MIDDLE: usize = 12;

/// A person beside a vehicle or on it, as last seen.
#[derive(Default)]
pub(super) struct Touch {
    hips: Option<Place>,
    hands: [Hand; 2],
    /// Where and when it last lay or sat.
    lay: Option<([f32; 2], u64)>,
    /// Since when it looks like that.
    rests: Option<u64>,
    climb: Climb,
}

/// How somebody got on a vehicle, for the log.
#[derive(Default)]
struct Climb {
    /// Whether a foot is on it, and that is not said yet; how long each hand held on at the longest before that (s) and when that was, how
    /// many marks they left, and what was known of them.
    on: bool,
    new: bool,
    held: [f32; 2],
    when: u64,
    marks: usize,
    seen: [Option<Seen>; 2],
    says: Option<String>,
}

#[derive(Default)]
struct Hand {
    hold: Option<Hold>,
    /// The mark of a hold that did not say so far that he climbs, for how long it lay as it says (s), how high the lower foot was, and when it let go.
    held: Option<(Line, f32, f32, u64)>,
    /// Where and when it left its last mark.
    left: Option<([f32; 2], u64)>,
}

/// A hand that may hold on.
struct Hold {
    /// Where it took hold, how high the hips and the lower foot were then, and for how long it has (s).
    from: Place,
    were: [f32; 2],
    secs: f32,
    /// Whether he came up or went down meanwhile.
    climbs: bool,
    /// How it lies, and how it lay for longer before that.
    lies: Lies,
    lay: Option<Lies>,
}

/// How it lies as long as it does so: where its bones were in all looks together, seen from where it took hold, in how many looks each of them was known, for
/// how long (s), and which way it points if they do not say it.
struct Lies {
    sum: [Place; BONES],
    seen: [f32; BONES],
    secs: f32,
    ahead: [f32; 2],
}

/// What its bones say of a hand, for the log.
#[derive(Clone, Copy)]
struct Seen {
    /// How far each bone of the middle finger is from the one before it, from the wrist on (cm; 0: there is none).
    middle: [f32; 4],
    /// How far the little finger and the thumb are apart (degrees), if they are taken as those of a hand.
    wide: Option<f32>,
}

fn far(a: Place, b: Place) -> f32 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt()
}

impl Lies {
    fn new(from: Place, bones: &Bones, ahead: [f32; 2]) -> Lies {
        let mut l = Lies { sum: [[0.0; 3]; BONES], seen: [0.0; BONES], secs: 0.0, ahead };
        l.add(from, bones);
        l
    }

    fn add(&mut self, from: Place, bones: &Bones) {
        for ((sum, seen), p) in self.sum.iter_mut().zip(&mut self.seen).zip(bones) {
            if let Some(p) = p {
                (0..3).for_each(|k| sum[k] += p[k] - from[k]);
                *seen += 1.0;
            }
        }
    }

    /// Where they were on the whole: those that were known in most looks.
    fn bones(&self, from: Place) -> Bones {
        std::array::from_fn(|i| (self.seen[i] * 2.0 > self.seen[0]).then(|| std::array::from_fn(|k| from[k] + self.sum[i][k] / self.seen[i])))
    }

    /// Whether it still lies as it did.
    fn stays(&self, from: Place, bones: &Bones) -> bool {
        let were = self.bones(from);
        [0, MIDDLE].iter().all(|&i| were[i].zip(bones[i]).is_none_or(|(a, b)| far(a, b) < LIES_STILL))
    }
}

/// How far the bones of the middle finger are apart, if there is any.
fn middle(bones: &Bones) -> Option<[f32; 4]> {
    let mut last = bones[0]?;
    let all = std::array::from_fn(|i| bones[MIDDLE - 3 + i].map_or(0.0, |p| far(std::mem::replace(&mut last, p), p) * 100.0));
    (MIDDLE - 3..=MIDDLE).any(|i| bones[i].is_some()).then_some(all)
}

/// How a hand lies by its bones: where the knuckle of its middle finger is, which way it points from its wrist, how it lies, and how far the little finger and the thumb are apart
/// (degrees). None if they are not those of a hand.
fn lies(bones: &Bones, right: bool) -> Option<(Place, [f32; 2], Pose, f32)> {
    let wrist = bones[0]?;
    // Of each finger the knuckle and the tip. It has a bone for each of its three joints; there may be one more before them in the hand, or one at its tip.
    let finger = |i: usize, size: f32| {
        let all: Vec<Place> = bones[1 + i * 4..][..4].iter().flatten().copied().collect();
        let first = all.iter().position(|&p| i == 0 || far(p, wrist) > IN_HAND)?;
        let [.., before, last] = all[first..] else { return None };
        let along: f32 = all[first..].windows(2).map(|w| far(w[0], w[1])).sum();
        if !(ALONG[0]..ALONG[1]).contains(&along) || i == 0 && far(wrist, all[0]) > TO_KNUCKLE[1] {
            return None;
        }
        let long = along + if i == 0 { far(wrist, all[0]) } else { 0.0 };
        let on = (TO_TIPS[i] * size - long).clamp(0.0, TIP) / far(before, last).max(0.005);
        Some((all[first], std::array::from_fn::<f32, 3, _>(|k| last[k] + (last[k] - before[k]) * on)))
    };
    let mid = finger(2, 1.0)?.0;
    let to_mid = Some(far(wrist, mid)).filter(|d| (TO_KNUCKLE[0]..TO_KNUCKLE[1]).contains(d))?;
    let size = to_mid / HALF_LONG;
    let tips: [Option<Place>; 5] = std::array::from_fn(|i| finger(i, size).map(|f| f.1));
    let (known, sum) = tips[1..].iter().flatten().fold((0.0, [0.0; 3]), |(n, s), t| (n + 1.0, std::array::from_fn(|k| s[k] + t[k])));
    let ends: Place = sum.map(|v: f32| v / f32::max(known, 1.0));
    let to = |a: Place, b: Place| [b[0] - a[0], b[1] - a[1]];
    let d = Some(to(wrist, mid)).filter(|d| d[0].hypot(d[1]) > FLAT).unwrap_or(to(mid, ends));
    let long = d[0].hypot(d[1]);
    if long < 0.01 {
        return None;
    }
    let d = d.map(|v| v / long);
    // From above, with the thumb of a left hand on its right.
    let side = if right { [-d[1], d[0]] } else { [d[1], -d[0]] };
    let from = |t: Place| {
        let by = to(mid, t);
        [by[0] * d[0] + by[1] * d[1], by[0] * side[0] + by[1] * side[1]]
    };
    let [thumb, index, middle, ring, little] = tips;
    let turn = |t: Option<Place>, root: [f32; 2]| t.map_or(0.0, |t| (from(t)[1] - root[1]).atan2(from(t)[0] - root[0]).to_degrees());
    let wide = turn(thumb, [-0.07, 0.02]) - turn(little, [-0.015, -0.04]);
    Some((mid, d, Pose::of([index, middle, ring, little, thumb].map(|t| t.map(from)), wrist[2] - ends[2], size), wide))
}

impl Hold {
    /// How it lay for the longest time.
    fn longest(&self) -> &Lies {
        self.lay.as_ref().filter(|l| l.secs > self.lies.secs).unwrap_or(&self.lies)
    }

    /// The mark it leaves, and what its bones say.
    fn mark(&self, right: bool, now: u64, whose: Whose) -> (Line, Option<Seen>) {
        let l = self.longest();
        let bones = l.bones(self.from);
        let lies = lies(&bones, right);
        let seen = middle(&bones).map(|middle| Seen { middle, wide: lies.map(|l| l.3) });
        let (mid, d, pose) = lies.map_or_else(|| {
            // Without fingers it goes on from the wrist, and points as he leans.
            let (d, wrist) = (l.ahead, bones[0].unwrap_or(self.from));
            let mid = [wrist[0] + d[0] * HALF_LONG, wrist[1] + d[1] * HALF_LONG, wrist[2]];
            (mid, d, Pose::at([mid[0], mid[1]]))
        }, |(mid, d, pose, _)| (mid, d, pose));
        let end = |by: f32| [mid[0] + d[0] * by, mid[1] + d[1] * by];
        (Line { a: end(-HALF_LONG), b: end(HALF_LONG), at: now, half: HALF_HAND, z: [high(mid[2] - UNDER); 2], whose, pressed: false, pass: u64::from(pose.0), tread: [HAND | if right { RIGHT } else { 0 }, 0] }, seen)
    }
}

/// Whether what was left there and then is to be left again.
fn again(was: Option<([f32; 2], u64)>, p: Place, by: f32, now: u64, whose: Whose) -> bool {
    was.is_none_or(|(l, when)| (p[0] - l[0]).hypot(p[1] - l[1]) > by || now.saturating_sub(when) > stay(whose) / 4)
}

impl Touch {
    /// What it leaves on a vehicle now. `bones`: its feet, hands, hips and neck; `hand`: all bones of the left or the right one, which take
    /// longer to be found; `on`: whether a place is on a vehicle; `took`: how long since the last look (s).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn look(&mut self, bones: &[Option<Place>], mut hand: impl FnMut(usize) -> Option<Bones>, on: impl Fn(Place) -> bool, fell: bool, took: f32, now: u64, whose: Whose) -> Vec<Line> {
        let is = |i: usize| bones.get(i).copied().flatten();
        let there = |i: usize| is(i).filter(|&p| on(p));
        let speed = |a: Option<Place>, b: Option<Place>| Some(far(a?, b?) / took).filter(|_| (0.02..0.3).contains(&took));
        let passed = Some(took).filter(|t| (0.0..0.3).contains(t));
        let line = |a: Place, b: Place, half: f32| Line { a: [a[0], a[1]], b: [b[0], b[1]], at: now, half, z: [high(a[2] - UNDER), high(b[2] - UNDER)], whose, pressed: false, pass: 0, tread: [0; 2] };
        let mut out = Vec::new();
        let hips = is(4);
        let body = speed(std::mem::replace(&mut self.hips, hips), hips);
        let low = (0..2).filter_map(is).map(|f| f[2]).reduce(f32::min);
        let on_it = (0..2).filter_map(there).map(|f| f[2]).reduce(f32::max).filter(|_| !fell);
        for (i, h) in self.hands.iter_mut().enumerate() {
            let mut leaves = |own: Line, left: &mut Option<([f32; 2], u64)>| {
                let mid = [0, 1].map(|k| (own.a[k] + own.b[k]) * 0.5);
                if again(*left, [mid[0], mid[1], 0.0], NEXT, now, whose) {
                    *left = Some((mid, now));
                    out.push(Line { at: now, ..own });
                }
            };
            let at = there(2 + i).zip(hips).zip(low).filter(|_| !fell);
            let holds = |o: &Hold| at.is_some_and(|((p, _), _)| far(p, o.from) < HOLDS) && passed.is_some();
            // It let go, or holds on somewhere else.
            if let Some(o) = h.hold.take_if(|o| !holds(o)).filter(|o| o.secs >= HELD && !fell) {
                let (own, seen) = o.mark(i == 1, now, whose);
                let (secs, foot) = (o.longest().secs, o.were[1]);
                self.climb.seen[i] = seen;
                if o.climbs {
                    h.held = None;
                    leaves(own, &mut h.left);
                } else if h.held.as_ref().is_none_or(|(_, before, ..)| secs >= *before) {
                    h.held = Some((own, secs, foot, now));
                }
            }
            h.held = h.held.take().filter(|h| !fell && now.saturating_sub(h.3) < SOON);
            if let Some((own, ..)) = h.held.take_if(|(_, _, low, _)| on_it.is_some_and(|f| f - *low > GETS_UP)) {
                leaves(own, &mut h.left);
            }
            let Some(((p, hips), low)) = at else { continue };
            // It points away from him, as the other one does: from his hips to where both are, and the way he
            // leans, as his hips come over them while he gets up.
            let other = is(3 - i).unwrap_or(p);
            let d = [0, 1].map(|k| p[k] + other[k] - hips[k] * 2.0 + is(5).map_or(0.0, |n| n[k] - hips[k]));
            let ahead = d.map(|v| v / d[0].hypot(d[1]).max(0.01));
            let only = || std::array::from_fn(|k| (k == 0).then_some(p));
            let Some(o) = &mut h.hold else {
                h.hold = Some(Hold { from: p, were: [hips[2], low], secs: 0.0, climbs: false, lies: Lies::new(p, &only(), ahead), lay: None });
                continue;
            };
            let (took, bones) = (passed.unwrap_or(0.0), hand(i).filter(|b| b[0].is_some()).unwrap_or_else(only));
            o.secs += took;
            if o.lies.stays(o.from, &bones) {
                o.lies.add(o.from, &bones);
                o.lies.secs += took;
            } else {
                let was = std::mem::replace(&mut o.lies, Lies::new(o.from, &bones, ahead));
                o.lay = o.lay.take().filter(|l| l.secs > was.secs).or(Some(was));
            }
            if o.secs >= HELD {
                (self.climb.held[i], self.climb.when) = (self.climb.held[i].max(o.secs), now);
                let [up, foot] = [hips[2] - o.were[0], low - o.were[1]];
                o.climbs |= up.abs() > CLIMBS && foot * up.signum() > CLIMBS * 0.5;
            }
        }
        let holds = self.hands.iter().any(|h| h.hold.as_ref().is_some_and(|o| o.secs >= HELD));
        self.climb.look(on_it.is_some(), out.len(), holds, now);
        // One who fell lies as he is. Any other sits or lies if he does not move, nor stands there.
        let upright = |h: Place, f: Place| h[2] - f[2] > SITS && (h[0] - f[0]).hypot(h[1] - f[1]) < (h[2] - f[2]) * UPRIGHT;
        let stands = |h: Place| (0..2).filter_map(there).any(|f| h[2] - f[2] > SITS) || (0..2).filter_map(is).any(|f| upright(h, f));
        let rests = body.is_some_and(|v| v < STILL) && there(4).is_some_and(|h| !stands(h));
        self.rests = rests.then(|| self.rests.unwrap_or(now));
        let lies = fell || self.rests.is_some_and(|from| now.saturating_sub(from) >= RESTS);
        match there(4).or_else(|| there(5)).filter(|_| lies) {
            Some(mid) if again(self.lay, mid, MOVED, now, whose) => {
                self.lay = Some(([mid[0], mid[1]], now));
                out.push(match (there(4), there(5)) {
                    (Some(hips), Some(neck)) => line(hips, neck, TRUNK),
                    _ => line(mid, mid, SEAT),
                });
                out.extend(there(4).into_iter().flat_map(|h| (0..2).filter_map(there).map(move |f| line(h, f, LEG))));
                out.extend(there(5).into_iter().flat_map(|n| (2..4).filter_map(there).map(move |h| line(n, h, HALF_THIN))));
            }
            Some(_) => {}
            None => self.lay = None,
        }
        out
    }
}

impl Climb {
    /// `holds`: whether a hand still does.
    fn look(&mut self, on: bool, marks: usize, holds: bool, now: u64) {
        if now.saturating_sub(self.when) > SOON * 2 {
            (self.held, self.marks, self.seen) = ([0.0; 2], 0, [None; 2]);
        }
        self.marks += marks;
        self.new |= on && !self.on;
        self.on = on;
        if self.new && !holds {
            self.new = false;
            // (Which bones those are that a finger has: see [`lies`].)
            let says = |s: Seen| format!("{} cm, {}", s.middle.map(|v| format!("{v:.1}")).join(" + "), s.wide.map_or("not taken".into(), |w| format!("{w:.0} degrees wide")));
            let ([left, right], seen) = (self.held, self.seen.map(|s| s.map_or("none".into(), says)));
            self.says = Some(format!("hands held on for {left:.2} and {right:.2} s, {} marks; their fingers: {}, {}", self.marks, seen[0], seen[1]));
        }
    }
}

impl Touch {
    /// What the log is to say of one who just got on a vehicle.
    pub(super) fn says(&mut self) -> Option<String> {
        self.climb.says.take()
    }
}

#[cfg(test)]
mod tests {
    use super::super::soles::Mark;
    use super::*;

    /// A car 5 m long with its roof 1.4 m up and its hood 0.9 m up, along x from 0.
    fn on(p: Place) -> bool {
        (0.0..5.0).contains(&p[0]) && (-0.95..0.95).contains(&p[1]) && (0.7..1.65).contains(&p[2])
    }

    /// Feet, hands, hips and neck.
    fn body(feet: [Place; 2], hands: [Place; 2], hips: Place, neck: Place) -> [Option<Place>; 6] {
        [feet[0], feet[1], hands[0], hands[1], hips, neck].map(Some)
    }

    fn looks(all: impl Iterator<Item = [Option<Place>; 6]>, fell: bool) -> Vec<Line> {
        let mut t = Touch::default();
        all.enumerate().flat_map(|(i, b)| t.look(&b, |_| None, on, fell, 0.04, 1000 + i as u64 * 40, Whose::Player)).collect()
    }

    /// The same body with its hands off the vehicle.
    fn lets_go(b: [Option<Place>; 6]) -> [Option<Place>; 6] {
        std::array::from_fn(|i| b[i].map(|p| if i == 2 || i == 3 { [p[0], p[1], p[2] + 1.0] } else { p }))
    }

    /// He puts his hands on the hood and swings himself up: one mark each, where they were, once they are gone.
    #[test]
    fn hands_that_hold_on_leave_their_mark() {
        let climbs = |i: usize| {
            let up = i as f32 * 0.04;
            body([[-0.3, 0.1, up], [-0.3, -0.1, up]], [[0.3, 0.3, 0.95], [0.3, -0.3, 0.95]], [-0.2, 0.0, 0.9 + up], [0.0, 0.0, 1.4 + up])
        };
        assert!(looks((0..20).map(climbs), false).is_empty());
        let l = looks((0..22).map(|i| if i < 20 { climbs(i) } else { lets_go(climbs(i)) }), false);
        assert_eq!(l.len(), 2, "{l:?}");
        // Without bones of its fingers it goes on from the wrist as he leans.
        let from = |l: &Line| (l.a[0] - 0.3).hypot(l.a[1].abs() - 0.3);
        assert!(l.iter().all(|l| l.half == HALF_HAND && from(l) < 1e-3 && l.b[0] > 0.35 && l.whose == Whose::Player));
        assert_eq!([l[0].tread[0], l[1].tread[0]], [HAND, HAND | RIGHT]);
        // Beside the car, or while nothing else of him moves, they leave nothing.
        let beside = |i: usize| climbs(i).map(|p| p.map(|p| [p[0], p[1] + 2.0, p[2]]));
        assert!(looks((0..20).map(beside), false).is_empty() && looks((0..22).map(|i| if i < 20 { climbs(3) } else { lets_go(climbs(3)) }), false).is_empty());
    }

    /// The bones of a hand that lies there: where its wrist is, which way it points, by how much its fingers are spread (of 1), and how large it is. It has either
    /// one at the tip of each finger, or one in the hand and none after the last joints. With where the tips are and which way each finger points.
    fn bones_of(wrist: Place, turn: f32, spread: f32, size: f32, right: bool, at_tips: bool) -> (Bones, [(Place, [f32; 2]); 5]) {
        // Of the thumb and each finger: its first joint from the wrist, how far it is spread at the most, and how long its parts are.
        const ALL: [([f32; 2], f32, [f32; 3]); 5] = [
            ([0.026, 0.018], 58.0, [0.046, 0.033, 0.027]), ([0.092, 0.024], 20.0, [0.045, 0.026, 0.024]), ([0.095, 0.0], 3.0, [0.050, 0.029, 0.025]), ([0.090, -0.020], -14.0, [0.046, 0.027, 0.024]), ([0.082, -0.038], -36.0, [0.036, 0.020, 0.020]),
        ];
        let (d, side) = ([turn.cos(), turn.sin()], if right { [-turn.sin(), turn.cos()] } else { [turn.sin(), -turn.cos()] });
        let to = |p: [f32; 2]| [wrist[0] + (d[0] * p[0] + side[0] * p[1]) * size, wrist[1] + (d[1] * p[0] + side[1] * p[1]) * size, wrist[2] - 0.02];
        let mut bones = [None; BONES];
        bones[0] = Some(wrist);
        let tips = std::array::from_fn(|i| {
            let (from, wide, parts) = ALL[i];
            let (sin, cos) = (if i == 0 { 14.0 + (wide - 14.0) * spread } else { wide * spread }).to_radians().sin_cos();
            let joint = |n: usize| { let on: f32 = parts[..n].iter().sum(); [from[0] + cos * on, from[1] + sin * on] };
            // (The thumb's first joint is the one in the hand.)
            let all: [Option<[f32; 2]>; 4] = if at_tips { std::array::from_fn(|n| Some(joint(n))) } else if i == 0 { [Some(joint(0)), Some(joint(1)), Some(joint(2)), None] } else { [Some([0.03, from[1] * 0.5]), Some(joint(0)), Some(joint(1)), Some(joint(2))] };
            all.into_iter().enumerate().for_each(|(n, p)| bones[1 + i * 4 + n] = p.map(to));
            let [a, b] = [to(joint(0)), to(joint(3))];
            let long = (b[0] - a[0]).hypot(b[1] - a[1]);
            (b, [(b[0] - a[0]) / long, (b[1] - a[1]) / long])
        });
        (bones, tips)
    }

    /// The marks of one who climbs up with his left or his right hand on the hood, `hand` being where that is at each look.
    fn climbs_with(right: bool, n: usize, hand: impl Fn(usize) -> Bones) -> Vec<Line> {
        let mut t = Touch::default();
        (0..n + 2).flat_map(|i| {
            let (up, bones) = (i as f32 * 0.03, hand(i.min(n)));
            let mut b = body([[-0.3, 0.1, up], [-0.3, -0.1, up]], [[-0.4, 0.4, 1.0 + up]; 2], [-0.2, 0.0, 0.9 + up], [0.0, 0.0, 1.4 + up]);
            b[2 + usize::from(right)] = bones[0].map(|p| if i < n { p } else { [p[0], p[1], p[2] + 1.0] });
            t.look(&b, |k| (k == usize::from(right)).then_some(bones), on, false, 0.04, 1000 + i as u64 * 40, Whose::Player)
        }).collect()
    }

    /// With the bones of its fingers a mark lies where they were: each tip and the wrist are at its edge, and it points and is spread as they are; however large the
    /// hand is, whichever way it points and whichever bones it has.
    #[test]
    fn a_mark_lies_where_the_fingers_were() {
        for n in 0..120 {
            let by = |k: i64| (super::super::grain_at(n * 7 + k, k * 3) * 97.0).rem_euclid(1.0);
            let (right, at_tips, turn, spread, size) = (n % 2 == 1, n / 2 % 2 == 1, by(1) * std::f32::consts::TAU, by(2), 0.86 + by(3) * 0.22);
            let wrist = [0.6 + by(4) * 0.3, by(5) * 0.6 - 0.3, 0.98];
            // It trembles by up to 1 cm.
            let l = climbs_with(right, 14, |i| {
                let [x, y] = [0, 1].map(|k| super::super::grain_at(n * 31, k + 9) * if i % 2 == 0 { 0.01 } else { -0.01 });
                bones_of([wrist[0] + x, wrist[1] + y, wrist[2]], turn, spread, size, right, at_tips).0
            });
            assert_eq!(l.len(), 1, "{n} {l:?}");
            let (m, tips) = (Mark::of(&l[0], 0.0).unwrap(), bones_of(wrist, turn, spread, size, right, at_tips).1);
            for (i, (tip, d)) in tips.iter().enumerate() {
                let at = |by: f32| m.inside([tip[0] + d[0] * by, tip[1] + d[1] * by]);
                // (Beyond the tip of the little finger is what a ring finger close to it pressed.)
                assert!(at(-0.008) > 0.0 && (at(0.016) < 0.0 || i == 4 && spread < 0.15), "{n}, finger {i} ({right} {at_tips} {turn} {spread} {size}): {} {} {l:?}", at(-0.008), at(0.016));
            }
            let at = |by: f32| m.inside([wrist[0] + turn.cos() * by, wrist[1] + turn.sin() * by]);
            assert!(at(0.012) > 0.0 && at(-0.012) < 0.0, "{n}: {} {}", at(0.012), at(-0.012));
        }
    }

    /// Without the bones of its fingers, or with such as no hand has, a mark goes on from the wrist and points as he leans; one finger alone that cannot be so long lies as it mostly
    /// does.
    #[test]
    fn a_mark_without_a_hands_bones_goes_on_from_the_wrist() {
        let wrist = [0.7, 0.2, 0.98];
        for right in [false, true] {
            let (is, _) = bones_of(wrist, 1.1, 0.7, 1.0, right, true);
            let scaled = |by: f32| -> Bones { is.map(|p| p.map(|p| std::array::from_fn(|k| wrist[k] + (p[k] - wrist[k]) * by))) };
            let without = |from: usize, to: usize| -> Bones { std::array::from_fn(|i| is[i].filter(|_| !(from..to).contains(&i))) };
            let one = |bones: Bones| {
                let l = climbs_with(right, 14, |_| bones);
                assert_eq!(l.len(), 1, "{l:?}");
                l[0]
            };
            let plain = one(without(1, BONES));
            let ([x, y], d) = ([plain.a[0] - wrist[0], plain.a[1] - wrist[1]], [plain.b[0] - plain.a[0], plain.b[1] - plain.a[1]]);
            assert!(x.hypot(y) < 1e-3 && (d[0].hypot(d[1]) - HALF_LONG * 2.0).abs() < 1e-3 && d[0] > 0.15, "{plain:?}");
            for (n, bones) in [scaled(0.0), scaled(0.4), scaled(1.8), scaled(12.0), without(MIDDLE - 3, MIDDLE + 1), without(MIDDLE - 2, MIDDLE + 1)].into_iter().enumerate() {
                let l = one(bones);
                assert_eq!((l.a, l.b, l.pass, l.tread), (plain.a, plain.b, plain.pass, plain.tread), "{right} {n}");
            }
            // The ring finger is far off.
            let mut off = is;
            off[14..17].iter_mut().for_each(|p| *p = Some([0.0; 3]));
            let (l, all) = (one(off), one(is));
            assert_eq!((l.a, l.b, l.pass & !(31 << 10)), (all.a, all.b, all.pass & !(31 << 10)));
            assert_eq!(l.pass >> 10 & 31, 3 << 2 | 3);
        }
    }

    /// The log says how far the bones of the middle finger are apart, and whether they are taken.
    #[test]
    fn a_climb_says_what_the_bones_gave() {
        let says = |by: f32| {
            let mut t = Touch::default();
            (0..24).find_map(|i| {
                let on_it = i >= 16;
                let up = if on_it { 0.95 } else { i as f32 * 0.03 };
                let (wrist, off) = ([0.7, 0.2, 0.98], if on_it { 1.0 } else { 0.0 });
                let bones = bones_of(wrist, 0.0, 0.5, 1.0, false, true).0.map(|p| p.map(|p| std::array::from_fn(|k| wrist[k] + (p[k] - wrist[k]) * by + if k == 2 { off } else { 0.0 })));
                let x = if on_it { 0.5 } else { -0.3 };
                let mut b = body([[x, 0.1, up], [x, -0.1, up]], [[-0.4, 0.4, 1.0 + up]; 2], [x, 0.0, 0.9 + up], [x, 0.0, 1.4 + up]);
                b[2] = bones[0];
                t.look(&b, |k| (k == 0).then_some(bones), on, false, 0.04, 1000 + i as u64 * 40, Whose::Player);
                t.says()
            }).unwrap()
        };
        assert!(says(1.0).ends_with("their fingers: 9.7 + 5.0 + 2.9 + 2.5 cm, 51 degrees wide, none"), "{}", says(1.0));
        assert!(says(2.0).ends_with("their fingers: 19.4 + 10.0 + 5.8 + 5.0 cm, not taken, none"), "{}", says(2.0));
    }

    /// It slides and turns while it holds on: its mark is as it lay for the longest time, and there is one.
    #[test]
    fn a_mark_is_as_the_hand_lay_for_the_longest_time() {
        for (first, long, last) in [(5, 12, 4), (0, 9, 7), (6, 10, 0), (8, 9, 8)] {
            let place = |i: usize| {
                let at = |x: f32, turn: f32| bones_of([x, 0.2, 0.98], turn, 0.7, 1.0, false, true);
                if i < first { at(0.5, 0.35) } else if i < first + long { at(0.55, 0.0) } else { at(0.57, -0.4) }
            };
            let l = climbs_with(false, first + long + last, |i| place(i).0);
            assert_eq!(l.len(), 1, "{l:?}");
            let turn = (l[0].b[1] - l[0].a[1]).atan2(l[0].b[0] - l[0].a[0]);
            assert!(turn.abs() < 0.02 && (l[0].a[0] - 0.55).hypot(l[0].a[1] - 0.2) < 0.01, "{first} {long} {last}: {turn} {l:?}");
        }
    }

    /// A hand's bones are looked at once a look, and only while it may hold on: of a walker beside it hardly ever.
    #[test]
    fn bones_are_read_only_of_a_hand_that_may_hold_on() {
        let count = |of: &dyn Fn(usize) -> [Option<Place>; 6]| {
            let (mut t, mut reads) = (Touch::default(), [0; 2]);
            (0..90).for_each(|i| {
                let was = reads;
                t.look(&of(i), |k| { reads[k] += 1; None }, on, false, 0.04, 1000 + i as u64 * 40, Whose::Others);
                assert!((0..2).all(|k| reads[k] <= was[k] + 1));
            });
            reads
        };
        assert_eq!(count(&|_| body([[-0.3, 0.1, 0.1], [-0.3, -0.1, 0.1]], [[0.3, 0.3, 0.95], [0.3, 0.3, 2.95]], [-0.2, 0.0, 1.0], [0.0, 0.0, 1.5])), [89, 0]);
        let walks = |i: usize| {
            let (t, y) = (i as f32 * 0.04, 1.2);
            let (swing, at) = (0.25 * (t * 5.7).sin(), t * 1.4);
            body([[at, y, 0.1], [at, y, 0.1]], [[at + swing, 0.9, 0.85], [at - swing, 1.5, 0.85]], [at, y, 0.95], [at, y, 1.5])
        };
        let [left, right] = count(&walks);
        assert!(left < 45 && right == 0, "{left}");
    }

    /// They still do if they slide a little and tremble, as they are read while the game moves him on: he climbs over
    /// the hood and up on the roof, by a hold of 0.3 to 1 s each. One is a left hand and one a right one, and they
    /// point away from him.
    #[test]
    fn hands_that_tremble_hold_on_too() {
        for (secs, rise) in [(0.32, 1.1), (0.5, 0.7), (1.0, 0.35)] {
            let climbs = |i: usize| {
                let (t, now) = (i as f32 * 0.04, if i % 2 == 0 { 0.012 } else { -0.012 });
                let hand = |y: f32, z: f32| [0.32 + t * 0.12 + now, y, z + now + t * 0.05];
                // First on the hood, then higher up on the roof.
                let (on, up) = if t < secs { (0.95, t * rise) } else { (1.45, secs * rise + (t - secs) * rise) };
                let ahead = if t < secs { 0.0 } else { 1.3 };
                let there = |p: Place| [p[0] + ahead, p[1], p[2]];
                body([[-0.3 + ahead, 0.1, up], [-0.3 + ahead, -0.1, up]], [there(hand(0.3, on)), there(hand(-0.3, on))], [-0.2 + ahead, 0.0, 0.9 + up], [0.05 + ahead, 0.0, 1.4 + up])
            };
            let n = (secs * 50.0) as usize;
            let l = looks((0..n + 2).map(|i| if i < n { climbs(i) } else { lets_go(climbs(i)) }), false);
            assert!((4..=6).contains(&l.len()), "{secs} {l:?}");
            for side in [0.3, -0.3] {
                assert!(l.iter().filter(|l| (l.a[1] - side).abs() < 0.02).count() >= 2, "{side} {l:?}");
            }
            assert!(l.iter().all(|l| l.b[0] - l.a[0] > 0.18), "straight ahead of him");
        }
    }

    /// So do those that let go before he comes up, or while a foot is still on the ground, once he stands on it. Who only
    /// leans on it and goes away leaves none.
    #[test]
    fn hands_that_let_go_early_held_on() {
        for (lets_go, comes_up) in [(6, 8), (6, 14), (12, 14)] {
            for gets_up in [true, false] {
                let climbs = |i: usize| {
                    let by = if i < comes_up { 0.0 } else { ((i - comes_up) as f32 * 0.25).min(1.0) };
                    let (x, z) = if gets_up { (-0.3 + by * 0.9, by * 0.95) } else { (-0.3 - by * 1.5, 0.0) };
                    let hand = |y: f32| if i < lets_go { [0.3, y, 0.95] } else { [x + 0.1, y * 1.3, z + 1.1 + by * 0.3] };
                    body([[x, 0.1, z], [x, -0.1, z]], [hand(0.3), hand(-0.3)], [x, 0.0, z + 0.9], [x, 0.0, z + 1.4])
                };
                let mut t = Touch::default();
                let mut says = Vec::new();
                let l: Vec<Line> = (0..60).flat_map(|i| {
                    let l = t.look(&climbs(i), |_| None, on, false, 0.04, 1000 + i as u64 * 40, Whose::Player);
                    says.extend(t.says());
                    l
                }).collect();
                assert_eq!((l.len(), says.len()), if gets_up { (2, 1) } else { (0, 0) }, "{lets_go} {comes_up} {l:?} {says:?}");
                assert!(l.iter().all(|l| (l.a[0] - 0.3).abs() < 0.01) && says.iter().all(|s| s.ends_with("2 marks; their fingers: none, none")), "{l:?} {says:?}");
            }
        }
    }

    /// Who jumps, ducks or runs beside it swings his arms through its box and leaves none.
    #[test]
    fn hands_that_only_pass_leave_none() {
        for (speed, bob, swing) in [(0.0, 0.0, 0.0), (1.4, 0.025, 0.25), (3.2, 0.05, 0.35), (5.5, 0.06, 0.4)] {
            for lag in 0..8 {
                let jumps = |i: usize| {
                    let t = i as f32 * 0.04;
                    // Up and down again within 0.6 s, each second.
                    let u = (t % 1.0).min(0.6);
                    let up = if speed == 0.0 { 3.0 * u - 5.0 * u * u } else { bob * (t * 11.4).sin() };
                    let arm = swing * (t * (4.0 + speed) + lag as f32 * 0.8).sin();
                    let raised = if speed == 0.0 { 0.2 * (u * 5.0 + lag as f32 * 0.4).sin() } else { 0.0 };
                    let at = t * speed - 0.5;
                    body([[at, 1.2, 0.1 + up], [at, 1.2, 0.1 + up]], [[at + arm, 0.88, 0.85 + up + raised], [at - arm, 0.9, 0.85 + up - raised]], [at, 1.15, 0.95 + up], [at, 1.15, 1.5 + up])
                };
                assert!(looks((0..100).map(jumps), false).is_empty(), "{speed} {lag}");
            }
        }
    }

    /// Who gets out of it holds on to its door and to the edge of its roof while his hips go up, and as he gets in
    /// while they go down: with a foot on the ground. That leaves none.
    #[test]
    fn who_gets_in_or_out_leaves_none() {
        let gets_out = |t: f32| {
            let to = |a: Place, b: Place, from: f32, till: f32| { let by = ((t - from) / (till - from)).clamp(0.0, 1.0); std::array::from_fn(|k| a[k] + (b[k] - a[k]) * by) };
            let feet = [to([2.6, 0.5, 0.3], [2.3, 1.25, 0.08], 0.0, 0.3), to([2.6, 0.3, 0.3], [2.1, 1.3, 0.08], 0.6, 0.9)];
            let hands = [[1.75, 0.85, 1.35], to([2.4, 0.35, 0.95], [2.3, 0.8, 1.0], 0.5, 0.8)];
            body(feet, hands, to([2.0, 0.4, 0.5], [2.1, 1.25, 0.95], 0.2, 0.9), to([1.9, 0.4, 1.1], [2.1, 1.25, 1.5], 0.2, 0.9))
        };
        assert!(looks((0..30).map(|i| gets_out(i as f32 * 0.04)), false).is_empty(), "out");
        assert!(looks((0..30).map(|i| gets_out(1.16 - i as f32 * 0.04)), false).is_empty(), "in");
    }

    /// An arm that swings over the hood as he walks by does not.
    #[test]
    fn a_walker_leaves_none() {
        let walks = |i: usize| {
            let (t, y) = (i as f32 * 0.04, 1.2);
            let swing = 0.25 * (t * 5.7).sin();
            let at = t * 1.4;
            body([[at, y, 0.1], [at, y, 0.1]], [[at + swing, 0.9, 0.85], [at - swing, 1.5, 0.85]], [at, y, 0.95], [at, y, 1.5])
        };
        assert!(looks((0..90).map(walks), false).is_empty());
    }

    /// Who stands close beside a van does not lie on its roof, though its box, with its mirrors, has his hips and his neck.
    /// Nor does who hangs from it, or is still for a moment as he gets over its edge.
    #[test]
    fn who_stands_beside_it_or_climbs_does_not_lie_there() {
        let van = |p: Place| (0.0..5.8).contains(&p[0]) && (-1.25..1.25).contains(&p[1]) && (0.85..2.35).contains(&p[2]);
        let looks = |of: &dyn Fn(usize) -> [Option<Place>; 6], n: usize| {
            let mut t = Touch::default();
            (0..n).flat_map(|i| t.look(&of(i), |_| None, van, false, 0.04, 1000 + i as u64 * 40, Whose::Player)).collect::<Vec<_>>()
        };
        let beside = |lean: f32| body([[2.0, 1.2, 0.1], [2.3, 1.3, 0.1]], [[1.8, 1.4, 0.85], [2.5, 1.4, 0.85]], [2.15, 1.2 - lean, 1.0], [2.15, 1.15 - lean, 1.55]);
        assert!(van([2.15, 1.2, 1.0]) && looks(&|_| beside(0.0), 100).is_empty() && looks(&|_| beside(0.2), 100).is_empty());
        let hangs = body([[2.0, 1.2, 1.1], [2.3, 1.2, 1.0]], [[1.9, 0.9, 2.1], [2.4, 0.9, 2.1]], [2.15, 1.1, 1.95], [2.15, 0.8, 2.3]);
        assert!(looks(&|_| hangs, 100).iter().all(|l| l.half < SEAT));
        let over = body([[2.0, 1.6, 1.9], [2.3, 1.6, 1.9]], [[1.9, 0.3, 2.1], [2.4, 0.3, 2.1]], [2.15, 0.9, 2.1], [2.15, 0.4, 2.3]);
        assert!(looks(&|i| if i < 10 { over } else { beside(0.0) }, 60).is_empty());
        assert_eq!(looks(&|_| over, 60).iter().filter(|l| l.half == TRUNK).count(), 1);
    }

    /// Whoever sits on the hood or lies on the roof does, once, and again only once he moved.
    #[test]
    fn who_sits_or_lies_there_leaves_all_of_himself() {
        let sits = body([[-0.4, 0.1, 0.2], [-0.4, -0.1, 0.2]], [[0.3, 0.5, 0.95], [0.3, -0.5, 0.95]], [0.2, 0.0, 1.0], [0.2, 0.0, 1.7]);
        let l = looks((0..50).map(|_| sits), false);
        assert!(l.len() == 1 && l[0].half == SEAT && l[0].a == l[0].b, "{l:?}");
        let lies = |by: f32| body([[1.6 + by, 0.1, 1.45], [1.6 + by, -0.1, 1.45]], [[3.2 + by, 0.5, 1.45], [3.2 + by, -0.5, 1.45]], [2.5 + by, 0.0, 1.5], [3.1 + by, 0.0, 1.5]);
        assert_eq!(looks((0..50).map(|_| lies(0.0)), false).len(), 5);
        // One who fell slides on, and his legs hang down.
        let hangs = |i: usize| {
            let mut b = lies(i as f32 * 0.02);
            (b[0], b[1]) = (Some([2.5, 1.2, 0.8]), Some([2.6, 1.2, 0.8]));
            b
        };
        let l = looks((0..20).map(hangs), true);
        assert!(l.len() == 3 * 3 && l[0].half == TRUNK, "{} {l:?}", l.len());
        // Who stands or squats there has only feet.
        let stands = |h: f32| body([[2.5, 0.1, 1.48], [2.5, -0.1, 1.48]], [[2.5, 0.4, 1.5], [2.5, -0.4, 1.5]], [2.5, 0.0, 1.48 + h], [2.5, 0.0, 2.2]);
        assert!(looks((0..50).map(|_| stands(0.9)), false).is_empty());
        let squats = |p: Place| (2.0..3.0).contains(&p[0]);
        let mut t = Touch::default();
        assert!((0..50).all(|i| t.look(&stands(0.4), |_| None, squats, false, 0.04, 1000 + i * 40, Whose::Others).is_empty()));
    }
}
