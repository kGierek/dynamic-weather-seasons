//! The prints of people who went along the pavements over the hours. They are not those of anybody about, but laid out with the pavements ([`super`])
//! for all that may ever walk there: each has a rank, and is seen once so many have walked ([`walkers`]), so nothing is laid out anew as that changes.
//! What others tread on later goes again, and where enough of them have trodden ([`Walked::packed`]) several lie over each other till no single one can be told any more ([`Worn`]).
//!
//! People go along both outlines of a pavement, alone or some of them together ([`PARTIES`]), each with his own shoes, stride and gait. Which side of it they are on
//! changes over tens of metres, by a pattern of the map: so they come near each other, cross over and go round bends as wide or as narrow as they like. All over the
//! map there are places where a party comes to the pavement and where it leaves it to one of its sides, and the next one is another. Now and then they stop, and some only
//! go across. The middle of a square they cross in all directions. All of it goes by what is within some metres of a place, so that has the same prints whichever part it is laid out with.

use super::super::feet::PRINT;
use super::super::soles::{Sole, shoe};
use super::*;

/// Who goes there.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Who {
    Man,
    Woman,
    Child,
    Runner,
    Dog,
}
use Who::*;

/// Those who go together: how many of a hundred parties are like that, who each of them is, and how far to the left of the way of all he goes (m).
const PARTIES: [(u32, &[(Who, f32)]); 12] = [
    (28, &[(Man, 0.0)]),
    (25, &[(Woman, 0.0)]),
    (4, &[(Child, 0.0)]),
    (5, &[(Runner, 0.0)]),
    (11, &[(Man, -0.34), (Woman, 0.33)]),
    (6, &[(Woman, -0.31), (Woman, 0.32)]),
    (5, &[(Man, -0.37), (Man, 0.35)]),
    (6, &[(Woman, -0.3), (Child, 0.28)]),
    (3, &[(Man, -0.64), (Woman, 0.02), (Man, 0.66)]),
    (3, &[(Woman, -0.6), (Child, -0.05), (Man, 0.55)]),
    (3, &[(Man, -0.05), (Dog, 0.5)]),
    (1, &[(Woman, 0.0), (Dog, -0.55)]),
];
/// So many parties go along each side of a pavement, one after the other, and so many people have walked on it once all have.
const ALONG: u32 = 8;
const WALKERS: f32 = 24.0;
const TOGETHER: usize = 3;
/// Which side a party is on first goes by the way it faces over so many places ([`Stretch`]) to both sides: there it comes so many walkers earlier than on the
/// average, on the other side as many later, and round a bend that changes bit by bit. By chance a party comes up to so many earlier or later than its turn is.
const SIDES: f32 = 1.4;
const FACES: usize = 6;
const TURNS: f32 = 0.8;
/// Once so many more have walked than its rank says new snow has filled nothing of a print any more but what it had from the start, and before its rank it is not there.
/// For each who walked since somebody trod on it so many steps of 15 more of it are gone.
const COMES: f32 = 1.8;
const TROD: f32 = 0.6;
/// Where most walk two prints of those in each square of a plot, so many each way, are worn out: more soles lie over each other there the more walk, and they run together with those about them
/// ([`Sole::worn`]). The first is once more have walked than it would take to pack the snow there, the second so many later, both up to so many more by chance; and that goes on by one step for each
/// so many more. The others go in what those leave, once so many more have walked, up to so many more by chance. On thin snow with fewer than the last steps of thinness ([`soles::thin`]) it takes
/// as many times more.
const PATCH_IN: usize = 20;
const PATCHES: [f32; 3] = [1.5, 2.0, 0.5];
const IN_PATCHES: [f32; 2] = [4.0, 9.0];
const THIN_ENOUGH: f32 = 5.0;
/// Such a print says so instead of how much new snow is in it from the start: that is so much then (of 15). The second one says one more than the first.
const IS_PATCH: u16 = 14;
const PATCH_OLD: u16 = 3;
/// A rank as a print has it: so many steps for each walker. The last step is after all of them.
const RANKS: f32 = 10.0;

/// A party goes in the one direction or, such a part of all, in the other. It is where the pattern of the map says, which has large lumps and smaller ones: so many m wide,
/// and so much of half the pavement's width; as if it were so far beside it (m), to the side it faces: so the ways along both sides are not the same.
const GO_BACK: f32 = 0.45;
const SWAYS: [[f32; 2]; 2] = [[25.0, 1.35], [9.0, 0.55]];
const AWAY: f32 = 11.0;
/// Each of a party has smaller lumps of his own (m, m), a dog more. Nobody goes nearer to the edge than the last of these (m); where the pavement is narrower to its middle than the
/// first (m) they go behind each other, and side by side from so much more on.
const OWN_WAY: [f32; 2] = [4.3, 0.17];
const DOG_WAY: [f32; 2] = [2.2, 0.3];
const AT_EDGE: f32 = 0.22;
const ABREAST: [f32; 2] = [0.45, 0.7];
/// A party goes along for so many m, up to the second more, as stripes across the map say, and such a part of them has nobody in it. Over the last so many m it goes off to that side of the
/// pavement, or, such a part of all, to the other one: so far, as parts of the way from its edge to its middle.
const GOES_ON: [f32; 2] = [26.0, 70.0];
const NOBODY: f32 = 0.14;
const LEAVES: f32 = 3.6;
const OFF_IT: [f32; 2] = [-0.75, 2.75];
const TO_THE_OTHER: f32 = 0.35;
/// Between two of the places steps are counted from such a part of the parties stops for a moment. And there somebody only goes across, such a part of the time.
const STOPS: f32 = 0.12;
const ACROSS_TOO: f32 = 0.5;

/// A print is off by up to so much, ahead and aside (m), and turned by as much (rad); now and then, in such a part of all, by so many times that.
const OFF: [f32; 3] = [0.045, 0.02, 0.1];
const SLIPS: [f32; 2] = [0.12, 2.3];
/// By what part somebody's steps may get longer or shorter as he goes on.
const PACE: f32 = 0.16;
/// Such a part of all drags his feet: beside each print there is one that is so far back (m) and so many steps of 15 fainter.
const DRAGS: [f32; 3] = [0.08, 0.07, 3.0];

/// The outline is as smooth as the mean of so many of its steps on both sides makes it, three times. Steps are as long as the points are apart.
const EVEN: usize = 5;
/// One with fewer steps is that of something people go round, or too small to walk on.
const LEAST: usize = 130;
/// Every so many points there is a place on it that the way inward is worked out for. Steps are counted from where parts of the ground meet, and between
/// them from places so many points apart, those to the east or those to the north, by which way the outline goes there: so hardly any two are near each other.
const PLACES: i64 = 4;
const COUNTED: i64 = (MANY * SIDE / 4) as i64;
/// A pavement ends where its outline turns round over as much as it is wide and so many points more. From about as far before that as half of that on, and
/// so many points more, nothing on its sides says any more how wide it is: from there people go straight on, no farther than the third (points).
const TURNS_BACK: [f32; 2] = [7.0, 6.0];
const STRAIGHT_ON: f32 = 48.0;
/// Of an outline what is nearer to the edge of what is known is not followed (points), nor a stretch between two ends that is shorter than the second.
const KNOWN: f32 = 20.0;
const SHORT: f32 = 10.0;

/// The snow is packed where so many prints lie about a place, each counting less the farther off it is, down to nothing from the first of these on (m), and the
/// less the nearer the edge of the pavement is, from so many points on; in lumps, more or less by such a part. That is worked out for squares of two by two points, so
/// many across a part of the ground.
const PACKED: [f32; 4] = [0.45, 1.0, 9.0, 0.6];
const PACKS: usize = MANY * SIDE / 2;
/// Half as long as this (m) is the line through a shoe, and what is no farther than the second from that treads on it.
const SHOE: f32 = 0.09;
const TREADS_ON: f32 = 0.085;
/// Prints so far (points) beside the part of the ground count for those on it.
const ABOUT_IT: f32 = 5.0;
/// The pattern of the map ([`wanders`]) has lumps of so many m.
const LUMP: f32 = 96.0 * STEP;

/// The middle of a square is what is so far (points) from any edge. Ways over it lead in each of these directions (rad), so far apart (m) and off by so
/// much more; and they wind by so much, over some 18 m and 7 m (m). One shorter than so many steps is none.
const OPEN: f32 = 19.0;
const ACROSS_IT: [f32; 6] = [0.14, 0.71, 1.18, 1.64, 2.25, 2.83];
const APART: f32 = 1.7;
const WINDS: [f32; 2] = [2.2, 0.5];
const STEPS: usize = 5;

/// In the large picture a print is a dent half as wide as this (m), and so deep: that makes many of them side by side about as dark there on the whole as they are nearer by.
const DENT: [f32; 2] = [0.055, 0.75];
/// Of a paw with less of it than this nothing is said, as it cannot say how much.
const PAW_THERE: f32 = 0.35;

/// How many have walked on a pavement, by how much of its snow is left (of 255).
pub(super) fn walkers(left: u8) -> f32 {
    (1.0 - f32::from(left) / 255.0) * WALKERS
}

/// Whether a print is worn out, and how large it is then ([`Sole::worn`]); or whether nothing is left to be told from the others.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Worn {
    Not,
    Out(u16),
    Away,
}

/// A print on a plot, in 8 bytes: where its middle is (of 4096 parts of the plot's side, east and north, in the upper bits), under the first of these how much new snow is
/// in it from the start (of 15), and under the other how many people the game puts there and, in the lowest bit, whether it is a paw's; which way it points (of 256);
/// its shoe's number, or how large the paw is, and in the lowest bit whether it is a right one; its rank, and that of the next one who treads on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Print {
    at: [u16; 2],
    turn: u8,
    shoe: u8,
    rank: u8,
    over: u8,
}

impl Print {
    /// How much of it is there, by how many have walked on each kind of pavement and how thin the snow is: 0 nothing, 1 all.
    fn there(&self, many: &[f32; KINDS - PEOPLE], thin: u32) -> f32 {
        let many = many[self.people()];
        let come = ((many - self.rank()) / COMES).clamp(0.0, 1.0);
        let old = f32::from(if self.is_patch() { PATCH_OLD } else { self.at[0] & 15 });
        let trod = if thin > 0 { 0.0 } else { (many - f32::from(self.over) / RANKS).max(0.0) * TROD };
        (come * (15.0 - old) - trod).max(0.0) / 15.0
    }

    fn is_patch(&self) -> bool {
        self.at[0] & 15 >= IS_PATCH
    }

    /// Whether it is the second one of its square ([`PATCHES`]).
    fn is_second(&self) -> bool {
        self.at[0] & 15 > IS_PATCH
    }

