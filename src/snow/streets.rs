//! Where the lanes of the streets lead, as those drive who go there. The game's road network ([`super::roads`]) has for each way from one node to the
//! next how many lanes there are and where; behind a node they may be fewer or more, or lie beside where they were before it. Drivers go on there in
//! one line. So the lanes are joined into lines here, each lane with the one the game's drivers take behind the node, and a line is smoothed as a
//! whole: from one lane's middle it gets to the next one's over some 30 m. A lane that ends beside another one goes over into that and one that begins
//! comes out of it, and has the less traffic the nearer they are. Over a junction a line goes in the curve in which the game has its drivers go, and
//! those that turn off have curves of their own. How much traffic there is goes by the whole street: the nodes of junctions have little, as the game
//! makes no cars there.

use std::collections::HashMap;

use super::roads::{Kind, Network, REGION, Road, Turn};

/// The middle of a lane in short straight pieces, and at each of its points how much traffic wears it, in the game's steps (0 to 15), and which lane of the
/// street it is there, from the left: so no two beside each other are worn alike ([`super::drivers`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Lane {
    pub(super) points: Vec<[f32; 3]>,
    pub(super) worn: Vec<f32>,
    pub(super) which: Vec<f32>,
}

/// Who goes on at an angle of no more than this (its cosine) stays in the street, and where nothing else leads on up to the second. One of more than
/// the third is a turn back to the game's drivers, which nobody does who can go another way, and one of more than the last nobody at all.
const GOES_ON: f32 = 0.77;
const ROUND_A_BEND: f32 = 0.0;
const TURNS_BACK: f32 = -0.4226;
const TURNS_ROUND: f32 = -0.87;
/// Of two streets that go over a junction side by side, at no more than this angle (its cosine), each keeps its own drivers. Where one goes on is
/// the farther from it (m) the less likely: so much for each m of no more than the third.
const SIDE_BY_SIDE: f32 = 0.94;
const FARTHER: f32 = 0.02;
const FARTHEST: f32 = 20.0;
/// Over a junction the game's drivers go in one curve, from the node before to the one after. How far its ends are straight, as a part of how far they
/// are from where both lanes would meet; and of how far they are apart, if those would not.
const OVER_IT: [f32; 2] = [0.8, 0.6];
const STRAIGHT: f32 = 0.25;
/// Who turns off at a node that is no junction begins so far (m) before it, or such a part of the line to it, and is as far behind it in the other lane.
const BEND: f64 = 8.0;
const BEND_PART: f64 = 0.4;
/// Such a curve is laid out in pieces of so many m.
const PIECE: f32 = 0.75;

/// A line's points before it is smoothed are so far apart at the most (m).
const APART: f64 = 2.0;
/// A line goes over from one place beside its way to another one over about twice so many m, and round a bend over no more than this part of its radius:
/// so it cuts no corner. How narrow a bend is goes by how the way turns within so many m before and behind.
const SOFTLY: f64 = 14.0;
const IN_A_BEND: f64 = 0.3;
const TURNS_WITHIN: [f64; 2] = [8.0, 20.0];
/// How fast the traffic of one part of a street becomes that of the next (m), and one lane another one. So much more at an end of it than beside that is none of it.
const BECOMES: f64 = 8.0;
const BECOMES_THAT: f64 = 24.0;
const JUST_THERE: f32 = 2.5;

/// A street that has fewer lanes over no more than the first of these (m) than before and behind has as many there if at both ends they lie between those,
/// by more than such a part of how far these are apart: as they are only laid out about another middle. Else the others end there and begin anew behind it,
/// beside an island as a rule. And one that has more over no more than the last (m) has as many as beside it: drivers go straight on there.
const FEWER: f32 = 80.0;
const BETWEEN_THEM: f32 = 0.25;
const MORE: f32 = 20.0;

/// A lane that ends beside another one is looked for where it gets there so far back (m); it is there once it is no farther from that one than the
/// second (m). It goes on in that for the third, and its traffic is gone from so far before to so far behind that place (m).
const COMES_NEAR: f64 = 60.0;
const IS_THERE: f64 = 0.4;
const GOES_ALONG: f64 = 44.0;
const GOES_OVER: [f64; 2] = [-22.0, 14.0];
/// One that ends otherwise, or begins, does so over so many m.
const ENDS: f64 = 12.0;
/// Where a lane begins that has more traffic than what leads there it gets busier by so much with each m. It begins on another one that is no farther from it than this, and no more
/// above or below it than that (m).
const BUSIER: f32 = 0.6;
const TOUCHES: [f32; 2] = [0.4, 1.5];
/// Over so many m at first who turns off wears the snow as all did in his lane.
const PARTS: f32 = 6.0;
/// How the wear goes with the traffic that is there: half as many drivers wear a lane as a road does whose traffic to this power is half as much. But
/// for who turns off the wear on the junction gets no less than this part of what it is before.
const LESS: f32 = 1.7;
const STAY: f32 = 0.85;

/// Where a line turns by more than this from one piece to the next (rad) each is laid out in finer ones.
const FINER: f64 = 0.05;
/// Points that are no farther than the first of these (m) beside the straight line between two others are left out, and no piece is longer than the
/// second. Places are told in steps of the third: so they are the same whenever they are found out.
const BESIDE: f64 = 0.02;
const LONGEST: f64 = 9.0;
const STEPS: f64 = 128.0;

/// A way from one node to the next, as it counts here.
struct Way<'a> {
    road: &'a Road,
    long: f32,
    /// Which way it leads. One to a junction leads as the one before it does, and one from it as the next: the node of a junction lies anywhere on it.
    way: [f32; 2],
    /// Whoever comes this way can only turn back behind it.
    back: bool,
    /// How many lanes it has, how far right of the way the first one's middle is, and how far the next one from that (m).
    lanes: usize,
    first: f32,
    width: f32,
    busy: f32,
    /// The way the street comes from and the one it goes on in.
    street: [Option<usize>; 2],
}

impl<'a> Way<'a> {
    fn of(road: &'a Road) -> Way<'a> {
        let mut w = Way { road, long: road.long(), way: road.way(), back: false, lanes: 0, first: 0.0, width: 0.0, busy: 0.0, street: [None; 2] };
        w.has(usize::from(road.lanes), road.width);
        w
    }

    /// It has so many lanes, each so wide: as the game puts them ([`Road::middles`]).
    fn has(&mut self, lanes: usize, width: f32) {
        self.first = match self.road {
            Road { single: true, .. } => 0.0,
            Road { back: 0, .. } => (1.0 - lanes as f32) * 0.5 * width,
            r => (width + r.median) * 0.5,
        };
        (self.lanes, self.width) = (lanes, width);
    }

    /// The place of a lane so far on.
    fn on(&self, lane: usize, along: f32) -> [f32; 3] {
        let ([x, y], right, r) = (self.way, self.first + lane as f32 * self.width, self.road);
        let on = |k: usize| r.from[k] + (r.to[k] - r.from[k]) * along / self.long;
        [on(0) + y * right, on(1) - x * right, on(2)]
    }

    /// From where on and up to where drivers keep to its lanes (m from its first node): at a junction from the node before it on to that after it they
    /// do not.
    fn kept(&self) -> [f32; 2] {
        match self.road.crossing {
            [false, false] => [0.0, self.long],
            [true, false] => [self.long; 2],
            [false, true] => [0.0; 2],
            [true, true] => [self.long * 0.5; 2],
        }
    }

    /// How many drivers go that way, against others.
    fn counts(&self) -> f32 {
        self.lanes as f32 * self.busy
    }
}

/// How far ahead the second way leads in the first one's direction, and how far to its right.
fn turn(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] * b[0] + a[1] * b[1], a[1] * b[0] - a[0] * b[1]]
}

/// The ways that lead to a node, and away from it.
type Node = [Vec<usize>; 2];

/// The lanes of these roads.
pub(super) fn lanes(net: &Network) -> Vec<Lane> {
    let has = |r: &&Road| r.lanes > 0 && !r.closed && (1.0..REGION).contains(&r.long());
    let mut roads: Vec<&Road> = net.roads.iter().filter(has).collect();
    // (The order in which the regions are read is another one each time.)
    roads.sort_by_key(|r| r.ends);
    // Who goes there and who comes back drive in the same place on a single track: that counts once.
    let there: std::collections::HashSet<[u32; 2]> = roads.iter().filter(|r| r.single).map(|r| r.ends).collect();
    roads.retain(|r| !(r.single && r.ends[0] > r.ends[1] && there.contains(&[r.ends[1], r.ends[0]])));
    let mut ways: Vec<Way> = roads.into_iter().map(Way::of).collect();
    let mut nodes: HashMap<u32, Node> = HashMap::new();
    for (i, w) in ways.iter().enumerate() {
        nodes.entry(w.road.ends[1]).or_default()[0].push(i);
        nodes.entry(w.road.ends[0]).or_default()[1].push(i);
    }
    let mut nodes: Vec<(u32, Node)> = nodes.into_iter().collect();
    nodes.sort_by_key(|(n, _)| *n);
    over_junctions(&mut ways, &nodes);
    nodes.iter().for_each(|(_, n)| goes_on(&mut ways, n));
    for street in streets(&ways) {
        busy(&street, &mut ways);
        even(&street, &mut ways);
    }
    Lines::of(&ways, &nodes, &net.turns).lanes()
}

/// The ways to junctions and from them lead as the only one before them, or behind, if there is just one ([`Way::way`]).
fn over_junctions(ways: &mut [Way], nodes: &[(u32, Node)]) {
    let of: HashMap<u32, &Node> = nodes.iter().map(|(n, its)| (*n, its)).collect();
    let mut leads_as = Vec::new();
    for (i, w) in ways.iter().enumerate() {
        let (is, [from, to]) = (w.road.kinds, w.road.ends);
        let (at, over, side) = match is {
            [a, Kind::Junction] if a != Kind::Junction => (from, to, 0),
            [Kind::Junction, b] if b != Kind::Junction => (to, from, 1),
            _ => continue,
        };
        // Who comes to that node or leaves it, but not from the junction or to it; and whether it has no more than these two ways.
        let [ins, outs] = of[&at];
        let others = |k: usize| ways[k].road.ends.into_iter().filter(move |n| *n != at && *n != over);
        let its: std::collections::BTreeSet<u32> = ins.iter().chain(outs).flat_map(|k| others(*k)).collect();
        let next = [ins, outs][side].iter().find(|k| ways[**k].road.ends[side] != over);
        if let Some(next) = next.filter(|_| its.len() == 1) {
            leads_as.push((i, ways[*next].road.way()));
        }
    }
    leads_as.into_iter().for_each(|(i, way)| ways[i].way = way);
    for (_, [ins, outs]) in nodes {
        for a in ins {
            let ahead = |b: &usize| ways[*a].road.ends[0] != ways[*b].road.ends[1] && turn(ways[*a].way, ways[*b].way)[0] >= TURNS_BACK;
            ways[*a].back = !outs.iter().any(ahead);
        }
    }
}

