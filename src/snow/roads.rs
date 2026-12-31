//! The game's road network, read from its memory and never written: its nodes and links about the camera, and the lanes laid
//! out from them as the game does where it puts traffic ([`roads`]). [`Lanes`] keeps them for as long as the mod runs and finds
//! the lane somebody is on.

use std::collections::HashMap;

use super::super::rd_all;
use super::rd;

const RVA_NETWORK: usize = 0xA9E_88C0; // the network's manager
const REGIONS: usize = 0xC30; // in it: a pointer for each region, null while that is not loaded
const NAMES: usize = 0x12_B548; // and four bytes: the lowest 22 bits all set for one that is not in the game's files, as out at sea
const NO_NAME: u32 = 0x3F_FFFF;
pub(super) const REGION: f32 = 512.0; // the side of one (m)
const NODE: usize = 0x34;
const LINK: usize = 0x20;

const JUNCTION: u32 = 0x10;
/// A node's flags where roads join and where one forks, and of a place where roads meet that is not driven over in one curve.
const JOINS: u32 = 0x2;
const FORKS: u32 = 0x4;
const MEETS: u32 = 0x8000_0000;
const WATER: u32 = 0x8;
/// In a tunnel or indoors, and where no driver goes.
const INSIDE: u32 = 0x20;
const CLOSED: u32 = 0x40;
const SINGLE_TRACK: u32 = 0x20;
/// The game's table of which lanes lead over a junction into which: how many groups it has and, 8 bytes on, where those are. A group is 16 bytes
/// that say which of its entries there are, and those; an entry the junction's node, how many lanes lead to it, and where they are; such a lane the
/// node it comes from, its number, how many ways it goes on, and where those are; and such a way the node it leads to, the lane there, and whether
/// it is shut.
const RVA_TURNS: usize = 0xA1E_78D0;
const GROUP: usize = 0x610;
const ENTRY: usize = 0x60;
const INTO_IT: [usize; 2] = [0x14, 0x18];
const COMES: usize = 0x50;
const COMES_BY: [usize; 4] = [0x18, 0x46, 0xC, 0x10];
const GOES: usize = 0xB0;
const GOES_TO: [usize; 3] = [0x78, 0xA8, 0xAD];
/// No junction has more of either than this.
const MOST_WAYS: u32 = 96;
/// The classes of roads that lead over open ground, and of the lanes for bicycles beside others: these have the traffic of the road, but no car on them.
const OFF_ROAD: u8 = 5;
const BICYCLES: u8 = 12;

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
/// A wheel this much over the road or below it at most (m) is on it: between two nodes it is taken to be straight.
const AS_HIGH: f32 = 1.2;
/// By how far the last so many wheels of traffic were over their lanes it is known how high the ground is there. The lanes are taken to be higher
/// or lower by that once it is this much (m) from what they are taken to be.
const WHEELS: usize = 256;
const FIRST: usize = 32;
const OTHER: f32 = 0.12;

/// What a node is to those who drive over it: by that the game's drivers find the lane they take behind it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Kind {
    #[default]
    Plain,
    Joins,
    Forks,
    Junction,
}

impl Kind {
    fn of(flags: u32) -> Kind {
        match flags {
            f if f & JOINS != 0 => Kind::Joins,
            f if f & FORKS != 0 => Kind::Forks,
            f if f & (JUNCTION | MEETS) != 0 => Kind::Junction,
            _ => Kind::Plain,
        }
    }
}

/// A way from one node to the next, with the lanes that lead there.
#[derive(Clone, Copy, Debug)]
pub(super) struct Road {
    pub(super) from: [f32; 3],
    pub(super) to: [f32; 3],
    pub(super) width: f32,
    pub(super) median: f32,
    pub(super) back: u8,
    pub(super) lanes: u8,
    pub(super) single: bool,
    pub(super) class: u8,
    /// Its nodes: the region and the number there, what each is, whether drivers go over it in one curve, from the node before to the one after, and
    /// whether it is a part of a junction; and how much traffic the game has there, 0 (none) to 15.
    pub(super) ends: [u32; 2],
    pub(super) kinds: [Kind; 2],
    pub(super) crossing: [bool; 2],
    pub(super) junction: [bool; 2],
    pub(super) busy: [u8; 2],
    /// Nobody drives there under the open sky.
    pub(super) closed: bool,
}