    /// Whether it is worn out, where so many have walked since the snow would have been packed.
    fn is_worn(&self, since: f32, thin: u32) -> Worn {
        let (chance, later) = (self.by_chance(), if thin > 0 { (THIN_ENOUGH / thin as f32).max(1.0) } else { 1.0 });
        let after = if self.is_patch() { PATCHES[0] * f32::from(u8::from(self.is_second())) + PATCHES[1] * chance } else { IN_PATCHES[0] + IN_PATCHES[1] * chance };
        let more = since / later - after;
        match more > 0.0 && !self.is_paw() {
            false => Worn::Not,
            true if self.is_patch() => Worn::Out((more / PATCHES[2]) as u16),
            true => Worn::Away,
        }
    }

    /// Its middle in points from the plot's corner, and the way it points (east and north).
    fn place(&self) -> ([f32; 2], [f32; 2]) {
        static TURNS: LazyLock<[[f32; 2]; 256]> = LazyLock::new(|| {
            std::array::from_fn(|i| {
                let (sin, cos) = (i as f32 / 256.0 * std::f32::consts::TAU).sin_cos();
                [cos, sin]
            })
        });
        (self.at.map(|v| (f32::from(v >> 4) + 0.5) / 4096.0 * SIDE as f32), TURNS[usize::from(self.turn)])
    }

    /// How many people there are where it is, as the game puts it.
    fn people(&self) -> usize {
        usize::from(self.at[1] >> 1 & 7)
    }

    fn is_right(&self) -> bool {
        self.shoe & 1 != 0
    }

    fn is_paw(&self) -> bool {
        self.at[1] & 1 != 0
    }

    /// How many walk before him who left it.
    pub(super) fn rank(&self) -> f32 {
        f32::from(self.rank) / RANKS
    }

    /// As it is said near the camera, where so much of it is there and by whether it is worn out; up to which distance goes by its place.
    fn said(&self, mid: [f64; 2], there: f32, worn: Worn) -> Option<Sole> {
        let (ahead, of, nearer) = (self.place().1, u16::from(self.shoe >> 1), self.by_chance());
        let laid = || Sole::laid(mid, ahead, self.is_right(), of, 1.0 - there, nearer);
        match worn {
            _ if self.is_paw() => (there >= PAW_THERE).then(|| Sole::laid_paw(mid, ahead, of, nearer)),
            Worn::Not => Some(laid().worn(None)),
            Worn::Out(size) => Some(laid().worn(Some(size))),
            Worn::Away => None,
        }
    }

    /// A number (0 to 1) by its place.
    fn by_chance(&self) -> f32 {
        f32::from((self.at[0] ^ self.at[1]) >> 4 & 63) / 63.0
    }
}

/// A number by chance (0 to 1) for each of these.
fn chance(seed: u32, n: u32) -> f32 {
    let mut v = seed.wrapping_mul(0x9E37_79B1) ^ n.wrapping_mul(0x85EB_CA77);
    v = (v ^ v >> 15).wrapping_mul(0x2C1B_3C6D);
    v = (v ^ v >> 12).wrapping_mul(0x297A_2D39);
    ((v ^ v >> 15) & 0xFFFF) as f32 / 65536.0
}

/// The same for two numbers together.
fn both(a: u32, b: u32) -> u32 {
    (a ^ b.rotate_left(16)).wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x2C1B_3C6D)
}

/// What the prints of one have in common: his shoes or how large his paws are, how long his steps are, how far each foot is beside his way (points), how far outwards it
/// points (rad), how much fainter than the firmest they are (of 15), and whether he drags his feet.
#[derive(Clone, Copy)]
struct Walker {
    who: Who,
    shoe: u16,
    stride: f32,
    beside: f32,
    out: f32,
    faint: f32,
    drags: bool,
}

impl Walker {
    fn new(who: Who, seed: u32) -> Walker {
        let of = |n: u32| chance(seed, 40 + n);
        // The kinds of his soles, how long they are at the least and in how many steps more; then of each the least and how much more it may be.
        let (kinds, [size, sizes], stride, beside, out, faint) = match who {
            Man => ([1, 2, 3, 3], [5, 3], [0.64, 0.18], [0.06, 0.07], [0.03, 0.24], [0.0, 1.6]),
            Woman => ([0, 1, 2, 3], [2, 3], [0.55, 0.13], [0.035, 0.05], [0.0, 0.14], [0.6, 2.0]),
            Child => ([2, 2, 3, 2], [0, 3], [0.40, 0.14], [0.045, 0.03], [0.02, 0.16], [1.0, 2.0]),
            Runner => ([2, 2, 1, 2], [4, 3], [1.02, 0.25], [0.03, 0.04], [0.02, 0.08], [0.0, 1.0]),
            Dog => ([0; 4], [0, 2], [0.27, 0.09], [0.04, 0.02], [0.0; 2], [0.0; 2]),
        };
        let by = |[least, more]: [f32; 2], n: u32| least + more * of(n);
        let size = size + (of(1) * f32::from(sizes)) as u16;
        Walker {
            who,
            shoe: if who == Dog { size } else { shoe(kinds[(of(0) * 4.0) as usize], size) },
            stride: by(stride, 2) / STEP,
            beside: by(beside, 3) / STEP,
            out: by(out, 4),
            // Most went there lately, some longer ago.
            faint: by(faint, 5) + 4.5 * of(6).powi(2),
            drags: of(7) < DRAGS[0] && who != Dog && who != Runner,
        }
    }
}

/// How a party goes: which way the stripes lie across the map between which it goes along, how wide they are (m) and how far off (of them).
struct Party {
    n: u32,
    across: [f32; 2],
    wide: f32,
    off: f32,
}

impl Party {
    fn new(n: u32) -> Party {
        let of = |k: u32| chance(n, 20 + k);
        let (sin, cos) = (of(0) * std::f32::consts::TAU).sin_cos();
        Party { n, across: [cos, sin], wide: GOES_ON[0] + GOES_ON[1] * of(1).powi(2), off: of(2) }
    }

    /// Between which of the stripes a place (m) is, and how far from where they meet (m).
    fn stripe(&self, p: [f32; 2]) -> (u32, f32) {
        let at = (p[0] * self.across[0] + p[1] * self.across[1]) / self.wide + self.off;
        (both(at.floor() as i32 as u32, self.n), at.fract().abs().min(1.0 - at.fract().abs()) * self.wide)
    }

    /// Who the parties are there: nobody, or some of them.
    fn of(stripe: u32) -> &'static [(Who, f32)] {
        let mut left = chance(stripe, 1) * 100.0;
        let those = PARTIES.iter().find(|(many, _)| {
            left -= *many as f32;
            left < 0.0
        });
        those.filter(|_| chance(stripe, 2) >= NOBODY).map_or(&[], |(_, those)| those)
    }
}

/// A print as it is laid out: where it is (points from the first one known), how it is turned (rad), whose, whether a right one, its rank and how much new snow is in it
/// from the start (of 15).
struct Trod {
    at: [f32; 2],
    turn: f32,
    who: Who,
    shoe: u16,
    right: bool,
    rank: f32,
    old: f32,
}

/// Lays out prints on a part of the ground.
struct Laying<'a> {
    /// How far each point of the ground about the part is from the edge of the pavement (0: beside it), and how many are across.
    far: &'a [f32],
    wide: usize,
    /// The first of these points, as they are counted from the middle of the map, and where the part begins there.
    first: [i64; 2],
    own: usize,
    out: Vec<Trod>,
}

/// What is laid out on a part of the ground: the prints, each with the number of its plot there; and after how many walkers each of its points is trodden by enough of them
/// that the snow is packed there ([`PACKED`]), in the steps of a rank, from the south-west on. It has none where there are no prints.
#[derive(Default)]
pub(super) struct Walked {
    pub(super) prints: Vec<(u16, Print)>,
    pub(super) packed: Vec<u8>,
}

/// The prints on a part of the ground; `on`: how many people there are at a point, if a print can be there. See [`Laying`].
pub(super) fn laid(far: &[f32], wide: usize, first: [i64; 2], own: usize, on: &dyn Fn([usize; 2]) -> Option<u8>) -> Walked {
    let (mut all, mut open) = (Laying { far, wide, first, own, out: Vec::new() }, false);
    for sides in all.outlines() {
        let (stretches, is_open) = all.stretches(&sides);
        for s in &stretches {
            (0..ALONG).for_each(|n| all.follow(s, n));
            all.go_across(s);
        }
        open |= is_open;
    }
    if open {
        all.cross();
    }
    all.done(on)
}

/// A stretch of the edge of a pavement that people walk along, from where they can begin to where they cannot go on: places on it about 0.4 m apart, with
/// the pavement on the left.
struct Stretch {
    /// Of each where it is, the way from there to the middle of the pavement (points), and which way that is over some metres.
    places: Vec<[[f32; 2]; 3]>,
    /// The ones steps are counted from, each with a number by where on the map it is; and that of the first place, as there may be none.
    counted: Vec<(usize, u32)>,
    seed: u32,
    /// Whether the pavement ends before the first place and after the last one: then people go straight on over its edge.
    ends: [bool; 2],
    /// It goes round, and its last place is the first again.
    round: bool,
}

