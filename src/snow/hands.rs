//! What people leave in the snow on a vehicle besides their footprints: a hand where they hold on to
//! it as they climb or get over it, and all of those who sit or lie there, or fell on it.

use super::soles::{HAND, RIGHT};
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
/// Its mark goes so far on from the wrist (m), to the tip of its longest finger, and is half as wide as this.
const LONG: f32 = 0.19;
const HALF_HAND: f32 = 0.05;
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

/// A person beside a vehicle or on it, as last seen.
#[derive(Default)]
pub(super) struct Touch {
    hips: Option<Place>,
    hands: [Hand; 2],
    /// Where and when it last lay or sat.
    lay: Option<([f32; 2], u64)>,
    /// Since when it looks like that.
    rests: Option<u64>,
}

#[derive(Default)]
struct Hand {
    /// Where it took hold, how high the hips and the lower foot were then, and for how long it has (s).
    since: Option<(Place, [f32; 2], f32)>,
    /// Where and when it left its last mark.
    left: Option<([f32; 2], u64)>,
}

/// Whether what was left there and then is to be left again.
fn again(was: Option<([f32; 2], u64)>, p: Place, by: f32, now: u64, whose: Whose) -> bool {
    was.is_none_or(|(l, when)| (p[0] - l[0]).hypot(p[1] - l[1]) > by || now.saturating_sub(when) > stay(whose) / 4)
}

impl Touch {
    /// What it leaves on a vehicle now. `bones`: its feet, hands, hips and neck; `on`: whether a
    /// place is on a vehicle; `took`: how long since the last look (s).
    pub(super) fn look(&mut self, bones: &[Option<Place>], on: impl Fn(Place) -> bool, fell: bool, took: f32, now: u64, whose: Whose) -> Vec<Line> {
        let is = |i: usize| bones.get(i).copied().flatten();
        let there = |i: usize| is(i).filter(|&p| on(p));
        let speed = |a: Option<Place>, b: Option<Place>| {
            let (a, b) = (a?, b?);
            (0.02..0.3).contains(&took).then(|| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt() / took)
        };
        let passed = Some(took).filter(|t| (0.0..0.3).contains(t));
        let line = |a: Place, b: Place, half: f32| Line { a: [a[0], a[1]], b: [b[0], b[1]], at: now, half, z: [high(a[2] - UNDER), high(b[2] - UNDER)], whose, pressed: false, pass: 0, tread: [0; 2] };
        let mut out = Vec::new();
        let hips = is(4);
        let body = speed(std::mem::replace(&mut self.hips, hips), hips);
        let low = (0..2).filter_map(is).map(|f| f[2]).reduce(f32::min);
        for (i, hand) in self.hands.iter_mut().enumerate() {
            let Some(((p, h), low)) = there(2 + i).zip(hips).zip(low).filter(|_| !fell) else {
                hand.since = None;
                continue;
            };
            let near = |o: Place| (0..3).map(|k| (p[k] - o[k]).powi(2)).sum::<f32>() < HOLDS * HOLDS;
            let (from, were, held) = match hand.since.zip(passed).filter(|((from, ..), _)| near(*from)) {
                Some(((from, were, held), passed)) => (from, were, held + passed),
                None => (p, [h[2], low], 0.0),
            };
            hand.since = Some((from, were, held));
            let [up, foot] = [h[2] - were[0], low - were[1]];
            if held >= HELD && up.abs() > CLIMBS && foot * up.signum() > CLIMBS * 0.5 && again(hand.left, p, NEXT, now, whose) {
                hand.left = Some(([p[0], p[1]], now));
                // It points away from him, as the other one does: from his hips to where both are, and the way he
                // leans, as his hips come over them while he gets up.
                let other = is(3 - i).unwrap_or(p);
                let d = [0, 1].map(|k| p[k] + other[k] - h[k] * 2.0 + is(5).map_or(0.0, |n| n[k] - h[k]));
                let by = LONG / d[0].hypot(d[1]).max(0.01);
                let own = line(p, [p[0] + d[0] * by, p[1] + d[1] * by, p[2]], HALF_HAND);
                out.push(Line { tread: [HAND | if i == 1 { RIGHT } else { 0 }, 0], ..own });
            }
        }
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

#[cfg(test)]
mod tests {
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
        all.enumerate().flat_map(|(i, b)| t.look(&b, on, fell, 0.04, 1000 + i as u64 * 40, Whose::Player)).collect()
    }

    /// He puts his hands on the hood and swings himself up: one mark each, where they were.
    #[test]
    fn hands_that_hold_on_leave_their_mark() {
        let climbs = |i: usize| {
            let up = i as f32 * 0.04;
            body([[-0.3, 0.1, up], [-0.3, -0.1, up]], [[0.3, 0.3, 0.95], [0.3, -0.3, 0.95]], [-0.2, 0.0, 0.9 + up], [0.0, 0.0, 1.4 + up])
        };
        let l = looks((0..20).map(climbs), false);
        assert_eq!(l.len(), 2, "{l:?}");
        assert!(l.iter().all(|l| l.half == HALF_HAND && (l.a[0] - 0.3).abs() < 1e-6 && l.b[0] > 0.35 && l.whose == Whose::Player));
        assert_eq!([l[0].tread[0], l[1].tread[0]], [HAND, HAND | RIGHT]);
        // Beside the car, or while nothing else of him moves, they leave nothing.
        let beside = |i: usize| climbs(i).map(|p| p.map(|p| [p[0], p[1] + 2.0, p[2]]));
        assert!(looks((0..20).map(beside), false).is_empty() && looks((0..20).map(|_| climbs(3)), false).is_empty());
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
            let l = looks((0..(secs * 50.0) as usize).map(climbs), false);
            assert!((4..=6).contains(&l.len()), "{secs} {l:?}");
            for side in [0.3, -0.3] {
                assert!(l.iter().filter(|l| (l.a[1] - side).abs() < 0.02).count() >= 2, "{side} {l:?}");
            }
            assert!(l.iter().all(|l| l.b[0] - l.a[0] > 0.18), "straight ahead of him");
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
            (0..n).flat_map(|i| t.look(&of(i), van, false, 0.04, 1000 + i as u64 * 40, Whose::Player)).collect::<Vec<_>>()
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
        assert!((0..50).all(|i| t.look(&stands(0.4), squats, false, 0.04, 1000 + i * 40, Whose::Others).is_empty()));
    }
}