impl Road {
    /// For the tests: so many lanes there and back, each 4 m wide.
    #[cfg(test)]
    pub(super) fn made(from: [f32; 3], to: [f32; 3], [lanes, back]: [u8; 2]) -> Road {
        Road { from, to, width: 4.0, median: 0.0, back, lanes, single: false, class: 0, ends: [0; 2], kinds: [Kind::Plain; 2], crossing: [false; 2], junction: [false; 2], busy: [0; 2], closed: false }
    }

    /// How far right of the way from node to node the middles of its lanes are (m).
    pub(super) fn middles(&self) -> impl Iterator<Item = f32> {
        let (n, w) = (f32::from(self.lanes), self.width);
        let first = match self {
            Road { single: true, .. } => 0.0,
            Road { back: 0, .. } => (1.0 - n) * 0.5 * w,
            _ => (w + self.median) * 0.5,
        };
        (0..self.lanes).map(move |i| first + f32::from(i) * w)
    }

    pub(super) fn long(&self) -> f32 {
        (self.to[0] - self.from[0]).hypot(self.to[1] - self.from[1])
    }

    /// Which way it goes; only of one that is not all in one place.
    pub(super) fn way(&self) -> [f32; 2] {
        let long = self.long();
        [(self.to[0] - self.from[0]) / long, (self.to[1] - self.from[1]) / long]
    }

    /// How far right of the nearest lane's middle one there is that faces so, and how far over the lane (m), if it is on this part
    /// of the road or no more than `beyond` (m) before or behind it.
    fn beside(&self, at: [f32; 3], faces: [f32; 2], beyond: f32) -> Option<[f32; 2]> {
        let long = self.long();
        if long < 0.5 {
            return None;
        }
        let way = self.way();
        let d = [at[0] - self.from[0], at[1] - self.from[1]];
        let (along, right) = (d[0] * way[0] + d[1] * way[1], d[0] * way[1] - d[1] * way[0]);
        let over = at[2] - self.from[2] - (self.to[2] - self.from[2]) * along / long;
        if !(-beyond..=long + beyond).contains(&along) || way[0] * faces[0] + way[1] * faces[1] < 0.8 || over.abs() > 4.0 {
            return None;
        }
        self.middles().map(|m| right - m).min_by(|a, b| a.abs().total_cmp(&b.abs())).map(|off| [off, over])
    }

    /// Whether a place is on one of its lanes, about as high.
    fn has(&self, at: [f32; 3]) -> bool {
        // (One without a length has no way, and nothing is on it.)
        let (long, way, d) = (self.long(), self.way(), [at[0] - self.from[0], at[1] - self.from[1]]);
        let (along, right) = (d[0] * way[0] + d[1] * way[1], d[0] * way[1] - d[1] * way[0]);
        let over = at[2] - self.from[2] - (self.to[2] - self.from[2]) * (along / long).clamp(0.0, 1.0);
        (-BENDS..=long + BENDS).contains(&along) && over.abs() < AS_HIGH && self.middles().any(|m| (right - m).abs() < self.width * 0.5 + BENDS)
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
            Road { junction, .. } if junction.contains(&true) => "a lane at a junction",
            _ => "a lane",
        };
        format!("{:+.1} m beside the middle of {kind} {:.1} m wide", self.off, self.road.width)
    }
}

/// The regions up to so many from the one a place is in, and that one.
fn regions_about(at: [f32; 2], most: i32) -> impl Iterator<Item = usize> {
    let across = most * 2 + 1;
    (0..across * across).filter_map(move |i| region_of([at[0] + (i % across - most) as f32 * REGION, at[1] + (i / across - most) as f32 * REGION]))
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

/// A way over a junction: from a lane (the node before the junction and its number) into one (the node after it and its number).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Turn {
    pub(super) from: (u32, u8),
    pub(super) to: (u32, u8),
}