impl Laying<'_> {
    /// The outlines of all that is pavement, each as the middles of the points' sides it goes along, one after the other with the pavement on the left (in
    /// halves of a point). Beyond what is known there is none.
    fn outlines(&self) -> Vec<Vec<[i32; 2]>> {
        const TO: [[i32; 2]; 4] = [[1, 0], [0, 1], [-1, 0], [0, -1]];
        let wide = self.wide as i32;
        let is = |[x, y]: [i32; 2]| x >= 0 && y >= 0 && x < wide && y < wide && self.far[(y * wide + x) as usize] > 0.0;
        let mut been = vec![false; self.far.len()];
        let mut all = Vec::new();
        for i in 0..self.far.len() {
            if self.far[i] <= 0.0 || been[i] || i >= self.wide && self.far[i - self.wide] > 0.0 {
                continue;
            }
            let (mut at, mut to, mut sides) = ([i as i32 % wide, i as i32 / wide], 0, Vec::new());
            loop {
                if to == 0 {
                    let i = (at[1] * wide + at[0]) as usize;
                    if been[i] {
                        break; // round it
                    }
                    been[i] = true;
                }
                let [dx, dy] = TO[to];
                sides.push([at[0] * 2 + dx, at[1] * 2 + dy]);
                at = [at[0] + dx, at[1] + dy];
                // The points before it, on the left and on the right.
                let next = |left: bool| {
                    let [sx, sy] = if left { [-dy, dx] } else { [dy, -dx] };
                    is([(2 * at[0] + dx + sx - 1).div_euclid(2), (2 * at[1] + dy + sy - 1).div_euclid(2)])
                };
                to = if !next(true) { (to + 1) % 4 } else if next(false) { (to + 3) % 4 } else { to };
            }
            all.push(sides);
        }
        all
    }

    /// The stretches of an outline that people follow; and whether it is as far from there to the middle somewhere as in a square ([`OPEN`]).
    fn stretches(&self, sides: &[[i32; 2]]) -> (Vec<Stretch>, bool) {
        if sides.len() < LEAST {
            return (Vec::new(), false);
        }
        let (n, even) = (sides.len(), (0..3).fold(sides.to_vec(), |of, _| sums(&of, EVEN)));
        let point = |i: usize| even[i % n].map(|v| v as f32 / (2 * (2 * EVEN + 1).pow(3)) as f32);
        // Where it goes over from every fourth of the points to the next one: these are the same whatever part of the map is laid out.
        let side = |i: usize| {
            let k = usize::from(sides[i][0] % 2 == 0);
            (k, (sides[i][k] - 1).div_euclid(2) as i64 + self.first[k])
        };
        let places: Vec<usize> = (0..n).filter(|i| side(*i).1 % PLACES == 0).collect();
        let at: Vec<[f32; 2]> = places.iter().map(|i| point(*i)).collect();
        let to: Vec<[f32; 2]> = places.iter().map(|i| unit(from_to(point(i + n - EVEN), point(i + EVEN)))).collect();
        // Straight in from the edge as long as that gets farther away: to the middle.
        let half: Vec<[f32; 1]> = at.iter().zip(&to).map(|(at, to)| {
            let mut most = 0.0f32;
            for by in 1..FREE + 4 {
                let far = self.far_at([at[0] - to[1] * by as f32, at[1] + to[0] * by as f32]);
                if far < most - 1.5 {
                    break;
                }
                most = most.max(far);
            }
            [(most - 0.5).max(0.5)]
        }).collect();
        let open = half.iter().any(|[half]| *half > OPEN - 1.5);
        let half = mean(&mean(&half, |_| 3), |_| 2);
        // Round a corner the middle is a wide bend: it may not go back there.
        let all = at.len();
        let middle: Vec<[f32; 2]> = (0..all).map(|i| [at[i][0] - to[i][1] * half[i][0], at[i][1] + to[i][0] * half[i][0]]).collect();
        let bend = |i: usize| (half[i][0] / PLACES as f32).round().max(1.0) as usize;
        let middle = mean(&mean(&middle, bend), |i| bend(i).div_ceil(2));
        let unknown = |i: usize| at[i].iter().any(|v| *v < KNOWN || *v > self.wide as f32 - KNOWN);
        // (An outline also goes along the edge of what is known, which is no end of a pavement.)
        let ends = turns_back(&at, &to, &half, &unknown);
        let counted = |i: usize| {
            let (k, at) = side(places[i]);
            at % (MANY * SIDE) as i64 == 0 || at % COUNTED == 0 && to[i][k].abs() > to[i][1 - k].abs()
        };
        let seed = |i: usize| {
            let [x, y] = [0, 1].map(|k| i64::from(sides[places[i]][k]) + self.first[k] * 2);
            (x as u32).wrapping_mul(0x2C1B_3C6D) ^ (y as u32).wrapping_mul(0x297A_2D39)
        };
        // From one place where nobody goes on to the next; if there is none, all round.
        let stops = |i: usize| ends[i % all] || unknown(i % all);
        let round = !(0..all).any(stops);
        let first = if round { (0..all).find(|i| counted(*i)).unwrap_or(0) } else { (0..all).find(|i| stops(*i)).map_or(0, |i| i + 1) };
        let last = first + all - usize::from(!round);
        let (mut out, mut i) = (Vec::new(), first);
        while i < last {
            let begins = i;
            while i < last && !stops(i) {
                i += 1;
            }
            let own: Vec<usize> = (begins..i + usize::from(round)).map(|i| i % all).collect();
            if own.len() > 2 {
                let inward: Vec<[f32; 2]> = own.iter().map(|i| from_to(at[*i], middle[*i])).collect();
                let faces = |k: usize| {
                    let near = (k.saturating_sub(FACES)..(k + FACES + 1).min(own.len())).map(|k| unit(inward[k]));
                    let sum = near.clone().fold([0.0; 2], |sum, d| [sum[0] + d[0], sum[1] + d[1]]);
                    sum.map(|v| v / near.len() as f32)
                };
                out.push(Stretch {
                    places: (0..own.len()).map(|k| [at[own[k]], inward[k], faces(k)]).collect(),
                    counted: own.iter().enumerate().filter(|(_, i)| counted(**i)).map(|(k, i)| (k, seed(*i))).collect(),
                    seed: seed(own[0]),
                    ends: [begins + all - 1, i].map(|i| !round && !unknown(i % all)),
                    round,
                });
            }
            i += 1;
        }
        (out, open)
    }

    /// Whether a print of who is at a place may be on the part, or lie on one there.
    fn is_about(&self, p: [f32; 2]) -> bool {
        p.iter().all(|v| (-ABOUT_IT..(MANY * SIDE) as f32 + ABOUT_IT).contains(&(v - self.own as f32)))
    }

    fn far_at(&self, p: [f32; 2]) -> f32 {
        let [x, y] = p.map(|v| v.floor() as i64);
        if (0..self.wide as i64).contains(&x) && (0..self.wide as i64).contains(&y) { self.far[y as usize * self.wide + x as usize] } else { 0.0 }
    }

    /// Where a place is on the map (m).
    fn on_map(&self, p: [f32; 2]) -> [f32; 2] {
        [0, 1].map(|k| ((f64::from(p[k]) + self.first[k] as f64) * f64::from(STEP)) as f32)
    }

    /// The prints of one party along a stretch.
    fn follow(&mut self, along: &Stretch, n: u32) {
        const EVERY: usize = 4;
        let (party, last, (sin, cos)) = (Party::new(n), along.places.len() - 1, (n as f32 * 2.4 + 0.5).sin_cos());
        // Of each place where on the map the ways are taken from, between which stripes that is, how far from their ends, and how wide the pavement is there to its middle (m).
        let from: Vec<([f32; 2], u32, f32, f32)> = along.places.iter().map(|[at, inward, faces]| {
            let p = self.on_map([at[0] + inward[0], at[1] + inward[1]]);
            let p = [p[0] + faces[0] * AWAY, p[1] + faces[1] * AWAY];
            let (stripe, ends) = party.stripe(p);
            (p, stripe, ends, (length(*inward) * STEP).max(0.1))
        }).collect();
        if from.iter().all(|f| Party::of(f.1).is_empty()) {
            return;
        }
        // The way of all, worked out for one of so many places, and evenly from one to the next.
        let lumps = |p: [f32; 2], [size, by]: [f32; 2], seed: u32| wanders(p.map(|v| v * LUMP / size), seed) * by;
        let sways: Vec<f32> = (0..=last / EVERY + 1).map(|i| SWAYS.iter().zip(0..).map(|(s, k)| lumps(from[(i * EVERY).min(last)].0, *s, 400 + n * 8 + k)).sum()).collect();
        let sway = |i: usize| sways[i / EVERY] + (sways[i / EVERY + 1] - sways[i / EVERY]) * (i % EVERY) as f32 / EVERY as f32;
        for m in 0..TOGETHER {
            if from.iter().all(|f| Party::of(f.1).len() <= m) {
                continue;
            }
            let way: Vec<[f32; 2]> = along.places.iter().zip(&from).enumerate().map(|(i, ([at, inward, _], (p, stripe, ends, half)))| {
                let (who, aside) = Party::of(*stripe).get(m).copied().unwrap_or((Man, 0.0));
                let by = |k: u32| chance(*stripe, k);
                let aside = aside * ((half - ABREAST[0]) / ABREAST[1]).clamp(0.0, 1.0) * if by(3) < 0.5 { -1.0 } else { 1.0 };
                let own = lumps(*p, OWN_WAY, 402 + n * 8 + m as u32) + if who == Dog { lumps(*p, DOG_WAY, 407 + n * 8) } else { 0.0 };
                let v = 1.0 + (1.0 - AT_EDGE / half).max(0.0) * folded(sway(i) + (own + aside) / half);
                // Where he comes to the pavement or leaves it.
                let on = (ends / LEAVES).clamp(0.0, 1.0);
                let off = OFF_IT[usize::from(by(if self.is_later(&party, *p) { 4 } else { 5 }) < TO_THE_OTHER)];
                let v = off + (v - off) * on * on * (3.0 - 2.0 * on);
                [at[0] + inward[0] * v, at[1] + inward[1] * v]
            }).collect();
            let rank = |i: usize| {
                let (faces, stripe) = (along.places[i][2], from[i].1);
                let turn = (n as f32 + 0.3) * WALKERS / ALONG as f32 + SIDES * (faces[0] * cos + faces[1] * sin) + TURNS * (chance(stripe, 6) - 0.5) * 2.0;
                turn.max(0.1) + 0.2 * m as f32
            };
            self.go(along, &way, n * TOGETHER as u32 + m as u32, &|i| Some((*Party::of(from[i].1).get(m)?, from[i].1)).map(|((who, _), stripe)| (who, stripe, rank(i))));
        }
    }

    /// In which half of its stripe a place is.
    fn is_later(&self, party: &Party, p: [f32; 2]) -> bool {
        ((p[0] * party.across[0] + p[1] * party.across[1]) / party.wide + party.off).rem_euclid(1.0) > 0.5
    }

    /// The prints of one who goes this way along a stretch; `of`: who it is at each place, if there is one, by which number he is known, and his rank.
    fn go(&mut self, along: &Stretch, way: &[[f32; 2]], n: u32, of: &dyn Fn(usize) -> Option<(Who, u32, f32)>) {
        let last = way.len() - 1;
        let mut come = vec![0.0f32; way.len()];
        (0..last).for_each(|i| come[i + 1] = come[i] + length(from_to(way[i], way[i + 1])));
        if come[last] < SHORT && along.ends == [true; 2] {
            return;
        }
        let ahead = |i: usize| unit(from_to(way[i.saturating_sub(1)], way[(i + 1).min(last)]));
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let known = |i: usize| of(i).map(|(who, stripe, _)| (stripe, Walker::new(who, both(stripe, n)), chance(stripe, 7) < GO_BACK));
        // The step he takes after so many points, if he is still the same there. Whether he is, and on the pavement: beyond the end of his way he only goes on as long as it is.
        let step = |all: &mut Self, s: f32, k: i32, seed: u32, (stripe, who, back): (u32, Walker, bool), stops: bool| {
            let (at, d, i) = if s <= 0.0 || s >= come[last] {
                let (i, by) = if s <= 0.0 { (0, s) } else { (last, s - come[last]) };
                let d = unit(from_to(way[i.saturating_sub(3)], way[(i + 3).min(last)]));
                ([way[i][0] + d[0] * by, way[i][1] + d[1] * by], d, i)
            } else {
                let i = come.partition_point(|v| *v <= s) - 1;
                let (t, p, q) = ((s - come[i]) / (come[i + 1] - come[i]), way[i], way[i + 1]);
                let (d, e) = (ahead(i), ahead(i + 1));
                ([mix(p[0], q[0], t), mix(p[1], q[1], t)], unit([mix(d[0], e[0], t), mix(d[1], e[1], t)]), i)
            };
            let Some((_, _, rank)) = of(i).filter(|o| o.1 == stripe) else { return false };
            // (Most of what is known about the part is beyond it.)
            if all.is_about(at) {
                let seed = both(seed, n);
                all.set(&who, (at, if back { d.map(|v| -v) } else { d }, rank), k, seed);
                if stops {
                    all.stop(&who, (at, if back { d.map(|v| -v) } else { d }, rank), seed);
                }
            }
            (0.0..=come[last]).contains(&s) || all.far_at(at) > 0.0
        };
        // How far beyond such a place his first step is, and with which foot, goes by the place: those side by side are not in step there.
        let from = |(i, seed): &(usize, u32)| {
            let stride = known(*i).map_or(1.0, |k| k.1.stride);
            (come[*i] + (chance(*seed, 7) + n as f32 * 0.618_034).fract() * stride, *seed, *i)
        };
        let from: Vec<(f32, u32, usize)> = if along.counted.is_empty() { vec![from(&(0, along.seed))] } else { along.counted.iter().map(from).collect() };
        let foot = |seed: u32| i32::from(chance(seed ^ n, 8) < 0.5);
        let most = |i: usize| if along.ends[i] { STRAIGHT_ON } else { 0.0 };
        // Back from the first of these places, and on from the last.
        if let Some(is) = known(from[0].2) {
            for k in 1.. {
                let s = from[0].0 - k as f32 * is.1.stride;
                if s < -most(0) || !step(self, s, foot(from[0].1) - k, from[0].1, is, false) {
                    break;
                }
            }
        }
        let end = from[from.len() - 1];
        if !(along.round && from.len() > 1) && let Some(is) = known(end.2) {
            for k in 0.. {
                let s = end.0 + k as f32 * is.1.stride;
                if s > come[last] + most(1) || !step(self, s, foot(end.1) + k, end.1, is, false) {
                    break;
                }
            }
        }
        for (&(begins, seed, i), &(ends, other, j)) in from.iter().zip(&from[1..]) {
            let (one, two) = (known(i), known(j));
            // Where he stops, if he does: a party at the same place.
            let stops = both(seed, n / TOGETHER as u32);
            let stop = (chance(stops, 9) < STOPS).then(|| begins + (ends - begins) * chance(stops, 10));
            if let (Some(is), Some(also)) = (one, two) && is.0 == also.0 {
                // From one such place to the next as many steps as make both feet go on by turns, a little longer or shorter ones; and not all of them alike.
                let (many, odd) = ((ends - begins) / is.1.stride, (foot(seed) ^ foot(other)) as f32);
                let many = if many > 3.0 { ((many - odd) * 0.5).round() * 2.0 + odd } else { many.round() };
                let more = (chance(seed ^ n, 11) - 0.5) * PACE;
                for k in 0..many as i32 {
                    let t = k as f32 / many;
                    let s = begins + (ends - begins) * (t + more * (t - t * t));
                    step(self, s, foot(seed) + k, seed, is, stop.is_some_and(|stop| (s..s + is.1.stride).contains(&stop)));
                }
                continue;
            }
            // Another party has its turn between them: each as far as it goes.
            if let Some(is) = one {
                (0..).take_while(|k| begins + *k as f32 * is.1.stride < ends).all(|k| step(self, begins + k as f32 * is.1.stride, foot(seed) + k, seed, is, false));
            }
            if let Some(is) = two {
                (1..).take_while(|k| ends - *k as f32 * is.1.stride > begins).all(|k| step(self, ends - k as f32 * is.1.stride, foot(other) - k, other, is, false));
            }
        }
    }

    /// A step of a walker who is at a place of his way, goes on that way and has that rank there; `k`: which one it is from the place with this seed on.
    fn set(&mut self, who: &Walker, (p, d, rank): ([f32; 2], [f32; 2], f32), k: i32, seed: u32) {
        let of = |n: u32| chance(seed, (k as u32).wrapping_mul(16).wrapping_add(n)) * 2.0 - 1.0;
        let right = k % 2 != 0;
        let off = if of(0) * 0.5 + 0.5 < SLIPS[0] { SLIPS[1] } else { 1.0 };
        // To his left; the right foot a little farther out, and turned out more.
        let (on, left) = (of(1) * OFF[0] * off / STEP, if right { -who.beside * 1.1 } else { who.beside * 0.9 } + of(2) * OFF[1] * off / STEP);
        let at = [p[0] + d[0] * on - d[1] * left, p[1] + d[1] * on + d[0] * left];
        let turn = d[1].atan2(d[0]) + if right { -who.out * 1.2 } else { who.out * 0.8 } + of(3) * OFF[2] * off;
        let old = who.faint + wanders(self.on_map(p).map(|v| v * 1.7), 460) * 1.6 + of(4) * 1.2;
        self.out.push(Trod { at, turn, who: who.who, shoe: who.shoe, right, rank, old });
        if who.drags {
            let [_, back, faint] = DRAGS;
            let by = back / STEP * (1.0 + 0.5 * of(5));
            self.out.push(Trod { at: [at[0] - d[0] * by, at[1] - d[1] * by], turn: turn + of(6) * 0.05, who: who.who, shoe: who.shoe, right, rank, old: old + faint });
        }
    }

    /// He stops there for a moment: his feet side by side, turned to what he looks at, and once or twice more, a little on.
    fn stop(&mut self, who: &Walker, (p, d, rank): ([f32; 2], [f32; 2], f32), seed: u32) {
        if who.who == Dog || who.who == Runner {
            return;
        }
        let of = |n: u32| chance(seed, 900 + n) * 2.0 - 1.0;
        let looks = of(0) * 1.9;
        let (mut at, mut turn) = (p, d[1].atan2(d[0]));
        for k in 1..=2 + (chance(seed, 899) * 1.6) as u32 {
            turn += looks * if k == 1 { 0.75 } else { 0.4 * of(k * 16 + 1) };
            at = [0, 1].map(|i| at[i] + of(k * 16 + 2 + i as u32) * 0.13 * k as f32 / STEP);
            let (sin, cos) = turn.sin_cos();
            for right in [false, true] {
                let n = k * 16 + 4 + u32::from(right) * 4;
                let (left, on) = (if right { -1.0 } else { 1.0 } * (0.095 + 0.03 * of(n)) / STEP, of(n + 1) * 0.06 / STEP);
                let out = if right { -1.0 } else { 1.0 } * (who.out + 0.12 * (1.0 + of(n + 2)));
                self.out.push(Trod { at: [at[0] + cos * on - sin * left, at[1] + sin * on + cos * left], turn: turn + out, who: who.who, shoe: who.shoe, right, rank, old: who.faint + 1.0 + of(n + 3) });
            }
        }
    }

    /// Those who only go across the pavement, from this side of it to the other one.
    fn go_across(&mut self, along: &Stretch) {
        let last = along.places.len() - 1;
        for (i, seed) in &along.counted {
            let of = |n: u32| chance(*seed, 300 + n);
            // From some place between two that steps are counted from, a little on or back as he goes over.
            let (at, slant) = (i + (of(1) * COUNTED as f32 / PLACES as f32) as usize, (of(2) - 0.5) * 2.4);
            if of(0) >= ACROSS_TOO || at + 8 > last || at < 8 {
                continue;
            }
            let who = Walker::new([Man, Woman, Man, Woman, Child][(of(3) * 5.0) as usize], both(*seed, 77));
            let (half, rank) = (length(along.places[at][1]), 0.5 + of(4) * (WALKERS - 2.0));
            let spot = |v: f32| {
                let on = (v - 1.0) * slant * half / PLACES as f32;
                let i = (at as f32 + on).clamp(0.0, last as f32 - 0.001);
                let (a, b, t) = (along.places[i as usize], along.places[i as usize + 1], i.fract());
                [0, 1].map(|k| (a[0][k] + a[1][k] * v) * (1.0 - t) + (b[0][k] + b[1][k] * v) * t)
            };
            let (from, to) = (spot(-0.2), spot(2.2));
            let (long, back) = (length(from_to(from, to)), of(5) < 0.5);
            for k in 0..(long / who.stride) as i32 {
                let v = 2.4 * (k as f32 + of(6)) * who.stride / long - 0.2;
                let (p, d) = (spot(v), unit(from_to(spot(v - 0.1), spot(v + 0.1))));
                if self.is_about(p) {
                    self.set(&who, (p, if back { d.map(|v| -v) } else { d }, rank), k, both(*seed, 78));
                }
            }
        }
    }

    /// The ways over the middles of squares, from one side to the other.
    fn cross(&mut self) {
        let mut open = [[f32::MAX, f32::MIN]; 2];
        for (y, row) in self.far.chunks_exact(self.wide).enumerate() {
            if let Some(x) = row.iter().position(|v| *v >= OPEN) {
                let last = row.iter().rposition(|v| *v >= OPEN).unwrap_or(x);
                open = [[open[0][0].min(x as f32), open[0][1].max(last as f32)], [open[1][0].min(y as f32), y as f32]];
            }
        }
        if open[0][0] > open[0][1] {
            return;
        }
        let first = self.first.map(|v| v as f64);
        for (n, turn) in ACROSS_IT.into_iter().enumerate() {
            let (sin, cos) = f64::from(turn).sin_cos();
            // How far along and beside the way the corners are, from the middle of the map (points).
            let corners = [0, 1, 2, 3].map(|i| [f64::from(open[0][i % 2]) + first[0], f64::from(open[1][i / 2]) + first[1]]);
            let ends = |of: &dyn Fn([f64; 2]) -> f64| corners.iter().fold([f64::MAX, f64::MIN], |[lo, hi], c| [lo.min(of(*c)), hi.max(of(*c))]);
            let ([from, to], [right, left]) = (ends(&|[x, y]| x * cos + y * sin), ends(&|[x, y]| y * cos - x * sin));
            let apart = f64::from(APART / STEP);
            for i in (right / apart).floor() as i64 - 1..=(left / apart).ceil() as i64 + 1 {
                let seed = both(i as i32 as u32, 1000 + n as u32);
                let who = Walker::new([Man, Woman, Man, Woman, Child, Runner][(chance(seed, 5) * 6.0) as usize], seed);
                let (beside, rank) = ((i as f64 + f64::from(chance(seed, 2))) * apart, 0.5 + chance(seed, 3) * (WALKERS - 2.0));
                let (stride, back) = (f64::from(who.stride), chance(seed, 1) < 0.5);
                let begins = f64::from(chance(seed, 4)) * stride;
                // Where he is after so many steps, from the first point that is known.
                let spot = |k: i64| {
                    let along = begins + k as f64 * stride;
                    let p = [along * cos - beside * sin, along * sin + beside * cos];
                    let at = p.map(|v| (v * f64::from(STEP)) as f32);
                    let wind = f64::from((wanders(at.map(|v| v * 0.62), 340 + n as u32) * WINDS[0] + wanders(at.map(|v| v * 1.6), 350 + n as u32) * WINDS[1]) / STEP);
                    [(p[0] - sin * wind - first[0]) as f32, (p[1] + cos * wind - first[1]) as f32]
                };
                // Each stretch of it that is in the open; how far that goes beyond what is known does not count.
                let mut steps: Vec<(i64, [f32; 2])> = Vec::new();
                let mut whole = false;
                let set = |all: &mut Self, steps: &[(i64, [f32; 2])], whole: bool| {
                    if steps.len() >= STEPS || whole {
                        for (k, p) in steps {
                            let d = unit(from_to(spot(k - 1), spot(k + 1)));
                            all.set(&who, (*p, if back { d.map(|v| -v) } else { d }, rank), *k as i32, seed);
                        }
                    }
                };
                for k in (from / stride).floor() as i64 - 1..=(to / stride).ceil() as i64 + 1 {
                    let p = spot(k);
                    let is_known = p.iter().all(|v| (1.0..self.wide as f32 - 1.0).contains(v));
                    if is_known && self.far_at(p) >= OPEN {
                        steps.push((k, p));
                        continue;
                    }
                    set(self, &steps, whole || !is_known);
                    (steps, whole) = (Vec::new(), !is_known);
                }
                set(self, &steps, whole);
            }
        }
    }

    /// All that is on the part of it. Who treads on whose print comes from those about it, and where the snow gets packed from how many are about each place.
    fn done(self, on: &dyn Fn([usize; 2]) -> Option<u8>) -> Walked {
        // Squares of four points, with two more on each side: which prints are in each.
        const ROW: usize = MANY * SIDE / 4 + 4;
        if self.out.is_empty() {
            return Walked::default();
        }
        let own = |p: [f32; 2]| p.map(|v| v - self.own as f32);
        let square = |p: [f32; 2]| own(p).map(|v| ((v / 4.0) + 2.0).clamp(0.0, ROW as f32 - 1.0) as usize);
        let mut begins = vec![0u32; ROW * ROW + 1];
        let at: Vec<usize> = self.out.iter().map(|t| square(t.at)).map(|[x, y]| y * ROW + x).collect();
        at.iter().for_each(|i| begins[i + 1] += 1);
        (0..ROW * ROW).for_each(|i| begins[i + 1] += begins[i]);
        let (mut next, mut all) = (begins.clone(), vec![0u32; at.len()]);
        at.iter().zip(0..).for_each(|(i, n)| {
            all[next[*i] as usize] = n;
            next[*i] += 1;
        });
        // Whether one comes down on another: some of it is as near to the middle of that as half a shoe is wide.
        let ways: Vec<[f32; 2]> = self.out.iter().map(|t| [t.turn.cos(), t.turn.sin()]).collect();
        let on_it = |a: usize, b: usize| {
            let (off, [cos, sin], [c, s], half) = (from_to(self.out[a].at, self.out[b].at), ways[a], ways[b], SHOE / STEP);
            off[0] * off[0] + off[1] * off[1] < (2.0 * half + TREADS_ON / STEP).powi(2) && [-half, 0.0, half].iter().any(|by| {
                let q = [off[0] + c * by, off[1] + s * by];
                let on = (q[0] * cos + q[1] * sin).clamp(-half, half);
                (q[0] - cos * on).powi(2) + (q[1] - sin * on).powi(2) < (TREADS_ON / STEP).powi(2)
            })
        };
        let mut laid = Walked { packed: self.packed(), ..Walked::default() };
        for (n, (t, i)) in self.out.iter().zip(&at).enumerate() {
            let [x, y] = t.at.map(|v| v.floor() as i64);
            if ![x, y].iter().all(|v| (0..self.wide as i64).contains(v)) || self.far[y as usize * self.wide + x as usize] <= 0.0 {
                continue;
            }
            let from = [x, y].map(|v| v - self.own as i64);
            let Some(people) = from.iter().all(|v| (0..(MANY * SIDE) as i64).contains(v)).then(|| on([x as usize, y as usize])).flatten() else { continue };
            let about = [i - ROW, *i, i + ROW].into_iter().flat_map(|i| &all[begins[i - 1] as usize..begins[i + 2] as usize]).map(|o| *o as usize);
            let over = about.filter(|o| self.out[*o].who != Dog && self.out[*o].rank > t.rank + 0.5 && on_it(n, *o)).map(|o| self.out[o].rank).fold(f32::MAX, f32::min);
            let [px, py] = from.map(|v| v as usize / SIDE);
            let place = own(t.at).map(|v| ((v / SIDE as f32).rem_euclid(1.0) * 4096.0) as u16 % 4096 << 4);
            let steps = |rank: f32| (rank * RANKS).round().clamp(0.0, 255.0) as u8;
            laid.prints.push(((py * MANY + px) as u16, Print {
                at: [place[0] | t.old.round().clamp(0.0, 13.0) as u16, place[1] | u16::from(people & 7) << 1 | u16::from(t.who == Dog)],
                turn: (t.turn / std::f32::consts::TAU * 256.0).round().rem_euclid(256.0) as u8,
                shoe: (t.shoe << 1) as u8 | u8::from(t.right),
                rank: steps(t.rank),
                over: steps(over),
            }));
        }
        // Which of them are to be patches: that goes by where they are alone.
        const ROWS: usize = MANY * PATCH_IN;
        let mut patches = vec![[(u32::MAX, 0usize); 2]; ROWS * ROWS];
        for (i, (plot, p)) in laid.prints.iter().enumerate().filter(|(_, (_, p))| !p.is_paw()) {
            let [u, v] = p.at.map(|v| usize::from(v >> 4) * PATCH_IN / 4096);
            let [first, second] = &mut patches[(usize::from(*plot) / MANY * PATCH_IN + v) * ROWS + usize::from(*plot) % MANY * PATCH_IN + u];
            let one = (mixed(u32::from(p.at[0] >> 4), u32::from(p.at[1] >> 4), 77), i);
            *second = one.max(*first).min(*second);
            *first = one.min(*first);
        }
        for [first, second] in patches {
            [(first, 0), (second, 1)].into_iter().filter(|((by, _), _)| *by < u32::MAX).for_each(|((_, i), later)| laid.prints[i].1.at[0] = laid.prints[i].1.at[0] & !15 | IS_PATCH + later);
        }
        laid
    }

    /// After how many walkers the snow is packed in each square of two by two points ([`PACKED`]), in the steps of a rank.
    fn packed(&self) -> Vec<u8> {
        const PARTS: usize = 8;
        const EACH: f32 = WALKERS / PARTS as f32;
        // How much is trodden about the middle of each, by whom.
        let mut trod = vec![[0u16; PARTS]; PACKS * PACKS];
        let reach = PACKED[0] / STEP;
        for t in self.out.iter().filter(|t| t.who != Dog) {
            let [x, y] = t.at.map(|v| v - self.own as f32);
            let ends = |v: f32| [((v - reach) * 0.5 - 0.5).ceil().max(0.0) as usize, ((v + reach) * 0.5 + 0.5).floor().clamp(0.0, PACKS as f32) as usize];
            let ([x0, x1], [y0, y1], part) = (ends(x), ends(y), ((t.rank / EACH) as usize).min(PARTS - 1));
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let off = ((sx * 2) as f32 + 1.0 - x).powi(2) + ((sy * 2) as f32 + 1.0 - y).powi(2);
                    let near = (1.0 - off / (reach * reach)).max(0.0);
                    trod[sy * PACKS + sx][part] += (near * near * 256.0) as u16;
                }
            }
        }
        let after = |(n, parts): (usize, &[u16; PARTS])| {
            if *parts == [0; PARTS] {
                return 255;
            }
            // The less the nearer it is to the edge, and here more than there.
            let at = [n % PACKS, n / PACKS].map(|v| (self.own + v * 2) as f32 + 1.0);
            let by = (self.far_at(at) / PACKED[2]).min(1.0) * (1.0 + PACKED[3] * wanders(self.on_map(at).map(|v| v * 3.4), 470));
            let mut sum = 0.0;
            for (n, one) in parts.iter().map(|v| f32::from(*v) / 256.0 * by).enumerate() {
                if sum + one >= PACKED[1] {
                    return ((n as f32 + (PACKED[1] - sum) / one) * EACH * RANKS).min(254.0) as u8;
                }
                sum += one;
            }
            255
        };
        trod.iter().enumerate().map(after).collect()
    }
}

