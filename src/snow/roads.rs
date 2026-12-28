//! The game's road network, read from its memory and never written: its nodes and links about the camera, and the lanes laid
//! out from them as the game does where it puts traffic ([`roads`]). [`Lanes`] keeps them for as long as the mod runs and finds
//! the lane somebody is on.

use std::collections::HashMap;

use super::super::rd_all;
use super::rd;

const RVA_NETWORK: usize = 0xA9E_88C0; // the network's manager
const REGIONS: usize = 0xC30; // in it: a pointer for each region, null while that is not loaded
const REGION: f32 = 512.0; // the side of one (m)
const NODE: usize = 0x34;
const LINK: usize = 0x20;

const JUNCTION: u32 = 0x10;
const WATER: u32 = 0x8;
const SINGLE_TRACK: u32 = 0x20;
const OFF_ROAD: u8 = 5;

/// So often (ms) it is looked whether other regions are there than those read, and at once where the camera comes to another one.
const LOOKS: u64 = 1000;
/// A car farther off the middle of any lane than this (m) is on none.
const ON_A_ROAD: f32 = 6.0;
/// Lanes are found by squares of this size (m), over the region the camera is in and those about it.
const SQUARE: f32 = 32.0;
const SQUARES: usize = 3 * REGION as usize / SQUARE as usize;
/// A way counts so far beyond its ends (m) for what stands there: in a bend neither of the two that meet has the outer side.
const BENDS: f32 = 1.0;
/// Of those that drive between junctions nine in ten are no farther than this beside the middle of their lane (m). What stands
/// there and leaves so much of the lane free beside it (m) is traffic that waits; what stands against the lane's edge is parked
/// at the kerb. And it is no farther over the lane, or below it, than this (m).
const BESIDE: f32 = 0.8;
const FREE: f32 = 0.1;
const LEVEL: f32 = 2.5;

/// A way from one node to the next, with the lanes that lead there.
#[derive(Clone, Copy, Debug)]
pub(super) struct Road {
    from: [f32; 3],
    to: [f32; 3],
    width: f32,
    median: f32,
    back: u8,
    lanes: u8,
    single: bool,
    class: u8,
    junction: bool,
}

impl Road {
    /// How far right of the way from node to node the middles of its lanes are (m).
    fn middles(&self) -> impl Iterator<Item = f32> {
        let (n, w) = (f32::from(self.lanes), self.width);
        let first = match self {
            Road { single: true, .. } => 0.0,
            Road { back: 0, .. } => (1.0 - n) * 0.5 * w,
            _ => (w + self.median) * 0.5,
        };
        (0..self.lanes).map(move |i| first + f32::from(i) * w)
    }

    fn long(&self) -> f32 {
        (self.to[0] - self.from[0]).hypot(self.to[1] - self.from[1])
    }

    /// How far right of the nearest lane's middle one there is that faces so, and how far over the lane (m), if it is on this part
    /// of the road or no more than `beyond` (m) before or behind it.
    fn beside(&self, at: [f32; 3], faces: [f32; 2], beyond: f32) -> Option<[f32; 2]> {
        let long = self.long();
        if long < 0.5 {
            return None;
        }
        let way = [(self.to[0] - self.from[0]) / long, (self.to[1] - self.from[1]) / long];
        let d = [at[0] - self.from[0], at[1] - self.from[1]];
        let (along, right) = (d[0] * way[0] + d[1] * way[1], d[0] * way[1] - d[1] * way[0]);
        let over = at[2] - self.from[2] - (self.to[2] - self.from[2]) * along / long;
        if !(-beyond..=long + beyond).contains(&along) || way[0] * faces[0] + way[1] * faces[1] < 0.8 || over.abs() > 4.0 {
            return None;
        }
        self.middles().map(|m| right - m).min_by(|a, b| a.abs().total_cmp(&b.abs())).map(|off| [off, over])
    }
}

/// The lane one is on: the way that has it, and how far right of its middle and over it one is (m).
#[derive(Clone, Copy, Debug)]
pub(super) struct On<'a> {
    pub(super) road: &'a Road,
    pub(super) off: f32,
    over: f32,
}