/// Whether one can drive over a node from one way into another one, without turning round there.
fn leads(ways: &[Way], a: usize, b: usize) -> bool {
    let most = if ways[a].back { TURNS_ROUND } else { TURNS_BACK };
    ways[a].road.ends[0] != ways[b].road.ends[1] && turn(ways[a].way, ways[b].way)[0] > most
}

/// How far beside the one the other goes on (m), where both lead the same way about.
fn beside(a: &Way, b: &Way) -> f32 {
    let (p, q) = (a.road.from, b.road.to);
    turn([q[0] - p[0], q[1] - p[1]], a.way)[1].abs()
}

/// Which way of a node a street goes on in: that which leads straight on the most, with as many lanes and as much traffic.
fn goes_on(ways: &mut [Way], [ins, outs]: &Node) {
    let part = |a: f32, b: f32| a.min(b) / a.max(b).max(0.1);
    let all: Vec<(usize, usize)> = ins.iter().flat_map(|a| outs.iter().map(move |b| (*a, *b))).filter(|(a, b)| leads(ways, *a, *b)).collect();
    let only = |(a, b): (usize, usize)| all.iter().filter(|o| o.0 == a || o.1 == b).count() == 1;
    let mut pairs: Vec<(f32, usize, usize)> = Vec::new();
    for &(a, b) in &all {
        let (from, to) = (&ways[a], &ways[b]);
        let ahead = turn(from.way, to.way)[0];
        if ahead >= if only((a, b)) { ROUND_A_BEND } else { GOES_ON } {
            let traffic = [from, to].map(|w| f32::from(w.road.busy[0].max(w.road.busy[1])));
            let off = if from.road.kinds[1] == Kind::Junction { FARTHER * beside(from, to).min(FARTHEST) } else { 0.0 };
            pairs.push((ahead + 0.1 * part(from.lanes as f32, to.lanes as f32) + 0.1 * part(traffic[0], traffic[1]) - off, a, b));
        }
    }
    pairs.sort_by(|a, b| b.0.total_cmp(&a.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    for (_, a, b) in pairs {
        if ways[a].street[1].is_none() && ways[b].street[0].is_none() {
            (ways[a].street[1], ways[b].street[0]) = (Some(b), Some(a));
        }
    }
}

/// The ways of each street, from its first one to its last.
fn streets(ways: &[Way]) -> Vec<Vec<usize>> {
    let mut seen = vec![false; ways.len()];
    let mut all = Vec::new();
    // Those that begin somewhere, and then those that go round.
    for from in (0..ways.len()).filter(|i| ways[*i].street[0].is_none()).chain(0..ways.len()) {
        let (mut street, mut at) = (Vec::new(), Some(from));
        while let Some(i) = at.filter(|i| !seen[*i]) {
            seen[i] = true;
            street.push(i);
            at = ways[i].street[1];
        }
        if !street.is_empty() {
            all.push(street);
        }
    }
    all
}

/// How much traffic the ways of a street have: as their nodes say, but for those of junctions, where it is as before and behind; and none has more or
/// less than both beside it.
fn busy(street: &[usize], ways: &mut [Way]) {
    let says = |i: &usize| {
        let r = ways[*i].road;
        let its: Vec<f32> = (0..2).filter(|k| !r.junction[*k]).map(|k| f32::from(r.busy[k])).collect();
        (!its.is_empty()).then(|| its.iter().sum::<f32>() / its.len() as f32)
    };
    // Where the middle of each that says something is on the street, and what it says.
    let (mut far, mut mids, mut known) = (0.0, Vec::new(), Vec::new());
    for i in street {
        mids.push(far + ways[*i].long * 0.5);
        far += ways[*i].long;
        known.extend(says(i).map(|b| (mids[mids.len() - 1], b)));
    }
    let raw = known.clone();
    for (k, w) in raw.windows(3).enumerate() {
        let mut of = [w[0].1, w[1].1, w[2].1];
        of.sort_by(f32::total_cmp);
        known[k + 1].1 = of[1];
    }
    // The first and the last have but one beside them, which counts if it says much less.
    if let [first, second, .., before, last] = &mut known[..] {
        for (end, beside) in [(first, second), (last, before)] {
            if end.1 > beside.1 + JUST_THERE {
                end.1 = beside.1;
            }
        }
    }
    let most = street.iter().flat_map(|i| ways[*i].road.busy).max().unwrap_or(0);
    for (i, mid) in street.iter().zip(mids) {
        let after = known.partition_point(|k| k.0 < mid);
        ways[*i].busy = match (after.checked_sub(1).map(|k| known[k]), known.get(after)) {
            (Some(a), Some(b)) => a.1 + (b.1 - a.1) * (mid - a.0) / (b.0 - a.0).max(0.01),
            (Some(k), None) | (None, Some(&k)) => k.1,
            _ => f32::from(most),
        };
    }
}

/// How far the lanes of one way lie from those of the next one, as a part of how far these are apart: none if each of those that go on does so in a line. A
/// street's middle goes over from one place to the other on either of the two ways, so they are looked at from its ends on, as `before` and `behind` lead.
fn between_them(a: &Way, b: &Way, before: [f32; 2], behind: [f32; 2]) -> f32 {
    let ahead = [before[0] + behind[0], before[1] + behind[1]];
    let ahead = ahead.map(|v| v / ahead[0].hypot(ahead[1]).max(0.01));
    let (p, q) = (a.road.from, b.road.to);
    let right = turn(ahead, [q[0] - p[0], q[1] - p[1]])[1] + b.first - a.first;
    let by = right / a.width.max(b.width).max(0.1);
    (by - by.round()).abs()
}

/// A street with fewer lanes for a short way, or with more, has as many there as beside that.
fn even(street: &[usize], ways: &mut [Way]) {
    loop {
        // The parts with as many lanes each, and how long they are.
        let mut parts: Vec<(std::ops::Range<usize>, f32)> = Vec::new();
        for (k, i) in street.iter().enumerate() {
            match parts.last_mut() {
                Some((r, long)) if ways[street[r.start]].lanes == ways[*i].lanes => (r.end, *long) = (k + 1, *long + ways[*i].long),
                _ => parts.push((k..k + 1, ways[*i].long)),
            }
        }
        let of = |p: usize| (ways[street[parts[p].0.start]].lanes, ways[street[parts[p].0.start]].width);
        // Whether the lanes on both sides of this place on the street lie beside each other's.
        let is_between = |k: usize| {
            let (a, b) = (&ways[street[k - 1]], &ways[street[k]]);
            let way = |i: Option<usize>, or: &Way| i.and_then(|i| street.get(i)).map_or(or.way, |w| ways[*w].way);
            between_them(a, b, way(k.checked_sub(2), a), way(Some(k + 1), b)) > BETWEEN_THEM
        };
        let as_many = |p: usize| {
            let (long, n) = (parts[p].1, of(p).0);
            let beside: Vec<(usize, f32)> = [p.checked_sub(1), Some(p + 1).filter(|q| *q < parts.len())].into_iter().flatten().map(of).collect();
            let (least, most) = (beside.iter().min_by_key(|b| b.0)?, beside.iter().max_by_key(|b| b.0)?);
            match beside.len() {
                2 if n < least.0 && long <= FEWER && is_between(parts[p].0.start) && is_between(parts[p].0.end) => Some(*least),
                2 if n > most.0 && long <= MORE => Some(*most),
                1 if long <= MORE => Some(*least),
                _ => None,
            }
        };
        let Some((p, to)) = (0..parts.len()).filter_map(|p| Some((p, as_many(p)?))).min_by(|a, b| parts[a.0].1.total_cmp(&parts[b.0].1)) else { return };
        for k in parts[p].0.clone() {
            ways[street[k]].has(to.0, to.1);
        }
    }
}

/// So many lanes farther right than in the first way is where the game's drivers are in the second one.
fn shifted(ways: &[Way], [ins, outs]: &Node, a: usize, b: usize) -> i32 {
    let (from, to) = (&ways[a], &ways[b]);
    let (n, m) = (from.lanes as i32, to.lanes as i32);
    let side = turn(from.way, to.way)[1];
    match from.road.kinds[1] {
        _ if n == m => 0,
        // The lanes of all that join lie beside each other, and so do those they fork into.
        Kind::Joins => ins.iter().filter(|e| **e != a && leads(ways, **e, b) && turn(ways[**e].way, to.way)[1] < side).map(|e| ways[*e].lanes as i32).sum(),
        Kind::Forks => -outs.iter().filter(|e| **e != b && leads(ways, a, **e) && turn(from.way, ways[**e].way)[1] < side).map(|e| ways[*e].lanes as i32).sum::<i32>(),
        // The lanes on that side of the street are those of a way that joins it there or leaves it.
        _ if from.street[1] != Some(b) => if side > 0.0 { m - n } else { 0 },
        // Some lanes only turn off there, or begin there: the others go on straight ahead.
        Kind::Junction => {
            let off = |by: i32| {
                let (l, k) = ((-by).max(0), by.max(0));
                let (p, q) = (from.on(l as usize, 0.0), to.on(k as usize, to.long));
                turn([q[0] - p[0], q[1] - p[1]], from.way)[1].abs()
            };
            let all = (0..=(n - m).abs()).map(|i| i * (m - n).signum());
            // (In a bend that cannot be told: there the first lane goes on in the first one.)
            all.min_by(|a, b| off(*a).total_cmp(&off(*b))).filter(|_| turn(from.way, to.way)[0] > SIDE_BY_SIDE).unwrap_or(0)
        }
        Kind::Plain if (n - m).abs() == 2 => (m - n) / 2,
        // Whether the middle of all lanes goes to the left or to the right: there one more is, or one less.
        Kind::Plain => {
            let mid = |w: &Way| w.first + (w.lanes as f32 - 1.0) * 0.5 * w.width;
            let (p, q) = (from.road.from, to.road.from);
            let off = [0, 1].map(|i| q[i] - p[i] + [to.way[1], -to.way[0]][i] * mid(to) - [from.way[1], -from.way[0]][i] * mid(from));
            let by = turn(off.map(|v| v / off[0].hypot(off[1]).max(0.01)), to.way)[1];
            if by.abs() < 0.01 { 0 } else if n < m { i32::from(by > 0.0) } else { -i32::from(by < 0.0) }
        }
    }
}

/// A point of a line before it is smoothed: where, how far on in the line (m), which way it goes there, how much traffic there is, and which lane it is.
#[derive(Clone, Copy, Debug)]
struct Point {
    at: [f64; 3],
    far: f64,
    way: [f64; 2],
    busy: f32,
    which: f32,
}

/// Lanes that follow each other.
#[derive(Default)]
struct Line {
    /// Each way with the lane there, and how far on in the line that is kept to, from where to where (m).
    lanes: Vec<(usize, usize)>,
    kept: Vec<[f64; 2]>,
    points: Vec<Point>,
    /// Where its first point and its last one are (m), before anything is cut off or added at its ends.
    whole: [f64; 2],
}

/// Where a line is so far on, and which way it goes there. Beyond its ends it goes straight on.
fn place_on(p: &[Point], far: f64) -> ([f64; 3], [f64; 2]) {
    if p.len() < 2 {
        return p.first().map_or(([0.0; 3], [1.0, 0.0]), |p| ([0, 1, 2].map(|k| p.at[k] + p.way.get(k).map_or(0.0, |w| w * (far - p.far))), p.way));
    }
    let i = p.partition_point(|p| p.far < far).clamp(1, p.len() - 1);
    let (a, b) = (&p[i - 1], &p[i]);
    let t = (far - a.far) / (b.far - a.far).max(1e-6);
    let by = [0, 1].map(|k| b.at[k] - a.at[k]);
    let long = by[0].hypot(by[1]).max(1e-6);
    ([0, 1, 2].map(|k| a.at[k] + (b.at[k] - a.at[k]) * t), by.map(|v| v / long))
}

impl Line {
    /// Where it is so far on, and which way it goes there.
    fn at(&self, far: f64) -> ([f64; 3], [f64; 2]) {
        place_on(&self.points, far)
    }

    /// How far on the place of it is that is nearest, of those from here to there, and how far right of it this is.
    fn beside(&self, p: [f64; 3], [from, to]: [f64; 2]) -> Option<[f64; 2]> {
        let mut nearest = (f64::MAX, None);
        let first = self.points.partition_point(|p| p.far < from).saturating_sub(1);
        for w in self.points[first..].windows(2).take_while(|w| w[0].far < to) {
            let by = [0, 1].map(|k| w[1].at[k] - w[0].at[k]);
            let d = [0, 1].map(|k| p[k] - w[0].at[k]);
            let long = by[0].hypot(by[1]).max(1e-6);
            let t = ((d[0] * by[0] + d[1] * by[1]) / (long * long)).clamp(0.0, 1.0);
            let off = (d[0] - by[0] * t).hypot(d[1] - by[1] * t);
            if off < nearest.0 {
                let right = (d[0] * by[1] - d[1] * by[0]) / long;
                nearest = (off, Some([w[0].far + (w[1].far - w[0].far) * t, right]));
            }
        }
        nearest.1
    }

    /// The same looked at from its end.
    fn turned(points: &[Point]) -> Vec<Point> {
        points.iter().rev().map(|p| Point { far: -p.far, way: p.way.map(|v| -v), ..*p }).collect()
    }
}

/// The curve in which the game's drivers go over a junction from a place on one lane to one on another, with the ways both go there: its corners.
fn curve(a: [f64; 3], way_a: [f64; 2], b: [f64; 3], way_b: [f64; 2]) -> [[f64; 3]; 4] {
    let by = [b[0] - a[0], b[1] - a[1]];
    let long = by[0].hypot(by[1]);
    // How far on both would meet.
    let turn = way_a[0] * way_b[1] - way_a[1] * way_b[0];
    let meets = [(by[0] * way_b[1] - by[1] * way_b[0]) / turn, (by[0] * way_a[1] - by[1] * way_a[0]) / -turn];
    let bends = turn.abs() > 0.07 && meets.iter().all(|m| (0.0..long * 2.0).contains(m));
    let [from, to] = if bends { [meets[0] * f64::from(OVER_IT[0]), meets[1] * f64::from(OVER_IT[1])] } else { [long * f64::from(STRAIGHT); 2] };
    let high = |t: f64| a[2] + (b[2] - a[2]) * t;
    [a, [a[0] + way_a[0] * from, a[1] + way_a[1] * from, high(1.0 / 3.0)], [b[0] - way_b[0] * to, b[1] - way_b[1] * to, high(2.0 / 3.0)], b]
}

/// The place such a part of the way along it.
fn on_curve(c: &[[f64; 3]; 4], t: f64) -> [f64; 3] {
    let u = 1.0 - t;
    let part = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    [0, 1, 2].map(|k| (0..4).map(|p| c[p][k] * part[p]).sum())
}

fn long(c: &[[f64; 3]; 4]) -> f64 {
    (0..16).map(|i| [on_curve(c, f64::from(i) / 16.0), on_curve(c, f64::from(i + 1) / 16.0)]).map(|[a, b]| (b[0] - a[0]).hypot(b[1] - a[1])).sum()
}

/// One that turns off at a node: from a lane into another one, and how much traffic does.
struct Off {
    from: (usize, usize),
    to: (usize, usize),
    busy: f32,
}

/// All lines, and what turns off them.
struct Lines<'a> {
    ways: &'a [Way<'a>],
    lines: Vec<Line>,
    /// In which line each lane is, and as which one there.
    of: HashMap<(usize, usize), (usize, usize)>,
    /// The lanes that end beside another one, and those that begin there: which that is.
    beside: [HashMap<(usize, usize), (usize, usize)>; 2],
    offs: Vec<Off>,
}