impl Walked {
    /// After how many walkers the snow is packed at a point of the part, in the steps of a rank (255: never).
    pub(super) fn packed_at(&self, p: [usize; 2]) -> u8 {
        if self.packed.is_empty() {
            return 255;
        }
        // Between the middles of the squares, which lie between two points.
        let [(x, u), (y, v)] = p.map(|v| (v as f32 * 0.5 - 0.25).clamp(0.0, PACKS as f32 - 1.0)).map(|v| (v as usize, v.fract()));
        let of = |x: usize, y: usize| f32::from(self.packed[y.min(PACKS - 1) * PACKS + x.min(PACKS - 1)]);
        ((of(x, y) * (1.0 - u) + of(x + 1, y) * u) * (1.0 - v) + (of(x, y + 1) * (1.0 - u) + of(x + 1, y + 1) * u) * v).max(1.0) as u8
    }
}

/// Which places of an outline are where the pavement ends ([`TURNS_BACK`]): it turns to the left there, and comes back beside itself.
fn turns_back(at: &[[f32; 2]], to: &[[f32; 2]], half: &[[f32; 1]], unknown: &dyn Fn(usize) -> bool) -> Vec<bool> {
    let (n, mut all) = (at.len(), vec![false; at.len()]);
    let gaps: Vec<f32> = (0..n).map(|i| length(from_to(at[i], at[(i + 1) % n]))).collect();
    // How many places on along it, or back, it is so far.
    let on = |i: usize, far: f32, back: bool| {
        let (mut by, mut went) = (0, 0.0);
        while went < far && by < n / 2 {
            went += gaps[if back { i + n - by - 1 } else { i + by } % n];
            by += 1;
        }
        by
    };
    for i in (0..n).filter(|i| !unknown(*i)) {
        let far = half[i][0] + TURNS_BACK[0];
        let (a, b) = (to[(i + n - on(i, far, true)) % n], to[(i + on(i, far, false)) % n]);
        if a[0] * b[0] + a[1] * b[1] < -0.5 && a[0] * to[i][1] - a[1] * to[i][0] > 0.0 {
            let far = half[i][0] * 2.0 + TURNS_BACK[1];
            (n + i - on(i, far, true)..=n + i + on(i, far, false)).for_each(|k| all[k % n] = true);
        }
    }
    all
}