/// The ways over a junction the game has in its table, none if it is not there.
fn turns(base: usize, node: u32) -> Vec<Turn> {
    let of = || {
        let groups = rd::<u32>(base + RVA_TURNS).filter(|n| n.is_power_of_two())? as usize;
        let all = rd::<usize>(base + RVA_TURNS + 8).filter(|p| *p > 0x10000)?;
        let mut h = (node ^ node >> 16).wrapping_mul(0x85EB_CA6B);
        h = (h ^ h >> 13).wrapping_mul(0xC2B2_AE35);
        h ^= h >> 16;
        let mut entry = None;
        // One that is not in its own group is in one of those after it, up to the first with a free place.
        for i in 0..groups.min(64) {
            let group = all + ((h >> 7) as usize + i) % groups * GROUP;
            let marks: [u8; 16] = rd(group)?;
            let its = |k: &usize| marks[*k] == (h & 0x7F) as u8 && rd::<u32>(group + 16 + k * ENTRY) == Some(node);
            entry = (0..16).find(its).map(|k| group + 16 + k * ENTRY);
            if entry.is_some() || marks.iter().any(|m| *m >= 0x80) {
                break;
            }
        }
        let entry = entry?;
        let many = |at: usize| rd::<u32>(at).filter(|n| (1..=MOST_WAYS).contains(n)).map(|n| n as usize);
        let list = |at: usize, many: usize, size: usize| {
            let mut to = vec![0u8; many * size];
            rd_all(rd::<usize>(at).filter(|p| *p > 0x10000)?, &mut to).then_some(to)
        };
        let comes = list(entry + INTO_IT[1], many(entry + INTO_IT[0])?, COMES)?;
        let mut to = Vec::new();
        for c in comes.chunks_exact(COMES) {
            let [node, lane, n, at] = COMES_BY;
            let (from, n, at) = ((part::<u32>(c, node), c[lane]), part::<u32>(c, n), part::<usize>(c, at));
            let mut ways = vec![0u8; n.min(MOST_WAYS) as usize * GOES];
            if ways.is_empty() || at <= 0x10000 || !rd_all(at, &mut ways) {
                continue;
            }
            let open = ways.chunks_exact(GOES).filter(|g| g[GOES_TO[2]] == 0);
            to.extend(open.map(|g| Turn { from, to: (part::<u32>(g, GOES_TO[0]), g[GOES_TO[1]]) }));
        }
        Some(to)
    };
    of().unwrap_or_default()
}

/// The roads and what is known of the junctions they meet at.
#[derive(Clone, Debug, Default)]
pub(super) struct Network {
    pub(super) roads: Vec<Road>,
    pub(super) turns: HashMap<u32, Vec<Turn>>,
}

impl Network {
    /// For the tests: these roads, with nothing in the game's table.
    #[cfg(test)]
    pub(super) fn made(roads: &[Road]) -> Network {
        Network { roads: roads.to_vec(), turns: HashMap::new() }
    }

    /// With what `known` has of the junctions, and what is not in it added there. (Of many that takes some ms.)
    pub(super) fn of(roads: Vec<Road>, base: usize, known: &mut HashMap<u32, Vec<Turn>>) -> Network {
        let its = |r: &Road| (0..2).filter(|i| r.junction[*i]).map(|i| r.ends[i]).collect::<Vec<_>>();
        let turns = roads.iter().flat_map(its).map(|n| (n, known.entry(n).or_insert_with(|| turns(base, n)).clone())).filter(|(_, t)| !t.is_empty()).collect();
        Network { roads, turns }
    }
}

