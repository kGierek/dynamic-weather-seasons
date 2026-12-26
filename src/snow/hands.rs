//! What people leave in the snow on a vehicle besides their footprints: a hand where they hold on to
//! it as they climb or get over it, and all of those who sit or lie there, or fell on it.

use super::{HALF_THIN, Line, Whose, high, stay};

/// A hand holds on while it hardly moves (m/s) and its body goes up or down, by so much since it began
/// to (m); one that swings beside a walker stands still for a moment, too. Its next mark is so far
/// from its last (m).
const STILL: f32 = 0.3;
const CLIMBS: f32 = 0.12;
const NEXT: f32 = 0.12;
/// Its mark goes so far on from the wrist (m), and is half as wide as this.
const HAND: f32 = 0.1;
const HALF_HAND: f32 = 0.05;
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
    at: Option<Place>,
    /// How high the hips were when it began to hold on, and where and when it left its last mark.
    since: Option<f32>,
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
        let line = |a: Place, b: Place, half: f32| Line { a: [a[0], a[1]], b: [b[0], b[1]], at: now, half, z: [high(a[2] - UNDER), high(b[2] - UNDER)], whose, pressed: false, pass: 0, tread: [0; 2] };
        let mut out = Vec::new();
        let hips = is(4);
        let body = speed(std::mem::replace(&mut self.hips, hips), hips);
        for (i, hand) in self.hands.iter_mut().enumerate() {
            let new = is(2 + i);
            let own = speed(std::mem::replace(&mut hand.at, new), new);
            let holds = there(2 + i).zip(hips).filter(|_| !fell && own.is_some_and(|v| v < STILL));
            let Some((p, h)) = holds else {
                hand.since = None;
                continue;
            };
            if (h[2] - *hand.since.get_or_insert(h[2])).abs() > CLIMBS && again(hand.left, p, NEXT, now, whose) {
                hand.left = Some(([p[0], p[1]], now));
                // The palm is before the wrist, away from him.
                let d = [p[0] - h[0], p[1] - h[1]];
                let by = HAND / d[0].hypot(d[1]).max(HAND);
                out.push(line(p, [p[0] + d[0] * by, p[1] + d[1] * by, p[2]], HALF_HAND));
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
        // Beside the car, or while nothing else of him moves, they leave nothing.
        let beside = |i: usize| climbs(i).map(|p| p.map(|p| [p[0], p[1] + 2.0, p[2]]));
        assert!(looks((0..20).map(beside), false).is_empty() && looks((0..20).map(|_| climbs(3)), false).is_empty());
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