/// Each of these with the sum of so many before and after it, round and round. (In whole numbers: so it is the same wherever the first is.)
fn sums(of: &[[i32; 2]], by: usize) -> Vec<[i32; 2]> {
    let n = of.len();
    let mut sum = (n - by..=n + by).fold([0; 2], |sum, i| [0, 1].map(|k| sum[k] + of[i % n][k]));
    (0..n).map(|i| {
        let (now, next, last) = (sum, of[(i + by + 1) % n], of[(i + n - by) % n]);
        sum = [0, 1].map(|k| sum[k] + next[k] - last[k]);
        now
    }).collect()
}

/// Each with the mean of so many before and after it, round and round.
fn mean<const N: usize>(of: &[[f32; N]], by: impl Fn(usize) -> usize) -> Vec<[f32; N]> {
    let n = of.len();
    (0..n).map(|i| {
        let by = by(i).min((n - 1) / 2);
        let (mut sum, mut at) = ([0.0; N], (i + n - by) % n);
        for _ in 0..=by * 2 {
            sum.iter_mut().zip(of[at]).for_each(|(s, v)| *s += v);
            at = if at + 1 == n { 0 } else { at + 1 };
        }
        sum.map(|v| v / (by * 2 + 1) as f32)
    }).collect()
}

/// Such a number between -1 and 1: what goes beyond comes back, bit by bit, and there are more about the middle.
fn folded(v: f32) -> f32 {
    let t = (v + 1.0).rem_euclid(4.0);
    let t = if t < 2.0 { t - 1.0 } else { 3.0 - t };
    t * (0.72 + 0.28 * t * t)
}