impl On<'_> {
    /// For the log.
    pub(super) fn says(&self) -> String {
        let kind = match self.road {
            Road { single: true, .. } => "a single track",
            Road { class: OFF_ROAD, .. } => "a way off the roads",
            Road { junction: true, .. } => "a lane at a junction",
            _ => "a lane",
        };
        format!("{:+.1} m beside the middle of {kind} {:.1} m wide", self.off, self.road.width)
    }
}

/// The number of the region a place is in, if there is one.
fn region_of(at: [f32; 2]) -> Option<usize> {
    let [x, y] = [(at[0] / REGION).floor() + 30.0, (at[1] / REGION).floor() + 40.0];
    ((0.0..60.0).contains(&x) && (0.0..80.0).contains(&y)).then(|| y as usize * 60 + x as usize)
}

fn part<T: Copy>(of: &[u8], at: usize) -> T {
    assert!(at + size_of::<T>() <= of.len());
    // SAFETY: inside of it, as checked; only plain numbers are read.
    unsafe { of.as_ptr().add(at).cast::<T>().read_unaligned() }
}

/// A region's nodes, and its links after them, as they are in memory; and where those are, and how many nodes.
struct Region {
    head: (usize, usize, usize, u16),
    nodes: Vec<u8>,
    links: Vec<u8>,
}

impl Region {
    /// Where the game has the region with this number.
    fn head(manager: usize, id: usize) -> Option<(usize, usize, usize, u16)> {
        let at: usize = rd(manager + REGIONS + id * 8).filter(|p| *p > 0x10000)?;
        Some((at, rd(at)?, rd(at + 0x10)?, rd(at + 8)?))
    }

    fn read(head: (usize, usize, usize, u16), id: usize) -> Option<Region> {
        let (_, nodes, links, many) = head;
        let mut all = vec![0u8; usize::from(many) * NODE];
        if all.is_empty() || !rd_all(nodes, &mut all) {
            return None;
        }
        // Each node says its own number: so this is what it is taken for.
        let right = |n: &[u8]| part::<u16>(n, 0x14) as usize == id && [0, 4, 8].iter().all(|i| part::<f32>(n, *i).is_finite());
        if !all.chunks_exact(NODE).all(right) {
            return None;
        }
        let end = all.chunks_exact(NODE).map(|n| part::<i16>(n, 0x26).max(0) as usize + usize::from(n[0x2C])).max()?;
        let mut to = vec![0u8; end * LINK];
        (end > 0 && rd_all(links, &mut to)).then_some(Region { head, nodes: all, links: to })
    }

    fn node(&self, i: usize) -> Option<&[u8]> {
        self.nodes.get(i * NODE..(i + 1) * NODE)
    }
}

fn place(node: &[u8]) -> [f32; 3] {
    [0, 4, 8].map(|i| part(node, i))
}

/// All ways of these regions that lead from one of their nodes to another one.
fn roads(regions: &HashMap<usize, Region>) -> Vec<Road> {
    let mut all = Vec::new();
    for r in regions.values() {
        for n in r.nodes.chunks_exact(NODE) {
            let first = part::<i16>(n, 0x26).max(0) as usize;
            for l in r.links[first * LINK..].chunks_exact(LINK).take(usize::from(n[0x2C])) {
                let (of, i) = (part::<u16>(l, 4), part::<u16>(l, 6));
                let Some(to) = regions.get(&usize::from(of)).and_then(|r| r.node(usize::from(i))) else { continue };
                let flags = part::<u32>(n, 0xC) | part::<u32>(to, 0xC);
                let (width, median) = (part::<f32>(l, 8), part::<f32>(l, 0xC));
                if flags & WATER == 0 && (0.0..20.0).contains(&width) && (0.0..100.0).contains(&median) && l[0x1B] <= 8 {
                    all.push(Road {
                        from: place(n),
                        to: place(to),
                        width,
                        median,
                        back: l[0x1A],
                        lanes: l[0x1B],
                        single: part::<u32>(l, 0x14) & SINGLE_TRACK != 0,
                        class: n[0x2B],
                        junction: flags & JUNCTION != 0,
                    });
                }
            }
        }
    }
    all
}