impl<'a> Lines<'a> {
    fn of(ways: &'a [Way<'a>], nodes: &[(u32, Node)], turns: &HashMap<u32, Vec<Turn>>) -> Lines<'a> {
        let mut to = Lines { ways, lines: Vec::new(), of: HashMap::new(), beside: Default::default(), offs: Vec::new() };
        // Which lane each goes on in, and which it comes from.
        let mut joined: [HashMap<(usize, usize), (usize, usize)>; 2] = Default::default();
        for (id, node) in nodes {
            to.over(node, turns.get(id).map(Vec::as_slice), &mut joined);
        }
        let [next, before] = joined;
        let all: Vec<(usize, usize)> = (0..ways.len()).flat_map(|w| (0..ways[w].lanes).map(move |l| (w, l))).collect();
        for &from in all.iter().filter(|l| !before.contains_key(l)).chain(&all) {
            let (mut line, mut at) = (Line::default(), Some(from));
            while let Some(l) = at.filter(|l| !to.of.contains_key(l)) {
                to.of.insert(l, (to.lines.len(), line.lanes.len()));
                line.lanes.push(l);
                at = next.get(&l).copied();
            }
            if !line.lanes.is_empty() {
                to.lines.push(line);
            }
        }
        to
    }

    /// What goes on in what at a node.
    fn over(&mut self, node: &Node, turns: Option<&[Turn]>, [next, before]: &mut [HashMap<(usize, usize), (usize, usize)>; 2]) {
        let (ways, [ins, outs]) = (self.ways, node);
        let ahead = |a: usize, b: usize| turn(ways[a].way, ways[b].way)[0];
        let is_junction = ins.first().is_some_and(|a| ways[*a].road.kinds[1] == Kind::Junction);
        // The lanes the game's table has from one into another one. It knows nothing of ways that count with other lanes here.
        let told = |a: usize, b: usize| -> Option<Vec<(usize, usize)>> {
            let as_it_is = |w: &Way| w.lanes == usize::from(w.road.lanes);
            let of = turns.filter(|_| as_it_is(&ways[a]) && as_it_is(&ways[b]))?;
            let ends = [ways[a].road.ends[0], ways[b].road.ends[1]];
            let its = of.iter().filter(|t| [t.from.0, t.to.0] == ends && usize::from(t.from.1) < ways[a].lanes && usize::from(t.to.1) < ways[b].lanes);
            Some(its.map(|t| (usize::from(t.from.1), usize::from(t.to.1))).collect())
        };
        // Those that go straight on, the street itself first.
        let mut pairs: Vec<(usize, usize)> = ins.iter().flat_map(|a| outs.iter().map(move |b| (*a, *b))).filter(|(a, b)| leads(ways, *a, *b)).collect();
        let is_street = |(a, b): (usize, usize)| ways[a].street[1] == Some(b);
        let goes_on = |(a, b): (usize, usize)| is_street((a, b)) || !is_junction && ahead(a, b) >= GOES_ON;
        pairs.sort_by(|x, y| is_street(*y).cmp(&is_street(*x)).then(ahead(y.0, y.1).total_cmp(&ahead(x.0, x.1))).then(x.cmp(y)));
        for &(a, b) in pairs.iter().filter(|p| goes_on(**p)) {
            let by = shifted(ways, node, a, b);
            let its = told(a, b).unwrap_or_else(|| (0..ways[a].lanes).filter_map(|l| Some((l, usize::try_from(l as i32 + by).ok()?))).filter(|l| l.1 < ways[b].lanes).collect());
            for (l, k) in its {
                if !next.contains_key(&(a, l)) && !before.contains_key(&(b, k)) {
                    next.insert((a, l), (b, k));
                    before.insert((b, k), (a, l));
                }
            }
        }
        // What is left of them ends or begins beside the one that would be its; but where the game's table has no way it turns off.
        for (side, all) in [ins, outs].into_iter().enumerate() {
            let joined = if side == 0 { &*next } else { &*before };
            for (w, l) in all.iter().flat_map(|w| (0..ways[*w].lanes).map(move |l| (*w, l))).filter(|l| !joined.contains_key(l)) {
                let its = |p: &&(usize, usize)| [p.0, p.1][side] == w && goes_on(**p) && told(p.0, p.1).is_none();
                if let Some(&(a, b)) = pairs.iter().find(its) {
                    let (o, by) = if side == 0 { (b, shifted(ways, node, a, b)) } else { (a, -shifted(ways, node, a, b)) };
                    self.beside[side].insert((w, l), (o, (l as i32 + by).clamp(0, ways[o].lanes as i32 - 1) as usize));
                }
            }
        }
        // Who turns off: each of the ways that lead on has as many of the drivers as it has lanes and traffic. But nobody changes over from one street
        // to another one that goes over the junction beside it.
        let changes = |(a, b): (usize, usize)| is_junction && ways[a].street[1].is_some() && ways[b].street[0].is_some() && ahead(a, b) > SIDE_BY_SIDE;
        for &(a, b) in pairs.iter().filter(|p| !goes_on(**p) && !changes(**p)) {
            let all: f32 = outs.iter().filter(|o| leads(ways, a, **o)).map(|o| ways[*o].counts()).sum();
            let last = [ways[a].lanes - 1, ways[b].lanes - 1];
            let told_all = told(a, b);
            // By the table each lane leads to some of them only; else they go from the lane on that side into the one on that side.
            let part = |l: usize, its: &[(usize, usize)]| if told_all.is_some() {
                let to: f32 = outs.iter().filter(|o| leads(ways, a, **o) && told(a, **o).is_some_and(|t| t.iter().any(|t| t.0 == l))).map(|o| ways[*o].counts()).sum();
                ways[b].counts() / to.max(0.01) / its.iter().filter(|t| t.0 == l).count().max(1) as f32
            } else {
                ways[b].counts() / all.max(0.01) * ways[a].lanes as f32
            };
            let its = told_all.clone().unwrap_or_else(|| vec![if turn(ways[a].way, ways[b].way)[1] < 0.0 { (0, 0) } else { (last[0], last[1]) }]);
            for &(l, k) in &its {
                let busy = (ways[a].busy * part(l, &its).min(1.0).powf(1.0 / LESS)).min(ways[b].busy);
                self.offs.push(Off { from: (a, l), to: (b, k), busy });
            }
        }
    }

    /// The points of a line as its lanes lie, over junctions in curves. `stay`: see [`Lines::stay`].
    fn points(&self, line: &mut Line, stay: &HashMap<(usize, usize), f32>) {
        let mut far = 0.0f64;
        let two = |v: [f32; 2]| v.map(f64::from);
        let three = |v: [f32; 3]| v.map(f64::from);
        // How far a lane behind a node lies beside where the one before ends: half of that way is gone on each side of it. But a street's own lanes
        // are where they are, also if others go on in them or come from them.
        let beside = |k: usize| -> [[f64; 2]; 2] {
            let (Some(&(a, l)), Some(&(b, m))) = (line.lanes.get(k), line.lanes.get(k + 1)) else { return [[0.0; 2]; 2] };
            if self.ways[a].road.crossing[1] {
                return [[0.0; 2]; 2];
            }
            let (p, q) = (three(self.ways[a].on(l, self.ways[a].long)), three(self.ways[b].on(m, 0.0)));
            let part = match (self.ways[a].street[1] == Some(b), self.ways[b].street[0].is_some()) {
                (true, _) => 0.5,
                (_, true) => 1.0,
                _ => 0.0,
            };
            [part, part - 1.0].map(|part| [0, 1].map(|c| (q[c] - p[c]) * part))
        };
        for (k, &(w, l)) in line.lanes.iter().enumerate() {
            let way = &self.ways[w];
            let [from, to] = way.kept();
            if let Some(&(v, m)) = k.checked_sub(1).and_then(|k| line.lanes.get(k)).filter(|p| self.ways[p.0].road.crossing[1]) {
                let last = &self.ways[v];
                let c = curve(three(last.on(m, last.kept()[1])), two(last.way), three(way.on(l, from)), two(way.way));
                let (all, busy) = (long(&c), last.busy.min(way.busy) * stay.get(&(v, m)).copied().unwrap_or(1.0));
                let n = (all / APART).ceil().max(1.0) as usize;
                for i in 0..n {
                    let t = (i as f64 + 0.5) / n as f64;
                    let [a, b] = [-0.01, 0.01].map(|by| on_curve(&c, t + by));
                    let by = [b[0] - a[0], b[1] - a[1]];
                    let long = by[0].hypot(by[1]).max(1e-9);
                    line.points.push(Point { at: on_curve(&c, t), far: far + all * t, way: by.map(|v| v / long), busy, which: l as f32 });
                }
                far += all;
            }
            let long = f64::from(to - from);
            line.kept.push([far, far + long]);
            let n = (long / APART).ceil().max(1.0) as usize;
            let by = [k.checked_sub(1).map_or([0.0; 2], |k| beside(k)[1]), beside(k)[0]];
            for i in 0..n {
                let t = (i as f64 + 0.5) / n as f64;
                let mut at = three(way.on(l, from + (to - from) * t as f32));
                (0..2).for_each(|c| at[c] += by[0][c] * (1.0 - t) + by[1][c] * t);
                line.points.push(Point { at, far: far + long * t, way: two(way.way), busy: way.busy, which: l as f32 });
            }
            far += long;
        }
    }

    /// How much less the wear is where these lanes end, as so many of who is on them turn off.
    fn stay(&self) -> HashMap<(usize, usize), f32> {
        let mut all: HashMap<(usize, usize), f32> = HashMap::new();
        for o in &self.offs {
            *all.entry(o.from).or_insert(1.0) -= (o.busy / self.ways[o.from.0].busy.max(0.1)).powf(LESS);
        }
        all.into_iter().map(|(lane, part)| (lane, part.clamp(0.0, 1.0).powf(1.0 / LESS).max(STAY))).collect()
    }

    fn lanes(mut self) -> Vec<Lane> {
        let (mut lines, stay) = (std::mem::take(&mut self.lines), self.stay());
        lines.iter_mut().for_each(|l| {
            self.points(l, &stay);
            l.whole = l.points.first().zip(l.points.last()).map_or([0.0; 2], |(a, b)| [a.far, b.far]);
        });
        let raw: Vec<Vec<Point>> = lines.iter_mut().map(|l| { let to = smoothed(&l.points); std::mem::replace(&mut l.points, to) }).collect();
        // Those that end beside another one, or begin there, go over into it as that is by then.
        let (mut joined, mut offs) = (Vec::new(), std::mem::take(&mut self.offs));
        offs.retain(|o| o.busy >= 0.5);
        for (n, (line, mut points)) in lines.iter().zip(raw).enumerate() {
            let ends = [line.lanes[line.lanes.len() - 1], line.lanes[0]];
            let its = [0, 1].map(|side| self.beside[side].get(&ends[side]).map(|l| self.of[l]).filter(|l| l.0 != n));
            // Of what turns off there the most: down to that the traffic goes.
            let rest = [0, 1].map(|side| offs.iter().filter(|o| [o.from, o.to][side] == ends[side]).map(|o| o.busy).fold(0.0, f32::max));
            for (side, its) in its.iter().enumerate() {
                if side == 1 {
                    points = Line::turned(&points);
                }
                match its {
                    Some((t, k)) => goes_over(&mut points, &lines[*t], *k, side == 1),
                    None => {
                        // All who turn off there have done so a bit before the node, or come from there a bit behind it.
                        let by = if rest[side] > 0.0 { self.bends(line, ends[side], side) } else { 0.0 };
                        ends_at(&mut points, [line.kept[line.kept.len() - 1][1], -line.kept[0][0]][side] - by);
                        ends_there(&mut points, rest[side]);
                    }
                }
                if side == 1 {
                    points = Line::turned(&points);
                }
            }
            joined.push(points);
        }
        let mut all: Vec<Lane> = Vec::new();
        for (line, points) in lines.iter_mut().zip(joined) {
            line.points = smoothed(&points);
            all.extend(told(&line.points));
        }
        for o in &offs {
            all.extend(self.off(&lines, o));
        }
        gets_busy(&mut all);
        all
    }

    /// So far (m) before the end of a lane who turns off there begins to, and so far behind its beginning (`side` 1) he has done so: but over a
    /// junction, that is from node to node. `line`: what the lane is in.
    fn bends(&self, line: &Line, lane: (usize, usize), side: usize) -> f64 {
        if self.ways[lane.0].road.crossing[1 - side] {
            return 0.0;
        }
        let at = line.kept[self.of[&lane].1][1 - side];
        let long = if side == 0 { at - line.whole[0] } else { line.whole[1] - at };
        BEND.min(long * BEND_PART).max(0.0)
    }

    /// The curve of one that turns off.
    fn off(&self, lines: &[Line], o: &Off) -> Option<Lane> {
        let of = |lane: (usize, usize), side: usize| {
            let (n, k) = self.of[&lane];
            let (kept, by) = (lines[n].kept[k][1 - side], self.bends(&lines[n], lane, side));
            lines[n].at(if side == 0 { kept - by } else { kept + by })
        };
        let ((a, way_a), (b, way_b)) = (of(o.from, 0), of(o.to, 1));
        let c = curve(a, way_a, b, way_b);
        let long = long(&c) as f32;
        let n = (long / PIECE).ceil().clamp(1.0, 200.0) as usize;
        let had = self.ways[o.from.0].busy;
        let at = |i: usize| {
            let t = i as f32 / n as f32;
            (on_curve(&c, f64::from(t)).map(rounded), had + (o.busy - had) * (t * long / PARTS).min(1.0))
        };
        let (points, worn) = (0..=n).map(at).unzip();
        let which = (0..=n).map(|i| o.from.1 as f32 + (o.to.1 as f32 - o.from.1 as f32) * i as f32 / n as f32).collect();
        (long > 0.5).then_some(Lane { points, worn, which })
    }
}