fn from_to(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [b[0] - a[0], b[1] - a[1]]
}

fn length(d: [f32; 2]) -> f32 {
    d[0].hypot(d[1])
}

fn unit(d: [f32; 2]) -> [f32; 2] {
    let long = length(d).max(1e-6);
    d.map(|v| v / long)
}

// ---- How they are seen ----------------------------------------------------------------------------------------------------

/// How many have walked on each kind of pavement.
fn many(left: &Left) -> [f32; KINDS - PEOPLE] {
    std::array::from_fn(|i| walkers(left.0[PEOPLE + i]))
}

impl Sheet {
    /// Draws the prints on these plots within the clip; the blocks that have others by that. The small picture has them as it has those of all shoes: near the
    /// camera they are said in words instead ([`Ruts::soles`]).
    pub(super) fn trodden(&mut self, plots: &[Arc<Plot>], left: &Left) -> Vec<usize> {
        const HALF: f32 = (PRINT[1] - PRINT[0]) * 0.5 / STEP;
        let (many, mut blocks) = (many(left), Vec::new());
        let most = many.iter().fold(0.0f32, |a, b| a.max(*b));
        let begins = self.begins();
        let Sheet { from, side, clip, sole, deep, cover, height, marked, any, thin, .. } = self;
        let (side, row, corner) = (*side, *side / 4, from.map(|v| (v / (STEP * 4.0)).round() as i64 * 4));
        // (Of what is pressed in the large picture nothing is seen before it is so deep.)
        let (near, thin) = (!sole.is_empty(), *thin);
        // (Of thin snow some is gone there, in the large picture too.)
        let (to, least) = if near { (sole, 0.0) } else if thin > 0 { (cover, 0.0) } else { (deep, AFAR[0][0]) };
        // Rows go south.
        let clip = clip.map(|v| v as f32);
        let (first, last) = ([clip[0], clip[2]], [clip[1], clip[3]]);
        for p in plots {
            let west = (i64::from(p.at[0]) * SIDE as i64 - corner[0]) as f32 - 0.5;
            let south = side as f32 - 0.5 - (i64::from(p.at[1]) * SIDE as i64 - corner[1]) as f32;
            if west - 3.0 > last[0] || west + SIDE as f32 + 3.0 < first[0] || south + 3.0 < first[1] || south - SIDE as f32 - 3.0 > last[1] {
                continue;
            }
            for print in p.prints.iter().take_while(|p| p.rank() < most) {
                // (A paw leaves no dent that is seen from farther off.)
                let there = print.there(&many, thin);
                if print.is_paw() || there == 0.0 {
                    continue;
                }
                let ([u, v], [dx, dy]) = print.place();
                let ([x, y], d) = ([west + u, south - v], [dx, -dy]);
                let Some(z) = p.high([u, v]).map(u64::from) else { continue };
                // As much of it as is seen of one that new snow fills up, or that others tread on.
                let mid = [(p.at[0], u), (p.at[1], v)].map(|(at, by)| (i64::from(at) * SIDE as i64) as f64 + f64::from(by));
                let worn = print.is_worn(p.packed_since(print, &many), thin);
                let Some(sole) = print.said(mid, there, worn).filter(|_| !(print.is_second() && matches!(worn, Worn::Out(_)))) else { continue };
                let (left, firm, over) = (filled(there), (thin > 0).then(|| (sole.firm(begins), thin)), sole.over(begins));
                // How far from its line that ends.
                let reach = if near || thin > 0 || sole.is_worn() { sole.dented() - HALF * STEP } else { DENT[0] + PRESS * (0.5 - least / left) } / STEP;
                let by = d.map(|v| v.abs() * HALF + reach);
                if x + by[0] < first[0] || x - by[0] > last[0] || y + by[1] < first[1] || y - by[1] > last[1] {
                    continue;
                }
                let [[x0, x1], [y0, y1]] = [(x, 0), (y, 1)].map(|(v, i)| [(v - by[i]).ceil().max(first[i]) as usize, (v + by[i]).floor().min(last[i]) as usize]);
                for (py, px) in (y0..=y1).flat_map(|py| (x0..=x1).map(move |px| (py, px))) {
                    let off = [px as f32 - x, py as f32 - y];
                    let at = [off[0] * d[0] + off[1] * d[1], off[0] * d[1] - off[1] * d[0]];
                    let off = (at[0].abs() - HALF).max(0.0).hypot(at[1]);
                    if off >= reach {
                        continue;
                    }
                    let (i, block, at) = (py * side + px, py / 4 * row + px / 4, at.map(|v| v * STEP));
                    // (Of thin snow the points say where the ground is hard, in the small picture.)
                    let deep = if near {
                        let hard = to[i] & 1;
                        sole.leaves(at, firm.filter(|_| hard == 0), over.as_ref()) & !1 | hard
                    } else if firm.is_some() {
                        less(255, sole.leaves(at, firm, over.as_ref()))
                    } else if sole.is_worn() {
                        sole.leaves(at, None, over.as_ref())
                    } else {
                        pressed_at(off * STEP - DENT[0], left)
                    };
                    if deep >= to[i] || lies_over(z, height[block]) || lies_over(height[block], z) {
                        continue;
                    }
                    (to[i], marked[block], *any) = (deep, true, true);
                    if height[block] & 0xFFFF == 0 {
                        height[block] = z;
                    }
                    if blocks.last() != Some(&block) {
                        blocks.push(block);
                    }
                }
            }
        }
        blocks
    }
}

/// How deep a dent is of which so much is there yet, as a part of how deep one can be.
fn filled(there: f32) -> f32 {
    let least = SEEN / deepest(DENT[0]);
    least + (DENT[1] - least) * there
}

impl Plot {
    /// How many have walked since the snow was packed where a print is (0: it is not yet).
    fn packed_since(&self, print: &Print, many: &[f32; KINDS - PEOPLE]) -> f32 {
        let [u, v] = print.place().0.map(|v| v as usize);
        let after = self.blocks.get(usize::from(self.index[v / 4 * ACROSS + u / 4])).and_then(|b| self.point(b, v % 4 * 4 + u % 4)).map_or(255, |(_, after)| after);
        (many[print.people()] - f32::from(after) / RANKS).max(0.0)
    }

    /// How high it is at a place (points from its corner), as [`height_key`] has it.
    fn high(&self, [u, v]: [f32; 2]) -> Option<u16> {
        self.blocks.get(usize::from(self.index[v as usize / 4 * ACROSS + u as usize / 4])).map(|b| b.z)
    }
}

impl Ruts {
    /// The prints no farther than that (m) from a place, for who is so high ([`Level::of`]): those first of which the most is there.
    pub(in super::super) fn soles(&self, mid: [f32; 2], far: f32, seen: u16) -> Vec<Sole> {
        let (many, thin) = (many(&self.left), thin_at(mid));
        let mut all: Vec<(f32, Sole)> = Vec::new();
        for p in self.around(mid.map(|v| v - far), far * 2.0) {
            let corner = p.at.map(|v| i64::from(v) * SIDE as i64);
            for print in &p.prints {
                let (since, [u, v]) = (p.packed_since(print, &many), print.place().0);
                let there = print.there(&many, thin);
                let Some(z) = p.high([u, v]).filter(|_| there > 0.0) else { continue };
                let at = [corner[0] as f64 + f64::from(u), corner[1] as f64 + f64::from(v)];
                let Some(sole) = print.said(at, there, print.is_worn(since, thin)).map(|s| s.below(Level::below(seen, u64::from(z)))) else { continue };
                if sole.off(mid) < far && !self.is_hidden(&p, [u, v], seen) {
                    // (Those that are worn out are seen over all else there. On thin snow the order is the same at any time, or others would be left out for lack of room as people walk on.)
                    let after = if sole.is_worn() { -1.0 } else if thin > 0 { f32::from(print.at[0] & 15) + print.rank() / 256.0 } else { 1.0 - there };
                    all.push((after, sole));
                }
            }
        }
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.into_iter().map(|(_, s)| s).collect()
    }