/// Which roads may have a lane at a place: their numbers by squares, those of each square one after the other in one list.
#[derive(Default)]
struct Grid {
    from: [f32; 2],
    /// Where each square's begin in the list, and where the last one's end.
    starts: Vec<u32>,
    all: Vec<u32>,
}

impl Grid {
    /// `from`: the south-west corner of the first square.
    fn of(roads: &[Road], from: [f32; 2]) -> Grid {
        let squares = |r: &Road| {
            let far = r.middles().map(f32::abs).fold(0.0, f32::max) + ON_A_ROAD;
            let [x, y] = [0, 1].map(|i| {
                let on = |v: f32| ((v - from[i]) / SQUARE).clamp(0.0, SQUARES as f32 - 1.0) as usize;
                on(r.from[i].min(r.to[i]) - far)..=on(r.from[i].max(r.to[i]) + far)
            });
            y.flat_map(move |y| x.clone().map(move |x| y * SQUARES + x))
        };
        let with_lanes = || roads.iter().enumerate().filter(|(_, r)| r.lanes > 0 && r.long() < REGION);
        let mut starts = vec![0u32; SQUARES * SQUARES + 1];
        with_lanes().for_each(|(_, r)| squares(r).for_each(|s| starts[s + 1] += 1));
        (1..starts.len()).for_each(|i| starts[i] += starts[i - 1]);
        let (mut next, mut all) = (starts.clone(), vec![0; starts[SQUARES * SQUARES] as usize]);
        for (n, r) in with_lanes() {
            for s in squares(r) {
                all[next[s] as usize] = n as u32;
                next[s] += 1;
            }
        }
        Grid { from, starts, all }
    }

    fn at(&self, p: [f32; 3]) -> &[u32] {
        let [x, y] = [0, 1].map(|i| (p[i] - self.from[i]) / SQUARE);
        if self.starts.is_empty() || ![x, y].iter().all(|v| (0.0..SQUARES as f32).contains(v)) {
            return &[];
        }
        let s = y as usize * SQUARES + x as usize;
        &self.all[self.starts[s] as usize..self.starts[s + 1] as usize]
    }
}

/// The roads about the camera: those of the region it is in and of the eight about that.
#[derive(Default)]
pub(super) struct Lanes {
    regions: HashMap<usize, Region>,
    roads: Vec<Road>,
    grid: Grid,
    /// The region the camera was in at the last look, and when the next one is due (ms).
    here: Option<usize>,
    next: u64,
}

impl Lanes {
    /// At each look at the vehicles. A region is read once, and again if the game has it elsewhere by then.
    pub(super) fn look(&mut self, base: usize, cam: [f32; 3], now: u64) {
        let here = region_of([cam[0], cam[1]]);
        if now < self.next && here == self.here {
            return;
        }
        let moved = std::mem::replace(&mut self.here, here) != here;
        self.next = now + LOOKS;
        let manager = rd::<usize>(base + RVA_NETWORK).filter(|p| *p > 0x10000);
        let ids = (0..9).filter_map(|i| region_of([cam[0] + (i % 3 - 1) as f32 * REGION, cam[1] + (i / 3 - 1) as f32 * REGION]));
        let heads: HashMap<usize, _> = ids.filter_map(|id| Some((id, Region::head(manager?, id)?))).collect();
        let was = self.regions.len();
        self.regions.retain(|id, r| heads.get(id) == Some(&r.head));
        let mut others = moved || self.regions.len() < was;
        for (id, head) in heads {
            if !self.regions.contains_key(&id) && let Some(r) = Region::read(head, id) {
                self.regions.insert(id, r);
                others = true;
            }
        }
        if others {
            self.roads = roads(&self.regions);
            self.grid = Grid::of(&self.roads, [cam[0], cam[1]].map(|v| ((v / REGION).floor() - 1.0) * REGION));
        }
    }