/// Has a line that ends beside another one, as one that is there from its lane `k` on, go over into that: from where it gets there on it is as that one.
/// `back`: both are looked at from their ends, as this one begins there.
fn goes_over(points: &mut Vec<Point>, other: &Line, k: usize, back: bool) {
    let Some(last) = points.last().map(|p| p.far) else { return };
    // The place in the other line where the node is.
    let node = if back { other.kept[k][1] } else { other.kept[k][0] };
    let about = [node - COMES_NEAR * 1.5, node + COMES_NEAR * 1.5];
    let on = |p: &Point| other.beside(p.at, about);
    // On which side of it this one is, and from where on not any more. Farther back both may have been one lane: that counts only once they have parted.
    let (mut side, mut there) = (0.0, None);
    for (i, p) in points.iter().enumerate().skip(points.partition_point(|p| p.far < last - COMES_NEAR)) {
        let Some([_, off]) = on(p) else { continue };
        if side != 0.0 && there.is_none() && off * side < IS_THERE {
            there = Some(i);
        } else if off.abs() > IS_THERE * 2.0 && off * side >= 0.0 {
            (side, there) = (off.signum(), None);
        }
    }
    if let Some(i) = there {
        points.truncate(i);
    }
    let Some(end) = points.last().copied() else { return };
    let from = on(&end).map_or(node, |o| o[0]);
    let ahead = if back { -1.0 } else { 1.0 };
    for i in 1..=(GOES_ALONG / APART) as usize {
        // (A little farther on: it does not turn at once.)
        let by = i as f64 * APART + 2.0;
        let far = from + by * ahead;
        if other.points.first().is_none_or(|p| far < p.far) || other.points.last().is_none_or(|p| far > p.far) {
            break;
        }
        let (at, way) = other.at(far);
        points.push(Point { at, far: end.far + by, way: way.map(|v| v * ahead), ..end });
    }
    for p in points.iter_mut() {
        let t = ((p.far - end.far - GOES_OVER[0]) / (GOES_OVER[1] - GOES_OVER[0])).clamp(0.0, 1.0);
        p.busy *= (1.0 - t * t * (3.0 - 2.0 * t)) as f32;
    }
}