    /// Whether at a place of a plot (points from its corner) the pictures show another level, for who is so high (0: not known: then the uppermost).
    fn is_hidden(&self, plot: &Plot, [u, v]: [f32; 2], seen: u16) -> bool {
        let Some(own) = plot.high([u, v]) else { return true };
        self.plots.iter().filter_map(|p| p.get(&plot.at)?.high([u, v])).filter(|other| lies_over(u64::from(*other), u64::from(own)) || lies_over(u64::from(own), u64::from(*other))).any(|other| {
            let is_upper = seen == 0 || seen >= ((u32::from(own) + u32::from(other)) / 2) as u16;
            is_upper != (own > other)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::made::{BASE, left_at, paved, street};
    use super::super::paths::made::{along, meshes};
    use super::super::roads::made::Street;
    use super::super::super::soles::{RIGHT, SOLE, long};
    use super::*;

    /// A print, where on the map it is (points), and which way it points.
    struct There {
        at: [f64; 2],
        ahead: [f32; 2],
        print: Print,
    }

    impl There {
        /// The same in m.
        fn p(&self) -> [f32; 2] {
            self.at.map(|v| (v * f64::from(STEP)) as f32)
        }
    }

    fn all(r: &Ruts) -> Vec<There> {
        r.plots.iter().flat_map(HashMap::values).flat_map(|p| p.prints.iter().map(move |print| {
            let (at, ahead) = print.place();
            There { at: [0, 1].map(|i| f64::from(p.at[i]) * SIDE as f64 + f64::from(at[i])), ahead, print: *print }
        })).collect()
    }

    fn laid_out(streets: &[Street], walks: &[(u8, Vec<[f32; 3]>)]) -> Ruts {
        paved(streets, walks, [64.0; 2], 90.0)
    }

    /// Of a pavement 120 m long all prints: how far along it and to the left of its middle each is, and which way it points, seen like that.
    fn seen_along(from: [f32; 2], to: [f32; 2], wide: f32) -> (f32, Vec<([f32; 2], [f32; 2], There)>) {
        let (long, d) = (length(from_to(from, to)), unit(from_to(from, to)));
        let turned = |v: [f32; 2]| [v[0] * d[0] + v[1] * d[1], v[1] * d[0] - v[0] * d[1]];
        (long, all(&laid_out(&[], &along(from, to, wide, 0.1, 3))).into_iter().map(|l| (turned(from_to(from, l.p())), turned(l.ahead), l)).collect())
    }

    /// Who walks along a pavement leaves one print after the other, left and right by turns, as far apart as his steps are long, all of the same shoe and pointing the
    /// way he goes, his toes a little outwards; over the borders of the parts of the ground, too. Some go the one way and some the other.
    #[test]
    fn walkers_leave_one_print_after_the_other() {
        let (mut walked, mut back, mut steps) = (0, 0, [0; 2]);
        for (from, to) in [([4.0, 30.0], [124.0, 30.0]), ([20.0, 5.0], [80.0, 120.0]), ([70.0, 122.0], [71.0, 6.0]), ([10.0, 100.0], [118.0, 25.0f32])] {
            // Those of one have the same rank and shoe on a straight way.
            let mut by_walker: HashMap<(u8, u8), Vec<([f32; 2], [f32; 2], There)>> = HashMap::new();
            seen_along(from, to, 2.6).1.into_iter().filter(|l| !l.2.print.is_paw() && l.1[0].abs() > 0.8).for_each(|l| by_walker.entry((l.2.print.rank, l.2.print.shoe >> 1)).or_default().push(l));
            for v in by_walker.values_mut().filter(|v| v.len() > 24) {
                v.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
                let is_back = v[0].1[0] < 0.0;
                if v.iter().any(|l| (l.1[0] < 0.0) != is_back) {
                    continue; // two of them by chance
                }
                let next: Vec<_> = v.windows(2).filter(|w| w[1].0[0] - w[0].0[0] < 1.8).collect();
                let by_turns = next.iter().filter(|w| w[0].2.print.is_right() != w[1].2.print.is_right()).count() as f32 / next.len() as f32;
                if by_turns < 0.8 {
                    continue; // he drags his feet, or is two
                }
                let mut gaps: Vec<f32> = next.iter().map(|w| w[1].0[0] - w[0].0[0]).collect();
                gaps.sort_by(f32::total_cmp);
                let usual = gaps[gaps.len() / 2];
                assert!((0.36..1.35).contains(&usual), "{gaps:?}");
                steps[0] += gaps.len();
                steps[1] += gaps.iter().filter(|g| (*g - usual).abs() < 0.3 * usual).count();
                // The one between two of the other foot is to the right of these if it is a right one, as he looks; and his toes point outwards.
                let to_right = |right: bool| if right != is_back { -1.0 } else { 1.0 };
                let aside = v.windows(3).filter(|w| w[2].0[0] - w[0].0[0] < 2.6).map(|w| (w[1].0[1] - (w[0].0[1] + w[2].0[1]) * 0.5) * to_right(w[1].2.print.is_right()));
                let (sum, many) = aside.fold((0.0, 0), |(sum, n), v| (sum + v, n + 1));
                assert!((0.04..0.32).contains(&(sum / many as f32)), "{} {many}", sum / many as f32);
                assert!(v.iter().map(|l| l.1[1] * to_right(l.2.print.is_right())).sum::<f32>() / v.len() as f32 > -0.02);
                walked += 1;
                back += usize::from(is_back);
            }
        }
        assert!(walked > 30 && (walked / 5..walked * 4 / 5).contains(&back), "{walked} {back}");
        // (Now and then two that are told apart by nothing are taken for one.)
        assert!(steps[1] * 5 > steps[0] * 4, "{steps:?}");
    }

    /// No two of those who walk near each other are alike, and they keep to no lanes: over some metres each strip along a pavement has some prints, and none has many
    /// more than the others; elsewhere other ones have more. Some are of paws, some lie across, and some come from its sides.
    #[test]
    fn walkers_are_not_alike_and_keep_to_no_lanes() {
        let (long, of) = seen_along([4.0, 30.0], [124.0, 30.0], 2.6);
        // As many as there were when each walked from the one end to the other.
        assert!((20.0..38.0).contains(&(of.len() as f32 / long)), "{}", of.len());
        let shoes = |of: &mut dyn Iterator<Item = &([f32; 2], [f32; 2], There)>| of.filter(|l| !l.2.print.is_paw()).map(|l| l.2.print.shoe >> 1).collect::<std::collections::HashSet<_>>().len();
        assert!(shoes(&mut of.iter()) > 12, "{}", shoes(&mut of.iter()));
        let (mut most, mut before) = (Vec::new(), [0usize; 8]);
        for part in 0..12 {
            let own: Vec<_> = of.iter().filter(|l| (part as f32 * 10.0..part as f32 * 10.0 + 10.0).contains(&l.0[0])).collect();
            assert!(shoes(&mut own.iter().copied()) > 3, "{part}");
            let mut strips = [0usize; 8];
            own.iter().for_each(|l| strips[(((l.0[1] + 1.2) / 0.3) as usize).min(7)] += 1);
            assert!(strips.iter().all(|n| *n > 0 && *n * 3 < own.len()), "{part}: {strips:?}");
            most.push((0..8).max_by_key(|i| strips[*i]).unwrap());
            assert!(strips.iter().zip(before).map(|(a, b)| a.abs_diff(b)).sum::<usize>() > 12, "{part}: {strips:?} {before:?}");
            before = strips;
        }
        most.sort_unstable();
        most.dedup();
        assert!(most.len() > 3, "{most:?}");
        let (paws, across) = (of.iter().filter(|l| l.2.print.is_paw()).count(), of.iter().filter(|l| l.1[0].abs() < 0.6).count());
        assert!(paws * 6 < of.len() && across * 40 > of.len() && across * 5 < of.len(), "{paws} {across} of {}", of.len());
        // Nearly to its edges, and not beyond.
        assert!(of.iter().all(|l| l.0[1].abs() < 1.36) && of.iter().filter(|l| l.0[1].abs() > 1.05).count() * 40 > of.len());
    }

    /// Trails go round a bend on the pavement; and in the middle of a square people go in all directions.
    #[test]
    fn trails_go_round_bends_and_over_squares() {
        let round = |i: f32| [40.0 + 34.0 * (i * 7.5).to_radians().cos(), 40.0 + 34.0 * (i * 7.5).to_radians().sin()];
        // (Through four parts of the ground.)
        let bend: Vec<_> = (0..12).flat_map(|i| along(round(i as f32), round(i as f32 + 1.0), 2.4, 0.15, 3)).collect();
        let (mut many, mut across, mut whole) = ([0; 16], 0, 0);
        for l in all(&laid_out(&[], &bend)) {
            let (p, [x, y]) = (l.p(), from_to([40.0; 2], l.p()));
            let (off, turn) = (x.hypot(y), y.atan2(x).to_degrees());
            assert!((off - 33.9).abs() < 1.35, "{p:?} {off}");
            if (5.0..85.0).contains(&turn) {
                whole += 1;
                across += usize::from(((l.ahead[1] * x - l.ahead[0] * y) / off).abs() < 0.8);
                many[((turn - 5.0) / 5.0) as usize] += 1;
            }
        }
        // 3 m each.
        assert!(many.iter().all(|n| (50..130).contains(n)) && across * 4 < whole, "{many:?} {across} of {whole}");
        let square: Vec<_> = (0..4).flat_map(|i| along([20.0, 22.0 + i as f32 * 4.0], [36.0, 22.0 + i as f32 * 4.0], 4.0, 0.15, 3)).collect();
        let middle: Vec<f32> = all(&laid_out(&[], &square)).iter().filter(|l| l.p().iter().all(|v| (v - 28.0).abs() < 4.0)).map(|l| l.ahead[1].atan2(l.ahead[0]).to_degrees().rem_euclid(180.0)).collect();
        let ways: Vec<usize> = (0..6).map(|i| middle.iter().filter(|a| (i as f32 * 30.0..i as f32 * 30.0 + 30.0).contains(a)).count()).collect();
        assert!(middle.len() > 60 && ways.iter().filter(|n| **n > 5).count() >= 5, "{ways:?}");
    }

    /// Where the parts of the ground begin that are laid out at once makes no difference to the prints on it, nor to where the snow gets packed.
    #[test]
    fn prints_do_not_go_by_the_parts() {
        let round = |i: f32| [38.0 + 30.0 * (i * 7.5).to_radians().cos(), 28.0 + 30.0 * (i * 7.5).to_radians().sin()];
        let walks = [(0..12).flat_map(|i| along(round(i as f32), round(i as f32 + 1.0), 2.4, 0.15, 3)).collect(), along([5.0, 34.0], [55.0, 47.0], 1.6, 0.15, 5), along([33.0, 60.0], [90.0, 57.0], 3.4, 0.15, 2),
            (0..5).flat_map(|i| along([39.0, 32.0 + i as f32 * 3.0], [58.0, 32.0 + i as f32 * 3.0], 3.0, 0.15, 1)).collect()].concat();
        meshes(BASE, &walks);
        let mut cells = Pavements::default();
        cells.look(BASE, [64.0; 2], 1000);
        let cells: Vec<&Cell> = cells.cells.values().collect();
        // Of all that is laid out from this point of the ground on what lies on so many points of it, the same each time. (Within some cm of where a part
        // begins or ends a step may be another one.)
        let from = |first: i64| {
            let (mut floor, mut dots) = (Floor { before: &[], highs: vec![f32::NAN; ROW * ROW], more: false }, vec![0; DOTS * DOTS]);
            let prints = tread(&mut dots, &mut floor, [first - 4; 2], &cells, &|people| people);
            let at = |(plot, print): (u16, Print)| {
                let (p, _) = print.place();
                let plot = [usize::from(plot) % MANY, usize::from(plot) / MANY];
                ([0, 1].map(|i| (first + (plot[i] * SIDE) as i64) as f32 + p[i]), print)
            };
            let there = (262..506).flat_map(|y| (262..506).map(move |x| [x, y])).map(|p| p.map(|v| (v - first + 4) as usize)).map(|[x, y]| dots[y * DOTS + x]).collect::<Vec<u16>>();
            (prints.into_iter().map(at).filter(|(p, _)| p.iter().all(|v| (262.0..506.0).contains(v))).collect::<Vec<_>>(), there)
        };
        let ((whole, packed), (half, also)) = (from(0), from(256));
        let same = |a: &([f32; 2], Print), b: &([f32; 2], Print)| (0..2).all(|i| (a.0[i] - b.0[i]).abs() < 0.1) && a.1.shoe == b.1.shoe && (a.1.turn.wrapping_sub(b.1.turn) as i8).abs() <= 1 && a.1.rank.abs_diff(b.1.rank) <= 1;
        let lost = whole.iter().filter(|a| !half.iter().any(|b| same(a, b))).count();
        assert!(whole.len() > 2400 && whole.len().abs_diff(half.len()) * 100 < whole.len() && lost * 25 < whole.len(), "{lost} of {} and {}", whole.len(), half.len());
        let differs = packed.iter().zip(&also).filter(|(a, b)| a.abs_diff(**b) > 12).count();
        assert!(packed.iter().filter(|v| **v > 0 && **v & 255 < 255).count() > 3000 && differs * 40 < packed.iter().filter(|v| **v > 0).count(), "{differs}");
    }

    /// With all of the snow there are no prints. Each comes bit by bit once enough have walked, and goes bit by bit once somebody treads on it; so the more walk the more there are
    /// at first, and at last not many more. Meanwhile the snow gets packed.
    #[test]
    fn more_people_leave_more_prints() {
        let r = laid_out(&[], &along([4.0, 30.0], [124.0, 30.0], 2.6, 0.1, 3));
        let prints = all(&r);
        let there = |left: u8| {
            let many = many(&Left([left; KINDS], [true; 2], false));
            prints.iter().map(|l| l.print.there(&many, 0)).collect::<Vec<f32>>()
        };
        assert!(there(255).iter().all(|t| *t == 0.0) && prints.len() > 2400);
        let mut was = there(255);
        for left in (0..255).rev() {
            let now = there(left);
            assert!(now.iter().zip(&was).all(|(a, b)| (a - b).abs() < 0.08), "{left}");
            assert!(prints.iter().zip(now.iter().zip(&was)).all(|(l, (a, b))| a >= b || f32::from(l.print.over) / RANKS < walkers(left)), "{left}");
            was = now;
        }
        let whole = |left: u8| there(left).iter().filter(|t| **t > 0.4).count() as f32 / prints.len() as f32;
        assert!(whole(245) < 0.08 && (0.1..0.3).contains(&whole(180)) && (0.6..0.95).contains(&whole(0)), "{} {} {}", whole(245), whole(180), whole(0));
        // Few are full of new snow from the start.
        assert!(prints.iter().filter(|l| !l.print.is_patch() && l.print.at[0] & 15 > 8).count() * 12 < prints.len());
        let packed: Vec<u8> = r.plots[0].values().flat_map(|p| p.blocks.iter().flat_map(move |b| (0..16).filter_map(move |k| p.point(b, k)))).map(|(_, after)| after).collect();
        let part = |many: f32| packed.iter().filter(|v| f32::from(**v) < many * RANKS).count() as f32 / packed.len() as f32;
        assert!(part(3.0) < 0.04 && (0.12..0.4).contains(&part(12.0)) && (0.35..0.8).contains(&part(WALKERS)), "{} {} {}", part(3.0), part(12.0), part(WALKERS));
    }

    /// The more walk the more prints are worn out, and those in the middle before those at the sides; on snow that is a little thicker later. With few people there is hardly any.
    #[test]
    fn where_most_walk_prints_are_worn_out() {
        let r = laid_out(&[], &along([4.0, 30.0], [124.0, 30.0], 2.6, 0.1, 3));
        let part = |left: u8, thin: u32, middle: bool| {
            let many = many(&Left([left; KINDS], [true; 2], false));
            let there: Vec<Worn> = r.plots.iter().flat_map(HashMap::values).flat_map(|p| p.prints.iter().map(move |print| (p, print))).filter(|(p, print)| {
                let y = (f64::from(p.at[1]) * SIDE as f64 + f64::from(print.place().0[1])) as f32 * STEP - 30.0;
                print.there(&many, thin) > 0.0 && (y.abs() < 0.5) == middle
            }).map(|(p, print)| print.is_worn(p.packed_since(print, &many), thin)).collect();
            there.iter().filter(|w| **w != Worn::Not).count() as f32 / there.len().max(1) as f32
        };
        let few = [235u8, 200, 160].map(|left| part(left, 5, true));
        assert!(few[0] == 0.0 && few[1] < 0.06 && few[2] < 0.4, "{few:?}");
        let all = [120u8, 90, 60, 30, 0].map(|left| [part(left, 5, true), part(left, 5, false)]);
        assert!(all.is_sorted_by(|a, b| a[0] <= b[0] + 0.06 && a[1] <= b[1]) && all[2..].iter().all(|[middle, sides]| middle > sides) && (0.35..0.9).contains(&all[4][0]), "{all:?}");
        assert!(part(0, 2, true) < all[4][0] && part(0, 7, true) == all[4][0] && (part(0, 0, true) - all[4][0]).abs() < 0.15, "{all:?} {} {}", part(0, 2, true), part(0, 0, true));
    }

    /// Nobody leaves a print where a lane's wheels go. Under a road and over it those of a pavement lie at its own height, and are there for who is, too.
    #[test]
    fn prints_are_neither_under_wheels_nor_on_another_level() {
        let laid = |z: f32| laid_out(&[street([60.0, -60.0], [60.0, 160.0], [1, 1], 9)], &along([4.0, 30.0], [124.0, 30.0], 2.6, z, 3));
        let near = |x: f32| [-1.8, 1.8].iter().flat_map(|lane| [-WHEELS, WHEELS].map(|side| (x - 60.0 - lane - side).abs())).fold(f32::MAX, f32::min);
        let prints = all(&laid(0.1));
        assert!(prints.iter().all(|l| near(l.p()[0]) > NO_WALK - 0.2) && prints.iter().filter(|l| near(l.p()[0]) < NO_WALK + 0.2).count() > 10);
        for z in [-7.0, 7.0] {
            let mut r = laid(z);
            r.left = Left([0; KINDS], [true; 2], false);
            let all = || r.plots.iter().flat_map(HashMap::values).flat_map(|p| p.prints.iter().map(move |print| (p, print.place().0)));
            assert!(all().all(|(p, at)| p.high(at).unwrap().abs_diff(height_key(z, 0) as u16) <= 1));
            // Right under the road, or over it, only who is on their level sees them, beside it both.
            let hidden = |x: f32, camera: f32| {
                let near: Vec<bool> = all().filter(|(p, at)| ((p.at[0] as f32 * SIDE as f32 + at[0]) * STEP - x).abs() < 1.0).map(|(p, at)| r.is_hidden(p, at, Level::of(camera))).collect();
                near.iter().filter(|h| **h).count() as f32 / near.len() as f32
            };
            assert_eq!([hidden(40.0, z + 1.8), hidden(40.0, 1.8), hidden(60.0, z + 1.8)], [0.0; 3], "{z}");
            assert!(hidden(60.0, 1.8) > 0.6 && r.soles([60.0, 30.0], 4.0, Level::of(z + 1.8)).len() > 10, "{z}: {}", hidden(60.0, 1.8));
        }
    }

    /// Near the camera they are said like the prints of those about, after these, first those that are worn out; the ones that are there so far, and as full of new snow as they are.
    /// The others keep their order on thin snow, however many walk.
    #[test]
    fn prints_near_the_camera_are_said() {
        let r = laid_out(&[], &along([4.0, 30.0], [124.0, 30.0], 2.6, 0.1, 3));
        let mut store = Store { ruts: Ruts { left: left_at(12.0, [0.0; 2], 0.0), ..r }, ..Store::default() };
        let (cam, now) = ([50.0, 31.0], 1_000_000);
        let own = Line { a: [50.0, 30.0], b: [50.14, 30.0], at: now, half: 0.074, z: [high(0.1); 2], whose: Whose::Player, pressed: true, pass: 0, tread: [SOLE | RIGHT, 0] };
        store.add(own);
        let (said, many) = (store.soles(cam, 9.0, now), many(&store.ruts.left));
        assert!(said[0] == Sole::of(&own, 0.0).unwrap().on(true) && said[1..].iter().all(|s| Some(s) != said.first()));
        // All that are there so far and near, once each.
        let there: Vec<(f32, Sole)> = store.ruts.plots[0].values().flat_map(|p| p.prints.iter().map(move |print| (p, print))).filter_map(|(p, print)| {
            let at = [0, 1].map(|i| f64::from(p.at[i]) * SIDE as f64 + f64::from(print.place().0[i]));
            let thin = thin_at([0.0; 2]);
            let since = p.packed_since(print, &many);
            let there = print.there(&many, thin);
            let sole = print.said(at, there, print.is_worn(since, thin)).filter(|_| there > 0.0 && length(from_to(cam, at.map(|v| (v * f64::from(STEP)) as f32))) < 8.9)?;
            Some((there, sole))
        }).collect();
        assert!(there.len() > 60 && there.iter().all(|s| said.iter().filter(|o| **o == s.1).count() == 1), "{}", there.len());
        let worn = said[1..].iter().filter(|s| s.is_worn()).count();
        assert!(worn > 0 && said[1..=worn].iter().all(Sole::is_worn), "{worn}");
        // (By how far off the middle of the map each is.)
        let clear = |all: &[Sole]| all[1..].iter().filter(|s| !s.is_worn()).map(|s| s.off([0.0; 2]).to_bits()).collect::<Vec<_>>();
        let is = clear(&said);
        store.ruts.left = left_at(10.0, [0.0; 2], 0.0);
        let was = clear(&store.soles(cam, 9.0, now));
        store.ruts.left = left_at(12.0, [0.0; 2], 0.0);
        let both = |all: &[u32], others: &[u32]| all.iter().copied().filter(|s| others.contains(s)).collect::<Vec<_>>();
        assert!(was != is && both(&was, &is).len() > 20 && both(&was, &is) == both(&is, &was), "{} and {}", was.len(), is.len());
        // From above only those are that are no farther off than from the ground.
        store.seen = Level::of(0.1 + 7.0);
        let high = store.soles(cam, 9.0, now);
        assert!((said.len() / 10..said.len() * 3 / 4).contains(&high.len()) && high.iter().all(|s| (7.0 - STEP_UP..9.0).contains(&s.off(cam))), "{} of {}", high.len(), said.len());
        (store.seen, store.ruts.left) = (Level::of(0.1 + 1.8), Left::default());
        assert_eq!(store.soles(cam, 9.0, now).len(), 1);
        assert!((0..32).map(long).all(|v| (0.2..0.32).contains(&v)));
    }
}