    /// The lanes somebody there may be on who faces so. `beyond`: see [`Road::beside`].
    fn on(&self, at: [f32; 3], faces: [f32; 2], beyond: f32) -> impl Iterator<Item = On<'_>> {
        let near = self.grid.at(at).iter().map(|&n| &self.roads[n as usize]);
        near.filter_map(move |road| road.beside(at, faces, beyond).map(|[off, over]| On { road, off, over }))
    }

    /// The one whose middle is nearest.
    pub(super) fn nearest(&self, at: [f32; 3], faces: [f32; 2]) -> Option<On<'_>> {
        self.on(at, faces, BENDS).min_by(|a, b| a.off.abs().total_cmp(&b.off.abs())).filter(|on| on.off.abs() < ON_A_ROAD)
    }

    /// The lane one that stands there is on as traffic that waits, and not parked; `half`: half its width (m). Nothing is known by
    /// a way that is one lane wide for both directions, as a drive or an alley, and by one off the roads: who parks there stands
    /// in its middle, too.
    pub(super) fn waits(&self, at: [f32; 3], faces: [f32; 2], half: f32) -> Option<On<'_>> {
        let of_traffic = |on: &On| !on.road.single && on.road.class != OFF_ROAD && on.over.abs() < LEVEL;
        let on = self.on(at, faces, BENDS).filter(of_traffic).min_by(|a, b| a.off.abs().total_cmp(&b.off.abs()))?;
        (on.off.abs() <= BESIDE.min(on.road.width * 0.5 - half - FREE)).then_some(on)
    }
}

/// Streets in made-up memory, for the tests of all that goes by them.
#[cfg(test)]
pub(super) mod made {
    use super::super::super::mem::there;
    use super::*;

    /// A straight street with a node every 20 m: so many lanes there and back, each so wide (m).
    #[derive(Clone, Copy)]
    pub(in super::super) struct Street {
        pub(in super::super) from: [f32; 2],
        pub(in super::super) to: [f32; 2],
        pub(in super::super) lanes: [u8; 2],
        pub(in super::super) width: f32,
        pub(in super::super) single: bool,
    }