/// Has a line end just so far on. (Its points are the middles of its pieces.)
fn ends_at(points: &mut Vec<Point>, end: f64) {
    let Some(last) = points.iter().rev().find(|p| p.far < end).or(points.first()).copied() else { return };
    let (at, way) = place_on(points, end);
    points.retain(|p| p.far < end);
    points.push(Point { at, far: end, way, ..last });
}

/// Has a line's traffic go down to so much where it ends.
fn ends_there(points: &mut [Point], rest: f32) {
    let Some(last) = points.last().map(|p| p.far) else { return };
    for p in points {
        let t = ((last - p.far) / ENDS).clamp(0.0, 1.0) as f32;
        p.busy = p.busy.min(rest.min(p.busy) + (p.busy - rest).max(0.0) * t);
    }
}

/// No lane begins or ends with more traffic than what it comes from or goes on in has there: from that on it gets more, step by step ([`BUSIER`]). The game's
/// numbers can go from hardly any to a lot at a node, and some streets between are too short for that.
fn gets_busy(all: &mut [Lane]) {
    const CELL: f32 = 16.0;
    let cell = |p: [f32; 2]| p.map(|v| (v / CELL).floor() as i32);
    // Which ends of which lanes are in each cell of the map, and on which pieces of others these are.
    let mut ends: HashMap<[i32; 2], Vec<(usize, usize)>> = HashMap::new();
    let end = |l: &Lane, side: usize| l.points[if side == 0 { 0 } else { l.points.len() - 1 }];
    for (n, side) in (0..all.len()).flat_map(|n| [(n, 0), (n, 1)]) {
        let p = end(&all[n], side);
        let [lo, hi] = [-TOUCHES[0], TOUCHES[0]].map(|by| cell([p[0] + by, p[1] + by]));
        (lo[1]..=hi[1]).flat_map(|y| (lo[0]..=hi[0]).map(move |x| [x, y])).for_each(|at| ends.entry(at).or_default().push((n, side)));
    }
    let mut on: Vec<[Vec<(usize, usize, f32)>; 2]> = all.iter().map(|_| Default::default()).collect();
    for (n, l) in all.iter().enumerate() {
        for (i, w) in l.points.windows(2).enumerate() {
            let [lo, hi] = [f32::min, f32::max].map(|of| cell([0, 1].map(|k| of(w[0][k], w[1][k]))));
            for at in (lo[1]..=hi[1]).flat_map(|y| (lo[0]..=hi[0]).map(move |x| [x, y])) {
                for &(m, side) in ends.get(&at).into_iter().flatten().filter(|e| e.0 != n) {
                    let (p, d) = (end(&all[m], side), [0, 1, 2].map(|k| w[1][k] - w[0][k]));
                    let t = (((p[0] - w[0][0]) * d[0] + (p[1] - w[0][1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-6)).clamp(0.0, 1.0);
                    let off = [0, 1, 2].map(|k| p[k] - w[0][k] - d[k] * t);
                    if off[0].hypot(off[1]) < TOUCHES[0] && off[2].abs() < TOUCHES[1] {
                        on[m][side].push((n, i, t));
                    }
                }
            }
        }
    }
    // What is changed at one end may be too much for the next one.
    for _ in 0..8 {
        let mut changed = false;
        for (n, side) in (0..all.len()).flat_map(|n| [(n, 0), (n, 1)]) {
            let there = on[n][side].iter().map(|&(m, i, t)| all[m].worn[i] + (all[m].worn[i + 1] - all[m].worn[i]) * t).fold(f32::NEG_INFINITY, f32::max);
            let Lane { points, worn, .. } = &mut all[n];
            let last = points.len() - 1;
            if there < 0.0 || worn[if side == 0 { 0 } else { last }] <= there + 0.1 {
                continue;
            }
            let (mut far, mut was) = (0.0, None::<[f32; 3]>);
            for i in (0..=last).map(|i| if side == 0 { i } else { last - i }) {
                far += was.map_or(0.0, |w| (points[i][0] - w[0]).hypot(points[i][1] - w[1]));
                (was, worn[i]) = (Some(points[i]), worn[i].min(there + far * BUSIER));
                if far * BUSIER > 15.0 {
                    break;
                }
            }
            changed = true;
        }
        if !changed {
            break;
        }
    }
}

fn rounded(v: f64) -> f32 {
    ((v * STEPS).round() / STEPS) as f32
}

/// The line that is as near to these points as it can be and bends as little: over [`SOFTLY`] and less in bends. The traffic changes slowly, too.
fn smoothed(points: &[Point]) -> Vec<Point> {
    let n = points.len();
    if n < 3 {
        return points.to_vec();
    }
    // How much the way turns about each, for each m.
    let turns = |i: usize| {
        let of = |by: f64| {
            let at = |far: f64| points[points.partition_point(|p| p.far < far).min(n - 1)].way;
            let (a, b) = (at(points[i].far - by), at(points[i].far + by));
            (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1]).abs() / (by * 2.0)
        };
        TURNS_WITHIN.map(of).into_iter().fold(0.0, f64::max)
    };
    let step = |i: usize| (points[i].far - points[i - 1].far).max(0.2);
    // What has to be nothing for each point: how far it is from its place, and for each three how much the line bends there. The sums of the squares are
    // least where these equations hold, each with the two points before and the two after.
    let (mut of, mut to) = (vec![[0.0f64; 3]; n], vec![[0.0f64; 3]; n]);
    let holds = |i: usize| 0.5 * (if i > 0 { step(i) } else { 0.0 } + if i + 1 < n { step(i + 1) } else { 0.0 });
    for i in 0..n {
        of[i][0] += holds(i);
        to[i] = points[i].at.map(|v| v * holds(i));
    }
    for i in 1..n - 1 {
        let (a, b) = (step(i), step(i + 1));
        let bends = [2.0 / (a * (a + b)), -2.0 / (a * b), 2.0 / (b * (a + b))];
        let over = SOFTLY.min(IN_A_BEND / turns(i).max(1e-6)).powi(4) * (a + b) * 0.5;
        for (j, k) in [(0, 0), (0, 1), (0, 2), (1, 1), (1, 2), (2, 2)] {
            of[i - 1 + j][k - j] += over * bends[j] * bends[k];
        }
    }
    // One after the other is put into those behind it, and then all are known from the last one on.
    let mut by = vec![[0.0f64; 3]; n];
    for i in 0..n {
        for k in 1..3.min(n - i) {
            by[i][k] = of[i][k] / of[i][0];
            for j in k..3.min(n - i) {
                of[i + k][j - k] -= by[i][k] * of[i][j];
            }
        }
    }
    let solved = |mut to: Vec<[f64; 3]>| {
        for i in 0..n {
            for k in 1..3.min(n - i) {
                to[i + k] = std::array::from_fn(|c| to[i + k][c] - by[i][k] * to[i][c]);
            }
        }
        for i in (0..n).rev() {
            let known = |c: usize| (1..3.min(n - i)).map(|k| of[i][k] * to[i + k][c]).sum::<f64>();
            to[i] = std::array::from_fn(|c| (to[i][c] - known(c)) / of[i][0]);
        }
        to
    };
    // What is still missing is smoothed once more and added: so a wide bend stays as wide.
    let first = solved(to);
    let rest = solved((0..n).map(|i| [0, 1, 2].map(|c| (points[i].at[c] - first[i][c]) * holds(i))).collect());
    let to: Vec<[f64; 3]> = (0..n).map(|i| [0, 1, 2].map(|c| first[i][c] + rest[i][c])).collect();
    let mut all: Vec<Point> = points.iter().zip(&to).map(|(p, at)| Point { at: *at, ..*p }).collect();
    // Up the line and down again.
    for back in [false, true] {
        if back {
            all.reverse();
        }
        for i in 1..n {
            let (had, far) = (all[i - 1], (all[i].far - all[i - 1].far).abs());
            let by = |long: f64| (1.0 - (-far / long).exp()) as f32;
            all[i].busy = had.busy + (all[i].busy - had.busy) * by(BECOMES);
            all[i].which = had.which + (all[i].which - had.which) * by(BECOMES_THAT);
        }
    }
    all.reverse();
    all
}

/// The same with more points where it bends.
fn finer(points: &[Point]) -> Vec<Point> {
    let by = |i: usize| [0, 1].map(|k| points[i + 1].at[k] - points[i].at[k]);
    let bends = |i: usize| {
        let (a, b) = (by(i - 1), by(i));
        (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1]).abs()
    };
    let mut to = Vec::with_capacity(points.len());
    for i in 0..points.len() {
        to.push(points[i]);
        if i == 0 || i + 2 >= points.len() || bends(i).max(bends(i + 1)) < FINER {
            continue;
        }
        let [p, a, b, q] = [i - 1, i, i + 1, i + 2].map(|k| &points[k]);
        let n = 4;
        for m in 1..n {
            let t = f64::from(m) / f64::from(n);
            // A curve through all four.
            let of = |k: usize| {
                let (p, a, b, q) = (p.at[k], a.at[k], b.at[k], q.at[k]);
                0.5 * (2.0 * a + (b - p) * t + (2.0 * p - 5.0 * a + 4.0 * b - q) * t * t + (3.0 * (a - b) + q - p) * t * t * t)
            };
            to.push(Point { at: [of(0), of(1), of(2)], far: a.far + (b.far - a.far) * t, way: a.way, busy: a.busy + (b.busy - a.busy) * t as f32, which: a.which + (b.which - a.which) * t as f32 });
        }
    }
    to
}

