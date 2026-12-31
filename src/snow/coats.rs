//! The snow on vehicles that move: the wind of the drive takes it off bit by bit, and it
//! gathers again where one stands while snow falls.
//!
//! The snow pass lays its patterns by places of the ground: on a car that drives they would
//! run over it. So each such car has a record in a corner of the small picture that is not
//! seen, and its number in the blue of the blocks it stands on. By it the pass (see
//! [`super::super::super::patch`]) takes the pattern as it was where the car set off, turned
//! and moved with it; and what is gone goes in patches, from the front edge of the hood and from that
//! of the roof backwards at the same time ([`top`]). For that
//! it must know to the millimetre where the car is drawn, which a picture is too late for: the
//! nearest are told by the frame itself ([`Riders`]). On those farther off, as they get faster,
//! the pattern goes over to one by the way the paint faces, which no late picture can move.
//! In the large picture the blue says only how much of it is white: a little less than full, too
//! little to show on a roof or tree above it.
//!
//! Snow lies where it fell, however a vehicle leans: on the nearest the pass goes by how the paint
//! leaned when the snow fell on it, not by how it leans now ([`says`]). Most are known by their
//! wheels; helicopters, and boats close by, are looked at without any ([`Coats::found`]). The nearest
//! helicopter leaves the blocks to what is below it and goes by its shape ([`Shape`]).
//!
//! The wind of a low helicopter takes the snow of what stands below it, all over and down to a thin
//! layer ([`Drive::blown`]). An explosion takes all of it ([`Coats::burnt`]).
//!
//! A knock takes a lot of it at once, from one that stands too, and hard braking or a bend some of it: that
//! is seen by how much a vehicle's velocity changes in a moment ([`Drive::feels`]).
//!
//! What feet leave in the snow of a car is the car's, not the ground's: it goes where the car
//! goes. So is what hands and bodies leave there ([`super::hands`]). Each car with some has a
//! record, though it never drove, and a tile in a corner of the small picture with its prints as
//! seen from above, the car lying along it. The tile's points have the cover that bodies leave; they are too far
//! apart for a shoe or a hand, so they only name those, and below them it is said in words where
//! each is ([`super::soles`]): the pass draws them, as it does on the ground.

use std::collections::{HashMap, VecDeque};
use std::time::Instant;

use super::super::shed::{Falling, Losing, MOST_CARS, REACH};
use super::super::{GATHERS, rd};
use super::marks::{Box3, FAR, box_of, entity_of};
use super::soles::{MARK_WORDS, Mark};
use super::wind::Gust;
use super::{Bubble, Line, PARTS, STEP, Sheet, Stay, WHITE, is_in, stay, stays};

/// The blue of the large picture (5 bits) with all the snow, and with none.
pub(super) const FULL: u64 = 31;
const NONE: u64 = 24;
/// The blue of the small one where no car with a record stands, and so many records there are: more cars than that
/// share some ([`known`]). The same and 16 more is where the snow is pressed: then the red says how much.
pub(super) const NOBODY: u64 = 31;
pub(super) const CARS: usize = 15;
/// Where more vehicles need a number than there are, all that have nothing left share one, and at most so many are for
/// those with more on them, the farthest off first, and as many for such as stand with an even layer ([`numbers`]).
const SHARED: usize = 4;
/// With no more new snow than this (0 to 1), and nothing left of what it had, there is none to be seen on a vehicle.
const BARE: f32 = 0.05;
/// Of a thin layer the pass shows nothing on its top up to the first, and all from the second on, as its noise is in the
/// mean.
const SHOWS: [f32; 2] = [0.24, 0.65];
/// One with a number of its own keeps it until another is so much nearer (m).
const KEEPS_IT: f32 = 3.0;
/// What is farther out of the small picture than this (m) is not in it before the next one, however long and fast it is.
const OUT_OF_IT: f32 = 30.0;
/// The blue for pressed snow where it would be this else: 16 to 30 with a car's number, 15 with none. Only
/// the first point of a block needs a car's: the others are [`EVEN`], or say how a tyre lay with the same
/// 15 (see [`super::TREAD`]).
pub(super) fn pressed(blue: u16) -> u16 {
    blue + 16 & 31
}
pub(super) const EVEN: u16 = 15;
/// A record's 16-bit words, two in a block, and its blocks. The pass knows how many those are.
const WORDS: usize = 18;
pub(super) const BLOCKS: usize = WORDS.div_ceil(2);
/// The span of the small picture (m), of a speed (m/s) and of the way since it set off (m),
/// as the words have them. The pass has these numbers too.
const SPAN: f32 = super::NEAR_SPAN;
const SPEEDS: f32 = 80.0;
const WAY: f32 = 16.0;
/// The lowest and the highest place on the map (m), or about.
const HEIGHTS: [f32; 2] = [-200.0, 1100.0];
/// From this speed (m/s) on the wind of the drive takes snow: this much of all of it in a
/// second for each (m/s) squared, but no more than the last.
const FROM: f32 = 5.0;
const TAKES: f32 = 0.000_075;
const MOST: f32 = 0.085;
/// What lies on top is light and goes so many times as fast, the last of it, frozen to the paint, only so many
/// times. Of what is seen half is gone after 23 s at 50 km/h and after 6 s at 100, nine tenths after 51 and 13 s.
const LIGHT: f32 = 1.5;
const FIRM: f32 = 0.25;
/// Where so much is gone the pass shows nothing of the rest.
const LAST: f32 = 0.95;
/// Slower than this (m/s) snow gathers on it.
const STANDS: f32 = 1.0;
/// Its snow begins to fall off where its top faces up less than this (1: level, 0: on its side), and all of it is
/// off so soon (s) as it lies there.
const LEANS: f32 = 0.55;
const FALLS_IN: f32 = 0.7;
/// A change of its velocity shakes snow off it. It is a knock by what is more than the first (m/s) and than the second for each
/// second it took, as braking and bends change it too; the third more leaves about a third of the snow. Up and down
/// counts for less. That falls off in so long (s).
const KNOCK: [f32; 3] = [1.5, 10.0, 10.0];
const UP_AND_DOWN: f32 = 0.8;
const FALLS_OFF: f32 = 0.12;
/// What is longer ago than this (s) is no part of a knock. A frame counts for no more than the second (s): the game
/// may stop for a moment just as one hits something.
const LATELY: f32 = 0.3;
const FRAME: f32 = 0.07;
/// Where the last look is longer ago than this (s), as the game stood behind its menu or loaded, nothing says how it went
/// meanwhile: it is felt anew.
const STOPPED: f32 = 1.0;
/// Where one is so much farther (m) than it can have gone it was put there.
const PUT: f32 = 1.0;
/// Where it brakes, or goes round a bend, harder than the first (m/s2), a slab slides off: this much of its snow in a
/// second for each m/s2 more, up to the last.
const SLIDES: [f32; 2] = [6.0, 20.0];
const SLAB: f32 = 0.03;
/// What falls off is told of in lumps of this much of all the snow (0 to 1), and once no more falls the rest, if it is as
/// much as the second.
const LUMPS: [f32; 2] = [0.1, 0.03];
/// Farther than this from where it stood (m) it has set off; then the pattern of the ground
/// goes over so many m to the car's own, and comes back in so many s when it stands.
const OFF: f32 = 0.006;
const OVER: f32 = 5.0;
const BACK: f32 = 60.0;
/// Vehicles are looked at this often (ms), those near more often, and forgotten after not
/// being seen this long.
const LOOK: u64 = 100;
const LOOK_NEAR: u64 = 25;
const GONE: u64 = 2000;
/// One whose wheels were not found for this long is followed without them, and one that cannot be read is forgotten after that.
const LOST: u64 = 1000;
/// Where none was looked at for longer than this (ms), as the worker had to wait or the game stood still, that time is none in which one was not seen.
const WAITED: u64 = 300;
/// One first seen standing is looked at so often for a driver, as he may come a moment later.
const ASKS: u8 = 6;
/// Its last places are kept for this long (s): the line through them says where it is, as
/// each look finds it up to a frame old.
const TRAIL: f32 = 0.15;
/// Farther off than this from one look to the next (m) it was put there, by a mission or with him over the map.
const ELSEWHERE: f32 = 15.0;
/// A picture is seen about so long after its looks (s), in the middle of its time.
const SEEN: f32 = 0.018;
/// A picture may come so much later than thought (s): the worker waits where the game keeps all of the processor busy. That may be for some seconds, and the vehicle
/// the player goes with is seen all that time: it has its number wherever it can get to in the second of these, at so much more to a side (m/s2) than straight on.
const LATE: [f32; 2] = [0.6, 3.0];
const TURNS: f32 = 6.0;
/// This much more about a vehicle (m), as the pictures only know blocks of 0.47 m.
const ABOUT: f32 = 0.35;
/// A block's size (m).
const BLOCK: f32 = STEP * 4.0;
/// One slower than this (m/s) stands, for whose a block is, and counts there as much as if it were on it at so many times;
/// one that goes, at three ([`share`]).
const STAYS_PUT: f32 = 0.3;
const COUNTS: f32 = 4.0;
/// Two that are so much higher than the other (m) are over each other, and two whose boxes lie so far in each other (m), or
/// less far and one so much higher (m). Boxes are larger than what is seen: those of two that only touch, or are pushed
/// against each other, do that too, and there each keeps its own part.
const OVER_ANOTHER: f32 = 2.0;
const LAPS: f32 = 1.0;
const LAPS_ABOVE: [f32; 2] = [0.3, 0.6];
/// The large picture is seen up to so long after its looks (s): for that time those with all their snow are looked for
/// beside those that have less.
const SEEN_FAR: f32 = 0.6;
/// Of the nearest vehicles one keeps the pattern it set off with as far as it is this much
/// nearer (m) than the first that is not told for each frame; that comes and goes in so long (s).
const NEARER: f32 = 6.0;
const COMES: f32 = 0.7;
/// So many prints are kept on each vehicle; a body that slides over it leaves some 40.
const PRINTS: usize = 96;
/// A tile's points along a vehicle and across it, how many of them there can be at once, and how
/// many blocks they are apart: two side by side in each of the picture's northern corners, below
/// the records. All of that is some m farther out than the picture is ever used. The pass has
/// these numbers too.
const TILE: [usize; 2] = [64, 24];
const TILES: usize = 15;
/// Under what bodies leave on a car, and prints without words, a thin layer of snow stays: at least this much cover
/// (of 255) and up to twice the second more, by the pattern of the ground. The pass shows about 23 to 35 % of the
/// snow there.
const THIN: (u8, f32) = (124, 13.0);
const APART: [usize; 2] = [16, 8];
/// The blocks of one with nothing in it.
const NO_PRINTS: [u64; TILE[0] * TILE[1] / 16] = [WHITE; TILE[0] * TILE[1] / 16];
/// Of the prints with words in its tile a vehicle has so many: the newest, as a point's green has a number for each
/// and 0 for none. The point names a second one by its blue, which is as much more than the second of these as that
/// one's number is more than the first's. The words are in the four rows below the tile, in the column of their
/// number. The pass has these numbers too.
const NAMED: usize = 63;
const MORE: usize = 16;
const NO_NAME: u16 = MORE as u16;
/// A point names what lies about it out to halfway to the next, and so much farther (m, and of how far they are
/// apart): there the pass sees the last of it. It is looked for in so many places each way.
const ROUND: f32 = 0.02;
const ROUND_OF: f32 = 0.2;
const PLACES: usize = 4;
/// A tile's points are so many times this far apart on a vehicle (m), the more the larger it is;
/// no less than the first.
const PART: f32 = 0.0125;
const FINEST: f32 = 6.0;
/// A foot is on a vehicle from this part of its box' height on, as lower ones stand on its floor
/// or beside it, and up to so far over the box (m).
const LOWEST: f32 = 0.4;
const OVER_IT: f32 = 0.25;
/// On one faster than this (m/s) nothing is set down.
const CREEPS: f32 = 0.6;
/// One without wheels that has all its snow is let go of this far off (m): a boat on the water
/// always moves, so each that is looked at has a record, and there are not many of those.
const AWAY: f32 = 30.0;
/// Those looked at without their wheels are near up to here (m).
const NEAR: f32 = 80.0;
/// A vehicle's own way is ahead; from this much on (m/s) it counts how fast it goes to a side, as a
/// helicopter may.
const SIDEWAYS: f32 = 2.0;
/// Somebody no farther from one than this (m) may have a hand on it.
const ARMS: f32 = 0.8;
/// With less snow than this (0 to 1) there is nothing to tread on.
const SOME: f32 = 0.05;
/// The snow of one that turned out to have come over the snow is gone in so long (s).
const GOES_IN: f32 = 2.5;
/// As he sleeps the game may put a vehicle in its place anew, which looks as if it drove or hit something: for the first of
/// these (ms) one that stands has all its snow whatever was seen of it, and one that does so only later gets it up to the second.
const SETTLED: u64 = 2000;
const WAKES: u64 = 10_000;
/// A helicopter's wind leaves so much of a vehicle's snow (0 to 1), however long and strong it blows,
/// and takes so much of it in a second. It blows on what is no farther from its ground than this (m).
const BLOWN: f32 = 0.55;
const WIND_TAKES: f32 = 0.2;
const LEVEL: f32 = 4.0;

struct Coat {
    entity: usize,
    id: u32,
    sides: Box3,
    at: [f32; 2],
    looked: u64,
    /// How fast it goes (m/s, east and north), once known.
    speed: Option<[f32; 2]>,
    /// How much of its snow falls off now, as it leans too much or lies on its side or roof (0 to 1).
    over: f32,
    /// What is left of its snow (0 to 1).
    left: f32,
    /// So often it is still asked whether somebody is at its wheel, as one first seen standing.
    asks: u8,
    /// It was first seen standing and is taken to have stood there before the snow, so it has all of it.
    whole: bool,
    /// Looked at without its wheels, if it has any, up to so far off (m); 0: only by them.
    far: f32,
    /// How much it keeps the pattern it set off with, as one of the nearest (0 to 1).
    keeps: f32,
    /// It had a number of its own at the last look.
    alone: bool,
    /// Its snow goes bit by bit, as it turned out to have come over the snow ([`Coats::loses`]).
    going: bool,
    drive: Drive,
    /// The prints on it: lines between places so far ahead of its middle and to its left (m).
    prints: Vec<Line>,
    tile: Tile,
}

/// The tile of a vehicle with prints on it.
#[derive(Default)]
struct Tile {
    /// What the prints looked like when it was drawn (see [`Bared`]; 0: it is to be drawn anew), and whether shoes
    /// and hands have words in it: in blocks it has no room for them, and they are as thin there as what bodies
    /// leave.
    looks: u8,
    said: bool,
    blocks: Vec<u64>,
    /// The names its points have, and the words below it.
    names: Vec<u16>,
    words: [Vec<u16>; MARK_WORDS],
}

impl Coat {
    /// One seen for the first time.
    fn new((entity, id): (usize, u32), sides: Box3, now: u64) -> Option<Coat> {
        let at = pose(entity, id)?.1;
        let drive = Drive { ground: 1.0, ..Drive::default() };
        Some(Coat { entity, id, sides, at: [at[0], at[1]], looked: now, speed: None, over: 0.0, left: 1.0, asks: ASKS, whole: true, far: 0.0, keeps: 0.0, alone: false, going: false, drive, prints: Vec::new(), tile: Default::default() })
    }

    /// It came there over the snow or drives: it has only what `fell` on it.
    fn caught(&mut self, fell: f32) {
        self.whole = false;
        self.drive.caught(fell);
        self.left = (1.0 - self.drive.gone).max(self.drive.new);
    }

    /// All its snow is on it, and nobody trod on it.
    fn snowed(&mut self) {
        (self.drive.gone, self.drive.new, self.drive.owes, self.left) = (0.0, 0.0, 0.0, 1.0);
        (self.asks, self.going) = (0, false);
        self.prints.clear();
    }

    /// What it was like when last seen, and where a place is on it (see [`on_it`]), if that is
    /// within its box as seen from above.
    fn under(&self, at: [f32; 3]) -> Option<(Pose, [f32; 3])> {
        self.within(at, 0.0)
    }

    /// The same for so much more all round (m).
    fn within(&self, at: [f32; 3], by: f32) -> Option<(Pose, [f32; 3])> {
        let p = self.drive.trail.back()?.1;
        if (at[0] - p[0]).abs() + (at[1] - p[1]).abs() > 20.0 {
            return None; // most are
        }
        let (at, [lo, hi]) = (on_it(&p, at), &self.sides);
        (at[0].abs() < (hi[1] - lo[1]) * 0.5 + by && at[1].abs() < (hi[0] - lo[0]) * 0.5 + by).then_some((p, at))
    }

    /// Whether a foot so far up is on it, and not beside it, in it or over it.
    fn bears(&self, up: f32) -> bool {
        let (lo, hi) = (self.sides[0][2], self.sides[1][2]);
        (lo + (hi - lo) * LOWEST..hi + OVER_IT).contains(&up)
    }

    /// Its middle as last seen, from above.
    fn middle(&self) -> [f32; 2] {
        self.drive.trail.back().map_or(self.at, |p| [p.1[0], p.1[1]])
    }

    /// The blocks of its tile, for prints that look like this at `now`; `said`: whether some have words in it.
    fn tile(&mut self, looks: u8, apart: u8, now: u64, bubble: Bubble, said: bool) -> &[u64] {
        if self.tile.looks != looks || self.tile.said != said {
            let full = |l: &Line| l.filled(now, Stay([stay(l.whose), bubble.stays.of(l.whose)]));
            let (mut marks, mut others) = (Vec::new(), Vec::new());
            for l in self.prints.iter().rev() {
                match Mark::of(l, full(l)) {
                    Some(m) if said && marks.len() < NAMED => marks.push(m),
                    _ => others.push(*l),
                }
            }
            others.reverse();
            let (names, words) = named(marks, f32::from(apart) * PART);
            self.tile = Tile { looks, said, blocks: drawn(&others, apart, now, bubble), names, words };
        }
        &self.tile.blocks
    }

    /// What the pictures are to have of it, as it is where it is.
    fn shown(&mut self, m: &[[f32; 4]; 2], at: [f32; 3], when: Instant) -> Bared {
        let pose = pose_of(&self.sides, m, at);
        let moved = self.drive.last.replace(pose) != Some(pose);
        self.drive.seen(when, pose, self.keeps > 0.0);
        let speed = self.speed.unwrap_or_default();
        let (now, by) = self.drive.line().unwrap_or((pose, [speed[0], speed[1], 0.0, 0.0, 0.0, 0.0]));
        // How it leans and faces is taken as it will be while the picture is seen; its place is
        // worked out for each frame.
        let ([x, y, ..], [.., turn, front, side, _]) = (now, [0, 1, 2, 3, 4, 5].map(|i| now[i] + by[i] * SEEN));
        let (mid, speed) = ([x, y], [by[0], by[1]]);
        let ([lo, hi], d) = (self.sides, &self.drive);
        let (size, own) = ([(hi[1] - lo[1]) * 0.5, (hi[0] - lo[0]) * 0.5], d.own());
        let (half, aside) = from_above(&self.sides, &[x, y, turn, front, side, now[5]]);
        let record = Record {
            seed: [self.id as u8, (self.id >> 5) as u8],
            ground: d.ground,
            new: d.new,
            gone: d.gone,
            rise: [front, rises(side)],
            then: d.then.map_or((mid, turn), |t| ([t[0], t[1]], t[2])),
            high: now[5],
            tile: 0,
            apart: apart(size),
            top: top(&self.sides, self.flies(), self.keeps.max(STEADY / speed[0].hypot(speed[1]).max(STEADY))),
        };
        // One that has only prints is as all others in the large picture.
        // By this the large one shows about as much as the small one, where the one goes over into the other.
        let blue = if own { far_off(if self.left > 0.0 { d.shows() } else { 0.0 }) } else { FULL };
        let who = Who { entity: self.entity, id: self.id, sides: self.sides };
        let laid = d.then.unwrap_or(pose);
        Bared { who, mid, aside, ahead: [turn.cos(), turn.sin()], half, speed, moved, blue, turn, record, laid, keeps: self.keeps, alone: self.alone, own, his: false, prints: 0, flies: self.flies(), above: false, shape: Shape::default(), level: 0.0 }
    }

    /// Only where it is, of one with all its snow.
    fn stands(&self, (m, at): &([[f32; 4]; 2], [f32; 3])) -> Option<Bared> {
        let p = pose_of(&self.sides, m, *at);
        let (half, aside) = from_above(&self.sides, &p);
        let who = Who { entity: self.entity, id: self.id, sides: self.sides };
        let record = Record { high: p[5], ..Record::default() };
        let is = Bared { who, mid: [p[0], p[1]], aside, ahead: [p[2].cos(), p[2].sin()], half, speed: [0.0; 2], moved: false, blue: FULL, turn: p[2], record, laid: p, keeps: 0.0, alone: false, own: false, his: false, prints: 0, flies: false, above: false, shape: Shape::default(), level: 0.0 };
        half.iter().chain(&is.mid).all(|v| v.is_finite()).then_some(is)
    }

    /// Whether it is a helicopter.
    fn flies(&self) -> bool {
        self.far >= FAR
    }

    /// How far it reaches from its middle (m), whichever way it leans.
    fn reach(&self) -> f32 {
        let [lo, hi] = self.sides;
        ((hi[0] - lo[0]) * 0.5).hypot((hi[1] - lo[1]) * 0.5).hypot(lo[2].abs().max(hi[2].abs())) + ABOUT
    }
}

/// What a drive does to the snow.
#[derive(Default)]
struct Drive {
    /// How much of the snow it had is gone, and how much new there is (0 to 1).
    gone: f32,
    new: f32,
    /// How much of the pattern is still the one of the ground.
    ground: f32,
    /// Where the ground's pattern was right, and how it leaned where its snow fell.
    then: Option<Pose>,
    /// Whether it is off that place.
    off: bool,
    trail: VecDeque<(Instant, Pose)>,
    /// Its place when its speed was last worked out, and when.
    was: Option<(Instant, [f32; 2])>,
    /// As it was at the last look for the pictures, and what they were told of it then, and when.
    last: Option<Pose>,
    told: Option<(Instant, Bared)>,
    /// How it went lately, how hard a knock that is or just was, and how much is still to fall by it ([`Drive::feels`]).
    felt: VecDeque<Felt>,
    knock: f32,
    owes: f32,
    /// He slept then (ms), and the snow of that night may still have to be put on it ([`Coats::night`]).
    slept: Option<u64>,
    /// What fell off at once since that was last told ([`Coats::fallen`]), by a knock or as it leaned.
    fell: f32,
}

/// How a vehicle was at a look: where, and how fast by its wheels, which know that of the very frame (m/s); then which way
/// and how fast by the line through its last places, each of which is up to a frame old (none: they are too few). `at`: by a clock that
/// stands still while the game does (s).
#[derive(Clone, Copy)]
struct Felt {
    looked: Instant,
    at: f64,
    place: [f32; 3],
    fast: f32,
    way: [f32; 3],
    seen: Option<f32>,
}

impl Felt {
    /// Whether both say about the same: what the wheels have may be old, as of one that was too far off to be worked out.
    fn is_sure(&self) -> bool {
        self.seen.is_some_and(|s| (s - self.fast).abs() <= s.max(self.fast) * 0.4 + 1.5)
    }
}

/// Its middle (east, north), the way it faces (radians), how its front and its right side
/// rise, and its height. A right side that rises by more than 1 goes on over the top: the vehicle
/// is upside down, and it rises by what is missing to 2 ([`rises`]).
type Pose = [f32; 6];

/// What the pass is told of a car.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Record {
    seed: [u8; 2],
    ground: f32,
    new: f32,
    gone: f32,
    /// How its front and its right side rise.
    rise: [f32; 2],
    then: ([f32; 2], f32),
    /// How high its middle is.
    high: f32,
    /// The tile its prints are in, from 1 on (0: it has none), and how far apart its points are.
    tile: u8,
    apart: u8,
    /// Where its snow goes first ([`top`]).
    top: [u16; 2],
}

/// A vehicle's place with less snow on it: the middle, the way it faces, half its length and
/// width as seen from above, and how far off its middle that of these is (m), its speed, and the blue
/// for it in the large picture.
#[derive(Clone, Copy, Debug)]
pub(super) struct Bared {
    who: Who,
    mid: [f32; 2],
    aside: [f32; 2],
    ahead: [f32; 2],
    half: [f32; 2],
    speed: [f32; 2],
    /// Whether it is anywhere else, or stands another way, than at the look before: the game moves it on
    /// once a frame, and there may be several looks in one.
    moved: bool,
    blue: u64,
    turn: f32,
    record: Record,
    /// Where the pattern it keeps was right, and how much it keeps that.
    laid: Pose,
    keeps: f32,
    /// It had a number of its own at the last look.
    alone: bool,
    /// Whether it needs a record for more than its prints, and what those look like, in steps the
    /// eye does not see (0: it has none). `his`: it has one in any case ([`Coats::his`]).
    own: bool,
    his: bool,
    prints: u8,
    /// Whether it is a helicopter, and whether it is over another vehicle, or about to be: then the
    /// pictures leave the place to that one.
    flies: bool,
    above: bool,
    shape: Shape,
    /// How much higher or lower than the camera it is (m).
    level: f32,
}

/// What the nearest helicopter is known by. The blocks are of what is below it, be it a car or
/// the ground: with its number there a car's snow would be the helicopter's, where that is over it.
/// So the pass knows it by where it is itself in each frame.
#[derive(Clone, Copy, Debug, Default)]
struct Shape {
    /// How far it reaches from its middle (m). 0: it goes by its number, as all others.
    reach: f32,
    /// Whether another vehicle is in there with it. If not, all that is in there is its own.
    others: bool,
    /// Those of them its tail can be over, the nearest first.
    low: [Option<Who>; BESIDE],
}

/// Which vehicle, and its box.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Who {
    entity: usize,
    id: u32,
    sides: Box3,
}

/// So many of the nearest are told for each frame, by the frame itself: a picture comes a few
/// frames late, and by then a car that bends or goes over a bump has turned and leans otherwise,
/// which moves the snow on it.
const SENT: usize = 4;
/// The numbers for each; then those for the first one's shape, and for the boxes of so many beside it
/// (see [`shape`]).
const SAYS: usize = 16;
const BESIDE: usize = 2;
const BOX: usize = 12;
const SHAPE: usize = SAYS + BESIDE * BOX;
pub(super) const TOLD: usize = SENT * SAYS + SHAPE;
/// The nearest helicopter goes by its shape up to so far from the camera (m).
const SHAPED: f32 = 60.0;
/// Behind its middle by more than this part of its length it is its tail, which begins this part of its
/// height up; and to its sides there is only the rotor, from this part on.
const TAIL: f32 = 0.05;
const TAIL_UP: f32 = 0.35;
const ROTOR_UP: f32 = 0.75;
/// What is no higher than this part of it can be under its tail.
const UNDER: f32 = 0.6;
/// A box is so much larger than the vehicle on each side (m), and what is beside a helicopter may come so
/// much nearer until the next picture.
const LOOSE: f32 = 0.05;
const NEARS: f32 = 1.0;
/// The game moves its vehicles on while the last frame is still being drawn, so what is read then
/// is of the one frame at one time and of the next at another. Each frame has one of two numbers;
/// where it is closed, its vehicles are as it will show them: they are looked at there, and drawn
/// with is what was seen for the number the drawing has. So many closed frames are kept.
const FRAMES: usize = 4;
type Closed = [Option<(usize, Pose)>; FRAMES];
#[derive(Clone, Copy)]
struct Rider {
    who: Who,
    laid: Pose,
    keeps: f32,
    shape: Shape,
    /// As they were when the last frames were closed, with those frames' numbers (the newest last).
    closed: Closed,
    /// As the last frames found them while they were drawn, for when that is not known.
    seen: [Option<Pose>; 3],
}

/// The nearest vehicles, in the order of their numbers in a picture.
#[derive(Default)]
pub(super) struct Riders {
    all: [Option<Rider>; SENT],
    /// Those the first one's tail can be over.
    low: [Option<(Who, Closed)>; BESIDE],
    late: Late,
}

/// Which of the last frames is the one that is drawn: how unsteadily the camera of the drawn frames
/// goes along with the nearest car, by where it was when that frame was closed, one and two before
/// that, and when it was drawn. A game shows a car and its camera of the same moment, so the
/// steadiest of these is the one that is drawn. By the program that is the first; should another be
/// much steadier, that is taken.
#[derive(Default)]
struct Late {
    /// Which it is: so many frames before, or [`WHEN_DRAWN`].
    drawn: usize,
    frames: u32,
    off: [[f32; 2]; 4],
    known: u32,
    shakes: [f32; 4],
}

const WHEN_DRAWN: usize = 3;
/// So many frames of driving say enough (about 5 s), and so many are looked at.
const ENOUGH: u32 = 300;
const ALL: u32 = 1200;

impl Riders {
    /// Those of a new picture; what is known of them stays.
    pub(super) fn now(&mut self, cars: &[Bared]) {
        let low = cars.first().map_or([None; BESIDE], |c| c.shape.low);
        self.low = low.map(|who| {
            let who = who?;
            let was = self.low.iter().flatten().find(|l| (l.0.entity, l.0.id) == (who.entity, who.id)).map(|l| l.1);
            let told = || self.all.iter().flatten().find(|r| (r.who.entity, r.who.id) == (who.entity, who.id)).map(|r| r.closed);
            Some((who, was.or_else(told).unwrap_or([None; FRAMES])))
        });
        self.all = std::array::from_fn(|n| {
            let c = cars.get(n)?;
            let was = self.all.iter().flatten().find(|r| (r.who.entity, r.who.id) == (c.who.entity, c.who.id));
            let (closed, seen) = was.map_or(([None; FRAMES], [None; 3]), |r| (r.closed, r.seen));
            Some(Rider { who: c.who, laid: c.laid, keeps: c.keeps, shape: c.shape, closed, seen })
        });
    }

    /// Whether there is one. As long as a picture has cars the pass is to be told something of
    /// them, be it 0: it looks where that would be.
    pub(super) fn any(&self) -> bool {
        self.all.iter().any(|r| r.is_some())
    }

    /// The frame with this number is closed: looks at them.
    pub(super) fn closed(&mut self, frame: usize) {
        self.close(frame, |who| pose(who.entity, who.id).map(|(m, at)| pose_of(&who.sides, &m, at)));
    }

    fn close(&mut self, frame: usize, look: impl Fn(&Who) -> Option<Pose>) {
        let told = self.all.iter_mut().flatten().map(|r| (r.who, &mut r.closed));
        for (who, closed) in told.chain(self.low.iter_mut().flatten().map(|l| (l.0, &mut l.1))) {
            closed.rotate_left(1);
            closed[FRAMES - 1] = look(&who).map(|p| (frame, p));
        }
    }

    /// What the pass is told of them when it draws the frame with this number (`None` if that is
    /// not known). All 0 for none.
    pub(super) fn told(&mut self, frame: Option<usize>, cam: Option<[f32; 2]>) -> [f32; TOLD] {
        self.tell(frame, cam, |who| pose(who.entity, who.id).map(|(m, at)| pose_of(&who.sides, &m, at)))
    }

    fn tell(&mut self, frame: Option<usize>, cam: Option<[f32; 2]>, look: impl Fn(&Who) -> Option<Pose>) -> [f32; TOLD] {
        let mut to = [0.0; TOLD];
        for (n, r) in self.all.iter_mut().enumerate() {
            let Some(r) = r else { continue };
            let before = |by: usize| closed_as(&r.closed, frame, by);
            let drawn = if self.late.drawn == WHEN_DRAWN { None } else { before(self.late.drawn) };
            let now = if drawn.is_none() || n == 0 { look(&r.who) } else { None };
            if let (0, Some(cam), [Some(a), Some(b), Some(c), Some(d)]) = (n, cam, [before(0), before(1), before(2), now]) {
                self.late.saw([a, b, c, d], cam);
            }
            let (p, keeps) = match (drawn, now) {
                (Some(p), _) => (p, r.keeps),
                (None, Some(p)) => {
                    r.seen = [r.seen[1], r.seen[2], Some(p)];
                    (steady(&mut r.seen).unwrap_or(p), 0.0)
                }
                _ => continue,
            };
            to[n * SAYS..][..SAYS].copy_from_slice(&says(&p, &r.laid, keeps));
            if n == 0 && r.shape.reach > 0.0 {
                let by = self.late.drawn;
                let low = self.low.map(|l| {
                    let (who, closed) = l?;
                    let then = if by == WHEN_DRAWN { None } else { closed_as(&closed, frame, by) };
                    Some((who.sides, then.or_else(|| look(&who))?))
                });
                to[SENT * SAYS..].copy_from_slice(&shape(&r.who.sides, &p, &r.shape, low));
            }
        }
        to
    }
}

/// As one was when the frame with this number was closed, or so many before that.
fn closed_as(closed: &Closed, frame: Option<usize>, by: usize) -> Option<Pose> {
    let last = closed.iter().rposition(|c| c.is_some_and(|c| Some(c.0) == frame))?;
    closed[last.checked_sub(by)?].map(|c| c.1)
}

impl Late {
    /// The car when the drawn frame was closed, one and two frames before, and now.
    fn saw(&mut self, cars: [Pose; 4], cam: [f32; 2]) {
        let [drawn, before, ..] = cars;
        let way = |a: &Pose, b: &Pose| (a[0] - b[0]).hypot(a[1] - b[1]);
        let step = way(&drawn, &before);
        if self.frames >= ALL || !(0.08..3.0).contains(&step) {
            self.known = 0; // stands, or put elsewhere
            return;
        }
        self.frames += 1;
        // How far behind each the camera is, and how unevenly that changes.
        for ((p, was), shakes) in cars.iter().zip(&mut self.off).zip(&mut self.shakes) {
            let far = (p[0] - cam[0]) * p[2].cos() + (p[1] - cam[1]) * p[2].sin();
            if self.known > 1 {
                *shakes += (far - 2.0 * was[1] + was[0]).abs().min(0.5);
            }
            *was = [was[1], far];
        }
        self.known += 1;
        if self.frames.is_multiple_of(ENOUGH) {
            self.drawn = self.steadiest();
        }
    }

    /// The first, unless the camera goes along with another at least twice as steadily.
    fn steadiest(&self) -> usize {
        let least = (1..self.shakes.len()).min_by(|a, b| self.shakes[*a].total_cmp(&self.shakes[*b])).unwrap_or(0);
        let sure = self.shakes[0] > 0.001 * self.frames as f32 && self.shakes[least] * 2.0 < self.shakes[0];
        if sure { least } else { 0 }
    }
}

/// How its right side rises, by a pose's number for that (see [`Pose`]).
fn rises(side: f32) -> f32 {
    if side.abs() > 1.0 { 2.0f32.copysign(side) - side } else { side }
}

/// Which way its right side, its front and its roof point.
fn axes(p: &Pose) -> [[f32; 3]; 3] {
    let ((s, c), front) = (p[2].sin_cos(), p[3].clamp(-0.99, 0.99));
    let flat = (1.0 - front * front).sqrt();
    let ahead = [c * flat, s * flat, front];
    // The right side level, and what is up then; tipped so that it rises as it does.
    let (level, up) = ([s, -c, 0.0], [-c * front, -s * front, flat]);
    let tip = (rises(p[4]) / flat).clamp(-0.99, 0.99);
    let even = (1.0 - tip * tip).sqrt().copysign(1.0 - p[4].abs());
    let right = [0, 1, 2].map(|i| level[i] * even + up[i] * tip);
    let up = [0, 1, 2].map(|i| up[i] * even - level[i] * tip);
    [right, ahead, up]
}

/// Half the length and the width of a box as seen from above, along the way it faces and across that,
/// and how far the middle of what is seen is from the pose's place (m): one that leans is
/// wider, and its roof is not over its floor.
fn from_above([lo, hi]: &Box3, p: &Pose) -> ([f32; 2], [f32; 2]) {
    let [wide, long, tall] = [0, 1, 2].map(|i| (hi[i] - lo[i]) * 0.5);
    let ([right, ahead, up], mid) = (axes(p), (lo[2] + hi[2]) * 0.5);
    let flat = (1.0 - ahead[2] * ahead[2]).sqrt();
    // Each of its edges reaches so far each way.
    let along = long * flat + (wide * (right[2] * ahead[2]).abs() + tall * (up[2] * ahead[2]).abs()) / flat;
    let across = wide * (up[2] / flat).abs() + tall * (right[2] / flat).abs();
    ([along, across], [up[0] * mid, up[1] * mid])
}

/// Of a car that is like `p` and has the pattern from where it was like `laid`: the two rows that
/// turn what is off its middle back to how that stood, each with where that was; its middle now
/// and how much of that pattern it has; which way its front points (east, north, up), and how its
/// right side rises. The pass turns the way its paint faces back by the same rows: snow lies on what
/// was level then, not on what is now.
fn says(p: &Pose, laid: &Pose, keeps: f32) -> [f32; SAYS] {
    let (now, then) = (axes(p), axes(laid));
    let row = |i: usize| [0, 1, 2].map(|j| (0..3).map(|k| then[k][i] * now[k][j]).sum::<f32>());
    let (a, b, [east, north, up]) = (row(0), row(1), now[1]);
    // The way north is never quite 0: that is how one that is told is known.
    let north = if north.abs() < 1e-6 { 1e-6 } else { north };
    [a[0], a[1], a[2], laid[0], b[0], b[1], b[2], laid[1], p[0], p[1], p[5], keeps, east, north, up, rises(p[4])]
}

/// What the pass is told of a helicopter's shape, as it is like `p`: how far it reaches (squared); half its
/// width, how far ahead its tail ends, and how high over its middle its body, its tail and its rotor begin
/// (m); which way its right side, its roof and its front point. Then for each of those its tail can be over
/// three rows: by them a place off the helicopter's middle is no more than 1 off that one's each way, if it is
/// in its box.
fn shape([lo, hi]: &Box3, p: &Pose, s: &Shape, low: [Option<(Box3, Pose)>; BESIDE]) -> [f32; SHAPE] {
    let mut to = [0.0; SHAPE];
    let ([right, ahead, up], at) = (axes(p), |part: f32| lo[2] + (hi[2] - lo[2]) * part);
    to[0] = s.reach * s.reach;
    // With nothing else in there all of it is its own.
    let own = [(hi[0] - lo[0]) * 0.5, (lo[1] - hi[1]) * TAIL, lo[2] + LOOSE, at(TAIL_UP), at(ROTOR_UP)];
    to[1..6].copy_from_slice(&if s.others { own } else { [1.0e9, -1.0e9, -1.0e9, -1.0e9, -1.0e9] });
    for (to, a) in to[6..15].chunks_exact_mut(3).zip([right, up, ahead]) {
        to.copy_from_slice(&a);
    }
    for (to, low) in to[SAYS..].chunks_exact_mut(BOX).zip(low) {
        let Some(([lo, hi], q)) = low else {
            to[3] = 2.0; // nothing is in there
            continue;
        };
        let (all, high) = (axes(&q), (lo[2] + hi[2]) * 0.5);
        // From its middle to the helicopter's.
        let off: [f32; 3] = std::array::from_fn(|i| [p[0] - q[0], p[1] - q[1], p[5] - q[5]][i] - all[2][i] * high);
        for (i, (to, a)) in to.chunks_exact_mut(4).zip(all).enumerate() {
            let half = (hi[i] - lo[i]) * 0.5 + LOOSE;
            to[..3].copy_from_slice(&a.map(|v| v / half));
            to[3] = (0..3).map(|k| a[k] * off[k]).sum::<f32>() / half;
        }
    }
    to
}

/// The last pose, a little by the line through the last three: the game may have moved the
/// vehicle on for the next frame by the time it is looked at, one time but not the other.
fn steady(seen: &mut [Option<Pose>; 3]) -> Option<Pose> {
    let last = seen[2]?;
    let far = |p: &Pose| (p[0] - last[0]).hypot(p[1] - last[1]) > 6.0 || turned(p[2] - last[2]).abs() > 0.6;
    if seen[1].is_some_and(|p| far(&p)) {
        (seen[0], seen[1]) = (None, None); // put elsewhere
    }
    let (Some(a), Some(b)) = (seen[0], seen[1]) else { return Some(last) };
    Some(std::array::from_fn(|i| {
        let off = |p: &Pose| if i == 2 { turned(p[i] - last[i]) } else { p[i] - last[i] };
        last[i] - off(&a) / 6.0 + off(&b) / 3.0
    }))
}

/// A colour with 16 bits, twice, as both of a block's.
fn colours(a: u16, b: u16) -> u64 {
    // The first point takes the one, the second the other.
    u64::from(a) | u64::from(b) << 16 | 1 << 34
}

/// A number from `lo` to `hi` in 16 bits.
fn word(v: f32, lo: f32, hi: f32) -> u16 {
    ((v - lo) / (hi - lo) * 65535.0).round().clamp(0.0, 65535.0) as u16
}
fn unword(w: u16, lo: f32, hi: f32) -> f32 {
    lo + f32::from(w) * (hi - lo) / 65535.0
}

impl Bared {
    /// Its place from `from` to `to` seconds on.
    pub(super) fn over(&self, from: f32, to: f32) -> Bared {
        let mid = [0, 1].map(|i| self.mid[i] + self.speed[i] * (from + to) * 0.5);
        let long = self.speed[0].hypot(self.speed[1]) * (to - from) * 0.5;
        let side = (self.speed[0] * self.ahead[1] - self.speed[1] * self.ahead[0]).abs();
        let wide = if side > SIDEWAYS { side * (to - from) * 0.5 } else { 0.0 };
        Bared { mid, half: [self.half[0] + long, self.half[1] + wide], ..*self }
    }

    /// The same, and of the player's all that he may get to by then as he turns.
    fn gets_to(&self, from: f32, to: f32) -> Bared {
        let is = self.over(from, to);
        let aside = if self.his { (0.5 * TURNS * to * to).min(self.speed[0].hypot(self.speed[1]) * to) } else { 0.0 };
        Bared { half: [is.half[0], is.half[1] + aside], ..is }
    }

    /// Whether the player's may get to this place, by how far aside that is; true of all others. (On a bend it gets as far aside as half the square of the way there, over
    /// the bend's radius.)
    fn may_get_to(&self, p: [f32; 2]) -> bool {
        let fast = self.speed[0].hypot(self.speed[1]);
        if !self.his || fast < STAYS_PUT {
            return true;
        }
        let ([x, y], size) = ([0, 1].map(|i| p[i] - self.mid[i] - self.aside[i]), self.half[0].hypot(self.half[1]) + ABOUT);
        let aside = (x * self.speed[1] - y * self.speed[0]).abs() / fast;
        aside <= size + 0.5 * TURNS * ((x.hypot(y) + size) / fast).powi(2)
    }

    /// Whether the small picture is to have it at another place now.
    pub(super) fn moves(&self) -> bool {
        self.moved && self.speed[0].hypot(self.speed[1]) > 0.3 && self.lone() == 0
    }

    /// Which one this is, if it goes by its shape and has a pattern all its own (0: it does not). Then the
    /// picture says only how much of its snow is left, and where it is each frame does ([`Riders`]).
    pub(super) fn lone(&self) -> usize {
        if self.shape.reach > 0.0 && self.keeps >= 1.0 && self.record.ground == 0.0 { self.who.entity } else { 0 }
    }

    /// Whether the place it is at is its own in the pictures.
    fn has_its_place(&self) -> bool {
        !self.above && self.shape.reach == 0.0
    }

    pub(super) fn off(&self, p: [f32; 2]) -> f32 {
        (self.mid[0] - p[0]).hypot(self.mid[1] - p[1])
    }

    /// The same from his eyes: from the air those far below are not near.
    pub(super) fn from(&self, cam: [f32; 3]) -> f32 {
        self.off([cam[0], cam[1]]).hypot(self.record.high - cam[2])
    }

    /// Whether it stands with nothing but a thin layer, the same all over: that looks alike on any such one.
    fn is_even(&self) -> bool {
        let r = &self.record;
        r.gone >= 1.0 && r.ground >= 1.0 && r.tile == 0 && self.prints == 0
    }

    /// Whether nothing can be seen on it: then it looks alike whatever else is said of it, wherever it is.
    fn is_bare(&self) -> bool {
        self.record.gone >= 1.0 && self.record.new <= BARE
    }

    /// How much of what is left of its snow the pass shows as a thin layer, in steps from 0 to [`SHARED`].
    fn layer(&self) -> usize {
        let left = (1.0 - self.record.gone).max(self.record.new);
        ((left - SHOWS[0]) / (SHOWS[1] - SHOWS[0]) * SHARED as f32).round().clamp(0.0, SHARED as f32) as usize
    }

    /// Whether any of it may be in the small picture with this south-west corner.
    fn is_about(&self, corner: [f32; 2]) -> bool {
        (0..2).all(|i| (self.mid[i] - corner[i] - SPAN * 0.5).abs() < SPAN * 0.5 + OUT_OF_IT)
    }

    /// What is told of its snow, in steps the eye does not see.
    pub(super) fn state(&self) -> [u8; 5] {
        if self.is_bare() {
            return [0, 0, 250, 0, 0];
        }
        let [ground, new, gone] = [self.record.ground, self.record.new, self.record.gone].map(|v| (v * 250.0) as u8);
        [ground, new, gone, (self.keeps * 8.0) as u8, self.prints]
    }

    /// Which one with all its snow this is and where, in steps that matter for whose a block is ([`share`]).
    pub(super) fn place(&self) -> [u8; 5] {
        let [x, y, turn] = [self.mid[0] * 20.0, self.mid[1] * 20.0, self.turn * 40.0].map(|v| v.floor() as i32 as u8);
        [self.who.id as u8, (self.who.id >> 8) as u8, x, y, turn]
    }

    /// Gives the blocks (column, row) of a picture from its south-west corner that lie on it.
    pub(super) fn blocks(&self, from: [f32; 2], blocks: usize, mut to: impl FnMut(usize)) {
        let size = STEP * 4.0;
        let north = from[1] + blocks as f32 * size;
        let half = self.half.map(|v| v + ABOUT);
        let mid = [self.mid[0] + self.aside[0], self.mid[1] + self.aside[1]];
        let [ax, ay] = self.ahead;
        let far = [ax.abs() * half[0] + ay.abs() * half[1], ay.abs() * half[0] + ax.abs() * half[1]];
        let on = |v: f32| (v / size).floor().clamp(-1.0, blocks as f32) as isize;
        let (x, y) = ([-1.0, 1.0].map(|s| on(mid[0] - from[0] + s * far[0])), [-1.0, 1.0].map(|s| on(north - mid[1] + s * far[1])));
        for by in y[0].max(0)..=y[1].min(blocks as isize - 1) {
            for bx in x[0].max(0)..=x[1].min(blocks as isize - 1) {
                let p = [from[0] + (bx as f32 + 0.5) * size - mid[0], north - (by as f32 + 0.5) * size - mid[1]];
                if (p[0] * ax + p[1] * ay).abs() <= half[0] && (p[0] * ay - p[1] * ax).abs() <= half[1] {
                    to(by as usize * blocks + bx as usize);
                }
            }
        }
    }

    /// How far it can be from its middle, as seen from above, so many seconds on (m).
    fn reach(&self, by: f32) -> f32 {
        self.half[0].hypot(self.half[1]) + self.aside[0].hypot(self.aside[1]) + self.speed[0].hypot(self.speed[1]) * by + BLOCK
    }

    /// Its record's words, for a picture from this south-west corner.
    fn words(&self, from: [f32; 2]) -> [u16; WORDS] {
        let r = &self.record;
        let at = [self.mid[0] - from[0], from[1] + SPAN - self.mid[1]].map(|v| word(v, 0.0, SPAN));
        // Turned back to how it faced, and moved back from where the words say it is. One that
        // stands as it did has the ground's pattern as that is.
        let mid = [from[0] + unword(at[0], 0.0, SPAN), from[1] + SPAN - unword(at[1], 0.0, SPAN)];
        let then = if self.own { r.then } else { (mid, self.turn) };
        let (sin, cos) = turned(then.1 - self.turn).sin_cos();
        let (rise, [ax, ay]) = (r.rise, self.ahead);
        let one = |v: f32| word(v, -1.0, 1.0);
        let [part, new] = [r.ground, r.new].map(|v| (v.clamp(0.0, 1.0) * 63.0).round() as u16);
        [
            u16::from(r.seed[0] & 31) << 11 | part << 5 | u16::from(r.seed[1] & 31),
            u16::from(r.tile & 31) << 11 | new << 5 | u16::from(r.apart & 31),
            word(r.gone, 0.0, 1.0),
            one(ax),
            one(ay),
            one(rise[0]),
            one(rise[1]),
            at[0],
            at[1],
            word(self.speed[0], -SPEEDS, SPEEDS),
            word(self.speed[1], -SPEEDS, SPEEDS),
            one(cos),
            one(sin),
            word(then.0[0] - mid[0], -WAY, WAY),
            word(then.0[1] - mid[1], -WAY, WAY),
            word(r.high, HEIGHTS[0], HEIGHTS[1]),
            r.top[0],
            r.top[1],
        ]
    }
}

/// How tall a flat car, one to go off the road with, and a van are (m); and by that where a roof's front edge is, ahead of the
/// middle, and how long it is (of the length of all), how much later than there its rear edge loses its snow, and
/// how much of it is to be gone before it does at the front.
const TALL: [f32; 3] = [1.45, 1.78, 2.15];
const ROOF: [[f32; 3]; 4] = [[0.03, 0.075, 0.17], [0.27, 0.50, 0.62], [0.42, 0.52, 0.72], [0.24, 0.17, 0.07]];
/// What is higher than all but this part of its height is its roof; a bus is roof from end to end, and so is each that is
/// longer than the second (m), more and more from the first on.
const UPPER: f32 = 0.22;
const LONG: [f32; 2] = [6.5, 8.5];
/// Where a panel without a clear coat is taken for the bonnet: from so far (m) ahead of the roof's front edge on, which is
/// beyond the foot of most windscreens, as a dashboard reaches up to that. In steps of the second number, from 1 m on.
/// What is no taller than the third and longer than the fourth has a boot, no tailgate.
const BONNET: [f32; 4] = [1.05, 0.1, 1.52, 4.4];
/// Those as wide as this (m) are cars.
const WIDE: std::ops::Range<f32> = 1.2..3.4;
/// Where one that is not told for each frame is faster than this (m/s), an edge that goes by how far ahead it is would shimmer.
const STEADY: f32 = 6.0;

/// Where the wind takes a vehicle's snow first, for the pass. A place keeps its snow the longer, the higher a number is
/// that the pass works out from the pattern and from this: on the roof what it has at the middle less so much for each m
/// ahead; on all that is lower the same for the hood, but no more than for what lies behind the cabin, out of the wind. So
/// each part goes from its own front edge backwards, all at the same time, and the last is before the windscreen and behind the
/// rear window. `steep` (0 to 1): with less than all of it each part goes more as one, by its middle. The words: the roof's for
/// each m (5 bits), from how high over the middle it is roof (6), what the roof has at the middle (5); then the hood's for each
/// m (5) and at the middle (6), and where it has snow without a clear coat: whether it has a boot (1), and how far ahead of
/// the middle its bonnet surely begins, so many times 0.1 m beyond 1 m (4). With 0 for all 5 it has none there.
fn top([lo, hi]: &Box3, flies: bool, steep: f32) -> [u16; 2] {
    let [wide, long, tall] = [0, 1, 2].map(|i| hi[i] - lo[i]);
    let part = |v: f32, from: f32, step: f32, most: f32| ((v - from) / step).round().clamp(0.0, most) as u16;
    let say = |up: f32, roof: [f32; 2], hood: [f32; 2], matt: u16| {
        let each = [roof, hood].map(|p| part(p[0], 0.0, 0.02, 31.0) << 11);
        [each[0] | part(up, -1.0, 0.05, 63.0) << 5 | part(roof[1], 0.0, 0.025, 31.0), each[1] | part(hood[1], 0.3, 0.035, 63.0) << 5 | matt]
    };
    if flies || !WIDE.contains(&wide) {
        return say(-1.0, [0.085, 0.6], [0.0, 0.6], 0); // from its nose to its tail
    }
    let n = usize::from(tall > TALL[1]);
    let by = ((tall - TALL[n]) / (TALL[n + 1] - TALL[n])).clamp(0.0, 1.0);
    let [front, whole, later, first] = ROOF.map(|v| v[n] + (v[n + 1] - v[n]) * by);
    let bus = ((long - LONG[0]) / (LONG[1] - LONG[0])).clamp(0.0, 1.0);
    let front = front * long * (1.0 - bus) + (long * 0.5 - 0.35) * bus;
    let whole = whole * long * (1.0 - bus) + (long - 0.7) * bus;
    // By the middle of the roof, and of the hood, that begins about so far (m) before that.
    let flat = |each: f32, there: f32, mid: f32| [each * steep, there - each * (1.0 - steep) * mid];
    let roof = flat(later / whole, first + later / whole * front, front - whole * 0.5);
    let boot = u16::from(tall < BONNET[2] && long > BONNET[3]);
    let matt = boot << 4 | part(front + BONNET[0], 1.0, BONNET[1], 15.0).max(1);
    say(hi[2] - tall * UPPER, roof, flat(0.36, 0.3 + 0.36 * (long * 0.5 - 0.15), (front + 0.6 + long * 0.5) * 0.5), matt)
}

/// The blue in the large picture of one whose top is white to this part (0 to 1): the pass shows next to nothing by the first
/// two steps from none on, a third more by each of the next, and then all.
fn far_off(white: f32) -> u64 {
    match white {
        w if w < 0.02 => NONE,
        w if w < 0.99 => NONE + 2 + (w * 3.0 - 0.15).round() as u64,
        _ => FULL - 1,
    }
}

/// Where a place is on a vehicle: so far ahead of the middle of its box, to its left and over it
/// (m). As the pass reckons it for the nearest; for the others it has that right as long as they do
/// not lean much.
fn on_it(p: &Pose, at: [f32; 3]) -> [f32; 3] {
    let ([right, ahead, up], off) = (axes(p), [at[0] - p[0], at[1] - p[1], at[2] - p[5]]);
    let by = |a: [f32; 3]| (0..3).map(|i| a[i] * off[i]).sum::<f32>();
    [by(ahead), -by(right), by(up)]
}

/// How far apart a tile's points are on a vehicle half as long and wide as this, in PARTs: all of
/// it is to be in there.
fn apart(half: [f32; 2]) -> u8 {
    let most = (half[0] / TILE[0] as f32).max(half[1] / TILE[1] as f32) * 2.0;
    (most / PART - 0.01).ceil().clamp(FINEST, 31.0) as u8
}

/// The blocks of a tile with these prints as they look at `now`: the vehicle's front is to the
/// right, its left side up. It is the middle of a picture as long and as wide as that is long.
fn drawn(prints: &[Line], apart: u8, now: u64, bubble: Bubble) -> Vec<u64> {
    let [long, wide] = TILE;
    let mut s = Sheet::new([0.0; 2], long, 0.0, stays(), now);
    s.hold(bubble);
    // It goes into the picture in blocks.
    s.fine = Vec::new();
    s.press = Vec::new();
    // The outermost points stay snow: they stand for all there is beyond them.
    s.clip = [1, long - 2, (long - wide) / 2 + 1, (long + wide) / 2 - 2];
    let by = STEP / (f32::from(apart) * PART);
    for l in prints {
        // A small paw's in the middle of the nearest point, as on the ground.
        let whole = |v: f32| if l.a == l.b { ((v / STEP).floor() + 0.5) * STEP } else { v };
        let [a, b] = [l.a, l.b].map(|p| p.map(|v| whole(v * by)));
        // Where the points are far apart, no thinner than they can show.
        // Not as high as in the world: on a car none lies over another.
        s.mark(&Line { a, b, half: l.half * by.max(1.0), z: [0; 2], pass: 0, tread: [0; 2], ..*l }, None);
    }
    for (i, c) in s.cover.iter_mut().enumerate() {
        *c = (*c).max(THIN.0 + (THIN.1 * (super::grain_at((i % long) as i64, (i / long) as i64) + 1.0)) as u8);
    }
    for i in (0..s.marked.len()).filter(|&i| s.marked[i]).collect::<Vec<_>>() {
        s.pack_block(i % (long / 4), i / (long / 4));
    }
    s.packed[(long - wide) / 8 * (long / 4)..][..NO_PRINTS.len()].to_vec()
}

/// Which of these prints the points of a tile name, so far apart on the vehicle (m), and the words of all of them.
fn named(mut marks: Vec<Mark>, apart: f32) -> (Vec<u16>, [Vec<u16>; MARK_WORDS]) {
    let [long, wide] = TILE;
    // Those close to each other have numbers close to each other.
    marks.sort_by(|a, b| a.mid[0].total_cmp(&b.mid[0]));
    // Which of them are about each point, and in which of the places there.
    let mut about: Vec<Vec<(usize, u32)>> = vec![Vec::new(); long * wide];
    let (round, half) = (ROUND.max(ROUND_OF * apart), [long, wide].map(|n| (n as f32 - 1.0) * 0.5));
    for (n, m) in marks.iter().enumerate() {
        // The tile's first row is the vehicle's left side.
        let mid = [m.mid[0] / apart + half[0], half[1] - m.mid[1] / apart];
        let to = |v: f32, n: usize| v.clamp(0.0, n as f32 - 1.0) as usize;
        let (by, inside) = (0.2 / apart + 1.5, m.outline());
        for y in to(mid[1] - by, wide)..=to(mid[1] + by, wide) {
            for x in to(mid[0] - by, long)..=to(mid[0] + by, long) {
                let is = |dx: f32, dy: f32, by: f32| inside([(x as f32 + dx - half[0]) * apart, (half[1] - y as f32 - dy) * apart]) > -by;
                if !is(0.0, 0.0, round + apart * 0.71) {
                    continue;
                }
                let place = |i: usize| (i as f32 + 0.5) / PLACES as f32 - 0.5;
                let there = (0..PLACES * PLACES).filter(|&i| is(place(i % PLACES), place(i / PLACES), round)).fold(0, |all, i| all | 1u32 << i);
                if there != 0 {
                    about[y * long + x].push((n, there));
                }
            }
        }
    }
    let mut names = vec![NO_NAME; long * wide];
    for (i, name) in names.iter_mut().enumerate() {
        // A block's first point says other things: the next one has what is about both.
        let first = |i: usize| i / long % 4 == 0 && i % long % 4 == 0;
        if first(i) {
            continue;
        }
        let mut here: Vec<(usize, u32)> = about[i].clone();
        for &(n, there) in about[i - usize::from(i % long > 0)].iter().filter(|_| i % long > 0 && first(i - 1)) {
            match here.iter_mut().find(|h| h.0 == n) {
                Some(h) => h.1 |= there << (PLACES * PLACES),
                None => here.push((n, there << (PLACES * PLACES))),
            }
        }
        // The one that is seen in the most of it, and the one that adds the most to that. (Of a full one nothing is.)
        let seen = |n: usize, there: u32| there.count_ones() as f32 * (1.0 - marks[n].full);
        let most = |but: Option<(usize, u32)>| {
            let adds = |&(n, there): &(usize, u32)| (n, there, seen(n, there & !but.map_or(0, |b| b.1)));
            let near = |n: usize| but.is_none_or(|b| n != b.0 && n.abs_diff(b.0) < MORE);
            here.iter().map(adds).filter(|a| a.2 > 0.0 && near(a.0)).max_by(|a, b| a.2.total_cmp(&b.2)).map(|a| (a.0, a.1))
        };
        if let Some(one) = most(None) {
            let other = most(Some(one)).map_or(one.0, |o| o.0);
            *name = (one.0 as u16 + 1) << 5 | (other + MORE - one.0) as u16;
        }
    }
    let words: Vec<_> = marks.iter().map(|m| m.words([long, wide].map(|n| n as f32 * apart))).collect();
    (names, std::array::from_fn(|i| std::iter::once(0).chain(words.iter().map(|w| w[i])).collect()))
}

/// Lowers a block's blue to this; notes in `was` what it was.
fn blue(packed: &mut [u64], i: usize, to: u64, was: &mut Vec<(usize, u64)>) {
    let old = packed[i];
    if to < old & 0x1F {
        was.push((i, old));
        packed[i] = old & !(0x1F | 0x1F << 16) | to | to << 16;
    }
}

/// Has a block's blue say this; notes in `was` what it was.
fn says_now(packed: &mut [u64], i: usize, to: u64, was: &mut Vec<(usize, u64)>) {
    let old = packed[i];
    if to != old & 0x1F {
        was.push((i, old));
        packed[i] = old & !(0x1F | 0x1F << 16) | to | to << 16;
    }
}

/// How a vehicle is known in the small picture.
#[derive(Clone, Copy, PartialEq)]
enum Known {
    /// Not at all: it is not in there, or has all its snow and its prints are left out.
    Not,
    /// By a number of its own.
    Own,
    /// By that of all with a layer about as thick as this, in steps the pass shows (0: nothing is seen of it).
    Layer(usize),
    /// By one it shares with such as stand with a thin layer that is even, the most alike.
    Even,
}

/// How each of `cars` is known. They come as [`Coats::seen_by`] has them: first those the pass is told of, whose number is
/// their place, then the nearest. None with less than all its snow may be without a number: it would have all of it at
/// once. In a jam, or low over a full car park where a helicopter blows, there are too few. Then all with nothing left
/// share one, which nobody sees, and those farthest off share some by how much they have.
fn known(cars: &[Bared], there: impl Fn(&Bared) -> bool) -> Vec<Known> {
    let mut is: Vec<Known> = cars.iter().enumerate().map(|(n, c)| if n < SENT || there(c) { Known::Own } else { Known::Not }).collect();
    if is.iter().filter(|k| **k == Known::Own).count() <= CARS {
        return is;
    }
    let mut own = Vec::new();
    for (n, c) in cars.iter().enumerate().skip(SENT).filter(|(n, _)| is[*n] == Known::Own).collect::<Vec<_>>() {
        if c.is_bare() {
            is[n] = Known::Layer(0);
        } else if c.is_even() {
            is[n] = Known::Even;
        } else {
            own.push(n);
        }
    }
    // As many keep their own as leave enough for all others.
    let even = is.iter().filter(|k| **k == Known::Even).count().min(SHARED);
    let mut layers = [0; SHARED + 1];
    is.iter().for_each(|k| if let Known::Layer(l) = k { layers[*l] += 1 });
    while SENT + own.len() + even + layers.iter().filter(|l| **l > 0).count() > CARS {
        let Some(n) = own.pop() else { break };
        is[n] = if cars[n].own { Known::Layer(cars[n].layer()) } else { Known::Not };
        if let Known::Layer(l) = is[n] {
            layers[l] += 1;
        }
    }
    is
}

/// The number each of `cars` has in the small picture with this south-west corner, and what is said of each number.
fn numbers(cars: &[Bared], corner: [f32; 2]) -> (Vec<Option<usize>>, Vec<Bared>) {
    let is = known(cars, |c| c.is_about(corner));
    let all = |k: Known| (0..cars.len()).filter(|&n| is[n] == k).collect::<Vec<usize>>();
    // Who shares each, and what is said of it.
    let mut sets: Vec<(Vec<usize>, Bared)> = all(Known::Own).into_iter().map(|n| (vec![n], cars[n])).collect();
    for (layer, of) in (0..=SHARED).map(|l| (l, all(Known::Layer(l)))).filter(|(_, of)| !of.is_empty()) {
        let first = cars[of[0]];
        // It may drive: so it goes by the way the paint faces alone, as the ground's pattern would run over it.
        let new = match layer {
            0 => 0.0,
            SHARED => 1.0,
            _ => SHOWS[0] + (SHOWS[1] - SHOWS[0]) * layer as f32 / SHARED as f32,
        };
        let all = Bared { record: Record { gone: 1.0, new, ..Record::default() }, ahead: [1.0, 0.0], turn: 0.0, speed: [0.0; 2], ..first };
        sets.push(if of.len() == 1 { (of, first) } else { (of, all) });
    }
    let mut like: Vec<Vec<usize>> = all(Known::Even).into_iter().map(|n| vec![n]).collect();
    like.sort_by(|a, b| cars[a[0]].record.new.total_cmp(&cars[b[0]].record.new));
    let mean = |of: &Vec<usize>| of.iter().map(|&n| cars[n].record.new).sum::<f32>() / of.len() as f32;
    while like.len() > CARS - sets.len() {
        let off = |i: usize| mean(&like[i + 1]) - mean(&like[i]);
        let i = (0..like.len() - 1).min_by(|&a, &b| off(a).total_cmp(&off(b))).unwrap_or(0);
        let next = like.remove(i + 1);
        like[i].extend(next);
    }
    sets.extend(like.into_iter().map(|of| (mean(&of), of)).map(|(new, of)| {
        let first = cars[of[0]];
        (of, Bared { record: Record { new, ..first.record }, ..first })
    }));
    let mut of = vec![None; cars.len()];
    sets.iter().enumerate().for_each(|(i, (all, _))| all.iter().for_each(|&n| of[n] = Some(i)));
    (of, sets.into_iter().map(|s| s.1).collect())
}

/// Where a vehicle is at the start, in the middle and at the end of the time a picture is seen in; all the same for one
/// that stands.
struct Over<'a> {
    of: &'a Bared,
    mid: [[f32; 2]; 3],
    stands: bool,
}

impl<'a> Over<'a> {
    fn new(of: &'a Bared, from: f32, to: f32) -> Over<'a> {
        let at = |t: f32| [0, 1].map(|i| of.mid[i] + of.aside[i] + of.speed[i] * t);
        Over { of, mid: [at(from), at((from + to) * 0.5), at(to)], stands: of.speed[0].hypot(of.speed[1]) < STAYS_PUT }
    }

    /// How much of the block with its middle there (0 to 1, about) is on it at one of these times.
    fn part(&self, at: usize, p: [f32; 2]) -> f32 {
        let ([x, y], [ax, ay]) = ([p[0] - self.mid[at][0], p[1] - self.mid[at][1]], self.of.ahead);
        let out = [(x * ax + y * ay).abs() - self.of.half[0], (x * ay - y * ax).abs() - self.of.half[1]];
        let most = out[0].max(out[1]);
        if most >= BLOCK * 0.5 {
            return 0.0;
        }
        let off = if most <= 0.0 { most } else { out[0].max(0.0).hypot(out[1].max(0.0)) };
        (0.5 - off / BLOCK).clamp(0.0, 1.0)
    }

    /// How far beyond its edge the block with its middle there is now (m; less than 0: on it).
    fn beyond(&self, p: [f32; 2]) -> f32 {
        let ([x, y], [ax, ay]) = ([0, 1].map(|i| p[i] - self.of.mid[i] - self.of.aside[i]), self.of.ahead);
        ((x * ax + y * ay).abs() - self.of.half[0]).max((x * ay - y * ax).abs() - self.of.half[1])
    }

    /// The same for all of them together, and the most of them.
    fn on(&self, p: [f32; 2]) -> [f32; 2] {
        if self.stands {
            let part = self.part(0, p);
            return [part * COUNTS, part];
        }
        let all = [0, 1, 2].map(|at| self.part(at, p));
        [all.iter().sum(), all.into_iter().fold(0.0, f32::max)]
    }

    /// Whether one of the two is over the other: a car on a lorry, or on a bridge and one under it. By where they are now:
    /// where one that drives will be it may lie in another one it only stops at.
    fn laps(&self, o: &Over) -> bool {
        let (a, b) = (self.of, o.of);
        let d = [0, 1].map(|i| b.mid[i] + b.aside[i] - a.mid[i] - a.aside[i]);
        // How far a box goes this way from its middle.
        let far = |b: &Bared, [x, y]: [f32; 2]| b.half[0] * (b.ahead[0] * x + b.ahead[1] * y).abs() + b.half[1] * (b.ahead[0] * y - b.ahead[1] * x).abs();
        let laps = |way: [f32; 2]| far(a, way) + far(b, way) - (d[0] * way[0] + d[1] * way[1]).abs();
        let above = (a.record.high - b.record.high).abs();
        let deep = || [a.ahead, [-a.ahead[1], a.ahead[0]], b.ahead, [-b.ahead[1], b.ahead[0]]].into_iter().map(laps).fold(f32::MAX, f32::min);
        above > OVER_ANOTHER || deep() > if above > LAPS_ABOVE[1] { LAPS_ABOVE[0] } else { LAPS }
    }
}

/// Whose snow a block tells of. It is half a metre wide, so two that are close together may both be on it: it is of the
/// one that is on it the most in all the time the picture is seen in, from `from` to `to` (s, from when they were where they
/// are said to be). One that stands counts for more there: its edge stays as it is as others go by. What is under
/// another one, as seen from the camera's height, has no part in the blocks that one is on. Where two reach into each other
/// it is of the one it is farther inside of. Where nobody is, one that
/// may come there up to `late` after that has it: a picture may be late, and without a number the snow would be another
/// one for that time. The first of these is for all but the player's, whose own is the second; where both may come it is of the other one. Those in `whole` have all
/// their snow, so nothing is said of them; `its` gets the blocks of `cars`, each with what is to be said of it.
fn share<'a>(cars: &[(&'a Bared, u64)], whole: impl Iterator<Item = &'a Bared>, (from, to, late): (f32, f32, [f32; 2]), corner: [f32; 2], blocks: usize, mut its: impl FnMut(usize, u64)) {
    let late = |c: &Bared| late[usize::from(c.his)];
    let one = |(c, says): (&'a Bared, Option<u64>)| (Over::new(c, from, to), says, c.reach(to + late(c)));
    let all: Vec<(Over, Option<u64>, f32)> = cars.iter().map(|&(c, says)| (c, Some(says))).chain(whole.map(|c| (c, None))).map(one).collect();
    let close = |(a, _, far): &(Over, Option<u64>, f32), (b, _, by): &(Over, Option<u64>, f32)| (0..2).all(|i| (a.of.mid[i] - b.of.mid[i]).abs() < far + by);
    // Which one is under which, and that is seen.
    let mut under: Vec<(usize, usize)> = Vec::new();
    for (i, a) in all.iter().enumerate().take(cars.len()) {
        let more = all.iter().enumerate().skip(i + 1).filter(|(_, b)| close(a, b) && a.0.laps(&b.0));
        under.extend(more.map(|(j, b)| if a.0.of.level <= b.0.of.level { (j, i) } else { (i, j) }));
    }
    let mut beside: Vec<usize> = Vec::new();
    // (What is said last of a block counts: so the nearest come last, and his comes first.)
    let his = (0..cars.len()).filter(|&i| cars[i].0.his);
    for i in his.chain((0..cars.len()).rev().filter(|&i| !cars[i].0.his)) {
        let c = &all[i];
        let (car, Some(says), _) = c else { break };
        beside.clear();
        beside.extend((0..all.len()).filter(|&j| j != i && all[j].1 != Some(*says) && close(c, &all[j])));
        let late = late(car.of);
        car.of.gets_to(from - late.min(LATE[0]) * 0.25, to + late).blocks(corner, blocks, |block| {
            if beside.is_empty() && !car.of.his {
                return its(block, *says);
            }
            let p = [corner[0] + ((block % blocks) as f32 + 0.5) * BLOCK, corner[1] + ((blocks - block / blocks) as f32 - 0.5) * BLOCK];
            if !car.of.may_get_to(p) {
                return;
            }
            let own = car.on(p)[0];
            let hidden = |i: usize| under.iter().any(|u| u.0 == i && all[u.1].0.on(p)[1] >= 0.5);
            let less = |j: usize| {
                let on = all[j].0.on(p)[0];
                on == 0.0 || own > 0.0 && (on < own || on == own && car.beyond(p) <= all[j].0.beyond(p)) || hidden(j)
            };
            if !hidden(i) && beside.iter().all(|&j| less(j)) {
                its(block, *says);
            }
        });
    }
}

/// What the large picture has to say of `cars`, whatever their order: another number once one more of them has less snow, or one
/// has less than before.
pub(super) fn said_far(cars: &[Bared]) -> u64 {
    let one = |c: &Bared| (u64::from(c.who.id) << 8 | c.blue).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    cars.iter().filter(|c| !c.above && c.blue < FULL).map(one).fold(0, u64::wrapping_add)
}

/// Puts what is left on `cars` into the large picture's blocks (both their colours have the same); notes in `was` what they
/// were. `whole`: see [`share`]. A block that is `beyond` says nothing of the ground there.
pub(super) fn put_far(cars: &[Bared], whole: &[Bared], (from, to): (f32, f32), packed: &mut [u64], corner: [f32; 2], blocks: usize, was: &mut Vec<(usize, u64)>, beyond: impl Fn(usize) -> bool) {
    // One over a car would take that one's snow; from far off nobody sees which snow is on it. One with prints alone has
    // all its snow here.
    let own: Vec<(&Bared, u64)> = cars.iter().filter(|c| !c.above && c.blue < FULL).map(|c| (c, c.blue)).collect();
    let whole = cars.iter().filter(|c| !c.above && c.blue >= FULL).chain(whole);
    share(&own, whole, (from, to, [0.0; 2]), corner, blocks, |i, to| {
        if !beyond(i) {
            blue(packed, i, to, was);
        }
    });
}

/// Puts the numbers and the records of `cars` into the small picture; notes in `was` what
/// was there. `from`, `to`: the time it is to be seen in, from when they were where they
/// are said to be (s). `whole`: those beside them that have all their snow and no number ([`share`]).
pub(super) fn put_all(cars: &[Bared], whole: &[Bared], (from, to): (f32, f32), packed: &mut [u64], corner: [f32; 2], blocks: usize, was: &mut Vec<(usize, u64)>) {
    let (numbers, said) = numbers(cars, corner);
    let own: Vec<(&Bared, u64)> = cars.iter().zip(numbers.iter().copied()).filter_map(|(c, n)| Some((c, n? as u64))).filter(|(c, _)| c.has_its_place()).collect();
    // One without a number has all its snow, too.
    let whole = whole.iter().chain(cars.iter().zip(&numbers).filter(|(c, n)| n.is_none() && c.has_its_place()).map(|(c, _)| c));
    share(&own, whole, (from, to, LATE), corner, blocks, |i, n| says_now(packed, i, n, was));
    // The picture's first row of blocks is farther out than it is ever used.
    for (n, c) in said.iter().enumerate() {
        let w = c.words(corner);
        for i in 0..BLOCKS {
            let at = n * BLOCKS + i;
            was.push((at, packed[at]));
            packed[at] = colours(w[i * 2], w.get(i * 2 + 1).copied().unwrap_or(0));
        }
    }
}

/// Those with a tile in the small picture, and that one's first block: two are at the right edge, then two at the
/// left one.
fn with_tiles(cars: &[Bared], blocks: usize) -> impl Iterator<Item = (&Bared, [usize; 2])> {
    let [right, down] = APART;
    let tiles = cars.iter().map(|b| (b, usize::from(b.record.tile))).filter(|b| b.1 != 0);
    tiles.map(move |(b, tile)| (b, [(tile % 4 * right + blocks - 2 * right) % blocks, tile / 4 * down + 1]))
}

/// Whether this block of the small picture is where records or tiles are.
pub(super) fn is_said(i: usize, blocks: usize) -> bool {
    let ([right, down], [x, y]) = (APART, [i % blocks, i / blocks]);
    // (No other picture has any.)
    if blocks != super::NEAR_SIDE / 4 {
        return false;
    }
    if y == 0 { x < CARS * BLOCKS } else { y <= (TILES / 4 + 1) * down && (x < 2 * right || x >= blocks - 2 * right) }
}

/// How much of the snow goes in a second at this speed, where so much is gone.
fn takes(speed: f32, gone: f32) -> f32 {
    if speed > FROM { (TAKES * speed * speed).min(MOST) * (LIGHT + (FIRM - LIGHT) * gone) } else { 0.0 }
}

/// How fast a vehicle goes by two of its wheels, the first and the last (m/s): as they are at opposite corners, how it
/// turns is not in it.
fn goes(set: usize) -> Option<f32> {
    let wheels = super::wheels_of(&rd::<super::SetHead>(set + 0x90)?);
    let of = |w: &usize| rd::<[f32; 3]>(rd::<usize>(w + super::WHEEL_TURNS).filter(|&s| s > 0x10000)? + 0x50);
    let (a, b) = (of(wheels.first()?)?, of(wheels.last()?)?);
    let fast = (a[0] + b[0]).hypot(a[1] + b[1]).hypot(a[2] + b[2]) * 0.5;
    (fast < 150.0).then_some(fast)
}

impl Drive {
    /// `passed` seconds later at this speed; `lies`: how much snow lies on those that stood
    /// all the time; `keeps`: it keeps the pattern it set off with. What is left.
    fn after(&mut self, speed: f32, passed: f32, snowing: bool, lies: f32, keeps: bool) -> f32 {
        self.loses(takes(speed, self.gone) * passed);
        let more = if speed < STANDS && snowing { 1.0 / GATHERS } else { -2.0 * takes(speed, 0.0) };
        self.new = (self.new + more * passed).clamp(0.0, 1.0).min(lies);
        if self.new >= lies && speed < STANDS && snowing {
            (self.gone, self.new) = (0.0, 0.0); // as all others
        }
        if self.off && speed > 0.3 {
            self.ground = (self.ground - speed * passed / OVER).max(0.0);
        } else if speed <= 0.3 && self.gone == 0.0 && !keeps && (self.ground > 0.0 || !self.off) {
            // Not before what it kept is let go of ([`Drive::seen`]): the pattern is this place's.
            self.ground = (self.ground + passed / BACK).min(1.0);
        }
        self.left()
    }

    /// So much more of what it had is gone.
    fn loses(&mut self, more: f32) {
        self.gone += more;
        if self.gone > LAST {
            self.gone = 1.0;
        }
    }

    /// What is left on it (0 to 1).
    fn left(&self) -> f32 {
        (1.0 - self.gone).max(self.new)
    }

    /// How much of its top is white, about (0 to 1), as measured on what the pass makes of it: what is gone goes in patches, and what
    /// fell on it since is too thin to be seen at first.
    fn shows(&self) -> f32 {
        let had = (1.13 - 1.54 * self.gone).max(1.3 * (1.0 - self.gone).powi(2));
        had.max((self.new - 0.27) * 2.35).clamp(0.0, 1.0)
    }

    /// It leans so much that its snow falls off (`over`: 0 to 1). What is left.
    fn falls(&mut self, over: f32, passed: f32) -> f32 {
        let (by, had) = (over * passed / FALLS_IN, self.shows());
        self.loses(by);
        self.new = (self.new - by).max(0.0);
        self.fell += had - self.shows();
        self.left()
    }

    /// Looked at again, `wheels`: how fast those say it goes (m/s). A change of its velocity shakes it, all at once or for as long
    /// as it brakes. Its places alone would not do for one that drives: by them it is a third faster or slower from one
    /// look to the next, as the game moves it on once a frame.
    fn feels(&mut self, looked: Instant, place: [f32; 3], wheels: impl FnOnce() -> Option<f32>) {
        let off = |p: [f32; 3]| [0, 1, 2].map(|i| p[i] - place[i]);
        let long = |[x, y, z]: [f32; 3]| x.hypot(y).hypot(z);
        let mut was = self.felt.back().copied();
        let same = was.filter(|f| f.place == place);
        // One that stands is not asked for it.
        let fast = if same.is_some_and(|f| f.fast < STANDS) { Some(0.0) } else { wheels() };
        let Some(mut fast) = fast else { return self.felt.clear() };
        if same.is_some_and(|f| f.fast >= STANDS && f.fast == fast) {
            return; // the game has not moved it on since
        }
        let passed = was.map_or(0.0, |f| looked.duration_since(f.looked).as_secs_f32());
        if was.is_some_and(|f| passed > STOPPED || long(off(f.place)) > PUT + 3.0 * fast.max(f.fast) * passed) {
            self.felt.clear();
            was = None;
        }
        let passed = if was.is_some() { passed.min(FRAME) } else { 0.0 };
        let at = was.map_or(0.0, |f| f.at + f64::from(passed));
        let ago = |f: &Felt| (at - f.at) as f32;
        while self.felt.front().is_some_and(|f| ago(f) > LATELY + TRAIL) {
            self.felt.pop_front();
        }
        // The line through its places.
        let last: Vec<(f32, [f32; 3])> = self.felt.iter().filter(|f| ago(f) <= TRAIL).map(|f| (-ago(f), off(f.place))).chain([(0.0, [0.0; 3])]).collect();
        let mean = last.iter().map(|p| p.0).sum::<f32>() / last.len() as f32;
        let wide = last.iter().map(|p| (p.0 - mean).powi(2)).sum::<f32>();
        let goes = [0, 1, 2].map(|i| last.iter().map(|p| (p.0 - mean) * p.1[i]).sum::<f32>() / wide);
        let seen = Some(long(goes)).filter(|_| last.len() > 2 && last[0].0 < -TRAIL * 0.5);
        let before = self.felt.iter().filter(|f| ago(f) <= LATELY);
        // One that just stood is known well enough by its places, if its wheels sleep still.
        if let Some(seen) = seen && before.clone().find(|f| f.seen.is_some()).is_some_and(|f| f.fast.max(f.seen.unwrap_or_default()) < STANDS) {
            fast = fast.max(seen * 0.75);
        }
        let way = seen.filter(|v| *v > 0.3).map_or(was.map_or([0.0; 3], |f| f.way), |v| goes.map(|g| g / v));
        let now = Felt { looked, at, place, fast, way, seen };
        if now.is_sure() {
            let sure = before.filter(|f| f.is_sure()).map(|f| (ago(f), [0, 1, 2].map(|i| way[i] * fast - f.way[i] * f.fast)));
            let hard = sure.clone().map(|(ago, [x, y, z])| x.hypot(y).hypot(z * UP_AND_DOWN) - KNOCK[0] - KNOCK[1] * ago).fold(0.0, f32::max) / KNOCK[2];
            // The same one is felt for a while: it counts once.
            let had = if hard < self.knock { (self.knock - passed).max(hard) } else { self.knock };
            self.owes += hard - had.min(hard);
            self.knock = had.max(hard);
            // And what takes longer.
            if let Some((ago, [x, y, _])) = sure.clone().next().filter(|(ago, _)| *ago > LATELY * 0.4) {
                self.owes += ((x.hypot(y) / ago).min(SLIDES[1]) - SLIDES[0]).max(0.0) * SLAB * passed;
            }
        }
        self.felt.push_back(now);
    }

    /// What it was shaken loose by falls off. What is left.
    fn drops(&mut self, passed: f32) -> f32 {
        let (part, had) = (if self.owes < 0.05 { 1.0 } else { (passed / FALLS_OFF).min(1.0) }, self.shows());
        let by = self.owes * part;
        self.owes -= by;
        let stays = (-by).exp();
        self.loses((1.0 - self.gone) * (1.0 - stays));
        self.new *= stays;
        self.fell += had - self.shows();
        self.left()
    }

    /// A helicopter's wind blows on it so strongly (0 to 1): the snow that fell where it stands gets thinner
    /// all over, down to a thin layer. Of what a drive left some more goes in the same patches, but not the
    /// last. `lies`: as much snow as there is on the others.
    fn blown(&mut self, strong: f32, passed: f32, lies: f32) {
        if self.gone == 0.0 {
            // As new snow, which is thinner where there is less of it: it looks the same.
            (self.gone, self.new) = (1.0, lies);
        }
        let by = WIND_TAKES * strong * passed;
        if self.gone < 1.0 {
            self.gone = self.gone.max((self.gone + by).min(1.0 - BLOWN));
        }
        self.new = self.new.min((self.new - by).max(1.0 - strong * (1.0 - BLOWN)));
    }

    /// It was on its way while snow fell: so much of it is on it.
    fn caught(&mut self, fell: f32) {
        if fell < 1.0 {
            (self.gone, self.new) = (1.0, fell);
        }
    }

    /// Whether it needs a record.
    fn own(&self) -> bool {
        self.gone > 0.0 || self.ground < 1.0 || self.off
    }

    /// Its pose at the last look and how fast that changes, by the line through the last ones.
    fn line(&self) -> Option<(Pose, Pose)> {
        let last = self.trail.back()?;
        let n = self.trail.len() as f32;
        let t = |p: &(Instant, Pose)| -last.0.duration_since(p.0).as_secs_f32();
        let mean = self.trail.iter().map(t).sum::<f32>() / n;
        let wide = self.trail.iter().map(|p| (t(p) - mean).powi(2)).sum::<f32>();
        if n < 4.0 || wide < 1.0e-4 {
            return None;
        }
        let of = |i: usize| {
            // From the last one, as a place far from the middle of the map has few digits.
            let off = |p: &(Instant, Pose)| if i == 2 { turned(p.1[i] - last.1[i]) } else { p.1[i] - last.1[i] };
            let mid = self.trail.iter().map(off).sum::<f32>() / n;
            let by = self.trail.iter().map(|p| (t(p) - mean) * (off(p) - mid)).sum::<f32>() / wide;
            (last.1[i] + mid - mean * by, by)
        };
        let all: [(f32, f32); 6] = std::array::from_fn(of);
        Some((all.map(|v| v.0), all.map(|v| v.1)))
    }

    /// It is somewhere else now, with its snow as it lay.
    fn put(&mut self, pose: Pose) {
        let [.., front, side, _] = self.then.unwrap_or(pose);
        self.then = Some([pose[0], pose[1], pose[2], front, side, pose[5]]);
    }

    /// First seen on its way: it leans as it goes, and was level when its snow fell.
    fn level(&mut self) {
        self.then.iter_mut().for_each(|t| (t[3], t[4]) = (0.0, 0.0));
    }

    /// Seen somewhere; `keeps`: it keeps the pattern it has.
    fn seen(&mut self, when: Instant, pose: Pose, keeps: bool) {
        // The way there says nothing of how fast it goes.
        if self.trail.back().is_some_and(|(_, p)| (p[0] - pose[0]).hypot(p[1] - pose[1]) > ELSEWHERE) {
            self.trail.clear();
        }
        self.trail.push_back((when, pose));
        while self.trail.len() > 2 && when.duration_since(self.trail[0].0).as_secs_f32() > TRAIL {
            self.trail.pop_front();
        }
        if self.ground <= 0.0 && !keeps {
            // No pattern of the ground is on it: any place will do.
            self.put(pose);
            self.off = false;
        }
        let then = *self.then.get_or_insert(pose);
        self.off |= (then[0] - pose[0]).hypot(then[1] - pose[1]) + turned(then[2] - pose[2]).abs() * 2.0 > OFF;
        if !self.own() {
            // As long as it has no record its snow lies by how it leans now.
            self.then = Some([then[0], then[1], then[2], pose[3], pose[4], then[5]]);
        }
    }
}

#[derive(Default)]
pub(super) struct Coats {
    all: HashMap<usize, Coat>,
    /// The snow's own time at the last look (ms): it stands behind the game's menu, and so does all here.
    then: Option<u64>,
    /// How much snow lies on those that stand (0 to 1).
    lies: f32,
    /// How much a vehicle has that comes over the road (0 to 1).
    pub(super) fell: f32,
    /// Whether the pass is told of the nearest for each frame.
    pub(super) tells: bool,
    /// The vehicle the player is in or was in last. The pass puts snow on what has no clear coat, as a matt roof, only on one with
    /// a record. So his has one with all its snow, too: else that would come there as he sets off.
    pub(super) his: Option<usize>,
    /// The bubble in which prints stay longer, now and as it was at the last look.
    pub(super) bubble: Bubble,
    was: Bubble,
    /// When he slept last (ms), and when he last loaded a game.
    slept: Option<u64>,
    loaded: Option<u64>,
    /// Those with all their snow close to one with less, as they stood at the last look.
    pub(super) whole: Vec<Bared>,
    /// How long nothing was looked at before this round (ms), if that is long ([`Self::begins`]).
    waited: u64,
}

/// Since when a vehicle is where it was first seen. For those on wheels [`super::marks::Marks`] alone decides, as the ground
/// below them goes by the same.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Since {
    /// Before the snow: all its snow is on it, and the ground below it is bare.
    Stood,
    /// It came over the snow: neither is so.
    Came,
    /// It drove meanwhile, with what it had on it: what is not known of that is not taken for all its snow.
    Drove,
    /// Not decided.
    Open,
    /// It has no wheels, so nothing is said of the ground below it.
    Apart,
}

/// Where a vehicle is and the way it faces, if it still is the same one.
fn pose(entity: usize, id: u32) -> Option<([[f32; 4]; 2], [f32; 3])> {
    if rd::<u32>(entity + 0x9C)? != id {
        return None;
    }
    let [right, ahead, _, at] = rd::<[[f32; 4]; 4]>(entity + 0x40)?;
    let at = super::feet::place(at);
    at.iter().chain(&right[..3]).chain(&ahead[..3]).all(|v| v.is_finite()).then_some(([right, ahead], at))
}

/// An angle as one between -pi and pi.
fn turned(v: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (v + PI).rem_euclid(TAU) - PI
}

/// The middle of its box, the way it faces on the ground and how it leans.
fn pose_of(sides: &Box3, [right, ahead]: &[[f32; 4]; 2], at: [f32; 3]) -> Pose {
    let [lo, hi] = sides;
    let (x, y) = ((lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5);
    let [east, north, high] = [0, 1, 2].map(|i| at[i] + right[i] * x + ahead[i] * y);
    // Its roof points down.
    let over = right[0] * ahead[1] < right[1] * ahead[0];
    let side = if over { 2.0f32.copysign(right[2]) - right[2] } else { right[2] };
    [east, north, ahead[1].atan2(ahead[0]), ahead[2], side, high]
}

impl Coats {
    /// A round of looks begins. If the last one is long ago nobody was gone meanwhile: that time counts as one look, for each such round, so that what is gone is let go of
    /// also where all of them are late.
    pub(super) fn begins(&mut self, now: u64) {
        let since = self.then.map_or(0, |t| now.saturating_sub(t));
        self.waited = if since > WAITED { since } else { 0 };
        if self.waited > 0 {
            self.all.values_mut().for_each(|c| c.looked += since - LOOK);
        }
    }

    pub(super) fn clear(&mut self) {
        self.all.clear();
        self.then = None;
    }

    /// Another game was loaded: none of the vehicles is the one it was, whatever the memory says.
    pub(super) fn loaded(&mut self, now: u64) {
        self.clear();
        (self.slept, self.loaded) = (None, Some(now));
    }

    /// The game gives the wheels' set of a vehicle that is gone to the next one it makes. What was the first one's may still be in
    /// memory as it was: so its coat would stay, and the other one, whose wheels these are now, had none and all its snow. It is let go of
    /// here, or followed without wheels if it has less than all its snow and may be there still.
    fn of_another(&mut self, set: usize, now: u64) {
        let is = |c: &Coat| set != c.entity && entity_of(set).is_some_and(|entity| entity != c.entity);
        let Some(was) = self.all.get(&set).is_some_and(is).then(|| self.all.remove(&set)).flatten() else { return };
        let lately = self.loaded.is_some_and(|at| now.saturating_sub(at) < WAKES);
        if was.drive.gone > 0.0 && !lately && pose(was.entity, was.id).is_some() && !self.all.values().any(|c| c.entity == was.entity) {
            self.all.insert(was.entity, Coat { far: FAR, looked: now, ..was });
        }
    }

    /// Vehicles that may have no wheels, or none that are followed, as a helicopter in the air: all
    /// helicopters about, and what else is close by. Each has one coat, whoever finds it.
    pub(super) fn found(&mut self, base: usize, all: &[(usize, bool)], now: u64) {
        for &(entity, flies) in all {
            let far = if flies { FAR } else { AWAY };
            if let Some(c) = self.all.values_mut().find(|c| c.entity == entity) {
                c.far = if flies { far } else { c.far };
                continue;
            }
            let new = || Coat::new((entity, rd::<u32>(entity + 0x9C)?), box_of(base, entity)?, now);
            // What is found only when it is close by was seen with all its snow: it loses it from now on.
            self.all.extend(new().map(|c| (entity, Coat { far, asks: if flies { c.asks } else { 0 }, ..c })));
        }
    }

    /// Looks at those again.
    pub(super) fn round(&mut self, base: usize, cam: [f32; 3], now: u64) {
        let one = |(key, c): (&usize, &Coat)| {
            let off = (c.at[0] - cam[0]).hypot(c.at[1] - cam[1]);
            // One that lost some is not to have it back as soon as he turns his back on it.
            let far = if c.far > 0.0 && (c.drive.gone > 0.0 || !c.prints.is_empty()) { FAR } else { c.far };
            // What has wheels is judged by those.
            let since = if *key == c.entity { Since::Apart } else { Since::Open };
            (off < far).then_some((*key, off < NEAR, since))
        };
        let all: Vec<(usize, bool, Since)> = self.all.iter().filter_map(one).collect();
        all.into_iter().for_each(|(key, near, since)| self.look(base, key, near, since, now));
    }

    /// He slept: on all that stand the snow of the night lies. What seems to move just now gets it as soon as it is seen to stand
    /// where [`super::marks::Marks`] has it from before the snow.
    pub(super) fn night(&mut self, now: u64) {
        self.slept = Some(now);
        self.all.values_mut().for_each(|c| (c.going, c.drive.slept) = (false, Some(now)));
        for c in self.all.values_mut().filter(|c| c.over == 0.0 && c.speed.is_none_or(|v| v[0].hypot(v[1]) <= STANDS)) {
            c.snowed();
        }
    }

    /// One that was taken to have stood there came over the snow after all ([`super::marks::Marks::turned`]): it has no more
    /// on it than fell since, at once or bit by bit.
    pub(super) fn loses(&mut self, set: usize, at_once: bool) {
        let fell = self.fell;
        let Some(c) = self.all.get_mut(&set).filter(|c| c.drive.gone < 1.0 && fell < 1.0) else { return };
        (c.whole, c.asks) = (false, 0);
        if at_once {
            c.caught(fell);
        } else {
            c.going = true;
        }
    }

    /// Whether it went at the last look, by its wheels' set.
    pub(super) fn goes(&self, set: usize) -> bool {
        self.all.get(&set).and_then(|c| c.speed).is_some_and(|v| v[0].hypot(v[1]) > STANDS)
    }

    /// Looks at a vehicle, by its wheels' set. `since`: what is known of how long it is there: if it had come over the snow
    /// to where it was first seen, there is no more on it than fell since ([`super::marks::Marks::since`]).
    pub(super) fn look(&mut self, base: usize, set: usize, near: bool, since: Since, now: u64) {
        let came = since == Since::Came;
        self.of_another(set, now);
        if self.all.get(&set).is_some_and(|c| now.saturating_sub(c.looked) < if near { LOOK_NEAR } else { LOOK }) {
            return;
        }
        let Some(c) = self.all.get_mut(&set) else {
            let mut found = false;
            let mut new = || {
                let entity = entity_of(set)?;
                let id = rd::<u32>(entity + 0x9C)?;
                // It may be known already, without its wheels.
                let known = self.all.iter().find(|(_, c)| (c.entity, c.id) == (entity, id)).map(|(key, _)| *key);
                known.and_then(|key| self.all.remove(&key)).inspect(|_| found = true).or_else(|| Coat::new((entity, id), box_of(base, entity)?, now))
            };
            let mut new = new();
            // One whose wheels go round drives, and did not stand there before the snow.
            let drives = || !found && since != Since::Stood && goes(set).is_some_and(|fast| fast > STANDS);
            if let Some(c) = new.as_mut().filter(|c| c.whole && (came || since == Since::Drove && !found || drives())) {
                c.caught(self.fell);
            }
            if let Some(c) = &mut new {
                c.drive.slept = self.slept.filter(|s| now.saturating_sub(*s) < WAKES);
            }
            self.all.extend(new.map(|c| (set, c)));
            return;
        };
        let Some((m, at)) = pose(c.entity, c.id) else {
            // What cannot be read for a moment is still there, but with another number it is another one.
            if rd::<u32>(c.entity + 0x9C).is_some_and(|id| id != c.id) || now.saturating_sub(c.looked) >= LOST {
                self.all.remove(&set);
            }
            return;
        };
        if came && c.whole {
            c.caught(self.fell);
        }
        let when = super::super::instant();
        // (So far it may have gone by itself.)
        let far = ELSEWHERE + c.speed.map_or(0.0, |v| v[0].hypot(v[1])) * 1.5 * self.waited as f32 / 1000.0;
        let away = now.saturating_sub(c.looked) > 1500 || (at[0] - c.at[0]).hypot(at[1] - c.at[1]) > far;
        (c.at, c.looked) = ([at[0], at[1]], now);
        // How far up its top faces: 1 as it stands, 0 on its side.
        let up = m[0][0] * m[1][1] - m[0][1] * m[1][0];
        c.over = ((LEANS - up) / LEANS).clamp(0.0, 1.0);
        let pose = pose_of(&c.sides, &m, at);
        let mid = [pose[0], pose[1]];
        if away {
            // Out of sight for a while, or put elsewhere.
            (c.drive.trail, c.drive.felt, c.drive.was) = (VecDeque::new(), VecDeque::new(), None);
            if c.drive.then.is_some() {
                c.drive.put(pose);
            }
            c.speed = c.speed.map(|_| [0.0; 2]); // that of then says nothing now
        }
        c.drive.seen(when, pose, c.keeps > 0.0);
        if c.left > 0.0 && set != c.entity {
            c.drive.feels(when, [pose[0], pose[1], pose[5]], || goes(set));
        }
        let (then, was) = *c.drive.was.get_or_insert((when, mid));
        let passed = when.duration_since(then).as_secs_f32();
        if passed < LOOK as f32 / 1000.0 * 0.9 {
            return;
        }
        c.drive.was = Some((when, mid));
        if c.going {
            // From the front backwards and in patches, as the wind of a drive takes it. What passed is the real time, which
            // also goes on behind the game's menu: that is not in it.
            let passed = passed.min(LOOK as f32 / 1000.0 * 3.0);
            (c.drive.gone, c.drive.new) = ((c.drive.gone + passed / GOES_IN).min(1.0), c.drive.new.max(self.fell));
            c.going = c.drive.gone < 1.0;
        }
        let speed = [0, 1].map(|i| (mid[i] - was[i]) / passed);
        let fast = speed[0].hypot(speed[1]);
        if fast > 120.0 {
            return;
        }
        if c.speed.is_none() && fast > STANDS {
            c.drive.level();
        }
        if c.speed.is_none() && c.asks > 0 && fast > FROM {
            (c.left, c.drive.gone, c.drive.ground, c.asks) = (0.0, 1.0, 0.0, 0); // it came driving
        }
        c.whole &= fast <= STANDS;
        if c.asks > 0 {
            // One without wheels that stands with nobody in it was there before the snow, and has all of it. Any
            // other that is not known to have stood there has what fell since.
            c.asks -= 1;
            let caught = match since {
                Since::Stood => false,
                Since::Apart => fast > STANDS || !super::player::nobody(base, c.entity),
                Since::Came | Since::Drove | Since::Open => fast > STANDS,
            };
            if caught {
                c.asks = 0;
                c.caught(self.fell);
            }
        }
        c.speed = Some(speed);
        if let Some(slept) = c.drive.slept {
            let ago = now.saturating_sub(slept);
            let stands = since == Since::Stood && fast <= STANDS && c.over == 0.0;
            if stands && (c.drive.gone > 0.0 || c.drive.owes > 0.0) {
                c.snowed();
                c.drive.put(pose);
            }
            if ago >= if stands { SETTLED } else { WAKES } {
                c.drive.slept = None;
            }
        }
    }

    /// For the tests: how much snow is on the one with this set of wheels.
    #[cfg(test)]
    pub(super) fn snow_on(&self, set: usize) -> Option<f32> {
        self.all.get(&set).map(|c| (1.0 - c.drive.gone).max(c.drive.new))
    }

    /// A helicopter's wind blows, on what is as low as the ground it blows on. It does not blow on its own.
    pub(super) fn blown(&mut self, g: &Gust) {
        for c in self.all.values_mut().filter(|c| c.entity != g.by) {
            let Some(p) = c.drive.trail.back().map(|t| t.1).filter(|p| (p[5] - g.z).abs() < LEVEL) else { continue };
            // Along all its length, as a long one is not under it all.
            let long = c.sides[1][1] - c.sides[0][1];
            let felt = [-0.33, 0.0, 0.33].map(|by| g.felt([p[0] + p[2].cos() * long * by, p[1] + p[2].sin() * long * by]));
            let strong = felt.iter().sum::<f32>() / 3.0;
            if strong > 0.0 && c.left > 0.0 {
                c.drive.blown(strong, g.passed, self.lies);
            }
        }
    }

    /// Explosions melted the ground so: on what stands there nothing is left either.
    pub(super) fn burnt(&mut self, melted: &[Line]) {
        for l in melted.iter().filter(|l| l.half < 0.0) {
            let at = [l.a[0], l.a[1], f32::from(l.z[0]) / PARTS];
            for c in self.all.values_mut().filter(|c| c.within(at, -l.half).is_some_and(|([.., z], _)| (z - at[2]).abs() < LEVEL)) {
                c.caught(0.0);
            }
        }
    }

    /// The vehicles near `cam` the drive takes snow from now, the nearest first: for the snow
    /// that is seen to fly off.
    pub(super) fn shedding(&self, cam: [f32; 3], now: u64) -> Vec<Losing> {
        let off = |c: &Coat| (c.at[0] - cam[0]).hypot(c.at[1] - cam[1]);
        let of = |c: &Coat| {
            let speed = c.speed?;
            // What fell on it since is light.
            let gone = if c.drive.new > 1.0 - c.drive.gone { 0.0 } else { c.drive.gone };
            let loses = takes(speed[0].hypot(speed[1]), gone) / (MOST * LIGHT);
            let some = loses > 0.0 && c.left > 0.0 && now.saturating_sub(c.looked) < 500;
            some.then_some(Losing { entity: c.entity, id: c.id, sides: c.sides, speed, loses, left: c.drive.shows() })
        };
        let mut near: Vec<(f32, Losing)> = self.all.values().filter(|c| off(c) < REACH).filter_map(|c| Some((off(c), of(c)?))).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.into_iter().take(MOST_CARS).map(|n| n.1).collect()
    }

    /// What fell off the vehicles near `cam` all at once since this was last asked, by a knock, hard braking or as one turned
    /// over: for the snow that is seen to fall.
    pub(super) fn fallen(&mut self, cam: [f32; 3]) -> Vec<Falling> {
        let of = |c: &mut Coat| {
            let least = LUMPS[usize::from(c.drive.owes == 0.0 && c.over == 0.0)];
            let much = if c.drive.fell >= least { std::mem::take(&mut c.drive.fell) } else { return None };
            let near = (c.at[0] - cam[0]).hypot(c.at[1] - cam[1]) < REACH;
            near.then_some(Falling { entity: c.entity, id: c.id, sides: c.sides, much })
        };
        self.all.values_mut().filter_map(of).collect()
    }

    /// Whether what left this line was on a vehicle. Then it is in the snow there, if there is any,
    /// and not on the ground.
    pub(super) fn takes(&mut self, l: &Line) -> bool {
        let at = |i: usize| [[l.a, l.b][i][0], [l.a, l.b][i][1], f32::from(l.z[i]) / PARTS];
        let (a, b) = (at(0), at(1));
        let mid = [0, 1, 2].map(|i| (a[i] + b[i]) * 0.5);
        for c in self.all.values_mut() {
            let Some((p, [_, _, up])) = c.under(mid) else { continue };
            if !c.bears(up) {
                continue;
            }
            if l.is_paw() || c.speed.is_some_and(|v| v[0].hypot(v[1]) > CREEPS) || c.left.min(self.lies) < SOME {
                return true;
            }
            if c.prints.is_empty() && !c.drive.own() {
                c.drive.then = Some(p); // the pattern stays as it is there
            }
            let [a, b] = [a, b].map(|v| on_it(&p, v)).map(|v| [v[0], v[1]]);
            // One in the same place takes the place of that.
            let far = |p: [f32; 2], q: [f32; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) > 0.04;
            c.prints.retain(|l| far(l.a, a) || far(l.b, b));
            if c.prints.len() >= PRINTS {
                c.prints.remove(0);
            }
            // There it is so thin that a foot takes all of it.
            c.prints.push(Line { a, b, pressed: false, ..*l });
            c.tile.looks = 0;
            return true;
        }
        false
    }

    /// None has prints of hands any more.
    pub(super) fn without_hands(&mut self) {
        for c in self.all.values_mut().filter(|c| c.prints.iter().any(Line::is_hand)) {
            c.prints.retain(|l| !l.is_hand());
            c.tile.looks = 0;
        }
    }

    /// Whether somebody whose middle is there may touch one that stands, or be on it.
    pub(super) fn beside(&self, at: [f32; 3]) -> bool {
        let near = |c: &Coat| c.within(at, ARMS).is_some_and(|(_, [_, _, up])| (c.sides[0][2]..c.sides[1][2] + ARMS * 2.0).contains(&up));
        self.all.values().any(|c| c.speed.is_none_or(|v| v[0].hypot(v[1]) <= CREEPS) && near(c))
    }

    /// Whether this place is on a vehicle.
    pub(super) fn holds(&self, at: [f32; 3]) -> bool {
        self.all.values().any(|c| c.under(at).is_some_and(|(_, [_, _, up])| c.bears(up)))
    }

    /// Puts the prints on `cars` into their tiles in the small picture, as it has their records;
    /// notes in `was` what was there. The blue and the green stay: cars far off have their number
    /// there. `said`: whether [`Self::say_prints`] says shoes and hands there; what that takes is noted, too.
    pub(super) fn put_prints(&mut self, cars: &[Bared], now: u64, packed: &mut [u64], blocks: usize, said: bool, was: &mut Vec<(usize, u64)>) {
        const STAYS: u64 = 0x07FF_07FF;
        for (b, [x, y]) in with_tiles(cars, blocks) {
            let of = self.all.values_mut().find(|c| (c.entity, c.id) == (b.who.entity, b.who.id));
            let of = of.map_or(&NO_PRINTS[..], |c| c.tile(b.prints, b.record.apart, now, self.bubble, said));
            let long = TILE[0] / 4;
            for (i, block) in of.iter().enumerate() {
                let to = (y + i / long) * blocks + x + i % long;
                was.push((to, packed[to]));
                packed[to] = packed[to] & STAYS | block & !STAYS;
            }
            let below = (y + TILE[1] / 4) * blocks + x;
            was.extend((below..below + long).filter(|_| said).map(|to| (to, packed[to])));
        }
    }

    /// And the names and the words of those that have some, into its points, so many on its side: into those of the
    /// blocks noted by [`Self::put_prints`].
    pub(super) fn say_prints(&self, cars: &[Bared], fine: &mut [u16], side: usize) {
        for (b, at) in with_tiles(cars, side / 4) {
            let of = self.all.values().find(|c| (c.entity, c.id) == (b.who.entity, b.who.id) && c.tile.said).map(|c| &c.tile);
            let [x, y] = at.map(|v| v * 4);
            for i in (0..TILE[0] * TILE[1]).filter(|i| i % 4 != 0 || i / TILE[0] % 4 != 0) {
                let to = (y + i / TILE[0]) * side + x + i % TILE[0];
                fine[to] = fine[to] & 0xF800 | of.map_or(NO_NAME, |t| t.names[i]);
            }
            for (row, words) in of.iter().flat_map(|t| &t.words).enumerate() {
                fine[(y + TILE[1] + row) * side + x..][..words.len()].copy_from_slice(words);
            }
        }
    }

    /// The vehicles with less than all their snow, all that move or came from where their pattern
    /// is, and all with prints, where they are now; the nearest to `cam` first. `lies`: how much
    /// snow lies on those that stand (0 to 1).
    pub(super) fn bared(&mut self, cam: [f32; 3], snowing: bool, lies: f32, now: u64) -> Vec<Bared> {
        self.seen_by(cam, snowing, lies, now, |c| pose(c.entity, c.id))
    }

    /// The game may take a vehicle's wheels away while it stands, as the player goes some way off. One with less
    /// than all its snow is followed without them then: else it would have all of it again at once.
    fn keep_lost(&mut self, now: u64, there: impl Fn(&Coat) -> bool) {
        let is = |(key, c): (&usize, &Coat)| (*key != c.entity && now.saturating_sub(c.looked) >= LOST && c.drive.gone > 0.0 && there(c)).then_some(*key);
        for key in self.all.iter().filter_map(is).collect::<Vec<_>>() {
            if let Some(c) = self.all.remove(&key) {
                self.all.insert(c.entity, Coat { far: FAR, looked: now, ..c });
            }
        }
    }

    fn seen_by(&mut self, cam: [f32; 3], snowing: bool, lies: f32, now: u64, look: impl Fn(&Coat) -> Option<([[f32; 4]; 2], [f32; 3])>) -> Vec<Bared> {
        self.keep_lost(now, |c| look(c).is_some());
        self.all.retain(|_, c| now.saturating_sub(c.looked) < GONE);
        self.lies = lies;
        let when = super::super::instant();
        let passed = self.then.replace(now).map_or(0.0, |t| now.saturating_sub(t).min(1000) as f32 / 1000.0);
        let (was, bubble, his) = (std::mem::replace(&mut self.was, self.bubble), self.bubble, self.his);
        let of = |c: &mut Coat| {
            let speed = c.speed.unwrap_or_default();
            if c.speed.is_some() {
                c.left = c.drive.after(speed[0].hypot(speed[1]), passed, snowing, 1.0, c.keeps > 0.0);
            }
            if c.over > 0.0 {
                c.left = c.drive.falls(c.over, passed);
            }
            if c.drive.owes > 0.0 {
                c.left = c.drive.drops(passed);
            }
            // Prints go with their time, or with the last of the snow they are in.
            let (left, at) = (c.left, c.at);
            if was.far > 0.0 || bubble.far > 0.0 {
                c.prints.iter_mut().for_each(|l| l.at = was.stay(l.whose).turn(l.at, bubble.holds(at, is_in(l.at)), bubble.stay(l.whose), now));
            }
            let stay = |l: &Line| Stay([stay(l.whose), bubble.stays.of(l.whose)]);
            c.prints.retain(|l| left > 0.0 && l.used(now, stay(l)) < 1.0);
            if !c.drive.own() && c.prints.is_empty() && Some(c.entity) != his {
                return None;
            }
            // One so far off is only in the large picture: where it was at the last look, gone on since.
            let far = (c.at[0] - cam[0]).hypot(c.at[1] - cam[1]) > NEAR;
            if let Some((then, b)) = c.drive.told.filter(|(then, _)| far && when.duration_since(*then).as_millis() < u128::from(LOOK)) {
                let ago = when.duration_since(then).as_secs_f32();
                return Some(b.over(ago, ago));
            }
            let (m, at) = look(c)?;
            // The snow closes in on those that are old, on all of them at the same times.
            let closes = c.prints.iter().filter(|l| l.used(now, stay(l)) > 0.5).map(|l| stay(l).of(l.at).1).min().map_or(0, |s| now * 80 / s);
            let prints = if c.prints.is_empty() { 0 } else { ((c.prints.len() as u64 + closes) % 255) as u8 + 1 };
            let is = Bared { prints, his: Some(c.entity) == his, ..c.shown(&m, at, when) };
            c.drive.told = Some((when, is));
            Some(is)
        };
        let mut out: Vec<Bared> = self.all.values_mut().filter_map(of).collect();
        let off = |b: &Bared| b.from(cam);
        out.sort_by(|a, b| off(a).total_cmp(&off(b)));
        // The nearest helicopter first: the pass knows only the first by its shape.
        if self.tells && let Some(i) = out.iter().position(|b| b.flies && b.own && off(b) < SHAPED) {
            out[..=i].rotate_right(1);
            out[0].shape = self.shape_of(&out[0]);
        }
        // Those told for each frame are to be ones that need it: what stands where it stood and
        // only has prints, or a thin layer all over, is as well off with its record.
        let needs = |b: &Bared| b.own && !b.is_even();
        let mut told = 0;
        for i in 0..out.len() {
            if told < SENT && needs(&out[i]) {
                out[told..=i].rotate_right(1);
                told += 1;
            }
        }
        // Two about as far off are not to take turns with a number of their own.
        let by = |b: &Bared| off(b) - if b.alone { KEEPS_IT } else { 0.0 };
        out[told..].sort_by(|a, b| by(a).total_cmp(&by(b)));
        let own: Vec<bool> = known(&out, |_| true).into_iter().map(|k| k == Known::Own).collect();
        for (n, (b, _)) in out.iter_mut().zip(&own).filter(|(b, own)| **own && b.prints != 0).take(TILES).enumerate() {
            b.record.tile = n as u8 + 1;
        }
        let own: Vec<usize> = out.iter().zip(own).filter(|(_, own)| *own).map(|(b, _)| b.who.entity).collect();
        self.all.values_mut().for_each(|c| c.alone = own.contains(&c.entity));
        out.retain(|b| b.own || b.his || b.record.tile != 0);
        let reach: Vec<f32> = out.iter().map(|b| b.reach(if b.his { LATE[1] + SEEN } else { SEEN_FAR.max(LATE[0]) + SEEN })).collect();
        let beside = |c: &Coat| {
            let (at, by) = (c.middle(), c.reach());
            out.iter().zip(&reach).any(|(b, far)| b.who.entity != c.entity && (0..2).all(|i| (b.mid[i] - at[i]).abs() < by + far))
        };
        self.whole = self.all.values().filter(|c| !c.drive.own() && c.prints.is_empty() && Some(c.entity) != his && !c.flies() && beside(c)).filter_map(|c| c.stands(&look(c)?)).collect();
        out.iter_mut().chain(&mut self.whole).for_each(|b| b.level = (b.record.high - cam[2]).abs());
        let next = out.iter().skip(SENT).filter(|b| needs(b)).map(off).fold(f32::MAX, f32::min);
        for c in self.all.values_mut() {
            let of = out.iter_mut().take(SENT).find(|b| b.who.entity == c.entity);
            // The one that goes by its shape is always told.
            let to = of.as_ref().map_or(0.0, |b| ((if b.shape.reach > 0.0 { SHAPED } else { next } - off(b)) / NEARER).clamp(0.0, 1.0));
            c.keeps += (to - c.keeps).clamp(-passed / COMES, passed / COMES);
            // One that only just set off has the ground's pattern as it is: all of it at once.
            if of.is_some() && c.drive.ground >= 1.0 {
                c.keeps = c.keeps.max(to);
            }
            of.into_iter().for_each(|b| b.keeps = c.keeps);
        }
        for b in out.iter_mut().filter(|b| b.flies) {
            b.above = self.all.values().any(|c| c.entity != b.who.entity && b.off(c.middle()) < b.half[0] + c.reach() + NEARS);
        }
        out
    }

    /// What a helicopter goes by.
    fn shape_of(&self, b: &Bared) -> Shape {
        let Some(own) = self.all.values().find(|c| c.entity == b.who.entity) else { return Shape::default() };
        let (reach, [_, ahead, up]) = (own.reach(), axes(&[b.mid[0], b.mid[1], b.turn, b.record.rise[0], b.record.rise[1], b.record.high]));
        let [lo, hi] = own.sides;
        let roof = lo[2] + (hi[2] - lo[2]) * UNDER;
        let (mut others, mut low) = (false, Vec::new());
        for c in self.all.values().filter(|c| c.entity != b.who.entity) {
            let p = c.drive.trail.back().map_or([c.at[0], c.at[1], 0.0, 0.0, 0.0, b.record.high], |p| p.1);
            let off = [p[0] - b.mid[0], p[1] - b.mid[1], p[5] - b.record.high];
            if off[0].hypot(off[1]).hypot(off[2]) > reach + c.reach() + NEARS {
                continue;
            }
            others = true;
            if (0..3).map(|i| off[i] * up[i]).sum::<f32>() + c.sides[1][2] < roof {
                // From the middle of its tail.
                let tail = [0, 1].map(|i| off[i] - ahead[i] * (lo[1] - hi[1]) * 0.25);
                low.push((tail[0].hypot(tail[1]), Who { entity: c.entity, id: c.id, sides: c.sides }));
            }
        }
        low.sort_by(|a, b| a.0.total_cmp(&b.0));
        Shape { reach, others, low: std::array::from_fn(|i| low.get(i).map(|l| l.1)) }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::Whose;
    use super::super::soles::{self, HAND, RIGHT, SOLE, shoe};
    use super::*;
    use std::time::Duration;

    fn drive() -> Drive {
        Drive { ground: 1.0, ..Drive::default() }
    }

    fn car(at: [f32; 2], turn: f32, record: Record) -> Bared {
        Bared { who: Who::default(), mid: at, aside: [0.0; 2], ahead: [turn.cos(), turn.sin()], half: [2.3, 0.9], speed: [6.0, 8.0], moved: true, blue: NONE, turn, record, laid: [at[0], at[1], turn, 0.0, 0.0, 0.0], keeps: 0.0, alone: false, own: true, his: false, prints: 0, flies: false, above: false, shape: Shape::default(), level: 0.0 }
    }

    /// 20 cars that drive in the small picture.
    pub(in super::super) fn some_cars(packed: &mut [u64], from: [f32; 2], was: &mut Vec<(usize, u64)>) {
        let cars: Vec<Bared> = (0..20)
            .map(|i| {
                let v = i as f32 / 19.0;
                let then = ([from[0] + 20.5 + (i % 5) as f32 * 7.0, from[1] + 79.0 + (i / 5) as f32 * 8.0], v);
                let record = Record { seed: [i * 3, i * 7], ground: if i % 3 == 0 { v } else { 0.0 }, new: v * 0.4, gone: 1.0 - v, rise: [v * 0.1, -v * 0.1], then, ..Record::default() };
                car([from[0] + 20.0 + (i % 5) as f32 * 7.0, from[1] + 80.0 + (i / 5) as f32 * 8.0], v * 6.0, record)
            })
            .collect();
        put_all(&cars, &[], (-0.03, 0.06), packed, from, super::super::NEAR_SIDE / 4, was);
    }

    #[test]
    fn the_drive_takes_the_snow_off_bit_by_bit() {
        // After so long (s) no more than so much of its top is white.
        let time = |km_h: f32, white: f32| {
            let mut d = drive();
            (0..100_000).take_while(|_| d.shows() > white && d.after(km_h / 3.6, 0.1, true, 1.0, false) > 0.0).count() as f32 / 10.0
        };
        for km_h in [30.0, 50.0, 80.0, 100.0, 130.0] {
            println!("{km_h} km/h: half of what is seen is gone after {:.0} s, nine tenths after {:.0}, all after {:.0}", time(km_h, 0.5), time(km_h, 0.1), time(km_h, 0.0));
        }
        // A lot is gone in the first half minute out of town, and a little stays for long in it.
        assert!((4.0..7.0).contains(&time(100.0, 0.5)) && (7.0..11.0).contains(&time(80.0, 0.5)) && time(80.0, 0.1) < 30.0);
        assert!((18.0..26.0).contains(&time(50.0, 0.5)) && time(50.0, 0.0) > 75.0 && time(30.0, 0.0) > 200.0);
        assert!((14.0..16.0).contains(&time(144.0, 0.0)));
        let mut d = drive();
        assert_eq!(d.after(3.0, 60.0, true, 1.0, false), 1.0);
        // It gathers only while snow falls, and no more than there is on others.
        let bare = || Drive { gone: 1.0, ..Drive::default() };
        assert_eq!(bare().after(0.0, 60.0, false, 1.0, false), 0.0);
        assert!((bare().after(0.0, 120.0, true, 1.0, false) - 0.5).abs() < 0.01);
        assert!((bare().after(0.0, 60.0, false, 0.2, false) - 0.0).abs() < 0.01);
        let mut d = bare();
        d.after(0.0, 100.0, true, 0.3, false);
        assert!(d.gone == 0.0 && d.new == 0.0);
        // One that was out since the snow began has what fell since, gets the rest as it stands, and
        // needs no record any more once it is as all others.
        let mut d = drive();
        d.caught(0.25);
        assert!(d.own() && d.after(0.0, 0.0, false, 1.0, false) == 0.25);
        assert!((d.after(0.0, 60.0, true, 1.0, false) - 0.5).abs() < 0.01);
        assert!(d.after(0.0, 125.0, true, 1.0, false) == 1.0 && !d.own());
        let mut d = drive();
        d.caught(1.0);
        assert!(!d.own());
    }

    /// The pattern of the ground goes when it sets off and is back when it has stood for
    /// long; then it needs no record.
    #[test]
    fn a_car_has_a_record_from_when_it_sets_off() {
        let (mut d, t0) = (drive(), Instant::now());
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let to = |x: f32| [x, 5.0, 0.0, 0.0, 0.0, 1.0];
        d.seen(at(0), to(10.0), false);
        d.after(0.0, 0.1, true, 1.0, false);
        d.seen(at(20), to(10.004), false);
        assert!(!d.own());
        d.seen(at(40), to(10.05), false);
        assert!(d.own() && d.then == Some(to(10.0)));
        for i in 0..30 {
            d.after(2.0, 0.1, true, 1.0, false);
            d.seen(at(60 + i * 100), to(10.2 + i as f32 * 0.2), false);
        }
        assert!(d.ground == 0.0 && d.own());
        // It stands; the place is the one it stands at.
        for _ in 0..700 {
            d.after(0.0, 0.1, true, 1.0, false);
            d.seen(at(5000), to(10.2 + 29.0 * 0.2), false);
        }
        assert!(d.ground == 1.0 && !d.own() && d.then == Some(to(10.2 + 29.0 * 0.2)));
    }

    /// The line through places read up to a frame late is steadier than they are.
    #[test]
    fn a_place_is_known_well_though_looked_at_late() {
        let (t0, mut worst) = (Instant::now(), 0.0f32);
        for run in 0..50 {
            let mut d = drive();
            for i in 0..40u64 {
                // Looks each 5 to 15 ms; the game moves it each 16.6 ms, 30 m/s, far out.
                let t = i * 9 + (i * 7 + run) % 6;
                let frame = ((t as f32 + run as f32 * 0.33) / 16.6).floor() * 16.6;
                d.seen(t0 + Duration::from_millis(t), [-5000.0 + frame * 0.03, 3000.0, 3.1 + frame * 0.001, 0.0, 0.0, 9.0], false);
                if i > 20 {
                    let (at, v) = d.line().unwrap();
                    // On the whole half a frame late.
                    worst = worst.max((at[0] + 5000.0 - (t as f32 + run as f32 * 0.33 - 8.3) * 0.03).abs());
                    assert!((v[0] - 30.0).abs() < 3.0 && v[1].abs() < 0.01 && (v[2] - 1.0).abs() < 0.1, "{v:?}");
                }
            }
        }
        assert!(worst < 0.13, "{worst} m");
    }

    /// One put elsewhere did not drive there: as fast as that it would be all over both pictures, for the time it is
    /// said to be seen in.
    #[test]
    fn one_put_elsewhere_is_not_fast() {
        for (far, looks) in [(16.0, 1), (500.0, 3), (4000.0, 12)] {
            let (mut c, t0) = (stands(1, [2.3, 0.9], [0.0; 6]), Instant::now());
            c.drive.gone = 0.5;
            for i in 0..20 + looks {
                let x = if i < 20 { 0.0 } else { far };
                let (m, at) = stood(&[x, x * 0.5, 0.3, 0.0, 0.0, 1.0]);
                let (b, mut n) = (c.shown(&m, at, t0 + Duration::from_millis(10 * (i + 1))), 0);
                b.over(-0.1, 0.5).blocks([-360.0; 2], 1536, |_| n += 1);
                assert!(b.speed == [0.0; 2] && n < 100, "{far} m, look {i}: {:?}, {n} blocks", b.speed);
            }
        }
    }

    #[test]
    fn only_near_cars_that_lose_snow_shed() {
        let mut all = Coats::default();
        for (i, (x, speed, left, looked)) in [(10.0, 14.0, 1.0, 900), (5.0, 30.0, 0.5, 900), (8.0, 14.0, 0.0, 900), (9.0, 2.0, 1.0, 900), (70.0, 14.0, 1.0, 900), (7.0, 14.0, 1.0, 100)].into_iter().enumerate() {
            all.all.insert(i, Coat { entity: i, id: i as u32, sides: [[0.0; 4]; 2], at: [x, 0.0], looked, speed: Some([speed, 0.0]), over: 0.0, left, asks: 0, whole: false, far: 0.0, keeps: 0.0, alone: false, going: false, drive: drive(), prints: Vec::new(), tile: Default::default() });
        }
        let shed = all.shedding([0.0; 3], 1000);
        assert_eq!(shed.iter().map(|l| l.entity).collect::<Vec<_>>(), [1, 0]);
        assert!((0.7..0.9).contains(&shed[0].loses) && (0.1..0.3).contains(&shed[1].loses));
        // Slower as less is left, and none once that is not seen any more.
        all.all.values_mut().for_each(|c| (c.drive.gone, c.left) = (0.7, 0.3));
        let less = all.shedding([0.0; 3], 1000);
        assert!(less[0].entity == 1 && (0.3..0.5).contains(&less[0].loses) && less[0].left < 0.15);
    }

    #[test]
    fn only_the_vehicle_itself_has_less() {
        let b = Bared { ahead: [0.6, 0.8], ..car([10.0, 20.0], 0.0, Record::default()) };
        let (blocks, from) = (64, [0.0, 0.0]);
        let mut packed = vec![0xFFFF_FFFFu64; blocks * blocks];
        packed[5] = 0;
        let kept = packed.clone();
        let mut was = Vec::new();
        put_far(&[b], &[], (0.0, 0.0), &mut packed, from, blocks, &mut was, |_| false);
        let on = |p: [f32; 2]| packed[(blocks - 1 - (p[1] / (STEP * 4.0)) as usize) * blocks + (p[0] / (STEP * 4.0)) as usize] & 0x1F;
        assert_eq!([on([10.0, 20.0]), on([11.3, 21.7]), on([8.7, 18.3])], [NONE; 3]);
        assert_eq!([on([12.5, 23.3]), on([12.0, 18.5]), on([8.0, 21.5])], [FULL; 3]);
        assert!(packed.iter().all(|p| p & 0x1F == p >> 16 & 0x1F));
        for (i, p) in was.into_iter().rev() {
            packed[i] = p;
        }
        assert!(packed == kept);
        // On the way it takes in half a second.
        let o = b.over(0.0, 0.5);
        assert!((o.half[0] - 4.8).abs() < 0.01 && (o.mid[0] - 11.5).abs() < 0.01);
    }

    /// A motorcycle with no snow close beside a car that has all of it, or some, or going past it: the car keeps its snow
    /// to its edge, but for half a block where they all but touch, and the motorcycle has its own place all the same.
    #[test]
    fn one_beside_it_takes_nothing_off_a_car() {
        let (blocks, from) = (super::super::NEAR_SIDE / 4, [-60.0, -60.0]);
        let get = |packed: &[u64], p: [f32; 2]| {
            let on = |v: f32| (v / BLOCK).floor() as usize;
            packed[on(from[1] + blocks as f32 * BLOCK - p[1]) * blocks + on(p[0] - from[0])] & 0x1F
        };
        for (gap, fast, gone) in [(0.05, 0.0, 0.0), (0.3, 0.0, 0.0), (0.3, 6.0, 0.0), (0.6, 12.0, 0.0), (0.05, 0.0, 0.2), (0.3, 30.0, 0.2)] {
            for shift in 0..12 {
                let mut all = Coats { lies: 1.0, ..Coats::default() };
                let at = shift as f32 * 0.043;
                all.all.insert(1, stands(1, [2.4, 1.0], [at, at, 0.0, 0.0, 0.0, 0.0]));
                all.all.get_mut(&1).unwrap().drive.gone = gone;
                let mut bike = Coat { speed: Some([fast, 0.0]), ..stands(2, [1.1, 0.4], [at + 0.8, at - 1.4 - gap, 0.0, 0.0, 0.0, 0.0]) };
                (bike.drive.gone, bike.left) = (1.0, 0.0);
                all.all.insert(2, bike);
                let where_ = |c: &Coat| Some(stood(&c.drive.trail.back().unwrap().1));
                let mut cars = all.seen_by([0.0; 3], false, 1.0, 1000, where_);
                cars.iter_mut().filter(|c| c.who.entity == 2).for_each(|c| c.speed = [fast, 0.0]);
                assert_eq!((cars.len(), all.whole.len()), if gone > 0.0 { (2, 0) } else { (1, 1) });
                // The motorcycle first, as if he stood by it.
                cars.sort_by_key(|c| std::cmp::Reverse(c.who.entity));
                let mut packed = vec![WHITE; blocks * blocks];
                put_all(&cars, &all.whole, (-0.03, 0.05), &mut packed, from, blocks, &mut Vec::new());
                for x in -22..=22 {
                    for y in if gap < 0.1 { -7..=9 } else { -9..=9 } {
                        let p = [at + x as f32 * 0.1, at + y as f32 * 0.1];
                        assert_eq!(get(&packed, p), if gone > 0.0 { 1 } else { NOBODY }, "{gap} {fast} {shift} {x} {y}");
                    }
                }
                assert_eq!(get(&packed, [at + 0.8, at - 1.4 - gap]), 0);
            }
        }
    }

    /// How much of its snow one has, on the whole (0 to 1).
    fn has(b: &Bared) -> f32 {
        if b.own { (1.0 - b.record.gone).max(b.record.new) } else { 1.0 }
    }

    /// Of a vehicle's roof as it is `t` s on: the part that shows another one's snow by the small picture, and how far in
    /// from its edge at most (m). The outermost 5 cm are no roof.
    fn wrong(b: &Bared, t: f32, packed: &[u64], from: [f32; 2]) -> [f32; 2] {
        let steps = |h: f32| (-((h - 0.05) * 10.0) as i32..=((h - 0.05) * 10.0) as i32).map(|v| v as f32 * 0.1);
        let (mut all, mut off, mut deep) = (0, 0, 0.0f32);
        for a in steps(b.half[0]) {
            for l in steps(b.half[1]) {
                let p = [b.mid[0] + b.speed[0] * t + b.ahead[0] * a - b.ahead[1] * l - from[0], from[1] + SPAN - b.mid[1] - b.speed[1] * t - b.ahead[1] * a - b.ahead[0] * l];
                let n = (packed[(p[1] / BLOCK) as usize * super::super::NEAR_SIDE / 4 + (p[0] / BLOCK) as usize] & 31) as usize;
                let says = |n: usize| ((packed[n * BLOCKS] >> 21 & 63) as f32 / 63.0).max(1.0 - unword(packed[n * BLOCKS + 1] as u16, 0.0, 1.0));
                let shown = if n == NOBODY as usize { 1.0 } else { says(n) };
                all += 1;
                if (shown - has(b)).abs() > 0.25 {
                    off += 1;
                    deep = deep.max((b.half[0] - a.abs()).min(b.half[1] - l.abs()));
                }
            }
        }
        [off as f32 / all as f32, deep]
    }

    /// Numbers from 0 to 1, the same ones each time.
    fn dice(mut seed: u64) -> impl FnMut() -> f32 {
        move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 40) as f32 / (1u64 << 24) as f32
        }
    }

    /// Whether two boxes are no closer than so far, as seen from above (m).
    fn clear(a: &Bared, b: &Bared, by: f32) -> bool {
        let far = |b: &Bared, [x, y]: [f32; 2]| b.half[0] * (b.ahead[0] * x + b.ahead[1] * y).abs() + b.half[1] * (b.ahead[0] * y - b.ahead[1] * x).abs();
        [a.ahead, [-a.ahead[1], a.ahead[0]], b.ahead, [-b.ahead[1], b.ahead[0]]].into_iter().any(|w| ((b.mid[0] - a.mid[0]) * w[0] + (b.mid[1] - a.mid[1]) * w[1]).abs() >= far(a, w) + far(b, w) + by)
    }

    /// Two to six vehicles of all sizes, most of them side by side or one behind the other with these gaps (m), with all their
    /// snow, some or none; one of them may drive.
    fn some_together(r: &mut impl FnMut() -> f32, gaps: [f32; 2], drives: bool) -> Vec<Bared> {
        // A motorcycle, a quad, cars, a van, a boat on its trailer, a bus, a lorry's trailer.
        const HALVES: [[f32; 2]; 8] = [[1.1, 0.4], [1.0, 0.6], [1.95, 0.85], [2.6, 1.0], [3.2, 1.25], [3.6, 1.2], [6.0, 1.3], [7.0, 1.3]];
        let snow = |r: &mut dyn FnMut() -> f32| match (r() * 4.0) as u32 {
            0 | 1 => Record::default(),
            2 => Record { gone: 1.0, ..Record::default() },
            _ => Record { gone: 0.2 + r() * 0.6, ..Record::default() },
        };
        let new = |entity: usize, mid: [f32; 2], turn: f32, half: [f32; 2], record: Record| Bared { who: Who { entity, ..Who::default() }, half, speed: [0.0; 2], own: record.gone > 0.0, ..car(mid, turn, record) };
        let (turn, half, record) = (r() * 6.28, HALVES[(r() * 7.99) as usize], snow(r));
        let mut all = vec![new(1, [r() * 0.47, r() * 0.47], turn, half, record)];
        let many = 2 + (r() * 4.99) as usize;
        for _ in 0..200 {
            if all.len() == many {
                break;
            }
            let (to, half, gap) = (all[(r() * all.len() as f32 * 0.999) as usize], HALVES[(r() * 7.99) as usize], gaps[0] + r() * (gaps[1] - gaps[0]));
            let by = if r() < 0.7 { r() * 0.18 - 0.09 + if r() < 0.5 { 3.1416 } else { 0.0 } } else { r() * 6.28 };
            let (s, c) = (by.sin().abs(), by.cos().abs());
            let out = [to.half[0] + half[0] * c + half[1] * s + gap, to.half[1] + half[0] * s + half[1] * c + gap];
            let side = if r() < 0.5 { 1.0 } else { -1.0 };
            let [a, l] = if r() < 0.7 { [(r() * 2.0 - 1.0) * to.half[0], out[1] * side] } else { [out[0] * side, r() - 0.5] };
            let mid = [to.mid[0] + to.ahead[0] * a - to.ahead[1] * l, to.mid[1] + to.ahead[1] * a + to.ahead[0] * l];
            let one = new(all.len() + 1, mid, to.turn + by, half, snow(r));
            if all.iter().all(|o| clear(&one, o, gaps[0] - 0.01)) {
                all.push(one);
            }
        }
        if drives {
            let (n, fast) = ((r() * all.len() as f32 * 0.999) as usize, 1.0 + r() * 39.0);
            let gone = if r() < 0.6 { 1.0 } else { 0.1 + r() * 0.8 };
            let c = &mut all[n];
            (c.speed, c.own, c.record.gone) = (c.ahead.map(|v| v * fast), true, gone);
        }
        all
    }

    /// Cars close together, as in a car park, and with one that goes by: each shows its own snow, but for what a block's size
    /// makes of it where they all but touch; and what stands looks the same in every picture while another one passes.
    #[test]
    fn cars_close_together_have_each_their_own_snow() {
        let (blocks, seen) = (super::super::NEAR_SIDE / 4, (-0.03, 0.07));
        // The gaps, and what may be wrong at most of what stands: on the whole, on one of them, and so far in from its edge.
        for (drives, gaps, [mean, most, deep]) in [(false, [0.0, 0.3], [0.004, 0.16, 0.31]), (false, [0.35, 1.5], [0.0002, 0.03, 0.16]), (true, [0.1, 0.5], [0.002, 0.12, 0.31]), (true, [0.5, 1.5], [0.0004, 0.11, 0.31])] {
            let (mut r, mut sum, mut n, mut worst) = (dice(0x9E37_79B9_7F4A_7C15), 0.0, 0, [0.0f32; 2]);
            for scene in 0..400 {
                let all = some_together(&mut r, gaps, drives);
                let (cars, whole): (Vec<Bared>, Vec<Bared>) = all.iter().partition(|b| b.own);
                let from = [r() * 0.47 - 60.0, r() * 0.47 - 60.0];
                let picture = |cars: &[Bared]| {
                    let mut packed = vec![WHITE; blocks * blocks];
                    put_all(cars, &whole, seen, &mut packed, from, blocks, &mut Vec::new());
                    packed
                };
                let packed = picture(&cars);
                for b in all.iter().filter(|b| b.speed == [0.0; 2]) {
                    let [part, by] = wrong(b, 0.0, &packed, from);
                    (sum, n, worst) = (sum + part, n + 1, [worst[0].max(part), worst[1].max(by)]);
                }
                // The next picture: it has gone on.
                let on: Vec<Bared> = cars.iter().map(|c| c.over(0.014, 0.014)).collect();
                let next = picture(&on);
                let goes_by = |b: &Bared| all.iter().filter(|c| c.speed != [0.0; 2]).all(|c| [-0.03, 0.02, 0.07].into_iter().all(|t| clear(&c.over(t, t), b, 0.0) && clear(&c.over(t + 0.014, t + 0.014), b, 0.0)));
                for b in all.iter().filter(|b| b.speed == [0.0; 2] && goes_by(b)) {
                    b.blocks(from, blocks, |i| assert!(!within(b, i, from) || (packed[i] ^ next[i]) & 31 == 0, "{gaps:?}, scene {scene}: a block of {} is another one's now", b.who.entity));
                }
            }
            assert!(sum / n as f32 <= mean && worst[0] <= most && worst[1] <= deep, "drives: {drives}, gaps {gaps:?}: {:.3} % of what stands is wrong, {:.1} % of one, {:.2} m deep", sum / n as f32 * 100.0, worst[0] * 100.0, worst[1]);
        }
    }

    /// Whether a block's middle is on it.
    fn within(b: &Bared, block: usize, from: [f32; 2]) -> bool {
        let blocks = super::super::NEAR_SIDE / 4;
        let [x, y] = [from[0] + ((block % blocks) as f32 + 0.5) * BLOCK - b.mid[0], from[1] + ((blocks - block / blocks) as f32 - 0.5) * BLOCK - b.mid[1]];
        (x * b.ahead[0] + y * b.ahead[1]).abs() < b.half[0] && (x * b.ahead[1] - y * b.ahead[0]).abs() < b.half[1]
    }

    /// A car drives by one that stands with its snow, 10 cm beside it or right up to it: with the late pictures' margins it had
    /// the other one's blocks, and all of that one's snow was gone for a while. In the large picture, too.
    #[test]
    fn one_that_drives_by_takes_nothing_off_what_stands() {
        let (blocks, from) = (super::super::NEAR_SIDE / 4, [-60.0, -60.0]);
        for gone in [0.0, 0.3] {
            for step in 0..120 {
                let mut all = Coats { lies: 1.0, ..Coats::default() };
                all.all.insert(1, stands(1, [2.4, 1.0], [0.1, 0.2, 0.0, 0.0, 0.0, 0.6]));
                all.all.get_mut(&1).unwrap().drive.gone = gone;
                // 15 m/s along it, then one that comes to a stop right behind it.
                let (at, fast) = if step < 60 { ([step as f32 * 0.21 - 6.0, -1.9], 15.0) } else { ([-4.95 - (120 - step) as f32 * 0.1, 0.2], (120 - step) as f32 * 0.25) };
                let mut other = stands(2, [2.4, 1.0], [at[0], at[1], 0.0, 0.0, 0.0, 0.6]);
                (other.drive.gone, other.left, other.speed) = (1.0, 0.0, Some([fast, 0.0]));
                all.all.insert(2, other);
                let mut cars = all.seen_by([at[0] - 5.0, at[1], 3.0], false, 1.0, 1000, |c| Some(stood(&c.drive.trail.back().unwrap().1)));
                cars.iter_mut().filter(|c| c.who.entity == 2).for_each(|c| c.speed = [fast, 0.0]);
                let (mut packed, mut far) = (vec![WHITE; blocks * blocks], vec![WHITE; blocks * blocks]);
                put_all(&cars, &all.whole, (-0.03, 0.09), &mut packed, from, blocks, &mut Vec::new());
                put_far(&cars, &all.whole, (-0.1, 0.32), &mut far, from, blocks, &mut Vec::new(), |_| false);
                let own = cars.iter().find(|c| c.who.entity == 1).unwrap_or(all.whole.first().unwrap_or(&cars[0]));
                let [part, _] = wrong(own, 0.0, &packed, from);
                assert!(part <= 0.05, "{gone} {step}: {:.0} % of its roof", part * 100.0);
                own.blocks(from, blocks, |i| assert!(!within(own, i, from) || far[i] & 31 == own.blue, "{gone} {step}: in the large picture"));
                // And the one that drives has no white on it where it is by then.
                let other = cars.iter().find(|c| c.who.entity == 2).unwrap();
                for t in [-0.02, 0.03, 0.08].into_iter().filter(|t| clear(&other.over(*t, *t), own, 0.05)) {
                    let [part, _] = wrong(other, t, &packed, from);
                    assert!(part <= 0.08, "{gone} {step}: {:.0} % of the other one's at {t}", part * 100.0);
                }
            }
        }
    }

    /// The worker may have to wait for some seconds, and his car is seen all that time: it has its own number wherever it gets to till then, straight on, in a bend and
    /// as it brakes. What stands by the way with all its snow keeps that, and another one that comes his way has its own number for as long as is usual.
    #[test]
    fn a_late_picture_still_knows_his_car() {
        let (blocks, from) = (super::super::NEAR_SIDE / 4, [-60.0, -60.0]);
        let number = |packed: &[u64], b: &Bared| {
            let mut on = std::collections::BTreeMap::new();
            b.blocks(from, blocks, |i| if within(b, i, from) { *on.entry(packed[i] & 31).or_insert(0) += 1 });
            on
        };
        let mut most = 0;
        for fast in [0.0f32, 1.0, 6.0, 14.0, 30.0] {
            for side in [-5.5f32, -2.0, 0.0, 3.0, 5.5] {
                let mut all = Coats { lies: 1.0, his: Some(1), ..Coats::default() };
                all.all.insert(1, stands(1, [2.4, 1.0], [-50.0, 0.0, 0.0, 0.0, 0.0, 0.6]));
                // A row of parked ones on either side of the street, and one that comes the other way.
                let row: Vec<usize> = (0..14).collect();
                all.all.extend(row.iter().map(|&n| (10 + n, stands(10 + n, [2.3, 0.95], [-46.0 + n as f32 * 7.0, if n % 2 == 0 { -5.0 } else { 6.0 }, 0.1, 0.0, 0.0, 0.6]))));
                all.all.insert(2, stands(2, [2.4, 1.0], [20.0, 3.0, 3.1, 0.0, 0.0, 0.6]));
                for (n, v) in [(1, fast), (2, -14.0)] {
                    let c = all.all.get_mut(&n).unwrap();
                    (c.drive.gone, c.left, c.speed) = (1.0, 0.0, Some([v, 0.0]));
                }
                let mut cars = all.seen_by([-56.0, 0.0, 3.0], false, 1.0, 1000, |c| Some(stood(&c.drive.trail.back().unwrap().1)));
                cars.iter_mut().for_each(|c| c.speed = [if c.who.entity == 1 { fast } else { -14.0 }, 0.0]);
                assert!(cars.iter().filter(|c| c.his).count() == 1 && cars.len() == 2);
                let (mut packed, mut was) = (vec![WHITE; blocks * blocks], Vec::new());
                let begun = Instant::now();
                put_all(&cars, &all.whole, (-0.03, 0.08), &mut packed, from, blocks, &mut was);
                most = most.max(begun.elapsed().as_micros());
                let [his, other] = [1, 2].map(|n| *cars.iter().find(|c| c.who.entity == n).unwrap());
                let of = |b: &Bared| number(&packed, b).into_iter().max_by_key(|n| n.1).unwrap().0;
                let (own, others) = (of(&his), of(&other));
                assert!(own != others && own != NOBODY && others != NOBODY);
                for ms in (0..=2900).step_by(50) {
                    let t = ms as f32 / 1000.0;
                    // It turns as hard as snow lets it, or slows down.
                    let (turn, mid) = if side == 3.0 || fast < 0.5 {
                        let gone = if t < fast / 5.0 { fast * t - 2.5 * t * t } else { fast * fast / 10.0 };
                        (0.0, [his.mid[0] + gone, his.mid[1]])
                    } else {
                        // (No car turns within less than 5 m.)
                        let by = (side / fast).clamp(-fast / 5.0, fast / 5.0);
                        let turn = by * t;
                        (turn, if by == 0.0 { [his.mid[0] + fast * t, his.mid[1]] } else { [his.mid[0] + fast / by * turn.sin(), his.mid[1] + fast / by * (1.0 - turn.cos())] })
                    };
                    let is = Bared { mid, turn, ahead: [turn.cos(), turn.sin()], ..his };
                    if !(0..2).all(|i| (mid[i] - from[i] - SPAN * 0.5).abs() < SPAN * 0.5 - 4.0) || all.whole.iter().any(|w| !clear(&is, w, 0.5)) || !clear(&is, &other.over(0.0, 0.7), 0.5) {
                        continue;
                    }
                    let on = number(&packed, &is);
                    assert!(on.len() == 1 && on.contains_key(&own), "{fast} m/s, {side} m/s2 to a side, after {t}: {on:?} of {own}");
                }
                // The other one within its time, and all that stand.
                for t in [0.0, 0.2, 0.4, 0.6] {
                    let on = number(&packed, &other.over(t, t));
                    assert!(all.whole.iter().any(|w| !clear(&other.over(t, t), w, 0.5)) || on.len() == 1 && on.contains_key(&others), "{fast} {side}: {on:?} of {others} after {t}");
                }
                for w in &all.whole {
                    let on = number(&packed, w);
                    let nobodys = on.get(&NOBODY).copied().unwrap_or(0);
                    assert!(!clear(w, &his, 0.3) || !clear(w, &other.over(-0.1, 0.7), 0.3) || nobodys == on.values().sum::<i32>(), "{fast} {side}: one that stands has {on:?}");
                }
                assert!(all.whole.len() >= if fast >= 14.0 { 10 } else { 1 }, "{}", all.whole.len());
            }
        }
        println!("at most {most} us");
    }

    /// While nothing is looked at for a while, as the worker waits, none of them goes: each has what it had. One that could not be read for a moment is still there, too.
    #[test]
    fn a_wait_takes_none_away() {
        let mut all = Coats { lies: 1.0, ..Coats::default() };
        let mut one = stands(1, [2.4, 1.0], [0.0; 6]);
        (one.drive.gone, one.left, one.looked) = (0.4, 0.6, 10_000);
        all.all.insert(1, one);
        let at = |c: &Coat| Some(stood(&c.drive.trail.back().unwrap().1));
        all.begins(10_000);
        assert_eq!((all.seen_by([0.0; 3], false, 1.0, 10_000, at).len(), all.waited), (1, 0));
        // A round each 100 ms without it, then 6 s in which there was none.
        for now in [10_100, 10_200, 16_200] {
            all.begins(now);
            assert_eq!(all.seen_by([0.0; 3], false, 1.0, now, at).len(), 1, "{now}");
        }
        // (It was last looked at 200 ms before the wait, and that is one look more.)
        assert_eq!((all.waited, all.all[&1].drive.gone, all.all[&1].looked), (6000, 0.4, 15_900));
        // One that is not seen in all of the rounds goes as ever.
        (1..=19).for_each(|i| _ = (all.begins(16_200 + i * 100), all.seen_by([0.0; 3], false, 1.0, 16_200 + i * 100, at)));
        assert!(all.all.is_empty());
    }

    /// Where every round is late, those that are still looked at stay, and those that are gone are let go of: else there would be more and more of them.
    #[test]
    fn what_is_gone_is_let_go_of_though_every_round_is_late() {
        let mut all = Coats { lies: 1.0, ..Coats::default() };
        let at = |c: &Coat| Some(stood(&c.drive.trail.back().unwrap().1));
        let mut most = 0;
        for round in 0..200usize {
            let now = 10_000 + round as u64 * 400;
            all.begins(now);
            // Another one comes in each round, and is looked at in ten of them.
            all.all.insert(round, Coat { looked: now, ..stands(round, [2.4, 1.0], [round as f32 * 8.0, 0.0, 0.0, 0.0, 0.0, 0.6]) });
            all.all.iter_mut().filter(|(n, _)| **n + 10 > round).for_each(|(_, c)| c.looked = now);
            all.seen_by([0.0; 3], false, 1.0, now, at);
            assert!((round.saturating_sub(9)..=round).all(|n| all.all.contains_key(&n)), "{round}");
            most = most.max(all.all.len());
        }
        assert!(most <= 40, "{most}");
    }

    /// The boxes of two that touch reach into each other, as they are larger than what is seen: neither is over the other. One
    /// with all its snow keeps it as one without any comes up to it, turns there and goes, and the other way round.
    #[test]
    fn one_that_comes_up_to_another_takes_nothing_off_it() {
        let (blocks, from) = (super::super::NEAR_SIDE / 4, [-60.0, -60.0]);
        let mut worst = [0.0f32; 2];
        for (white, turn, way) in [(true, 0.0f32, 0.0f32), (true, 0.5, 0.0), (true, 0.5, 0.7), (true, 0.0, 0.7), (false, 0.0, 0.0), (false, 0.4, 0.7)] {
            for step in 0..=40 {
                for fast in [-3.0f32, 0.0, 0.5, 1.5, 4.0] {
                    // From a metre before its box to 0.6 m into it.
                    let deep = step as f32 * 0.04 - 1.0;
                    let lean = [2.4 * turn.cos().abs() + 0.95 * turn.sin().abs(), 0.0];
                    let mut all = Coats { lies: 1.0, ..Coats::default() };
                    let mut a = stands(1, [2.2, 0.85], [0.0, 0.0, 0.0, 0.0, 0.0, 0.6]);
                    let mut b = stands(2, [2.4, 0.95], [2.2 + lean[0] - deep, 0.3, turn, 0.0, 0.0, 0.7]);
                    let bare = |c: &mut Coat| (c.drive.gone, c.left) = (1.0, 0.0);
                    bare(if white { &mut b } else { &mut a });
                    all.all.extend([(1, a), (2, b)]);
                    let turned = |p: Pose| [p[0] * way.cos() - p[1] * way.sin(), p[0] * way.sin() + p[1] * way.cos(), p[2] + way, p[3], p[4], p[5]];
                    all.all.values_mut().for_each(|c| {
                        let p = turned(c.drive.trail[0].1);
                        (c.at, c.drive.trail[0].1) = ([p[0], p[1]], p);
                    });
                    let mut cars = all.seen_by([5.0, 0.0, 3.0], false, 1.0, 1000, |c| Some(stood(&c.drive.trail.back().unwrap().1)));
                    cars.iter_mut().chain(&mut all.whole).filter(|c| c.who.entity == 2).for_each(|c| c.speed = [-way.cos() * fast, -way.sin() * fast]);
                    let mut packed = vec![WHITE; blocks * blocks];
                    put_all(&cars, &all.whole, (-0.03, 0.12), &mut packed, from, blocks, &mut Vec::new());
                    let one = cars.iter().chain(&all.whole).find(|c| c.who.entity == 1).unwrap();
                    let [part, by] = wrong(one, 0.0, &packed, from);
                    worst = [worst[0].max(part), worst[1].max(by)];
                    assert!(by <= deep.max(0.0) * 0.6 + 0.36, "{white} {turn} {way}, {deep:.2} m into it at {fast} m/s: {:.0} % of the other one, {by:.2} m from its edge", part * 100.0);
                }
            }
        }
        println!("at most {:.1} % of it, {:.2} m deep", worst[0] * 100.0, worst[1]);
    }

    /// Of two over each other the one that is seen has its own snow, but for half a block at its edge: a car on a lorry, and
    /// one on a bridge with another one parked below, from over it and from under it.
    #[test]
    fn what_is_seen_from_there_has_its_own_snow() {
        let (blocks, from) = (super::super::NEAR_SIDE / 4, [-60.0, -60.0]);
        let run = |lower: ([f32; 2], f32, f32), upper: ([f32; 2], f32, f32, f32), cam: f32| {
            let mut all = Coats { lies: 1.0, ..Coats::default() };
            for (n, half, high, gone, at, turn) in [(1, lower.0, lower.1, lower.2, 0.0, 0.0), (2, upper.0, upper.1, upper.2, 1.0, upper.3)] {
                all.all.insert(n, stands(n, half, [at, 0.1, turn, 0.0, 0.0, high]));
                all.all.get_mut(&n).unwrap().drive.gone = gone;
            }
            let cars = all.seen_by([3.0, 4.0, cam], false, 1.0, 1000, |c| Some(stood(&c.drive.trail.back().unwrap().1)));
            let mut packed = vec![WHITE; blocks * blocks];
            put_all(&cars, &all.whole, (-0.03, 0.05), &mut packed, from, blocks, &mut Vec::new());
            [1, 2].map(|n| wrong(cars.iter().chain(&all.whole).find(|c| c.who.entity == n).unwrap(), 0.0, &packed, from)[0])
        };
        // A car on a lorry, each with all its snow and the other with none, and with some.
        for (lorry, car) in [(0.0, 1.0), (1.0, 0.0), (1.0, 0.4), (0.3, 1.0)] {
            let [_, on_it] = run(([6.0, 1.3], 1.0, lorry), ([2.2, 0.95], 1.9, car, 0.03), 4.0);
            assert!(on_it < 0.15, "{lorry} {car}: {on_it}");
        }
        // On the bridge, and under it.
        for (low, high) in [(0.0, 1.0), (1.0, 0.0), (0.4, 1.0)] {
            let of = |cam: f32| run(([2.4, 1.0], 0.6, low), ([2.4, 1.0], 7.0, high, 1.3), cam);
            assert!(of(9.0)[1] < 0.15 && of(2.0)[0] < 0.15, "{low} {high}: {:?} {:?}", of(9.0), of(2.0));
        }
    }

    /// The nearest cars each have a number all over them and their record in the first row, those farther off one for
    /// several and about what they have; all is put back.
    #[test]
    fn cars_have_a_number_and_a_record() {
        let (blocks, from) = (super::super::NEAR_SIDE / 4, [-5060.0, 3000.0]);
        let cars: Vec<Bared> = (0..40).map(|i| car([-5040.0 + (i % 7) as f32 * 9.0, 3020.0 + (i / 7) as f32 * 9.0], i as f32, Record { gone: i as f32 / 40.0, ..Record::default() })).collect();
        let mut packed = vec![0xFFFF_FFFFu64; blocks * blocks];
        packed.iter_mut().enumerate().for_each(|(i, p)| *p ^= (i as u64 % 64) << 5 | (i as u64 % 64) << 21);
        let kept = packed.clone();
        let mut was = Vec::new();
        put_all(&cars, &[], (-0.03, 0.05), &mut packed, from, blocks, &mut was);
        for (n, c) in cars.iter().enumerate() {
            let (x, y) = ((c.mid[0] - from[0]) / (STEP * 4.0), (from[1] + SPAN - c.mid[1]) / (STEP * 4.0));
            let number = (packed[y as usize * blocks + x as usize] & 31) as usize;
            let (gone, new) = (unword(packed[number * BLOCKS + 1] as u16, 0.0, 1.0), (packed[number * BLOCKS] >> 21 & 63) as f32 / 63.0);
            if n < CARS - SHARED - 1 {
                assert_eq!((number, gone), (n, unword(word(n as f32 / 40.0, 0.0, 1.0), 0.0, 1.0)));
            } else {
                let shows = |left: f32| ((left - SHOWS[0]) / (SHOWS[1] - SHOWS[0])).clamp(0.0, 1.0);
                assert!((CARS - SHARED - 1..CARS).contains(&number) && gone == 1.0 && (shows(new) - shows(1.0 - n as f32 / 40.0)).abs() < 0.13, "{n}: {number} {gone} {new}");
            }
        }
        // The heights are as they were.
        assert!(packed.iter().zip(&kept).skip(blocks).all(|(a, b)| a & !0x1F_001F == b & !0x1F_001F));
        was.into_iter().rev().for_each(|(i, p)| packed[i] = p);
        assert!(packed == kept);
    }

    /// Low over a full car park the wind leaves more cars with a thin layer than there are numbers: each has
    /// about what it has, near or far, though several share a number. Those that drove, and the nearest, have
    /// one of their own.
    #[test]
    fn the_cars_of_a_full_car_park_share_numbers() {
        let mut all = Coats { lies: 1.0, tells: true, ..Coats::default() };
        let place = |i: usize| [(i % 10) as f32 * 3.0 - 13.5, (i / 10) as f32 * 7.0 - 10.5];
        for i in 0..40 {
            all.all.insert(i, stands(i, [2.4, 1.0], [place(i)[0], place(i)[1], 1.57, 0.0, 0.0, 0.6]));
        }
        // Two of them came driving a while ago; one has all its snow.
        for (i, gone) in [(7, 0.4), (33, 0.8)] {
            all.all.get_mut(&i).unwrap().drive.gone = gone;
        }
        for k in 0..600u64 {
            let x = k as f32 * 0.04 - 16.0;
            all.blown(&Gust { by: 99, mid: [x, -4.0], z: 0.0, wind: 1.0, passed: 0.025, now: 1000 + k * 25 });
        }
        let from = [-60.0, -60.0];
        let cars = seen(&mut all, [2.0, -8.0], 1000);
        let packed = picture(&mut all, &cars, from, 1000);
        let (of, said) = numbers(&cars, from);
        assert!(cars.len() > 25 && said.len() == CARS && of.iter().all(Option::is_some), "{} {}", cars.len(), said.len());
        assert!((0..SENT).all(|n| of[n] == Some(n)));
        for (n, c) in of.iter().zip(&cars) {
            let at = [c.mid[0] - from[0], from[1] + SPAN - c.mid[1]].map(|v| (v / (STEP * 4.0)) as usize);
            let number = (packed[at[1] * super::super::NEAR_SIDE / 4 + at[0]] & 31) as usize;
            assert_eq!(Some(number), *n);
            // What its number says: how much new snow, and how much is gone.
            let new = (packed[number * BLOCKS] >> 21 & 63) as f32 / 63.0;
            let gone = unword(packed[number * BLOCKS + 1] as u16, 0.0, 1.0);
            assert!((new - c.record.new).abs() < 0.04 && (gone - c.record.gone).abs() < 0.001, "{} {new} {gone} {:?}", c.who.entity, c.record);
        }
        let drove = |i: usize| of[cars.iter().position(|c| c.who.entity == i).unwrap()];
        assert!([7, 33].into_iter().all(|i| of.iter().filter(|n| **n == drove(i)).count() == 1));
        // With as many as there are numbers each has its own.
        let (of, said) = numbers(&cars[..CARS], from);
        assert!(said.len() == CARS && of.iter().enumerate().all(|(i, n)| *n == Some(i)));
    }

    /// What the pass shows on the level top of a vehicle at this place (0: nothing, 1: all covered), where the noise is as
    /// it is in the mean: by the number the block there has and by what is said of that ([`super::super::super::patch`]).
    /// None: the block has no number, so all the snow is there.
    fn on_top(packed: &[u64], from: [f32; 2], p: [f32; 2]) -> Option<f32> {
        let at = [p[0] - from[0], from[1] + SPAN - p[1]].map(|v| (v / (STEP * 4.0)) as usize);
        let number = (packed[at[1] * super::super::NEAR_SIDE / 4 + at[0]] & 15) as usize;
        if number == 15 {
            return None;
        }
        let w: Vec<u16> = (0..WORDS).map(|i| (packed[number * BLOCKS + i / 2] >> (i % 2 * 16)) as u16).collect();
        let (new, gone, ahead) = (f32::from(w[1] >> 5 & 63) / 63.0, unword(w[2], 0.0, 1.0), [3, 4].map(|i| unword(w[i], -1.0, 1.0)));
        let mid = [from[0] + unword(w[7], 0.0, SPAN), from[1] + SPAN - unword(w[8], 0.0, SPAN)];
        let along = (p[0] - mid[0]) * ahead[0] + (p[1] - mid[1]) * ahead[1];
        Some(on_a_top(gone, new, along))
    }

    /// The same by what a vehicle has, so far ahead of its middle (m).
    fn on_a_top(gone: f32, new: f32, along: f32) -> f32 {
        let old = ((0.6 - 0.085 * along).clamp(0.0, 1.0) + 0.18 - 1.24 * gone) / 0.12;
        old.max(8.0 / 0.96 + 0.5 - 9.4 + 2.4 * new).clamp(0.0, 1.0)
    }

    /// In a jam of more cars than there are numbers none shows snow it does not have, be there nothing on them, what fell on
    /// all, what each gathered as it stood, or what a drive left of all it had.
    #[test]
    fn a_long_jam_shows_no_snow_that_is_not_there() {
        let place = |i: usize| [(i % 5) as f32 * 3.4 - 6.8, (i / 5) as f32 * 7.0 - 24.5, 1.57, 0.0, 0.0, 0.6];
        let has: [(&str, fn(usize) -> (f32, f32), f32); 4] = [
            ("nothing", |_| (1.0, 0.0), 0.0),
            ("what fell", |_| (1.0, 0.43), 0.13),
            ("what each gathered", |i| (1.0, (i * 7 % 40) as f32 / 40.0), 0.25),
            ("what was left", |i| (0.3 + (i * 7 % 40) as f32 / 60.0, 0.0), 0.6),
        ];
        let mut wrong = Vec::new();
        for (what, has, close) in has {
            let mut all = Coats { lies: 1.0, tells: true, ..Coats::default() };
            for i in 0..40 {
                let mut c = stands(i, [2.4, 1.0], place(i));
                ((c.drive.gone, c.drive.new), c.drive.ground, c.left) = (has(i), 0.0, (1.0 - has(i).0).max(has(i).1));
                all.all.insert(i, c);
            }
            let from = [-60.0, -60.0];
            let cars = seen(&mut all, [0.0, 0.0], 1000);
            let packed = picture(&mut all, &cars, from, 1000);
            let shown: Vec<Option<f32>> = (0..40).map(|i| on_top(&packed, from, [place(i)[0], place(i)[1]])).collect();
            let none = shown.iter().filter(|s| s.is_none()).count();
            let most = shown.iter().enumerate().filter_map(|(i, s)| Some((s.as_ref()? - on_a_top(has(i).0, has(i).1, 0.0)).abs())).fold(0.0, f32::max);
            println!("{what}: {none} of 40 without a number, the others up to {most:.2} off");
            wrong.extend((none > 0 || most > close).then_some((what, none, most)));
        }
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    /// The large picture shows about as much on a car as the small one: it does not change where the one goes over into the
    /// other.
    #[test]
    fn both_pictures_show_about_as_much_of_a_car() {
        let p = [5.0, 6.0, 0.4, 0.0, 0.0, 0.6];
        let mut most = (0.0, 0.0);
        for left in (0..=100).map(|i| i as f32 / 100.0) {
            let mut c = stands(1, [2.4, 1.0], p);
            (c.drive.gone, c.drive.new, c.left) = (1.0, left, left);
            let (m, at) = stood(&p);
            // As the pass takes the blue for how much there is, with the look that has all the snow on cars.
            let blue = c.shown(&m, at, Instant::now()).blue as f32 / 31.0;
            let far = (8.0 / 0.96 + 0.5 + 10.737 * blue + super::super::super::ON_CARS[0] - 15.737).clamp(0.0, 1.0);
            most = if (far - on_a_top(1.0, left, 0.0)).abs() > most.0 { ((far - on_a_top(1.0, left, 0.0)).abs(), left) } else { most };
        }
        println!("{:.2} apart at most, with {:.2} left", most.0, most.1);
        assert!(most.0 < 0.2, "{most:?}");
    }

    /// In traffic no car without snow has all of it in one picture and none in the next, as others come nearer than it.
    #[test]
    fn no_car_in_traffic_turns_white_and_back() {
        let mut all = Coats { lies: 1.0, tells: true, ..Coats::default() };
        // Two lanes each way; the camera goes with the traffic of one.
        let place = |i: usize, t: f32| {
            let (lane, on) = (i % 4, if i % 4 < 2 { 1.0 } else { -1.0 });
            let y = (i / 4) as f32 * 9.0 + lane as f32 * 2.3 + on * (11.0 + lane as f32 * 0.7 + (i % 3) as f32 * 0.4) * t;
            [lane as f32 * 3.4 - 5.1, (y - 12.0 * t + 36.0).rem_euclid(72.0) - 36.0 + 12.0 * t, on * 1.57, 0.0, 0.0, 0.6]
        };
        for i in 0..32 {
            let mut c = stands(i, [2.4, 1.0], place(i, 0.0));
            (c.drive.gone, c.drive.ground, c.left) = (1.0, 0.0, 0.0);
            all.all.insert(i, c);
        }
        let (mut was, mut turned, mut white, mut looks) = ([Some(0.0); 32], 0, 0, 0);
        for k in 0..400 {
            let t = k as f32 * 0.05;
            let cam = [0.0, 12.0 * t, 4.0];
            for (i, c) in &mut all.all {
                (c.at, c.drive.trail) = ([place(*i, t)[0], place(*i, t)[1]], VecDeque::new());
            }
            let cars = all.seen_by(cam, false, 1.0, 1000, |c| Some(stood(&place(c.entity, t))));
            let from = [cam[0] - 60.0, cam[1] - 60.0];
            let packed = picture(&mut all, &cars, from, 1000);
            for (i, was) in was.iter_mut().enumerate() {
                let p = place(i, t);
                let now = on_top(&packed, from, [p[0], p[1]]);
                // Those that came round to the other end of the road are others.
                if (p[1] - cam[1]).abs() < 34.0 {
                    looks += 1;
                    white += usize::from(now != Some(0.0));
                    turned += usize::from((now == Some(0.0)) != (*was == Some(0.0)));
                }
                *was = now;
            }
        }
        println!("{turned} times one turned white or back in 20 s, white in {white} of {looks} looks");
        assert_eq!((turned, white), (0, 0));
    }

    /// Snow falls on a jam that crawls on, longer on the one than on the other, and some still have a part of what they set
    /// off with. Who shares a number shows about what it has, and that does not jump as others come nearer or get more.
    #[test]
    fn who_shares_a_number_shows_about_what_it_has() {
        const CROWD: usize = 48;
        let mut all = Coats { lies: 1.0, tells: true, ..Coats::default() };
        // Four lanes; each stands for a while and rolls on for a car's length, one after the other.
        let place = |i: usize, t: f32| {
            let (lane, row) = (i % 4, i / 4);
            let turn = (t + row as f32 * 1.3 + lane as f32 * 3.1) / 12.0;
            let on = (turn.floor() + (turn.fract() * 6.0).min(1.0)) * 6.5;
            [lane as f32 * 3.4 - 5.1, row as f32 * 6.9 - 41.0 + on - 6.5 * (row as f32 * 1.3 + lane as f32 * 3.1) / 12.0, 1.57, 0.0, 0.0, 0.6]
        };
        let had = |i: usize| if i % 5 == 3 { (0.2 + (i * 13 % 48) as f32 / 80.0, 0.0) } else { (1.0, (i * 7 % 48) as f32 / 60.0) };
        (0..CROWD).for_each(|i| _ = all.all.insert(i, stands(i, [2.4, 1.0], place(i, 0.0))));
        let mut was = vec![None; CROWD];
        let (mut jumps, mut white, mut looks, mut off) = (Vec::new(), 0, 0, Vec::new());
        for k in 0..1200 {
            let t = k as f32 * 0.05;
            let cam = [1.7, t * 0.55 - 6.0, 4.0];
            let has = |i: usize| (had(i).0, (had(i).1 + t / GATHERS).min(1.0));
            for (i, c) in &mut all.all {
                (c.at, c.drive.trail) = ([place(*i, t)[0], place(*i, t)[1]], VecDeque::new());
                ((c.drive.gone, c.drive.new), c.drive.ground, c.left) = (has(*i), 0.0, (1.0 - has(*i).0).max(has(*i).1));
            }
            let cars = all.seen_by(cam, true, 1.0, 1000, |c| Some(stood(&place(c.entity, t))));
            let from = [cam[0] - 60.0, cam[1] - 60.0];
            let packed = picture(&mut all, &cars, from, 1000);
            for (i, was) in was.iter_mut().enumerate() {
                let p = place(i, t);
                let now = on_top(&packed, from, [p[0], p[1]]);
                if (p[1] - cam[1]).abs() < 33.0 {
                    looks += 1;
                    white += usize::from(now.is_none());
                    let now = now.unwrap_or(1.0);
                    off.push((now - on_a_top(has(i).0, has(i).1, 0.0)).abs());
                    if let Some(was) = *was && f32::abs(now - was) > 0.08 {
                        jumps.push(f32::abs(now - was));
                    }
                }
                *was = Some(now.unwrap_or(1.0));
            }
        }
        off.sort_by(f32::total_cmp);
        jumps.sort_by(f32::total_cmp);
        let part = |of: &[f32], by: f32| of.get(((of.len() as f32 * by) as usize).min(of.len().max(1) - 1)).copied().unwrap_or_default();
        println!("{white} of {looks} looks without a number; off by {:.2} (9 of 10), {:.2} (99 of 100), {:.2} at most; {} jumps in 60 s, half of them under {:.2}, {:.2} at most", part(&off, 0.9), part(&off, 0.99), part(&off, 1.0), jumps.len(), part(&jumps, 0.5), part(&jumps, 1.0));
        assert!(white == 0 && part(&off, 0.9) < 0.3 && jumps.len() < 60 && part(&jumps, 1.0) < 0.3, "{white} {}", jumps.len());
    }

    /// Cars about as far off do not take turns with a number of their own as the camera trembles; one that comes clearly
    /// nearer gets one.
    #[test]
    fn a_number_of_its_own_stays_with_its_car() {
        let mut all = Coats { lies: 1.0, ..Coats::default() };
        for i in 0..30 {
            let on = i as f32 * 0.7;
            let mut c = stands(i, [2.4, 1.0], [on.cos() * (12.0 + i as f32 * 0.2), on.sin() * (12.0 + i as f32 * 0.2), on, 0.0, 0.0, 0.6]);
            (c.drive.gone, c.drive.new, c.drive.ground) = (1.0, 0.3 + (i % 4) as f32 * 0.1, 0.0);
            all.all.insert(i, c);
        }
        let own = |all: &Coats| all.all.values().filter(|c| c.alone).map(|c| c.entity).collect::<std::collections::BTreeSet<_>>();
        seen(&mut all, [0.0; 2], 1000);
        let first = own(&all);
        assert!((8..=CARS - 1).contains(&first.len()), "{first:?}");
        for k in 0..60 {
            seen(&mut all, [(k % 7) as f32 * 0.2 - 0.6, (k % 5) as f32 * 0.25 - 0.5], 1000);
            assert_eq!(own(&all), first, "{k}");
        }
        let last = all.all.get_mut(&29).unwrap();
        assert!(!last.alone);
        last.drive.trail.clear();
        last.drive.seen(Instant::now(), [4.0, 0.0, 0.0, 0.0, 0.0, 0.6], false);
        seen(&mut all, [0.0; 2], 1000);
        assert!(all.all[&29].alone);
    }

    /// Parked cars close by keep the prints on them beside a jam that needs more numbers than there are; those farther off
    /// have all their snow then, as before anybody trod on it, and none of the jam goes without a number for that.
    #[test]
    fn prints_close_by_stay_beside_a_jam() {
        let mut all = Coats { lies: 1.0, tells: true, ..Coats::default() };
        let place = |i: usize| match i {
            0..40 => [(i % 4) as f32 * 3.4 + 4.0, (i / 4) as f32 * 7.0 - 31.0, 1.57, 0.0, 0.0, 0.6],
            40..43 => [0.0, (i - 40) as f32 * 6.0 - 6.0, 1.57, 0.0, 0.0, 0.6],
            _ => [-4.0, (i - 43) as f32 * 6.0 - 30.0, 1.57, 0.0, 0.0, 0.6],
        };
        for i in 0..54 {
            all.all.insert(i, stands(i, [2.4, 1.0], place(i)));
            if i < 40 {
                let c = all.all.get_mut(&i).unwrap();
                (c.drive.gone, c.drive.new, c.drive.ground, c.left) = (1.0, 0.1 + (i * 7 % 40) as f32 / 60.0, 0.0, 0.1 + (i * 7 % 40) as f32 / 60.0);
            } else {
                assert!(all.takes(&foot(&place(i), [0.5, 0.2, 0.7], 1000)));
            }
        }
        let from = [-60.0, -60.0];
        let cars = seen(&mut all, [-1.0, 0.0], 1000);
        let packed = picture(&mut all, &cars, from, 1000);
        let number = |i: usize| {
            let at = [place(i)[0] - from[0], from[1] + SPAN - place(i)[1]].map(|v| (v / (STEP * 4.0)) as usize);
            (packed[at[1] * super::super::NEAR_SIDE / 4 + at[0]] & 31) as usize
        };
        assert!((0..40).all(|i| number(i) < CARS));
        for i in 40..43 {
            let p = place(i);
            assert!(left_at(&packed, number(i), &p, world(&p, [0.54, 0.2, 0.7])) < 0.5 && left_at(&packed, number(i), &p, world(&p, [-1.0, 0.2, 0.7])) > 0.9, "{i}");
        }
        assert!((43..54).filter(|i| number(*i) == NOBODY as usize).count() > 5);
    }

    /// How long it takes to find what is left on each car of a jam and to put them into a picture, others with all their
    /// snow parked beside it.
    #[test]
    #[ignore = "tells times"]
    fn time_of_a_jam() {
        let blocks = super::super::NEAR_SIDE / 4;
        for many in [15, 40, 100] {
            for (what, some) in [("nothing on them", false), ("some snow on each", true)] {
                let mut all = Coats { lies: 1.0, tells: true, ..Coats::default() };
                for i in 0..many + 60 {
                    let at = if i < many { [(i % 8) as f32 * 3.4 - 12.0, (i / 8) as f32 * 6.8 - 40.0] } else { [if i % 2 == 0 { -16.0 } else { 16.0 }, ((i - many) / 2) as f32 * 3.0 - 45.0] };
                    let mut c = stands(i, [2.4, 1.0], [at[0], at[1], 1.57, 0.0, 0.0, 0.6]);
                    if i < many {
                        (c.drive.gone, c.drive.new, c.drive.ground) = (if some && i % 4 == 0 { 0.5 } else { 1.0 }, if some { (i * 7 % many) as f32 / many as f32 } else { 0.0 }, 0.0);
                    }
                    all.all.insert(i, c);
                }
                let mut packed = vec![WHITE; blocks * blocks];
                let mut took = Vec::new();
                for _ in 0..400 {
                    all.all.values_mut().for_each(|c| c.drive.trail.truncate(8));
                    let t = Instant::now();
                    let cars = seen(&mut all, [0.0; 2], 1000);
                    let (seen, t, mut was) = (t.elapsed().as_nanos(), Instant::now(), Vec::new());
                    put_all(&cars, &all.whole, (-0.03, 0.05), &mut packed, [-60.0; 2], blocks, &mut was);
                    took.push([seen, t.elapsed().as_nanos()]);
                    was.into_iter().rev().for_each(|(i, p)| packed[i] = p);
                }
                let mid = [0, 1].map(|i| {
                    took.sort_by_key(|t| t[i]);
                    took[200][i] / 1000
                });
                println!("{many} cars, {what}: {} us to look, {} us to put", mid[0], mid[1]);
            }
        }
    }

    /// The way back from where a car is to where it set off, as the pass goes it.
    #[test]
    fn the_words_lead_back_to_where_it_set_off() {
        let from = [900.0, -2100.0];
        let then = ([958.0, -2041.0], std::f32::consts::FRAC_PI_2);
        let c = car([960.0, -2040.0], 0.5, Record { then, ..Record::default() });
        let w = c.words(from);
        let one = |i: usize| unword(w[i], -1.0, 1.0);
        let mid = [from[0] + unword(w[7], 0.0, SPAN), from[1] + SPAN - unword(w[8], 0.0, SPAN)];
        // A point 2 m ahead and 0.5 m to the left of it.
        let (a, d) = (c.ahead, [2.0f32, 0.5]);
        let p = [c.mid[0] + a[0] * d[0] - a[1] * d[1] - mid[0], c.mid[1] + a[1] * d[0] + a[0] * d[1] - mid[1]];
        let q = [one(11) * p[0] - one(12) * p[1] + mid[0] + unword(w[13], -WAY, WAY), one(12) * p[0] + one(11) * p[1] + mid[1] + unword(w[14], -WAY, WAY)];
        assert!((q[0] - 957.5).abs() < 0.005 && (q[1] - -2039.0).abs() < 0.005, "{q:?}");
        assert!((unword(w[9], -SPEEDS, SPEEDS) - 6.0).abs() < 0.01);
    }

    /// The nearest are told as they were when the frame that is drawn was closed, however far the
    /// game has moved them on by then; without that by what they are like, evened out.
    #[test]
    fn the_nearest_are_told_as_their_frame_draws_them() {
        let who = |n: usize| Who { entity: 100 + n, id: n as u32, sides: [[0.0; 4]; 2] };
        let cars: Vec<Bared> = (0..6).map(|n| Bared { who: who(n), keeps: 1.0, ..car([n as f32, 0.0], 0.0, Record::default()) }).collect();
        let at = |t: f32, n: usize| [100.0 * n as f32 + t * 10.0, 5.0, 3.1 + t, 0.01, -0.02, 7.0];
        let (mut riders, step) = (Riders::default(), 1.0 / 60.0);
        riders.now(&cars);
        for i in 0..40 {
            // Closed, moved on by a part of a step or all of it, drawn.
            let t = i as f32 * step;
            riders.close(i % 2, |w| (w.id != 2).then(|| at(t, w.id as usize)));
            let told = riders.tell(Some(i % 2), None, |w| (w.id != 2).then(|| at(t + step * (i % 3) as f32 * 0.5, w.id as usize)));
            let one = &told[SAYS..SAYS * 2];
            assert!(told[SAYS * 2..SAYS * 3] == [0.0; SAYS] && one[11] == 1.0);
            assert!(one[8] == at(t, 1)[0] && turned(one[13].atan2(one[12]) - 3.1 - t).abs() < 1e-5 && one[14] == 0.01);
            if i == 30 {
                riders.now(&[cars[1], cars[0]]);
                assert!(riders.all[0].as_ref().unwrap().closed[FRAMES - 1].is_some() && riders.all[2].is_none());
                riders.now(&cars);
            }
        }
        // A frame that was not looked at: as it is, and nothing is kept, as that is not exact.
        let mut riders = Riders::default();
        riders.now(&cars);
        let mut worst = 0.0f32;
        for i in 0..60 {
            let t = i as f32 * step;
            let early = if i % 2 == 0 { step } else { 0.0 };
            let told = riders.tell(None, None, |w| Some(at(t + early, w.id as usize)));
            assert!(told[SAYS + 11] == 0.0);
            if i > 3 {
                worst = worst.max(turned(told[SAYS + 13].atan2(told[SAYS + 12]) - 3.1 - t - 0.5 * step).abs());
            }
        }
        assert!(worst < 0.0085, "{worst}"); // as seen it would be a half of 1/60 more or less
        assert_eq!(riders.tell(None, None, |_| Some([900.0, 0.0, 0.0, 0.0, 0.0, 0.0]))[8], 900.0); // put elsewhere
    }

    /// The camera tells which of the poses is drawn, as frames take unevenly long; where it says
    /// nothing clear it is the first.
    #[test]
    fn the_camera_goes_steadily_with_the_car_that_is_drawn() {
        let run = |with: Option<usize>, rough: f32| {
            let (mut late, mut x, mut was) = (Late::default(), 0.0f32, [0.0f32; 3]);
            for i in 0..900 {
                x += 20.0 * (0.0166 + 0.0015 * ((i * 7) % 5) as f32 / 5.0);
                was = [x, was[0], was[1]];
                let cars = [was[0], was[1], was[2], x + if i % 3 == 0 { 0.3 } else { 0.0 }];
                let shakes = rough * ((i * 13) % 11) as f32 / 11.0;
                let cam = with.map_or(-50.0, |w| cars[w] - 6.0 - (i as f32 * 0.01).sin()) + shakes;
                late.saw(cars.map(|x| [x, 3.0, 0.0, 0.0, 0.0, 0.0]), [cam, 3.0]);
            }
            late
        };
        for with in 0..4 {
            assert_eq!(run(Some(with), 0.0).drawn, with);
        }
        assert_eq!((run(Some(0), 0.5).drawn, run(Some(1), 0.5).drawn), (0, 0));
        assert_eq!(run(None, 0.0).drawn, 0);
    }

    /// A point fixed to a car goes back to where it was when that stood, whichever way the car
    /// has turned and leans.
    #[test]
    fn what_lies_on_a_car_stays_where_it_is_on_it() {
        let laid = [1500.0, -900.0, 0.6, 0.05, -0.03, 3.0];
        let on = |p: &Pose, l: [f32; 3]| {
            let a = axes(p);
            [0, 1, 2].map(|i| [p[0], p[1], p[5]][i] + (0..3).map(|k| a[k][i] * l[k]).sum::<f32>())
        };
        for (i, l) in [[0.7, 1.9, 0.6], [-0.8, -2.0, 0.9], [0.0, 0.2, 1.3]].into_iter().enumerate() {
            let stood = on(&laid, l);
            for turn in 0..12 {
                let p = [1530.0 + turn as f32, -960.0, turn as f32 * 0.5, 0.1 - i as f32 * 0.08, turn as f32 * 0.01 - 0.05, 4.5];
                let (at, w) = (on(&p, l), says(&p, &laid, 1.0));
                let off = [at[0] - w[8], at[1] - w[9], at[2] - w[10]];
                let back = [0, 4].map(|r| (0..3).map(|j| w[r + j] * off[j]).sum::<f32>() + w[r + 3]);
                assert!((back[0] - stood[0]).abs() < 1e-3 && (back[1] - stood[1]).abs() < 1e-3, "{back:?} {stood:?}");
            }
        }
        // As it stands: the ground's own pattern.
        let w = says(&laid, &laid, 1.0);
        assert!((w[0] - 1.0).abs() < 1e-6 && w[1].abs() < 1e-6 && w[2].abs() < 1e-6 && (w[5] - 1.0).abs() < 1e-6);
    }

    const DEGREE: f32 = std::f32::consts::PI / 180.0;

    /// What the game's memory has of a vehicle there that is turned so, its nose up and its right side
    /// up (degrees), one after the other.
    fn leans(turn: f32, nose: f32, side: f32, at: [f32; 3]) -> ([[f32; 4]; 3], [f32; 3]) {
        let ((s, c), (sn, cn), (ss, cs)) = (turn.sin_cos(), (nose * DEGREE).sin_cos(), (side * DEGREE).sin_cos());
        let (ahead, level, up) = ([c * cn, s * cn, sn], [s, -c, 0.0], [-c * sn, -s * sn, cn]);
        let row = |a: [f32; 3], x: f32, b: [f32; 3], y: f32| [a[0] * x + b[0] * y, a[1] * x + b[1] * y, a[2] * x + b[2] * y, 0.0];
        ([row(level, cs, up, ss), row(ahead, 1.0, up, 0.0), row(up, cs, level, -ss)], at)
    }

    fn leaning(turn: f32, nose: f32, side: f32, at: [f32; 3]) -> Pose {
        let (m, at) = leans(turn, nose, side, at);
        pose_of(&[[0.0; 4]; 2], &[m[0], m[1]], at)
    }

    /// The way something on a car faces that is like `p` (to its right, ahead, up), in the world.
    fn faces(p: &Pose, n: [f32; 3]) -> [f32; 3] {
        let a = axes(p);
        [0, 1, 2].map(|i| (0..3).map(|k| a[k][i] * n[k]).sum::<f32>())
    }

    /// Up to where the pass takes such paint to face up, by what it is told of the car: its parts 6 and 7.
    fn up_by(p: &Pose, laid: &Pose, keeps: f32, n: [f32; 3]) -> f32 {
        let (v, w) = (faces(p, n), says(p, laid, keeps));
        let up = [w[1] * w[6] - w[2] * w[5], w[2] * w[4] - w[0] * w[6], w[0] * w[5] - w[1] * w[4]];
        v[2] + ((0..3).map(|i| up[i] * v[i]).sum::<f32>() - v[2]) * w[11]
    }

    /// Paint that faces every way.
    fn every_way() -> impl Iterator<Item = [f32; 3]> {
        (0..400).map(|i| {
            let (z, turn) = (1.0 - (i as f32 + 0.5) / 200.0, i as f32 * 2.399_963);
            [turn.cos() * (1.0 - z * z).sqrt(), turn.sin() * (1.0 - z * z).sqrt(), z]
        })
    }

    /// A car the wind left little snow on keeps it so while the game has no wheels for it, and when it has them again.
    #[test]
    fn a_car_without_its_wheels_keeps_what_it_has() {
        let there = |c: &Coat| c.drive.trail.back().map(|p| stood(&p.1));
        let mut all = Coats { lies: 1.0, ..Coats::default() };
        for (set, entity, gone) in [(71, 1, 1.0), (72, 2, 0.0)] {
            all.all.insert(set, stands(entity, [2.4, 1.0], [entity as f32 * 5.0, 0.0, 0.0, 0.0, 0.0, 0.6]));
            let d = &mut all.all.get_mut(&set).unwrap().drive;
            (d.gone, d.new) = (gone, if gone > 0.0 { 0.55 } else { 0.0 });
        }
        let from = all.all[&71].looked;
        let mut seen = |now: u64| (all.seen_by([0.0, 0.0, 5.0], false, 1.0, now, there).iter().map(|c| c.who.entity).collect::<Vec<_>>(), all.all.keys().copied().collect::<std::collections::HashSet<_>>());
        assert_eq!(seen(from + 500), (vec![1], [71, 72].into()));
        assert_eq!(seen(from + 1200), (vec![1], [1, 72].into()));
        assert_eq!(seen(from + 2100), (vec![1], [1].into()), "one with all its snow needs none");
        assert_eq!((all.all[&1].far, all.all[&1].drive.new), (FAR, 0.55));
    }

    /// What lies on a vehicle falls off as it rolls over, soon all of it; no slope takes any.
    #[test]
    fn the_snow_falls_off_one_that_rolls_over() {
        let now = |nose: f32, side: f32| {
            let (m, _) = leans(0.7, nose, side, [0.0; 3]);
            let up = m[0][0] * m[1][1] - m[0][1] * m[1][0];
            ((LEANS - up) / LEANS).clamp(0.0, 1.0)
        };
        assert_eq!([now(0.0, 0.0), now(35.0, 0.0), now(20.0, 40.0)], [0.0; 3]);
        assert!(now(0.0, 90.0) > 0.99 && now(0.0, 180.0) == 1.0 && now(80.0, 0.0) > 0.5);
        let mut d = Drive { ground: 1.0, ..Drive::default() };
        assert!((d.falls(1.0, 0.35) - 0.5).abs() < 0.01 && d.own());
        assert_eq!((d.falls(1.0, 0.4), d.gone, d.new), (0.0, 1.0, 0.0));
        // Back on its wheels it gathers some again while snow falls.
        assert!(d.after(0.0, 60.0, true, 1.0, false) > 0.1);
        let mut thin = Drive { gone: 1.0, new: 0.6, ..Drive::default() };
        assert!((thin.falls(0.5, 0.7) - 0.1).abs() < 0.01);
    }

    /// Which way a vehicle points comes back out of its pose, upside down, too.
    #[test]
    fn a_pose_says_how_it_leans() {
        for nose in [-80.0, -60.0, -20.0, 0.0, 35.0, 75.0] {
            for side in (-180..180).step_by(15).map(|v| v as f32).filter(|v| (v.abs() - 90.0).abs() > 10.0) {
                let (m, at) = leans(2.1, nose, side, [4.0, 5.0, 6.0]);
                let p = pose_of(&[[0.0; 4]; 2], &[m[0], m[1]], at);
                let off = axes(&p).iter().zip(&m).flat_map(|(a, m)| (0..3).map(move |i| (a[i] - m[i]).abs())).fold(0.0, f32::max);
                assert!(off < 2e-3, "{nose} {side}: {off}");
                assert!((rises(p[4]) - m[0][2]).abs() < 1e-6 && (p[4].abs() > 1.0) == (side.abs() > 90.0));
            }
        }
        // On its roof its floor gets none, though that is up now.
        let (laid, over) = (leaning(0.3, 0.0, 0.0, [0.0; 3]), leaning(1.0, 3.0, 178.0, [9.0; 3]));
        assert!(faces(&over, [0.0, 0.0, -1.0])[2] > 0.99 && up_by(&over, &laid, 1.0, [0.0, 0.0, -1.0]) < -0.99);
    }

    /// What was level where the snow fell has it however the vehicle leans, and nothing else gets any.
    #[test]
    fn snow_stays_where_it_fell_however_it_leans() {
        for laid in [leaning(0.6, 0.0, 0.0, [1500.0, -900.0, 3.0]), leaning(-2.0, 10.0, -6.0, [10.0, 20.0, 5.0])] {
            for (nose, side) in [(40, 0), (-40, 0), (60, 0), (-60, 0), (0, 40), (0, -40), (0, 60), (0, -60), (30, -45), (-50, 35), (3, 2), (0, 0)] {
                let p = leaning(2.5, nose as f32, side as f32, [1530.0, -860.0, 90.0]);
                for n in every_way() {
                    let (is, was, now) = (up_by(&p, &laid, 1.0, n), faces(&laid, n)[2], faces(&p, n)[2]);
                    assert!((is - was).abs() < 1e-5, "{nose} {side} {n:?}: {is} {was}");
                    // One that is not told, or keeps nothing, goes by how it leans now; between them half of each.
                    assert!((up_by(&p, &laid, 0.0, n) - now).abs() < 1e-6 && (up_by(&p, &laid, 0.5, n) - (was + now) * 0.5).abs() < 1e-5);
                }
            }
            // As it stood: as without a record.
            assert!(every_way().all(|n| (up_by(&laid, &laid, 1.0, n) - faces(&laid, n)[2]).abs() < 1e-6));
        }
    }

    /// Its front and its right side as the pass has them by the last four numbers, for what the wind
    /// takes first and for the prints: right for those told however they lean, and to the bit as ever
    /// for a level one.
    #[test]
    fn its_sides_are_told_however_it_leans() {
        for (nose, side) in [(0, 0), (40, 0), (-60, 0), (0, 60), (0, -40), (35, -45), (-50, 30)] {
            let p = leaning(4.0, nose as f32, side as f32, [0.0; 3]);
            let w = says(&p, &p, 1.0);
            let flat = 1.0 - w[14] * w[14];
            let (even, by) = ((flat - w[15] * w[15]).abs().sqrt() / flat, w[14] * w[15] / flat);
            let ([right, ahead, _], told) = (axes(&p), [[w[13] * even - w[12] * by, -w[12] * even - w[13] * by, w[15]], [w[12], w[13], w[14]]]);
            assert!([right, ahead].iter().zip(&told).all(|(a, b)| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-5)), "{nose} {side}");
        }
        let w = says(&[1.0, 2.0, 0.7, 0.0, 0.0, 3.0], &[1.0, 2.0, 0.7, 0.0, 0.0, 3.0], 1.0);
        assert_eq!(w[12..], [0.7f32.cos(), 0.7f32.sin(), 0.0, 0.0]);
    }

    /// Up a hill, over it and down, as one of the nearest or not: its snow lies as it did where it fell.
    #[test]
    fn a_hill_leaves_the_snow_where_it_was() {
        let (mut d, t0) = (drive(), Instant::now());
        let hill = |i: u64| leaning(0.0, if i == 0 { 0.0 } else { 20.0 * (i as f32 * 0.03).cos() }, 12.0 * (i as f32 * 0.05).sin(), [i as f32 * 0.5, 0.0, 5.0]);
        for i in 0..400u64 {
            let keeps = i / 60 % 2 == 0;
            d.after(5.0, 0.1, false, 1.0, keeps);
            d.seen(t0 + Duration::from_millis(i * 100), hill(i), keeps);
            let then = d.then.unwrap();
            assert_eq!([then[3], then[4]], [0.0; 2], "{i}");
            let hood = [0.1, 0.17, 0.98];
            assert!((up_by(&hill(i), &then, 1.0, hood) - 0.98).abs() < 1e-5);
            // Told late, it has the place it is at, and that lean all the same.
            assert!(keeps || d.ground > 0.0 || then[0] == hill(i)[0]);
        }
        // Put elsewhere, as well.
        d.put(leaning(1.0, 40.0, 5.0, [900.0, 7.0, 5.0]));
        assert_eq!(d.then.unwrap()[..5], [900.0, 7.0, 1.0, 0.0, 0.0]);
        // One first seen on its way leaned as it went.
        let mut d = drive();
        d.seen(t0, hill(30), false);
        assert!(d.then.unwrap()[3] > 0.1);
        d.level();
        assert_eq!(d.then.unwrap()[3..5], [0.0; 2]);
    }

    /// One that stood on a slope sets off: with a record, and told, its snow is where it was without.
    #[test]
    fn it_sets_off_on_a_slope_with_its_snow_as_it_was() {
        let (at, mut all) = ([40.0, 60.0, 9.0], Coats { lies: 1.0, ..Coats::default() });
        // It was let down a little on its springs since it was first seen.
        all.all.insert(1, stands(5, [2.3, 0.95], leaning(0.8, 13.0, -4.0, at)));
        let to = |all: &mut Coats, p: Pose| {
            let c = all.all.get_mut(&1).unwrap();
            c.drive.seen(Instant::now(), p, c.keeps > 0.0);
            seen(all, [40.0, 60.0], 1000)
        };
        let stood = leaning(0.8, 14.0, -5.0, at);
        assert!(to(&mut all, stood).is_empty()); // no record: by how it leans now
        let off = leaning(0.8, 14.2, -5.0, [40.02, 60.0, 9.0]);
        let cars = to(&mut all, off);
        assert!(cars.len() == 1 && cars[0].own && cars[0].keeps == 1.0);
        for n in every_way() {
            let (told, was) = (up_by(&off, &cars[0].laid, cars[0].keeps, n), faces(&stood, n)[2]);
            assert!((told - was).abs() < 1e-5 && (told - faces(&off, n)[2]).abs() < 0.005, "{n:?}");
        }
        // Down on the level it has it where it was on the slope.
        let (down, laid) = (leaning(2.0, 0.0, 0.0, [70.0, 60.0, 2.0]), to(&mut all, leaning(2.0, 0.0, 0.0, [70.0, 60.0, 2.0]))[0].laid);
        assert!(every_way().all(|n| (up_by(&down, &laid, 1.0, n) - faces(&stood, n)[2]).abs() < 1e-5));
    }

    /// The blocks with its number are all it is over as seen from above, and not much more; those of a
    /// level one are its box, to the bit.
    #[test]
    fn its_blocks_cover_it_however_it_leans() {
        let (blocks, from) = (super::super::NEAR_SIDE / 4, [-5060.0, 3000.0]);
        for sides in [[[-1.6, -7.4, -1.6, 0.0], [1.6, 5.0, 2.2, 0.0]], [[-0.95f32, -2.2, -0.5, 0.0], [0.95, 2.4, 1.0, 0.0]]] {
            let size = [1, 0].map(|i| (sides[1][i] - sides[0][i]) * 0.5);
            for (nose, side) in [(0, 0), (40, 0), (-40, 0), (60, 0), (-60, 0), (0, 40), (0, -40), (0, 60), (0, -60), (25, 45), (-35, -50)] {
                let (m, at) = leans(0.9, nose as f32, side as f32, [-5003.0, 3061.0, 70.0]);
                let mut c = Coat { sides, ..stands(1, size, [0.0; 6]) };
                c.drive.trail.clear();
                let b = c.shown(&[m[0], m[1]], at, Instant::now());
                let on = |b: &Bared| {
                    let mut on = Vec::new();
                    b.blocks(from, blocks, |i| on.push(i));
                    on
                };
                let (on, flat) = (on(&b), on(&Bared { half: size, aside: [0.0; 2], ..b }));
                if (nose, side) == (0, 0) {
                    assert!((b.half, b.aside) == (size, [0.0; 2]) && on == flat);
                }
                for i in 0..5 * 11 * 5 {
                    let part = [(i % 5, 4), (i / 5 % 11, 10), (i / 55, 4)].map(|(i, of)| i as f32 / of as f32);
                    let p = [0, 1, 2].map(|k| sides[0][k] + (sides[1][k] - sides[0][k]) * part[k]);
                    let w = [0, 1].map(|k| at[k] + (0..3).map(|a| m[a][k] * p[a]).sum::<f32>());
                    let block = |v: f32| (v / (STEP * 4.0)) as usize;
                    assert!(on.contains(&(block(from[1] + SPAN - w[1]) * blocks + block(w[0] - from[0]))), "{nose} {side} {p:?}");
                }
                assert!((on.len() as f32) < (flat.len() as f32) * 2.6, "{nose} {side}: {} of {}", on.len(), flat.len());
            }
        }
        // One that flies to a side goes that way; a car's own way changes nothing.
        let b = car([0.0; 2], 0.0, Record::default());
        assert_eq!(Bared { speed: [20.0, 1.5], ..b }.over(-0.05, 0.05).half[1], b.half[1]);
        assert!((Bared { speed: [0.0, 20.0], ..b }.over(-0.05, 0.05).half[1] - b.half[1] - 1.0).abs() < 1e-5);
    }

    /// Where a vehicle is in the game's memory, for the tests that read that; its set of wheels, too.
    fn there(n: usize, flies: bool, sides: Box3, m: ([[f32; 4]; 3], [f32; 3])) -> [usize; 2] {
        use super::super::super::there;
        let (entity, set) = (0x1000_0000 + n * 0x1_0000, 0x5000_0000 + n * 0x1000);
        there(entity + 0x20, entity + 0x8000);
        there(entity + 0x8030, sides);
        there(entity + 0x30, 2u8);
        there(entity + 0x40, [m.0[0], m.0[1], m.0[2], [m.1[0], m.1[1], m.1[2], 0.0]]);
        there(entity + 0x9C, (7 << 22 | 2 << 17 | n) as u32);
        there(entity + 0xFA, if flies { 5u8 } else { 1 });
        there(set + 8, entity | 1);
        [entity, set]
    }

    /// The set of wheels of one that is gone is another one's by now, and what was the first one's is in memory as it was: the other one has a coat
    /// of its own and loses snow as it drives. After a load nothing is left of the first one.
    #[test]
    fn a_vehicle_with_the_wheels_of_another_one_has_its_own_snow() {
        let (cam, car) = ([0.0, 0.0, 10.0], [[-1.0, -2.4, -0.6, 0.0], [1.0, 2.4, 0.8, 0.0]]);
        for loaded in [false, true] {
            let at = |x: f32, y: f32| leans(0.0, 0.0, 0.0, [x, y, 1.0]);
            let ([first, set], [other, _]) = (there(11, false, car, at(-30.0, 0.0)), there(12, false, car, at(5.0, 0.0)));
            let mut all = Coats { lies: 1.0, ..Coats::default() };
            all.look(0, set, true, Since::Stood, 1000);
            all.all.get_mut(&set).unwrap().drive.gone = 0.5;
            super::super::super::there(set + 8, other | 1);
            if loaded {
                all.loaded(1900);
            }
            all.look(0, set, true, Since::Stood, 2000);
            all.look(0, set, true, Since::Stood, 2100);
            let c = &all.all[&set];
            assert!(c.entity == other && c.whole && c.drive.gone == 0.0 && c.sides == car, "{loaded}");
            assert!(all.all.get(&first).map(|c| (c.entity, c.drive.gone)) == (!loaded).then_some((first, 0.5)) && all.all.len() == 2 - usize::from(loaded), "{loaded}");
            // It sets off, and has a record from then on.
            for i in 1..60u64 {
                there(12, false, car, at(5.0, i as f32 * 2.0));
                super::super::super::REAL.set(Some(super::super::super::instant() + Duration::from_millis(100)));
                all.look(0, set, true, Since::Stood, 2100 + i * 100);
                all.his = Some(other);
                let is = all.seen_by(cam, false, 1.0, 2100 + i * 100, |c| pose(c.entity, c.id));
                assert!(is.iter().any(|b| b.who.entity == other && b.own == (i > 0)), "{loaded} {i}");
            }
            assert!(all.all[&set].drive.gone > 0.1, "{loaded}: {}", all.all[&set].drive.gone);
            super::super::super::REAL.set(None);
        }
    }

    /// A helicopter on skids has a coat by itself, one with wheels only one, whoever finds it first; it
    /// is followed in the air where its wheels are not, and leaves its snow behind as a car does.
    #[test]
    fn what_has_no_wheels_has_one_coat() {
        let (cam, rotor) = ([0.0, 0.0, 10.0], [[-5.5, -7.0, -1.5, 0.0], [5.5, 5.5, 2.0, 0.0]]);
        let stand = |n: usize| leans(0.0, 0.0, 0.0, [10.0 * n as f32, 0.0, 1.5]);
        let ([skids, _], [wheels, set], [boat, _]) = (there(1, true, rotor, stand(1)), there(2, true, rotor, stand(2)), there(3, false, [[-1.2, -3.5, -0.8, 0.0], [1.2, 3.5, 1.4, 0.0]], stand(1)));
        let mut all = Coats { lies: 1.0, ..Coats::default() };
        let found = [(skids, true), (wheels, true), (boat, false)];
        all.look(0, set, true, Since::Open, 1000); // its wheels are found first
        all.found(0, &found, 1000);
        all.found(0, &found, 3000);
        all.look(0, set, true, Since::Open, 3000);
        assert!(all.all.len() == 3 && all.all.contains_key(&skids) && all.all.contains_key(&set) && all.all.contains_key(&boat));
        // Without its rotor.
        assert_eq!([all.all[&skids].sides[0][0], all.all[&skids].sides[1][0], all.all[&set].sides[1][1]], [-1.6, 1.6, 5.5]);
        // The other way round: it keeps the coat it has.
        let mut other = Coats { lies: 1.0, ..Coats::default() };
        other.found(0, &found, 1000);
        other.all.get_mut(&wheels).unwrap().drive.gone = 0.25;
        other.look(0, set, true, Since::Open, 1100);
        assert!(other.all.len() == 3 && other.all[&set].drive.gone == 0.25 && other.all[&set].far == FAR && !other.all.contains_key(&wheels));
        // All stand; nobody else looks at them. Then they are in the air, or gone.
        let looked = |all: &Coats| [skids, set, boat].map(|k| all.all.get(&k).map(|c| c.looked));
        all.round(0, cam, 3100);
        assert_eq!(looked(&all), [Some(3100); 3]);
        assert!(all.seen_by(cam, true, 1.0, 3100, |c| pose(c.entity, c.id)).is_empty());
        let fly = |n: usize| leans(0.0, -40.0, 10.0, [10.0 * n as f32 + 1.0, 0.0, 30.0]);
        (there(1, true, rotor, fly(1)), there(2, true, rotor, fly(2)));
        all.round(0, cam, 3200);
        let cars = all.seen_by(cam, true, 1.0, 3200, |c| pose(c.entity, c.id));
        assert_eq!(cars.iter().map(|c| c.who.entity).collect::<Vec<_>>(), [skids, wheels]);
        for c in &cars {
            let p = pose_of(&c.who.sides, &[fly(1).0[0], fly(1).0[1]], [0.0; 3]);
            assert!(c.keeps == 1.0 && c.laid[3..5] == [0.0; 2] && c.aside[0] > 0.1);
            assert!((up_by(&p, &c.laid, c.keeps, [0.0, 0.0, 1.0]) - 1.0).abs() < 1e-5);
        }
        // Far off the boat is let go of, unless it lost some of its snow; the helicopters are not yet.
        let off = [60.0, 0.0, 10.0];
        all.round(0, off, 4000);
        assert_eq!(looked(&all), [Some(4000), Some(4000), Some(3200)]);
        all.all.get_mut(&boat).unwrap().drive.gone = 0.5;
        all.round(0, off, 4100);
        assert_eq!(looked(&all), [Some(4100); 3]);
        all.round(0, [500.0, 0.0, 0.0], 9000);
        assert!(all.seen_by(cam, true, 1.0, 9000, |_| None).is_empty() && all.all.is_empty());
    }

    /// How a car goes, for the tests: how fast (m/s; east, north, up) by the time (s), and what its wheels say of that; the
    /// game moves it on once in so many ms, but not from the one time to the other, and puts it so far aside then.
    struct Way<'a> {
        goes: &'a dyn Fn(f32) -> [f32; 3],
        wheels: &'a dyn Fn(f32, f32) -> Option<f32>,
        frame: f32,
        stops: [f32; 2],
        put: (f32, [f32; 3]),
    }

    /// The hardest knock it felt in three seconds, and all that was to fall off by then (each 1: a third of it stays).
    fn shaken(way: &Way) -> [f32; 2] {
        let (mut most, mut all) = (0.0f32, 0.0f32);
        for run in 0..8u32 {
            let (mut d, t0, mut dice) = (drive(), Instant::now(), run * 7919 + 1);
            let mut roll = |to: f32| {
                dice = dice.wrapping_mul(1_103_515_245).wrapping_add(12345);
                (dice >> 16 & 1023) as f32 / 1023.0 * to
            };
            let long = |v: [f32; 3]| v[0].hypot(v[1]).hypot(v[2]);
            // Its time goes on with the game's, whose frames count for no more than 0.1 s.
            let (mut place, mut its, mut put) = ([-4000.0f64, 2500.0, 30.0], 0.0f32, way.put);
            let (mut drawn, mut next, mut look) = (0.0f32, roll(way.frame), roll(30.0));
            for ms in 0..3000 {
                let t = ms as f32;
                if t >= next && !(way.stops[0] * 1000.0..way.stops[1] * 1000.0).contains(&t) {
                    for _ in 0..(t - drawn).min(100.0) as u32 {
                        its += 0.001;
                        let v = (way.goes)(its);
                        (0..3).for_each(|i| place[i] += f64::from(v[i]) * 0.001);
                    }
                    if its >= put.0 {
                        (0..3).for_each(|i| place[i] += f64::from(put.1[i]));
                        put.0 = f32::MAX;
                    }
                    (drawn, next) = (t, t + way.frame * 0.85 + roll(way.frame * 0.3));
                }
                if t >= look {
                    look = t + 25.0 + roll(12.0);
                    // (Not the same to the last digit from one frame to the next.)
                    let fast = (way.wheels)(its, long((way.goes)(its))).map(|v| (v + (its * 77.0).sin() * 1.0e-3).max(0.0));
                    d.feels(t0 + Duration::from_millis(ms), place.map(|v| v as f32), || fast);
                    most = most.max(d.knock);
                }
            }
            all = all.max(d.owes);
        }
        [most, all]
    }

    /// Nothing but a knock is felt as one, at any number of frames a second.
    #[test]
    fn a_drive_is_no_crash() {
        let own = |_: f32, v: f32| Some(v);
        let after = |t: f32, by: f32| (t - 1.0).clamp(0.0, by);
        for frame in [16.6, 33.3, 50.0, 70.0] {
            let of = |goes: &dyn Fn(f32) -> [f32; 3]| shaken(&Way { goes, wheels: &own, frame, stops: [0.0; 2], put: (9.0, [0.0; 3]) });
            // What it is, and what of it may slide off.
            let bend = |v: f32, by: f32| move |t: f32| [v * (after(t, 9.0) * by / v).cos(), v * (after(t, 9.0) * by / v).sin(), 0.0];
            let brakes = |v: f32, by: f32| move |t: f32| [(v - after(t, 9.0) * by).max(0.0), 0.0, 0.0];
            for (what, [knock, all], most) in [
                ("straight on", of(&|_| [33.0, 0.0, 0.0]), 0.0),
                ("a bend", of(&bend(25.0, 8.0)), 0.2),
                ("brakes", of(&brakes(30.0, 5.0)), 0.01),
                ("brakes hard", of(&brakes(30.0, 11.0)), 0.5),
                ("sets off", of(&|t| [after(t, 9.0) * 7.0, 0.0, 0.0]), 0.15),
                ("a bad road", of(&|t| [20.0, 0.0, 2.0 * (t * 97.0).cos()]), 0.01),
                ("a kerb", of(&|t| [if t < 1.0 { 15.0 } else { 14.0 }, 0.0, if (1.0..1.05).contains(&t) { 3.0 } else { 0.0 }]), 0.01),
                ("a hump", of(&|t| [14.0, 0.0, if (1.0..1.214).contains(&t) { 1.76 * ((t - 1.0) * 14.7).cos() } else { 0.0 }]), 0.01),
                ("a crest", of(&|t| [25.0, 0.0, 2.5 - after(t, 0.8) * 6.25]), 0.01),
                ("a jump of a metre", of(&|t| [20.0, 0.0, if t < 1.0 { 0.0 } else if t < 1.45 { -9.8 * (t - 1.0) } else { (-4.4 + (t - 1.45) * 55.0).min(0.0) }]), 0.05),
            ] {
                assert!(knock <= 0.05 && all <= most + 0.02, "{what}, {frame} ms a frame: {knock} {all}");
            }
            let (still, on) = (|_: f32| [0.0; 3], |_: f32| [20.0, 0.0, 0.0]);
            let by = |goes: &dyn Fn(f32) -> [f32; 3], wheels: &dyn Fn(f32, f32) -> Option<f32>, stops, put| shaken(&Way { goes, wheels, frame, stops, put });
            let no = (9.0, [0.0; 3]);
            for (what, [knock, all], most) in [
                ("the game stops for a moment", by(&on, &own, [1.0, 1.4], no), 0.0),
                ("and as it brakes", by(&brakes(25.0, 9.0), &own, [1.5, 2.0], no), 0.3),
                ("put 8 m aside", by(&on, &own, [0.0; 2], (1.0, [0.0, 8.0, 0.0])), 0.0),
                ("put aside as it stands", by(&still, &own, [0.0; 2], (1.0, [0.0, 8.0, 0.0])), 0.0),
                ("put far off", by(&on, &own, [0.0; 2], (1.0, [300.0, 0.0, 0.0])), 0.0),
                ("its wheels sleep from then on", by(&on, &|t, v| Some(if t < 1.0 { v } else { 0.0 }), [0.0; 2], no), 0.0),
                ("they wake", by(&on, &|t, v| Some(if t < 1.0 { 0.0 } else { v }), [0.0; 2], no), 0.0),
                ("they say nothing", by(&on, &|_, _| None, [0.0; 2], no), 0.0),
            ] {
                assert!(knock <= 0.01 && all <= most + 0.02, "{what}, {frame} ms a frame: {knock} {all}");
            }
        }
    }

    /// One that stands after a while in which it was not looked at, as the game was behind its menu or loaded, did not hit
    /// anything, be it where it was or a little way off. What it hits after that is felt.
    #[test]
    fn a_stop_behind_the_menu_is_no_crash() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        for (way, fast) in [(0.0f32, 0.0f32), (9.0, 0.0), (0.0, 30.0)] {
            let (mut d, mut x) = (drive(), 0.0f32);
            for i in 0..20u64 {
                x = i as f32 * 0.75;
                d.feels(at(i * 25), [x, 0.0, 30.0], || Some(30.0));
            }
            x += way;
            for i in 0..30u64 {
                x += fast * 0.025;
                d.feels(at(20_000 + i * 25), [x, 0.0, 30.0], || Some(fast));
            }
            assert!(d.knock == 0.0 && d.owes == 0.0, "{way} {fast}: {} {}", d.knock, d.owes);
            if fast > 0.0 {
                (30..50u64).for_each(|i| d.feels(at(20_000 + i * 25), [x, 0.0, 30.0], || Some(0.0)));
                assert!(d.owes > 1.0, "{}", d.owes);
            }
        }
    }

    /// The snow of one that came over the snow goes bit by bit: no more of it at once after the game stood behind its menu,
    /// and what is at its place in memory once it is gone keeps its own.
    #[test]
    fn what_goes_bit_by_bit_goes_on_after_the_menu() {
        use super::super::super::{REAL, there as put};
        let sides = [[-0.9, -2.3, -0.5, 0.0], [0.9, 2.3, 1.0, 0.0]];
        let set = 0x7900_0000usize;
        let entity = there(26, false, sides, leans(0.0, 0.0, 0.0, [26.0, 0.0, 4.0]))[0];
        put(set + 8, entity);
        let (mut all, t0) = (Coats { lies: 1.0, ..Coats::default() }, Instant::now());
        let look = |all: &mut Coats, now: u64, real: u64| {
            REAL.set(Some(t0 + Duration::from_millis(real)));
            all.look(0, set, true, Since::Open, now);
            all.all.get(&set).map(|c| c.drive.gone)
        };
        (0..5).for_each(|i| _ = look(&mut all, 1000 + i * 100, i * 100));
        all.loses(set, false);
        let before = look(&mut all, 1500, 500).unwrap();
        let after = look(&mut all, 1600, 60_600).unwrap();
        assert!((0.02..0.06).contains(&before) && (0.04..0.2).contains(&after), "{before} {after}");
        // Another one is made where that was.
        put(entity + 0x9C, rd::<u32>(entity + 0x9C).unwrap() + (1 << 22));
        look(&mut all, 1700, 60_700);
        let last = (0..5).filter_map(|i| look(&mut all, 1800 + i * 100, 60_800 + i * 100)).last();
        REAL.set(None);
        assert_eq!(last, Some(0.0));
    }

    /// A knock takes the more snow the harder it is, a hard one most of it but not all; also where the game stops for a moment just
    /// then, on one that stood, from the side, and as one comes down.
    #[test]
    fn a_knock_takes_snow_by_how_hard_it_is() {
        let own = |_: f32, v: f32| Some(v);
        let after = |t: f32, by: f32| ((t - 1.0) / by).clamp(0.0, 1.0);
        let into = |fast: f32, slow: f32| move |t: f32| [fast - after(t, 0.08) * (fast - slow), 0.0, 0.0];
        // Hit as it stood: it slides on for a while.
        let hit = |v: f32| move |t: f32| [after(t, 0.06) * (v - (t - 1.06).max(0.0) * 7.0).max(0.0), 0.0, 0.0];
        for frame in [16.6, 33.3, 50.0] {
            let stays = |goes: &dyn Fn(f32) -> [f32; 3], wheels: &dyn Fn(f32, f32) -> Option<f32>, stops| {
                let [_, all] = shaken(&Way { goes, wheels, frame, stops, put: (9.0, [0.0; 3]) });
                let mut d = Drive { owes: all, ..drive() };
                (0..100).for_each(|_| _ = d.drops(0.01));
                d.shows()
            };
            let crash = [5.0, 10.0, 15.0, 30.0].map(|by| stays(&into(30.0, 30.0 - by), &own, [0.0; 2]));
            let stood = [4.0, 8.0, 14.0].map(|v| stays(&hit(v), &own, [0.0; 2]));
            let [stop, sleeps] = [stays(&into(20.0, 5.0), &own, [1.0, 1.4]), stays(&hit(8.0), &|_, _| Some(0.0), [0.0; 2])];
            let aside = stays(&|t| [15.0, after(t, 0.08) * 8.0 * (-(t - 1.08).max(0.0) * 3.0).exp(), 0.0], &own, [0.0; 2]);
            let lands = stays(&|t| [20.0, 0.0, if t < 1.0 { 0.0 } else if t < 2.0 { -9.8 * (t - 1.0) } else { (-9.8 + (t - 2.0) * 120.0).min(0.0) }], &own, [0.0; 2]);
            println!("{frame} ms a frame: white after 5, 10, 15 and 30 m/s less {crash:.2?}, hit at 4, 8 and 14 as it stood {stood:.2?}, its wheels asleep {sleeps:.2}, as the game stops {stop:.2}, from the side {aside:.2}, down from 5 m {lands:.2}");
            assert!((0.6..0.85).contains(&crash[0]) && (0.12..0.4).contains(&crash[1]) && (0.03..0.2).contains(&crash[2]) && crash[3] < 0.05, "{crash:?}");
            assert!((0.65..0.95).contains(&stood[0]) && (0.2..0.6).contains(&stood[1]) && stood[2] < 0.2 && (0.4..0.85).contains(&sleeps), "{stood:?} {sleeps}");
            assert!(stop < 0.2 && (0.3..0.75).contains(&aside) && (0.4..0.75).contains(&lands), "{stop} {aside} {lands}");
        }
    }

    /// What falls off at once, by a knock or as one turns over, is told once: in lumps as it falls, and all of it; not what falls far
    /// off, and nothing of one that only stands.
    #[test]
    fn what_fell_off_is_told_once() {
        let mut all = Coats { lies: 1.0, tells: true, ..Coats::default() };
        for i in 0..4 {
            all.all.insert(i, stands(i, [2.3, 0.9], [if i == 3 { 200.0 } else { i as f32 * 9.0 }, 0.0, 0.0, 0.0, 0.0, 1.0]));
        }
        assert!(all.fallen([0.0; 3]).is_empty());
        for (i, owes, over) in [(0, 0.8, 0.0), (1, 0.0, 1.0), (3, 0.8, 0.0)] {
            let c = all.all.get_mut(&i).unwrap();
            (c.drive.owes, c.over) = (owes, over);
        }
        let (mut told, began): ([Vec<f32>; 4], _) = (Default::default(), Instant::now());
        while began.elapsed().as_millis() < 900 {
            seen(&mut all, [0.0; 2], 1000 + began.elapsed().as_millis() as u64);
            all.fallen([0.0; 3]).into_iter().for_each(|f| told[f.entity].push(f.much));
            std::thread::sleep(Duration::from_millis(10));
        }
        let (sum, white) = (|i: usize| told[i].iter().sum::<f32>(), |i: usize| all.all[&i].drive.shows());
        println!("{told:.2?}");
        assert!((sum(0) - (1.0 - white(0))).abs() < LUMPS[1] && (0.6..0.85).contains(&sum(0)) && (2..9).contains(&told[0].len()), "{told:?}");
        assert!((1.0 - sum(1)).abs() < LUMPS[0] && white(1) == 0.0, "{told:?}");
        assert!(told[0][0] >= LUMPS[0] && told[2].is_empty() && told[3].is_empty() && white(3) < 0.5, "{told:?}");
        assert!(all.all[&0].drive.owes == 0.0 && all.fallen([0.0; 3]).is_empty());
    }

    /// How much of its snow may be gone (0 to 1) before a level place so far ahead and up on a vehicle loses it, as the pass
    /// works that out from a record's last two words where its pattern is as it is on the whole.
    fn stays_till([a, b]: [u16; 2], ahead: f32, up: f32) -> f32 {
        let ([each, its], from) = ([a, b].map(|w| f32::from(w >> 11) * 0.02), f32::from(a >> 5 & 63) * 0.05 - 1.0);
        let (roof, hood) = (f32::from(a & 31) * 0.025, f32::from(b >> 5 & 63) * 0.035 + 0.3);
        let low = (hood - its * ahead).min(0.66 + 0.07 * ahead);
        let part = ((up - from + 0.08) / 0.16).clamp(0.0, 1.0);
        ((low + (roof - each * ahead - low) * part).clamp(0.0, 1.0) + 0.2) / 1.26
    }

    /// The hood and the roof lose it at the same time, each from its own front edge on; what lies before the windscreen and
    /// behind the rear window stays longest; and a bus' roof goes from the front to the back.
    #[test]
    fn the_hood_and_the_roof_lose_it_at_once() {
        let sides = |half: [f32; 2], lo: f32, hi: f32| [[-half[0], -half[1], lo, 0.0], [half[0], half[1], hi, 0.0]];
        // The hood's front and rear, the roof's, and the boot's, each so far ahead and up.
        let cars = [
            ("a coupe", sides([0.95, 2.39], -0.55, 0.85), vec![[2.1, 0.30], [1.0, 0.43], [0.12, 0.80], [-0.95, 0.79], [-1.85, 0.49], [-2.2, 0.47]]),
            ("an off-roader", sides([0.98, 2.45], -0.62, 1.19), vec![[2.2, 0.47], [1.1, 0.59], [0.32, 1.10], [-2.0, 1.12]]),
            ("a van", sides([1.02, 2.75], -0.72, 1.60), vec![[2.45, 0.52], [2.05, 0.72], [0.85, 1.58], [-2.6, 1.52]]),
        ];
        for (what, sides, at) in cars {
            let t: Vec<f32> = at.iter().map(|p| stays_till(top(&sides, false, 1.0), p[0], p[1])).collect();
            println!("{what}: the hood goes from {:.2} to {:.2}, the roof from {:.2} to {:.2}, the boot {:.2?}", t[0], t[1], t[2], t[3], &t[4..]);
            // (A van's hood is steep, and goes sooner for that.)
            assert!((t[0] - t[2]).abs() < if what == "a van" { 0.25 } else { 0.15 } && t[0].max(t[2]) < 0.46, "{what}: {t:?}");
            assert!(t[1] > t[0] + 0.05 && t[3] > t[2] + 0.25 && t[4..].iter().all(|b| *b > 0.54), "{what}: {t:?}");
            // Where it is not known well where it is, no place goes by that more than it did when all went by it alone (0.085 a
            // m), and as much is left on each part as else.
            let far = top(&sides, false, 0.24);
            let f: Vec<f32> = at.iter().map(|p| stays_till(far, p[0], p[1])).collect();
            assert!([(0, 1), (2, 3)].iter().all(|&(a, b)| ((f[a] - f[b]) / (at[a][0] - at[b][0])).abs() < 0.08), "{what}: {f:?}");
            assert!((f[2] + f[3] - t[2] - t[3]).abs() < 0.12, "{what}: {t:?} {f:?}");
        }
        let bus = top(&sides([1.28, 6.0], -0.85, 2.30), false, 1.0);
        let t: Vec<f32> = (0..12).map(|i| stays_till(bus, 5.5 - i as f32, 2.25)).collect();
        assert!(t.windows(2).all(|w| w[1] > w[0] + 0.03) && t[0] < 0.35 && t[11] > 0.75, "{t:?}");
        // What is no car goes from its nose to its tail, whatever is up on it.
        for (sides, flies) in [(sides([1.6, 6.0], -1.5, 2.0), true), (sides([0.4, 1.1], -0.5, 0.7), false)] {
            let t = [[3.0, 0.0], [3.0, 1.9], [-3.0, 0.0]].map(|p| stays_till(top(&sides, flies, 1.0), p[0], p[1]));
            assert!(t[0] == t[1] && t[2] > t[0] + 0.3, "{t:?}");
        }
        // The pass has these steps too.
        let tail = super::super::super::super::patch::SNOW_PASS.tail;
        let has = |v: f32| tail.chunks_exact(4).any(|w| (f32::from_le_bytes(w.try_into().unwrap()) - v).abs() < 1.0e-6);
        assert!([-31.0 * 0.02, -63.0 * 0.05, 31.0 * 0.025, 63.0 * 0.035, 1.0 / 0.16, 0.07, 0.66, -1.26].into_iter().all(has));
    }

    /// Where a vehicle has snow on what has no clear coat, by the last word and the roof's height: on roofs, on bonnets
    /// ahead of the windscreen's foot and on the boot lids of saloons, on no tailgate, load or bed. No seat is there.
    #[test]
    fn matt_panels_have_snow_where_they_are() {
        let sides = |half: [f32; 2], lo: f32, hi: f32| [[-half[0], -half[1], lo, 0.0], [half[0], half[1], hi, 0.0]];
        // As the pass has it, at a place ahead of the middle and over it.
        let snow = |s: &Box3, flies: bool, ahead: f32, z: f32| {
            let [roof, hood] = top(s, flies, 1.0);
            let (up, from) = (z + 1.0 - f32::from(roof >> 5 & 63) * 0.05, 1.0 + f32::from(hood & 15) * 0.1);
            hood & 31 != 0 && (up > 0.15 || up > -0.40 && (ahead > from || hood & 16 != 0 && -ahead > from + 0.75))
        };
        let (coupe, suv, pickup) = (sides([0.95, 2.39], -0.55, 0.85), sides([0.98, 2.45], -0.62, 1.19), sides([1.0, 2.9], -0.68, 1.25));
        let at = |s: &Box3, p: &[[f32; 2]]| p.iter().map(|p| snow(s, false, p[0], p[1])).collect::<Vec<_>>();
        // The roof, the bonnet and the boot; then the dashboard, the wheel, a headrest, the rear seat's back, the shelf behind
        // it and the floor.
        assert!(at(&coupe, &[[-0.4, 0.84], [0.1, 0.79], [1.3, 0.40], [2.2, 0.28], [-2.1, 0.48]]).iter().all(|v| *v));
        assert!(!at(&coupe, &[[0.9, 0.30], [0.4, 0.42], [-0.35, 0.60], [-1.35, 0.45], [-1.7, 0.45], [-1.4, -0.35]]).iter().any(|v| *v));
        assert!(at(&suv, &[[-1.9, 1.16], [0.3, 1.12], [1.6, 0.55]]).iter().all(|v| *v));
        assert!(!at(&suv, &[[1.0, 0.55], [-0.3, 0.85], [-1.4, 0.62], [-2.3, 0.30]]).iter().any(|v| *v));
        assert!(at(&pickup, &[[0.0, 1.22], [1.8, 0.58]]).iter().all(|v| *v));
        assert!(!at(&pickup, &[[1.1, 0.55], [0.1, 0.80], [-2.4, 0.12], [-2.8, 0.52]]).iter().any(|v| *v));
        // An open car's box ends at its windscreen's frame, its headrests somewhat lower.
        let open = sides([0.95, 2.39], -0.55, 0.72);
        assert!(!at(&open, &[[-0.35, 0.58], [0.4, 0.42], [0.8, 0.30], [-1.35, 0.40]]).iter().any(|v| *v));
        // Neither a motorcycle nor a helicopter has any.
        for (s, flies) in [(sides([0.4, 1.1], -0.6, 0.6), false), (sides([1.6, 6.0], -1.5, 2.0), true)] {
            assert!([[0.0, 0.58], [-0.4, 0.25], [1.0, 0.4], [5.0, 1.9]].iter().all(|p| !snow(&s, flies, p[0], p[1])));
        }
        // The pass has these numbers too, its heights 0.08 m more.
        let tail = super::super::super::super::patch::SNOW_PASS.tail;
        let has = |v: f32| tail.chunks_exact(4).any(|w| (f32::from_le_bytes(w.try_into().unwrap()) - v).abs() < 1.0e-6);
        assert!([0.23, -0.32, 0.75, BONNET[1]].into_iter().all(has));
    }

    /// The large picture is made anew once one more has less snow, or less than before, not as they only change their order or place.
    #[test]
    fn the_large_picture_goes_by_who_has_less_snow() {
        let of = |id: u32, x: f32, blue: u64| Bared { who: Who { id, ..Who::default() }, blue, ..car([x, 5.0], 0.0, Record::default()) };
        let (a, b, c) = (of(7, 0.0, NONE), of(8, 9.0, 27), of(9, 30.0, FULL));
        let is = said_far(&[a, b, c]);
        assert!(is != 0 && said_far(&[of(8, 12.0, 27), a]) == is && said_far(&[c]) == 0);
        assert!([vec![a], vec![b], vec![a, of(8, 9.0, 26)], vec![a, b, of(9, 30.0, NONE)], vec![of(9, 0.0, NONE), b]].iter().all(|v| said_far(v) != is));
    }

    /// How much of its top is white is what the pass makes of its record near by, and of the blue far off: this was measured on four
    /// made-up cars, by the pass itself.
    #[test]
    fn it_is_as_white_from_far_off() {
        let far = [0.0, 0.0, 0.06, 0.38, 0.73, 0.98, 1.0, 1.0];
        let had = [1.0, 0.95, 0.80, 0.68, 0.52, 0.36, 0.22, 0.12, 0.05, 0.01, 0.0];
        let fell = [0.0, 0.0, 0.0, 0.09, 0.30, 0.56, 0.79, 0.96, 1.0, 1.0, 1.0];
        for (i, (had, fell)) in had.into_iter().zip(fell).enumerate() {
            let v = i as f32 / 10.0;
            for (what, is, near) in [("had", Drive { gone: v, ..drive() }, had), ("fell", Drive { gone: 1.0, new: v, ..drive() }, fell)] {
                let by = far[(far_off(is.shows()) - NONE) as usize];
                assert!((is.shows() - near).abs() < 0.06 && (by - near).abs() < 0.2, "{what} {v}: {} and {by} for {near}", is.shows());
            }
        }
        // (With all of its snow it is not less white than one without a record.)
        assert_eq!((far_off(1.0), far_off(0.0)), (FULL - 1, NONE));
        let mut c = Coat { left: 0.5, ..stands(1, [2.3, 0.9], [0.0; 6]) };
        c.drive.gone = 0.5;
        let (m, at) = stood(&[0.0; 6]);
        assert_eq!(c.shown(&m, at, Instant::now()).blue, NONE + 3);
    }

    /// What is left on a car after it went like that: how fast, and which way that is, by the time (s), east and up. It has all its
    /// snow at first and stands on four wheels, which know how fast it goes; the game moves it on once a frame (ms).
    fn after_going(n: usize, frame: u64, time: f32, goes: impl Fn(f32) -> [f32; 2]) -> f32 {
        use super::super::super::there as put;
        let sides = [[-0.95, -2.3, -0.5, 0.0], [0.95, 2.3, 0.9, 0.0]];
        let is = |x: f32, z: f32, v: [f32; 2]| {
            let [entity, set] = there(n, false, sides, leans(0.0, 0.0, 0.0, [x, 0.0, z]));
            let list = set + 0x800;
            put(set + 0x90, (0u32, 4u32, list));
            for i in 0..4 {
                let (wheel, state) = (0x6000_0000 + n * 0x10_0000 + i * 0x4000, 0x7000_0000 + n * 0x10_0000 + i * 0x4000);
                put(list + i * 8, wheel);
                put(wheel + super::super::WHEEL_TURNS, state);
                put(state + 0x50, [v[0], 0.0, v[1]]);
            }
            (entity, set)
        };
        let (_, set) = is(0.0, 30.0, [0.0; 2]);
        let mut all = Coats { lies: 1.0, tells: true, ..Coats::default() };
        let t0 = Instant::now();
        let (mut at, mut last) = ([0.0f32, 30.0], 0);
        all.look(0, set, true, Since::Open, 1000);
        let first = goes(0.0);
        while t0.elapsed().as_secs_f32() < time {
            let ms = t0.elapsed().as_millis() as u64;
            while last < ms / frame {
                last += 1;
                let v = goes((last * frame) as f32 / 1000.0);
                (at[0], at[1]) = (at[0] + v[0] * frame as f32 / 1000.0, at[1] + v[1] * frame as f32 / 1000.0);
                is(at[0], at[1], v);
            }
            if ms < 40 {
                // Seen from the start with all its snow.
                all.all.values_mut().for_each(|c| (c.asks, c.speed) = (0, Some([first[0], 0.0])));
            }
            all.look(0, set, true, Since::Open, 1000 + ms);
            all.seen_by([at[0], 5.0, at[1] + 2.0], false, 1.0, 1000 + ms, |c| pose(c.entity, c.id));
            std::thread::sleep(Duration::from_millis(9));
        }
        let c = all.all.values().next().unwrap();
        (1.0 - c.drive.gone).max(c.drive.new)
    }

    /// A crash takes most of a car's snow at once, a light one some of it, and one that stands and is hit loses its snow too.
    #[test]
    fn a_crash_shakes_the_snow_off() {
        let into = |fast: f32, slow: f32| move |t: f32| [if t < 0.5 { fast } else { (fast - (t - 0.5) / 0.08 * (fast - slow)).max(slow) }, 0.0];
        let left = [
            after_going(61, 33, 1.1, into(20.0, 20.0)),
            after_going(62, 33, 1.1, into(20.0, 14.5)),
            after_going(63, 33, 1.1, into(20.0, 2.0)),
            after_going(64, 16, 1.1, |t| [if t < 0.4 { 0.0 } else { (9.0 - (t - 0.4) * 8.0).max(0.0) }, 0.0]),
        ];
        println!("left after 1.1 s at 20 m/s {:.2}, 5.5 m/s less at once {:.2}, 18 m/s less {:.2}, hit as it stood {:.2}", left[0], left[1], left[2], left[3]);
        assert!(left[0] > 0.9 && (0.5..0.88).contains(&left[1]) && (0.05..0.45).contains(&left[2]) && (0.2..0.7).contains(&left[3]), "{left:?}");
    }

    /// One that comes flying is bare, as a car that comes driving; what is found only when it is close
    /// by was seen with its snow, and loses it from then on. Neither had it as it leans now.
    #[test]
    fn what_comes_on_its_way_was_level_when_its_snow_fell() {
        let sides = [[-1.2, -3.5, -0.8, 0.0], [1.2, 3.5, 1.4, 0.0]];
        let at = |x: f32| leans(0.0, 12.0, 25.0, [x, 0.0, 4.0]);
        let found = [(there(11, true, sides, at(0.0))[0], true), (there(12, false, sides, at(0.0))[0], false)];
        let mut all = Coats { lies: 1.0, fell: 0.4, ..Coats::default() };
        all.found(0, &found, 1000);
        all.round(0, [0.0; 3], 1100);
        std::thread::sleep(Duration::from_millis(100));
        (there(11, true, sides, at(2.0)), there(12, false, sides, at(2.0)));
        all.round(0, [0.0; 3], 1200);
        let [heli, boat] = found.map(|f| &all.all[&f.0]);
        assert!(heli.speed.is_some_and(|v| v[0] > FROM) && heli.drive.gone == 1.0 && heli.left == 0.0);
        assert!(boat.speed.is_some_and(|v| v[0] > FROM) && boat.drive.gone == 0.0 && boat.left == 1.0);
        assert!([heli, boat].iter().all(|c| c.drive.then.unwrap()[3..5] == [0.0; 2]));
    }

    /// One that came over the snow to where it was first seen has no more snow than fell since, also if that is known a
    /// moment later; one that stood there has all of it and keeps it, whatever is said of it once it drove. After a
    /// sleep all that stand have all of it.
    #[test]
    fn what_came_over_the_snow_has_what_fell_since() {
        use Since::{Came, Open, Stood};
        let sides = [[-0.9, -2.3, -0.5, 0.0], [0.9, 2.3, 1.0, 0.0]];
        let set = 0x7800_0000usize;
        for (n, says, fell, left) in [(21, [Came, Came], 0.0, 0.0), (22, [Open, Came], 0.0, 0.0), (23, [Open, Stood], 0.0, 1.0), (24, [Came, Came], 0.4, 0.4), (25, [Came, Came], 1.0, 1.0)] {
            super::super::super::there(set + 8, there(n, false, sides, leans(0.0, 0.0, 0.0, [n as f32, 0.0, 4.0]))[0]);
            let mut all = Coats { lies: 1.0, fell, ..Coats::default() };
            for (i, since) in says.into_iter().enumerate() {
                all.look(0, set, true, since, 1000 + i as u64 * 100);
            }
            assert_eq!(all.all[&set].left, left, "{n}");
            // It fell on it once: what is said again takes nothing.
            let c = all.all.get_mut(&set).unwrap();
            (c.drive.gone, c.drive.new, c.left) = (0.0, 0.0, 1.0);
            all.look(0, set, true, says[1], 1200);
            assert_eq!(all.all[&set].left, 1.0);
            all.all.get_mut(&set).unwrap().caught(0.0);
            all.night(1200);
            assert!(all.all[&set].left == 1.0 && all.all[&set].drive.gone == 0.0);
            all.look(0, set, true, says[1], 1300);
            assert_eq!(all.all[&set].left, 1.0);
        }
        // Not on one that drives.
        let mut all = Coats::default();
        all.all.insert(1, Coat { speed: Some([9.0, 0.0]), ..stands(1, [2.3, 0.9], [0.0; 6]) });
        all.all.get_mut(&1).unwrap().caught(0.2);
        all.night(1200);
        assert_eq!(all.all[&1].left, 0.2);
    }

    /// One that drives asks for another picture once the game has moved it on, and not before: at few frames
    /// a second it is looked at several times in between. A helicopter that goes by its shape never does, as
    /// each frame says where it is, be there others near it or not.
    #[test]
    fn a_picture_is_asked_for_once_it_moved() {
        let heli = [[-1.6, -6.9, -1.5, 0.0], [1.6, 5.4, 1.9, 0.0]];
        for (far, other, asks) in [(0.0, false, true), (FAR, false, false), (FAR, true, false)] {
            let mut all = Coats { lies: 1.0, tells: true, ..Coats::default() };
            all.all.insert(1, Coat { sides: heli, far, keeps: 1.0, speed: Some([8.0, 0.0]), ..stands(1, [6.15, 1.6], [0.0, 0.0, 0.0, 0.0, 0.0, 40.0]) });
            if other {
                all.all.insert(2, stands(2, [2.4, 1.0], [4.0, 9.0, 0.0, 0.0, 0.0, 38.0]));
            }
            all.all.values_mut().for_each(|c| (c.drive.gone, c.drive.ground) = (0.5, 0.0));
            // How far it has come, and how it is turned.
            let moves: Vec<bool> = [(0.2, 0.0), (0.2, 0.0), (0.2, 0.0), (0.4, 0.0), (0.4, 0.0), (0.4, 0.1), (0.4, 0.1)]
                .into_iter()
                .map(|(x, turn)| {
                    let at = |c: &Coat| Some(stood(&if c.entity == 1 { [x, 0.0, turn, 0.0, 0.0, 40.0] } else { [4.0, 9.0, 0.0, 0.0, 0.0, 38.0] }));
                    let cars = all.seen_by([0.0, 0.0, 44.0], false, 1.0, 1000, at);
                    assert_eq!((cars[0].who.entity, cars[0].lone()), (1, usize::from(!asks)));
                    // With another pattern on it, too, the picture says how that lies.
                    let mut more = cars[0];
                    more.record.ground = 0.1;
                    assert_eq!((more.lone(), Bared { keeps: 0.9, ..cars[0] }.lone()), (0, 0));
                    cars[0].moves()
                })
                .collect();
            assert_eq!(moves, [asks, false, false, asks, false, asks, false]);
        }
    }

    /// One far off is looked at no more often than the large picture needs it, and is taken to have gone on
    /// since; a near one is looked at each time.
    #[test]
    fn those_far_off_are_looked_at_less() {
        let mut all = Coats { lies: 1.0, ..Coats::default() };
        for (n, x) in [(1, 20.0), (2, NEAR + 1.0)] {
            all.all.insert(n, Coat { speed: Some([9.0, 0.0]), ..stands(n, [2.3, 0.9], [x, 0.0, 0.0, 0.0, 0.0, 0.0]) });
        }
        all.all.values_mut().for_each(|c| c.drive.gone = 0.5);
        let (looks, start) = (std::cell::Cell::new([0; 2]), Instant::now());
        let mut look = || {
            let there = |c: &Coat| {
                let mut n = looks.get();
                n[c.entity - 1] += 1;
                looks.set(n);
                Some(stood(&[c.at[0], 0.0, 0.0, 0.0, 0.0, 0.0]))
            };
            let cars = all.seen_by([0.0; 3], false, 1.0, 1000, there);
            assert_eq!(cars.iter().map(|c| c.who.entity).collect::<Vec<_>>(), [1, 2]);
            (looks.get(), cars[1].mid[0] - NEAR - 1.0)
        };
        assert_eq!(look(), ([1, 1], 0.0));
        std::thread::sleep(Duration::from_millis(20));
        let (looked, on) = look();
        // On a busy PC it may have taken longer.
        if start.elapsed() < Duration::from_millis(LOOK) {
            assert_eq!(looked, [2, 1]);
            assert!((0.18..9.0 * start.elapsed().as_secs_f32()).contains(&on), "{on}");
        }
        std::thread::sleep(Duration::from_millis(LOOK));
        assert_eq!(look().0[1], looked[1] + 1);
    }

    /// The nearest helicopter has a record, but no number in the blocks, however close it is to what is below
    /// it: those are of that, and a car keeps its own there. The pass is told its shape instead. Where the pass
    /// is told nothing it has none over a car either. What is no helicopter has one as any.
    #[test]
    fn a_helicopter_leaves_the_blocks_to_those_below() {
        let from = [-60.0, -60.0];
        let sides = [[-1.6, -6.9, -1.5, 0.0], [1.6, 5.4, 1.9, 0.0]];
        let run = |tells: bool, high: f32, far: f32| {
            let mut all = Coats { lies: 1.0, tells, ..Coats::default() };
            all.all.insert(1, Coat { sides, far, ..stands(1, [6.15, 1.6], [0.0, 0.0, 0.4, 0.3, 0.5, high]) });
            all.all.insert(2, stands(2, [2.4, 1.0], [1.0, 0.5, 2.0, 0.0, 0.0, 5.0]));
            all.all.values_mut().for_each(|c| c.drive.gone = 0.5);
            let there = |c: &Coat| c.drive.trail.back().map(|p| stood(&p.1));
            let cars = all.seen_by([0.0, 0.0, high + 4.0], false, 1.0, 1000, there);
            let packed = picture(&mut all, &cars, from, 1000);
            let mut far = vec![WHITE; packed.len()];
            put_far(&cars, &[], (0.0, 0.0), &mut far, from, super::super::NEAR_SIDE / 4, &mut Vec::new(), |_| false);
            let mut riders = Riders::default();
            riders.now(&cars);
            let pose = |w: &Who| all.all.values().find(|c| c.entity == w.entity).map(|c| c.drive.trail.back().unwrap().1);
            riders.close(1, pose);
            let told = riders.tell(Some(1), None, pose);
            let at = |p: [f32; 2]| ((from[1] + SPAN - p[1]) / (STEP * 4.0)) as usize * super::super::NEAR_SIDE / 4 + ((p[0] - from[0]) / (STEP * 4.0)) as usize;
            let number = |p: [f32; 2]| packed[at(p)] & 31;
            assert_eq!((cars[0].who.entity, unword(packed[1] as u16, 0.0, 1.0)), (1, unword(word(0.5, 0.0, 1.0), 0.0, 1.0)));
            assert_eq!(far[at([-3.0, -1.2])] & 31 == FULL, cars[0].above, "in the large picture");
            (number([1.0, 0.5]), number([-3.0, -1.2]), told[SENT * SAYS].sqrt(), told[SENT * SAYS + 1] < 1.7, (told[10] - high).abs() < 0.5)
        };
        for (high, others) in [(40.0, false), (14.0, true), (7.0, true)] {
            let (car, tail, reach, shaped, there) = run(true, high, FAR);
            assert!((car, tail, shaped, there) == (1, NOBODY, others, true) && (6.7..7.2).contains(&reach), "{car} {tail} {reach} {shaped}");
        }
        assert_eq!(run(false, 40.0, FAR), (1, NOBODY, 0.0, true, true));
        assert_eq!(run(true, 40.0, 0.0), (0, 0, 0.0, true, true));
        // The farthest corner of its box is within that, whichever way it leans.
        let c = Coat { sides, ..stands(1, [6.15, 1.6], [0.0; 6]) };
        let p = pose_of(&sides, &[[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0]], [0.0; 3]);
        let far = (0..8).map(|i| [0, 1, 2].map(|k| sides[i >> k & 1][k] - [p[0], p[1], 0.0][k])).map(|v| v[0].hypot(v[1]).hypot(v[2])).fold(0.0, f32::max);
        assert!(far < c.reach() && c.reach() < far + 0.5);
    }

    /// Whether the pass takes a place for the first one's, by what it is told.
    fn is_the_firsts(told: &[f32; TOLD], at: [f32; 3]) -> bool {
        let off = [at[0] - told[8], at[1] - told[9], at[2] - told[10]];
        let by = |a: &[f32]| a[0] * off[0] + a[1] * off[1] + a[2] * off[2];
        let s = &told[SENT * SAYS..];
        let [right, up, ahead] = [6, 9, 12].map(|i| by(&s[i..]));
        let from = if right.abs() >= s[1] { s[5] } else if ahead > s[2] { s[3] } else { s[4] };
        let inside = |b: &[f32]| b.chunks_exact(4).all(|r| (by(r) + r[3]).abs() <= 1.0);
        off.iter().map(|v| v * v).sum::<f32>() < s[0] && up > from && !s[SAYS..].chunks_exact(BOX).any(inside)
    }

    /// A helicopter low over cars, or on its skids with its tail over one: each has its own snow, all over.
    #[test]
    fn a_car_under_a_helicopter_is_not_taken_for_it() {
        // Its body, its boom, its tail plane and fins, its engine, its skids and its rotor; a car's roof, hood and trunk.
        let its = [[0.0, 1.2, 0.9], [0.8, 2.0, 0.2], [0.0, -2.5, 0.75], [0.0, -5.5, 0.7], [1.1, -5.0, 0.55], [-1.25, -5.0, 0.8], [0.0, -6.2, 1.7], [0.4, -0.5, 1.2], [1.1, 1.5, -1.4], [4.5, -3.0, 1.6], [-5.0, 0.0, 1.6]];
        let cars = [[0.0, -0.4, 0.95], [0.6, 0.2, 0.9], [-0.6, -0.9, 0.9], [0.5, 1.7, 0.42], [-0.7, 2.2, 0.4], [0.0, -2.0, 0.52], [0.9, 0.0, 0.3]];
        let sides = [[-1.6, -6.9, -1.5, 0.0], [1.6, 5.4, 1.9, 0.0]];
        let car = [[-1.0, -2.4, -0.55, 0.0], [1.0, 2.4, 1.0, 0.0]];
        let mut looked = 0;
        for (n, high) in [2.0f32, 2.4, 2.9, 4.0, 7.0].into_iter().enumerate() {
            for (nose, side) in [(0.0, 0.0), (-9.0, 5.0), (7.0, -8.0)] {
                if n == 0 && nose < 0.0 {
                    continue; // it would be in the car
                }
                for turn in [0.0f32, 0.7, 2.6] {
                    let mut all = Coats { lies: 1.0, tells: true, ..Coats::default() };
                    let heli = leans(turn, nose, side, [100.0, 50.0, high]);
                    // One under its tail, one across under that, one beside it, and one before it.
                    let to = |ahead: f32, right: f32, by: f32| {
                        let ((s, c), [x, y]) = (turn.sin_cos(), [100.0, 50.0]);
                        leans(turn + by, 0.0, 0.0, [x + c * ahead + s * right, y + s * ahead - c * right, 0.55])
                    };
                    let places = [to(-4.6, 0.3, 0.2), to(-4.4, 3.2, 1.4), to(1.0, 3.6, 0.0), to(8.5, 0.0, 1.5)];
                    let mut put = |n: usize, sides: Box3, far: f32, m: &([[f32; 4]; 3], [f32; 3])| {
                        let p = pose_of(&sides, &[m.0[0], m.0[1]], m.1);
                        let mut c = Coat { sides, far, ..stands(n, [2.4, 1.0], p) };
                        c.drive.gone = 0.5;
                        all.all.insert(n, c);
                    };
                    put(1, sides, FAR, &heli);
                    places.iter().enumerate().for_each(|(i, m)| put(2 + i, car, 0.0, m));
                    let there = |c: &Coat| c.drive.trail.back().map(|p| stood(&p.1));
                    // The camera is nearer to the car than to the helicopter.
                    let (s, c) = turn.sin_cos();
                    let cars_seen = all.seen_by([100.0 - c * 8.0, 50.0 - s * 8.0, 3.5], false, 1.0, 1000, there);
                    assert_eq!((cars_seen[0].who.entity, cars_seen[0].shape.others), (1, true));
                    let mut riders = Riders::default();
                    riders.now(&cars_seen);
                    let pose = |w: &Who| all.all.values().find(|c| c.entity == w.entity).map(|c| c.drive.trail.back().unwrap().1);
                    riders.close(1, pose);
                    let told = riders.tell(Some(1), None, pose);
                    let world = |m: &([[f32; 4]; 3], [f32; 3]), at: [f32; 3]| [0, 1, 2].map(|i| m.1[i] + (0..3).map(|k| m.0[k][i] * at[k]).sum::<f32>());
                    for at in its {
                        looked += 1;
                        assert!(is_the_firsts(&told, world(&heli, at)), "its {at:?}, {high} m, {nose} {side}, {turn}");
                    }
                    for (i, m) in places.iter().enumerate() {
                        for at in cars {
                            looked += 1;
                            assert!(!is_the_firsts(&told, world(m, at)), "car {i} {at:?}, {high} m, {nose} {side}, {turn}");
                        }
                    }
                }
            }
        }
        assert!(looked > 1500, "{looked}");
    }

    /// Under a low helicopter the snow of all that stands there gets thinner, smoothly, down to a thin layer; no more
    /// comes back before snow falls, and what is beside it, on a bridge over it or is itself keeps all.
    #[test]
    fn its_wind_leaves_a_thin_layer_on_cars() {
        let mut all = Coats { lies: 1.0, ..Coats::default() };
        let put = |all: &mut Coats, n: usize, x: f32, high: f32| _ = all.all.insert(n, stands(n, [2.4, 1.0], [x, 0.0, 1.0, 0.0, 0.0, high]));
        for (n, x, high) in [(1, 0.0, 4.0), (2, 3.0, 0.6), (3, 9.0, 0.6), (4, 30.0, 0.6), (5, -3.0, 8.0), (6, -3.0, 0.6)] {
            put(&mut all, n, x, high);
        }
        all.all.get_mut(&6).unwrap().drive.gone = 0.3;
        let there = |c: &Coat| c.drive.trail.back().map(|p| stood(&p.1));
        all.all.values_mut().for_each(|c| c.speed = Some([0.0; 2]));
        let left = |all: &Coats| [1, 2, 3, 4, 5, 6].map(|n| (1.0 - all.all[&n].drive.gone).max(all.all[&n].drive.new));
        let mut was = left(&all);
        assert_eq!(was, [1.0, 1.0, 1.0, 1.0, 1.0, 0.7]);
        for i in 0..400u64 {
            all.blown(&Gust { by: 1, mid: [0.0; 2], z: 0.0, wind: 1.0, passed: 0.025, now: 1000 + i * 25 });
            let now = left(&all);
            assert!((0..6).all(|k| now[k] <= was[k] && was[k] - now[k] < 0.01), "{now:?}");
            was = now;
        }
        assert!(was[0] == 1.0 && was[1] == BLOWN && (BLOWN + 0.05..0.95).contains(&was[2]) && was[3] == 1.0 && was[4] == 1.0 && was[5] == BLOWN, "{was:?}");
        // It says so in the pictures, and it stays so.
        let cars = all.seen_by([0.0, 0.0, 5.0], false, 1.0, 1000, there);
        assert_eq!(cars.iter().map(|c| c.who.entity).collect::<std::collections::BTreeSet<_>>(), [2, 3, 6].into());
        std::thread::sleep(Duration::from_millis(30));
        all.seen_by([0.0, 0.0, 5.0], false, 1.0, 1000, there);
        assert_eq!(left(&all), was);
        // New snow covers it again, and then it is as all others.
        let d = &mut all.all.get_mut(&2).unwrap().drive;
        (0..10_000).for_each(|_| _ = d.after(0.0, 0.1, true, 1.0, false));
        assert!(d.gone == 0.0 && !d.own());
    }

    /// An explosion that melts the ground leaves no snow on what stands there, but all on what is farther off or on a
    /// bridge over it. A fire on the ground takes none.
    #[test]
    fn no_snow_is_left_on_what_blows_up() {
        let mut all = Coats { lies: 1.0, ..Coats::default() };
        for (n, x, high) in [(1, 0.0, 0.6), (2, 3.0, 0.6), (3, 12.0, 0.6), (4, 0.5, 7.0)] {
            all.all.insert(n, stands(n, [2.3, 0.9], [x, 0.0, 1.6, 0.0, 0.0, high]));
        }
        let melted = |half: f32| Line { a: [0.0; 2], b: [0.0; 2], at: 1000, half, z: [0; 2], whose: Whose::Nobody, pressed: false, pass: 0, tread: [0; 2] };
        let left = |all: &Coats| [1, 2, 3, 4].map(|n| all.all[&n].left);
        all.burnt(&[melted(2.0)]);
        assert_eq!(left(&all), [1.0; 4]);
        all.burnt(&[melted(-2.6)]);
        assert_eq!(left(&all), [0.0, 0.0, 1.0, 1.0]);
        seen(&mut all, [0.0; 2], 1100);
        assert_eq!(left(&all), [0.0, 0.0, 1.0, 1.0]);
    }

    /// From the air the cars far below are not taken for the nearest, though they are right under the
    /// camera: the helicopter is one of those told for each frame.
    #[test]
    fn from_the_air_the_helicopter_is_the_nearest() {
        let mut all = Coats { lies: 1.0, ..Coats::default() };
        for i in 0..7 {
            let high = if i == 6 { 60.0 } else { 5.0 };
            all.all.insert(i, stands(i, [2.4, 1.0], [if i == 6 { 12.0 } else { i as f32 }, 0.0, 0.0, 0.0, 0.0, high]));
            all.all.get_mut(&i).unwrap().drive.gone = 0.5;
        }
        let there = |c: &Coat| c.drive.trail.back().map(|p| stood(&p.1));
        let first = |all: &mut Coats, cam: [f32; 3]| all.seen_by(cam, false, 1.0, 1000, there)[0].who.entity;
        assert_eq!((first(&mut all, [0.0, 0.0, 64.0]), first(&mut all, [0.0, 0.0, 8.0])), (6, 0));
    }

    /// Pictures of a helicopter on skids that stood in the snow and flies, leaning each way, as they are
    /// handed over and told. To be run through the pass' program.
    #[test]
    #[ignore = "writes pictures"]
    fn leaning_to_look_at() {
        use super::super::{Found, NEAR_SIDE, tile_words};
        use std::io::Write;
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        let mut told = std::fs::File::create(format!("{dir}/frames.txt")).unwrap();
        let sides = [[-1.6, -6.9, -1.5, 0.0], [1.6, 5.4, 1.9, 0.0]];
        let mut all = Coats { lies: 1.0, ..Coats::default() };
        all.all.insert(1, Coat { sides, far: FAR, ..stands(1, [6.15, 1.6], [0.0; 6]) });
        all.all.get_mut(&1).unwrap().drive = drive();
        let all_ways = [(0.0, 0, 0), (0.0, 0, 0), (0.0, -40, 0), (0.0, 0, -40), (0.0, 0, 40), (0.0, 40, 0), (0.0, -25, -55), (0.35, 0, 0), (0.35, -25, -55)];
        // By its number, then by its shape.
        for (n, (gone, nose, side)) in all_ways.into_iter().chain(all_ways[2..].iter().copied()).enumerate() {
            all.tells = n >= all_ways.len();
            // It stands first.
            let at = if n == 0 { [1500.0, -900.0, 3.0] } else { [1530.0, -860.0, 60.0] };
            let (m, p) = leans(if n == 0 { 0.6 } else { 2.2 }, nose as f32, side as f32, at);
            let m = [m[0], m[1]];
            let c = all.all.get_mut(&1).unwrap();
            c.drive.seen(Instant::now(), pose_of(&sides, &m, p), c.keeps > 0.0);
            c.drive.trail.clear(); // each by itself
            c.drive.gone = gone;
            let cars = all.seen_by([p[0], p[1], p[2] + 4.0], false, 1.0, 1000, |_| Some((m, p)));
            assert_eq!(cars.len(), usize::from(n != 0));
            let mut sheet = None;
            Sheet::lay(&mut sheet, [p[0] - 2.0, p[1] + 1.0], NEAR_SIDE, 0.0, 1000, &Found::default());
            let sheet = sheet.unwrap();
            let mut packed = sheet.packed.clone();
            put_all(&cars, &[], (-0.03, 0.05), &mut packed, sheet.from, NEAR_SIDE / 4, &mut Vec::new());
            let mut riders = Riders::default();
            riders.now(&cars);
            let pose = pose_of(&sides, &m, p);
            riders.close(0, |_| Some(pose));
            let mut w = tile_words(sheet.from, 0.02).to_vec();
            w[11] |= 1 << 31;
            w.extend(riders.tell(Some(0), None, |_| Some(pose)).map(f32::to_bits));
            std::fs::write(format!("{dir}/lean{n}.bc1"), packed.iter().flat_map(|b| b.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
            writeln!(told, "{n} lean{n} {gone} {nose} {side} {} {} {}", p.map(|v| v.to_string()).join(" "), m.iter().flat_map(|r| &r[..3]).map(f32::to_string).collect::<Vec<_>>().join(" "), w.iter().map(u32::to_string).collect::<Vec<_>>().join(" ")).unwrap();
        }
    }

    /// A helicopter that flew and is low over a parked car with all its snow, each with the picture and the
    /// constants: by its number, as it was, and by its shape. To be run through the pass' program.
    #[test]
    #[ignore = "writes pictures"]
    fn over_a_car_to_look_at() {
        use super::super::{Found, NEAR_SIDE, tile_words};
        use std::io::Write;
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        let mut told = std::fs::File::create(format!("{dir}/over.txt")).unwrap();
        let sides = [[-1.6, -6.9, -1.5, 0.0], [1.6, 5.4, 1.9, 0.0]];
        let car = [[-1.0, -2.4, -0.55, 0.0], [1.0, 2.4, 1.0, 0.0]];
        // Where it is over the car's middle (so far ahead of that, to its left and up), how it is turned to it, and leans;
        // how much the wind left on the car.
        let all_ways = [([-2.2, 3.4, 3.1], 2.3f32, -4.0, 3.0, 1.0f32), ([-0.8, 3.9, 2.8], 1.9, 3.0, -3.0, 1.0), ([-2.2, 3.4, 3.1], 2.3, -4.0, 3.0, 0.75), ([-2.2, 3.4, 3.1], 2.3, -4.0, 3.0, BLOWN)];
        for (n, (off, turn, nose, side, left)) in all_ways.into_iter().enumerate() {
            let (at, by) = ([1530.0, -860.0, 0.55], 0.5f32);
            let (s, c) = by.sin_cos();
            let parked = leans(by, 0.0, 0.0, at);
            let heli = leans(by + turn, nose, side, [at[0] + c * off[0] - s * off[1], at[1] + s * off[0] + c * off[1], off[2]]);
            for shaped in [false, true] {
                let mut all = Coats { lies: 1.0, tells: true, ..Coats::default() };
                for (id, sides, far, m) in [(1, sides, FAR, &heli), (2, car, 0.0, &parked)] {
                    let mut c = Coat { sides, far, keeps: 1.0, ..stands(id, [2.4, 1.0], pose_of(&sides, &[m.0[0], m.0[1]], m.1)) };
                    (c.drive.gone, c.drive.ground) = if id == 1 { (0.75, 0.0) } else { (0.0, 1.0) };
                    if id == 2 && left < 1.0 {
                        (c.drive.gone, c.drive.new) = (1.0, left);
                    }
                    all.all.insert(id, c);
                }
                let there = |c: &Coat| Some(if c.entity == 1 { ([heli.0[0], heli.0[1]], heli.1) } else { ([parked.0[0], parked.0[1]], parked.1) });
                let mut cars = all.seen_by([at[0], at[1], 8.0], false, 1.0, 1000, there);
                if !shaped {
                    cars.iter_mut().for_each(|c| (c.above, c.shape) = (false, Shape::default()));
                }
                let mut sheet = None;
                Sheet::lay(&mut sheet, [at[0], at[1]], NEAR_SIDE, 0.0, 1000, &Found::default());
                let sheet = sheet.unwrap();
                let mut packed = sheet.packed.clone();
                put_all(&cars, &[], (-0.03, 0.05), &mut packed, sheet.from, NEAR_SIDE / 4, &mut Vec::new());
                let mut riders = Riders::default();
                riders.now(&cars);
                let pose = |w: &Who| all.all.values().find(|c| c.entity == w.entity).and_then(|c| there(c).map(|(m, at)| pose_of(&w.sides, &m, at)));
                riders.close(0, pose);
                let mut w = tile_words(sheet.from, 0.02).to_vec();
                w[11] |= 1 << 31;
                w.extend(riders.tell(Some(0), None, pose).map(f32::to_bits));
                let name = format!("over{n}{}", if shaped { "b" } else { "a" });
                std::fs::write(format!("{dir}/{name}.bc1"), packed.iter().flat_map(|b| b.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
                let place = |m: &([[f32; 4]; 3], [f32; 3])| m.1.iter().chain(&m.0[0][..3]).chain(&m.0[1][..3]).map(f32::to_string).collect::<Vec<_>>().join(" ");
                writeln!(told, "{name} {} {} {}", place(&parked), place(&heli), w.iter().map(u32::to_string).collect::<Vec<_>>().join(" ")).unwrap();
            }
        }
    }

    /// One of the nearest keeps the pattern it set off with; farther off it is any place's.
    #[test]
    fn the_nearest_keep_their_pattern() {
        let mut d = drive();
        let at = |x: f32| [x, 5.0, 0.0, 0.0, 0.0, 1.0];
        let t0 = Instant::now();
        d.seen(t0, at(10.0), true);
        for i in 1..200u64 {
            d.after(5.0, 0.1, false, 1.0, true);
            d.seen(t0 + Duration::from_millis(i * 100), at(10.0 + i as f32 * 0.5), true);
        }
        assert!(d.then == Some(at(10.0)) && d.ground == 0.0 && d.own());
        d.after(0.0, 0.1, false, 1.0, false);
        d.seen(t0 + Duration::from_millis(20_000), at(110.0), false);
        assert!(d.then == Some(at(110.0)));
        d.after(0.0, 6.0, false, 1.0, false);
        assert!(d.ground > 0.09 && d.then == Some(at(110.0)));
    }

    /// Frames of a car that sets off, drives and is stopped again, with the pictures and the
    /// constants each is drawn with: the looks, the pictures and the frames each come in their
    /// own time, unevenly. To be run through the pass' program.
    #[test]
    #[ignore = "writes pictures"]
    fn frames_to_look_at() {
        use super::super::{Found, NEAR_SIDE, Sheet, tile_words};
        use std::io::Write;
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        let mut told = std::fs::File::create(format!("{dir}/frames.txt")).unwrap();
        let mut n = 1u32;
        let mut chance = move || {
            n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (n >> 8) as f32 / 16_777_216.0
        };
        let env = |name: &str, or: f32| std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(or);
        let (top, lies, long) = (env("SPEED", 14.0), env("LIES", 1.0), env("LONG", 30.0));
        let want = |t: f32| {
            let stills = [0.5, 1.2, 1.5, 1.8, 2.2, 3.0, 4.0, 6.0, 8.0, 11.0, 14.0, 17.0, 20.0, 24.0, 28.0, 60.0, 120.0, 200.0];
            let runs = [1.0, 1.9, 2.6, 5.0, 10.0, 16.0];
            stills.iter().any(|s| (*s..*s + 0.017).contains(&t)) || runs.iter().any(|s| (*s..*s + 0.3).contains(&t))
        };
        // The car's place in the game's time: it stands, sets off, bends and rolls on.
        let rough = env("ROUGH", 0.0);
        let mut riders = Riders::default();
        let (mut at, mut turn, mut speed) = ([1500.0f32, -900.0, 3.0], 0.6f32, 0.0f32);
        let sides = [[-0.95, -2.3, -0.5, 0.0], [0.95, 2.3, 1.0, 0.0]];
        let start = Instant::now();
        let when = |ms: f32| start + Duration::from_micros((ms * 1000.0) as u64);
        let mut c = Coat { entity: 0, id: 0x2_2345, sides, at: [at[0], at[1]], looked: 0, speed: None, over: 0.0, left: 1.0, asks: 0, whole: false, far: 0.0, keeps: env("KEEPS", 1.0), alone: false, going: false, drive: drive(), prints: Vec::new(), tile: Default::default() };
        let mut frame = 0usize;
        let mut memory = ([[0.0f32; 4]; 2], at, [0.0f32; 3]);
        let (mut next_frame, mut next_look, mut last_dt) = (0.0f32, 3.0f32, 16.6f32);
        let (mut bind, mut hand): (Option<(f32, _)>, Option<(f32, Vec<u64>, [f32; 2], Instant, Vec<Bared>)>) = (None, None);
        let (mut shown, mut last_hand, mut last_spoken, mut pictures) = (None, -100.0f32, (0.0f32, [0.0f32; 2]), 0);
        let mut sheet: Option<Sheet> = None;
        let stops = long * 1000.0;
        let mut ms = 0.0f32;
        while ms < stops {
            ms += 0.5;
            if ms >= next_frame {
                // The game's step: as long as the last frame took.
                let dt = last_dt / 1000.0;
                last_dt = 14.0 + chance() * 5.0 + if chance() > 0.96 { 12.0 } else { 0.0 };
                let t = ms / 1000.0;
                next_frame = ms + last_dt;
                let brakes = t > 28.5;
                let push = if t < 1.0 { 0.0 } else if brakes { -6.0 } else { 3.0 };
                speed = (speed + push * dt).clamp(0.0, top);
                turn += dt * speed.min(8.0) / 8.0 * (0.35 + rough) * (t * (0.9 + rough)).sin();
                let (pitch, roll) = ((t * 7.0).sin() * 0.012 * (speed / 5.0).min(1.0) + push * 0.004, (t * 0.9).sin() * 0.02 * (speed / 8.0).min(1.0));
                let (pitch, roll) = (pitch + rough * 0.03 * (t * 19.0).sin() * (speed / 5.0).min(1.0), roll + rough * 0.02 * (t * 15.0).sin() * (speed / 5.0).min(1.0));
                (at[0], at[1]) = (at[0] + turn.cos() * speed * dt, at[1] + turn.sin() * speed * dt);
                let ahead = [turn.cos() * pitch.cos(), turn.sin() * pitch.cos(), pitch.sin(), 0.0];
                let right = [turn.sin(), -turn.cos(), roll, 0.0];
                let before = memory;
                memory = ([right, ahead], at, [turn, pitch, roll]);
                frame ^= 1;
                // As it is where the frame is closed; or, to see what that would do, as one before it.
                let as_seen = match env("OFF", 0.0) as i32 {
                    0 => memory,
                    1 => before,
                    _ => if chance() < 0.5 { memory } else { before },
                };
                riders.close(frame, |_| Some(pose_of(&sides, &as_seen.0, as_seen.1)));
                bind = Some((ms + 7.0 + chance() * 3.0, memory));
            }
            if hand.as_ref().is_some_and(|h| ms >= h.0) {
                shown = hand.take();
                riders.now(&shown.as_ref().unwrap().4);
                pictures += 1;
            }
            if ms >= next_look {
                next_look = ms + 5.0 + chance() * 4.0;
                let now = when(ms);
                let (m, p) = (memory.0, memory.1);
                let pose = pose_of(&sides, &m, p);
                let mid = [pose[0], pose[1]];
                c.drive.seen(now, pose, c.keeps > 0.0);
                if ms - last_spoken.0 >= 90.0 {
                    let took = (ms - last_spoken.0) / 1000.0;
                    c.speed = Some([0, 1].map(|i| (mid[i] - last_spoken.1[i]) / took)).filter(|_| last_spoken.0 > 0.0);
                    last_spoken = (ms, mid);
                }
                let v = c.speed.unwrap_or_default();
                c.left = c.drive.after(v[0].hypot(v[1]), (next_look - ms) / 1000.0, true, lies, c.keeps > 0.0);
                if hand.is_none() && ms - last_hand >= 14.0 {
                    last_hand = ms;
                    Sheet::lay(&mut sheet, [p[0], p[1]], NEAR_SIDE, 0.0, 1000, &Found::default());
                    let s = sheet.as_mut().unwrap();
                    let mut packed = s.packed.clone();
                    let mut cars = Vec::new();
                    if c.drive.own() {
                        let b = c.shown(&m, p, now);
                        cars.push(b);
                        put_all(&[b], &[], (-0.03, 0.06), &mut packed, s.from, NEAR_SIDE / 4, &mut Vec::new());
                    }
                    // Now and then the picture is late.
                    let late = if rough > 0.0 && chance() > 0.9 { 50.0 } else { 0.0 };
                    hand = Some((ms + 1.5 + chance() * 9.0 + late, packed, s.from, now, cars));
                }
            }
            if bind.as_ref().is_some_and(|b| ms >= b.0) {
                let (_, seen) = bind.take().unwrap();
                let rode = riders.tell(Some(frame), None, |_| Some(pose_of(&sides, &seen.0, seen.1)));
                if let Some((_, packed, from, made, _)) = &shown && want(ms / 1000.0) {
                    let mut w = tile_words(*from, when(ms).duration_since(*made).as_secs_f32()).to_vec();
                    match env("OLD", 0.0) as i32 {
                        0 => {
                            w[11] |= 1 << 31;
                            w.extend(rode.map(f32::to_bits));
                        }
                        // Not told: whatever is there.
                        _ => w.extend(rode.map(|_| (chance() * 6.0 - 3.0).to_bits())),
                    }
                    let name = format!("near_{pictures:05}");
                    let all: Vec<u8> = packed.iter().flat_map(|b| b.to_le_bytes()).collect();
                    std::fs::write(format!("{dir}/{name}.bc1"), all).unwrap();
                    writeln!(told, "{ms} {name} {speed} {} {} {} {} {} {} {} {} {} {} {}", c.drive.gone, c.drive.new, c.drive.ground, seen.1[0], seen.1[1], seen.1[2], seen.2[0], seen.2[1], seen.2[2], lies, w.iter().map(u32::to_string).collect::<Vec<_>>().join(" ")).unwrap();
                }
            }
        }
    }

    /// A car that is known, so large, where it is and as it faces and leans.
    fn stands(entity: usize, half: [f32; 2], pose: Pose) -> Coat {
        let sides = [[-half[1], -half[0], -0.5, 0.0], [half[1], half[0], 1.0, 0.0]];
        let mut c = Coat { entity, id: 0x2_0000 + entity as u32, sides, at: [pose[0], pose[1]], looked: 1000, speed: Some([0.0; 2]), over: 0.0, left: 1.0, asks: 0, whole: false, far: 0.0, keeps: 0.0, alone: false, going: false, drive: drive(), prints: Vec::new(), tile: Default::default() };
        c.drive.seen(Instant::now(), pose, false);
        c
    }

    /// The matrix and the place of a car like that.
    fn stood(p: &Pose) -> ([[f32; 4]; 2], [f32; 3]) {
        let [right, ahead, _] = axes(p).map(|v| [v[0], v[1], v[2], 0.0]);
        ([right, ahead], [p[0], p[1], p[5]])
    }

    /// The place in the world of one so far ahead, to the left and up on a car.
    fn world(p: &Pose, at: [f32; 3]) -> [f32; 3] {
        let a = axes(p);
        [0, 1, 2].map(|i| [p[0], p[1], p[5]][i] - a[0][i] * at[1] + a[1][i] * at[0] + a[2][i] * at[2])
    }

    fn print(foot: [f32; 3], d: [f32; 2], now: u64) -> Line {
        super::super::feet::print_at(foot, d, [-0.03, 0.11], 0.0, now, Whose::Others)
    }

    fn foot(p: &Pose, at: [f32; 3], now: u64) -> Line {
        print(world(p, at), [p[2].cos(), p[2].sin()], now)
    }

    /// All that are to have a record, as they stand.
    fn seen(all: &mut Coats, cam: [f32; 2], now: u64) -> Vec<Bared> {
        let there = |c: &Coat| c.drive.trail.back().map(|p| stood(&p.1));
        all.seen_by([cam[0], cam[1], 5.0], false, 1.0, now, there)
    }

    /// The small picture with them, before all is taken out again, as white as it was.
    fn picture(all: &mut Coats, cars: &[Bared], from: [f32; 2], now: u64) -> Vec<u64> {
        let blocks = super::super::NEAR_SIDE / 4;
        let mut packed = vec![0xFFFF_FFFFu64; blocks * blocks];
        let mut was = Vec::new();
        put_all(cars, &[], (-0.03, 0.05), &mut packed, from, blocks, &mut was);
        all.put_prints(cars, now, &mut packed, blocks, false, &mut was);
        let out = packed.clone();
        was.into_iter().rev().for_each(|(i, p)| packed[i] = p);
        assert!(packed.iter().all(|p| *p == 0xFFFF_FFFF));
        out
    }

    /// The red of a point of a picture (0 to 1), as a card reads it.
    fn red(packed: &[u64], x: usize, y: usize) -> f32 {
        let b = packed[y / 4 * (super::super::NEAR_SIDE / 4) + x / 4];
        let (p, q) = ((b >> 11 & 31) as f32 / 31.0, (b >> 27 & 31) as f32 / 31.0);
        [p, q, (2.0 * p + q) / 3.0, (p + 2.0 * q) / 3.0][(b >> (32 + (y % 4 * 4 + x % 4) * 2) & 3) as usize]
    }

    /// How much of the snow the pass leaves at a place of the car with this number, that is there
    /// by now, by what the picture says of it.
    fn left_at(packed: &[u64], n: usize, p: &Pose, at: [f32; 3]) -> f32 {
        let block = packed[n * BLOCKS];
        let second = (block >> 16) as u16;
        let (tile, apart) = (usize::from(second >> 11), f32::from(second & 31) * PART);
        if tile == 0 {
            return 1.0;
        }
        let high = unword((packed[n * BLOCKS + 7] >> 16) as u16, HEIGHTS[0], HEIGHTS[1]);
        assert!((high - p[5]).abs() < 0.011);
        let [ahead, left, _] = on_it(p, at);
        let (u, v) = ((ahead / apart + 31.5).clamp(0.0, 62.999), (-left / apart + 11.5).clamp(0.0, 22.999));
        let (x, y) = (((tile % 4) * 64 + 896 + u as usize) % 1024, tile / 4 * 32 + 4 + v as usize);
        let across = |y: usize| red(packed, x, y) * (1.0 - u.fract()) + red(packed, x + 1, y) * u.fract();
        let red = across(y) * (1.0 - v.fract()) + across(y + 1) * v.fract();
        ((red - 0.3) * 1.25).max(((red - 0.5) * 4.0).clamp(0.0, 1.0))
    }

    /// A foot set down on a car that is turned and leans takes most of its snow there and nowhere else,
    /// and it still does once the car has gone and turned. A thin layer stays, uneven.
    #[test]
    fn a_print_stays_where_it_is_on_its_car() {
        for (i, half) in [[2.3, 0.95], [2.95, 1.05], [6.0, 1.28], [1.6, 0.8]].into_iter().enumerate() {
            let p = [-5040.0 + i as f32, 3020.0, 2.1 + i as f32 * 1.7, 0.1, -0.06, 31.0];
            let mut all = Coats { lies: 1.0, ..Coats::default() };
            all.all.insert(1, stands(5, half, p));
            assert!(seen(&mut all, [p[0], p[1]], 1000).is_empty()); // it needs no record
            let feet = [[half[0] - 0.4, 0.3, 0.4], [0.2, -0.35, 0.9], [-half[0] + 0.5, half[1] - 0.25, 0.6]];
            assert!(feet.iter().all(|f| all.takes(&foot(&p, *f, 1000))));
            let went = [p[0] + 3.0, p[1] - 4.0, p[2] + 1.57, 0.0, 0.02, 33.0];
            for at in [p, went] {
                all.all.get_mut(&1).unwrap().drive.trail.back_mut().unwrap().1 = at;
                let cars = seen(&mut all, [at[0], at[1]], 1000);
                let packed = picture(&mut all, &cars, [at[0] - 57.0, at[1] - 66.0], 1000);
                assert!(cars.len() == 1 && cars[0].own == (at != p) && cars[0].record.gone == 0.0 && cars[0].blue == if at == p { FULL } else { FULL - 1 });
                // The middle of a print is 4 cm before the ankle.
                let of = |f: [f32; 3], by: [f32; 2]| left_at(&packed, 0, &at, world(&at, [f[0] + 0.04 + by[0], f[1] + by[1], f[2]]));
                for f in feet {
                    let wide = 0.17 + cars[0].record.apart as f32 * PART;
                    assert!((0.2..0.38).contains(&of(f, [0.0; 2])), "{i} {f:?}: {}", of(f, [0.0; 2]));
                    assert!([[wide + 0.04, 0.0], [-wide - 0.04, 0.0], [0.0, wide], [0.0, -wide]].iter().all(|by| of(f, *by) > 0.98), "{i} {f:?}");
                }
                let bare = (0..4000).filter(|i| of([(i % 80) as f32 * 0.1 - 4.0, (i / 80) as f32 * 0.05 - 1.25, 0.5], [0.0; 2]) < 0.5).count();
                assert!((8..80).contains(&bare), "{bare}");
                // The next one's tile and what is beyond this one do not show.
                assert_eq!([of([40.0, 0.0, 0.5], [0.0; 2]), of([0.0, 9.0, 0.5], [0.0; 2]), of([-40.0, -9.0, 0.5], [0.0; 2])], [1.0; 3]);
            }
        }
    }

    /// The line a shoe or a hand (`kind`) leaves there on a car, pointing so far to the left of the way that faces: at each place another shoe, or a hand that lies
    /// another way.
    fn step(p: &Pose, at: [f32; 3], turn: f32, kind: u16, now: u64) -> Line {
        let d = [turn.cos(), turn.sin()].map(|v| v * if kind & HAND != 0 { 0.095 } else { 0.07 });
        let [a, b] = [-1.0, 1.0].map(|by: f32| world(p, [at[0] + d[0] * by, at[1] + d[1] * by, at[2]]));
        let of = (at[0] * 50.0).round() as i64;
        let (pass, shoe) = if kind & HAND != 0 { (u64::from(soles::Pose::at([at[0], at[1]]).0), 0) } else { (0, shoe(of.rem_euclid(4) as u16, of.div_euclid(4).rem_euclid(8) as u16)) };
        Line { pass, tread: [kind, shoe], a: [a[0], a[1]], b: [b[0], b[1]], z: [a[2], b[2]].map(super::super::high), ..print(a, [1.0, 0.0], now) }
    }

    /// The small picture with a colour for each point, with these in it, and what is noted to take that out again.
    fn sheet(all: &mut Coats, cars: &[Bared], mid: [f32; 2], now: u64) -> (Sheet, Vec<(usize, u64)>) {
        use super::super::NEAR_SIDE;
        let (mut s, mut was) = (Sheet::new(mid, NEAR_SIDE, 0.0, 15_000, now), Vec::new());
        put_all(cars, &[], (-0.03, 0.05), &mut s.packed, s.from, NEAR_SIDE / 4, &mut was);
        all.put_prints(cars, now, &mut s.packed, NEAR_SIDE / 4, true, &mut was);
        s.put(&was);
        all.say_prints(cars, &mut s.fine, NEAR_SIDE);
        (s, was)
    }

    /// What its points are apart on the car with this number, and the prints that the pass finds in its tile for a
    /// place so far ahead and to the left there.
    fn said(fine: &[u16], n: usize, at: [f32; 2]) -> (f32, Vec<Mark>) {
        let second = fine[n * BLOCKS * 4 + 1];
        let (tile, apart) = (usize::from(second >> 11), f32::from(second & 31) * PART);
        let (u, v) = ((at[0] / apart + 31.5).clamp(0.0, 62.999), (-at[1] / apart + 11.5).clamp(0.0, 22.999));
        let (x, y) = ((u + 0.5) as usize, (v + 0.5) as usize);
        let point = |x: usize, y: usize| fine[(tile / 4 * 32 + 4 + y) * super::super::NEAR_SIDE + (tile % 4 * 64 + 896) % 1024 + x];
        let name = point(x + usize::from(x % 4 == 0 && y % 4 == 0), y);
        let (first, more) = (usize::from(name >> 5 & 63), usize::from(name & 31));
        let one = |n: usize| Mark::read([24, 25, 26, 27].map(|row| point(n, row)), [64.0 * apart, 24.0 * apart]);
        (apart, [first, first + more - 16][..if first == 0 { 0 } else { 1 + usize::from(more != 16) }].iter().map(|n| one(*n)).collect())
    }

    /// Places all over a car so long and wide (half), 2 cm apart.
    fn over(half: [f32; 2]) -> impl Iterator<Item = [f32; 2]> {
        let [long, wide] = half.map(|v| (v * 100.0) as usize);
        (0..long * wide).map(move |i| [(i % long) as f32 * 0.02 - half[0], (i / long) as f32 * 0.02 - half[1]])
    }

    /// The prints of shoes and hands on a car are said where they are and as they lie, however large it is and
    /// wherever it goes and turns: at each place in one and close about it the pass finds its words. The tile's cover
    /// has nothing of them, which would be a blur, but in blocks it has; and all is as it was once that is taken out.
    #[test]
    fn shoes_and_hands_on_a_car_are_said_where_they_are() {
        for (i, half) in [[2.3, 0.95], [2.95, 1.05], [6.0, 1.28], [1.6, 0.8]].into_iter().enumerate() {
            let p = [-5040.0 + i as f32, 3020.0, 2.1 + i as f32 * 1.7, 0.1, -0.06, 31.0];
            let mut all = Coats { lies: 1.0, ..Coats::default() };
            all.all.insert(1, stands(5, half, p));
            let side = half[1] - 0.3;
            let steps = [([half[0] - 0.5, 0.3, 0.4], 0.4, SOLE), ([0.25, -0.3, 0.9], -1.9, SOLE | RIGHT), ([-0.2, side, 0.9], -1.4, HAND), ([-0.6, side, 0.9], -1.7, HAND | RIGHT), ([0.5 - half[0], -side, 0.6], 3.0, SOLE | RIGHT)];
            assert!(steps.iter().all(|s| all.takes(&step(&p, s.0, s.1, s.2, 1000))));
            let own: Vec<Mark> = all.all[&1].prints.iter().filter_map(|l| Mark::of(l, 0.0)).collect();
            assert!(own.len() == 5 && own.iter().zip(&steps).all(|(m, s)| (m.mid[0] - s.0[0]).hypot(m.mid[1] - s.0[1]) < 0.02));
            for at in [p, [p[0] + 3.0, p[1] - 4.0, p[2] + 1.57, 0.0, 0.02, 33.0]] {
                all.all.get_mut(&1).unwrap().drive.trail.back_mut().unwrap().1 = at;
                let cars = seen(&mut all, [at[0], at[1]], 1000);
                let (mut s, was) = sheet(&mut all, &cars, [at[0], at[1]], 1000);
                let mut there = [0; 2];
                for q in over(half) {
                    let (apart, found) = said(&s.fine, 0, q);
                    // Its place is told in 512 steps, its turn in 64: it is there as it is so close by. (Farther in that does not matter.)
                    let to = 0.008 + apart * 64.0 / 1024.0;
                    let at = |m: &[Mark], q: [f32; 2]| m.iter().map(|m| m.inside(q).min(0.024)).fold(-1.0, f32::max);
                    let (is, says) = (at(&own, q), at(&found, q));
                    let round = (0..if is > -0.05 { 48 } else { 0 }).map(|k| {
                        let ((sin, cos), by) = ((k as f32 * 0.2618).sin_cos(), if k < 24 { to } else { to * 0.5 });
                        at(&own, [q[0] + cos * by, q[1] + sin * by])
                    });
                    let [low, high] = round.fold([is; 2], |[low, high], v| [low.min(v), high.max(v)]);
                    assert!(says < high.max(-0.012) + 0.002 && (is <= -0.012 || says > low - 0.002), "{i} {q:?} {is} {says} {found:?}");
                    there[usize::from(is > 0.0)] += 1;
                    // And farther off there is nothing to look at.
                    assert!(found.is_empty() || is > -0.35, "{i} {q:?} {is}");
                }
                assert!(there[1] > 180 && there[0] > 5000, "{there:?}");
                let tile = |w: &&(usize, u64)| w.0 / (super::super::NEAR_SIDE / 4) > 0;
                let reds = |s: &Sheet| was.iter().filter(tile).filter(|w| s.packed[w.0] | 0x07FF_07FF != 0xFFFF_FFFF).count();
                assert_eq!(reds(&s), 0);
                // (Both hands may be in one block.)
                let thin = picture(&mut all, &cars, s.from, 1000).iter().skip(super::super::NEAR_SIDE / 4).filter(|b| **b & 0xF800_F800 != 0xF800_F800).count();
                assert!(thin >= 4, "{i} {thin}");
                s.take_out(was);
                assert!(s.fine.iter().all(|c| *c == s.fine[0]) && s.packed.iter().all(|b| *b == s.packed[0]));
            }
        }
    }

    /// Who climbs on a car from its left side holds on to the edge of its roof, and both his hands are said there:
    /// side by side, pointing over the roof, their thumbs towards each other.
    #[test]
    fn who_climbs_on_a_car_leaves_his_hands_there() {
        let p = [100.0, 50.0, 0.7, 0.0, 0.0, 10.0];
        let mut all = Coats { lies: 1.0, ..Coats::default() };
        all.all.insert(1, stands(5, [2.3, 0.95], p));
        let mut him = super::super::hands::Touch::default();
        for i in 0..22u16 {
            // They tremble as they are read, and let go at last.
            let (up, by, off) = (f32::from(i) * 0.036, if i % 2 == 0 { 0.012 } else { -0.012 }, if i < 20 { 0.0 } else { 1.0 });
            let bones = [[0.15, 1.05, -0.4 + up], [-0.15, 1.05, -0.4 + up], [0.2 + by, 0.64, 1.04 + off], [-0.2 + by, 0.64, 1.04 + off], [0.0, 1.0, 0.45 + up], [0.0, 0.92, 0.95 + up]];
            let left = him.look(&bones.map(|b| Some(world(&p, b))), |_| None, |q| all.holds(q), false, 0.04, 1000 + u64::from(i) * 40, Whose::Player);
            assert!(left.iter().all(|l| all.takes(l)));
        }
        let own: Vec<Mark> = all.all[&1].prints.iter().filter_map(|l| Mark::of(l, 0.0)).collect();
        assert_eq!(own.len(), 2);
        for (m, (ahead, thumb)) in own.iter().zip([(0.2, -1.0), (-0.2, 1.0)]) {
            assert!((m.mid[0] - ahead).abs() < 0.03 && (m.mid[1] - 0.545).abs() < 0.03, "{m:?}");
            let on = |x: f32, y: f32| m.inside([m.mid[0] + x, m.mid[1] + y]) > 0.0;
            assert!(on(0.0, 0.08) && !on(0.0, 0.11) && on(thumb * 0.05, 0.03) && !on(-thumb * 0.058, 0.03) && on(thumb * 0.005, -0.06) && !on(0.0, -0.12), "{m:?}");
        }
    }

    /// Where many tread, hardly anything of their prints is missing, though a point names no more than two. If there
    /// are more than it has numbers for the newest have words, and the others are thin as what bodies leave.
    #[test]
    fn a_trodden_roof_has_all_its_prints() {
        let (p, half) = ([100.0, 50.0, 0.7, 0.0, 0.0, 10.0], [2.3, 0.95]);
        for (many, least) in [(12, 0.999), (30, 0.99), (63, 0.96), (PRINTS, 0.96)] {
            let mut all = Coats { lies: 1.0, ..Coats::default() };
            all.all.insert(1, stands(5, half, p));
            for k in 0..many {
                let [x, y] = [0.754_877_67, 0.569_840_3].map(|by: f64| (k as f64 * by).fract() as f32);
                assert!(all.takes(&step(&p, [x * 2.6 - 1.3, y * 1.2 - 0.6, 0.9], k as f32 * 1.68, if k % 5 == 4 { HAND } else { SOLE } | k as u16 % 4 / 2, 1000)));
            }
            let cars = seen(&mut all, [100.0, 50.0], 1000);
            let (s, was) = sheet(&mut all, &cars, [100.0, 50.0], 1000);
            let own: Vec<Mark> = all.all[&1].prints.iter().rev().take(NAMED).filter_map(|l| Mark::of(l, 0.0)).collect();
            assert_eq!((all.all[&1].prints.len(), own.len()), (many, many.min(NAMED)));
            let (mut on, mut found) = (0, 0);
            for q in over(half).filter(|q| own.iter().any(|m| m.inside(*q) > 0.006)) {
                on += 1;
                found += usize::from(said(&s.fine, 0, q).1.iter().any(|m| m.inside(q) > -0.006));
            }
            assert!(on > own.len() * 25 && found as f32 > on as f32 * least, "{many}: {found} of {on}");
            let thin = was.iter().filter(|w| w.0 >= super::super::NEAR_SIDE / 4 && s.packed[w.0] & 0xF800_F800 != 0xF800_F800).count();
            assert_eq!(thin > 0, many > NAMED, "{many} {thin}");
        }
    }

    /// Once hands are to leave none their prints are gone from every car, and those of shoes stay.
    #[test]
    fn hands_prints_can_be_taken_off() {
        let p = [100.0, 50.0, 0.7, 0.0, 0.0, 10.0];
        let mut all = Coats { lies: 1.0, ..Coats::default() };
        all.all.insert(1, stands(5, [2.3, 0.95], p));
        for (k, kind) in [SOLE, HAND, SOLE | RIGHT, HAND | RIGHT].into_iter().enumerate() {
            assert!(all.takes(&step(&p, [k as f32 * 0.5 - 0.8, 0.2, 0.9], 0.3, kind, 1000)));
        }
        let names = |all: &mut Coats| {
            let cars = seen(all, [100.0, 50.0], 1000);
            let (s, _) = sheet(all, &cars, [100.0, 50.0], 1000);
            [0, 1, 2, 3].map(|k| said(&s.fine, 0, [k as f32 * 0.5 - 0.8, 0.2]).1.len())
        };
        assert_eq!(names(&mut all), [1; 4]);
        all.without_hands();
        assert_eq!((all.all[&1].prints.len(), names(&mut all)), (2, [1, 0, 1, 0]));
    }

    /// New snow fills a print on a car in its time, a step after the other, and then it is gone.
    #[test]
    fn a_print_on_a_car_fills_up() {
        let p = [100.0, 50.0, 0.7, 0.05, 0.0, 10.0];
        let mut all = Coats { lies: 1.0, ..Coats::default() };
        all.all.insert(1, stands(5, [2.3, 0.95], p));
        assert!(all.takes(&step(&p, [0.1, 0.2, 0.95], 0.3, SOLE, 1000)));
        let mut last = 0.0;
        for i in 0..100u64 {
            let now = 1000 + stay(Whose::Others) * i / 100;
            all.all.get_mut(&1).unwrap().looked = now;
            let cars = seen(&mut all, [100.0, 50.0], now);
            let (s, _) = sheet(&mut all, &cars, [100.0, 50.0], now);
            let found = said(&s.fine, 0, [0.1, 0.2]).1;
            assert!(found.len() == 1 && (found[0].full >= last && found[0].full < last + 0.1), "{i} {last} {found:?}");
            last = found[0].full;
            assert_eq!(last > 0.0, i > 50, "{i} {last}");
        }
        assert!(last > 0.95);
        let now = 1010 + stay(Whose::Others);
        all.all.get_mut(&1).unwrap().looked = now;
        assert!(seen(&mut all, [100.0, 50.0], now).is_empty());
    }

    /// Near him a print on a car stays as it is, however long, and needs no new picture; once he is farther
    /// off it goes in its time.
    #[test]
    fn a_print_on_a_car_near_him_does_not_grow_old() {
        let (p, near) = ([100.0, 50.0, 0.7, 0.05, 0.0, 10.0], |x: f32| Bubble { cam: [100.0 + x, 50.0], far: 50.0, ..Bubble::default() });
        let mut all = Coats { lies: 1.0, ..Coats::default() };
        all.all.insert(1, stands(5, [2.3, 0.95], p));
        assert!(all.takes(&foot(&p, [1.6, 0.3, 0.4], 1000)));
        let mut look = |x: f32, now: u64| {
            (all.bubble, all.all.get_mut(&1).unwrap().looked) = (near(x), now);
            let cars = seen(&mut all, [100.0 + x, 50.0], now);
            cars.first().map(|c| (c.prints, picture(&mut all, &cars, [43.0, -16.0], now)))
        };
        let first = look(40.0, 1000).unwrap();
        assert!(first.0 != 0 && (0..600).step_by(7).all(|s| look(if s % 2 == 0 { 40.0 } else { 58.0 }, 1000 + s * 1000).unwrap() == first));
        let left = |s: u64| 600_000 + stay(Whose::Others) * s / 10;
        assert!(look(61.0, 600_000).unwrap() == first && look(61.0, left(4)).unwrap() == first);
        let later = look(61.0, left(8)).unwrap();
        assert!(later.0 != first.0 && later.1 != first.1 && look(61.0, left(11)).is_none());
        // Nor is it there any more after a night.
        assert!(all.takes(&foot(&p, [1.6, 0.3, 0.4], 1000)) && !all.all[&1].prints.is_empty());
        all.night(1200);
        assert!(all.all[&1].prints.is_empty());
    }

    /// Beside a car, in it and over it is not on it; on one that drives or is bare it is, but it
    /// leaves nothing.
    #[test]
    fn only_what_is_on_a_car_is_taken_from_the_ground() {
        let p = [100.0, 50.0, 0.7, 0.05, 0.0, 10.0];
        let mut all = Coats { lies: 1.0, ..Coats::default() };
        all.all.insert(1, stands(5, [2.3, 0.95], p));
        // The ground (it is 0.5 m under its middle), its floor, over its roof, and beside its hood.
        for at in [[1.0, 0.9, -0.5], [0.3, 0.4, -0.15], [0.0, 0.0, 1.4], [1.5, 1.1, 0.4], [2.5, 0.0, 0.4]] {
            assert!(!all.takes(&foot(&p, at, 1000)) && !all.holds(world(&p, at)), "{at:?}");
        }
        assert!(seen(&mut all, [100.0, 50.0], 1000).is_empty());
        assert!(all.takes(&foot(&p, [0.0, 0.0, 1.05], 1000)) && all.holds(world(&p, [1.6, 0.3, 0.4])));
        assert!(all.takes(&foot(&p, [0.0, 0.0, 1.05], 1500)) && all.all[&1].prints.len() == 1); // the same place
        assert_eq!(all.all[&1].prints[0].at, 1500);
        all.all.get_mut(&1).unwrap().speed = Some([3.0, 0.0]);
        assert!(all.takes(&foot(&p, [0.5, 0.0, 1.05], 1000)) && all.all[&1].prints.len() == 1);
        (all.all.get_mut(&1).unwrap().speed, all.lies) = (None, 0.0);
        assert!(all.takes(&foot(&p, [0.5, 0.0, 1.05], 1000)) && all.all[&1].prints.len() == 1);
        all.lies = 1.0;
        for i in 0..200 {
            assert!(all.takes(&foot(&p, [(i % 40) as f32 * 0.1 - 2.0, (i / 40) as f32 * 0.3 - 0.6, 0.6], 1000)));
        }
        assert_eq!(all.all[&1].prints.len(), PRINTS);
    }

    /// Where the ground under a tile is trodden and driven on, nothing of that is on the vehicle, be it one without a print
    /// there; and it is all there again once the tile is taken out.
    #[test]
    fn the_ground_below_a_tile_is_not_on_the_roof() {
        use super::super::{NEAR_SIDE, Sheet};
        let mut s = Sheet::new([0.0; 2], NEAR_SIDE, 0.0, stays(), 2000);
        let blocks = NEAR_SIDE / 4;
        // All over both northern corners: wheels that press the snow and feet.
        let top = SPAN * 0.5 - 0.5;
        for n in 0..60 {
            let y = top - n as f32 * 0.25;
            for x in [0.5 - SPAN * 0.5, SPAN * 0.5 - 15.5] {
                s.draw(&Line { a: [x, y], b: [x + 15.0, y], at: 1000, half: 0.1, z: [0; 2], whose: Whose::Others, pressed: true, pass: 0, tread: [0; 2] });
            }
        }
        let was_fine = s.fine.clone();
        let cars: Vec<Bared> = (0..TILES).map(|n| Bared { record: Record { tile: n as u8 + 1, apart: 7, ..Record::default() }, ..car([0.0; 2], 0.0, Record::default()) }).collect();
        let mut was = Vec::new();
        Coats { lies: 1.0, ..Coats::default() }.put_prints(&cars, 2000, &mut s.packed, blocks, true, &mut was);
        let red = |s: &Sheet, i: usize| (0..16).map(|n| s.fine[(i / blocks * 4 + n / 4) * NEAR_SIDE + i % blocks * 4 + n % 4] >> 11).min().unwrap();
        assert!(was.iter().filter(|w| red(&s, w.0) < 31).count() > was.len() / 2, "the ground there is trodden");
        s.put(&was);
        assert_eq!(was.iter().filter(|w| red(&s, w.0) < 31).count(), 0);
        assert!(was.iter().all(|w| is_said(w.0, blocks)) && !is_said(CARS * BLOCKS, blocks) && !is_said(blocks * 5 + 60, blocks) && !is_said(blocks * 60, blocks));
        s.take_out(was);
        assert!(s.fine == was_fine);
    }

    /// Tiles lie farther out than the picture is ever used, also when it comes late, and clear of
    /// each other and of the records.
    #[test]
    fn nobody_sees_the_tiles() {
        use super::super::{NEAR_DOWN, NEAR_END, NEAR_FARTHEST, NEAR_LOOSE, NEAR_SIDE};
        let mut all = Coats { lies: 1.0, ..Coats::default() };
        let cars: Vec<Bared> = (0..TILES).map(|n| Bared { record: Record { tile: n as u8 + 1, apart: 7, ..Record::default() }, ..car([0.0; 2], 0.0, Record::default()) }).collect();
        let (mut packed, mut was) = (vec![0u64; (NEAR_SIDE / 4).pow(2)], Vec::new());
        all.put_prints(&cars, 1000, &mut packed, NEAR_SIDE / 4, true, &mut was);
        let mut blocks: Vec<usize> = was.iter().map(|w| w.0).collect();
        blocks.sort_unstable();
        blocks.dedup();
        // Each with a row of blocks below it, for the words.
        assert_eq!(blocks.len(), TILES * (TILE[0] * TILE[1] / 16 + TILE[0] / 4));
        for i in blocks {
            assert!(i >= NEAR_SIDE / 4); // the records' row
            for (x, y) in [(0, 0), (4, 0), (0, 4), (4, 4)] {
                // Its corners from the picture's middle, and the nearest place the camera may be at.
                let p = [i % (NEAR_SIDE / 4) * 4 + x, i / (NEAR_SIDE / 4) * 4 + y].map(|v| (v as f32 * STEP - SPAN * 0.5).abs());
                let off = [p[0] - NEAR_FARTHEST[0].max(NEAR_LOOSE) - 1.9, p[1] - NEAR_DOWN - NEAR_FARTHEST[2].max(NEAR_LOOSE) - 1.9];
                assert!(off[1] > 0.0 && off[0].hypot(off[1]) > NEAR_END, "{p:?}");
            }
        }
        // And what is used is not changed at all.
        all.all.insert(1, stands(5, [2.3, 0.95], [0.0; 6]));
        assert!(all.takes(&foot(&[0.0; 6], [0.0, 0.0, 0.8], 1000)));
        let (blocks, cars) = (NEAR_SIDE / 4, seen(&mut all, [0.0; 2], 1000));
        let with = picture(&mut all, &cars, [-SPAN * 0.5; 2], 1000);
        let lit = with.iter().enumerate().filter(|(_, b)| **b & !0x1F_001F != 0xFFFF_FFFF & !0x1F_001F).map(|b| (b.0 % blocks, b.0 / blocks));
        assert!(lit.clone().count() > 2 && lit.clone().all(|(x, y)| y == 0 || y < 7 && (240..256).contains(&x)), "{:?}", lit.collect::<Vec<_>>());
    }

    /// Each car has its own prints in the picture, by its number there, and the numbers are where
    /// the cars are; those too far to have a tile are as if they had none.
    #[test]
    fn numbers_and_tiles_belong_together() {
        let mut all = Coats { lies: 1.0, ..Coats::default() };
        let pose = |i: usize| [(i % 5) as f32 * 6.0, (i / 5) as f32 * 7.0, i as f32, 0.0, 0.0, 5.0 + i as f32];
        for i in 0..24 {
            all.all.insert(i, stands(i, [2.4, 1.0], pose(i)));
            if i % 6 != 5 {
                (0..=i).for_each(|k| assert!(all.takes(&foot(&pose(i), [k as f32 * 0.19 - 2.2, 0.0, 0.7], 1000))));
            }
        }
        // One of them drove, and has none.
        all.all.get_mut(&5).unwrap().drive.gone = 0.5;
        let cars = seen(&mut all, [0.0; 2], 1000);
        assert_eq!((cars.len(), cars[0].who.entity), (CARS, 5));
        let from = [-40.0, -50.0];
        let packed = picture(&mut all, &cars, from, 1000);
        for (n, c) in cars.iter().enumerate() {
            let i = c.who.entity;
            let has = |k: usize| left_at(&packed, n, &pose(i), world(&pose(i), [k as f32 * 0.19 - 2.16, 0.0, 0.7])) < 0.5;
            let tile = (packed[n * BLOCKS] >> 27 & 31) as usize;
            assert_eq!(tile, n);
            assert_eq!((0..24).map(has).collect::<Vec<_>>(), (0..24).map(|k| n != 0 && k <= i).collect::<Vec<_>>(), "{n} is {i}");
            let at = [c.mid[0] - from[0], from[1] + SPAN - c.mid[1]].map(|v| (v / (STEP * 4.0)) as usize);
            assert_eq!(packed[at[1] * super::super::NEAR_SIDE / 4 + at[0]] & 31, n as u64);
        }
    }

    /// With a colour for each point the picture tells the same of cars as in blocks: their numbers and
    /// heights everywhere, their records to the bit, and their prints; the ground about them has its cover
    /// as it is. Then all is as it was, though tracks go through all of it.
    #[test]
    fn point_by_point_the_same_is_told_of_cars() {
        use super::super::{NEAR_SIDE, unpacked};
        let mut all = Coats { lies: 1.0, ..Coats::default() };
        let pose = |i: usize| [(i % 5) as f32 * 7.0 - 14.0, (i / 5) as f32 * 8.0 - 12.0, i as f32, 0.0, 0.0, 5.0];
        for i in 0..20 {
            all.all.insert(i, stands(i, [2.4, 1.0], pose(i)));
            (0..12).for_each(|k| assert!(all.takes(&foot(&pose(i), [k as f32 * 0.36 - 2.0, (k % 3) as f32 * 0.4 - 0.4, 0.7], 1000))));
            all.all.get_mut(&i).unwrap().drive.gone = if i % 3 == 0 { 0.5 } else { 0.0 };
        }
        let mut s = Sheet::new([0.0; 2], NEAR_SIDE, 0.0, 15_000, 1000);
        for i in 0..90 {
            let (x, up) = (i as f32 * 1.33 - 59.5, (i % 40) as f32 - 20.0);
            s.draw(&Line { a: [x, 59.9], b: [x + up, -59.0], at: 900, half: 0.13, z: [80, 80 + i], whose: Whose::Others, pressed: false, pass: 0, tread: [0; 2] });
        }
        let (packed, fine, blocks) = (s.packed.clone(), s.fine.clone(), NEAR_SIDE / 4);
        let cars = seen(&mut all, [0.0; 2], 1000);
        let mut was = Vec::new();
        put_all(&cars, &[], (-0.03, 0.05), &mut s.packed, s.from, blocks, &mut was);
        let numbers: Vec<bool> = s.packed.iter().zip(&packed).map(|(a, b)| a & !0x1F_001F == b & !0x1F_001F).collect();
        all.put_prints(&cars, 1000, &mut s.packed, blocks, false, &mut was);
        s.put(&was);
        let (mut told, mut under) = ([0; 2], 0);
        for (i, &now) in s.fine.iter().enumerate() {
            let (x, y) = (i % NEAR_SIDE, i / NEAR_SIDE);
            let block = y / 4 * blocks + x / 4;
            let card = unpacked(s.packed[block])[y % 4 * 4 + x % 4];
            // (A car's number is told by a block's first point alone: the others say how dirty the snow is.)
            let own = x % 4 == 0 && y % 4 == 0;
            assert!((now ^ card) & 0x7E0 == 0 && (!own || now & 0x1F == card & 0x1F));
            if (s.packed[block] ^ packed[block]) & !0x1F_001F != 0 {
                told[usize::from(numbers[block])] += 1;
                assert_eq!(now, card);
            } else {
                under += usize::from(s.packed[block] != packed[block] && now < 0xF800);
                assert!(now & 0xF800 == fine[i] & 0xF800 && (own || now & 0x1F == NOBODY as u16));
            }
        }
        // The records, the prints, and tracks under the cars.
        assert!(told[0] == CARS * BLOCKS * 16 && told[1] > 3000 && under > 500, "{told:?} {under}");
        s.take_out(was);
        assert!(s.packed == packed && s.fine == fine);
    }

    /// A tile is not drawn for each picture, but a new print is in the next one, also where it takes
    /// the place of the oldest and so their number stays.
    #[test]
    fn a_new_print_is_in_the_next_picture() {
        let (mut all, p) = (Coats { lies: 1.0, ..Coats::default() }, [5.0, 6.0, 0.4, 0.0, 0.0, 9.0]);
        all.all.insert(1, stands(1, [2.4, 1.0], p));
        let at = |k: usize| [(k % 16) as f32 * 0.28 - 2.1, (k / 16) as f32 * 0.25 - 0.8, 0.7];
        (0..PRINTS).for_each(|k| assert!(all.takes(&foot(&p, at(k), 1000))));
        let cars = seen(&mut all, [0.0; 2], 1000);
        let bare = |all: &mut Coats, k: usize| {
            let packed = picture(all, &cars, [-50.0; 2], 1000);
            left_at(&packed, 0, &p, world(&p, [at(k)[0] + 0.04, at(k)[1], 0.7])) < 0.5
        };
        assert!(bare(&mut all, 0) && bare(&mut all, PRINTS - 1) && !bare(&mut all, PRINTS + 3));
        let kept = all.all[&1].tile.blocks.as_ptr();
        assert!(bare(&mut all, 5) && all.all[&1].tile.blocks.as_ptr() == kept);
        assert!(all.takes(&foot(&p, at(PRINTS + 3), 1000)));
        assert!(!bare(&mut all, 0) && bare(&mut all, PRINTS - 1) && bare(&mut all, PRINTS + 3));
        assert_eq!(all.all[&1].prints.len(), PRINTS);
    }

    /// A parked car has a record from its first print on till the snow has closed in on the last,
    /// and is as all others in the large picture; those that drove come first.
    #[test]
    fn a_parked_car_has_a_record_for_its_prints_only() {
        let mut all = Coats { lies: 1.0, ..Coats::default() };
        let pose = |i: usize| [i as f32 * 5.0, 0.0, 0.3, 0.0, 0.0, 5.0];
        for i in 0..8 {
            all.all.insert(i, stands(i, [2.4, 1.0], pose(i)));
        }
        for i in [2, 5, 6, 7] {
            all.all.get_mut(&i).unwrap().drive.gone = 0.5;
        }
        let order = |all: &mut Coats, now: u64| {
            all.all.values_mut().for_each(|c| c.looked = now);
            seen(all, [0.0; 2], now).iter().map(|c| c.who.entity).collect::<Vec<_>>()
        };
        assert_eq!(order(&mut all, 1000), [2, 5, 6, 7]);
        assert!(all.takes(&foot(&pose(0), [0.5, 0.2, 0.7], 1000)) && all.takes(&foot(&pose(3), [0.5, 0.2, 0.7], 5000)));
        assert_eq!(order(&mut all, 5000), [2, 5, 6, 7, 0, 3]);
        // How it looks from new to old: narrower, then nothing.
        let wide = |all: &mut Coats, now: u64| {
            all.all.values_mut().for_each(|c| c.looked = now);
            let cars = seen(all, [0.0; 2], now);
            let packed = picture(all, &cars, [-50.0; 2], now);
            let n = cars.iter().position(|c| c.who.entity == 0).unwrap();
            (cars[n].state()[4], (0..200).filter(|i| left_at(&packed, n, &pose(0), world(&pose(0), [0.54, *i as f32 * 0.005 - 0.3, 0.7])) < 0.5).count())
        };
        let (new, half, old) = (wide(&mut all, 1000), wide(&mut all, 1000 + stay(Whose::Others) * 45 / 100), wide(&mut all, 1000 + stay(Whose::Others) * 3 / 4));
        assert!(new == half && new.0 != old.0 && new.1 > 24 && (2..new.1 * 3 / 4).contains(&old.1), "{new:?} {half:?} {old:?}");
        assert_eq!(order(&mut all, 1001 + stay(Whose::Others)), [2, 5, 6, 7, 3]);
        assert_eq!(order(&mut all, 5001 + stay(Whose::Others)), [2, 5, 6, 7]);
        // With the last of its snow all its prints are gone.
        assert!(all.takes(&foot(&pose(2), [0.5, 0.2, 0.7], 40_000)));
        all.all.get_mut(&2).unwrap().drive.gone = 1.0;
        order(&mut all, 40_000);
        assert!(all.all[&2].prints.is_empty());
    }

    /// How long it takes to say whose each block is, on a full car park with some that drive.
    #[test]
    #[ignore = "tells times"]
    fn time_of_the_blocks() {
        let (blocks, from) = (super::super::NEAR_SIDE / 4, [-60.0, -60.0]);
        for many in [1, 15, 40, 80] {
            let mut all = Coats { lies: 1.0, ..Coats::default() };
            for i in 0..many {
                let mut c = stands(i, [2.4, 1.0], [(i % 10) as f32 * 2.6 - 13.0, (i / 10) as f32 * 5.6 - 11.0, 1.4, 0.0, 0.0, 0.6]);
                c.drive.gone = if i % 2 == 0 { 0.5 } else { 0.0 };
                all.all.insert(i, c);
            }
            let mut cars = seen(&mut all, [0.0; 2], 1000);
            cars.iter_mut().filter(|c| c.who.entity % 5 == 0).for_each(|c| c.speed = c.ahead.map(|v| v * 12.0));
            let t = Instant::now();
            let whole = (0..1000).map(|_| seen(&mut all, [0.0; 2], 1000).len()).max().map_or(0, |_| all.whole.len());
            let (looks, mut packed) = (t.elapsed().as_nanos() / 1000, vec![WHITE; blocks * blocks]);
            let mut run = |far: bool| {
                let (t, mut was) = (Instant::now(), Vec::new());
                for _ in 0..1000 {
                    if far { put_far(&cars, &all.whole, (-0.1, 0.32), &mut packed, from, blocks, &mut was, |_| false) } else { put_all(&cars, &all.whole, (-0.03, 0.07), &mut packed, from, blocks, &mut was) }
                    was.drain(..).rev().for_each(|(i, p)| packed[i] = p);
                }
                t.elapsed().as_nanos() / 1000
            };
            println!("{} with less and {whole} with all: {} ns in the small picture, {} ns in the large one, {looks} ns to go through all {many}", cars.len(), run(false), run(true));
        }
    }

    /// How long it takes to find what is on a car among many, and to put full tiles into a picture.
    #[test]
    #[ignore = "tells times"]
    fn time_of_the_prints() {
        let mut all = Coats { lies: 1.0, ..Coats::default() };
        let pose = |i: usize| [(i % 20) as f32 * 6.0, (i / 20) as f32 * 7.0, i as f32, 0.0, 0.0, 5.0];
        (0..300).for_each(|i| _ = all.all.insert(i, stands(i, [2.4, 1.0], pose(i))));
        let feet: Vec<Line> = (0..1000).map(|k| foot(&pose(7), [k as f32 * 0.004 - 2.0, 0.3, -0.5], 1000)).collect();
        let t = Instant::now();
        assert!(feet.iter().all(|l| !all.takes(l)));
        println!("a foot that is on none of 300 cars: {} ns", t.elapsed().as_nanos() / 1000);
        let mut packed = vec![0xFFFF_FFFFu64; (super::super::NEAR_SIDE / 4).pow(2)];
        for cars in [0, 1, 3, 15] {
            (0..cars).for_each(|i| (0..64).for_each(|k| assert!(all.takes(&step(&pose(i), [(k % 16) as f32 * 0.28 - 2.1, (k / 16) as f32 * 0.4 - 0.6, 0.7], k as f32, if k % 4 == 3 { HAND } else { SOLE }, 1000)))));
            let t = Instant::now();
            let seen = (0..100).map(|_| seen(&mut all, [0.0; 2], 1000)).last().unwrap();
            let found = t.elapsed().as_nanos() / 100;
            for said in [false, true] {
                let mut put = |anew: bool| {
                    if anew {
                        all.all.values_mut().for_each(|c| c.tile.looks = 0);
                    }
                    all.put_prints(&seen, 1000, &mut packed, super::super::NEAR_SIDE / 4, said, &mut Vec::new());
                };
                let t = Instant::now();
                (0..100).for_each(|_| put(true));
                let (anew, t) = (t.elapsed().as_nanos() / 100, Instant::now());
                (0..100).for_each(|_| put(false));
                println!("{} cars with 64 prints each, in words: {said}: {} ns in a picture, {anew} ns with all drawn anew, {found} ns to go through all 300", seen.len(), t.elapsed().as_nanos() / 100);
            }
        }
    }

    /// Pictures with a car that has three steps and two hands on its roof, thin as what bodies leave there and as
    /// words say them. To be run through the pass' program.
    #[test]
    #[ignore = "writes pictures"]
    fn steps_and_hands_to_look_at() {
        use super::super::NEAR_SIDE;
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        let p = [1500.0, -900.0, 0.6, 0.0, 0.0, 3.0];
        let mut all = Coats { lies: 1.0, ..Coats::default() };
        all.all.insert(1, stands(5, [2.39, 1.0], p));
        let steps = [([-0.95, 0.18], 0.12, SOLE), ([-0.62, -0.1], -0.1, SOLE | RIGHT), ([-0.22, 0.16], 0.05, SOLE), ([-0.38, 0.47], -1.42, HAND), ([-0.7, 0.47], -1.69, HAND | RIGHT)];
        steps.iter().for_each(|s| assert!(all.takes(&step(&p, [s.0[0], s.0[1], 0.8], s.1, s.2, 1000))));
        let cars = seen(&mut all, [p[0], p[1]], 1000);
        for (name, said) in [("roof_was", false), ("roof_is", true)] {
            let (mut s, mut was) = (Sheet::new([p[0], p[1]], NEAR_SIDE, 0.0, 15_000, 1000), Vec::new());
            put_all(&cars, &[], (-0.03, 0.05), &mut s.packed, s.from, NEAR_SIDE / 4, &mut was);
            all.put_prints(&cars, 1000, &mut s.packed, NEAR_SIDE / 4, said, &mut was);
            s.put(&was);
            if said {
                all.say_prints(&cars, &mut s.fine, NEAR_SIDE);
            }
            std::fs::write(format!("{dir}/{name}.565"), s.fine.iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
            std::fs::write(format!("{dir}/roof.txt"), format!("{} {}", s.from[0], s.from[1])).unwrap();
        }
    }

    /// Pictures of a parked car somebody walked over, from its front to its back, as they are
    /// handed over: before, with a record alone, with the prints, and once it has turned and gone
    /// 5 m; each told for the frame and not. Then the same on a slope. To be run through the pass'
    /// program.
    #[test]
    #[ignore = "writes pictures"]
    fn prints_to_look_at() {
        use super::super::{Found, NEAR_SIDE, tile_words};
        use std::io::Write;
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        let mut told = std::fs::File::create(format!("{dir}/frames.txt")).unwrap();
        let sides = [[-1.0, -2.36, 0.0, 0.0], [1.0, 2.36, 1.5, 0.0]];
        let soft = |a: f32, b: f32, x: f32| ((x - a) / (b - a)).clamp(0.0, 1.0).powi(2) * (3.0 - 2.0 * ((x - a) / (b - a)).clamp(0.0, 1.0));
        // How high the car is there, as the pictures have it.
        let top = |y: f32| {
            let (hood, roof, boot) = (0.86 - 0.077 * (y - 1.0).powi(2) - 0.03 * (y - 0.9), 1.45 - 0.125 * (y + 0.25).powi(2), 1.02 - 0.09 * (y + 1.6).powi(2));
            let (a, b) = (soft(0.35, 1.15, y), soft(-0.95, -1.62, y));
            (roof * (1.0 - a) + hood * a) * (1.0 - b) + boot * b
        };
        let mut n = 0;
        for (lean, pitch, roll) in [("level", 0.0f32, 0.0f32), ("slope", 0.12, -0.06)] {
            let at = |turn: f32, pitch: f32, roll: f32| {
                let ahead = [turn.cos() * pitch.cos(), turn.sin() * pitch.cos(), pitch.sin(), 0.0];
                let right = [turn.sin(), -turn.cos(), roll, 0.0];
                let long = right.iter().map(|v| v * v).sum::<f32>().sqrt();
                let right = right.map(|v| v / long);
                let by = (0..3).map(|i| right[i] * ahead[i]).sum::<f32>();
                let right: [f32; 4] = std::array::from_fn(|i| right[i] - ahead[i] * by);
                let long = right.iter().map(|v| v * v).sum::<f32>().sqrt();
                [right.map(|v| v / long), ahead]
            };
            let (now, place, turn) = (100_000, [1500.0f32, -900.0, 3.0], 0.6f32);
            let mut c = Coat { entity: 7, id: 0x2_2345, sides, at: [place[0], place[1]], looked: now, speed: Some([0.0; 2]), over: 0.0, left: 1.0, asks: 0, whole: false, far: 0.0, keeps: 0.0, alone: false, going: false, drive: drive(), prints: Vec::new(), tile: Default::default() };
            let stands = at(turn, pitch, roll);
            c.drive.seen(Instant::now(), pose_of(&sides, &stands, place), false);
            let mut all = Coats::default();
            all.lies = 1.0;
            all.all.insert(1, c);
            let mut write = |all: &mut Coats, name: &str, m: [[f32; 4]; 2], p: [f32; 3], pitch: f32, roll: f32, record: bool, tell: bool| {
                n += 1;
                let mut sheet = None;
                Sheet::lay(&mut sheet, [p[0] - 2.0, p[1] + 1.0], NEAR_SIDE, 0.0, now, &Found::default());
                let sheet = sheet.unwrap();
                let mut cars = all.seen_by(p, false, 1.0, now, |_| Some((m, p)));
                if record && cars.is_empty() {
                    cars = vec![Bared { record: Record { tile: 1, ..Record::default() }, ..all.all.get_mut(&1).unwrap().shown(&m, p, Instant::now()) }];
                    cars[0].record = Record { ground: 1.0, tile: 1, ..cars[0].record };
                }
                let mut packed = sheet.packed.clone();
                put_all(&cars, &[], (-0.03, 0.05), &mut packed, sheet.from, NEAR_SIDE / 4, &mut Vec::new());
                all.put_prints(&cars, now, &mut packed, NEAR_SIDE / 4, false, &mut Vec::new());
                let mut riders = Riders::default();
                riders.now(&cars);
                let pose = pose_of(&sides, &m, p);
                riders.close(0, |_| Some(pose));
                let of = if tell { riders.tell(Some(0), None, |_| Some(pose)) } else { [0.0; TOLD] };
                let mut w = tile_words(sheet.from, 0.02).to_vec();
                w[11] |= 1 << 31;
                w.extend(of.map(f32::to_bits));
                let name = format!("{lean}_{name}");
                std::fs::write(format!("{dir}/{name}.bc1"), packed.iter().flat_map(|b| b.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
                writeln!(told, "{n} {name} 0 0 0 1 {} {} {} {} {pitch} {roll} 1 {}", p[0], p[1], p[2], m[1][1].atan2(m[1][0]), w.iter().map(u32::to_string).collect::<Vec<_>>().join(" ")).unwrap();
            };
            write(&mut all, "none", stands, place, pitch, roll, false, true);
            write(&mut all, "record", stands, place, pitch, roll, true, true);
            write(&mut all, "record_only", stands, place, pitch, roll, true, false);
            // He walks from its front to its back.
            for i in 0..12 {
                let (y, x) = (2.0 - i as f32 * 0.36, if i % 2 == 0 { 0.13 } else { -0.13 });
                let up = [stands[0][1] * stands[1][2] - stands[0][2] * stands[1][1], stands[0][2] * stands[1][0] - stands[0][0] * stands[1][2], stands[0][0] * stands[1][1] - stands[0][1] * stands[1][0]];
                let foot = [0, 1, 2].map(|k| place[k] + stands[0][k] * x + stands[1][k] * y + up[k] * top(y));
                assert!(all.takes(&print(foot, [-turn.cos(), -turn.sin()], now)), "{i}");
            }
            write(&mut all, "prints", stands, place, pitch, roll, true, true);
            write(&mut all, "prints_only", stands, place, pitch, roll, true, false);
            // When most of their time is over.
            let as_new = all.all[&1].prints.clone();
            all.all.get_mut(&1).unwrap().prints.iter_mut().for_each(|l| l.at -= stay(Whose::Others) * 3 / 4);
            all.all.get_mut(&1).unwrap().tile.looks = 0;
            write(&mut all, "old", stands, place, pitch, roll, true, true);
            all.all.get_mut(&1).unwrap().prints = as_new;
            all.all.get_mut(&1).unwrap().tile.looks = 0;
            let (there, went) = (at(turn + std::f32::consts::FRAC_PI_2, 0.0, 0.0), [place[0] + 3.0, place[1] + 4.0, 3.0]);
            all.all.get_mut(&1).unwrap().drive.trail.clear();
            write(&mut all, "moved", there, went, 0.0, 0.0, true, true);
            write(&mut all, "moved_only", there, went, 0.0, 0.0, true, false);
        }
        // Many cars of all sizes, each with prints of its own, and where those are on it.
        let (mut all, now) = (Coats { lies: 1.0, ..Coats::default() }, 1000);
        let mut feet = String::new();
        let mut some = 7u32;
        let mut chance = |lo: f32, hi: f32| {
            some = some.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            lo + (some >> 8) as f32 / 16_777_216.0 * (hi - lo)
        };
        let mut poses = Vec::new();
        for i in 0..18 {
            let half = [[2.3, 0.95], [2.95, 1.05], [6.0, 1.28], [1.6, 0.8]][i % 4];
            let p = [-3000.0 + (i % 6) as f32 * 15.0, 2000.0 + (i / 6) as f32 * 15.0, chance(-3.0, 3.0), chance(-0.1, 0.1), chance(-0.1, 0.1), chance(-5.0, 90.0)];
            all.all.insert(i, stands(i, half, p));
            let at: Vec<[f32; 2]> = (0..i % 5 + 2).map(|_| [chance(0.3 - half[0], half[0] - 0.3), chance(0.25 - half[1], half[1] - 0.25)]).collect();
            at.iter().for_each(|a| assert!(all.takes(&foot(&p, [a[0], a[1], 0.8], now))));
            poses.push((half, p, at));
        }
        let mid = [-2960.0, 2015.0];
        let cars = seen(&mut all, mid, now);
        let from = mid.map(|v| (v / STEP).round() * STEP - SPAN * 0.5);
        std::fs::write(format!("{dir}/many.bc1"), picture(&mut all, &cars, from, now).iter().flat_map(|b| b.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
        let mut riders = Riders::default();
        riders.now(&cars);
        riders.close(0, |w| Some(poses[w.entity].1));
        let mut w = tile_words(from, 0.02).to_vec();
        w[11] |= 1 << 31;
        w.extend(riders.tell(Some(0), None, |_| None).map(f32::to_bits));
        for c in &cars {
            let (half, p, at) = &poses[c.who.entity];
            writeln!(told, "0 many 0 0 0 1 {} {} {} {} {} {} 1 {}", p[0], p[1], p[5], p[2], p[3].asin(), p[4], w.iter().map(u32::to_string).collect::<Vec<_>>().join(" ")).unwrap();
            feet += &format!("{} {} {} {}\n", c.record.tile, half[0], half[1], at.iter().map(|a| format!("{} {}", a[0], a[1])).collect::<Vec<_>>().join(" "));
        }
        std::fs::write(format!("{dir}/feet.txt"), feet).unwrap();
    }
}