    /// Puts these streets into the memory of the game that is at `base`, and no others, at this height (m).
    pub(in super::super) fn network(base: usize, streets: &[Street], z: f32) {
        let manager = base + 0x100_0000_0000;
        there(base + RVA_NETWORK, manager);
        // Each node with its region and its number there, and what leads from it: to which, and how many lanes there and back.
        let mut nodes: Vec<([f32; 2], usize, usize)> = Vec::new();
        let mut links: Vec<(usize, usize, [u8; 2], &Street)> = Vec::new();
        let mut many: HashMap<usize, usize> = HashMap::new();
        for s in streets {
            let by = [s.to[0] - s.from[0], s.to[1] - s.from[1]];
            let n = (by[0].hypot(by[1]) / 20.0).ceil().max(1.0) as usize;
            for i in 0..=n {
                let at = [0, 1].map(|k| s.from[k] + by[k] * i as f32 / n as f32);
                let region = region_of(at).unwrap();
                let of = many.entry(region).or_default();
                nodes.push((at, region, *of));
                *of += 1;
                if i > 0 {
                    let to = nodes.len() - 1;
                    links.extend([(to - 1, to, s.lanes, s), (to, to - 1, [s.lanes[1], s.lanes[0]], s)]);
                }
            }
        }
        for id in (0..25).filter_map(|i| region_of([(i % 5 - 2) as f32 * REGION, (i / 5 - 2) as f32 * REGION])) {
            there(manager + REGIONS + id * 8, 0usize);
        }
        for (n, (&id, &many)) in many.iter().enumerate() {
            let [head, all, to] = [0x1000, 0x2000, 0x10_0000].map(|v| manager + 0x100_0000 * (n + 1) + v);
            there(manager + REGIONS + id * 8, head);
            there(head, all);
            there(head + 8, many as u16);
            there(head + 0x10, to);
            let mut first = 0;
            for (i, (at, _, k)) in nodes.iter().enumerate().filter(|(_, n)| n.1 == id) {
                let its: Vec<_> = links.iter().filter(|l| l.0 == i).collect();
                let node = all + k * NODE;
                there(node, [0u8; NODE]);
                there(node, [at[0], at[1], z]);
                there(node + 0x14, [id as u16, *k as u16]);
                there(node + 0x26, first as i16);
                there(node + 0x2C, its.len() as u8);
                for (_, other, [lanes, back], s) in its {
                    let l = to + first * LINK;
                    there(l, [0u8; LINK]);
                    there(l + 4, [nodes[*other].1 as u16, nodes[*other].2 as u16]);
                    there(l + 8, [s.width, 0.0f32]);
                    there(l + 0x14, if s.single { SINGLE_TRACK } else { 0 });
                    there(l + 0x1A, [*back, *lanes]);
                    first += 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::mem::there;
    use super::made::{Street, network};
    use super::*;

    const AT: usize = 0x5000_0000;

    /// Two lanes each way from one region into the next: cars are found on their side of it.
    #[test]
    fn cars_are_on_the_lanes_of_the_network() {
        assert_eq!([region_of([500.0, 10.0]), region_of([530.0, 10.0])], [Some(40 * 60 + 30), Some(40 * 60 + 31)]);
        let street = Street { from: [500.0, 10.0], to: [530.0, 10.0], lanes: [2, 2], width: 4.0, single: false };
        network(AT, &[street], 5.0);
        let mut lanes = Lanes::default();
        lanes.look(AT, [505.0, 0.0, 6.0], 50_000);
        assert_eq!((lanes.regions.len(), lanes.roads.len()), (2, 4));
        let off = |at, faces| lanes.nearest(at, faces).map(|on| (on.off * 100.0).round());
        // East in the first lane, 0.3 m right of its middle; west in the second one; across; and on another level.
        assert_eq!(off([510.0, 10.0 - 2.0 - 0.3, 5.2], [1.0, 0.0]), Some(30.0));
        assert_eq!(off([510.0, 10.0 + 6.0, 5.2], [-1.0, 0.0]).map(f32::abs), Some(0.0));
        assert_eq!([off([510.0, 8.0, 5.2], [0.0, 1.0]), off([510.0, 8.0, 15.0], [1.0, 0.0])], [None; 2]);
    }

    /// Of a one-way road the lanes lie on both sides of the line, and a single track is on it.
    #[test]
    fn lanes_are_where_the_game_puts_them() {
        let of = Road { from: [0.0; 3], to: [10.0, 0.0, 0.0], width: 4.0, median: 0.0, back: 0, lanes: 2, single: false, class: 0, junction: false };
        assert_eq!(of.middles().collect::<Vec<_>>(), [-2.0, 2.0]);
        assert_eq!(Road { back: 1, median: 2.0, ..of }.middles().collect::<Vec<_>>(), [3.0, 7.0]);
        assert_eq!(Road { lanes: 1, back: 1, single: true, ..of }.middles().collect::<Vec<_>>(), [0.0]);
    }

    /// Where something else is, or nothing, there are no roads.
    #[test]
    fn what_is_not_the_network_is_not_read() {
        there(AT + RVA_NETWORK, 0usize);
        let mut lanes = Lanes::default();
        lanes.look(AT, [0.0; 3], 1);
        assert!(lanes.regions.is_empty() && lanes.nearest([0.0; 3], [1.0, 0.0]).is_none());
    }

    /// Traffic stands on its lane and faces along it. What is parked at the kerb, across the street, against the traffic, on a drive,
    /// in an alley or on the level above does not, and beside narrow lanes neither.
    #[test]
    fn who_waits_on_a_lane_is_told_from_who_is_parked() {
        let street = |y: f32, width: f32, single: bool| Street { from: [-100.0, y], to: [100.0, y], lanes: [1, 1], width, single };
        // One wide enough to park on it, one that is not, and an alley.
        network(AT, &[street(0.0, 5.4, false), street(50.0, 3.9, false), street(100.0, 2.6, false), street(150.0, 4.0, true)], 5.0);
        let mut lanes = Lanes::default();
        lanes.look(AT, [3.0, 40.0, 7.0], 1000);
        let (east, west) = ([1.0, 0.0], [-1.0, 0.0]);
        let waits = |at: [f32; 2], faces: [f32; 2]| lanes.waits([at[0], at[1], 5.6], faces, 0.95).is_some();
        for x in [-95.0f32, -37.0, 0.0, 12.5, 99.0] {
            for off in [-0.75f32, -0.3, 0.0, 0.5, 0.79] {
                assert!(waits([x, -2.7 - off], east) && waits([x, 2.7 + off], west) && waits([x, 50.0 - 1.95 - off], east), "{x} {off}");
            }
            // At the kerb: against the edge of the wide lane, and beside the other two.
            assert!(!waits([x, -5.4 + 0.95], east) && !waits([x, 5.4 - 0.95], west) && !waits([x, 50.0 - 3.9 - 1.1], east));
            assert!(waits([x, 100.0 - 1.3], east) && !waits([x, 100.0 - 1.65], east) && !waits([x, 100.0 - 2.6 - 1.0], east));
            // Against the traffic, across, aslant as in a row of places, in the alley, and in a car park over the street.
            assert!(!waits([x, -2.7], west) && !waits([x, -2.7], [0.0, 1.0]) && !waits([x, -2.7], [0.6, 0.8]) && !waits([x, 150.0], east));
            assert!(lanes.waits([x, -2.7, 8.6], east, 0.95).is_none());
            assert!(lanes.nearest([x, 150.0, 5.6], east).is_some_and(|on| on.says().ends_with("0.0 m beside the middle of a single track 4.0 m wide")));
        }
        assert!(!waits([120.0, -2.7], east) && !waits([4000.0, -2.7], east));
        // Farther on another part of the network is about, and what is let go of by the game is not kept.
        lanes.look(AT, [2000.0, 40.0, 7.0], 1100);
        assert!(lanes.regions.is_empty() && lanes.nearest([0.0, -2.7, 5.6], east).is_none());
        lanes.look(AT, [3.0, 40.0, 7.0], 1200);
        assert!(lanes.nearest([0.0, -2.7, 5.6], east).is_some());
        network(AT, &[], 5.0);
        lanes.look(AT, [3.0, 40.0, 7.0], 1200 + LOOKS);
        assert!(lanes.nearest([0.0, -2.7, 5.6], east).is_none());
    }

    /// In a bend each place of each lane is on it, also on its outer side where two ways meet.
    #[test]
    fn a_bend_has_no_gaps() {
        // Round a corner 30 m off its middle, in straight pieces of 9 m.
        let at = |i: usize| [(i as f32 * 0.3).sin() * 30.0, 30.0 - (i as f32 * 0.3).cos() * 30.0];
        let streets: Vec<Street> = (0..5).map(|i| Street { from: at(i), to: at(i + 1), lanes: [1, 1], width: 4.0, single: false }).collect();
        network(AT, &streets, 5.0);
        let mut lanes = Lanes::default();
        lanes.look(AT, [3.0, 4.0, 7.0], 1000);
        for i in 0..140 {
            let turn = 0.05 + i as f32 * 0.01;
            // On the lane out and on the one back. A piece's middle is 0.34 m inside of the arc.
            for off in [-2.2f32, 2.0] {
                let ([sin, cos], r) = ([turn.sin(), turn.cos()], 30.0 - off);
                let faces = if off < 0.0 { [cos, sin] } else { [-cos, -sin] };
                assert!(lanes.waits([sin * r, 30.0 - cos * r, 5.4], faces, 0.95).is_some(), "{turn} {off}");
            }
        }
    }

    /// How long it takes to lay out some thousand roads, and to find a lane there.
    #[test]
    #[ignore]
    fn time_of_the_lanes() {
        let mut roads = Vec::new();
        for i in 0..8000 {
            let (x, y, turn) = ((i % 100) as f32 * 15.0 - 750.0, (i / 100) as f32 * 18.0 - 740.0, i as f32 * 0.7);
            roads.push(Road { from: [x, y, 5.0], to: [x + turn.cos() * 9.0, y + turn.sin() * 9.0, 5.0], width: 3.9, median: 0.0, back: 1, lanes: 2, single: false, class: 0, junction: false });
        }
        let from = std::time::Instant::now();
        let mut lanes = Lanes { grid: Grid::of(&roads, [-768.0; 2]), roads, ..Lanes::default() };
        println!("laid out in {:?}, {} in {} squares", from.elapsed(), lanes.grid.all.len(), SQUARES * SQUARES);
        lanes.next = u64::MAX;
        let from = std::time::Instant::now();
        let found = (0..10_000).filter(|i| lanes.waits([(i % 100) as f32 * 14.7 - 730.0, (i / 100) as f32 * 14.3 - 720.0, 5.0], [1.0, 0.0], 0.95).is_some()).count();
        println!("{found} of 10000 found, {:?} each", from.elapsed() / 10_000);
    }
}