/// A line with no more points than it needs, if anybody drives there.
fn told(points: &[Point]) -> Option<Lane> {
    if points.len() < 2 || points.iter().all(|p| p.busy < 0.5) {
        return None;
    }
    let points = &finer(points)[..];
    let (mut from, mut to) = (0, Lane::default());
    let mut tell = |p: &Point| {
        to.points.push(p.at.map(rounded));
        to.worn.push((p.busy * 16.0).round() / 16.0);
        to.which.push((p.which * 64.0).round() / 64.0);
    };
    tell(&points[0]);
    while from + 1 < points.len() {
        let a = &points[from];
        // Whether all between are on the straight line to that one, with as much traffic.
        let fits = |k: usize| {
            let (b, by) = (&points[k], [0, 1].map(|c| points[k].at[c] - a.at[c]));
            let long = by[0].hypot(by[1]).max(1e-6);
            let near = |p: &Point| {
                let t = ((p.far - a.far) / (b.far - a.far).max(1e-6)) as f32;
                ((p.at[0] - a.at[0]) * by[1] - (p.at[1] - a.at[1]) * by[0]).abs() < BESIDE * long && (p.busy - a.busy - (b.busy - a.busy) * t).abs() < 0.2 && (p.which - a.which - (b.which - a.which) * t).abs() < 0.05
            };
            long <= LONGEST && points[from + 1..k].iter().all(near)
        };
        let k = (from + 2..points.len()).take_while(|k| fits(*k)).last().unwrap_or(from + 1);
        tell(&points[k]);
        from = k;
    }
    Some(to)
}

#[cfg(test)]
pub(super) mod made {
    use super::*;

    /// Roads for the tests: places with what they are, and ways between them.
    #[derive(Default)]
    pub(in super::super) struct Map {
        roads: Vec<Road>,
        places: Vec<([f32; 2], u32, u8)>,
    }

    pub(in super::super) const JOINS: u32 = 2;
    pub(in super::super) const FORKS: u32 = 4;
    pub(in super::super) const JUNCTION: u32 = 16;

    impl Map {
        /// A place with these flags of the game's and so much traffic.
        pub(in super::super) fn place(&mut self, at: [f32; 2], flags: u32, busy: u8) -> usize {
            self.places.push((at, flags, busy));
            self.places.len() - 1
        }

        pub(in super::super) fn flags(&mut self, place: usize, flags: u32) {
            self.places[place].1 = flags;
            for r in &mut self.roads {
                for k in 0..2 {
                    if r.ends[k] == place as u32 {
                        r.kinds[k] = match flags { JOINS => Kind::Joins, FORKS => Kind::Forks, _ => Kind::Plain };
                    }
                }
            }
        }

        /// From one to the next with so many lanes there, and back.
        pub(in super::super) fn way(&mut self, a: usize, b: usize, [there, back]: [u8; 2], width: f32, median: f32) {
            for ([a, b], [lanes, back]) in [([a, b], [there, back]), ([b, a], [back, there])] {
                let its = [a, b].map(|i| self.places[i]);
                let [from, to] = its.map(|p| [p.0[0], p.0[1], 0.0]);
                self.roads.push(Road {
                    width,
                    median,
                    ends: [a as u32, b as u32],
                    kinds: its.map(|p| match p.1 { JOINS => Kind::Joins, FORKS => Kind::Forks, JUNCTION => Kind::Junction, _ => Kind::Plain }),
                    crossing: its.map(|p| p.1 == JUNCTION),
                    junction: its.map(|p| p.1 == JUNCTION),
                    busy: its.map(|p| p.2),
                    ..Road::made(from, to, [lanes, back])
                });
            }
        }

        /// A street over these places, one way, with so many lanes on each part of it.
        pub(in super::super) fn street(&mut self, over: &[[f32; 2]], lanes: &[u8], busy: u8) -> Vec<usize> {
            let all: Vec<usize> = over.iter().map(|p| self.place(*p, 0, busy)).collect();
            all.windows(2).zip(lanes).for_each(|(w, n)| self.way(w[0], w[1], [*n, 0], 4.0, 0.0));
            all
        }

        pub(in super::super) fn net(self) -> Network {
            Network::made(&self.roads)
        }
    }

    /// Several streets below each other, to look at.
    pub(in super::super) fn town() -> Network {
        let mut m = Map::default();
        // Fewer lanes for a short way, for good, and more with the middle where it was, or to the left.
        let straight = |y: f32| along([0.0, y], [200.0, y], 10.0);
        m.street(&straight(0.0), &[[3; 9].as_slice(), &[2; 3], &[3; 8]].concat(), 9);
        m.street(&straight(-25.0), &[[3; 10].as_slice(), &[2; 10]].concat(), 9);
        let left: Vec<[f32; 2]> = straight(-50.0).into_iter().enumerate().map(|(i, p)| if i > 10 { [p[0], p[1] + 2.0] } else { p }).collect();
        m.street(&left, &[[2; 10].as_slice(), &[3; 10]].concat(), 9);
        // One joins and one leaves, where the game says so and where it does not.
        for (y, flags, lanes) in [(-80.0, 0, 3), (-115.0, JOINS, 2)] {
            let all = m.street(&straight(y), &[[lanes; 10].as_slice(), &[3; 10]].concat(), 9);
            let ramp = m.street(&along([0.0, y - 28.0], [90.0, y - 2.7], 10.0), &[1; 9], 4);
            let node = all[10];
            m.flags(node, flags);
            m.way(ramp[ramp.len() - 1], node, [1, 0], 4.0, 0.0);
        }
        for (y, flags, lanes) in [(-150.0, 0, 3), (-185.0, FORKS, 2)] {
            let all = m.street(&straight(y), &[[3; 10].as_slice(), &[lanes; 10]].concat(), 9);
            let ramp = m.street(&along([110.0, y - 2.7], [200.0, y - 28.0], 10.0), &[1; 9], 4);
            m.flags(all[10], flags);
            m.way(all[10], ramp[0], [1, 0], 4.0, 0.0);
        }
        // Two streets that cross, with lanes both ways; and one that ends at a street.
        let mid = m.place([100.0, -290.0], JUNCTION, 1);
        for (to, lanes, busy) in [([0.0, -290.0], 2, 9), ([200.0, -290.0], 2, 9), ([100.0, -230.0], 1, 4), ([100.0, -350.0], 1, 4)] {
            let by = [to[0] - 100.0f32, to[1] + 290.0];
            let long = by[0].hypot(by[1]);
            let first = [0, 1].map(|k| [100.0, -290.0][k] + by[k] / long * 16.0);
            let all: Vec<usize> = along(first, to, 10.0).into_iter().map(|p| m.place(p, 0, busy)).collect();
            m.way(mid, all[0], [lanes; 2], 3.6, 0.0);
            all.windows(2).for_each(|w| m.way(w[0], w[1], [lanes; 2], 3.6, 0.0));
        }
        let mid = m.place([330.0, -290.0], JUNCTION, 1);
        for (to, lanes, busy) in [([230.0, -290.0], 1, 8), ([430.0, -285.0], 1, 8), ([335.0, -230.0], 1, 7)] {
            let by = [to[0] - 330.0f32, to[1] + 290.0];
            let long = by[0].hypot(by[1]);
            let first = [0, 1].map(|k| [330.0, -290.0][k] + by[k] / long * 14.0);
            let all: Vec<usize> = along(first, to, 10.0).into_iter().map(|p| m.place(p, 0, busy)).collect();
            m.way(mid, all[0], [lanes; 2], 3.6, 0.0);
            all.windows(2).for_each(|w| m.way(w[0], w[1], [lanes; 2], 3.6, 0.0));
        }
        // A street that bends, wide and narrow.
        let round = |mid: [f32; 2], r: f32, from: f32, by: f32, n: usize| -> Vec<[f32; 2]> { (0..=n).map(|i| from + by * i as f32 / n as f32).map(|a| [mid[0] + r * a.cos(), mid[1] + r * a.sin()]).collect() };
        let bend = [along([240.0, 0.0], [330.0, 0.0], 10.0), round([330.0, -40.0], 40.0, 1.57, -1.57, 8)[1..].to_vec(), along([370.0, -50.0], [370.0, -80.0], 10.0), round([385.0, -80.0], 15.0, 3.14, 1.57, 4)[1..].to_vec(), along([395.0, -95.0], [450.0, -95.0], 10.0)].concat();
        let n = bend.len();
        m.street(&bend, &[vec![2; 12], vec![3; n - 13]].concat(), 8);
        m.street(&[along([240.0, -120.0], [300.0, -120.0], 10.0), along([300.0, -130.0], [300.0, -180.0], 10.0)].concat(), &[1; 14], 6);
        m.net()
    }

    /// Places from one to the other, so far apart (m).
    pub(in super::super) fn along(from: [f32; 2], to: [f32; 2], apart: f32) -> Vec<[f32; 2]> {
        let by = [to[0] - from[0], to[1] - from[1]];
        let n = (by[0].hypot(by[1]) / apart).round().max(1.0);
        (0..=n as usize).map(|i| [0, 1].map(|k| from[k] + by[k] * i as f32 / n)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::made::{FORKS, JOINS, JUNCTION, Map, along, town};
    use super::*;

    /// Where a lane is beside the way east at this place, and how much traffic it has there, if it is there.
    fn at(l: &Lane, x: f32) -> Option<[f32; 2]> {
        let i = l.points.windows(2).position(|w| (w[0][0] <= x) != (w[1][0] <= x))?;
        let (a, b) = (l.points[i], l.points[i + 1]);
        let t = (x - a[0]) / (b[0] - a[0]);
        Some([a[1] + (b[1] - a[1]) * t, l.worn[i] + (l.worn[i + 1] - l.worn[i]) * t])
    }

    /// Those worn by at least so much traffic there, from north to south.
    fn across(all: &[Lane], x: f32, least: f32) -> Vec<f32> {
        let mut to: Vec<f32> = all.iter().filter_map(|l| at(l, x)).filter(|a| a[1] >= least).map(|a| a[0]).collect();
        to.sort_by(|a, b| b.total_cmp(a));
        to.dedup_by(|a, b| (*a - *b).abs() < 0.05);
        to
    }

    fn near(a: &[f32], b: &[f32], by: f32) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < by)
    }

