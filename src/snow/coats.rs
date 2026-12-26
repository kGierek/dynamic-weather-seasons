//! The snow on vehicles that move: the wind of the drive takes it off bit by bit, and it
//! gathers again where one stands while snow falls.
//!
//! The snow pass lays its patterns by places of the ground: on a car that drives they would
//! run over it. So each such car has a record in a corner of the small picture that is not
//! seen, and its number in the blue of the blocks it stands on. By it the pass (see
//! [`super::super::super::patch`]) takes the pattern as it was where the car set off, turned
//! and moved with it; and what is gone goes from the front backwards and in patches. For that
//! it must know to the millimetre where the car is drawn, which a picture is too late for: the
//! nearest are told by the frame itself ([`Riders`]). On those farther off, as they get faster,
//! the pattern goes over to one by the way the paint faces, which no late picture can move.
//! In the large picture the blue says only how much is left: a little less than full, too
//! little to show on a roof or tree above it.
//!
//! Snow lies where it fell, however a vehicle leans: on the nearest the pass goes by how the paint
//! leaned when the snow fell on it, not by how it leans now ([`says`]). Most are known by their
//! wheels; helicopters, and boats close by, are looked at without any ([`Coats::found`]). The nearest
//! helicopter leaves the blocks to what is below it and goes by its shape ([`Shape`]).
//!
//! The wind of a low helicopter takes the snow of what stands below it, all over and down to a thin
//! layer ([`Drive::blown`]).
//!
//! What feet leave in the snow of a car is the car's, not the ground's: it goes where the car
//! goes. So is what hands and bodies leave there ([`super::hands`]). Each car with some has a
//! record, though it never drove, and a tile in a corner of the small picture with its prints as
//! seen from above, the car lying along it.

use std::collections::{HashMap, VecDeque};
use std::time::Instant;

use super::super::shed::{Losing, MOST_CARS, REACH};
use super::super::{GATHERS, rd};
use super::marks::{Box3, FAR, box_of, entity_of};
use super::wind::Gust;
use super::{Bubble, Line, PARTS, STEP, Sheet, Stay, WHITE, is_in, stay, stays};

/// The blue of the large picture (5 bits) with all the snow, and with none.
pub(super) const FULL: u64 = 31;
const NONE: u64 = 24;
/// The blue of the small one where no car with a record stands, and so many cars can have one. The
/// same and 16 more is where the snow is pressed: then the red says how much.
pub(super) const NOBODY: u64 = 31;
pub(super) const CARS: usize = 15;
/// Where more vehicles need a number than there are, at least so many are for those that share one ([`numbers`]).
const SHARED: usize = 4;
/// The blue for pressed snow where it would be this else: 16 to 30 with a car's number, 15 with none. Only
/// the first point of a block needs a car's: the others are [`EVEN`], or say how a tyre lay with the same
/// 15 (see [`super::TREAD`]).
pub(super) fn pressed(blue: u16) -> u16 {
    blue + 16 & 31
}
pub(super) const EVEN: u16 = 15;
/// A record's 16-bit words, two in a block, and its blocks.
const WORDS: usize = 16;
const BLOCKS: usize = WORDS.div_ceil(2);
/// The span of the small picture (m), of a speed (m/s) and of the way since it set off (m),
/// as the words have them. The pass has these numbers too.
const SPAN: f32 = super::NEAR_SPAN;
const SPEEDS: f32 = 80.0;
const WAY: f32 = 16.0;
/// The lowest and the highest place on the map (m), or about.
const HEIGHTS: [f32; 2] = [-200.0, 1100.0];
/// From this speed (m/s) on the wind of the drive takes snow: this much of all of it in a
/// second for each (m/s) squared, but no more than the last. At 50 km/h that is about 50 s.
const FROM: f32 = 5.0;
const TAKES: f32 = 0.0001;
const MOST: f32 = 0.05;
/// Slower than this (m/s) snow gathers on it.
const STANDS: f32 = 1.0;
/// Its snow begins to fall off where its top faces up less than this (1: level, 0: on its side), and all of it is
/// off so soon (s) as it lies there.
const LEANS: f32 = 0.55;
const FALLS_IN: f32 = 0.7;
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
/// One whose wheels were not found for this long is followed without them.
const LOST: u64 = 1000;
/// One first seen standing is looked at so often for a driver, as he may come a moment later.
const ASKS: u8 = 6;
/// Its last places are kept for this long (s): the line through them says where it is, as
/// each look finds it up to a frame old.
const TRAIL: f32 = 0.15;
/// Farther off than this from one look to the next (m) it was put there, by a mission or with him over the map.
const ELSEWHERE: f32 = 15.0;
/// A picture is seen about so long after its looks (s), in the middle of its time.
const SEEN: f32 = 0.018;
/// A picture may come so much later than thought (s).
const LATE: f32 = 0.15;
/// This much more about a vehicle (m), as the pictures only know blocks of 0.47 m.
const ABOUT: f32 = 0.35;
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
/// Under a print on a car a thin layer of snow stays: at least this much cover (of 255) and up to twice
/// the second more, by the pattern of the ground. The pass shows about 23 to 35 % of the snow there.
const THIN: (u8, f32) = (124, 13.0);
const APART: [usize; 2] = [16, 8];
/// The blocks of one with nothing in it.
const NO_PRINTS: [u64; TILE[0] * TILE[1] / 16] = [WHITE; TILE[0] * TILE[1] / 16];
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
    drive: Drive,
    /// The prints on it: lines between places so far ahead of its middle and to its left (m).
    prints: Vec<Line>,
    /// Its tile's blocks, and what the prints looked like when they were drawn (see [`Bared`]; 0:
    /// they are to be drawn anew).
    tile: (u8, Vec<u64>),
}