/// All ways of these regions that lead from one of their nodes to another one.
fn roads(regions: &HashMap<usize, Region>) -> Vec<Road> {
    let mut all = Vec::new();
    // Its number, as the game has it in one: the region and its place there; and what it is.
    let node = |n: &[u8]| (part::<u32>(n, 0x14), part::<u32>(n, 0xC));
    for r in regions.values() {
        for n in r.nodes.chunks_exact(NODE) {
            let first = part::<i16>(n, 0x26).max(0) as usize;
            for l in r.links[first * LINK..].chunks_exact(LINK).take(usize::from(n[0x2C])) {
                let (of, i) = (part::<u16>(l, 4), part::<u16>(l, 6));
                let Some(to) = regions.get(&usize::from(of)).and_then(|r| r.node(usize::from(i))) else { continue };
                if [n[0x2B], to[0x2B]].contains(&BICYCLES) {
                    continue;
                }
                let ends = [node(n), node(to)];
                let flags = ends[0].1 | ends[1].1;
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
                        ends: ends.map(|e| e.0),
                        kinds: ends.map(|e| Kind::of(e.1)),
                        crossing: ends.map(|e| e.1 & (JUNCTION | MEETS) == JUNCTION),
                        junction: ends.map(|e| e.1 & (JUNCTION | MEETS) != 0),
                        busy: [n[0x2D], to[0x2D]].map(|b| b.min(15)),
                        closed: flags & (INSIDE | CLOSED) != 0,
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
pub(super) struct Lanes {
    regions: HashMap<usize, Region>,
    roads: Vec<Road>,
    grid: Grid,
    /// The region the camera was in at the last look, and when the next one is due (ms).
    here: Option<usize>,
    next: u64,
    /// The roads are others since that was last asked.
    others: bool,
    /// How far the wheels of traffic were over their lanes, by the network, how many there were, and what is made of it (m).
    over: [f32; WHEELS],
    rolled: usize,
    lift: f32,
}

impl Default for Lanes {
    fn default() -> Lanes {
        Lanes { regions: HashMap::new(), roads: Vec::new(), grid: Grid::default(), here: None, next: 0, others: false, over: [0.0; WHEELS], rolled: 0, lift: 0.0 }
    }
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
        let heads: HashMap<usize, _> = regions_about([cam[0], cam[1]], 1).filter_map(|id| Some((id, Region::head(manager?, id)?))).collect();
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
            self.others = true;
        }
    }

    /// Whoever asks for them has none any more.
    pub(super) fn again(&mut self) {
        self.others = true;
    }

    /// The roads as high as the ground is there, if they are others since this was last asked.
    pub(super) fn others(&mut self) -> Option<Vec<Road>> {
        let up = |p: [f32; 3]| [p[0], p[1], p[2] + self.lift];
        std::mem::take(&mut self.others).then(|| self.roads.iter().map(|r| Road { from: up(r.from), to: up(r.to), ..*r }).collect())
    }

    /// A wheel of traffic rolled there, and its vehicle faces so. Something for the log now and then.
    pub(super) fn rolls(&mut self, at: [f32; 3], faces: [f32; 2]) -> Option<String> {
        let over = self.nearest(at, faces).filter(|on| on.off.abs() < on.road.width * 0.5 && on.over.abs() < LEVEL)?.over;
        self.over[self.rolled % WHEELS] = over;
        self.rolled += 1;
        if self.rolled < FIRST || !self.rolled.is_multiple_of(FIRST) {
            return None;
        }
        let mut all = self.over[..self.rolled.min(WHEELS)].to_vec();
        all.sort_by(f32::total_cmp);
        let of = |part: usize| all[(all.len() - 1) * part / 10];
        if (of(5) - self.lift).abs() > OTHER {
            (self.lift, self.others) = (of(5), true);
        }
        let says = || format!("wheels of traffic are {:.2} m over the lanes of the network, {:.2} to {:.2} m of eight in ten; it is taken to be {:.2} m", of(5), of(1), of(9), self.lift);
        (self.rolled == FIRST || self.rolled == WHEELS).then(says)
    }

    /// The lanes somebody there may be on who faces so. `beyond`: see [`Road::beside`].
    fn on(&self, at: [f32; 3], faces: [f32; 2], beyond: f32) -> impl Iterator<Item = On<'_>> {
        let near = self.grid.at(at).iter().map(|&n| &self.roads[n as usize]);
        near.filter_map(move |road| road.beside(at, faces, beyond).map(|[off, over]| On { road, off, over }))
    }

    /// Whether there is a road at a place, whichever way it goes.
    pub(super) fn is_road(&self, at: [f32; 3]) -> bool {
        let at = [at[0], at[1], at[2] - self.lift];
        self.grid.at(at).iter().any(|&n| self.roads[n as usize].has(at))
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

/// The roads farther off, for the streets beyond the large picture ([`super::afar`]): all the game has loaded up to two regions from the one the
/// camera is in.
#[derive(Default)]
pub(super) struct Wide {
    regions: HashMap<usize, Region>,
    /// Those of the game's files that are not loaded.
    missing: Vec<usize>,
    here: Option<usize>,
    next: u64,
    turns: HashMap<u32, Vec<Turn>>,
}

impl Wide {
    const MOST: i32 = 2;

    /// The roads, if they are others than at the last look or nobody had them yet, and how far they reach from a place.
    pub(super) fn look(&mut self, base: usize, cam: [f32; 2], now: u64) -> Option<(Network, Reach)> {
        let here = region_of(cam);
        if now < self.next && here == self.here {
            return None;
        }
        self.next = now + LOOKS;
        let manager = rd::<usize>(base + RVA_NETWORK).filter(|p| *p > 0x10000)?;
        let ids: Vec<usize> = regions_about(cam, Wide::MOST).collect();
        let heads: HashMap<usize, _> = ids.iter().filter_map(|&id| Some((id, Region::head(manager, id)?))).collect();
        let was = self.regions.len();
        self.regions.retain(|id, r| heads.get(id) == Some(&r.head));
        let mut others = std::mem::replace(&mut self.here, here) != here || self.regions.len() < was;
        // (One that is loaded and has no nodes has no roads: nothing is missing there.)
        let empty: Vec<usize> = heads.iter().filter(|(_, head)| head.3 == 0).map(|(id, _)| *id).collect();
        for (id, head) in heads {
            if !self.regions.contains_key(&id) && let Some(r) = Region::read(head, id) {
                self.regions.insert(id, r);
                others = true;
            }
        }
        let is_there = |id: usize| !empty.contains(&id) && rd::<u32>(manager + NAMES + id * 4).is_some_and(|name| name & NO_NAME != NO_NAME);
        let missing: Vec<usize> = ids.into_iter().filter(|id| !self.regions.contains_key(id) && is_there(*id)).collect();
        others |= missing != self.missing;
        self.missing = missing;
        let corner = |id: usize| [(id % 60) as f32 - 30.0, (id / 60) as f32 - 40.0].map(|v| v * REGION);
        let from = cam.map(|v| ((v / REGION).floor() - Wide::MOST as f32) * REGION);
        others.then(|| (Network::of(roads(&self.regions), base, &mut self.turns), Reach { from, missing: self.missing.iter().map(|id| corner(*id)).collect() }))
    }
}

/// Where the roads are known: from this corner on over all the regions looked at, but for these ones (their south-west corners, m).
#[derive(Clone, Debug, Default)]
pub(super) struct Reach {
    from: [f32; 2],
    missing: Vec<[f32; 2]>,
}

impl Reach {
    /// All about a place.
    #[cfg(test)]
    pub(super) fn all(at: [f32; 2]) -> Reach {
        Reach { from: at.map(|v| ((v / REGION).floor() - Wide::MOST as f32) * REGION), missing: Vec::new() }
    }

    /// For the log.
    pub(super) fn says(&self) -> String {
        let all = (Wide::MOST * 2 + 1).pow(2);
        format!("{} of the {all} regions about are not loaded yet", self.missing.len())
    }

    /// How far from a place all of them are known, to each side (m).
    pub(super) fn about(&self, at: [f32; 2]) -> f32 {
        let all = (Wide::MOST * 2 + 1) as f32 * REGION;
        let ends = (0..2).map(|i| (at[i] - self.from[i]).min(self.from[i] + all - at[i])).fold(f32::MAX, f32::min);
        let off = |c: &[f32; 2]| (0..2).map(|i| (c[i] - at[i]).max(at[i] - c[i] - REGION)).fold(0.0, f32::max);
        self.missing.iter().map(off).fold(ends.max(0.0), f32::min)
    }
}

/// Streets in made-up memory, for the tests of all that goes by them.
#[cfg(test)]
pub(super) mod made {
    use super::super::super::mem::there;
    use super::*;

    /// A straight street with a node every 20 m: so many lanes there and back, each so wide (m). Those with an end at the same
    /// place share its node, and where more than two ways lead from one it is a junction.
    #[derive(Clone, Copy)]
    pub(in super::super) struct Street {
        pub(in super::super) from: [f32; 2],
        pub(in super::super) to: [f32; 2],
        pub(in super::super) lanes: [u8; 2],
        pub(in super::super) width: f32,
        pub(in super::super) single: bool,
        pub(in super::super) traffic: u8,
    }

    /// Puts these streets into the memory of the game that is at `base`, and no others, at this height (m).
    pub(in super::super) fn network(base: usize, streets: &[Street], z: f32) {
        let manager = base + 0x100_0000_0000;
        there(base + RVA_NETWORK, manager);
        // Each node with its region and its number there, and what leads from it: to which, and how many lanes there and back.
        let mut nodes: Vec<([f32; 2], usize, usize)> = Vec::new();
        let mut traffic: Vec<u8> = Vec::new();
        let mut links: Vec<(usize, usize, [u8; 2], &Street)> = Vec::new();
        let mut many: HashMap<usize, usize> = HashMap::new();
        for s in streets {
            let by = [s.to[0] - s.from[0], s.to[1] - s.from[1]];
            let n = (by[0].hypot(by[1]) / 20.0).ceil().max(1.0) as usize;
            let mut last = 0;
            for i in 0..=n {
                let at = [0, 1].map(|k| s.from[k] + by[k] * i as f32 / n as f32);
                let there = nodes.iter().position(|o| (o.0[0] - at[0]).hypot(o.0[1] - at[1]) < 0.01);
                let to = there.unwrap_or_else(|| {
                    let region = region_of(at).unwrap();
                    let of = many.entry(region).or_default();
                    nodes.push((at, region, *of));
                    traffic.push(s.traffic);
                    *of += 1;
                    nodes.len() - 1
                });
                traffic[to] = traffic[to].max(s.traffic);
                if i > 0 {
                    links.extend([(last, to, s.lanes, s), (to, last, [s.lanes[1], s.lanes[0]], s)]);
                }
                last = to;
            }
        }
        for id in regions_about([0.0; 2], 4) {
            there(manager + REGIONS + id * 8, 0usize);
            there(manager + NAMES + id * 4, NO_NAME);
        }
        for (n, (&id, &many)) in many.iter().enumerate() {
            let [head, all, to] = [0x1000, 0x2000, 0x10_0000].map(|v| manager + 0x100_0000 * (n + 1) + v);
            there(manager + REGIONS + id * 8, head);
            there(manager + NAMES + id * 4, 7u32);
            there(head, all);
            there(head + 8, many as u16);
            there(head + 0x10, to);
            let mut first = 0;
            for (i, (at, _, k)) in nodes.iter().enumerate().filter(|(_, n)| n.1 == id) {
                let its: Vec<_> = links.iter().filter(|l| l.0 == i).collect();
                let node = all + k * NODE;
                there(node, [0u8; NODE]);
                there(node, [at[0], at[1], z]);
                there(node + 0xC, if its.len() > 2 { JUNCTION } else { 0 });
                there(node + 0x14, [id as u16, *k as u16]);
                there(node + 0x26, first as i16);
                there(node + 0x2C, [its.len() as u8, traffic[i]]);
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

    /// Farther off roads are known up to the first region that is not loaded; out at sea there is none to wait for.
    #[test]
    fn roads_far_off_are_known_so_far() {
        const SEA: usize = 0x5100_0000;
        let street = |from: [f32; 2], to: [f32; 2]| Street { from, to, lanes: [1, 1], width: 3.6, single: false, traffic: 4 };
        network(SEA, &[street([-900.0, 10.0], [900.0, 10.0])], 3.0);
        let mut wide = Wide::default();
        let (roads, reach) = wide.look(SEA, [100.0, 10.0], 1000).unwrap();
        assert!(roads.roads.len() > 170 && reach.about([100.0, 10.0]) == 1024.0 + 10.0 && reach.missing.is_empty());
        assert!(wide.look(SEA, [110.0, 10.0], 1500).is_none() && wide.look(SEA, [110.0, 10.0], 2500).is_none());
        // One of them goes.
        let id = region_of([700.0, 10.0]).unwrap();
        there(SEA + 0x100_0000_0000 + REGIONS + id * 8, 0usize);
        let (fewer, reach) = wide.look(SEA, [110.0, 10.0], 4000).unwrap();
        assert!(fewer.roads.len() < roads.roads.len() && reach.about([110.0, 10.0]) == 512.0 - 110.0 && reach.about([600.0, 10.0]) == 0.0);
        // It comes again, and has no nodes: then all is known.
        let head = SEA + 0x1_0000_0000;
        [0, 8, 0x10].into_iter().for_each(|at| there(head + at, 0usize));
        there(SEA + 0x100_0000_0000 + REGIONS + id * 8, head);
        let (same, reach) = wide.look(SEA, [110.0, 10.0], 6000).unwrap();
        assert!(same.roads.len() == fewer.roads.len() && reach.about([110.0, 10.0]) == 1024.0 + 10.0 && wide.look(SEA, [110.0, 10.0], 8000).is_none());
    }

    /// Two lanes each way from one region into the next: cars are found on their side of it.
    #[test]
    fn cars_are_on_the_lanes_of_the_network() {
        assert_eq!([region_of([500.0, 10.0]), region_of([530.0, 10.0])], [Some(40 * 60 + 30), Some(40 * 60 + 31)]);
        let street = Street { from: [500.0, 10.0], to: [530.0, 10.0], lanes: [2, 2], width: 4.0, single: false, traffic: 8 };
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

    /// As the wheels of most say the lanes lie higher than the network has them; one on a bridge over them, or beside them, says nothing.
    #[test]
    fn lanes_are_as_high_as_wheels_say() {
        network(AT, &[Street { from: [0.0, 0.0], to: [200.0, 0.0], lanes: [1, 1], width: 4.0, single: false, traffic: 8 }], 5.0);
        let mut lanes = Lanes::default();
        lanes.look(AT, [5.0, 0.0, 6.0], 50_000);
        let high = |l: &mut Lanes| l.others().map(|r| (r[0].from[2] * 100.0).round());
        assert_eq!((high(&mut lanes), high(&mut lanes)), (Some(500.0), None));
        let mut said = Vec::new();
        for i in 0..300 {
            let x = 1.0 + (i % 97) as f32 * 2.0;
            said.extend(lanes.rolls([x, -2.0, 5.4 + (i % 11) as f32 * 0.01], [1.0, 0.0]));
            assert!([[x, -2.0, 12.0], [x, -9.0, 5.0]].iter().all(|p| lanes.rolls(*p, [1.0, 0.0]).is_none()));
            assert!(high(&mut lanes) == (i == 31).then_some(545.0), "{i}");
        }
        assert_eq!(said.len(), 2);
        assert!(said[1].starts_with("wheels of traffic are 0.45 m over the lanes of the network, 0.41 to 0.49 m of eight in ten; it is taken to be 0.45 m"), "{said:?}");
        assert!(lanes.is_road([50.0, -2.0, 6.5]) && !lanes.is_road([50.0, -2.0, 4.0]));
    }

    /// Of a one-way road the lanes lie on both sides of the line, and a single track is on it.
    #[test]
    fn lanes_are_where_the_game_puts_them() {
        let of = Road::made([0.0; 3], [10.0, 0.0, 0.0], [2, 0]);
        assert_eq!(of.middles().collect::<Vec<_>>(), [-2.0, 2.0]);
        assert_eq!(Road { back: 1, median: 2.0, ..of }.middles().collect::<Vec<_>>(), [3.0, 7.0]);
        assert_eq!(Road { lanes: 1, back: 1, single: true, ..of }.middles().collect::<Vec<_>>(), [0.0]);
    }

    /// The game's table says which lanes lead over a junction into which; what is not in it, or shut, or not a table, says nothing.
    #[test]
    fn the_table_of_junctions_is_read() {
        const TABLE: usize = 0x5200_0000;
        let (all, lists) = (TABLE + 0x100_0000_0000, TABLE + 0x100_1000_0000);
        let node = |region: u32, i: u32| i << 16 | region;
        // By the game's hash of its number, as it is in its program.
        let hash = |n: u32| {
            let mut h = (n ^ n >> 16).wrapping_mul(0x85EB_CA6B);
            h = (h ^ h >> 13).wrapping_mul(0xC2B2_AE35);
            h ^ h >> 16
        };
        let groups = 4usize;
        there(TABLE + RVA_TURNS, groups as u32);
        there(TABLE + RVA_TURNS + 8, all);
        (0..groups).for_each(|g| there(all + g * GROUP, [0xFFu8; 16]));
        // One in its own group, and one that found that full and is in the next.
        let put = |n: u32, on: usize, slot: usize, comes: usize| {
            let group = all + ((hash(n) >> 7) as usize + on) % groups * GROUP;
            there(group + slot, (hash(n) & 0x7F) as u8);
            there(group + 16 + slot * ENTRY, n);
            there(group + 16 + slot * ENTRY + INTO_IT[0], 2u32);
            there(group + 16 + slot * ENTRY + INTO_IT[1], comes);
        };
        let (first, second) = (node(2430, 7), (0..).map(|i| node(2430, 100 + i)).find(|n| (hash(*n) >> 7) as usize % groups != (hash(node(2430, 7)) >> 7) as usize % groups && ((hash(*n) >> 7) as usize + 1) % groups != (hash(node(2430, 7)) >> 7) as usize % groups).unwrap());
        put(first, 0, 5, lists);
        let full = all + (hash(second) >> 7) as usize % groups * GROUP;
        there(full, [0u8; 16]);
        put(second, 1, 0, lists);
        for (i, (from, lane, ways)) in [(node(2430, 1), 0u8, [(node(2431, 2), 1u8, 0u8), (node(2430, 3), 0, 1)]), (node(2430, 1), 1, [(node(2431, 2), 0, 0), (node(2430, 4), 2, 0)])].into_iter().enumerate() {
            let (c, g) = (lists + i * COMES, lists + 0x1000 + i * 0x400);
            there(c, [0u8; COMES]);
            there(c + COMES_BY[0], from);
            there(c + COMES_BY[1], lane);
            there(c + COMES_BY[2], 2u32);
            there(c + COMES_BY[3], g);
            for (k, (to, lane, shut)) in ways.into_iter().enumerate() {
                there(g + k * GOES, [0u8; GOES]);
                there(g + k * GOES + GOES_TO[0], to);
                there(g + k * GOES + GOES_TO[1], lane);
                there(g + k * GOES + GOES_TO[2], shut);
            }
        }
        let from = node(2430, 1);
        let its = [Turn { from: (from, 0), to: (node(2431, 2), 1) }, Turn { from: (from, 1), to: (node(2431, 2), 0) }, Turn { from: (from, 1), to: (node(2430, 4), 2) }];
        assert_eq!((turns(TABLE, first), turns(TABLE, second)), (its.to_vec(), its.to_vec()));
        assert!(turns(TABLE, node(2430, 8)).is_empty());
        there(TABLE + RVA_TURNS, 3u32);
        assert!(turns(TABLE, first).is_empty());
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
        let street = |y: f32, width: f32, single: bool| Street { from: [-100.0, y], to: [100.0, y], lanes: [1, 1], width, single, traffic: 8 };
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
        let streets: Vec<Street> = (0..5).map(|i| Street { from: at(i), to: at(i + 1), lanes: [1, 1], width: 4.0, single: false, traffic: 8 }).collect();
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
            roads.push(Road { width: 3.9, ..Road::made([x, y, 5.0], [x + turn.cos() * 9.0, y + turn.sin() * 9.0, 5.0], [2, 1]) });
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