    /// The narrowest bend of a lane (m).
    fn narrowest(l: &Lane) -> f32 {
        let turn = |w: &[[f32; 3]]| {
            let [a, b] = [0, 1].map(|i| [w[i + 1][0] - w[i][0], w[i + 1][1] - w[i][1]]);
            let long = (a[0].hypot(a[1]) + b[0].hypot(b[1])) * 0.5;
            long / (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1]).abs().max(1e-6)
        };
        l.points.windows(3).map(turn).fold(f32::MAX, f32::min)
    }

    fn straight() -> Vec<[f32; 2]> {
        along([0.0, 0.0], [200.0, 0.0], 10.0)
    }

    fn street(over: &[[f32; 2]], lanes: &[u8]) -> Vec<Lane> {
        let mut m = Map::default();
        m.street(over, lanes, 9);
        lanes_of(m)
    }

    fn lanes_of(m: Map) -> Vec<Lane> {
        lanes(&m.net())
    }

    /// Those that turn off at a crossing of streets that go east and north, and those that go straight on.
    fn turns(all: Vec<Lane>) -> [Vec<Lane>; 2] {
        let off = |l: &Lane| [0, 1].iter().all(|k| (l.points[0][*k] - l.points[l.points.len() - 1][*k]).abs() > 5.0);
        let (turns, others) = all.into_iter().partition(off);
        [turns, others]
    }

    /// Where a street has fewer lanes for a short way all go straight on; where it has fewer from there on they get to their places over a long way, and
    /// the one that ends goes over into the next.
    #[test]
    fn lanes_that_change_do_not_jump() {
        let all = street(&straight(), &[[3; 9].as_slice(), &[2; 3], &[3; 8]].concat());
        assert_eq!(all.len(), 3);
        assert!((35..165).all(|x| near(&across(&all, x as f32, 8.5), &[4.0, 0.0, -4.0], 0.03)));
        let all = street(&straight(), &[[3; 10].as_slice(), &[2; 10]].concat());
        assert!(near(&across(&all, 40.0, 8.5), &[4.0, 0.0, -4.0], 0.1) && near(&across(&all, 160.0, 8.5), &[2.0, -2.0], 0.1));
        // Halfway at the node, and the third one is worn less there and not at all farther on.
        assert!(near(&across(&all, 100.0, 7.0), &[3.0, -1.0], 0.1) && across(&all, 100.0, 1.0).len() == 3 && across(&all, 125.0, 0.5).len() == 2, "{:?}", across(&all, 100.0, 0.0));
        assert!(all.iter().all(|l| narrowest(l) > 90.0), "{:?}", all.iter().map(narrowest).collect::<Vec<_>>());
        // One more: in the other direction it would be the same.
        let all = street(&straight(), &[[2; 10].as_slice(), &[3; 10]].concat());
        assert!(near(&across(&all, 40.0, 8.5), &[2.0, -2.0], 0.1) && near(&across(&all, 160.0, 8.5), &[4.0, 0.0, -4.0], 0.1));
        assert!(across(&all, 100.0, 7.0).len() == 2 && across(&all, 100.0, 1.0).len() == 3 && all.iter().all(|l| narrowest(l) > 90.0));
    }

    /// Where the middle of the street goes to one side as it gets a lane more, or one less, that is on this side: the others go straight on. The node
    /// at which that is so is in the middle of the lanes behind it.
    #[test]
    fn a_lane_more_or_less_is_on_its_side() {
        for (side, before, behind) in [(2.0, [2.0, -2.0], [6.0, 2.0, -2.0]), (-2.0, [2.0, -2.0], [2.0, -2.0, -6.0])] {
            let over = |from: usize| -> Vec<[f32; 2]> { straight().into_iter().enumerate().map(|(i, p)| if i >= from { [p[0], side] } else { p }).collect() };
            let all = street(&over(10), &[[2; 10].as_slice(), &[3; 10]].concat());
            assert!(near(&across(&all, 40.0, 8.5), &before, 0.1) && near(&across(&all, 160.0, 8.5), &behind, 0.1), "{side}: {:?}", across(&all, 160.0, 8.5));
            // Both that go on are where they were, all the way.
            let on = |x: f32| across(&all, x, 8.5).iter().filter(|y| before.iter().any(|b| (*y - b).abs() < 0.6)).count();
            assert!((35..165).all(|x| on(x as f32) == 2), "{side}");
            // The other way round.
            let back = over(11);
            let all = street(&back.into_iter().rev().collect::<Vec<_>>(), &[[3; 10].as_slice(), &[2; 10]].concat());
            let on = |x: f32| across(&all, x, 8.5).iter().filter(|y| before.iter().any(|b| (*y - b).abs() < 0.6)).count();
            assert!((35..165).all(|x| on(x as f32) == 2), "back {side}");
        }
    }

    /// A street that has a lane less for a short way, and its middle beside where that was as long, has an island in the place of that lane: nobody drives
    /// there, and the others go straight on. (The middle goes over to there on the last way before the node, as in the game's network.)
    #[test]
    fn nobody_drives_over_an_island() {
        for (side, stay, gone) in [(-2.0, [0.0, -4.0], 4.0), (2.0, [4.0, 0.0], -4.0)] {
            let over: Vec<[f32; 2]> = straight().into_iter().enumerate().map(|(i, p)| if (8..13).contains(&i) { [p[0], side] } else { p }).collect();
            let all = street(&over, &[[3; 8].as_slice(), &[2; 5], &[3; 7]].concat());
            let there = |x: f32, y: f32| all.iter().filter_map(|l| at(l, x)).filter(|a| (a[0] - y).abs() < 1.2).map(|a| a[1]).fold(0.0, f32::max);
            assert!((35..165).all(|x| stay.iter().all(|y| there(x as f32, *y) > 8.5)), "{side}: {:?}", (30..170).step_by(10).map(|x| stay.map(|y| there(x as f32, y))).collect::<Vec<_>>());
            assert!((88..124).all(|x| there(x as f32, gone) < 1.0) && there(45.0, gone) > 8.5 && there(165.0, gone) > 8.0, "{side}: {:?}", (0..200).step_by(10).map(|x| there(x as f32, gone)).collect::<Vec<_>>());
            assert!(all.iter().all(|l| narrowest(l) > 60.0), "{side}: {:?}", all.iter().map(narrowest).collect::<Vec<_>>());
        }
    }

    /// A road that joins a street, or leaves it, does so on its side: no lane between is crossed, whether the game has a lane of its own for it or not.
    #[test]
    fn who_joins_stays_on_his_side() {
        for (flags, lanes, joins) in [(0, 3, true), (JOINS, 2, true), (0, 3, false), (FORKS, 2, false)] {
            for side in [-1.0f32, 1.0] {
                let mut m = Map::default();
                let main = if joins { [[lanes; 10].as_slice(), &[3; 10]].concat() } else { [[3; 10].as_slice(), &[lanes; 10]].concat() };
                let all = m.street(&straight(), &main, 9);
                let ramp = if joins { along([0.0, 28.0 * side], [90.0, 2.7 * side], 10.0) } else { along([110.0, 2.7 * side], [200.0, 28.0 * side], 10.0) };
                let ramp = m.street(&ramp, &[1; 9], 4);
                let ends = if joins { [ramp[ramp.len() - 1], all[10]] } else { [all[10], ramp[0]] };
                m.way(ends[0], ends[1], [1, 0], 4.0, 0.0);
                m.flags(all[10], flags);
                let all = lanes_of(m);
                let its = all.iter().find(|l| l.points.iter().any(|p| p[1].abs() > 20.0)).unwrap();
                // Of the lanes on the street none is farther to that side than this one, but for the last part of the way into the same place.
                let main: Vec<&Lane> = all.iter().filter(|l| !std::ptr::eq(*l, its)).collect();
                for x in 15..185 {
                    let Some([y, worn]) = at(its, x as f32) else { continue };
                    let outermost = main.iter().filter_map(|l| at(l, x as f32)).map(|a| a[0] * side).fold(f32::MIN, f32::max);
                    assert!(y * side > outermost - 0.5 || worn < 0.5, "{flags} {joins} {side} at {x}: {y} {outermost}");
                }
                assert!(narrowest(its) > 40.0 && main.iter().all(|l| narrowest(l) > 80.0), "{flags} {joins} {side}: {} {:?}", narrowest(its), main.iter().map(|l| narrowest(l)).collect::<Vec<_>>());
            }
        }
    }

    /// Two streets that cross: the node of the junction has little traffic, but who goes straight on does so in as many as before, and those who turn
    /// off come out of the lane on that side and go into the one there.
    fn crossing(busy: [u8; 2]) -> Map {
        let mut m = Map::default();
        let mid = m.place([100.0, 0.0], JUNCTION, 1);
        for (to, lanes, busy) in [([0.0, 0.0], 2, busy[0]), ([200.0, 0.0], 2, busy[0]), ([100.0, 100.0], 1, busy[1]), ([100.0, -100.0], 1, busy[1])] {
            let first = [100.0 + (to[0] - 100.0f32) * 0.16, to[1] * 0.16];
            let all: Vec<usize> = along(first, to, 10.0).into_iter().map(|p| m.place(p, 0, busy)).collect();
            m.way(mid, all[0], [lanes; 2], 4.0, 0.0);
            all.windows(2).for_each(|w| m.way(w[0], w[1], [lanes; 2], 4.0, 0.0));
        }
        m
    }

    #[test]
    fn traffic_goes_on_over_a_junction() {
        let [turns, all] = turns(lanes_of(crossing([9, 5])));
        for x in 35..165 {
            assert!(near(&across(&all, x as f32, 6.0), &[6.0, 2.0, -2.0, -6.0], 0.1), "{x}: {:?}", across(&all, x as f32, 0.0));
        }
        // Eight turn off: each begins in one lane and ends in another one, worn less than those that go straight on.
        assert_eq!(turns.len(), 8);
        for t in &turns {
            let least = t.worn.iter().fold(f32::MAX, |a, b| a.min(*b));
            assert!((1.0..5.0).contains(&least), "{least}");
            on_lanes(t, &all);
        }
    }

    /// Whether a lane begins and ends on others.
    fn on_lanes(t: &Lane, all: &[Lane]) {
        for p in [t.points[0], t.points[t.points.len() - 1]] {
            let off = |w: &[[f32; 3]]| {
                let by = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
                let part = (((p[0] - w[0][0]) * by[0] + (p[1] - w[0][1]) * by[1]) / (by[0] * by[0] + by[1] * by[1])).clamp(0.0, 1.0);
                (p[0] - w[0][0] - by[0] * part).hypot(p[1] - w[0][1] - by[1] * part)
            };
            let nearest = all.iter().flat_map(|l| l.points.windows(2).map(off)).fold(f32::MAX, f32::min);
            assert!(nearest < 0.1, "{p:?}: {nearest}");
        }
    }

    /// Where a street ends at another one, or turns there while others go on, its lanes go on in the curves of those who turn: nothing is missing between.
    #[test]
    fn who_turns_off_where_a_street_ends_leaves_no_gap() {
        for (flags, east, turns_off) in [(JUNCTION, None, 4), (JUNCTION, Some(5), 8), (0, None, 4), (0, Some(5), 8)] {
            let mut m = Map::default();
            let mid = m.place([100.0, 0.0], flags, 1);
            for (to, lanes, busy) in [([0.0, 11.0], 2, Some(9)), ([100.0, 100.0], 1, Some(6)), ([93.0, -100.0], 1, Some(6)), ([200.0, 0.0], 1, east)] {
                let Some(busy) = busy else { continue };
                let first = [100.0 + (to[0] - 100.0f32) * 0.16, to[1] * 0.16];
                let all: Vec<usize> = along(first, to, 9.0).into_iter().map(|p| m.place(p, 0, busy)).collect();
                m.way(mid, all[0], [lanes; 2], 3.6, 0.0);
                all.windows(2).for_each(|w| m.way(w[0], w[1], [lanes; 2], 3.6, 0.0));
            }
            let near = |p: &[f32; 3]| (p[0] - 100.0).hypot(p[1]) < 30.0;
            let (turns, all): (Vec<Lane>, Vec<Lane>) = lanes_of(m).into_iter().partition(|l| near(&l.points[0]) && near(&l.points[l.points.len() - 1]));
            assert_eq!(turns.len(), turns_off);
            turns.iter().for_each(|t| on_lanes(t, &all));
        }
    }

    /// A short street between two corners at which others go on: however short it is, the curves round them end where its own lanes do.
    #[test]
    fn a_short_street_between_two_corners_has_no_gaps() {
        for long in [5.0f32, 9.0, 14.0, 22.0, 40.0] {
            let mut m = Map::default();
            let turned = |by: f32, [x, y]: [f32; 2], far: f32| [x + by.to_radians().cos() * far, y + by.to_radians().sin() * far];
            let (first, last) = ([0.0, 0.0], turned(45.0, [0.0, 0.0], long));
            let [a, b] = [first, last].map(|p| m.place(p, 0, 3));
            m.way(a, b, [1; 2], 3.6, 0.0);
            // Where who comes along goes round the corner, and a way that begins there.
            for (at, corner, way) in [(a, first, 180.0), (a, first, -60.0), (b, last, 90.0), (b, last, -20.0)] {
                let all: Vec<usize> = along(turned(way, corner, 9.0), turned(way, corner, 72.0), 9.0).into_iter().map(|p| m.place(p, 0, 3)).collect();
                m.way(at, all[0], [1; 2], 3.6, 0.0);
                all.windows(2).for_each(|w| m.way(w[0], w[1], [1; 2], 3.6, 0.0));
            }
            let all = lanes_of(m);
            // Each end about there is on another lane.
            for (i, l) in all.iter().enumerate() {
                let others: Vec<Lane> = all.iter().enumerate().filter(|o| o.0 != i).map(|o| o.1.clone()).collect();
                for p in [l.points[0], l.points[l.points.len() - 1]].iter().filter(|p| p[0].hypot(p[1]) < 60.0) {
                    let far = |w: &[[f32; 3]]| {
                        let by = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
                        let part = (((p[0] - w[0][0]) * by[0] + (p[1] - w[0][1]) * by[1]) / (by[0] * by[0] + by[1] * by[1])).clamp(0.0, 1.0);
                        (p[0] - w[0][0] - by[0] * part).hypot(p[1] - w[0][1] - by[1] * part)
                    };
                    let nearest = others.iter().flat_map(|l| l.points.windows(2).map(far)).fold(f32::MAX, f32::min);
                    assert!(nearest < 0.2, "{long} m: {p:?} is {nearest} m from any other lane");
                }
            }
        }
    }

    /// A street with a lot of traffic that only a quiet one leads to over a short one begins as that one is, and gets busy bit by bit; where a busy street goes on it stays as it is.
    #[test]
    fn a_busy_street_behind_a_quiet_one_gets_busy_bit_by_bit() {
        for short in [4.0f32, 9.0, 30.0] {
            let mut m = Map::default();
            let quiet = m.street(&along([0.0, 0.0], [90.0, 0.0], 9.0), &[1; 10], 2);
            // It goes on to one side of it, as a slip road does.
            let first = [90.0, 0.0];
            let to = |far: f32| [first[0] + 0.6f32.cos() * far, first[1] + 0.6f32.sin() * far];
            let link = m.place(to(short), 0, 9);
            m.way(quiet[quiet.len() - 1], link, [1, 0], 4.0, 0.0);
            let far: Vec<usize> = along(to(short + 9.0), to(short + 120.0), 9.0).into_iter().map(|p| m.place(p, 0, 9)).collect();
            m.way(link, far[0], [1, 0], 4.0, 0.0);
            far.windows(2).for_each(|w| m.way(w[0], w[1], [1, 0], 4.0, 0.0));
            let all = lanes_of(m);
            let mut most = 0.0f32;
            for l in &all {
                for (w, t) in l.points.windows(2).zip(l.worn.windows(2)) {
                    let long = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
                    assert!((t[1] - t[0]).abs() <= long * BUSIER * 1.5 + 0.2, "{short}: from {} to {} over {long} m", t[0], t[1]);
                }
                most = l.worn.iter().fold(most, |a, b| a.max(*b));
                // Each begins with no more than what is there.
                let others = all.iter().filter(|o| *o != l).flat_map(|o| o.points.iter().zip(&o.worn)).filter(|(p, _)| (p[0] - l.points[0][0]).hypot(p[1] - l.points[0][1]) < 3.0);
                let there = others.map(|(_, w)| *w).fold(0.0, f32::max);
                assert!(l.points[0][0] < 5.0 || l.worn[0] <= there + 2.5, "{short}: {} where {there} leads to it", l.worn[0]);
            }
            assert!(most > 8.0, "{short}: {most}");
        }
    }

    /// Where the game's table says which lanes lead where that is so: here nobody goes straight on from the left lane, and all turn left from it.
    #[test]
    fn lanes_lead_where_the_game_says() {
        let mut net = crossing([9, 9]).net();
        let mid = 0;
        let id = |x: f32, y: f32| net.roads.iter().find(|r| (r.from[0] - x).abs() < 0.1 && (r.from[1] - y).abs() < 0.1).unwrap().ends[0];
        let (west, east, north) = (id(84.0, 0.0), id(116.0, 0.0), id(100.0, 16.0));
        net.turns.insert(mid, vec![Turn { from: (west, 1), to: (east, 1) }, Turn { from: (west, 0), to: (north, 0) }, Turn { from: (east, 0), to: (west, 0) }, Turn { from: (east, 1), to: (west, 1) }]);
        let [turns, all] = turns(lanes(&net));
        assert!(near(&across(&all, 60.0, 8.0), &[6.0, 2.0, -2.0, -6.0], 0.1) && near(&across(&all, 100.0, 6.0), &[6.0, 2.0, -6.0], 0.1), "{:?}", across(&all, 100.0, 0.0));
        // All who are in that lane turn, so it is worn as much there.
        assert!(turns.len() == 1 && (turns[0].points[0][1] + 2.0).abs() < 0.1 && turns[0].worn.iter().all(|w| *w > 7.0), "{turns:?}");
    }

    /// No lane has a corner, and none leads through another street's lanes; the order in which the roads are known makes no difference, nor does it
    /// elsewhere that some are not known.
    #[test]
    fn lanes_are_the_same_whenever_they_are_laid_out() {
        let net = town();
        let all = lanes(&net);
        assert!(all.iter().all(|l| l.points.len() == l.worn.len() && l.points.len() > 1 && l.worn.iter().all(|w| (0.0..=15.0).contains(w))));
        let sorted = |mut all: Vec<Lane>| {
            all.sort_by(|a, b| a.points[0].partial_cmp(&b.points[0]).unwrap().then(a.points.partial_cmp(&b.points).unwrap()));
            all
        };
        let mut other = net.clone();
        other.roads.reverse();
        assert!(sorted(all.clone()) == sorted(lanes(&other)));
        // Without what is farther east than this the lanes 150 m from there and more are the same to the last bit, but for a few places.
        let mut fewer = net;
        fewer.roads.retain(|r| r.from[0].max(r.to[0]) < 395.0);
        let west = |all: &[Lane]| -> Vec<[u32; 3]> { all.iter().flat_map(|l| l.points.iter().map(|p| p.map(f32::to_bits)).filter(|p| f32::from_bits(p[0]) < 245.0)).collect() };
        let (a, b) = (west(&all), west(&lanes(&fewer)));
        let both = a.iter().filter(|p| b.contains(p)).count();
        assert!(both * 100 >= a.len() * 99, "{both} of {}", a.len());
    }

    /// How long it takes for as many roads as there are far about in a town.
    #[test]
    #[ignore = "takes a while"]
    fn time_of_the_lines() {
        let mut m = Map::default();
        // Streets every 80 m over 2 km, with a node every 8 m, and a junction where two meet.
        let at = |i: usize, k: usize| [i as f32 * 8.0, k as f32 * 8.0];
        let mut places = HashMap::new();
        for (i, k) in (0..=250usize).flat_map(|i| (0..=250usize).map(move |k| (i, k))).filter(|(i, k)| i % 10 == 0 || k % 10 == 0) {
            let both = i % 10 == 0 && k % 10 == 0;
            places.insert((i, k), m.place(at(i, k), if both { JUNCTION } else { 0 }, if both { 1 } else if i % 40 == 0 || k % 40 == 0 { 9 } else { 4 }));
        }
        for (&(i, k), &a) in &places {
            for to in [(i + 1, k), (i, k + 1)] {
                if let Some(&b) = places.get(&to) {
                    m.way(a, b, if i % 40 == 0 || k % 40 == 0 { [2, 2] } else { [1, 1] }, 3.6, 0.0);
                }
            }
        }
        let net = m.net();
        let from = std::time::Instant::now();
        let all = lanes(&net);
        println!("{} roads: {} lanes with {} points in {:?}", net.roads.len(), all.len(), all.iter().map(|l| l.points.len()).sum::<usize>(), from.elapsed());
    }

    #[test]
    #[ignore = "writes what is to be looked at"]
    fn lines_to_look_at() {
        let to: Vec<String> = lanes(&town()).iter().map(|l| l.points.iter().zip(&l.worn).map(|(p, w)| format!("{} {} {w}", p[0], p[1])).collect::<Vec<_>>().join(";")).collect();
        std::fs::write(std::env::var("PICTURES").unwrap_or("/tmp".into()) + "/lines.txt", to.join("\n")).unwrap();
    }
}