impl Coat {
    /// One seen for the first time.
    fn new((entity, id): (usize, u32), sides: Box3, now: u64) -> Option<Coat> {
        let at = pose(entity, id)?.1;
        let drive = Drive { ground: 1.0, ..Drive::default() };
        Some(Coat { entity, id, sides, at: [at[0], at[1]], looked: now, speed: None, over: 0.0, left: 1.0, asks: ASKS, whole: true, far: 0.0, keeps: 0.0, drive, prints: Vec::new(), tile: Default::default() })
    }

    /// It came there over the snow or drives: it has only what `fell` on it.
    fn caught(&mut self, fell: f32) {
        self.whole = false;
        self.drive.caught(fell);
        self.left = (1.0 - self.drive.gone).max(self.drive.new);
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

    /// The blocks of its tile, for prints that look like this at `now`.
    fn tile(&mut self, looks: u8, apart: u8, now: u64, bubble: Bubble) -> &[u64] {
        if self.tile.0 != looks {
            self.tile = (looks, drawn(&self.prints, apart, now, bubble));
        }
        &self.tile.1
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
        };
        // One that has only prints is as all others in the large picture.
        let blue = if own { NONE + (self.left * (FULL - 1 - NONE) as f32).round() as u64 } else { FULL };
        let who = Who { entity: self.entity, id: self.id, sides: self.sides };
        let laid = d.then.unwrap_or(pose);
        Bared { who, mid, aside, ahead: [turn.cos(), turn.sin()], half, speed, moved, blue, turn, record, laid, keeps: self.keeps, own, prints: 0, flies: self.flies(), above: false, shape: Shape::default() }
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
    /// Whether it needs a record for more than its prints, and what those look like, in steps the
    /// eye does not see (0: it has none).
    own: bool,
    prints: u8,
    /// Whether it is a helicopter, and whether it is over another vehicle, or about to be: then the
    /// pictures leave the place to that one.
    flies: bool,
    above: bool,
    shape: Shape,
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
    pub(super) fn is_even(&self) -> bool {
        let r = &self.record;
        r.gone >= 1.0 && r.ground >= 1.0 && r.tile == 0 && self.prints == 0
    }

    /// What is told of its snow, in steps the eye does not see.
    pub(super) fn state(&self) -> [u8; 5] {
        let [ground, new, gone] = [self.record.ground, self.record.new, self.record.gone].map(|v| (v * 250.0) as u8);
        [ground, new, gone, (self.keeps * 8.0) as u8, self.prints]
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

    /// Puts its blue into packed blocks (both their colours have the same); notes in `was`
    /// what they were.
    pub(super) fn put(&self, packed: &mut [u64], from: [f32; 2], blocks: usize, was: &mut Vec<(usize, u64)>) {
        // Over a car it would take that one's snow; from far off nobody sees which snow is on it.
        if !self.above {
            self.blocks(from, blocks, |i| blue(packed, i, self.blue, was));
        }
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
        ]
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
        s.mark(&Line { a, b, half: l.half * by.max(1.0), z: [0; 2], ..*l }, None);
    }
    for (i, c) in s.cover.iter_mut().enumerate() {
        *c = (*c).max(THIN.0 + (THIN.1 * (super::grain_at((i % long) as i64, (i / long) as i64) + 1.0)) as u8);
    }
    for i in (0..s.marked.len()).filter(|&i| s.marked[i]).collect::<Vec<_>>() {
        s.pack_block(i % (long / 4), i / (long / 4));
    }
    s.packed[(long - wide) / 8 * (long / 4)..][..NO_PRINTS.len()].to_vec()
}

/// Lowers a block's blue to this; notes in `was` what it was.
fn blue(packed: &mut [u64], i: usize, to: u64, was: &mut Vec<(usize, u64)>) {
    let old = packed[i];
    if to < old & 0x1F {
        was.push((i, old));
        packed[i] = old & !(0x1F | 0x1F << 16) | to | to << 16;
    }
}

/// The number each of `cars` has in the small picture, and what is said of each number. Low over a full car park a
/// helicopter leaves more of them with less snow than there are numbers: those that are even share some, those
/// with the most alike first. The nearest have their own, by their order, as the pass is told of them.
fn numbers(cars: &[Bared]) -> (Vec<Option<usize>>, Vec<Bared>) {
    let even = |n: &usize| *n >= SENT && cars[*n].is_even();
    let mut like: Vec<Vec<usize>> = (0..cars.len()).filter(even).map(|n| vec![n]).collect();
    if cars.len() <= CARS || like.len() <= SHARED {
        return ((0..cars.len()).map(|n| Some(n).filter(|n| *n < CARS)).collect(), cars[..cars.len().min(CARS)].to_vec());
    }
    let own: Vec<usize> = (0..cars.len()).filter(|n| !even(n)).take(CARS - SHARED).collect();
    like.sort_by(|a, b| cars[a[0]].record.new.total_cmp(&cars[b[0]].record.new));
    let mean = |of: &Vec<usize>| of.iter().map(|&n| cars[n].record.new).sum::<f32>() / of.len() as f32;
    while like.len() > CARS - own.len() {
        let off = |i: usize| mean(&like[i + 1]) - mean(&like[i]);
        let i = (0..like.len() - 1).min_by(|&a, &b| off(a).total_cmp(&off(b))).unwrap_or(0);
        let next = like.remove(i + 1);
        like[i].extend(next);
    }
    let mut of = vec![None; cars.len()];
    own.iter().enumerate().for_each(|(n, &i)| of[i] = Some(n));
    let mut said: Vec<Bared> = own.iter().map(|&i| cars[i]).collect();
    for all in &like {
        all.iter().for_each(|&i| of[i] = Some(said.len()));
        said.push(Bared { record: Record { new: mean(all), ..cars[all[0]].record }, ..cars[all[0]] });
    }
    (of, said)
}

/// Puts the numbers and the records of `cars` into the small picture; notes in `was` what
/// was there. `from`, `to`: the time it is to be seen in, from when they were where they
/// are said to be (s).
pub(super) fn put_all(cars: &[Bared], (from, to): (f32, f32), packed: &mut [u64], corner: [f32; 2], blocks: usize, was: &mut Vec<(usize, u64)>) {
    let (numbers, said) = numbers(cars);
    // Where cars are close each first has what is its own for certain; at last each has what is
    // before it for the case that the next picture is late: without a number the snow there
    // would be another one for that time.
    for (over, about) in [((0.0, 0.0), -ABOUT), ((from, to), 0.0), ((from - LATE * 0.25, to + LATE), 0.0)] {
        for (n, c) in numbers.iter().zip(cars).filter_map(|(n, c)| Some(((*n)?, c))).filter(|(_, c)| c.has_its_place()) {
            let mut c = c.over(over.0, over.1);
            c.half[1] += about;
            c.blocks(corner, blocks, |i| {
                if packed[i] & 0x1F == NOBODY {
                    blue(packed, i, n as u64, was);
                }
            });
        }
    }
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

/// Whether this block of the small picture is where records or tiles are.
pub(super) fn is_said(i: usize, blocks: usize) -> bool {
    let ([right, down], [x, y]) = (APART, [i % blocks, i / blocks]);
    // (No other picture has any.)
    if blocks != super::NEAR_SIDE / 4 {
        return false;
    }
    if y == 0 { x < CARS * BLOCKS } else { y <= (TILES / 4 + 1) * down && (x < 2 * right || x >= blocks - 2 * right) }
}

/// How much of the snow goes in a second at this speed.
fn takes(speed: f32) -> f32 {
    if speed > FROM { (TAKES * speed * speed).min(MOST) } else { 0.0 }
}

impl Drive {
    /// `passed` seconds later at this speed; `lies`: how much snow lies on those that stood
    /// all the time; `keeps`: it keeps the pattern it set off with. What is left.
    fn after(&mut self, speed: f32, passed: f32, snowing: bool, lies: f32, keeps: bool) -> f32 {
        self.gone = (self.gone + takes(speed) * passed).min(1.0);
        let more = if speed < STANDS && snowing { 1.0 / GATHERS } else { -2.0 * takes(speed) };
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
        (1.0 - self.gone).max(self.new)
    }

    /// It leans so much that its snow falls off (`over`: 0 to 1). What is left.
    fn falls(&mut self, over: f32, passed: f32) -> f32 {
        let by = over * passed / FALLS_IN;
        (self.gone, self.new) = ((self.gone + by).min(1.0), (self.new - by).max(0.0));
        (1.0 - self.gone).max(self.new)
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
    then: Option<Instant>,
    /// How much snow lies on those that stand (0 to 1).
    lies: f32,
    /// How much a vehicle has that was out since the snow began to fall (0 to 1).
    pub(super) fell: f32,
    /// Whether the pass is told of the nearest for each frame.
    pub(super) tells: bool,
    /// The bubble in which prints stay longer, now and as it was at the last look.
    pub(super) bubble: Bubble,
    was: Bubble,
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
    pub(super) fn clear(&mut self) {
        self.all.clear();
        self.then = None;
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
            (off < far).then_some((*key, off < NEAR))
        };
        let all: Vec<(usize, bool)> = self.all.iter().filter_map(one).collect();
        all.into_iter().for_each(|(key, near)| self.look(base, key, near, false, now));
    }

    /// He slept: on all that stand the snow of the night lies.
    pub(super) fn night(&mut self) {
        for c in self.all.values_mut().filter(|c| c.over == 0.0 && c.speed.is_none_or(|v| v[0].hypot(v[1]) <= STANDS)) {
            (c.drive.gone, c.drive.new, c.left, c.asks) = (0.0, 0.0, 1.0, 0);
        }
    }

    /// Looks at a vehicle, by its wheels' set. `came`: it had come over the snow to where it was first seen, so there is
    /// no more on it than fell since ([`super::marks::Marks::came_there`]).
    pub(super) fn look(&mut self, base: usize, set: usize, near: bool, came: bool, now: u64) {
        if self.all.get(&set).is_some_and(|c| now.saturating_sub(c.looked) < if near { LOOK_NEAR } else { LOOK }) {
            return;
        }
        let Some(c) = self.all.get_mut(&set) else {
            let mut new = || {
                let entity = entity_of(set)?;
                let id = rd::<u32>(entity + 0x9C)?;
                // It may be known already, without its wheels.
                let known = self.all.iter().find(|(_, c)| (c.entity, c.id) == (entity, id)).map(|(key, _)| *key);
                known.and_then(|key| self.all.remove(&key)).or_else(|| Coat::new((entity, id), box_of(base, entity)?, now))
            };
            let mut new = new();
            if let Some(c) = new.as_mut().filter(|c| came && c.whole) {
                c.caught(self.fell);
            }
            self.all.extend(new.map(|c| (set, c)));
            return;
        };
        let Some((m, at)) = pose(c.entity, c.id) else {
            self.all.remove(&set);
            return;
        };
        if came && c.whole {
            c.caught(self.fell);
        }
        let when = Instant::now();
        let away = now.saturating_sub(c.looked) > 1500 || (at[0] - c.at[0]).hypot(at[1] - c.at[1]) > 15.0;
        (c.at, c.looked) = ([at[0], at[1]], now);
        // How far up its top faces: 1 as it stands, 0 on its side.
        let up = m[0][0] * m[1][1] - m[0][1] * m[1][0];
        c.over = ((LEANS - up) / LEANS).clamp(0.0, 1.0);
        let pose = pose_of(&c.sides, &m, at);
        let mid = [pose[0], pose[1]];
        if away {
            // Out of sight for a while, or put elsewhere.
            (c.drive.trail, c.drive.was) = (VecDeque::new(), None);
            if c.drive.then.is_some() {
                c.drive.put(pose);
            }
            c.speed = c.speed.map(|_| [0.0; 2]); // that of then says nothing now
        }
        c.drive.seen(when, pose, c.keeps > 0.0);
        let (since, was) = *c.drive.was.get_or_insert((when, mid));
        let passed = when.duration_since(since).as_secs_f32();
        if passed < LOOK as f32 / 1000.0 * 0.9 {
            return;
        }
        c.drive.was = Some((when, mid));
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
            // One that stands with nobody in it was there before the snow, and has all of it. Any
            // other has what fell since.
            c.asks -= 1;
            if fast > STANDS || !super::player::nobody(base, c.entity) {
                c.asks = 0;
                c.caught(self.fell);
            }
        }
        c.speed = Some(speed);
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

    /// The vehicles near `cam` the drive takes snow from now, the nearest first: for the snow
    /// that is seen to fly off.
    pub(super) fn shedding(&self, cam: [f32; 3], now: u64) -> Vec<Losing> {
        let off = |c: &Coat| (c.at[0] - cam[0]).hypot(c.at[1] - cam[1]);
        let of = |c: &Coat| {
            let speed = c.speed?;
            let loses = (TAKES * (speed[0] * speed[0] + speed[1] * speed[1])).min(MOST) / MOST;
            let takes = speed[0].hypot(speed[1]) > FROM && c.left > 0.0 && now.saturating_sub(c.looked) < 500;
            takes.then_some(Losing { entity: c.entity, id: c.id, sides: c.sides, speed, loses, left: c.left })
        };
        let mut near: Vec<(f32, Losing)> = self.all.values().filter(|c| off(c) < REACH).filter_map(|c| Some((off(c), of(c)?))).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.into_iter().take(MOST_CARS).map(|n| n.1).collect()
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
            if c.speed.is_some_and(|v| v[0].hypot(v[1]) > CREEPS) || c.left.min(self.lies) < SOME {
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
            c.tile.0 = 0;
            return true;
        }
        false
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
    /// there.
    pub(super) fn put_prints(&mut self, cars: &[Bared], now: u64, packed: &mut [u64], blocks: usize, was: &mut Vec<(usize, u64)>) {
        const STAYS: u64 = 0x07FF_07FF;
        for (b, tile) in cars.iter().take(CARS).map(|b| (b, usize::from(b.record.tile))).filter(|b| b.1 != 0) {
            let of = self.all.values_mut().find(|c| (c.entity, c.id) == (b.who.entity, b.who.id));
            let of = of.map_or(&NO_PRINTS[..], |c| c.tile(b.prints, b.record.apart, now, self.bubble));
            // Two at the right edge, then two at the left one.
            let (long, [right, down]) = (TILE[0] / 4, APART);
            let (x, y) = ((tile % 4 * right + blocks - 2 * right) % blocks, tile / 4 * down + 1);
            for (i, block) in of.iter().enumerate() {
                let to = (y + i / long) * blocks + x + i % long;
                was.push((to, packed[to]));
                packed[to] = packed[to] & STAYS | block & !STAYS;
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
        let when = Instant::now();
        let passed = self.then.replace(when).map_or(0.0, |t| when.duration_since(t).as_secs_f32().min(1.0));
        let (was, bubble) = (std::mem::replace(&mut self.was, self.bubble), self.bubble);
        let of = |c: &mut Coat| {
            let speed = c.speed.unwrap_or_default();
            if c.speed.is_some() {
                c.left = c.drive.after(speed[0].hypot(speed[1]), passed, snowing, 1.0, c.keeps > 0.0);
            }
            if c.over > 0.0 {
                c.left = c.drive.falls(c.over, passed);
            }
            // Prints go with their time, or with the last of the snow they are in.
            let (left, at) = (c.left, c.at);
            if was.far > 0.0 || bubble.far > 0.0 {
                c.prints.iter_mut().for_each(|l| l.at = was.stay(l.whose).turn(l.at, bubble.holds(at, is_in(l.at)), bubble.stay(l.whose), now));
            }
            let stay = |l: &Line| Stay([stay(l.whose), bubble.stays.of(l.whose)]);
            c.prints.retain(|l| left > 0.0 && l.used(now, stay(l)) < 1.0);
            if !c.drive.own() && c.prints.is_empty() {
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
            let is = Bared { prints, ..c.shown(&m, at, when) };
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
        for (n, b) in out.iter_mut().take(CARS).filter(|b| b.prints != 0).take(TILES).enumerate() {
            b.record.tile = n as u8 + 1;
        }
        out.retain(|b| b.own || b.record.tile != 0);
        let next = out.iter().skip(SENT).find(|b| needs(b)).map_or(f32::MAX, off);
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
    use super::*;
    use std::time::Duration;

    fn drive() -> Drive {
        Drive { ground: 1.0, ..Drive::default() }
    }

    fn car(at: [f32; 2], turn: f32, record: Record) -> Bared {
        Bared { who: Who::default(), mid: at, aside: [0.0; 2], ahead: [turn.cos(), turn.sin()], half: [2.3, 0.9], speed: [6.0, 8.0], moved: true, blue: NONE, turn, record, laid: [at[0], at[1], turn, 0.0, 0.0, 0.0], keeps: 0.0, own: true, prints: 0, flies: false, above: false, shape: Shape::default() }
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
        put_all(&cars, (-0.03, 0.06), packed, from, super::super::NEAR_SIDE / 4, was);
    }

    #[test]
    fn the_drive_takes_the_snow_off_bit_by_bit() {
        let time = |speed: f32| {
            let mut d = drive();
            (0..100_000).take_while(|_| d.after(speed, 0.1, true, 1.0, false) > 0.0).count() as f32 / 10.0
        };
        assert!((45.0..55.0).contains(&time(14.0)) && (19.0..21.0).contains(&time(40.0)));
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
            all.all.insert(i, Coat { entity: i, id: i as u32, sides: [[0.0; 4]; 2], at: [x, 0.0], looked, speed: Some([speed, 0.0]), over: 0.0, left, asks: 0, whole: false, far: 0.0, keeps: 0.0, drive: drive(), prints: Vec::new(), tile: Default::default() });
        }
        let shed = all.shedding([0.0; 3], 1000);
        assert_eq!(shed.iter().map(|l| l.entity).collect::<Vec<_>>(), [1, 0]);
        assert!(shed[0].loses == 1.0 && (0.3..0.5).contains(&shed[1].loses));
    }

    #[test]
    fn only_the_vehicle_itself_has_less() {
        let b = Bared { ahead: [0.6, 0.8], ..car([10.0, 20.0], 0.0, Record::default()) };
        let (blocks, from) = (64, [0.0, 0.0]);
        let mut packed = vec![0xFFFF_FFFFu64; blocks * blocks];
        packed[5] = 0;
        let kept = packed.clone();
        let mut was = Vec::new();
        b.put(&mut packed, from, blocks, &mut was);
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

    /// Each car near has its number all over it and its record in the first row; all is put back.
    #[test]
    fn cars_have_a_number_and_a_record() {
        let (blocks, from) = (super::super::NEAR_SIDE / 4, [-5060.0, 3000.0]);
        let cars: Vec<Bared> = (0..40).map(|i| car([-5040.0 + (i % 7) as f32 * 9.0, 3020.0 + (i / 7) as f32 * 9.0], i as f32, Record { gone: i as f32 / 40.0, ..Record::default() })).collect();
        let mut packed = vec![0xFFFF_FFFFu64; blocks * blocks];
        packed.iter_mut().enumerate().for_each(|(i, p)| *p ^= (i as u64 % 64) << 5 | (i as u64 % 64) << 21);
        let kept = packed.clone();
        let mut was = Vec::new();
        put_all(&cars, (-0.03, 0.05), &mut packed, from, blocks, &mut was);
        for (n, c) in cars.iter().enumerate() {
            let (x, y) = ((c.mid[0] - from[0]) / (STEP * 4.0), (from[1] + SPAN - c.mid[1]) / (STEP * 4.0));
            let number = packed[y as usize * blocks + x as usize] & 31;
            assert_eq!(number, if n < CARS { n as u64 } else { NOBODY });
            if n < CARS {
                let gone = packed[n * BLOCKS + 1] as u16;
                assert_eq!(unword(gone, 0.0, 1.0), unword(word(n as f32 / 40.0, 0.0, 1.0), 0.0, 1.0));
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
        let (of, said) = numbers(&cars);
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
        let (of, said) = numbers(&cars[..CARS]);
        assert!(said.len() == CARS && of.iter().enumerate().all(|(i, n)| *n == Some(i)));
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

    /// A helicopter on skids has a coat by itself, one with wheels only one, whoever finds it first; it
    /// is followed in the air where its wheels are not, and leaves its snow behind as a car does.
    #[test]
    fn what_has_no_wheels_has_one_coat() {
        let (cam, rotor) = ([0.0, 0.0, 10.0], [[-5.5, -7.0, -1.5, 0.0], [5.5, 5.5, 2.0, 0.0]]);
        let stand = |n: usize| leans(0.0, 0.0, 0.0, [10.0 * n as f32, 0.0, 1.5]);
        let ([skids, _], [wheels, set], [boat, _]) = (there(1, true, rotor, stand(1)), there(2, true, rotor, stand(2)), there(3, false, [[-1.2, -3.5, -0.8, 0.0], [1.2, 3.5, 1.4, 0.0]], stand(1)));
        let mut all = Coats { lies: 1.0, ..Coats::default() };
        let found = [(skids, true), (wheels, true), (boat, false)];
        all.look(0, set, true, false, 1000); // its wheels are found first
        all.found(0, &found, 1000);
        all.found(0, &found, 3000);
        all.look(0, set, true, false, 3000);
        assert!(all.all.len() == 3 && all.all.contains_key(&skids) && all.all.contains_key(&set) && all.all.contains_key(&boat));
        // Without its rotor.
        assert_eq!([all.all[&skids].sides[0][0], all.all[&skids].sides[1][0], all.all[&set].sides[1][1]], [-1.6, 1.6, 5.5]);
        // The other way round: it keeps the coat it has.
        let mut other = Coats { lies: 1.0, ..Coats::default() };
        other.found(0, &found, 1000);
        other.all.get_mut(&wheels).unwrap().drive.gone = 0.25;
        other.look(0, set, true, false, 1100);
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
        let sides = [[-0.9, -2.3, -0.5, 0.0], [0.9, 2.3, 1.0, 0.0]];
        let set = 0x7800_0000usize;
        for (n, says, fell, left) in [(21, [true, true], 0.0, 0.0), (22, [false, true], 0.0, 0.0), (23, [false, false], 0.0, 1.0), (24, [true, true], 0.4, 0.4), (25, [true, true], 1.0, 1.0)] {
            super::super::super::there(set + 8, there(n, false, sides, leans(0.0, 0.0, 0.0, [n as f32, 0.0, 4.0]))[0]);
            let mut all = Coats { lies: 1.0, fell, ..Coats::default() };
            for (i, came) in says.into_iter().enumerate() {
                all.look(0, set, true, came, 1000 + i as u64 * 100);
            }
            assert_eq!(all.all[&set].left, left, "{n}");
            // It fell on it once: what is said again takes nothing.
            let c = all.all.get_mut(&set).unwrap();
            (c.drive.gone, c.drive.new, c.left) = (0.0, 0.0, 1.0);
            all.look(0, set, true, says[1], 1200);
            assert_eq!(all.all[&set].left, 1.0);
            all.all.get_mut(&set).unwrap().caught(0.0);
            all.night();
            assert!(all.all[&set].left == 1.0 && all.all[&set].drive.gone == 0.0);
            all.look(0, set, true, says[1], 1300);
            assert_eq!(all.all[&set].left, 1.0);
        }
        // Not on one that drives.
        let mut all = Coats::default();
        all.all.insert(1, Coat { speed: Some([9.0, 0.0]), ..stands(1, [2.3, 0.9], [0.0; 6]) });
        all.all.get_mut(&1).unwrap().caught(0.2);
        all.night();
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
            cars.iter().for_each(|c| c.put(&mut far, from, super::super::NEAR_SIDE / 4, &mut Vec::new()));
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
            put_all(&cars, (-0.03, 0.05), &mut packed, sheet.from, NEAR_SIDE / 4, &mut Vec::new());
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
                put_all(&cars, (-0.03, 0.05), &mut packed, sheet.from, NEAR_SIDE / 4, &mut Vec::new());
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
        let mut c = Coat { entity: 0, id: 0x2_2345, sides, at: [at[0], at[1]], looked: 0, speed: None, over: 0.0, left: 1.0, asks: 0, whole: false, far: 0.0, keeps: env("KEEPS", 1.0), drive: drive(), prints: Vec::new(), tile: Default::default() };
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
                        put_all(&[b], (-0.03, 0.06), &mut packed, s.from, NEAR_SIDE / 4, &mut Vec::new());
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
        let mut c = Coat { entity, id: 0x2_0000 + entity as u32, sides, at: [pose[0], pose[1]], looked: 1000, speed: Some([0.0; 2]), over: 0.0, left: 1.0, asks: 0, whole: false, far: 0.0, keeps: 0.0, drive: drive(), prints: Vec::new(), tile: Default::default() };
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
        put_all(cars, (-0.03, 0.05), &mut packed, from, blocks, &mut was);
        all.put_prints(cars, now, &mut packed, blocks, &mut was);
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
        Coats { lies: 1.0, ..Coats::default() }.put_prints(&cars, 2000, &mut s.packed, blocks, &mut was);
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
        use super::super::{NEAR_END, NEAR_LOOSE, NEAR_SIDE};
        let mut all = Coats { lies: 1.0, ..Coats::default() };
        let cars: Vec<Bared> = (0..TILES).map(|n| Bared { record: Record { tile: n as u8 + 1, apart: 7, ..Record::default() }, ..car([0.0; 2], 0.0, Record::default()) }).collect();
        let (mut packed, mut was) = (vec![0u64; (NEAR_SIDE / 4).pow(2)], Vec::new());
        all.put_prints(&cars, 1000, &mut packed, NEAR_SIDE / 4, &mut was);
        let mut blocks: Vec<usize> = was.iter().map(|w| w.0).collect();
        blocks.sort_unstable();
        blocks.dedup();
        assert_eq!(blocks.len(), TILES * TILE[0] * TILE[1] / 16);
        for i in blocks {
            assert!(i >= NEAR_SIDE / 4); // the records' row
            for (x, y) in [(0, 0), (4, 0), (0, 4), (4, 4)] {
                // Its corners from the picture's middle, and the nearest place the camera may be at.
                let p = [i % (NEAR_SIDE / 4) * 4 + x, i / (NEAR_SIDE / 4) * 4 + y].map(|v| (v as f32 * STEP - SPAN * 0.5).abs());
                let off = p.map(|v| v - NEAR_LOOSE);
                assert!(p[1] > NEAR_LOOSE && off[0].hypot(off[1]) > NEAR_END + 5.0, "{p:?}");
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
        put_all(&cars, (-0.03, 0.05), &mut s.packed, s.from, blocks, &mut was);
        let numbers: Vec<bool> = s.packed.iter().zip(&packed).map(|(a, b)| a & !0x1F_001F == b & !0x1F_001F).collect();
        all.put_prints(&cars, 1000, &mut s.packed, blocks, &mut was);
        s.put(&was);
        let (mut told, mut under) = ([0; 2], 0);
        for (i, &now) in s.fine.iter().enumerate() {
            let (x, y) = (i % NEAR_SIDE, i / NEAR_SIDE);
            let block = y / 4 * blocks + x / 4;
            let card = unpacked(s.packed[block])[y % 4 * 4 + x % 4];
            assert_eq!(now & 0x7FF, card & 0x7FF);
            if (s.packed[block] ^ packed[block]) & !0x1F_001F != 0 {
                told[usize::from(numbers[block])] += 1;
                assert_eq!(now, card);
            } else {
                under += usize::from(s.packed[block] != packed[block] && now < 0xF800);
                assert_eq!(now & 0xF800, fine[i] & 0xF800);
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
        let kept = all.all[&1].tile.1.as_ptr();
        assert!(bare(&mut all, 5) && all.all[&1].tile.1.as_ptr() == kept);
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
            (0..cars).for_each(|i| (0..64).for_each(|k| assert!(all.takes(&foot(&pose(i), [(k % 16) as f32 * 0.28 - 2.1, (k / 16) as f32 * 0.4 - 0.6, 0.7], 1000)))));
            let t = Instant::now();
            let seen = (0..100).map(|_| seen(&mut all, [0.0; 2], 1000)).last().unwrap();
            let (found, t) = (t.elapsed().as_nanos() / 100, Instant::now());
            let mut put = |anew: bool| {
                if anew {
                    all.all.values_mut().for_each(|c| c.tile.0 = 0);
                }
                all.put_prints(&seen, 1000, &mut packed, super::super::NEAR_SIDE / 4, &mut Vec::new());
            };
            (0..100).for_each(|_| put(true));
            let (anew, t) = (t.elapsed().as_nanos() / 100, Instant::now());
            (0..100).for_each(|_| put(false));
            println!("{} cars with 64 prints each: {} ns in a picture, {anew} ns with all drawn anew, {found} ns to go through all 300", seen.len(), t.elapsed().as_nanos() / 100);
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
            let mut c = Coat { entity: 7, id: 0x2_2345, sides, at: [place[0], place[1]], looked: now, speed: Some([0.0; 2]), over: 0.0, left: 1.0, asks: 0, whole: false, far: 0.0, keeps: 0.0, drive: drive(), prints: Vec::new(), tile: Default::default() };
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
                put_all(&cars, (-0.03, 0.05), &mut packed, sheet.from, NEAR_SIDE / 4, &mut Vec::new());
                all.put_prints(&cars, now, &mut packed, NEAR_SIDE / 4, &mut Vec::new());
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
            all.all.get_mut(&1).unwrap().tile.0 = 0;
            write(&mut all, "old", stands, place, pitch, roll, true, true);
            all.all.get_mut(&1).unwrap().prints = as_new;
            all.all.get_mut(&1).unwrap().tile.0 = 0;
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
