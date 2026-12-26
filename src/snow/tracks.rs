//! Tracks in the snow: where wheels have rolled the snow on the ground is gone.
//!
//! The snow pass multiplies its cover by a ground texture (here the game's white one),
//! laid over a rectangle of the world and clamped at its edges, and near the camera by
//! tiles of cover instead. Both are given pictures of our own, white with the wheels'
//! lines black: a small one round the camera, new each few ms, so that a track ends under
//! its wheel, and a large one for the distance, new a few times a second. A picture is
//! handed to the game as a new texture, the way the game makes its own small ones; the
//! one before is let go of a while later.
//!
//! Feet, paws and bodies take no snow away, they press it down: the small picture says where and
//! how far, and the pass makes that look lower ([`super::patch`]). So do the wheels of a vehicle;
//! the ground is bare only where another one rolls there as well, or the same one once more (or not
//! even there, if the menu says so), and where they spin.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{LazyLock, Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use super::super::builder::fnv1a;
use super::{AREA_FROM, RVA_CITY_AREA, RVA_GROUNDTEX, RVA_SNOWREND, RVA_WHITETEX, rd, wr, wr_const};

#[path = "feet.rs"]
mod feet;
#[path = "hands.rs"]
mod hands;
#[path = "marks.rs"]
mod marks;
#[path = "wind.rs"]
mod wind;
#[path = "coats.rs"]
mod coats;
#[path = "wet.rs"]
mod wet;
#[path = "player.rs"]
mod player;
#[path = "water.rs"]
mod water;
#[path = "soles.rs"]
mod soles;
use coats::Bared;
use soles::{Print, Said, Sole};
pub(super) use wet::Ground;
pub(crate) use wet::{Passed, frame as dry_him};
use wind::Swept;

/// See [`marks::ANEW`].
pub(super) fn stands_anew(slept: bool) {
    marks::ANEW.fetch_add(1, Ordering::Relaxed);
    if slept {
        marks::SLEPT.fetch_add(1, Ordering::Relaxed);
    }
}

/// See [`marks::BEDS`].
pub(super) fn keep_beds_in(file: std::path::PathBuf) {
    let _ = marks::PARKED.set(file.with_extension("parked"));
    let _ = marks::BEDS.set(file);
}

/// The place a vector of the game's says, for [`super::shed`].
pub(super) fn place(v: [f32; 4]) -> [f32; 3] {
    feet::place(v)
}

const RVA_TEXDESC: usize = 0x501_F4A0; // fills a texture description
const RVA_TEXMAKE: usize = 0x520_4E60; // a texture from a picture in memory
const RVA_TEXFREE: usize = 0x4FB_0380; // lets go of a texture
const RVA_BIND: usize = 0x25E_4610; // binds the snow pass's near tiles
const RVA_ROWS: usize = 0xABB_DFE0; // how many vehicles the slots are for
const RVA_SLOTS_PER: usize = 0xABB_DFE4; // component slots of an entity
const RVA_SLOTS: usize = 0xABB_DFF0; // the slots' table
const RVA_WHEELS: usize = 0xABB_E000; // the vehicles' wheel sets
const WHEEL_SLOT: usize = 0x32;

/// A point of the picture (m).
const STEP: f32 = 0.1171875;
/// For each length in the menu (low, normal, high, ultra): how many points the large
/// picture has on its side (240, 360, 480 and 720 m), and how often it is handed over at
/// most (ms).
const LENGTHS: [(usize, u64); 4] = [(2048, 220), (3072, 220), (4096, 280), (6144, 400)];
/// The small picture's points on its side (120 m), how far the camera may be from its
/// middle (m), and how often it is handed over at most (ms). It is used in full up to
/// NEAR_FULL m from the camera and not at all from NEAR_END on.
const NEAR_SIDE: usize = 1024;
const NEAR_SPAN: f32 = NEAR_SIDE as f32 * STEP;
const NEAR_LOOSE: f32 = 6.0;
const EVERY: u128 = 14;
/// The same while all that moves is farther than CALM m from his eyes, or for a print, which is still under
/// its foot (ms).
const EVERY_CALM: u128 = 33;
const CALM: f32 = 25.0;
/// The same while it is where the picture is not used or as far below him, and for tracks that grow old (ms).
const EVERY_OUT: u128 = 100;
const NEAR_FULL: f32 = 35.0;
const NEAR_END: f32 = 50.0;
/// The look's two numbers for that: how fast its use ends with the distance, and from where.
pub(super) const NEAR_LOOK: [f32; 2] = [1.0 / (NEAR_END - NEAR_FULL), 1.0 - NEAR_END / (NEAR_END - NEAR_FULL)];
/// How long a track stays (ms), for each choice in the menu; over the second half of it
/// the snow closes in. While snow falls, a time of its own. The player's choices are "as others",
/// then the same, then one more.
const STAYS: [u64; 5] = [15_000, 30_000, 60_000, 2 * 60_000, 5 * 60_000];
const STAYS_SNOWING: [u64; 7] = [5_000, 10_000, 15_000, 30_000, 60_000, 2 * 60_000, 5 * 60_000];
const STAYS_LONGEST: u64 = 10 * 60_000;
/// What nobody left bares much at once, so it has a time of its own, snow or not.
const STAYS_BARE: [u64; 5] = [30_000, 60_000, 2 * 60_000, 5 * 60_000, STAYS_LONGEST];
/// Wheels that roll take no snow, however many do.
static NEVER_BARE: AtomicBool = AtomicBool::new(false);
static STAY_NOW: [AtomicU64; 3] = [const { AtomicU64::new(STAYS[0]) }; 3];

/// Who left a track. Nobody: an explosion, a fire or the wind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Whose {
    #[default]
    Others,
    Player,
    Nobody,
}

/// How long the tracks of each stay (ms).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stays([u64; 3]);

impl Stays {
    /// As the menu has it.
    fn chosen(to: &Choices) -> Stays {
        let (all, others, yours): (&[u64], _, _) =
            if to.snowing { (&STAYS_SNOWING, to.stay_snowing, to.yours_snowing) } else { (&STAYS, to.stay, to.yours) };
        let others = *all.get(usize::from(others)).unwrap_or(&STAYS[0]);
        let yours = usize::from(yours).checked_sub(1).map_or(others, |i| *all.get(i).unwrap_or(&STAYS_LONGEST));
        Stays([others, yours, *STAYS_BARE.get(usize::from(to.bare)).unwrap_or(&STAYS_BARE[1])])
    }

    fn of(self, whose: Whose) -> u64 {
        self.0[whose as usize]
    }

    fn shorter(self) -> u64 {
        self.0[0].min(self.0[1])
    }

    fn longest(self) -> u64 {
        self.0.into_iter().fold(0, u64::max)
    }
}

/// The same for all.
impl From<u64> for Stays {
    fn from(all: u64) -> Stays {
        Stays([all; 3])
    }
}

/// The bubble about the camera, where all of this stays longer: how far it reaches (m), for each choice in the
/// menu, and how long all stays in it (ms), then the same while snow falls. The small picture is used as far
/// as the second of these.
const RADII: [f32; 4] = [25.0, NEAR_END, 75.0, 100.0];
const STAYS_IN: [u64; 5] = [5 * 60_000, 10 * 60_000, 20 * 60_000, 30 * 60_000, FOR_GOOD];
const STAYS_IN_SNOWING: [u64; 5] = [60_000, 2 * 60_000, 5 * 60_000, 10 * 60_000, FOR_GOOD];
/// Until he leaves: so long that nothing is seen to grow old.
const FOR_GOOD: u64 = 1 << 42;
/// What was in it goes out only so much farther off (m), as the camera moves about him; that is looked at
/// this often (ms).
const ROOM: f32 = 10.0;
const HOLDS: u64 = 500;
/// Where nothing in it grows old, with more than so many lines on a square a new one there is kept only if it
/// took, or pressed, more than this much (of 255) of what snow was left where it lies: soon hardly any does
/// where all drive.
const CROWD: usize = 1000;
const LITTLE: f32 = 30.0;
/// A shoe's print, though, is seen on others: it is kept for another one no farther than the first of these from
/// it (m). And with more than so many of them within the second, as many as can be told apart ([`soles`]), it is
/// for the nearest, with still more for two: so what goes goes about where the foot comes down. Not for the last
/// two, as one of those may be of his other foot.
const ON_IT: [f32; 2] = [0.2, 0.95];
const TRODDEN: [usize; 2] = [32, 40];
/// With more than so many lines of it on a square this many go out, the oldest: the snow closes in on them
/// from then on, bit by bit as farther off.
const MOST_IN: usize = 4000;
const OLDEST: usize = 1000;
/// Where so many lie, a picture (the small one, the large one) draws so many lines anew at a look, each counted
/// in every piece it is in; what else of a part is due comes at the next one.
const AT_A_LOOK: [usize; 2] = [600, 4000];
/// What is in the bubble has the first of these on top of the time it was left at, what is not to come in
/// again the other. As something goes in or out, or stays for another time, so does the time it was left at,
/// so that as much of it is gone as before and it looks the same: that may be long before the game began.
const IN: u64 = 1 << 62;
const OUT: u64 = 1 << 60;

fn is_in(at: u64) -> bool {
    at > IN / 2
}

/// How long something stays (ms): out of the bubble, and in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stay([u64; 2]);

impl From<u64> for Stay {
    fn from(both: u64) -> Stay {
        Stay([both; 2])
    }
}

impl Stay {
    /// When what has this time was left, and how long it stays.
    fn of(self, at: u64) -> (i64, u64) {
        if is_in(at) { (at.wrapping_sub(IN) as i64, self.0[1]) } else { ((at % OUT) as i64, self.0[0]) }
    }

    /// How much of it is gone (from 1 on nothing is left, and less than 0 as it has some time before that).
    fn used(self, at: u64, now: u64) -> f64 {
        let (at, stay) = self.of(at);
        (now as i64 - at) as f64 / stay as f64
    }

    /// Its time from now on, if it is in the bubble (`is`) or not and stays for as long as `to` says.
    fn turn(self, at: u64, is: bool, to: Stay, now: u64) -> u64 {
        let (used, was) = (self.used(at, now), is_in(at));
        let is = is && (was || at < OUT && used < 1.0);
        if is == was && self.0[usize::from(is)] == to.0[usize::from(is)] {
            return at;
        }
        let left = now as i64 - (used * to.0[usize::from(is)] as f64).round() as i64;
        if is { IN.wrapping_add_signed(left) } else { left.max(1) as u64 | if was { 0 } else { at & OUT } }
    }

    /// The same as it goes out for good, and the snow begins to close in on it at the latest now.
    fn goes_out(self, at: u64, now: u64) -> u64 {
        let used = self.used(at, now).clamp(0.5, 1.0);
        (now as i64 - (used * self.0[0] as f64) as i64).max(1) as u64 | OUT
    }
}

/// The bubble: where the camera is, how far it reaches (m; 0: it is off), and how long all stays out of it and
/// in it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Bubble {
    cam: [f32; 2],
    far: f32,
    out: Stays,
    stays: Stays,
}

impl Default for Bubble {
    fn default() -> Bubble {
        Bubble { cam: [0.0; 2], far: 0.0, out: STAYS[0].into(), stays: FOR_GOOD.into() }
    }
}

impl Bubble {
    /// As the menu has it. Nothing goes sooner in it than out of it.
    fn chosen(to: &Choices, cam: [f32; 2], out: Stays) -> Bubble {
        let Some(all) = to.around else { return Bubble { out, ..Bubble::default() } };
        let ([far, stay], times) = (all[usize::from(to.snowing)], if to.snowing { STAYS_IN_SNOWING } else { STAYS_IN });
        let stay = *times.get(usize::from(stay)).unwrap_or(&FOR_GOOD);
        Bubble { cam, far: *RADII.get(usize::from(far)).unwrap_or(&NEAR_END), out, stays: Stays(out.0.map(|o| o.max(stay))) }
    }

    fn stay(&self, whose: Whose) -> Stay {
        Stay([self.out.of(whose), self.stays.of(whose)])
    }

    /// Whether what is there is in it, if it `was` or was not.
    fn holds(&self, p: [f32; 2], was: bool) -> bool {
        let far = if was { self.far + ROOM } else { self.far };
        self.far > 0.0 && (p[0] - self.cam[0]).powi(2) + (p[1] - self.cam[1]).powi(2) < far * far
    }

    fn line(&self, l: &Line) -> bool {
        self.holds([(l.a[0] + l.b[0]) * 0.5, (l.a[1] + l.b[1]) * 0.5], is_in(l.at))
    }

    /// A new line, in the bubble if it is there.
    fn new_line(&self, l: Line, now: u64) -> Line {
        let stay = self.stay(l.whose);
        if l.at != 0 && self.line(&l) { Line { at: stay.turn(l.at, true, stay, now), ..l } } else { l }
    }
}

fn stays() -> Stays {
    Stays(STAY_NOW.each_ref().map(|s| s.load(Ordering::Relaxed)))
}

fn stay(whose: Whose) -> u64 {
    stays().of(whose)
}

/// The camera may be this part of the large picture's side from its middle before it
/// moves on, and while the camera moves, the picture lies this part of it farther ahead.
const LOOSE: f32 = 1.0 / 12.0;
const AHEAD: f32 = 1.0 / 6.0;
/// Towards the large picture's edge the tracks get thinner and end, over this part of it.
const FADE: f32 = 0.05;
/// How the snow pass takes the cover, with the look it is given (LEVEL there): on a road
/// there is no snow under about EDGE, all of it from 0.5 on, and between them it is thin,
/// with the pass' own grain in it. What leans, as a lawn's rough ground, needs more.
const EDGE: f32 = 0.39;
/// At a track's side the cover rises from none to all of it over SOFT m: more than the picture's
/// points are apart, so the edge between them is even to some mm, and about 5 cm farther out on a
/// lawn than on a road.
const SOFT: f32 = 0.2;
/// The same for what is narrower than any wheel, as a print, which is to stay small; and for all in a
/// picture in BC1, which has only four steps of cover in a block and would be no more even for it.
const STEEP: f32 = 0.1;
/// What is pressed has no cover of its own but how far in from its edge a point is: from 0 this half
/// of so many m outside to 1 as far inside. That much wider than the picture's points are apart, the
/// pass finds the edge between them to about a cm, and makes the shape of the snow there out of it.
const PRESS: f32 = 0.25;
/// Half the width (m) of the least that is: of a smaller paw nothing would be seen.
const PRESS_LEAST: f32 = 0.055;
/// Pressed snow is seen only where at least this much of the snow is left (of 255): elsewhere a wheel
/// has been. Where it is pressed to more than half, so much is enough: as the new snow closes in on a bare
/// track, what is there of it lies low.
const LEFT_THERE: u8 = 200;
const LEFT_DEEP: u8 = 128;
/// A helicopter's wind levels what is pressed: nothing of it is left where that left so much of the snow (of
/// 255) or less. (Beside thin snow a dent would end in a square.) And where it left less than the second, the
/// points of the small picture say so: what lies there is thin snow all over.
const LEVELS_OUT: u8 = 225;
const BLEW: u8 = 250;
fn levelled(blown: u8) -> u8 {
    255 - (u16::from(blown.saturating_sub(LEVELS_OUT)) * 255 / u16::from(255 - LEVELS_OUT)) as u8
}
/// There a track is no dent, but has this much cover left in its middle: thinner than what the wind leaves, and
/// not bare. It is as wide as what is pressed by more than the first of these, down to the second.
const THINNEST: u8 = 107;
const THINS: [f32; 2] = [0.4, 0.75];
fn thinned(press: u8) -> u8 {
    let deep = ((f32::from(255 - press) / 255.0 - THINS[0]) / (THINS[1] - THINS[0])).clamp(0.0, 1.0);
    255 - (f32::from(255 - THINNEST) * deep) as u8
}
/// The large picture has no room for how the snow is pressed: a line only one vehicle rolled has this
/// much of it (of 255), and so much is all of the snow for the pass, pressed down.
const ONCE: u8 = 128;
/// The game's own shader knows nothing of that and would show all of the snow there: with it, it is thin snow.
fn once() -> u8 {
    if super::plain() { THINNEST } else { ONCE }
}
/// What a tyre's pattern repeats after (m): the pass draws it. It has it from the points of a wheel's
/// dent, in turns as on a chessboard: one says which way the wheel rolled, in so many steps of a turn, and
/// how far the pattern had come there, in so many steps of its length; the next one how far to the left or
/// right of the tyre's middle it is, in so many steps from ASIDE_MOST m to the one side to as far to the
/// other, and half how wide the tyre is, from NARROW m in five steps of WIDER. That way the pattern goes
/// round a bend with the wheel and has no seam, as the pass goes over from one point to the next. There is
/// room for it, 960 of each, as all of a block has one height and one car's number: its first point keeps
/// them, and says nothing of this. (The pass has these numbers too.)
const TREAD: f32 = 0.07;
const TURN: f64 = 80.0;
const PARTS_OF_IT: f64 = 12.0;
const ASIDE_MOST: f64 = 0.28;
const PLACES: f64 = 192.0;
const NARROW: f32 = 0.08;
const WIDER: f32 = 0.03;
/// What is half as wide as this or wider (m) is two tyres side by side with a gap of twice so much.
const TWIN: f32 = 0.3;
const TWINS_GAP: f32 = 0.03;
/// Lines have it in finer ones: so many to its length.
const FINE: f32 = 128.0;
/// A point with none of it, as a foot's.
const SMOOTH: u32 = u32::MAX;
/// A vehicle is taken to face where it went over the last so many m or so, for its tyres' patterns.
const FACES: f32 = 1.0;
/// The pass sees pressed snow from this much on (its number too), and of what is this wide (half, m) no
/// more than so much at the deepest: once it is filled up from the one to the other nothing is left.
const SEEN: f32 = 0.33;
/// New snow fills it faster at first (the power of how far the time in which it does is over).
const FILLS: f32 = 0.7;
fn deepest(half: f32) -> f32 {
    (0.26 + half * 4.6).min(1.0)
}
/// From the edge to the full cover: this part of it.
const RISE: f32 = 1.0 - EDGE;
/// Half a tyre's width (m), if the game does not say.
const HALF: f32 = 0.13;
/// The same for what has two wheels, and the least: thinner ones the points could not
/// show. And the most.
const HALF_THIN: f32 = 0.075;
const HALF_WIDE: f32 = 0.42;
/// What is wider than a wheel is the ground a car stood on. It is covered again all over at a
/// time, not from its sides: from this much cover to this in its last half, here sooner and
/// there later by that much, by a pattern of the ground.
const STOOD_WIDE: f32 = 0.5;
const COVERED: [f32; 2] = [0.26, 0.62];
const COVERED_BY: f32 = 0.12;
/// A wheel's line is covered so too, from this much to this; from the last of these on it is all of the
/// snow at once. So what two of them bared is pressed snow again here and there, then all over and as wide
/// as it was, before that fills up. From its sides, the hollow would come back later.
const COVERED_AGAIN: [f32; 3] = [0.22, 0.68, 0.42];
/// What an explosion bared has a rough edge: this part of its half width in or out, by a
/// pattern of the ground, and a rise over this many m, so that thin snow is left there.
const ROUGH: f32 = 0.6;
const SOFTER: f32 = 0.8;
const GRAIN: usize = 256;
/// The most lines kept, and squares of ground the wind blew on (10 KB each).
const LINES: usize = 300_000;
const SQUARES: usize = 3000;
/// A line kept is at most this long (m); a wheel's line ends sooner where it bends.
const LONG: f32 = 4.0;
const BEND: f32 = 0.04;
/// A wheel this far on at the next look was put there, not rolled (m).
const JUMP: f32 = 12.0;
/// Entities looked through for wheels at a time, and altogether.
const AT_ONCE: usize = 1024;
const ENTITIES: usize = 0x4000;
/// Vehicles farther than NEAR m are looked at only each so many ticks; with a wheel rolling
/// within CLOSE m the ticks are shorter.
const NEAR: f32 = 80.0;
const CLOSE: f32 = 60.0;
const TURNS: usize = 4;
/// Which vehicles are about is looked up this often (ms).
const FINDS: u64 = 100;
/// The lines kept are found by squares of this size (m), and so much farther out: half a piece of the
/// largest picture and a little.
const SQUARE: f32 = 64.0;
const SLACK: f32 = 6.0;
/// How long a texture is kept once another took its place (ms).
const LINGER: u64 = 600;
/// With more than this many kept, no new one is made. Of the small ones, 2 MB each, about 35 are kept
/// while pictures and frames come as they should.
const MOST_FAR: usize = 8;
const MOST_NEAR: usize = 64;
/// Darner has a new picture some ms after it was told of it ([`tell`]), and until then shows what it had from the
/// same place in memory, or holds the frame up for it. So there a picture is used only so long after it was made,
/// the large one after three times that.
const LATE: Duration = Duration::from_millis(30);
/// A wheel's place in memory is about this far ahead of the car on the screen (s; by how far
/// tracks were off in screenshots). Lines are drawn on by the time the picture takes to make
/// and a quarter of the time to the next, less this, for that picture only: a track that
/// ends a little behind the wheel is under the car, one ahead of it is seen.
const LEAD: f32 = -0.01;
/// How far from the camera wheels are followed (m), for each choice in the menu.
const REACHES: [f32; 5] = [100.0, 200.0, 300.0, 500.0, 700.0];
/// The pictures' green (6 bits, the same all over a block) says how high what was touched there
/// lies: in steps of so many m, beginning again after 63 of them; 63 where nothing was. The
/// ground needs no height; all else has a track only where it is about as high as that.
const STEP_UP: f32 = 0.375;
const NO_HEIGHT: u64 = 63;
/// A line's heights are kept in so many parts of a m.
const PARTS: f32 = 16.0;
/// Heights are known a point farther out than a line's edge, as a card reads a point with its
/// neighbours, and for all the blocks that reach there (points from their middle).
const ROUND: f32 = 1.5 + 2.2;
/// Each wheel's line is kept, but for one that adds nothing to what another wheel of its vehicle
/// left just before, as a rear wheel's on a straight road: that would be twice as many. It adds
/// nothing if it is no more than ASIDE m beside the other, about as high (within APART m), and later
/// by no more than this part of the time they stay, at most this long (ms). All of that is far less
/// than what is seen: what is kept of a track is kept of all of it, or it would be wide here and
/// narrow there.
const ASIDE: f32 = 0.02;
const APART: f32 = 1.5;
const LATER: u64 = 32;
const LATER_MOST: u64 = 10_000;
/// What lies this much higher (m) than something else is another road over it. A block of the pictures
/// has one height, so where both were driven on it has the upper one's tracks alone: those below are
/// hidden there, and if they took turns, all would flicker as cars go by.
const LEVELS: f32 = 2.5;
/// Beside a bench somebody lies on are the prints of his feet, in the same blocks as his own: older ones,
/// and newer ones as he gets up. The ground has all its tracks whatever a block says, but the bench only if
/// that is about its height. So all he leaves there has this for its tread, and its blocks have his height as
/// long as it is there, whatever comes after it. And that is so much less (m) than it is: near enough for the
/// bench, and for a floor under it that is no ground, too. The ground under the bench is to have nothing of
/// him, so in these blocks ([`HIS`]) the points say what they would be without him ([`Sheet::without_him`]),
/// and the pass takes that where the ground is well below him.
const LAIN: [u16; 2] = [1; 2];
const LOWER: f32 = 0.25;
const HIS: u64 = 1 << 63;
/// How a tyre lay where he pressed the snow: not at all; and in the lowest 8 bits how others pressed it.
const UNDER_HIM: u32 = 1 << 31;
fn under_him(tread: u32) -> bool {
    (UNDER_HIM..SMOOTH).contains(&tread)
}
/// Of what a vehicle left just before, so many lines are looked at.
const LEFT: usize = 96;
/// The city's rectangle as the game has it.
const AREA: [f32; 4] = [AREA_FROM[0], AREA_FROM[1], 4608.0, 4096.0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Line {
    a: [f32; 2],
    b: [f32; 2],
    /// When it was rolled; 0 for one drawn now and not kept. (See [`IN`].)
    at: u64,
    /// Half its width (m); less than 0: with a rough edge.
    half: f32,
    /// How high it lies at both ends (see [`high`]).
    z: [i16; 2],
    whose: Whose,
    /// The snow is still there, only pressed down, as under a foot. Else it is gone.
    pressed: bool,
    /// Of a wheel's line, which vehicle rolled it and about how far it had come (see [`Way`]): it only
    /// presses the snow, and takes it where another one lies as well. 0: it takes it at once.
    pass: u16,
    /// And how far its tyre's pattern had come at both ends (see [`FINE`]). Of what is pressed, whether
    /// somebody lies there (see [`LAIN`]) or which shoe trod there (see [`soles::SOLE`]).
    tread: [u16; 2],
}

impl Line {
    /// How far from it anything is changed at most (m).
    fn reach(&self) -> f32 {
        let (side, wide) = if self.pressed || self.pass != 0 {
            (PRESS * 0.5, 1.0)
        } else if self.half < 0.0 {
            (RISE * SOFTER, 1.0 + ROUGH)
        } else {
            (RISE * SOFT, 1.0)
        };
        self.half.abs() * wide + side + (ROUND + 1.0) * STEP
    }

    /// Whether it is the print of a shoe.
    fn is_sole(&self) -> bool {
        self.pressed && self.tread[0] >= soles::SOLE
    }

    /// How much of the time it stays is over (from 1 on nothing is left of it).
    fn used(&self, now: u64, stay: Stay) -> f32 {
        let (at, stay) = stay.of(self.at);
        (now as i64 - at).max(0) as f32 / stay as f32
    }

    /// How much of what it pressed new snow has filled by now (0 to 1).
    fn filled(&self, now: u64, stay: Stay) -> f32 {
        if self.at == 0 { 0.0 } else { (self.used(now, stay) * 2.0 - 1.0).clamp(0.0, 1.0).powf(FILLS) }
    }

    /// Whether it changed next to nothing: it `took` so much ([`Sheet::took`]).
    fn is_little(&self, took: u32) -> bool {
        let (long, wide) = ((self.a[0] - self.b[0]).hypot(self.a[1] - self.b[1]), self.half.abs() * 2.0);
        (took as f32) < LITTLE * (long + wide) * wide / (STEP * STEP)
    }

    /// Whether anything of it may be on a square of the ground, from its south-west corner (m).
    fn reaches(&self, from: [f32; 2], span: f32) -> bool {
        let by = self.reach();
        (0..2).all(|i| self.a[i].max(self.b[i]) + by > from[i] && self.a[i].min(self.b[i]) - by < from[i] + span)
    }
}

/// A height as a line has it.
fn high(z: f32) -> i16 {
    (z * PARTS) as i16
}

/// What a block keeps of the height of what touched it at `when` (ms): of several about as high the
/// greatest is the newest. In the lowest 16 bits the height in the green's steps; 0 is nothing.
fn height_key(z: f32, when: u64) -> u64 {
    when / 64 << 16 | u64::from((z / STEP_UP + 6300.5) as u16)
}

/// The same for what somebody leaves who lies LOWER m over this: it goes before all others, and says over
/// the height how much higher than that he is (cm).
fn his_key(z: f32, when: u64) -> u64 {
    let low = height_key(z, 0);
    let more = (z + LOWER - (low as f32 - 6300.0) * STEP_UP) * 100.0;
    HIS | when / 64 << 22 | (more.round() as u64) << 16 | low
}

/// The green for that.
fn green(key: u64) -> u64 {
    if key & 0xFFFF == 0 { NO_HEIGHT } else { (key & 0xFFFF) % 63 }
}

/// Whether what has the first of these heights lies on another road, over the one of the second.
fn lies_over(a: u64, b: u64) -> bool {
    b & 0xFFFF != 0 && (a & 0xFFFF) as f32 - (b & 0xFFFF) as f32 > LEVELS / STEP_UP
}

/// The first line of wheels at a point: how much cover it leaves there (5 bits, all the picture's red
/// has) and which pass it is of (see [`Way`]).
fn first_of(cover: u16, pass: u16) -> u16 {
    cover << 11 | pass
}
const NO_FIRST: u16 = 31 << 11;

/// A red of 5 bits as a cover.
fn of_red(red: u16) -> u8 {
    ((red * 255 + 15) / 31) as u8
}

/// What a point has: its cover, how it is pressed, the first line there, how the tyre lay, and how shoes
/// pressed it. And one with all the snow.
type Point = (u8, u8, u16, u32, u8);
const UNTOUCHED: Point = (255, 255, NO_FIRST, SMOOTH, 255);

/// What a line drawn only to be seen changed: points and blocks' heights.
#[derive(Default)]
struct Noted {
    points: Vec<(usize, Point)>,
    heights: Vec<(usize, u64)>,
}

/// The picture of the snow's cover: 255 snow, 0 bare. Kept point by point, and packed as the game
/// gets it (BC1, 8 bytes for 4 x 4 points), redone only where it changes.
pub(super) struct Sheet {
    /// The south-west corner (m).
    from: [f32; 2],
    /// Points on its side.
    side: usize,
    /// Towards its edge the tracks end over this part of it.
    fade: f32,
    cover: Vec<u8>,
    /// The first pass of wheels over each point ([`first_of`]). What they leave of the snow is where they
    /// are two: `cover` has the second. So it is the same whichever was drawn first.
    first: Vec<u16>,
    packed: Vec<u64>,
    /// The small one as the game gets it, with a colour for each point (5, 6 and 5 bits, as BC1's two):
    /// with four steps of cover in a block a track's sides are uneven by 3 cm, which is seen from near.
    /// Empty for one the game gets packed: far off that is no more than a pixel, and it is a quarter as
    /// large.
    fine: Vec<u16>,
    /// How the snow there is pressed (see [`PRESS`]; 255: not at all), for that one: the others have no
    /// room for it, and far off it is not seen.
    press: Vec<u8>,
    /// How a tyre lay there, for that one too: the lowest of what all of them have there ([`Lies::at`]), or
    /// [`SMOOTH`].
    tread: Vec<u32>,
    /// The cover a helicopter's wind left there (255: it did not blow), for that one too.
    blown: Vec<u8>,
    /// How shoes pressed it, apart from all else: near the camera their prints are said in words, and nothing is
    /// to be seen of these dents (`told`: that is being done, see [`soles`]).
    sole: Vec<u8>,
    told: bool,
    /// The blocks that are not all snow.
    marked: Vec<bool>,
    /// How high what touched each block lies (see [`height_key`]).
    height: Vec<u64>,
    /// The time now, how long tracks stay, and whether it has any.
    now: u64,
    stays: Stays,
    /// Wheels that roll take no snow in it ([`NEVER_BARE`]).
    never_bare: bool,
    /// The part looked at next, as tracks grow old, and when; so many without delay, as the times
    /// are new.
    part: usize,
    due: u64,
    hurry: usize,
    /// When each piece of a part is to be drawn anew, as something in it looks another way by then.
    dues: Vec<u64>,
    /// The bubble; while it is on, when something drawn in each piece looks another way for certain, and when
    /// each was drawn anew last, as all that has something is looked at in each round then; and a part with
    /// those of its pieces that were too much for one look (a bit for each).
    bubble: Bubble,
    looks: Vec<u64>,
    drawn: Vec<u64>,
    left: (usize, u64),
    /// The parts where new snow closes in on what the wind bared, and when the next of them
    /// is due: what lies thin gets thicker in many small steps.
    closing: VecDeque<usize>,
    soon: u64,
    /// Lines are drawn only within this (points: left, right, top, bottom).
    clip: [usize; 4],
    any: bool,
    /// How much the line that came last took and pressed of the snow (255: all of a point's); as good as all
    /// where that is not known, or nobody asks.
    took: u32,
}

/// See [`Sheet::took`].
const ALL_OF_IT: u32 = u32::MAX / 4;

/// A part is this many pieces across, and the picture is moved on by whole ones.
const PIECES: usize = 8;

/// The least cover at a point this many from the edge: the tracks thin out there.
fn least(i: usize, side: usize, fade: f32) -> u8 {
    let (i, over) = (i.min(side - 1 - i) as f32, side as f32 * fade);
    if i >= over { 0 } else { ((1.0 - i / over).powi(2) * 255.0) as u8 }
}

/// The cover so far out from a track's edge (as a part of the way over which it rises).
fn cover_at(off: f32) -> u8 {
    ((EDGE + off).clamp(0.0, 1.0) * 255.0) as u8
}

/// The same of what is pressed, so many m out from its edge. `left`: how much of it is not filled up
/// by new snow yet, which makes it shallower and narrower.
fn pressed_at(off: f32, left: f32) -> u8 {
    255 - ((0.5 - off / PRESS).clamp(0.0, 1.0) * left * 255.0) as u8
}

/// How a wheel's tyre lies along a line, for its points. It goes by the ground alone, so a point says the
/// same in each picture.
struct Lies {
    /// How many of its vehicle's wheels went there before it.
    behind: u32,
    /// Where the line begins (m), and which way the wheel rolled (east and north), also as points have it.
    from: [f64; 2],
    ahead: [f64; 2],
    turn: f64,
    /// How far the pattern has come there, and how much farther it comes with each m (see [`FINE`]).
    come: f64,
    by: f64,
    /// How wide it is as points have it, and how far beside the wheel's middle its own is (m): 0, but for
    /// two in one.
    wide: f64,
    beside: f64,
}

impl Lies {
    /// None if it goes nowhere.
    fn new(l: &Line) -> Option<Lies> {
        let d = [0, 1].map(|i| f64::from(l.b[i]) - f64::from(l.a[i]));
        let long = d[0].hypot(d[1]);
        let by = f64::from(l.tread[1].wrapping_sub(l.tread[0]) as i16) / long;
        // One that backs up goes over its pattern the other way.
        let ahead = d.map(|v| v / long * by.signum());
        let turn = ahead[1].atan2(ahead[0]) / std::f64::consts::TAU * TURN;
        let (half, beside) = if l.half < TWIN { (l.half, 0.0) } else { ((l.half - TWINS_GAP) * 0.5, (l.half + TWINS_GAP) * 0.5) };
        (long > 0.0).then(|| Lies {
            behind: u32::from(l.pass >> 11),
            from: l.a.map(f64::from),
            ahead,
            turn: turn.round().rem_euclid(TURN),
            come: f64::from(l.tread[0]),
            by: by.abs(),
            wide: f64::from((half - NARROW) / WIDER).round().clamp(0.0, 4.0),
            beside: f64::from(beside),
        })
    }

    /// At a point of the ground (from the map's middle east and north), one or the other kind, pressed so
    /// far ([`pressed_at`]): the green and the blue it has there in the lowest 16 bits, over them how far,
    /// and over that how many wheels went before. Of two wheels that went side by side, some cm apart, as
    /// round a bend, the first has all of its print then, and the other the rest of its own: some of both
    /// would be a muddle.
    fn at(&self, p: [i64; 2], says_way: bool, deep: u8) -> u32 {
        let p = [0, 1].map(|i| (p[i] as f64 + 0.5) * f64::from(STEP) - self.from[i]);
        let says = if says_way {
            let come = self.come + (p[0] * self.ahead[0] + p[1] * self.ahead[1]) * self.by;
            self.turn * PARTS_OF_IT + (come * PARTS_OF_IT / f64::from(FINE)).round().rem_euclid(PARTS_OF_IT)
        } else {
            let left = p[1] * self.ahead[0] - p[0] * self.ahead[1];
            let left = (left - self.beside.copysign(left)) / ASIDE_MOST;
            ((left + 1.0) * 0.5 * (PLACES - 1.0)).round().clamp(0.0, PLACES - 1.0) * 5.0 + self.wide
        } as u16;
        let point = (says & 63) << 5 | coats::EVEN + 1 + (says >> 6);
        self.behind << 24 | u32::from(deep) << 16 | u32::from(point)
    }
}

/// How many parts a picture has across: the small one, with no fading edge, fewer.
fn parts(fade: f32) -> usize {
    if fade == 0.0 { 4 } else { 8 }
}

/// Moves what a square table holds so that what was at (x + dx, y + dy) is at (x, y).
fn shift<T: Copy>(all: &mut [T], side: usize, dx: isize, dy: isize, empty: T) {
    let line = |all: &mut [T], y: usize| {
        let old = y as isize + dy;
        let to = y * side;
        if old < 0 || old >= side as isize {
            return all[to..to + side].fill(empty);
        }
        let (from, by) = (old as usize * side, dx.unsigned_abs().min(side));
        if dx >= 0 {
            all.copy_within(from + by..from + side, to);
            all[to + side - by..to + side].fill(empty);
        } else {
            all.copy_within(from..from + side - by, to + by);
            all[to..to + by].fill(empty);
        }
    };
    // From the side it comes from, so nothing is written over before it was moved.
    if dy >= 0 {
        (0..side).for_each(|y| line(all, y));
    } else {
        (0..side).rev().for_each(|y| line(all, y));
    }
}

/// 4 x 4 points of cover as BC1: two colours (5, 6 and 5 bits), and for each point one of
/// them or one of the two between. The red has the tracks. The ground (roads too) takes it as
/// it is; all else only if the green has its height, so what is tracked under a roof is not
/// on it. The blue is for vehicles (see [`coats`]).
fn pack(points: [u8; 16], green: u64) -> u64 {
    let red = |v: u8| u64::from(red(v)) | green << 5 | 0x1F;
    let (most, least) = (*points.iter().max().unwrap_or(&0), *points.iter().min().unwrap_or(&0));
    let (a, b) = (red(most), red(least));
    let mut out = a | b << 16;
    if a != b {
        let wide = u32::from(most - least);
        for (i, &p) in points.iter().enumerate() {
            // From the darker (0) to the lighter (3), in their order there: this / wide.
            let v = u32::from(p - least) * 3 + wide / 2;
            let step = u32::from(v >= wide) + u32::from(v >= wide * 2) + u32::from(v >= wide * 3);
            out |= [1u64, 3, 2, 0][step as usize] << (32 + i * 2);
        }
    }
    out
}

/// A cover as red, in its place in a colour.
fn red(v: u8) -> u16 {
    red_of(v) << 11
}

fn red_of(v: u8) -> u16 {
    (u16::from(v) * 31 + 127) / 255
}

/// The colours of a block's points, as a card reads them. Those of a cover differ only in the red;
/// others (see [`coats`]) have none in between.
fn unpacked(block: u64) -> [u16; 16] {
    let (a, b) = (block as u16, (block >> 16) as u16);
    let near = |a: u16, b: u16| ((a >> 11) * 2 + (b >> 11) + 1) / 3 << 11 | a & 0x7FF;
    let all = [a, b, near(a, b), near(b, a)];
    std::array::from_fn(|i| all[(block >> (32 + i * 2)) as usize & 3])
}

/// A block with all the snow.
const WHITE: u64 = 0xFFFF_FFFF;

impl Sheet {
    fn new(mid: [f32; 2], side: usize, fade: f32, stays: impl Into<Stays>, now: u64) -> Sheet {
        let (span, blocks) = (side as f32 * STEP, side / 4);
        // Whole points, so lines do not shimmer as the picture moves on.
        let snap = |v: f32| ((v - span * 0.5) / STEP).round() * STEP;
        Sheet {
            from: [snap(mid[0]), snap(mid[1])],
            side,
            fade,
            cover: vec![255; side * side],
            first: vec![NO_FIRST; side * side],
            packed: vec![WHITE; blocks * blocks],
            fine: vec![u16::MAX; if fade == 0.0 { side * side } else { 0 }],
            press: vec![255; if fade == 0.0 { side * side } else { 0 }],
            tread: vec![SMOOTH; if fade == 0.0 { side * side } else { 0 }],
            blown: vec![255; if fade == 0.0 { side * side } else { 0 }],
            sole: vec![255; if fade == 0.0 { side * side } else { 0 }],
            told: false,
            marked: vec![false; blocks * blocks],
            height: vec![0; blocks * blocks],
            now,
            stays: stays.into(),
            never_bare: NEVER_BARE.load(Ordering::Relaxed),
            part: 0,
            due: now,
            hurry: 0,
            dues: vec![u64::MAX; (parts(fade) * PIECES).pow(2)],
            bubble: Bubble::default(),
            looks: vec![0; (parts(fade) * PIECES).pow(2)],
            drawn: vec![0; (parts(fade) * PIECES).pow(2)],
            left: (0, 0),
            closing: VecDeque::new(),
            soon: now,
            clip: [0, side - 1, 0, side - 1],
            any: false,
            took: 0,
        }
    }

    fn span(&self) -> f32 {
        self.side as f32 * STEP
    }

    fn mid(&self) -> [f32; 2] {
        [self.from[0] + self.span() * 0.5, self.from[1] + self.span() * 0.5]
    }

    /// The points of a piece on its side, and how many pieces the picture has across.
    fn piece(&self) -> (usize, usize) {
        let across = parts(self.fade) * PIECES;
        (self.side / across, across)
    }

    /// It is this late, and tracks stay so long: if that is new, all is to be drawn anew.
    fn tell(&mut self, now: u64, stays: Stays) {
        self.now = now;
        let never_bare = NEVER_BARE.load(Ordering::Relaxed);
        if self.stays != stays || self.never_bare != never_bare {
            (self.stays, self.never_bare, self.due, self.hurry) = (stays, never_bare, now, parts(self.fade).pow(2));
            self.dues.fill(0);
        }
    }

    /// The bubble is there.
    fn hold(&mut self, bubble: Bubble) {
        if (self.bubble.far > 0.0) != (bubble.far > 0.0) {
            self.looks.fill(0); // nobody noted it till now
        }
        self.bubble = bubble;
    }

    fn stay(&self, whose: Whose) -> Stay {
        Stay([self.stays.of(whose), self.bubble.stays.of(whose)])
    }

    /// When something looks another way than at a time before, by when it was left and how long it stays: once
    /// the snow closes in, and then in steps of such a `part` of its time.
    fn turns(&self, (at, stay): (i64, u64), since: u64, part: u64) -> u64 {
        let closes = (at + (stay / 2) as i64).max(0) as u64;
        closes.max(since + (stay / part).saturating_sub(self.round() / 2))
    }

    /// The same of what the wind bared on a square: in the bubble that takes long, and its steps are small.
    fn wind_turns(&self, s: &Swept, since: u64) -> u64 {
        let stay = self.stay(Whose::Nobody);
        s.first(self.now, stay).into_iter().flatten().map(|at| self.turns(stay.of(at), since, if is_in(at) { 80 } else { 12 })).min().unwrap_or(u64::MAX)
    }

    /// In what time each part is looked at once: a twelfth of the time the shorter tracks stay,
    /// but no less than this (ms); the large picture takes longer to draw.
    fn round(&self) -> u64 {
        (self.stays.shorter() / 12).max(self.least_round())
    }

    fn least_round(&self) -> u64 {
        if self.fade == 0.0 { 1000 } else { 2500 }
    }

    /// When what was left at `at` (0: just for now) and stays for `stay` looks another way: once
    /// the snow closes in, then in steps of a twelfth of its time; and at the latest when what
    /// stays longest would.
    fn changes(&self, at: u64, stay: u64) -> u64 {
        // A little less, so that it is due when its part is looked at, not one round later.
        let step = |stay: u64| self.now + (stay / 12).saturating_sub(self.round() / 2);
        let (most, closes) = (step(self.stays.longest()), at + stay / 2);
        if at == 0 {
            most
        } else if closes > self.now {
            closes.min(most)
        } else {
            step(stay)
        }
    }

    /// The pieces that have some of these points (left, right, top, bottom) are due then at the latest; in the
    /// bubble's time in each round, and what is drawn there looks another way at `turns`.
    fn note(&mut self, [left, right, top, bottom]: [usize; 4], when: u64, turns: u64) {
        let (size, across) = self.piece();
        let on = self.bubble.far > 0.0;
        let when = if on { self.now } else { when };
        for y in top / size..=bottom / size {
            for due in &mut self.dues[y * across + left / size..=y * across + right / size] {
                *due = when.min(*due);
            }
            if on {
                self.looks[y * across + left / size..=y * across + right / size].iter_mut().for_each(|l| *l = turns.min(*l));
            }
        }
    }

    /// While the bubble is on: takes out of the pieces of a part that have something (`first`: its first one;
    /// `whole`: all are drawn anew, whatever is there) those where all looks as it did when they were drawn.
    /// So what lies about him for long is drawn once. And of too much some is left for the next look.
    fn spare(&mut self, found: &Found, first: [usize; 2], whole: bool, anew: &mut [bool; PIECES * PIECES]) {
        let across = self.piece().1;
        let place = |i: usize| (first[1] + i / PIECES) * across + first[0] + i % PIECES;
        // Whether something in each looks another way by now, and how much there is.
        let (mut turned, mut many) = ([false; PIECES * PIECES], [0; PIECES * PIECES]);
        let mut count = |[x0, x1, y0, y1]: [i32; 4], turns: &dyn Fn(u64) -> u64| {
            let within = |v: i32, i: usize| (v - first[i] as i32).clamp(0, PIECES as i32) as usize;
            for i in (within(y0, 1)..within(y1 + 1, 1)).flat_map(|y| (within(x0, 0)..within(x1 + 1, 0)).map(move |x| y * PIECES + x)) {
                (turned[i], many[i]) = (turned[i] || turns(self.drawn[place(i)]) <= self.now, many[i] + 1);
            }
        };
        for l in &found.lines {
            let time = self.stay(l.whose).of(l.at);
            count(self.pieces_of(l), &|since| if l.at == 0 { u64::MAX } else { self.turns(time, since, 12) });
        }
        for s in found.swept.iter().filter(|s| self.wind_turns(s, 0) != u64::MAX) {
            count(self.pieces(s.corners(), 0.0), &|since| self.wind_turns(s, since));
        }
        for (i, anew) in anew.iter_mut().enumerate().filter(|(_, anew)| **anew && !whole) {
            // Where nothing is any more, something was.
            *anew = turned[i] || many[i] == 0 || self.now >= self.looks[place(i)];
        }
        let (mut all, most) = (0, AT_A_LOOK[usize::from(self.fade > 0.0)]);
        for (i, (anew, many)) in anew.iter_mut().zip(many).enumerate().filter(|(_, (anew, _))| **anew) {
            if all > 0 && all + many > most {
                *anew = false;
                self.left.1 |= 1 << i;
            }
            all += many;
        }
    }

    /// Over how many m the cover rises at the side of a line half as wide as this, and up to how many
    /// times as wide it is.
    fn sides(&self, half: f32) -> (f32, f32) {
        if half < 0.0 {
            (SOFTER, 1.0 + ROUGH)
        } else {
            (if half < HALF_THIN || self.fine.is_empty() { STEEP } else { SOFT }, 1.0)
        }
    }

    /// The pieces a line may reach, counted from the picture's first and beyond it too (left,
    /// right, top, bottom).
    fn pieces_of(&self, l: &Line) -> [i32; 4] {
        self.pieces([l.a, l.b], l.reach())
    }

    /// The same of what is so far about two places.
    fn pieces(&self, [a, b]: [[f32; 2]; 2], by: f32) -> [i32; 4] {
        let size = self.piece().0 as f32 * STEP;
        let (west, north) = (self.from[0], self.from[1] + self.span());
        let piece = |v: f32| (v / size).floor() as i32;
        let ([ax, ay], [bx, by_]) = (a, b);
        [piece(ax.min(bx) - by - west), piece(ax.max(bx) + by - west), piece(north - ay.max(by_) - by), piece(north - ay.min(by_) + by)]
    }

    /// What this line bared is white again all at once: its pieces are drawn anew within a second.
    fn again(&mut self, l: &Line) {
        let across = self.piece().1 as i32;
        let [left, right, top, bottom] = self.pieces_of(l).map(|v| v.clamp(-1, across));
        for y in top.max(0)..=bottom.min(across - 1) {
            for at in (left.max(0)..=right.min(across - 1)).map(|x| (y * across + x) as usize) {
                (self.dues[at], self.looks[at]) = (0, 0);
                (self.due, self.hurry) = (self.due.min(self.now), parts(self.fade).pow(2));
            }
        }
    }

    /// Looks at the next part once it is time, for its tracks to grow old, and draws those of its
    /// pieces anew where something looks another way by now. `found` gives what is about a square
    /// (from its south-west corner, its side). Whether anything changed.
    fn refresh(&mut self, found: impl FnOnce([f32; 2], f32) -> Found) -> bool {
        let across = parts(self.fade);
        if !self.any {
            return false;
        }
        let (part, left) = std::mem::take(&mut self.left);
        let (part, whole) = if left != 0 {
            (part, false)
        } else if self.now >= self.due {
            self.due = self.now + if self.hurry > 0 { self.least_round() } else { self.round() } / (across * across) as u64;
            self.part = (self.part + 1) % (across * across);
            self.hurry = self.hurry.saturating_sub(1);
            (self.part, false)
        } else if self.now >= self.soon && let Some(part) = self.closing.pop_front() {
            (part, true)
        } else {
            return false;
        };
        let ((size, wide), side, row) = (self.piece(), self.side, self.side / 4);
        // Its first piece, and which of them are drawn anew.
        let first = [part % across * PIECES, part / across * PIECES];
        let mut anew: [bool; PIECES * PIECES] =
            std::array::from_fn(|i| if left != 0 { left >> i & 1 != 0 } else { whole || self.now >= self.dues[(first[1] + i / PIECES) * wide + first[0] + i % PIECES] });
        if !anew.contains(&true) {
            return false;
        }
        // The points of a piece (left, right, top, bottom).
        let points = |i: usize| {
            let at = [first[0] + i % PIECES, first[1] + i / PIECES].map(|v| v * size);
            [at[0], at[0] + size - 1, at[1], at[1] + size - 1]
        };
        let (n, [left, _, top, _]) = (size * PIECES, points(0));
        let corner = [self.from[0] + left as f32 * STEP, self.from[1] + (side - top - n) as f32 * STEP];
        let found = found(corner, n as f32 * STEP);
        if found.by.is_some_and(|b| (b.out, b.stays) != (self.stays, self.bubble.stays)) {
            return false; // they go by other times by now, of which this picture is still to be told
        }
        if self.bubble.far > 0.0 {
            self.left.0 = part;
            self.spare(&found, first, whole, &mut anew);
            if !anew.contains(&true) {
                return false;
            }
        }
        for (i, [left, _, top, _]) in (0..anew.len()).filter(|&i| anew[i]).map(|i| (i, points(i))) {
            for y in top..top + size {
                self.cover[y * side + left..y * side + left + size].fill(255);
                self.first[y * side + left..y * side + left + size].fill(NO_FIRST);
                if !self.fine.is_empty() {
                    self.press[y * side + left..y * side + left + size].fill(255);
                    self.blown[y * side + left..y * side + left + size].fill(255);
                    self.tread[y * side + left..y * side + left + size].fill(SMOOTH);
                    self.sole[y * side + left..y * side + left + size].fill(255);
                }
            }
            for by in top / 4..(top + size) / 4 {
                let at = by * row + left / 4..by * row + (left + size) / 4;
                self.marked[at.clone()].fill(false);
                self.height[at].fill(0);
            }
            let at = (first[1] + i / PIECES) * wide + first[0] + i % PIECES;
            (self.dues[at], self.looks[at], self.drawn[at]) = (u64::MAX, u64::MAX, self.now);
        }
        if anew.contains(&false) {
            let last = [first[0] + PIECES - 1, first[1] + PIECES - 1].map(|v| v as i32);
            for l in &found.lines {
                let [x0, x1, y0, y1] = self.pieces_of(l);
                for y in y0.max(first[1] as i32)..=y1.min(last[1]) {
                    for x in x0.max(first[0] as i32)..=x1.min(last[0]) {
                        let i = (y as usize - first[1]) * PIECES + x as usize - first[0];
                        if anew[i] {
                            self.clip = points(i);
                            self.mark(l, None);
                        }
                    }
                }
            }
            for i in (0..anew.len()).filter(|&i| anew[i]) {
                self.clip = points(i);
                for s in &found.swept {
                    self.sweep(s, false);
                }
            }
        } else {
            self.clip = [left, left + n - 1, top, top + n - 1];
            for l in &found.lines {
                self.mark(l, None);
            }
            for s in &found.swept {
                self.sweep(s, false);
            }
        }
        let stay = self.stay(Whose::Nobody);
        self.closing.retain(|p| *p != part);
        if found.swept.iter().any(|s| s.closing(self.now, stay)) {
            self.closing.push_back(part);
        }
        self.soon = self.now + stay.0[0] / 80 / self.closing.len().max(1) as u64;
        self.clip = [0, side - 1, 0, side - 1];
        let mut changed = false;
        for [left, right, top, bottom] in (0..anew.len()).filter(|&i| anew[i]).map(points) {
            for by in top / 4..=bottom / 4 {
                for bx in left / 4..=right / 4 {
                    let i = by * row + bx;
                    let was = self.packed[i];
                    let points = if self.marked[i] {
                        self.pack_block(bx, by)
                    } else {
                        self.packed[i] = WHITE;
                        self.spread(bx, by, false)
                    };
                    changed |= points || self.packed[i] != was;
                }
            }
        }
        changed
    }

    /// Whether `to` is this far from its middle.
    fn off(&self, to: [f32; 2], by: f32) -> bool {
        let m = self.mid();
        (to[0] - m[0]).abs() > by || (to[1] - m[1]).abs() > by
    }

    /// Has the picture lie around `mid` with what was found there: moved on if it can be.
    fn lay(sheet: &mut Option<Sheet>, mid: [f32; 2], side: usize, fade: f32, now: u64, found: &Found) {
        let told = |s: &mut Sheet| if let Some(by) = found.by { (s.tell(now, by.out), s.hold(by)).0 };
        if let Some(s) = sheet.as_mut().filter(|s| s.side == side) {
            s.now = now;
            told(s);
            if s.move_to(mid, found) {
                return;
            }
        }
        // Not two of them at once, even for a moment: the largest is 146 MB.
        *sheet = None;
        let mut s = Sheet::new(mid, side, fade, stays(), now);
        told(&mut s);
        (s.looks.fill(u64::MAX), s.drawn.fill(now)).0; // all of it is drawn now
        s.draw_all(found.lines.iter().copied(), &found.swept);
        *sheet = Some(s);
    }

    /// Draws many lines and squares; each block is packed once, at the end.
    fn draw_all(&mut self, lines: impl Iterator<Item = Line>, swept: &[Arc<Swept>]) {
        for l in lines {
            self.mark(&l, None);
        }
        for s in swept {
            self.sweep(s, false);
        }
        let row = self.side / 4;
        self.packed.fill(WHITE);
        self.fine.fill(u16::MAX);
        for i in 0..self.packed.len() {
            if self.marked[i] {
                self.pack_block(i % row, i / row);
            }
        }
    }

    /// Moves the picture to lie around `mid`: what it still covers is kept, and of `found`
    /// only what reaches where it did not is drawn. False if nothing of it stays.
    fn move_to(&mut self, mid: [f32; 2], found: &Found) -> bool {
        let (side, row, was, (size, across)) = (self.side, self.side / 4, self.mid(), self.piece());
        // By whole pieces, east and south; then in blocks.
        let by = [mid[0] - was[0], was[1] - mid[1]].map(|v| (v / (STEP * size as f32)).round());
        if by.iter().any(|v| v.abs() >= across as f32) {
            return false;
        }
        shift(&mut self.dues, across, by[0] as isize, by[1] as isize, u64::MAX);
        shift(&mut self.looks, across, by[0] as isize, by[1] as isize, u64::MAX);
        shift(&mut self.drawn, across, by[0] as isize, by[1] as isize, self.now);
        if self.hurry > 0 {
            self.hurry = parts(self.fade).pow(2); // those still to be drawn anew lie elsewhere now
        }
        let by = by.map(|v| v * (size / 4) as f32);
        let (dx, dy) = (by[0] as isize, by[1] as isize);
        self.from = [self.from[0] + by[0] * 4.0 * STEP, self.from[1] - by[1] * 4.0 * STEP];
        shift(&mut self.cover, side, dx * 4, dy * 4, 255);
        shift(&mut self.first, side, dx * 4, dy * 4, NO_FIRST);
        shift(&mut self.marked, row, dx, dy, false);
        shift(&mut self.height, row, dx, dy, 0);
        // The strips it did not cover before (m): west to east, south to north.
        let (f, span) = (self.from, self.span());
        let strip = |from: f32, by: f32| if by > 0.0 { [from + span - by, from + span] } else { [from, from - by] };
        let (x, y) = (strip(f[0], by[0] * 4.0 * STEP), strip(f[1], -by[1] * 4.0 * STEP));
        let on = |l: &Line, i: usize, s: [f32; 2]| l.a[i].max(l.b[i]) + l.reach() > s[0] && l.a[i].min(l.b[i]) - l.reach() < s[1];
        let lines = found.lines.iter().copied().filter(|l| on(l, 0, x) || on(l, 1, y));
        if self.fade == 0.0 {
            // A block is the same wherever it lies.
            shift(&mut self.packed, row, dx, dy, WHITE);
            if !self.fine.is_empty() {
                shift(&mut self.fine, side, dx * 4, dy * 4, u16::MAX);
                shift(&mut self.press, side, dx * 4, dy * 4, 255);
                shift(&mut self.blown, side, dx * 4, dy * 4, 255);
                shift(&mut self.tread, side, dx * 4, dy * 4, SMOOTH);
                shift(&mut self.sole, side, dx * 4, dy * 4, 255);
            }
            for l in lines {
                self.draw_noting(&l, None);
            }
            for s in &found.swept {
                self.sweep(s, true);
            }
        } else {
            self.draw_all(lines, &found.swept);
        }
        true
    }

    /// From here on it goes to the game in blocks, as the large one.
    fn in_blocks(&mut self) {
        (self.fine, self.press, self.tread, self.blown, self.sole) = Default::default();
        let row = self.side / 4;
        for i in (0..row * row).filter(|&i| self.marked[i]).collect::<Vec<_>>() {
            self.pack_block(i % row, i / row);
        }
    }

    /// Draws a wheel's line as it comes; whether anything changed.
    fn draw(&mut self, l: &Line) -> bool {
        // Of one that may lie partly outside it is not known.
        self.took = if self.bubble.far > 0.0 && ![l.a, l.b].iter().any(|p| self.off(*p, self.span() * 0.5 - 1.0)) { 0 } else { ALL_OF_IT };
        self.draw_noting(&self.bubble.new_line(*l, self.now), None)
    }

    /// As [`Self::draw`]; what was there goes to `was`, for [`Self::undo`].
    fn draw_noting(&mut self, l: &Line, was: Option<&mut Noted>) -> bool {
        let Some([cols, rows, bared_cols, bared_rows]) = self.mark(l, was) else { return false };
        for by in rows[0]..=rows[1] {
            for bx in cols[0]..=cols[1] {
                // Of the blocks about it only the height may be another one, or whose that is.
                let bared = bared_cols[0] <= bx && bx <= bared_cols[1] && bared_rows[0] <= by && by <= bared_rows[1];
                let i = by * (self.side / 4) + bx;
                if bared || self.packed[i] >> 5 & 63 != green(self.height[i]) || self.height[i] & HIS != 0 {
                    self.pack_block(bx, by);
                }
            }
        }
        true
    }

    /// What a point has.
    fn point(&self, i: usize) -> Point {
        let of = |all: &[u8]| all.get(i).copied().unwrap_or(255);
        (self.cover[i], of(&self.press), self.first[i], self.tread.get(i).copied().unwrap_or(SMOOTH), of(&self.sole))
    }

    fn set(&mut self, i: usize, (cover, press, first, tread, sole): Point) {
        (self.cover[i], self.first[i]) = (cover, first);
        if let (Some(p), Some(t), Some(s)) = (self.press.get_mut(i), self.tread.get_mut(i), self.sole.get_mut(i)) {
            (*p, *t, *s) = (press, tread, sole);
        }
    }

    /// A block's points as the snow fell: what was there lies below what is drawn now.
    fn clear(&mut self, block: usize, mut was: Option<&mut Noted>) {
        let (side, row) = (self.side, self.side / 4);
        let at = (block / row * side + block % row) * 4;
        for i in (0..16).map(|i| at + i / 4 * side + i % 4) {
            let had = self.point(i);
            if had != UNTOUCHED {
                if let Some(was) = &mut was {
                    was.points.push((i, had));
                }
                self.set(i, UNTOUCHED);
            }
            self.blown.get_mut(i).into_iter().for_each(|b| *b = 255);
        }
        self.marked[block] = true;
    }

    /// Marks a line in the cover only; if it changed anything, the blocks (first and last
    /// column, first and last row) whose height it may have, and those whose cover.
    fn mark(&mut self, l: &Line, mut was: Option<&mut Noted>) -> Option<[[usize; 2]; 4]> {
        // The snow closes in on an old one, till nothing is left.
        let (at, stay) = self.stay(l.whose).of(l.at);
        let age = if l.at == 0 { 0 } else { (self.now as i64 - at).max(0) as u64 };
        let (time, at) = ((at, stay), at.max(0) as u64);
        if age >= stay || l.pressed && self.fine.is_empty() {
            return None;
        }
        let (rough, whole) = (l.half < 0.0 && !l.pressed, l.half.abs());
        let rolled = l.pass != 0 && !l.pressed;
        let late = (age as f32 / stay as f32 * 2.0 - 1.0).max(0.0);
        let stood = !rough && !l.pressed && whole > STOOD_WIDE;
        let (soft, wide) = self.sides(l.half);
        // A softer side reaches farther out where more cover is needed, on a lawn: there it is to end as
        // a steep one does, with nothing left.
        let more = if stood || rough { 0.0 } else { (soft - STEEP) * 0.3 };
        let half = if l.pressed { whole.max(PRESS_LEAST) } else { whole * (1.0 - late * if stood { 0.1 } else { 1.1 }) - late * more };
        let half = if rolled { whole } else { half };
        let [from, by, all] = if rolled { COVERED_AGAIN } else { [COVERED[0], COVERED[1], 2.0] };
        let covered = if (stood || rolled) && late > 0.0 { from + (by - from) * late } else { 0.0 };
        // In points, x east, y south (the picture's first row is the north edge).
        let side = self.side;
        let to = |p: [f32; 2]| [(p[0] - self.from[0]) / STEP - 0.5, (self.from[1] + self.span() - p[1]) / STEP - 0.5];
        let (a, b) = (to(l.a), to(l.b));
        let reach = if l.pressed { half + PRESS * 0.5 } else { half * wide + RISE * soft } / STEP;
        let reach = if rolled { reach.max((half + PRESS * 0.5) / STEP) } else { reach };
        // Where this picture lies in the pattern of the ground.
        let grain = [self.from[0], self.from[1] + self.span()].map(|v| (v / STEP).round() as i64);
        let [west, east, north, south] = self.clip.map(|v| v as f32);
        let (column, line) = (|v: f32| v.clamp(west, east) as usize, |v: f32| v.clamp(north, south) as usize);
        let (x0, x1) = (a[0].min(b[0]) - reach, a[0].max(b[0]) + reach + 1.0);
        let (y0, y1) = (a[1].min(b[1]) - reach, a[1].max(b[1]) + reach + 1.0);
        if reach <= 0.0 || x1 + ROUND < west || y1 + ROUND < north || x0 - ROUND > east || y0 - ROUND > south {
            return None;
        }
        let d = [b[0] - a[0], b[1] - a[1]];
        let len2 = d[0] * d[0] + d[1] * d[1];
        let long = len2.sqrt();
        let mut changed = false;
        let (left, right, top, bottom) = (column(x0), column(x1), line(y0), line(y1));
        // The heights, a little farther out than its edge; whether something lies over it or below it.
        let (mut below, mut above) = (false, false);
        let (far, near) = (reach + ROUND, half.max(0.0) * wide / STEP + ROUND - 1.5);
        let (x0, x1) = (a[0].min(b[0]) - far, a[0].max(b[0]) + far);
        let (y0, y1) = (a[1].min(b[1]) - far, a[1].max(b[1]) + far);
        let (cols, rows) = ([column(x0) / 4, column(x1) / 4], [line(y0) / 4, line(y1) / 4]);
        let lain = l.pressed && l.tread == LAIN;
        let z = l.z.map(|z| f32::from(z) / PARTS - if lain { LOWER } else { 0.0 });
        let (over, reach2, half2) = (if len2 > 0.0 { 1.0 / len2 } else { 0.0 }, far * far, near * near);
        for by in rows[0]..=rows[1] {
            for bx in cols[0]..=cols[1] {
                let p = [bx as f32 * 4.0 + 1.5 - a[0], by as f32 * 4.0 + 1.5 - a[1]];
                let t = ((p[0] * d[0] + p[1] * d[1]) * over).clamp(0.0, 1.0);
                let q = [p[0] - d[0] * t, p[1] - d[1] * t];
                let off = q[0] * q[0] + q[1] * q[1];
                if off >= reach2 {
                    continue;
                }
                let block = by * (side / 4) + bx;
                let (z, had) = (z[0] + (z[1] - z[0]) * t, self.height[block]);
                let key = if lain { his_key(z, at) } else { height_key(z, if off < half2 { at } else { 0 }) };
                if lies_over(had, key) {
                    below = true;
                    continue;
                }
                if lies_over(key, had) {
                    self.clear(block, was.as_deref_mut());
                    (above, changed) = (true, true);
                } else if key <= had {
                    continue;
                }
                if green(key) != green(had) {
                    self.marked[block] = true;
                    changed = true;
                }
                if let Some(was) = &mut was {
                    was.heights.push((block, had));
                }
                self.height[block] = key;
            }
        }
        // What the new snow adds there.
        let again = |v: u8, x: usize, y: usize| {
            if covered == 0.0 {
                return v;
            }
            let by = covered + COVERED_BY * grain_at(grain[0] + x as i64, grain[1] - y as i64);
            let by = if by < all { by } else { 1.0 };
            v.max((by.clamp(0.0, 1.0) * 255.0) as u8)
        };
        let lies = if rolled && !self.tread.is_empty() { Lies::new(l) } else { None };
        // The first of the new snow is seen least: more of it goes in then.
        let left_of_it = 1.0 - late.powf(FILLS) * (1.0 - SEEN / deepest(half));
        for y in top..=bottom {
            // Where this row is within reach of the line drawn on both ways.
            let (mut u, mut v) = (x0, x1);
            if d[1].abs() > 0.01 {
                let (mid, by) = (a[0] + (y as f32 - a[1]) * d[0] / d[1], reach * long / d[1].abs());
                (u, v) = (u.max(mid - by), v.min(mid + by + 1.0));
            }
            if u > v || v < west || u > east {
                continue;
            }
            for x in column(u)..=column(v) {
                let p = [x as f32 - a[0], y as f32 - a[1]];
                let t = if len2 > 0.0 { ((p[0] * d[0] + p[1] * d[1]) / len2).clamp(0.0, 1.0) } else { 0.0 };
                let q = [p[0] - d[0] * t, p[1] - d[1] * t];
                let off = q[0] * q[0] + q[1] * q[1];
                if off >= reach * reach {
                    continue;
                }
                let i = y * side + x;
                let had = self.point(i);
                if had.0 == 0 && (had.1 == 0 || self.press.is_empty()) {
                    continue; // nothing is left to take or to press
                }
                if below && lies_over(self.height[y / 4 * (side / 4) + x / 4], height_key(z[0] + (z[1] - z[0]) * t, 0)) {
                    continue;
                }
                let off = off.sqrt() * STEP;
                let mut to = had;
                if l.pressed {
                    let deep = pressed_at(off - half, left_of_it);
                    if l.is_sole() {
                        to.4 = to.4.min(deep);
                    } else {
                        if lain && deep < 255 && to.3 == SMOOTH {
                            to.3 = UNDER_HIM | u32::from(to.1);
                        } else if !lain && under_him(to.3) {
                            to.3 = UNDER_HIM | (to.3 & 255).min(u32::from(deep));
                        }
                        to.1 = to.1.min(deep);
                    }
                } else if rolled {
                    let deep = pressed_at(off - half, left_of_it);
                    to.1 = to.1.min(deep);
                    if let Some(lies) = lies.as_ref().filter(|_| deep < 255) {
                        to.3 = to.3.min(lies.at([grain[0] + x as i64, grain[1] - 1 - y as i64], (x + y) % 2 == 0, deep));
                    }
                    let c = red(again(cover_at((off - half) / soft), x, y)) >> 11;
                    let (first, its) = (to.2 >> 11, to.2 & 0x7FF);
                    if self.never_bare || same_pass(its, l.pass) {
                        to.2 = first_of(c.min(first), if c < first { l.pass & 0x7FF } else { its });
                    } else if c < first {
                        (to.0, to.2) = (to.0.min(of_red(first)), first_of(c, l.pass & 0x7FF));
                    } else {
                        to.0 = to.0.min(of_red(c));
                    }
                } else {
                    let half = if rough { half * (1.0 + ROUGH * grain_at(grain[0] + x as i64, grain[1] - y as i64)) } else { half };
                    to.0 = to.0.min(again(cover_at((off - half) / soft), x, y));
                }
                if self.press.is_empty() {
                    to.1 = had.1; // nothing is kept of it, so it is no change
                }
                if to != had {
                    let pressed = |p: Point| u32::from(p.1.min(p.4));
                    self.took = self.took.saturating_add(u32::from(had.0 - to.0) + pressed(had) - pressed(to) + u32::from(of_red(had.2 >> 11) - of_red(to.2 >> 11)));
                    if let Some(was) = &mut was {
                        was.points.push((i, had));
                    }
                    self.set(i, to);
                    self.marked[y / 4 * (side / 4) + x / 4] = true;
                    changed = true;
                }
            }
        }
        self.any |= changed;
        let points = [left.min(cols[0] * 4), right.max(cols[1] * 4), top.min(rows[0] * 4), bottom.max(rows[1] * 4)];
        // Also where all was bare already: what bared it may go before this does.
        self.note(points, self.changes(at, stay), if l.at == 0 { u64::MAX } else { self.turns(time, self.now, 12) });
        changed.then_some(if above { [cols, rows, cols, rows] } else { [cols, rows, [left / 4, right / 4], [top / 4, bottom / 4]] })
    }

    /// Draws what the wind left on a square of the ground; whether anything changed. `pack`:
    /// the blocks that did are packed at once.
    fn sweep(&mut self, s: &Swept, pack: bool) -> bool {
        // The picture's south-west corner and its northern edge, in points of the ground.
        let (side, row) = (self.side as i64, self.side / 4);
        let [west, south] = self.from.map(|v| (v / STEP).round() as i64);
        let [left, right, top, bottom] = self.clip.map(|v| v as i64);
        let at = s.at.map(i64::from);
        let (x0, x1) = ((at[0] - west).max(left), (at[0] - west + wind::SIDE as i64 - 1).min(right));
        // The square's rows go north, the picture's south.
        let north = south + side - 1;
        let (y0, y1) = ((north - at[1] - wind::SIDE as i64 + 1).max(top), (north - at[1]).min(bottom));
        if x0 > x1 || y0 > y1 {
            return false;
        }
        let (now, stay) = (self.now, self.stay(Whose::Nobody));
        let mut any = false;
        let mut changed = [false; wind::SIDE / 4 + 1];
        let first = x0 as usize / 4;
        for y in y0..=y1 {
            let (ty, tx) = ((north - y - at[1]) as usize, |x: i64| (x + west - at[0]) as usize);
            let (y, to) = (y as usize, (at[0] - west) as isize);
            s.row(ty, tx(x0)..tx(x1) + 1, now, stay, |x, v, when, z| {
                let x = (x as isize + to) as usize;
                let (i, block) = (y * side as usize + x, y / 4 * row + x / 4);
                // Where wheels bared more, it still says that it blew there, to what they pressed.
                let (cover, blown) = (v < self.cover[i], self.blown.get(i).is_some_and(|b| v < *b));
                if cover || blown {
                    let (key, had) = (height_key(z, when), self.height[block]);
                    if lies_over(had, key) {
                        return;
                    }
                    if lies_over(key, had) {
                        self.clear(block, None);
                        self.height[block] = key;
                    }
                    self.cover[i] = v.min(self.cover[i]);
                    if blown {
                        self.blown[i] = v;
                    }
                    changed[x / 4 - first] = true;
                    self.marked[block] = true;
                    // What wheels and feet touched is as high as they say: the wind only knows it about.
                    let had = self.height[block];
                    self.height[block] = had.max(if had & 0xFFFF == 0 { key } else { key & !0xFFFF | had & 0xFFFF });
                }
            });
            if y % 4 == 3 || y as i64 == y1 {
                for (i, c) in changed.iter_mut().enumerate().filter(|(_, c)| **c) {
                    (*c, any) = (false, true);
                    if pack {
                        self.pack_block(first + i, y / 4);
                    }
                }
            }
        }
        self.any |= any;
        let when = self.changes(s.first(now, stay)[0].unwrap_or(0), stay.0[0]);
        self.note([x0, x1, y0, y1].map(|v| v as usize), when, if self.bubble.far > 0.0 { self.wind_turns(s, now) } else { 0 });
        any
    }

    /// Packs a block; towards the picture's edge its tracks thin out, and the outermost
    /// points are snow: beyond the picture they are repeated. As [`Self::spread`] says.
    fn pack_block(&mut self, bx: usize, by: usize) -> bool {
        let (side, fade) = (self.side, self.fade);
        let mut points = [0; 16];
        for (y, to) in points.chunks_exact_mut(4).enumerate() {
            let at = (by * 4 + y) * side + bx * 4;
            to.copy_from_slice(&self.cover[at..at + 4]);
            if self.fine.is_empty() {
                // No room for what is only pressed: there it is a little less snow.
                let once = once();
                for (to, first) in to.iter_mut().zip(&self.first[at..at + 4]) {
                    *to = (*to).min(once + (u16::from(of_red(first >> 11)) * u16::from(255 - once) / 255) as u8);
                }
            }
        }
        // By its point nearest to the edge: most blocks are too far from it.
        if [bx, by].iter().any(|b| least((b * 4).min(side - 4 - b * 4), side, fade) > 0) {
            for (i, p) in points.iter_mut().enumerate() {
                *p = (*p).max(least(bx * 4 + i % 4, side, fade)).max(least(by * 4 + i / 4, side, fade));
            }
        }
        let i = by * (side / 4) + bx;
        self.packed[i] = pack(points, green(self.height[i]));
        self.spread(bx, by, false)
    }

    /// Gives a block's points in the small picture their colours: the cover as it is, all else as the
    /// block has it, but where the wind blew the green is 32 more (of 64, beginning again); or all as the
    /// block has it (`whole`), where that is no cover. Where the snow is pressed the red says how, and the
    /// blue that it does; in a wheel's dent the green and the blue say how its tyre lay, but for the block's
    /// first point, which the pass has its height and its car's number from. Whether any is another one now.
    fn spread(&mut self, bx: usize, by: usize, whole: bool) -> bool {
        if self.fine.is_empty() {
            return false;
        }
        let (at, packed) = ((by * self.side + bx) * 4, self.packed[by * (self.side / 4) + bx]);
        let line = |y: usize| at + y * self.side..at + y * self.side + 4;
        let colours = if whole {
            unpacked(packed)
        } else {
            let mut points = [0; 16];
            points.chunks_exact_mut(4).enumerate().for_each(|(y, to)| to.copy_from_slice(&self.cover[line(y)]));
            let (mut colours, key) = ([0; 16], self.height[by * (self.side / 4) + bx]);
            for (i, c) in colours.iter_mut().enumerate() {
                let of = line(i / 4).start + i % 4;
                let (cover, press) = self.seen(of, self.press[of].min(if self.told { 255 } else { self.sole[of] }));
                let how = red(press);
                *c = if how != red(255) && (cover >= LEFT_THERE || press < 128 && cover >= LEFT_DEEP) {
                    // Where no tyre was, it is smooth.
                    how | match self.tread[of] {
                        _ if i == 0 => packed as u16 & 0x7E0 | coats::pressed(packed as u16 & 0x1F),
                        UNDER_HIM.. => packed as u16 & 0x7E0 | coats::EVEN,
                        tread => tread as u16,
                    }
                } else {
                    // The first two, and about somebody who lies those below them, say other things.
                    let blew = if self.blown[of] < BLEW && i > 1 && (i / 2 != 2 || key & HIS == 0) { 32 << 5 } else { 0 };
                    red(cover) | packed as u16 & 0x1F | (packed as u16 & 0x7E0).wrapping_add(blew) & 0x7E0
                };
            }
            if key & HIS != 0 {
                self.without_him(at, packed as u16, (key >> 16 & 63) as u16, &mut colours);
            }
            colours
        };
        colours.chunks_exact(4).enumerate().fold(false, |any, (y, of)| {
            let was = &mut self.fine[line(y)];
            let other = *was != *of;
            was.copy_from_slice(of);
            any | other
        })
    }

    /// The cover a point of the small picture is to have, and how the snow there is pressed (`press`: by what
    /// lies on it), with what the wind left of both.
    fn seen(&self, at: usize, press: u8) -> (u8, u8) {
        let level = levelled(self.blown[at]);
        (if level == 255 { self.cover[at].min(thinned(press)) } else { self.cover[at] }, press.max(level))
    }

    /// In a block about somebody who lies some greens say more than its height, which the pass only needs
    /// once: on top of that, beginning again after 64. The second point's: how much higher he lies (cm). That
    /// of a point he pressed: what is there without him. 3 to 10: so much cover, from 16 on in twos; 13 to
    /// 28: pressed by others, by its red in 15 steps, the last for not at all. The first two have no room for
    /// it: the ones below say it for them, or the same as for themselves, and 30 more. What a tyre says of a
    /// point stays. `at`: the block's first point; `block`: its height and its car's number, as a colour has them.
    fn without_him(&self, at: usize, block: u16, higher: u16, colours: &mut [u16; 16]) {
        let (blue, none) = (colours.map(|c| c & 0x1F), block & 0x1F);
        let of = |i: usize| at + i / 4 * self.side + i % 4;
        // Others may have pressed it as far.
        let others = |i: usize| (self.tread[of(i)] as u8).min(self.sole[of(i)]);
        let his = |i: usize| {
            let (press, tread) = (self.press[of(i)], self.tread[of(i)]);
            blue[i] == if i == 0 { coats::pressed(none) } else { coats::EVEN } && under_him(tread) && red(press) < red(others(i))
        };
        let says = |i: usize| {
            let (cover, press) = self.seen(of(i), others(i));
            match (red(press) >> 11, red(cover) >> 11) {
                (how, _) if how < 31 && (cover >= LEFT_THERE || press < 128) => 13 + (how * 15 + 15) / 31,
                (_, 31) => 28,
                (_, cover) => 3 + (cover - 16) / 2,
            }
        };
        let with = |c: u16, more: u16| c & !0x7E0 | (block >> 5 & 63) + more << 5 & 0x7E0;
        for i in 2..16 {
            let above = i / 2 == 2 && his(i - 4);
            if his(i) {
                colours[i] = with(colours[i], says(i) + if above { 30 } else { 0 });
            } else if above && blue[i] == none {
                colours[i] = with(colours[i], says(i - 4) + 30);
            }
        }
        // It goes before what a tyre says there, but where he pressed no point of it, or next to it.
        if (16..31).contains(&blue[1]) {
            let [x, y] = [at % self.side, at / self.side].map(|v| v.saturating_sub(1)..(v + 5).min(self.side));
            if !y.flat_map(|y| x.clone().map(move |x| y * self.side + x)).any(|i| under_him(self.tread[i])) {
                return;
            }
            colours[1] = colours[1] & !0x1F | coats::EVEN;
        }
        colours[1] = with(colours[1], higher);
    }

    /// The prints of shoes near the camera are said in words for one picture (see [`soles`]): gives what the
    /// words' places had.
    fn say(&mut self, all: &Said) -> Vec<(usize, u16)> {
        let (side, row) = (self.side, self.side / 4);
        let block = |i: usize| i / side / 4 * row + i % side / 4;
        // Where the wind left thin snow, and about somebody who lies, the points have other things to say: a print
        // there is the dent that is seen farther off, as a whole.
        let taken = |i: usize| self.blown[i] < BLEW || self.height[block(i)] & HIS != 0;
        let (dents, told): (Vec<&Print>, Vec<_>) = all.prints.iter().partition(|p| p.names.iter().any(|n| taken(n.0)));
        let was: Vec<(usize, u8)> = dents.iter().flat_map(|p| &p.dent).map(|&i| (i, self.press[i])).collect();
        was.iter().for_each(|&(i, press)| self.press[i] = press.min(self.sole[i]));
        self.told = true;
        all.blocks.iter().for_each(|&i| _ = self.spread(i % row, i / row, false));
        self.told = false;
        was.into_iter().rev().for_each(|(i, press)| self.press[i] = press);
        let pressed = |c: u16| (coats::EVEN..coats::NOBODY as u16).contains(&(c & 31));
        let lies_by = |b: usize| (0..9).any(|k| self.height.get((b + k / 3 * row + k % 3).wrapping_sub(row + 1)).is_some_and(|h| h & HIS != 0));
        for &(i, name, under) in told.iter().flat_map(|p| &p.names) {
            // Not where much of the snow is gone, or pressed by others: what is not to be seen of that goes. Nor
            // below a block's first two, if they are pressed, beside who lies: there it would be for these.
            let goes = red_of(if under && !pressed(self.fine[i]) { LEFT_DEEP } else { LEFT_THERE });
            let theirs = i % 4 < 2 && i / side % 4 == 1 && pressed(self.fine[i - side]) && lies_by(block(i));
            if self.fine[i] >> 11 > goes && !theirs {
                self.fine[i] = name;
            }
        }
        all.words.iter().map(|&(i, word)| (i, std::mem::replace(&mut self.fine[i], word))).collect()
    }

    /// Takes that out again.
    fn unsay(&mut self, all: &Said, was: Vec<(usize, u16)>) {
        let row = self.side / 4;
        was.into_iter().for_each(|(i, c)| self.fine[i] = c);
        all.blocks.iter().for_each(|&i| _ = self.spread(i % row, i / row, false));
    }

    /// What is told of vehicles was put into some blocks for one picture (`was`: what they had, see
    /// [`coats`]): into the small one's points too. Where only the blue is another one, a vehicle's
    /// number, the cover is still there; a record and prints are none.
    fn put(&mut self, was: &[(usize, u64)]) {
        let row = self.side / 4;
        for &(i, had) in was {
            // A record's or a tile's is all of it, also where it is as the ground's there: that may be pressed, which only
            // the points know, and the tracks 60 m away were on the roofs here.
            self.spread(i % row, i / row, (self.packed[i] ^ had) & !0x1F_001F != 0 || coats::is_said(i, row));
        }
    }

    /// Takes it out again.
    fn take_out(&mut self, was: Vec<(usize, u64)>) {
        let row = self.side / 4;
        for (i, had) in was.into_iter().rev() {
            self.packed[i] = had;
            self.spread(i % row, i / row, false);
        }
    }

    /// Puts back what lines drawn with [`Self::draw_noting`] changed.
    fn undo(&mut self, was: Noted) {
        let (mut blocks, row) = (HashSet::new(), self.side / 4);
        for (at, h) in was.heights.into_iter().rev() {
            self.height[at] = h;
            blocks.insert((at % row, at / row));
        }
        for (at, had) in was.points.into_iter().rev() {
            self.set(at, had);
            blocks.insert((at % self.side / 4, at / self.side / 4));
        }
        for (bx, by) in blocks {
            self.pack_block(bx, by);
        }
    }
}

/// A pattern of soft lumps of this size, -1 to 1, that repeats after `whole` (both ways).
fn lumps(at: [usize; 2], whole: [usize; 2], size: [usize; 2], seed: u32) -> f32 {
    let chance = |x: usize, y: usize| {
        let mut n = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
        n = (n ^ n >> 15).wrapping_mul(0x2C1B_3C6D);
        n = (n ^ n >> 12).wrapping_mul(0x297A_2D39);
        ((n ^ n >> 15) & 0xFFFF) as f32 / 32767.5 - 1.0
    };
    let ease = |i: usize| {
        let t = (at[i] % size[i]) as f32 / size[i] as f32;
        t * t * (3.0 - 2.0 * t)
    };
    let (u, v) = (ease(0), ease(1));
    let on = |i: usize, j: usize| chance((at[0] / size[0] + i) % (whole[0] / size[0]), (at[1] / size[1] + j) % (whole[1] / size[1]));
    (on(0, 0) * (1.0 - u) + on(1, 0) * u) * (1.0 - v) + (on(0, 1) * (1.0 - u) + on(1, 1) * u) * v
}

/// A row of the pattern of the ground, -1 to 1, by the pictures' points: repeats every 30 m.
fn grain_row(y: i64) -> &'static [f32] {
    static ALL: LazyLock<Vec<f32>> = LazyLock::new(|| {
        // Lumps of 1.9 m, 0.9 m, 0.5 m and 0.2 m.
        let of = |i: usize, size: usize| lumps([i % GRAIN, i / GRAIN], [GRAIN; 2], [size; 2], size as u32);
        (0..GRAIN * GRAIN).map(|i| (of(i, 16) * 0.6 + of(i, 8) * 0.5 + of(i, 4) * 0.4 + of(i, 2) * 0.25).clamp(-1.0, 1.0)).collect()
    });
    let y = y.rem_euclid(GRAIN as i64) as usize;
    &ALL[y * GRAIN..(y + 1) * GRAIN]
}

/// The pattern of the ground at one of the pictures' points.
fn grain_at(x: i64, y: i64) -> f32 {
    grain_row(y)[x.rem_euclid(GRAIN as i64) as usize]
}

/// Which vehicle rolls, and how far it has come: its wheels go over the same ground one behind the
/// other, and that is one pass. Its way is in stretches longer than it is, its trailer too, and than any
/// line of its wheels. So what two of them roll at a place in passing is of the same stretch or of the next
/// one, and where it comes back after two of them that is another pass.
///
/// And how its tyres' patterns lie. All its wheels go by how far it has come itself and how far ahead on
/// it they are, so on a straight road the pattern of a wheel falls into that of the one before it, after
/// any bend, too: only one is seen, and nothing changes when one of the two lines is not kept.
#[derive(Clone, Copy)]
struct Way {
    /// 1 to 31, then again from 1: those about at a time are others.
    vehicle: u16,
    /// The stretch, 0 to 63, and what it has come of it (m).
    stretch: u16,
    gone: f32,
    /// Where it faces (0, 0: not known yet), and how far the pattern had come (m) where the map begins if
    /// it had always gone that way.
    ahead: [f32; 2],
    from: f64,
    /// 1, or -1 as it backs up.
    back: f32,
}

impl Way {
    fn new(n: u32) -> Way {
        Way { vehicle: (n % 31) as u16 + 1, stretch: (n * 7 % 64) as u16, gone: 0.0, ahead: [0.0; 2], from: 0.0, back: 1.0 }
    }

    /// Its wheels went from the first to the second of each of these: it faces that way now, or away from
    /// it, as it backs up.
    fn turn(&mut self, steps: &[[[f32; 2]; 2]]) {
        let sum = |of: &dyn Fn(&[[f32; 2]; 2], usize) -> f32| [0, 1].map(|i| steps.iter().map(|s| of(s, i)).sum::<f32>() / steps.len().max(1) as f32);
        let (by, mid) = (sum(&|s, i| s[1][i] - s[0][i]), sum(&|s, i| (s[0][i] + s[1][i]) * 0.5));
        let (long, had) = (by[0].hypot(by[1]), self.ahead);
        if long < 0.01 {
            return;
        }
        let new = had == [0.0; 2];
        let back = if by[0] * had[0] + by[1] * had[1] < 0.0 { -1.0 } else { 1.0 };
        let part = if new { 1.0 } else { (long / FACES).min(1.0) };
        let to = [0, 1].map(|i| had[i] + (by[i] / long * back - had[i]) * part);
        let to = to.map(|v| v / to[0].hypot(to[1]));
        if !new {
            // It turns about its middle: there the pattern is as far as it was.
            self.from -= (0..2).map(|i| f64::from(mid[i]) * (f64::from(to[i]) - f64::from(had[i]))).sum::<f64>();
        }
        (self.ahead, self.back) = (to, back);
    }

    /// As [`Self::pass`], with how many of its wheels, which are at these places, go before the one here
    /// over it (5 bits: 0 to 7, and 8 more for what is pulled).
    fn pass_of(&self, at: [f32; 2], all: impl Iterator<Item = [f32; 2]>, pulled: bool) -> u16 {
        let on = |p: [f32; 2]| (p[0] * self.ahead[0] + p[1] * self.ahead[1]) * self.back;
        let before = all.filter(|p| on(*p) > on(at) + 0.5).count().min(7) as u16;
        (before + u16::from(pulled) * 8) << 11 | self.pass()
    }

    /// How far a tyre's pattern has come where its wheel is now (see [`FINE`]).
    fn tread(&self, at: [f32; 2]) -> u16 {
        let along = f64::from(at[0]) * f64::from(self.ahead[0]) + f64::from(at[1]) * f64::from(self.ahead[1]) + self.from;
        (along * f64::from(FINE / TREAD)).rem_euclid(65536.0) as u16
    }

    /// It goes on by so much; its wheels are up to `long` m apart.
    fn on(&mut self, by: f32, long: f32) {
        self.gone += by;
        let whole = long + LONG.max(by) + 1.0;
        if self.gone >= whole {
            (self.gone, self.stretch) = (self.gone - whole, (self.stretch + 1) % 64);
        }
    }

    /// As lines have it (11 bits, never 0).
    fn pass(&self) -> u16 {
        self.vehicle << 6 | self.stretch
    }
}

/// Whether two lines are of one pass of a vehicle, whichever of its wheels each is of.
fn same_pass(a: u16, b: u16) -> bool {
    (a ^ b) & 0x7C0 == 0 && (a.wrapping_sub(b).wrapping_add(1) & 63) <= 2
}

/// One wheel as last seen.
struct Wheel {
    /// Where its line, not yet kept, began.
    from: [f32; 2],
    at: [f32; 2],
    /// The heights of both.
    z: [i16; 2],
    seen: u64,
    /// Half its width (m); less than 0: with a rough edge.
    half: f32,
    /// Whose its vehicle is.
    whose: Whose,
    /// The pass its line is of.
    pass: u16,
    /// How far its tyre's pattern had come at both, and comes on with each m lately (see [`FINE`]).
    tread: [u16; 2],
    comes: f32,
    /// How much of the snow its line took ([`Sheet::took`]).
    took: u32,
    /// When it is asked next whether it spins, since when it does (0: it does not), and where and when it
    /// last cleared the ground without rolling on.
    asks: u64,
    spins: u64,
    dug: Option<([f32; 2], u64)>,
    /// Where it was at the last looks (up to 80 ms back), for its speed.
    trail: VecDeque<([f32; 2], Instant)>,
}

impl Wheel {
    fn new(at: [f32; 2], z: i16, seen: u64, half: f32) -> Wheel {
        Wheel { from: at, at, z: [z; 2], seen, half, whose: Whose::Others, pass: 0, tread: [0; 2], comes: 0.0, took: 0, asks: 0, spins: 0, dug: None, trail: VecDeque::new() }
    }

    /// Its step to `to`, which it was not told of yet, as a line.
    fn step(&mut self, to: [f32; 2], z: i16, now: u64, way: &Way, pass: u16) -> Line {
        if self.from == self.at {
            self.tread = [way.tread(self.at); 2]; // it only stood there yet, maybe before its vehicle's way was known
        }
        let tread = [self.tread[1], way.tread(to)];
        self.comes = f32::from(tread[1].wrapping_sub(tread[0]) as i16) / (to[0] - self.at[0]).hypot(to[1] - self.at[1]).max(0.01);
        Line { a: self.at, b: to, at: now, half: self.half, z: [self.z[1], z], whose: self.whose, pressed: false, pass, tread }
    }

    fn look(&mut self, at: [f32; 2], when: Instant) {
        self.trail.push_back((at, when));
        while self.trail.len() > 2 && when.duration_since(self.trail[0].1).as_millis() > 80 {
            self.trail.pop_front();
        }
    }

    /// From where its line ends to where it will be once the picture is seen.
    fn ahead(&self, lead: f32) -> Option<Line> {
        let (&(a, t0), &(b, t1)) = (self.trail.front()?, self.trail.back()?);
        let took = t1.duration_since(t0).as_secs_f32();
        if took < 0.02 {
            return None;
        }
        let by = [(b[0] - a[0]) / took * lead, (b[1] - a[1]) / took * lead];
        let to = [b[0] + by[0], b[1] + by[1]];
        let tread = [self.tread[1], self.tread[1].wrapping_add_signed((self.comes * (to[0] - self.at[0]).hypot(to[1] - self.at[1])) as i16)];
        (0.03..8.0).contains(&by[0].hypot(by[1])).then_some(Line { a: self.at, b: to, at: 0, half: self.half, z: [self.z[1]; 2], whose: self.whose, pressed: false, pass: self.pass, tread })
    }

    /// Rolls on to `to`; the line up to here if it ends now, as it is long enough or bends.
    fn roll(&mut self, to: [f32; 2], z: i16, now: u64) -> Option<Line> {
        let (had, step) = ([self.at[0] - self.from[0], self.at[1] - self.from[1]], [to[0] - self.at[0], to[1] - self.at[1]]);
        let (long, far) = (had[0].hypot(had[1]), step[0].hypot(step[1]));
        let bend = (had[0] * step[1] - had[1] * step[0]).abs() > BEND * long * far;
        let back = had[0] * step[0] + had[1] * step[1] < 0.0;
        let ends = long > 0.0 && (bend || back || long + far > LONG);
        let ended = ends.then_some(Line { a: self.from, b: self.at, at: now, half: self.half, z: self.z, whose: self.whose, pressed: false, pass: self.pass, tread: self.tread });
        if ends {
            (self.from, self.z[0], self.tread[0]) = (self.at, self.z[1], self.tread[1]);
        }
        (self.at, self.z[1]) = (to, z);
        ended
    }

    /// Whether it digs now, as it `spins` (m/s, if that is known) faster than it goes and has for a while; it
    /// is asked for that only now and then.
    fn digs(&mut self, now: u64, spins: impl Fn() -> Option<f32>) -> bool {
        if now >= self.asks {
            self.asks = now + SPIN_LOOKS;
            self.spins = if spins().is_some_and(|by| by >= SPINS) { if self.spins == 0 { now } else { self.spins } } else { 0 };
        }
        self.spins != 0 && now - self.spins >= SPIN_FOR
    }

    /// From here on its line is of another kind; the one up to here.
    fn begins(&mut self) -> Option<Line> {
        let before = self.rest();
        (self.from, self.z[0], self.tread[0], self.took) = (self.at, self.z[1], self.tread[1], 0);
        before
    }

    /// What it clears where it spins and stays: once at a place, and again before that gets old.
    fn dig(&mut self, ahead: [f32; 2], now: u64) -> Option<Line> {
        let there = self.dug.is_some_and(|(at, when)| (at[0] - self.at[0]).hypot(at[1] - self.at[1]) < 0.04 && now < when + DIGS_AGAIN);
        if there {
            return None;
        }
        self.dug = Some((self.at, now));
        let end = |by: f32| [self.at[0] + ahead[0] * by, self.at[1] + ahead[1] * by];
        Some(Line { a: end(-DIG_LONG), b: end(DIG_LONG), at: now, half: self.half, z: [self.z[1]; 2], whose: self.whose, pressed: false, pass: 0, tread: [0; 2] })
    }

    /// Its vehicle is this one's from now on; what is to be kept of what it left before.
    fn taken(&mut self, whose: Whose, now: u64) -> Option<Line> {
        if self.whose == whose {
            return None;
        }
        let before = self.rest();
        *self = Wheel { whose, pass: self.pass, tread: [self.tread[1]; 2], ..Wheel::new(self.at, self.z[1], now, self.half) };
        before
    }

    /// The line that has not ended yet.
    fn rest(&self) -> Option<Line> {
        (self.from != self.at).then_some(Line { a: self.from, b: self.at, at: self.seen, half: self.half, z: self.z, whose: self.whose, pressed: false, pass: self.pass, tread: self.tread })
    }
}

/// Whether all of a line lies in what these, of other wheels of its vehicle, left just before, in the
/// same pass: in another one it takes the snow those only pressed.
fn adds_nothing<'a>(l: &Line, others: impl Iterator<Item = &'a Line> + Clone, stays: Stays) -> bool {
    let later = (stays.of(l.whose) / LATER).min(LATER_MOST);
    let there = |p: [f32; 2], o: &Line| {
        let (d, q) = ([o.b[0] - o.a[0], o.b[1] - o.a[1]], [p[0] - o.a[0], p[1] - o.a[1]]);
        let len2 = d[0] * d[0] + d[1] * d[1];
        let t = if len2 > 0.0 { ((q[0] * d[0] + q[1] * d[1]) / len2).clamp(0.0, 1.0) } else { 0.0 };
        (q[0] - d[0] * t).hypot(q[1] - d[1] * t) + l.half <= o.half + ASIDE
    };
    let high = |o: &Line| f32::from((o.z[0] - l.z[0]).abs().max((o.z[1] - l.z[1]).abs())) <= APART * PARTS;
    let others = others.filter(|o| o.whose == l.whose && same_pass(o.pass, l.pass) && l.at.saturating_sub(o.at) <= later && high(o));
    (0..5).all(|i| {
        let t = i as f32 * 0.25;
        let p = [l.a[0] + (l.b[0] - l.a[0]) * t, l.a[1] + (l.b[1] - l.a[1]) * t];
        others.clone().any(|o| there(p, o))
    })
}

/// The lines and the squares the wind blew on about a place.
#[derive(Default)]
struct Found {
    lines: Vec<Line>,
    swept: Vec<Arc<Swept>>,
    /// While the bubble is on, by which times their own are.
    by: Option<Bubble>,
}

/// The lines kept, by squares of the ground, and what the wind bared, for both pictures.
#[derive(Default)]
struct Store {
    squares: HashMap<[i32; 2], Vec<Line>>,
    /// How many: the player's, and all else before.
    count: [usize; 2],
    swept: HashMap<[i32; 2], Arc<Swept>>,
    /// Those the large picture does not have yet.
    fresh: Vec<Line>,
    fresh_swept: HashSet<[i32; 2]>,
    /// The bubble and how long all stays, when that was last looked at, and how many lines are in it.
    bubble: Bubble,
    held: u64,
    inside: usize,
}

impl Store {
    fn square(p: [f32; 2]) -> [i32; 2] {
        p.map(|v| (v / SQUARE).floor() as i32)
    }

    fn add(&mut self, l: Line) {
        // As new as it is, if it came since the last look at what is in it.
        let now = if (self.held..self.held + HOLDS * 2).contains(&l.at) { l.at } else { self.held };
        let l = self.bubble.new_line(l, now);
        self.squares.entry(Store::square(l.b)).or_default().push(l);
        self.fresh.push(l);
        self.count[usize::from(l.whose == Whose::Player)] += 1;
    }

    fn all(&self) -> usize {
        self.count[0] + self.count[1]
    }

    /// Whether a line comes into the bubble where many lie already.
    fn crowded(&self, l: &Line) -> bool {
        self.bubble.line(l) && self.squares.get(&Store::square(l.b)).is_some_and(|v| v.len() > CROWD)
    }

    /// The prints of shoes no farther than that (m) from a place, the newest of each square first.
    fn soles(&self, mid: [f32; 2], by: f32, now: u64) -> Vec<Sole> {
        let [lo, hi] = [-by, by].map(|by| Store::square(mid.map(|v| v + by)));
        let all = (lo[0]..=hi[0]).flat_map(|x| (lo[1]..=hi[1]).filter_map(move |y| self.squares.get(&[x, y])));
        all.flat_map(|v| v.iter().rev())
            .filter(|l| l.is_sole() && (l.b[0] - mid[0]).powi(2) + (l.b[1] - mid[1]).powi(2) < by * by)
            .filter_map(|l| Sole::of(l, l.filled(now, self.bubble.stay(l.whose))))
            .collect()
    }

    /// Whether the new print of a shoe is to be kept, if it changed too `little` for others to be: takes out the
    /// one it is kept for (see [`ON_IT`]).
    fn makes_room(&mut self, l: &Line, little: bool) -> bool {
        let Some(v) = self.squares.get_mut(&Store::square(l.b)) else { return true };
        let off = |o: &Line| (o.b[0] - l.b[0]).hypot(o.b[1] - l.b[1]);
        let mut about: Vec<(f32, usize)> = v.iter().enumerate().filter(|(_, o)| o.is_sole()).map(|(i, o)| (off(o), i)).collect();
        let last = about.len().saturating_sub(2);
        let many = about.iter().filter(|(off, _)| *off < ON_IT[1]).count();
        about.truncate(last);
        about.retain(|(off, _)| *off < ON_IT[usize::from(!little)]);
        about.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        about.truncate(TRODDEN.iter().filter(|t| many > **t).count().max(usize::from(little)));
        // From the back, so that the others stay where they are.
        about.sort_unstable_by_key(|(_, i)| std::cmp::Reverse(*i));
        for (_, i) in &about {
            self.count[usize::from(v.remove(*i).whose == Whose::Player)] -= 1;
        }
        !little || !about.is_empty()
    }

    fn by(&self) -> Option<Bubble> {
        (self.bubble.far > 0.0).then_some(self.bubble)
    }

    /// The bubble is there now, and all stays so long: what came into it or went out of it goes by the other
    /// time from now on, and so do the oldest of too many.
    fn hold(&mut self, to: Bubble, now: u64) {
        let was = std::mem::replace(&mut self.bubble, to);
        (self.held, self.inside) = (now, 0);
        if was.far == 0.0 && to.far == 0.0 {
            return;
        }
        // Of the squares only these have lines that are in it, or are to be; but other times are for all.
        let others = (was.out, was.stays) != (to.out, to.stays);
        let about = [was, to].map(|b| [-1.0, 1.0].map(|by| Store::square(b.cam.map(|v| v + by * (b.far + ROOM + JUMP)))));
        let within = |at: &[i32; 2]| others || about.iter().any(|[lo, hi]| (0..2).all(|i| (lo[i]..=hi[i]).contains(&at[i])));
        for v in self.squares.iter_mut().filter(|(at, _)| within(at)).map(|(_, v)| v) {
            v.iter_mut().for_each(|l| l.at = was.stay(l.whose).turn(l.at, to.line(l), to.stay(l.whose), now));
            let mut all = v.iter().filter(|l| is_in(l.at)).count();
            if all > MOST_IN {
                // Those that came first are first; the player's go last.
                let (his, rest): (Vec<&mut Line>, Vec<_>) = v.iter_mut().filter(|l| is_in(l.at)).partition(|l| l.whose == Whose::Player);
                rest.into_iter().chain(his).take(OLDEST).for_each(|l| l.at = to.stay(l.whose).goes_out(l.at, now));
                all -= OLDEST;
            }
            self.inside += all;
        }
        let [from, stay] = [was, to].map(|b| b.stay(Whose::Nobody));
        for s in self.swept.values_mut() {
            let [a, b] = s.corners();
            let mid = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
            Swept::set_times(s, |at| from.turn(at, to.holds(mid, is_in(at)), stay, now));
        }
    }

    /// The wind blows, and what it bares stays for `stay`; the squares it took snow from.
    fn blow(&mut self, g: &wind::Gust, stay: u64) -> Vec<Arc<Swept>> {
        let (mut out, stay) = (Vec::new(), Stay([stay, self.bubble.stays.of(Whose::Nobody)]));
        for at in g.squares() {
            let s = self.swept.entry(at).or_insert_with(|| Arc::new(Swept::new(at)));
            if Arc::make_mut(s).blow(g, stay) {
                self.fresh_swept.insert(at);
                out.push(Arc::clone(s));
            }
        }
        out
    }

    /// Takes what the large picture does not have yet.
    fn take_fresh(&mut self) -> Found {
        let swept = self.fresh_swept.drain().filter_map(|at| self.swept.get(&at).cloned()).collect();
        Found { lines: std::mem::take(&mut self.fresh), swept, by: self.by() }
    }

    /// The lines that may reach a square of the ground from its south-west corner, or up to SLACK m beside
    /// it, as a picture moves on by whole pieces; and what the wind bared there.
    fn around(&self, from: [f32; 2], span: f32) -> Found {
        let (lo, hi) = (Store::square(from.map(|v| v - JUMP - 1.0)), Store::square(from.map(|v| v + span + JUMP + 1.0)));
        let mut out = Vec::new();
        for x in lo[0]..=hi[0] {
            for y in lo[1]..=hi[1] {
                out.extend(self.squares.get(&[x, y]).into_iter().flatten().filter(|l| l.reaches(from.map(|v| v - SLACK), span + SLACK * 2.0)));
            }
        }
        Found { lines: out, swept: self.swept.values().filter(|s| s.near(from, span)).cloned().collect(), by: self.by() }
    }

    /// Without the old ones; of too many, the oldest go, of those there are more of.
    fn prune(&mut self, now: u64, stays: impl Into<Stays>) {
        let mut stays = stays.into();
        let inside = self.bubble.stays;
        let bare = Stay([stays.of(Whose::Nobody), inside.of(Whose::Nobody)]);
        let mut last: Vec<u64> = self.swept.values().map(|s| s.last(now, bare)).collect();
        last.sort_unstable_by(|a, b| b.cmp(a));
        let from = last.get(SQUARES).map_or(0, |v| v + 1).max((now + 1).saturating_sub(stays.of(Whose::Nobody)));
        self.swept.retain(|_, s| s.last(now, bare) >= from);
        loop {
            let mut count = [0; 2];
            self.squares.retain(|_, v| {
                v.retain(|l| {
                    let (at, stay) = Stay([stays.of(l.whose), inside.of(l.whose)]).of(l.at);
                    let there = now as i64 - at < stay as i64;
                    count[usize::from(l.whose == Whose::Player)] += usize::from(there);
                    there
                });
                !v.is_empty()
            });
            self.count = count;
            if self.all() <= LINES {
                return;
            }
            for &of in if count[1] > count[0] { &[1][..] } else { &[0, 2] } {
                stays.0[of] = stays.0[of] / 4 * 3;
            }
        }
    }
}

/// Textures handed over that are no longer in use, with when they were replaced.
#[derive(Default)]
struct Old(VecDeque<(usize, u64, usize)>);

/// The snow pass's calls of [`my_bind`], one a frame.
static FRAMES: AtomicUsize = AtomicUsize::new(0);

pub(super) fn frames() -> usize {
    FRAMES.load(Ordering::Acquire)
}

impl Old {
    fn add(&mut self, tex: usize) {
        self.0.push_back((tex, super::ticks(), frames()));
    }

    fn len(&self) -> usize {
        self.0.len()
    }

    /// Those not in use for LINGER ms and some frames, to be let go; while no snow is drawn after
    /// a minute, as a frame may be held up, and without the hook, which counts frames, after twice LINGER.
    fn done(&mut self) -> Vec<usize> {
        let (now, frames) = (super::ticks(), frames());
        let most = if frames == 0 { LINGER * 2 } else { 60_000 };
        let ready = |o: &(usize, u64, usize)| {
            let ms = now.saturating_sub(o.1);
            ms > LINGER && (frames.wrapping_sub(o.2) > 8 || ms > most)
        };
        let n = self.0.iter().take_while(|o| ready(o)).count();
        self.0.drain(..n).map(|o| o.0).collect()
    }
}

fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// What the large picture's thread is told and tells.
struct Far {
    on: bool,
    /// Counts the times it went off: its picture is begun again after each.
    offs: u32,
    base: usize,
    /// The length in the menu, from 0, and the largest that works.
    length: usize,
    largest: usize,
    cam: [f32; 2],
    going: [f32; 2],
    /// Its texture in use.
    now: usize,
    old: Old,
}

struct Shared {
    lines: Mutex<Store>,
    /// The vehicles with less snow on them.
    cars: Mutex<Vec<Bared>>,
    far: Mutex<Far>,
}

/// The large picture, on a thread of its own: it takes long to draw and to hand over.
fn far_thread(shared: &Shared) {
    let mut sheet: Option<Sheet> = None;
    let mut last: Option<Instant> = None;
    let mut dirty = false;
    let mut known = 0;
    loop {
        std::thread::sleep(std::time::Duration::from_millis(20));
        let now = super::time();
        let (base, length, cam, going) = {
            let mut f = held(&shared.far);
            let (base, done) = (f.base, f.old.done());
            if !done.is_empty() {
                // Not while the other thread may wait.
                drop(f);
                done.into_iter().for_each(|tex| free(base, tex));
                continue;
            }
            if f.offs != known {
                (known, sheet) = (f.offs, None);
            }
            // With many not let go of yet (no frames drawn), none is added.
            if !f.on || f.old.len() > MOST_FAR {
                continue;
            }
            (base, f.length.min(f.largest), f.cam, f.going)
        };
        let (side, every) = LENGTHS[length];
        let to = [cam[0] + going[0], cam[1] + going[1]];
        if sheet.as_ref().is_none_or(|s| s.side != side) || sheet.as_ref().is_some_and(|s| s.off(to, s.span() * LOOSE)) {
            let span = side as f32 * STEP;
            // Moved on, it takes only those from where it was not: the fresh ones come after.
            let found = held(&shared.lines).around([to[0] - span * 0.5, to[1] - span * 0.5], span);
            Sheet::lay(&mut sheet, to, side, FADE, now, &found);
            dirty = true;
            last = None;
        }
        let fresh = held(&shared.lines).take_fresh();
        let Some(s) = &mut sheet else { continue };
        // The times of what it is given now are by these.
        s.tell(now, fresh.by.map_or_else(stays, |b| b.out));
        s.hold(fresh.by.unwrap_or_default());
        for l in &fresh.lines {
            dirty |= s.draw(l);
        }
        for w in &fresh.swept {
            dirty |= s.sweep(w, true);
        }
        dirty |= s.refresh(|from, span| held(&shared.lines).around(from, span));
        if !dirty || last.is_some_and(|t| (t.elapsed().as_millis() as u64) < every) {
            continue;
        }
        let started = Instant::now();
        // On all the way they take until the next picture.
        let mut was = Vec::new();
        for c in held(&shared.cars).iter() {
            c.over(-0.1, every as f32 / 1000.0 + 0.1).put(&mut s.packed, s.from, side / 4, &mut was);
        }
        let tex = make(base, &s.packed, side, BC1, false);
        was.into_iter().rev().for_each(|(i, p)| s.packed[i] = p);
        if tex != 0 && super::darner() {
            std::thread::sleep(LATE * 3);
        }
        let mut f = held(&shared.far);
        if tex == 0 {
            // Too large for it, maybe: the next smaller one from now on.
            f.largest = length.saturating_sub(1);
            tracing::warn!("snow tracks: the game made no texture of {side} points");
            drop(f);
            std::thread::sleep(std::time::Duration::from_secs(if length == 0 { 60 } else { 1 }));
            continue;
        }
        if !f.on || f.offs != known {
            free(base, tex);
            continue;
        }
        let square = [s.from[0], s.from[1], s.from[0] + s.span(), s.from[1] + s.span()];
        if rd::<[f32; 4]>(base + RVA_CITY_AREA) != Some(square) {
            wr_const(base + RVA_CITY_AREA, square);
        }
        wr(base + RVA_GROUNDTEX, tex);
        if f.now != 0 {
            let was = f.now;
            f.old.add(was);
        }
        f.now = tex;
        dirty = false;
        last = Some(started);
    }
}

/// The small picture the snow pass is to take for its near tiles: its texture and
/// south-west corner, and the renderer it is for.
struct Tile {
    tex: usize,
    /// It is in blocks: one pass of wheels is seen as in the large one.
    blocks: bool,
    /// It says where water stands.
    water: bool,
    from: [f32; 2],
    rend: usize,
    /// When the vehicles were where their records say.
    when: Option<Instant>,
    /// The nearest of them, for each frame.
    riders: Option<coats::Riders>,
}

static TILE: Mutex<Tile> = Mutex::new(Tile { tex: 0, blocks: false, water: false, from: [0.0; 2], rend: 0, when: None, riders: None });
static ORIG_BIND: AtomicUsize = AtomicUsize::new(0);
/// The pass was told of the nearest vehicles once: that works here.
static TELLS: AtomicBool = AtomicBool::new(false);

/// In the last word, the age (less than 2 s, so its number has no such bit): the small picture says where water
/// stands ([`water`]).
const WATER_THERE: u32 = 1 << 30;

/// The snow pass's constants for its near tiles: one tile of the small picture's size,
/// everywhere the same (the look says how far from the camera it is used). The last four are
/// ours, for the program put in its shader: that the pictures are these (one more: the small one
/// is in blocks), where that lies (its north-west corner), and how long ago (s) the vehicles were
/// where it says.
fn tile_words(from: [f32; 2], ago: f32) -> [u32; 12] {
    let half = NEAR_SPAN * 0.5;
    let f = f32::to_bits;
    let mut w = [0; 12];
    w[..4].copy_from_slice(&[f(NEAR_SPAN), f(NEAR_SPAN), f(from[0] + half), f(-(from[1] + half))]);
    w[6] = 0xFF00_0000; // no table of tiles: slice 0
    w[7] = (NEAR_SPAN as u32) << 16 | NEAR_SIDE as u32;
    w[8..].copy_from_slice(&[super::OUR_PICTURES, f(from[0]), f(from[1] + NEAR_SPAN), f(ago)]);
    w
}

/// The game's binding of the near tiles (one caller, the snow pass, on the thread that
/// records it): with ours in their place.
unsafe extern "C" fn my_bind(r: usize, tex: u32, constants: u32, which: u32) {
    // SAFETY: the original, saved before the hook went on; `r` is the snow renderer, and
    // what is changed in it for the call is put back.
    FRAMES.fetch_add(1, Ordering::AcqRel);
    unsafe {
        let orig: unsafe extern "C" fn(usize, u32, u32, u32) = std::mem::transmute(ORIG_BIND.load(Ordering::Acquire));
        let (ours, words, told) = {
            let mut t = held(&TILE);
            let ago = t.when.map_or(0.0, |w| w.elapsed().as_secs_f32().min(MOST_AGO));
            let ours = if t.rend == r && which == 0 { t.tex } else { 0 };
            let told = t.riders.as_mut().filter(|r| ours != 0 && r.any()).map(|r| {
                let frame = drawn_frame();
                r.told(frame, frame.and_then(drawn_from))
            });
            let mut words = tile_words(t.from, ago);
            words[8] += u32::from(t.blocks);
            words[11] |= if t.water { WATER_THERE } else { 0 };
            (ours, words, told)
        };
        let set = usize::from(*((r + 0x1F8) as *const u8));
        if ours == 0 || which != 0 || set > 2 {
            return orig(r, tex, constants, which);
        }
        let (at, to) = ((r + 0x160) as *mut usize, (r + 0x168 + set * 0x30) as *mut [u32; 12]);
        let was = (at.read(), to.read());
        at.write(ours);
        to.write(words);
        orig(r, tex, constants, which);
        if let Some(told) = told {
            more(constants, &words, &told);
        }
        at.write(was.0);
        to.write(was.1);
    }
}

/// The frame's number, 0 or 1, for what makes it, and for the threads that draw. They come one
/// after the other: the game closes a frame, turns the first over, moves its world on, and only
/// then waits for the drawing of that frame, which turns the second at its end.
const RVA_FRAME_MADE: usize = 0xA21_0D10;
const RVA_FRAME_DRAWN: usize = 0xA21_0D14;
/// Closes a frame: `mov eax, 1`, `sub eax, [made]`, `mov [made], eax`, `ret`.
const RVA_CLOSE: usize = 0x51_1AD0;
const CLOSES: u64 = 0x092A_C2C7_95AD_CD3F; // what these 18 bytes come to ([`fnv1a`])
/// In the snow pass, just before it has its near tiles bound: `movsxd rax, [drawn]`, for a number
/// of the frame's own.
const RVA_DRAWS: usize = 0x3A0_796B;
const DRAWS: u64 = 0x3C4D_1B68_83F3_5C8A;
/// What to call to close a frame; 0: that is not looked at.
static ORIG_CLOSE: AtomicUsize = AtomicUsize::new(0);

/// The number of the frame the snow pass is recorded for, if its cars were looked at.
fn drawn_frame() -> Option<usize> {
    let base = super::BASE.load(Ordering::Acquire);
    let looked = base != 0 && ORIG_CLOSE.load(Ordering::Acquire) != 0;
    looked.then(|| rd::<u32>(base + RVA_FRAME_DRAWN)).flatten().filter(|&n| n < 2).map(|n| n as usize)
}

/// The cameras of the two frames: a record of each, and in it its place (east, north).
const RVA_CAMERAS: usize = 0xA94_BBB0;
const CAMERA: usize = 0x730;
const CAMERA_AT: usize = 0xF0;

/// Where the frame with this number is seen from.
fn drawn_from(frame: usize) -> Option<[f32; 2]> {
    let own = rd::<[f32; 4]>(super::BASE.load(Ordering::Acquire) + RVA_CAMERAS + frame * CAMERA + CAMERA_AT)?;
    // With the squares of a place, or without.
    let far = place(own);
    [far, [own[0], own[1], own[2]]].into_iter().find(|c| c.iter().all(|v| v.abs() < 20_000.0)).map(|c| [c[0], c[1]])
}

/// The game closing a frame: all in it is as it will be drawn, and nothing moves on before this
/// is back.
unsafe extern "C" fn my_close() {
    let base = super::BASE.load(Ordering::Acquire);
    if let Some(made) = rd::<u32>(base + RVA_FRAME_MADE).filter(|&n| base != 0 && n < 2) {
        if let Some(r) = held(&TILE).riders.as_mut().filter(|r| r.any()) {
            r.closed(made as usize);
        }
    }
    // SAFETY: the original, saved before the hook went on.
    unsafe {
        let orig: unsafe extern "C" fn() = std::mem::transmute(ORIG_CLOSE.load(Ordering::Acquire));
        orig();
    }
}

/// Puts [`my_close`] in, if the program has there what is expected.
fn hook_close(base: usize) {
    let there = rd::<[u8; 18]>(base + RVA_CLOSE).is_some_and(|c| fnv1a(&c) == CLOSES) && rd::<[u8; 7]>(base + RVA_DRAWS).is_some_and(|c| fnv1a(&c) == DRAWS);
    let at = base + RVA_CLOSE;
    let done = if there {
        // SAFETY: a whole function that takes nothing, whose first instruction the jump replaces.
        unsafe {
            crate::loader::create(at, my_close as *const () as usize).and_then(|orig| {
                ORIG_CLOSE.store(orig, Ordering::Release);
                crate::loader::enable(&[at]).inspect_err(|_| ORIG_CLOSE.store(0, Ordering::Release))
            })
        }
    } else {
        Err("other code".to_owned())
    };
    match done {
        Ok(()) => tracing::info!("snow tracks: the nearest cars are looked at where each frame is closed"),
        Err(e) => tracing::warn!("snow tracks: it is not known how the drawn frame has the cars, the snow on them may slip a little: {e}"),
    }
}

const RVA_CONSTANTS: usize = 0x4E3_D460; // (context, slot, from, bytes): a copy of them for the card
const RVA_USE: usize = 0x4DA_8E20; // (context, slot, copy): what is drawn takes them
/// Where a thread's own values have the context it records with, and that the marks of the
/// slots whose constants are to be sent.
const CONTEXT: usize = 0x12A8;
const MARKS: usize = 0x70C0;

/// The game's load of the thread's own values in its binding: `mov rax, gs:[0x58]`.
const RVA_OWN: usize = 0x25E_4674;
const OWN: [u8; 9] = [0x65, 0x48, 0x8B, 0x04, 0x25, 0x58, 0, 0, 0];
/// What it does with it next: `mov rax, [rax]`, `lea r15, [rax + CONTEXT]`.
const NEXT: u64 = 0x4543_B010_D113_6C0F;

/// How the game comes to the thread's own values: as it was built, or by a call the layer has
/// put there, as it is not the process' own program under all of them (then what is first in
/// the thread's list is another one's). `None` for anything else.
fn own_by(code: [u8; 9], at: usize) -> Option<Option<usize>> {
    match code {
        OWN => Some(None),
        [0xE8, a, b, c, d, 0x0F, 0x1F, 0x40, 0] => Some(Some((at + 5).wrapping_add_signed(i32::from_le_bytes([a, b, c, d]) as isize))),
        _ => None,
    }
}

/// The thread's list, the game's own values first in it.
///
/// # Safety
/// On a thread of the game, in the build whose base this is.
unsafe fn threads_own(base: usize) -> Option<*const *const u8> {
    static BY: std::sync::OnceLock<Option<Option<usize>>> = std::sync::OnceLock::new();
    let by = *BY.get_or_init(|| {
        let by = rd::<[u8; 9]>(base + RVA_OWN)
            .filter(|_| rd::<[u8; 10]>(base + RVA_OWN + OWN.len()).is_some_and(|c| fnv1a(&c) == NEXT))
            .and_then(|c| own_by(c, base + RVA_OWN));
        match by {
            None => tracing::warn!("snow tracks: the nearest cars are not told for each frame: the game's binding is another one"),
            Some(by) => tracing::info!("snow tracks: the thread's own values {}", if by.is_some() { "by the layer's call" } else { "as the game has them" }),
        }
        by
    });
    // SAFETY: the same as the game's code does there; the call gives it in rax and changes nothing else.
    unsafe {
        let own: *const *const u8;
        match by? {
            None => std::arch::asm!("mov {}, gs:[0x58]", out(reg) own, options(nostack, readonly, preserves_flags)),
            Some(call) => own = std::mem::transmute::<usize, unsafe extern "C" fn() -> *const *const u8>(call)(),
        }
        Some(own).filter(|p| !p.is_null())
    }
}

/// The near tiles' constants once more as the game's binding has just done it, in the same
/// calls, but with what is told of the vehicles behind them.
///
/// # Safety
/// Only from the game's binding of them, on its thread.
unsafe fn more(slot: u32, words: &[u32; 12], told: &[f32; coats::TOLD]) {
    let base = super::BASE.load(Ordering::Acquire);
    if slot & 0xFFFF == 0 || base == 0 {
        return;
    }
    let mut all = [0u32; 12 + coats::TOLD];
    all[..12].copy_from_slice(words);
    // The sign of the age (the last word) says that something follows: without it the pass
    // does not look there, as a layer may give it anything past the end.
    all[11] |= 1 << 31;
    for (to, v) in all[12..].iter_mut().zip(told) {
        *to = v.to_bits();
    }
    // SAFETY: the game's own functions in this build, with the context of this thread; the
    // first copies what it is given at once.
    unsafe {
        let Some(own) = threads_own(base) else { return };
        let context = own.read().add(CONTEXT).cast::<*mut u8>().read();
        if context.is_null() {
            return;
        }
        let copy: unsafe extern "C" fn(*mut u8, u32, *const u32, usize) -> usize = std::mem::transmute(base + RVA_CONSTANTS);
        let take: unsafe extern "C" fn(*mut u8, u32, usize) = std::mem::transmute(base + RVA_USE);
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| tracing::info!("snow tracks: each frame is told how the nearest cars stand"));
        take(context, slot, copy(context, slot, all.as_ptr(), size_of_val(&all)));
        context.add(MARKS + (slot as usize & 0xFFFF) / 4 * 2).cast::<u16>().write_unaligned(0);
        static WENT: std::sync::Once = std::sync::Once::new();
        WENT.call_once(|| tracing::info!("snow tracks: the first of it went through"));
        TELLS.store(true, Ordering::Release);
    }
}

/// Puts [`my_bind`] in; false if it cannot be.
fn hook_bind(base: usize) -> bool {
    let at = base + RVA_BIND;
    // SAFETY: the start of the function in this build, with the hook's signature.
    let done = unsafe {
        crate::loader::create(at, my_bind as *const () as usize).and_then(|orig| {
            ORIG_BIND.store(orig, Ordering::Release);
            crate::loader::enable(&[at])
        })
    };
    let ok = done.is_ok();
    match done {
        Ok(()) => {
            tracing::info!("snow tracks: near the camera a picture of their own");
            hook_close(base);
        }
        Err(e) => tracing::warn!("snow tracks: no picture of their own near the camera: {e}"),
    }
    ok
}

/// Vehicles are not taken to have gone on for longer than this (s).
const MOST_AGO: f32 = 0.2;

/// How many vehicles there can be.
fn rows_of(base: usize) -> usize {
    rd::<u32>(base + RVA_ROWS).map(|n| n as usize).filter(|n| (1..=ENTITIES).contains(n)).unwrap_or(ENTITIES)
}

/// What a vehicle's wheel set has at +0x90: how many wheels, and the list of them.
#[derive(Clone, Copy)]
#[repr(C)]
struct SetHead {
    _other: u32,
    count: u32,
    list: usize,
}

/// What a wheel has at +0xA0: whether it touches the ground, and where.
#[derive(Clone, Copy, PartialEq)]
#[repr(C)]
struct Contact {
    touch: u32,
    _other: [u32; 3],
    at: [f32; 3],
}

/// What a wheel has of how it turns: -> how fast (radians a second, at +0x14) and how fast it goes itself (m/s,
/// a vector at +0x50); and its radius (m).
const WHEEL_TURNS: usize = 0x1188;
const WHEEL_RADIUS: usize = 0x1290;
/// It spins from so many m/s on that its tread is faster than it goes itself, and takes the snow once it has
/// for so long (ms). So often it is looked at.
const SPINS: f32 = 5.0;
const SPIN_FOR: u64 = 200;
const SPIN_LOOKS: u64 = 50;
/// Where it does so without rolling on, half as long as this is bare (m); it is told again after so long (ms).
const DIG_LONG: f32 = 0.14;
const DIGS_AGAIN: u64 = 3000;

/// How much faster a wheel's tread is than the wheel (m/s).
fn spins(wheel: usize) -> Option<f32> {
    let s = rd::<[f32; 23]>(rd::<usize>(wheel + WHEEL_TURNS).filter(|&s| s > 0x10000)?)?;
    let (turns, goes) = (s[5], s[20].hypot(s[21]).hypot(s[22]));
    let radius = rd::<f32>(wheel + WHEEL_RADIUS).filter(|r| (0.1..2.0).contains(r))?;
    (turns.abs() < 2000.0 && goes < 300.0).then_some(turns.abs() * radius - goes)
}

/// The wheels of a set, in one read if it can be.
fn wheels_of(h: &SetHead) -> Vec<usize> {
    let mut all = vec![0; h.count.min(16) as usize];
    if !super::rd_all(h.list, &mut all) {
        all = (0..all.len()).filter_map(|i| rd::<usize>(h.list + i * 8)).collect();
    }
    all
}

/// Where the wheels of a set touch the ground.
fn on_ground(set: usize) -> Vec<[f32; 2]> {
    let wheels = rd::<SetHead>(set + 0x90).map(|h| wheels_of(&h)).unwrap_or_default();
    let all = wheels.into_iter().filter(|&w| w > 0x10000).filter_map(|w| rd::<Contact>(w + 0xA0));
    all.filter(|c| c.touch != 0 && c.at.iter().all(|v| v.is_finite())).map(|c| [c.at[0], c.at[1]]).collect()
}

/// Which of these says that the small picture is to be made anew: at once, after EVERY_CALM or after
/// EVERY_OUT, for something that moved so far from his eyes (m).
fn waits<'a>(off: f32, [now, calm, out]: [&'a mut bool; 3]) -> &'a mut bool {
    if off <= CALM {
        now
    } else if off < NEAR_END + NEAR_LOOSE {
        calm
    } else {
        out
    }
}

/// So many times a vehicle may be taken to be as it was (see [`Had`]).
const SAME: u8 = 15;

/// A vehicle's wheels as they were read last, and how often it was found as it was since; and the
/// lines kept of it lately, with the wheel each is of (see [`adds_nothing`]).
struct Had {
    head: SetHead,
    wheels: Vec<(usize, Contact)>,
    times: u8,
    left: VecDeque<(usize, Line)>,
    way: Option<Way>,
    /// The wheels of what it pulls, and when to ask again.
    pulls: Option<usize>,
    ask: u64,
}

impl Had {
    /// The wheels as they are now. The game moves a vehicle on once a frame, all of it, and we
    /// look more often: while its first wheel touches the very same point, so do the others.
    fn look(was: Option<Had>, set: usize) -> Option<Had> {
        let same = |h: &Had| h.times < SAME && h.wheels.first().is_some_and(|(w, c)| c.touch != 0 && rd(w + 0xA0) == Some(*c));
        let (left, way, pulls, ask) = match was {
            Some(h) if same(&h) => return Some(Had { times: h.times + 1, ..h }),
            was => was.map(|h| (h.left, h.way, h.pulls, h.ask)).unwrap_or_default(),
        };
        let head = rd::<SetHead>(set + 0x90)?;
        let wheels = wheels_of(&head).into_iter().filter(|&w| w > 0x10000).filter_map(|w| Some((w, rd(w + 0xA0)?))).collect();
        Some(Had { head, wheels, times: 0, left, way, pulls, ask })
    }

    /// How far its wheels, and these of what it pulls, are from its first (m).
    fn long(&self, pulled: &[(usize, Contact)]) -> f32 {
        let Some((_, Contact { at: a, .. })) = self.wheels.first() else { return 0.0 };
        self.wheels.iter().chain(pulled).map(|(_, c)| (c.at[0] - a[0]).hypot(c.at[1] - a[1])).filter(|v| *v < 40.0).fold(0.0, f32::max)
    }

    /// Of the lines its wheels ended now, and which wheels did, those to be kept. `rolling`: what
    /// each wheel rolled since its last one ended.
    fn keep(&mut self, ended: &[(usize, Line)], rolling: &HashMap<usize, Wheel>, stays: Stays, keep: &mut Vec<Line>) {
        if ended.is_empty() {
            return;
        }
        let rests: Vec<(usize, Line)> = self.wheels.iter().filter_map(|(w, _)| Some((*w, rolling.get(w)?.rest()?))).collect();
        let mut out = vec![false; ended.len()];
        for (i, (w, l)) in ended.iter().enumerate() {
            // Its own last one ends where this one begins, and says nothing about the rest of it.
            let now = ended.iter().zip(&out).filter(|(_, out)| !**out).map(|(l, _)| l);
            let others = self.left.iter().chain(now).chain(&rests).filter(|(o, _)| o != w).map(|(_, l)| l);
            out[i] = adds_nothing(l, others, stays);
        }
        for l in ended.iter().zip(&out).filter(|(_, out)| !**out).map(|(l, _)| l) {
            keep.push(l.1);
            self.left.push_back(*l);
        }
        while self.left.len() > LEFT || self.left.front().is_some_and(|l| ended[0].1.at.saturating_sub(l.1.at) > LATER_MOST) {
            self.left.pop_front();
        }
    }
}

/// What the menu says of the tracks (its choices, from 0).
#[derive(Clone, Copy)]
pub(super) struct Choices {
    /// 1 to 4, low to ultra; 0 is off.
    pub(super) length: u8,
    /// How long they stay, and how long while snow falls; then the same for the player's own
    /// (0: as the others').
    pub(super) stay: u8,
    pub(super) stay_snowing: u8,
    pub(super) yours: u8,
    pub(super) yours_snowing: u8,
    /// How long what nobody left stays.
    pub(super) bare: u8,
    /// The bubble about the camera, if it is on: how far it reaches and how long all stays in it, then the
    /// same while snow falls.
    pub(super) around: Option<[[u8; 2]; 2]>,
    /// From how far cars leave them.
    pub(super) bubble: u8,
    /// People leave footprints.
    pub(super) feet: bool,
    /// So do vehicles that stood, explosions and fires.
    pub(super) marks: bool,
    /// Helicopters blow it away, from this high (m) on; 0: they do not.
    pub(super) wind: f32,
    /// Snow lies on vehicles, and how much on those that stand (0 to 1).
    pub(super) cars: bool,
    pub(super) lies: f32,
    /// How much those have that were out since the snow began to fall.
    pub(super) fell: f32,
    pub(super) snowing: bool,
    /// No snow under the sea.
    pub(super) water: bool,
    /// Tires that roll only press it.
    pub(super) never_bare: bool,
}

/// Follows the wheels and draws the small picture, on the snow's thread.
pub(super) struct Tracks {
    on: bool,
    reach: f32,
    rend: usize,
    /// Whether the hook is in.
    hooked: bool,
    /// Told of the first wheel that spins in the log.
    said_spin: bool,
    shared: Option<Arc<Shared>>,
    sheet: Option<Sheet>,
    wheels: HashMap<usize, Wheel>,
    player: player::Player,
    /// When the vehicles are dried next ([`wet`]).
    dries: u64,
    feet: feet::Feet,
    soles: soles::Soles,
    water: water::Water,
    marks: marks::Marks,
    with_marks: bool,
    /// The snow on vehicles, and those with less of it now; whether to look, and whether snow falls.
    coats: coats::Coats,
    bared: Vec<Bared>,
    bared_at: Option<Instant>,
    bared_was: Vec<[u8; 5]>,
    /// The one that flew alone in the last picture (0: none did).
    lone: usize,
    with_cars: bool,
    snowing: bool,
    /// The wheel sets of the vehicles about, those of the round under way, and how far it is.
    sets: Vec<usize>,
    had: HashMap<usize, Had>,
    /// How many vehicles were given a number (see [`Way`]), and by whose way what is pulled goes.
    ways: u32,
    towed: HashMap<usize, Way>,
    near: Vec<usize>,
    turn: usize,
    finding: Vec<usize>,
    next: usize,
    next_find: u64,
    /// Room for their slots.
    block: Vec<u16>,
    /// The bubble as it was last, when to look what is in it ([`Store::hold`]), and the new lines that changed
    /// next to nothing.
    bubble: Bubble,
    next_hold: u64,
    little: Vec<Line>,
    /// The camera a while ago, for where it goes.
    was_cam: [f32; 2],
    was_at: u64,
    going: [f32; 2],
    /// The small picture is to be made anew: at once, after EVERY_CALM or after EVERY_OUT.
    dirty: bool,
    dirty_calm: bool,
    dirty_out: bool,
    /// A wheel rolls near the camera.
    close: bool,
    /// When the last picture was handed over, how long they are apart lately, and how long
    /// one takes (s).
    last: Option<Instant>,
    gap: f32,
    took: f32,
    now: usize,
    old: Old,
    /// Pictures made that are not used yet, when they were (see [`LATE`]), and the vehicles in each.
    late: VecDeque<(Instant, Tile, Vec<Bared>)>,
    failed: u32,
    /// The game makes no small picture with a colour for each point: it gets it in BC1.
    coarse: bool,
    made: u32,
    next_prune: u64,
}

impl Tracks {
    pub(super) fn new() -> Tracks {
        Tracks {
            on: false,
            reach: 0.0,
            rend: 0,
            said_spin: false,
            hooked: false,
            shared: None,
            sheet: None,
            wheels: HashMap::new(),
            player: player::Player::default(),
            dries: 0,
            feet: feet::Feet::default(),
            soles: soles::Soles::default(),
            water: water::Water::default(),
            marks: marks::Marks::default(),
            with_marks: false,
            coats: Default::default(),
            bared: Vec::new(),
            bared_at: None,
            bared_was: Vec::new(),
            lone: 0,
            with_cars: false,
            snowing: false,
            sets: Vec::new(),
            had: HashMap::new(),
            ways: 0,
            towed: HashMap::new(),
            near: Vec::new(),
            turn: 0,
            finding: Vec::new(),
            next: 0,
            next_find: 0,
            block: Vec::new(),
            bubble: Bubble::default(),
            next_hold: 0,
            little: Vec::new(),
            was_cam: [0.0; 2],
            was_at: 0,
            going: [0.0; 2],
            dirty: false,
            dirty_calm: false,
            dirty_out: false,
            close: false,
            last: None,
            gap: 0.0,
            took: 0.0,
            now: 0,
            old: Old::default(),
            late: VecDeque::new(),
            failed: 0,
            coarse: false,
            made: 0,
            next_prune: 0,
        }
    }

    /// Looks through the next entities for vehicles near `cam`; a round takes some ticks.
    fn find_sets(&mut self, base: usize, cam: [f32; 3]) {
        let (Some(per), Some(slots), Some(pool)) =
            (rd::<u32>(base + RVA_SLOTS_PER), rd::<usize>(base + RVA_SLOTS), rd::<usize>(base + RVA_WHEELS))
        else {
            return;
        };
        let (Some(first), Some(size)) = (rd::<usize>(pool + 0x320), rd::<usize>(pool + 0x328)) else { return };
        if per == 0 || per > 4096 || slots == 0 || first == 0 || size == 0 || size > 1 << 20 {
            return;
        }
        // The slots of all of them at once, if that can be read.
        let (per, rows) = (per as usize, rows_of(base));
        let to = (self.next + AT_ONCE).min(rows).max(self.next + 1);
        let block = &mut self.block;
        block.resize((to - self.next - 1) * per + 1, 0);
        let whole = super::rd_all(slots + (self.next * per + WHEEL_SLOT) * 2, block);
        for n in self.next..to {
            let slot = if whole { Some(block[(n - self.next) * per]) } else { rd::<u16>(slots + (n * per + WHEEL_SLOT) * 2) };
            let Some(i) = slot.filter(|&i| i != 0xFFFF) else { continue };
            let set = first + usize::from(i) * size;
            // Past the entities there are the table may hold anything: each set once, and
            // only one with a wheel near the camera.
            if self.finding.contains(&set) {
                continue;
            }
            let read = || {
                let head = rd::<SetHead>(set + 0x90).filter(|h| (1..=16).contains(&h.count))?;
                rd::<[f32; 3]>(rd::<usize>(head.list)? + 0xB0)
            };
            // Of those followed it was read just now.
            let wheel = self.had.get(&set).and_then(|h| h.wheels.first()).map(|w| w.1.at).or_else(read);
            if wheel.is_some_and(|p| (p[0] - cam[0]).hypot(p[1] - cam[1]) < self.reach * 1.25 && (p[2] - cam[2]).abs() < 100.0) {
                self.finding.push(set);
                // Its tracks begin at once.
                if !self.sets.contains(&set) {
                    self.sets.push(set);
                }
            }
        }
        self.next = to;
        if self.next >= rows {
            self.next = 0;
            self.sets = std::mem::take(&mut self.finding);
            self.had.retain(|set, _| self.sets.contains(set));
            // Without the one that pulled it a trailer goes its own way.
            self.towed.retain(|set, _| self.had.values().any(|h| h.pulls == Some(*set)));
        }
    }

    /// Follows the wheels on the ground near `cam`, draws where they rolled, and gives the
    /// lines to be kept.
    fn follow(&mut self, base: usize, cam: [f32; 3], now: u64) -> Vec<Line> {
        if let Some(s) = &mut self.sheet {
            s.now = now;
        }
        // Not the picture's own: there is none yet as the first vehicles are seen.
        self.marks.bubble = Bubble { cam: [cam[0], cam[1]], ..self.bubble };
        self.marks.last = self.player.last();
        self.turn = (self.turn + 1) % TURNS;
        if now >= self.next_find {
            self.next_find = now + FINDS;
            self.find_sets(base, cam);
        }
        // The near ones each time, of the others some.
        let mut todo = std::mem::take(&mut self.near);
        let near = todo.len();
        for set in self.sets.iter().skip(self.turn).step_by(TURNS) {
            if !todo[..near].contains(set) {
                todo.push(*set);
            }
        }
        self.close = false;
        let mut keep = Vec::new();
        let mut close_by = Vec::new();
        for (n, set) in todo.into_iter().enumerate() {
            let Some(mut had) = Had::look(self.had.remove(&set), set) else { continue };
            let whose = self.player.whose(set);
            if now >= had.ask {
                had.ask = now + 1000;
                let pulls = player::pulls(base, set);
                if had.pulls != pulls {
                    had.pulls.and_then(|was| self.towed.remove(&was));
                    had.pulls = pulls;
                }
            }
            let mut way = self.towed.get(&set).or(had.way.as_ref()).copied().unwrap_or_else(|| {
                self.ways = self.ways.wrapping_add(1);
                Way::new(self.ways)
            });
            let (pass, mut went) = (way.pass(), 0.0f32);
            // How far they went since they were last taken to have rolled: so it faces. What is pulled goes by
            // what pulls it.
            let pulled = self.towed.contains_key(&set);
            let steps: Vec<_> = had.wheels.iter().filter(|(_, c)| c.touch != 0 && c.at.iter().all(|v| v.is_finite())).filter_map(|(w, c)| Some([self.wheels.get(w)?.at, [c.at[0], c.at[1]]])).collect();
            if !pulled && steps.iter().all(|[a, b]| (b[0] - a[0]).hypot(b[1] - a[1]) < JUMP) {
                way.turn(&steps);
            }
            let (mut rolled, mut here, mut ground) = (false, false, Vec::new());
            let (mut jumped, mut new_wheels, mut ended) = (false, false, Vec::new());
            for &(w, Contact { touch, at, .. }) in &had.wheels {
                if !at.iter().all(|v| v.is_finite()) {
                    continue;
                }
                let touch = touch != 0;
                let off = (at[0] - cam[0]).hypot(at[1] - cam[1]);
                let near = off < self.reach && (at[2] - cam[2]).abs() < 60.0;
                let eyes = off.hypot(at[2] - cam[2]);
                if off < NEAR && close_by.last() != Some(&set) {
                    close_by.push(set);
                }
                if !touch || !near {
                    keep.extend(self.wheels.remove(&w).and_then(|was| was.rest()));
                    continue;
                }
                self.marks.at_ground(at);
                let (at, z) = ([at[0], at[1]], high(at[2]));
                ground.push(z);
                let Some(was) = self.wheels.get_mut(&w) else {
                    let width = rd::<f32>(w + 0x1298).filter(|v| (0.02..1.0).contains(v));
                    let half = width.map_or(if had.head.count == 2 { HALF_THIN } else { HALF }, |v| (v * 0.5).clamp(HALF_THIN, HALF_WIDE));
                    self.wheels.insert(w, Wheel { whose, pass, ..Wheel::new(at, z, now, half) });
                    new_wheels = true;
                    continue;
                };
                let half = was.half;
                keep.extend(was.taken(whose, now));
                here = true;
                was.seen = now;
                was.look(at, Instant::now());
                let digs = off < CLOSE && was.digs(now, || spins(w));
                if digs != (was.pass == 0) {
                    keep.extend(was.begins());
                    was.pass = if digs { 0 } else { pass };
                    if digs && !std::mem::replace(&mut self.said_spin, true) {
                        tracing::info!("snow tracks: a wheel spins, {:.1} m/s faster than it goes: down to the ground", spins(w).unwrap_or_default());
                    }
                }
                let gone = (at[0] - was.at[0]).hypot(at[1] - was.at[1]);
                if digs && gone < 0.05 && let Some(l) = was.dig(way.ahead, now) {
                    *waits(eyes, [&mut self.dirty, &mut self.dirty_calm, &mut self.dirty_out]) |= self.sheet.as_mut().is_some_and(|s| s.draw(&l));
                    keep.push(l);
                }
                rolled |= (0.05..JUMP).contains(&gone);
                if gone >= JUMP {
                    // Put elsewhere, not rolled.
                    keep.extend(was.rest());
                    *was = Wheel { whose, pass, ..Wheel::new(at, z, now, half) };
                    jumped = true;
                } else if gone >= 0.05 {
                    self.close |= off < CLOSE;
                    let places = had.wheels.iter().filter(|(_, c)| c.touch != 0).map(|(_, c)| [c.at[0], c.at[1]]);
                    let pass = if digs { 0 } else { way.pass_of(at, places, pulled) };
                    let step = was.step(at, z, now, &way, pass);
                    let (drawn, took) = self.sheet.as_mut().map_or((false, ALL_OF_IT), |s| (s.draw(&step), s.took));
                    // Farther out it is drawn, but not used yet.
                    *waits(eyes, [&mut self.dirty, &mut self.dirty_calm, &mut self.dirty_out]) |= drawn;
                    if let Some(l) = was.roll(at, z, now) {
                        self.little.extend(Some(l).filter(|l| l.is_little(was.took)));
                        ended.push((w, l));
                        was.took = 0;
                    }
                    was.took = was.took.saturating_add(took);
                    (was.pass, was.tread[1], went) = (pass, step.tread[1], went.max(gone));
                }
            }
            if went > 0.0 && !self.towed.contains_key(&set) {
                let pulled = had.pulls.and_then(|p| self.had.get(&p)).map_or(&[][..], |h| &h.wheels);
                way.on(went, had.long(pulled));
            }
            had.way = Some(way);
            if let Some(p) = had.pulls {
                self.towed.insert(p, way);
            }
            had.keep(&ended, &self.wheels, stays(), &mut keep);
            if (jumped || new_wheels) && let (Some(l), Some(s)) = (self.marks.elsewhere(set, jumped), &mut self.sheet) {
                s.again(&l);
            }
            // No wheel on the ground: on its roof or side, maybe.
            if self.with_marks && !here && let Some(l) = self.marks.slide(base, set, now, whose) {
                self.dirty |= self.sheet.as_mut().is_some_and(|s| s.draw(&l));
                keep.push(l);
            }
            // What has bare ground under it has all its snow on it, and what came over the snow has neither.
            self.marks.only_who = !self.with_marks;
            if (self.with_marks || self.with_cars) && here {
                let mean = ground.iter().map(|&z| f32::from(z)).sum::<f32>() / ground.len().max(1) as f32 / PARTS;
                let under = self.marks.vehicle(base, set, rolled, mean, self.snowing, now, whose, || player::empty(base, set));
                if let Some(l) = under {
                    self.dirty |= self.sheet.as_mut().is_some_and(|s| s.draw(&l));
                    if l.at != 0 {
                        keep.push(l);
                    }
                }
            }
            if self.with_cars {
                self.coats.look(base, set, n < near, self.marks.came_there(set), now);
            }
            self.had.insert(set, had);
        }
        if self.marks.slept_now() {
            self.coats.night();
        }
        self.near = close_by;
        for (l, stays) in self.marks.gone(cam, self.reach, self.snowing, now) {
            if stays {
                // Bare already, but now it grows old.
                self.dirty |= self.sheet.as_mut().is_some_and(|s| s.draw(&l));
                keep.push(l);
            } else if let Some(s) = &mut self.sheet {
                s.again(&l);
            }
        }
        self.wheels.retain(|_, w| {
            let there = now.saturating_sub(w.seen) < 2000;
            if !there {
                keep.extend(w.rest());
            }
            there
        });
        keep
    }

    /// Whether it is time for the next small picture, so long (ms) after the last one.
    fn wants(&self, since: u128) -> bool {
        self.dirty && since >= EVERY || self.dirty_calm && since >= EVERY_CALM || self.dirty_out && since >= EVERY_OUT
    }

    /// Hands the small picture to the snow pass.
    fn hand_over(&mut self, base: usize, rend: usize) {
        let Some(sheet) = &mut self.sheet else { return };
        // The points take four times the memory, and without any left the game ends.
        if self.made == 0 && !self.coarse && !super::flakes::roomy(base, &super::flakes::GAME) {
            self.coarse = true;
            tracing::info!("snow tracks: little memory: the small pictures are in blocks");
        }
        if self.coarse && !sheet.fine.is_empty() {
            sheet.in_blocks();
        }
        let started = Instant::now();
        if let Some(t) = self.last {
            self.gap = self.gap * 0.7 + t.elapsed().as_secs_f32().min(0.05) * 0.3;
        }
        let lead = LEAD + self.took + self.gap * 0.25 + if super::darner() { LATE.as_secs_f32() } else { 0.0 };
        let mut was = Noted::default();
        for l in self.wheels.values().filter_map(|w| w.ahead(lead)) {
            sheet.draw_noting(&l, Some(&mut was));
        }
        let mut cars = Vec::new();
        // From what is on the screen by now till after the next picture came.
        let seen = (-0.03, lead.max(0.0) + self.gap * 1.5 + 0.03);
        coats::put_all(&self.bared, seen, &mut sheet.packed, sheet.from, sheet.side / 4, &mut cars);
        self.coats.put_prints(&self.bared, sheet.now, &mut sheet.packed, sheet.side / 4, &mut cars);
        sheet.put(&cars);
        let tex = if sheet.fine.is_empty() {
            make(base, &sheet.packed, sheet.side, BC1, true)
        } else {
            let said = self.soles.said(sheet.from, sheet.side);
            let was = sheet.say(said);
            self.water.swap(&mut sheet.fine, sheet.side);
            let tex = make(base, &sheet.fine, sheet.side, B5G6R5, true);
            self.water.swap(&mut sheet.fine, sheet.side);
            sheet.unsay(said, was);
            tex
        };
        sheet.take_out(cars);
        // Without what was only expected: the next picture has it as it came, and is due at once when it does.
        (self.dirty, self.dirty_calm, self.dirty_out) = (false, !was.points.is_empty(), false);
        sheet.undo(was);
        self.took = (self.took + started.elapsed().as_secs_f32().min(0.2)) * 0.5;
        self.last = Some(started);
        if tex == 0 {
            self.failed += 1;
            self.dirty = true;
            if self.failed == 1 {
                tracing::warn!("snow tracks: the game made no small texture");
            } else if self.failed == 5 && !self.coarse {
                (self.coarse, self.failed) = (true, 0);
                tracing::warn!("snow tracks: it makes none with a colour for each point: in blocks from now on");
            } else if self.failed == 20 {
                super::NEAR_TILE.store(false, Ordering::Release); // the large one alone
            }
            return;
        }
        let water = !sheet.fine.is_empty() && self.water.is(sheet.from);
        self.late.push_back((Instant::now(), Tile { tex, blocks: sheet.fine.is_empty(), water, from: sheet.from, rend, when: self.bared_at, riders: None }, self.bared.clone()));
        if self.failed >= 20 {
            tracing::info!("snow tracks: small textures again");
        }
        (self.failed, self.lone) = (0, self.bared.first().map_or(0, Bared::lone));
        self.made += 1;
        self.show();
    }

    /// The snow pass takes the newest picture that may be used: the one just made, but on Darner (see [`LATE`]).
    fn show(&mut self) {
        while let Some((_, tile, bared)) = self.late.pop_front_if(|l| !super::darner() || l.0.elapsed() >= LATE) {
            let tex = tile.tex;
            {
                let mut t = held(&TILE);
                let mut riders = t.riders.take().unwrap_or_default();
                riders.now(&bared);
                *t = Tile { riders: Some(riders), ..tile };
            }
            if self.now != 0 {
                self.old.add(self.now);
            }
            self.now = tex;
            // From here on the look may have it used.
            super::NEAR_TILE.store(true, Ordering::Release);
        }
    }

    /// Those not used yet never are.
    fn drop_late(&mut self) {
        self.late.drain(..).for_each(|(_, t, _)| self.old.add(t.tex));
    }

    /// Lets go of the textures no longer in use.
    pub(super) fn let_go(&mut self, base: usize, now: u64) {
        // Off for longer than the look takes to change (looked at twice a second): the
        // small one too.
        if !self.on && self.now != 0 && now.saturating_sub(self.was_at) > 1500 {
            held(&TILE).tex = 0;
            self.old.add(std::mem::take(&mut self.now));
        }
        // What was left in the snow goes with its time here too: nothing else looks for that while none lies, and it
        // would be kept (tens of MB) till the next snow.
        if !self.on && now >= self.next_prune && let Some(s) = &self.shared {
            self.next_prune = now + 60_000;
            held(&s.lines).prune(now, stays());
        }
        self.old.done().into_iter().for_each(|tex| free(base, tex));
    }

    /// Whether the large picture lies on the ground now.
    pub(super) fn lies(&self) -> bool {
        self.shared.as_ref().is_some_and(|s| held(&s.far).now != 0)
    }

    /// The small picture may be out of place by now: not used till the next one.
    pub(super) fn pause(&mut self) {
        super::NEAR_TILE.store(false, Ordering::Release);
        self.drop_late();
        self.dirty = true;
    }

    /// How long until the next look at the wheels (ms).
    pub(super) fn rest(&self) -> u64 {
        if self.on && self.close { 5 } else { 15 }
    }

    /// The snow is off, or the tracks: the game's rectangle back; the caller has the
    /// texture put back. The small picture stays in place a while, for the look that is
    /// changed after this.
    pub(super) fn stop(&mut self, base: usize, now: u64) {
        if self.on {
            self.on = false;
            super::NEAR_TILE.store(false, Ordering::Release);
            self.drop_late();
            self.sheet = None;
            self.feet.clear();
            self.soles.clear();
            self.marks.clear();
            self.coats.clear();
            self.bared = Vec::new();
            self.had.clear();
            self.towed.clear();
            let rests: Vec<Line> = self.wheels.drain().filter_map(|(_, w)| w.rest()).collect();
            if let Some(s) = &self.shared {
                {
                    let mut lines = held(&s.lines);
                    // All goes by its usual time from here, so that nothing of it is there when snow lies again.
                    let off = Bubble { far: 0.0, ..lines.bubble };
                    lines.hold(off, now);
                    rests.into_iter().for_each(|l| lines.add(l));
                    lines.fresh = Vec::new();
                    lines.fresh_swept.clear();
                }
                let mut f = held(&s.far);
                f.on = false;
                f.offs += 1;
                if f.now != 0 {
                    wr_const(base + RVA_CITY_AREA, AREA);
                    // Not ours any more, whoever sets it next.
                    if let Some(white) = rd::<u64>(base + RVA_WHITETEX) {
                        wr(base + RVA_GROUNDTEX, white);
                    }
                    let was = std::mem::take(&mut f.now);
                    f.old.add(was);
                }
            }
            self.was_at = now;
        }
        self.let_go(base, now);
    }

    /// Puts the hook in, at the start: it holds the game up for a moment.
    pub(super) fn hook(&mut self, base: usize) {
        self.hooked = hook_bind(base);
    }

    /// Every 5 to 15 ms while snow lies on the ground.
    pub(super) fn tick(&mut self, base: usize, to: Choices, now: u64) {
        let Some(length) = usize::from(to.length).checked_sub(1) else { return self.stop(base, now) };
        let Some(r) = rd::<usize>(base + RVA_SNOWREND).filter(|&r| r != 0) else { return };
        let Some(cam) = rd::<[f32; 3]>(r + 0x2E0).filter(|c| c.iter().all(|v| v.is_finite() && v.abs() < 1.0e5)) else { return };
        self.reach = REACHES[usize::from(to.bubble).min(REACHES.len() - 1)];
        if !self.on {
            self.on = true;
            self.was_at = 0;
        }
        if self.rend != r {
            self.rend = r; // a new world
            self.dirty = true;
        }
        let hooked = self.hooked;
        let shared = Arc::clone(self.shared.get_or_insert_with(|| {
            let far = Far {
                on: false,
                offs: 0,
                base,
                length: 0,
                largest: LENGTHS.len() - 1,
                cam: [0.0; 2],
                going: [0.0; 2],
                now: 0,
                old: Old::default(),
            };
            let s = Arc::new(Shared { lines: Mutex::default(), cars: Mutex::default(), far: Mutex::new(far) });
            let its = Arc::clone(&s);
            if let Err(e) = std::thread::Builder::new().name("dws-tracks".into()).spawn(move || far_thread(&its)) {
                tracing::warn!("snow tracks: no thread for them: {e}");
            }
            s
        }));
        // Before anybody goes by the new times.
        let stays = Stays::chosen(&to);
        let bubble = Bubble::chosen(&to, [cam[0], cam[1]], stays);
        if now >= self.next_hold || bubble != (Bubble { cam: bubble.cam, ..self.bubble }) {
            self.next_hold = now + HOLDS;
            held(&shared.lines).hold(bubble, now);
        }
        self.bubble = bubble;
        NEVER_BARE.store(to.never_bare, Ordering::Relaxed);
        STAY_NOW.iter().zip(stays.0).for_each(|(now, to)| now.store(to, Ordering::Relaxed));
        // Ahead of a camera on the move, more the faster it goes.
        let passed = now.saturating_sub(self.was_at);
        if passed >= 500 {
            let by = [cam[0] - self.was_cam[0], cam[1] - self.was_cam[1]];
            let speed = by[0].hypot(by[1]) / passed as f32 * 1000.0;
            let ahead = LENGTHS[length.min(LENGTHS.len() - 1)].0 as f32 * STEP * AHEAD;
            let part = if passed < 2000 && (3.0..150.0).contains(&speed) { (speed / 15.0).min(1.0) * ahead / by[0].hypot(by[1]) } else { 0.0 };
            self.going = [by[0] * part, by[1] * part];
            (self.was_cam, self.was_at) = ([cam[0], cam[1]], now);
        }
        {
            let mut f = held(&shared.far);
            (f.on, f.base, f.length, f.cam, f.going) = (true, base, length.min(LENGTHS.len() - 1), [cam[0], cam[1]], self.going);
        }
        let mid = [cam[0], cam[1]];
        if hooked && self.sheet.as_ref().is_none_or(|s| s.off(mid, NEAR_LOOSE)) {
            let mut found = held(&shared.lines).around([mid[0] - NEAR_SPAN * 0.5, mid[1] - NEAR_SPAN * 0.5], NEAR_SPAN);
            found.lines.extend(self.wheels.values().filter_map(Wheel::rest).chain(self.marks.under()));
            Sheet::lay(&mut self.sheet, mid, NEAR_SIDE, 0.0, now, &found);
            self.dirty = true;
        }
        if let Some(s) = &mut self.sheet {
            s.tell(now, stays);
            s.hold(bubble);
            let (wheels, marks) = (&self.wheels, &self.marks);
            self.dirty_out |= s.refresh(|from, span| {
                let mut found = held(&shared.lines).around(from, span);
                found.lines.extend(wheels.values().filter_map(Wheel::rest).chain(marks.under()).map(|l| bubble.new_line(l, now)));
                found
            });
        }
        if let Some(s) = &self.sheet {
            self.dirty_out |= self.water.look(base, to.water && hooked && !self.coarse && !super::plain(), (s.from, NEAR_SPAN), cam[2], now);
        }
        (self.with_cars, self.snowing) = (to.cars, to.snowing);
        self.player.look(base, now);
        if now >= self.dries {
            self.dries = now + 500;
            wet::dry(base);
        }
        let mut keep = self.follow(base, cam, now);
        if to.cars || to.wind > 0.0 {
            // Helicopters, and what else has no wheels.
            let found = self.marks.find(base, cam, self.player.vehicle(), now);
            self.coats.found(base, if to.cars { &found } else { &[] }, now);
        }
        if to.cars {
            self.coats.round(base, cam, now);
            (self.coats.fell, self.coats.tells, self.coats.bubble) = (to.fell, TELLS.load(Ordering::Acquire), bubble);
            self.bared = self.coats.bared(cam, to.snowing, to.lies, now);
            self.bared_at = Some(Instant::now());
            // Those that move each time, of the others what changes, and which one flies alone.
            let numbered = self.bared.iter().enumerate().filter(|(n, c)| *n < coats::CARS || c.is_even());
            let near = || numbered.clone().map(|(_, c)| c).filter(|c| c.off(mid) < NEAR_END + NEAR_LOOSE);
            for c in near().filter(|c| c.moves()) {
                *waits(c.from(cam), [&mut self.dirty, &mut self.dirty_calm, &mut self.dirty_out]) = true;
            }
            self.dirty |= self.bared.first().map_or(0, Bared::lone) != self.lone;
            let state: Vec<[u8; 5]> = near().map(Bared::state).collect();
            self.dirty_out |= state != self.bared_was;
            self.bared_was = state;
            super::shed::tell(self.coats.shedding(cam, now), super::ticks());
        } else {
            self.bared.clear();
            super::shed::tell(Vec::new(), now);
        }
        held(&shared.cars).clone_from(&self.bared);
        let mut trod = false;
        if to.feet {
            let coats = &self.coats;
            let mut prints = self.feet.follow(base, cam, now, self.player.ped, |p| to.cars && coats.beside(p), |p| coats.holds(p));
            for l in &self.feet.touched {
                self.coats.takes(l);
            }
            // What was on a car is not on the ground.
            let all = prints.len();
            prints.retain(|l| !(to.cars && self.coats.takes(l)));
            self.dirty_calm |= prints.len() < all;
            for l in &prints {
                let (drawn, took) = self.sheet.as_mut().map_or((false, ALL_OF_IT), |s| (s.draw(l), s.took));
                self.dirty_calm |= drawn;
                self.little.extend(Some(*l).filter(|l| l.is_little(took)));
            }
            trod = prints.iter().any(Line::is_sole);
            keep.extend(prints);
            for p in self.feet.stood.iter().filter(|p| !self.coats.holds(**p)) {
                self.marks.at_ground(*p);
            }
        }
        self.with_marks = to.marks;
        if to.marks {
            let melted = self.marks.melt(base, cam, now);
            for l in &melted {
                self.dirty_calm |= self.sheet.as_mut().is_some_and(|s| s.draw(l));
            }
            keep.extend(melted);
        }
        for g in self.marks.blow(to.wind, now, |id| super::rotor::below(id, now)) {
            self.coats.blown(&g);
            let swept = held(&shared.lines).blow(&g, stays.of(Whose::Nobody));
            if let Some(s) = &mut self.sheet {
                self.dirty_calm |= swept.iter().fold(false, |any, w| s.sweep(w, true) | any);
            }
        }
        if !keep.is_empty() || now >= self.next_prune {
            let mut lines = held(&shared.lines);
            for l in keep {
                // One that stays longer than what lies there may counts, whatever that is.
                let little = self.little.contains(&l) && bubble.stays.of(l.whose) == FOR_GOOD && stays.of(l.whose) <= stays.shorter();
                let little = little && lines.crowded(&l);
                if if l.is_sole() { lines.makes_room(&l, little) } else { !little } {
                    lines.add(l);
                }
            }
            if now >= self.next_prune || lines.all() > LINES + LINES / 8 {
                self.next_prune = now + (stays.shorter() / 4).clamp(5_000, 60_000);
                lines.prune(now, stays);
            }
        }
        self.little.clear();
        // The game's own shader cannot read the words for them: there they are dents, as farther off.
        if hooked && !self.coarse && !super::plain() {
            self.dirty_calm |= self.soles.look(mid, trod, now, |mid, by| held(&shared.lines).soles(mid, by, now));
        }
        // After many failures in a row, tried again only now and then.
        let may = self.old.len() <= MOST_NEAR && (self.failed < 20 || self.last.is_none_or(|t| t.elapsed().as_secs() >= 10));
        let since = self.last.map_or(u128::MAX, |t| t.elapsed().as_millis());
        self.show();
        if hooked && may && self.wants(since) {
            self.hand_over(base, r);
        }
        self.let_go(base, now);
    }
}

/// The kinds of a picture, by the game's numbers: blocks (8 bytes for 4 x 4 points), and a colour
/// for each point (2 bytes).
const BC1: u8 = 71;
const B5G6R5: u8 = 85;

/// A texture of the game's from a picture of this kind, 0 if it made none. `tile`: to be read
/// as an array (of one), as the near tiles are.
#[cfg(not(test))]
fn make<T>(base: usize, picture: &[T], side: usize, kind: u8, tile: bool) -> usize {
    /// What the game's maker is given to fill a texture with.
    #[repr(C, align(16))]
    struct Fill {
        from: *const u8,
        bytes: usize,
        rest: [u64; 4],
    }
    #[repr(C, align(16))]
    struct Zero([u8; 32]);
    type Desc = unsafe extern "C" fn(*mut u8, u8, u32, u32, u32, u8, u8, u32, u8);
    type Make = unsafe extern "C" fn(u64, *const u8, u32, u32, *const Fill, u32, u8, *const Zero, usize, usize) -> usize;
    let fill = Fill { from: picture.as_ptr().cast(), bytes: size_of_val(picture), rest: [0; 4] };
    if !super::flakes::fits(base, fill.bytes, &super::flakes::GAME) {
        return 0;
    }
    let zero = Zero([0; 32]);
    let mut desc = Zero([0; 32]);
    // SAFETY: the game's own functions, called as it calls them for its white texture
    // (one level, one slice); it works out by the kind how long the rows are, and copies the
    // picture before it returns.
    unsafe {
        let describe: Desc = std::mem::transmute(base + RVA_TEXDESC);
        let make: Make = std::mem::transmute(base + RVA_TEXMAKE);
        describe(desc.0.as_mut_ptr(), kind, side as u32, side as u32, 1, 0, 0xFF, 1, 1);
        if tile {
            desc.0[0xD] |= 0x80;
        }
        let tex = make(0x3EB2_F795_D1A8_1BC6, desc.0.as_ptr(), 0, 2, &fill, 8, 0, &zero, 0, 0);
        if tex != 0 && super::darner() {
            tell(base, tex);
            later(base, tex, fill.bytes);
        }
        tex
    }
}

/// Where a texture of [`make`] lies: it has no object of D3D's, only its memory.
#[cfg(not(test))]
fn memory(tex: usize) -> Option<usize> {
    rd::<usize>(tex + 0x18).filter(|a| (0x10000..1 << 47).contains(a))
}

/// Tells Darner's native build that a new texture is written. It knows one that has only its memory by where it lies
/// and how large it is, and reads that once. When another picture comes to lie there it takes it for the one it has,
/// until it looks over all such memory again, some seconds later: so tracks of an old picture were seen where the new
/// one lies, and went along with the player. But it reads the memory anew when somebody makes an object there, and
/// when that goes it takes what comes next for new. So one is made and let go of, and nothing is written.
#[cfg(not(test))]
fn tell(base: usize, tex: usize) -> bool {
    const AT_ADDRESS: usize = 133; // the console's CreatePlacedResourceX: an object in memory that is there already
    const RELEASE: usize = 2;
    type Make = unsafe extern "system" fn(usize, usize, *const [u32; 14], u32, usize, usize, *mut usize) -> i32;
    let (width, height) = (rd::<u16>(tex + 0x38).unwrap_or(0), rd::<u16>(tex + 0x3A).unwrap_or(0));
    let method = |object: usize, n: usize| rd::<usize>(object).and_then(|t| rd::<usize>(t + 8 * n)).filter(|&m| m > 0x10000);
    let device = rd::<usize>(base + super::RVA_DEVICE).filter(|&d| d != 0);
    let (at, create) = (memory(tex), device.and_then(|d| method(d, AT_ADDRESS)));
    let mut hr = -1;
    if let (Some(at), Some(device), Some(create), true) = (at, device, create, width != 0 && height != 0) {
        // A D3D12_RESOURCE_DESC: two dimensions, one slice and one level, no target and nothing shaders write.
        let mut desc = [0u32; 14];
        (desc[0], desc[4], desc[6], desc[7], desc[8], desc[9]) = (3, width.into(), height.into(), 1 | 1 << 16, u32::from(rd::<u8>(tex + 0x3F).unwrap_or(0)), 1);
        // SAFETY: Darner's device, whose method takes these ([`super::darner`]); the memory is that of a texture of ours.
        // The object is nobody else's, and its memory not its own: with it nothing goes but itself.
        unsafe {
            let create: Make = std::mem::transmute(create);
            let mut object = 0;
            hr = create(device, at, &desc, 0, 0, 0, &mut object);
            if hr >= 0 && let Some(release) = Some(object).filter(|&o| o > 0x10000).and_then(|o| method(o, RELEASE)) {
                let release: unsafe extern "system" fn(usize) -> u32 = std::mem::transmute(release);
                release(object);
            }
        }
    }
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| {
        if hr >= 0 {
            tracing::info!("snow tracks: the layer is told of each picture ({width} x {height})");
        } else {
            tracing::warn!("snow tracks: the layer cannot be told of a picture ({width} x {height}, memory {at:x?}, method {create:x?}, hr {hr:#x}): tracks may be in wrong places");
        }
    });
    hr >= 0
}

/// Looks at the first pictures again a while after they were made: were they not whole then, the layer is told once more,
/// of these and of all after them.
#[cfg(not(test))]
fn later(base: usize, tex: usize, bytes: usize) {
    const LOOKS: usize = 40;
    static LOOKED: AtomicUsize = AtomicUsize::new(0);
    static COME_LATE: AtomicBool = AtomicBool::new(false);
    let late = COME_LATE.load(Ordering::Relaxed);
    if !late && LOOKED.fetch_add(1, Ordering::Relaxed) >= LOOKS {
        return;
    }
    let was = some_of(tex, bytes);
    // (It is not let go of for longer than that.)
    let look = move || {
        std::thread::sleep(LATE / 2);
        let is = some_of(tex, bytes);
        if is != was || late {
            tell(base, tex);
        }
        if is != was && !COME_LATE.swap(true, Ordering::Relaxed) {
            tracing::info!("snow tracks: the game has a picture in its memory only some time after it was made: the layer is told twice");
        }
    };
    let _ = std::thread::Builder::new().name("dws-late".into()).spawn(look);
}

/// Some of what lies in a texture's memory, `None` if it cannot be read: whether the game has all of it there by the
/// time it is back from [`make`].
#[cfg(not(test))]
fn some_of(tex: usize, bytes: usize) -> Option<u64> {
    let at = memory(tex)?;
    (0..64).try_fold(0u64, |sum, n| {
        let mut part = [0u8; 256];
        super::rd_all(at + (bytes - part.len()) / 63 * n / 16 * 16, &mut part).then(|| sum.rotate_left(7) ^ fnv1a(&part))
    })
}

#[cfg(not(test))]
fn free(base: usize, tex: usize) {
    // SAFETY: a texture `make` gave, not in use for LINGER ms.
    unsafe {
        let free: unsafe extern "C" fn(usize) -> u32 = std::mem::transmute(base + RVA_TEXFREE);
        free(tex);
    }
}

#[cfg(test)]
fn make<T>(_: usize, _: &[T], _: usize, _: u8, _: bool) -> usize {
    0
}

#[cfg(test)]
fn free(_: usize, _: usize) {}

#[cfg(test)]
mod tests {
    use super::*;
    use Whose::{Nobody, Others, Player};

    const SIDE: usize = LENGTHS[2].0;
    const SPAN: f32 = SIDE as f32 * STEP;
    const BLOCKS: usize = SIDE / 4;

    fn at(s: &Sheet, p: [f32; 2]) -> u8 {
        let x = ((p[0] - s.from[0]) / STEP) as usize;
        let y = ((s.from[1] + SPAN - p[1]) / STEP) as usize;
        s.cover[y * SIDE + x]
    }

    #[test]
    fn the_threads_own_values_are_found_with_and_without_a_layers_call() {
        assert_eq!(own_by(OWN, 0x1000), Some(None));
        assert_eq!(own_by([0xE8, 0xFB, 0xFF, 0xFF, 0xFF, 0x0F, 0x1F, 0x40, 0], 0x1000), Some(Some(0x1000)));
        assert_eq!(own_by([0xE8, 0, 1, 0, 0, 0x0F, 0x1F, 0x40, 0], 0x1000), Some(Some(0x1105)));
        assert_eq!(own_by([0x90; 9], 0x1000), None);
    }

    /// The ground a car stood on keeps its width while it is covered, evenly but for the grain,
    /// and is gone in the end.
    #[test]
    fn where_a_car_stood_is_covered_all_over() {
        let look = |part: f32| {
            let now = 1 + (180_000.0 * part) as u64;
            let mut s = Sheet::new([1000.0, -2000.0], NEAR_SIDE, 0.0, 180_000, now);
            s.draw(&Line { a: [999.0, -2000.0], b: [1002.0, -2000.0], at: 1, half: 0.75, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] });
            // Along a line across it: how wide it is, and how covered in the middle.
            let mid = NEAR_SIDE / 2;
            let across: Vec<u8> = (0..NEAR_SIDE).map(|y| s.cover[y * NEAR_SIDE + mid]).collect();
            let wide = across.iter().filter(|&&c| c < 170).count() as f32 * STEP;
            let inside: Vec<f32> = (0..16 * 4).map(|i| f32::from(s.cover[(mid - 2 + i / 16) * NEAR_SIDE + mid + i % 16]) / 255.0).collect();
            (wide, inside.iter().sum::<f32>() / 64.0, inside.iter().fold(0.0f32, |a, &b| a.max(b)) - inside.iter().fold(1.0f32, |a, &b| a.min(b)))
        };
        let (wide, cover, _) = look(0.4);
        assert!((wide - 1.6).abs() < 0.2 && cover < 0.01, "{wide} {cover}");
        let was = look(0.51).1;
        let (wide, half, grain) = look(0.75);
        assert!(wide > 1.3 && half > was && (0.36..0.52).contains(&half) && grain > 0.03, "{wide} {half} {grain}");
        assert!(look(0.98).1 > 0.5, "{}", look(0.98).1);
        assert_eq!(look(1.01).0, 0.0);
    }

    #[test]
    fn a_wheel_bares_its_line_and_no_more() {
        let mut s = Sheet::new([1000.0, -2000.0], SIDE, FADE, 180_000, 0);
        assert!(s.draw(&Line { a: [1000.0, -2000.0], b: [1010.0, -1995.0], at: 0, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] }));
        assert!(at(&s, [1000.0, -2000.0]) < 200);
        assert!(at(&s, [1005.0, -1997.5]) < 200);
        assert_eq!(at(&s, [1005.0, -1997.0]), 255);
        assert_eq!(at(&s, [1005.0, -2002.5]), 255); // not mirrored
        // A second time over it changes nothing.
        assert!(!s.draw(&Line { a: [1000.0, -2000.0], b: [1010.0, -1995.0], at: 0, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] }));
    }

    #[test]
    fn the_edge_stays_snow() {
        let mut s = Sheet::new([0.0, 0.0], SIDE, FADE, 180_000, 0);
        s.draw(&Line { a: [-300.0, 0.0], b: [300.0, 3.0], at: 0, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] });
        s.draw(&Line { a: [0.0, -300.0], b: [3.0, 300.0], at: 0, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] });
        assert!(at(&s, [0.0, 1.5]) < 200);
        let seen = |x: usize, y: usize| unpack(s.packed[y / 4 * BLOCKS + x / 4])[y % 4 * 4 + x % 4];
        for i in 0..SIDE {
            for e in [0, SIDE - 1] {
                assert_eq!((seen(i, e), seen(e, i)), (31, 31));
            }
        }
        assert!(!s.draw(&Line { a: [SPAN, SPAN], b: [SPAN + 10.0, SPAN], at: 0, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] }));
    }

    /// Every block packed from its points one by one, with a division, as the format has it.
    fn packed_anew(s: &Sheet) -> Vec<u64> {
        let (side, row) = (s.side, s.side / 4);
        let one = |n: usize| {
            let points: [u8; 16] = std::array::from_fn(|i| {
                let (x, y) = (n % row * 4 + i % 4, n / row * 4 + i / 4);
                let once = ONCE + (u16::from(of_red(s.first[y * side + x] >> 11)) * u16::from(255 - ONCE) / 255) as u8;
                let cover = if s.fine.is_empty() { s.cover[y * side + x].min(once) } else { s.cover[y * side + x] };
                cover.max(least(x, side, s.fade)).max(least(y, side, s.fade))
            });
            let (most, least) = (*points.iter().max().unwrap(), *points.iter().min().unwrap());
            let red = |v: u8| (u64::from(v) * 31 + 127) / 255 << 11 | green(s.height[n]) << 5 | 0x1F;
            let (a, b, wide) = (red(most), red(least), u32::from(most - least));
            let of = |p: u8| [1u64, 3, 2, 0][((u32::from(p - least) * 3 + wide / 2) / wide) as usize];
            points.iter().enumerate().fold(a | b << 16, |all, (i, &p)| if a == b { all } else { all | of(p) << (32 + i * 2) })
        };
        (0..row * row).map(one).collect()
    }

    /// The small picture's colours, all of them worked out from the cover and the blocks.
    fn coloured_anew(s: &Sheet) -> Vec<u16> {
        let of = |i: usize| s.packed[i / s.side / 4 * (s.side / 4) + i % s.side / 4] as u16 & 0x7FF;
        let five = |v: u8| ((u32::from(v) * 31 + 127) / 255) as u16;
        let one = |i: usize| {
            let (x, y, blown) = (i % s.side % 4, i / s.side % 4, s.blown[i]);
            let pressed = s.press[i].min(s.sole[i]);
            let press = pressed.max(levelled(blown));
            let cover = if blown <= LEVELS_OUT { s.cover[i].min(thinned(pressed)) } else { s.cover[i] };
            match five(press) {
                how if how < 31 && cover >= if press < 128 { LEFT_DEEP } else { LEFT_THERE } => {
                    how * 0x800 + if x + y == 0 { (of(i) & 0x7E0) + (of(i) & 31).wrapping_add(16) % 32 } else if s.tread[i] == SMOOTH { (of(i) & 0x7E0) + 15 } else { s.tread[i] as u16 & 0x7FF }
                }
                _ => five(cover) * 0x800 + if blown < BLEW && (x > 1 || y > 0) { of(i) & 31 | ((of(i) >> 5) + 32) % 64 * 32 } else { of(i) },
            }
        };
        (0..s.fine.len()).map(one).collect()
    }

    /// Only the blocks that change are packed: the others are what their points say, too,
    /// whatever was drawn, taken back, blown away, drawn anew or moved on. So are their colours.
    #[test]
    fn each_block_is_always_what_its_points_say() {
        for (side, fade) in [(512, 0.0), (512, FADE)] {
            let (mut s, mut store) = (Sheet::new([0.0, 0.0], side, fade, Stays([15_000, 9_000, 15_000]), 1000), Store::default());
            for i in 0..600u64 {
                let (t, reach, mid) = (i as f32 * 0.77, s.span() * 0.52, s.mid());
                s.now = 1000 + i * 45;
                let a = [mid[0] + t.sin() * reach, mid[1] + (t * 1.3).cos() * reach];
                let half = [HALF, HALF_THIN, 0.8, -1.5][i as usize % 4];
                let l = Line { a, b: [a[0] + t.cos() * 3.5, a[1] + t.sin() * 3.5], at: s.now, half, z: [high(t % 9.0), high(t % 7.0)], whose: [Others, Player][i as usize / 3 % 2], pressed: i % 5 == 1, pass: if i % 4 < 2 { Way::new(i as u32 / 6).pass() } else { 0 }, tread: [i as u16 * 37, i as u16 * 37 + 6400] };
                store.add(l);
                s.draw(&l);
                let mut was = Noted::default();
                s.draw_noting(&Line { a: l.b, b: mid.map(|v| v + 1.0), at: 0, half: HALF, pressed: false, ..l }, Some(&mut was));
                assert!(i % 200 != 3 || s.packed == packed_anew(&s) && s.fine == coloured_anew(&s));
                s.undo(was);
                for w in store.blow(&wind::Gust { by: 0, mid: [t * 0.1, 3.0], z: 1.0, wind: if i < 200 { 1.0 } else { 0.0 }, passed: 0.045, now: s.now }, s.stays.of(Nobody)) {
                    s.sweep(&w, true);
                }
                s.refresh(|from, span| store.around(from, span));
                if i % 75 == 74 {
                    let to = [mid[0] + 7.0, mid[1] - 5.0];
                    assert!(s.move_to(to, &store.around(to.map(|v| v - s.span() * 0.5), s.span())));
                    assert!(s.packed == packed_anew(&s) && s.fine == coloured_anew(&s), "{side} {i}");
                }
            }
        }
        // All steps between two covers.
        for wide in 1..=255u8 {
            for d in 0..=wide {
                let mut s = Sheet::new([0.0, 0.0], 4, 0.0, 15_000, 0);
                (s.cover[0], s.cover[1], s.cover[2]) = (255 - wide, 255, 255 - wide + d);
                s.cover[3..].fill(255 - wide + d / 2);
                s.pack_block(0, 0);
                assert_eq!(s.packed, packed_anew(&s), "{wide} {d}");
            }
        }
    }

    #[test]
    fn a_picture_moved_on_is_the_one_drawn_anew() {
        let lines: Vec<Line> = (0..3000)
            .map(|i| {
                let t = i as f32 * 0.77;
                let p = [t.sin() * 330.0, (t * 1.3).cos() * 330.0];
                Line { a: p, b: [p[0] + 3.5 * t.cos(), p[1] + 3.5 * t.sin()], at: 5, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] }
            })
            .collect();
        let found = Found { lines: lines.clone(), swept: Vec::new(), by: None };
        for to in [[31.0, 0.0], [-33.0, 12.0], [70.0, -90.0], [0.0, 45.0], [-3.0, -200.0]] {
            let mut moved = Sheet::new([0.0, 0.0], SIDE, FADE, 180_000, 5);
            moved.draw_all(lines.iter().copied(), &[]);
            assert!(moved.move_to(to, &found));
            let mut anew = Sheet::new(moved.mid(), SIDE, FADE, 180_000, 5);
            anew.draw_all(lines.iter().copied(), &[]);
            assert_eq!(moved.from, anew.from);
            assert!(moved.mid().iter().zip(to).all(|(a, b)| (a - b).abs() < moved.piece().0 as f32 * STEP * 0.51));
            let off = moved.cover.iter().zip(&anew.cover).filter(|(a, b)| a.abs_diff(**b) > 2).count();
            assert_eq!(off, 0);
            assert!(moved.dues == anew.dues);
        }
        assert!(!Sheet::new([0.0, 0.0], SIDE, FADE, 1, 0).move_to([900.0, 0.0], &Found::default()));
    }

    #[test]
    fn a_moved_picture_keeps_its_lines_in_place() {
        let l = Line { a: [5.0, 5.0], b: [9.0, 5.0], at: 0, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] };
        let (mut a, mut b) = (Sheet::new([0.0, 0.0], SIDE, FADE, 180_000, 0), Sheet::new([17.3, -11.9], SIDE, FADE, 180_000, 0));
        a.draw(&l);
        b.draw(&l);
        for x in 0..60 {
            let p = [4.0 + x as f32 * 0.1 + 0.03, 5.02];
            assert!(at(&a, p).abs_diff(at(&b, p)) < 130, "{p:?}");
        }
    }

    #[test]
    fn a_straight_line_is_kept_in_few_pieces() {
        let mut w = Wheel::new([0.0, 0.0], 0, 0, HALF);
        let mut kept: Vec<Line> = (1..=1000).filter_map(|i| w.roll([i as f32 * 0.2, 0.0], 0, 0)).collect();
        kept.extend(w.rest());
        assert!(kept.len() < 60, "{}", kept.len());
        // No gaps, from the start to the end.
        assert_eq!((kept[0].a, kept.last().unwrap().b), ([0.0, 0.0], [200.0, 0.0]));
        assert!(kept.windows(2).all(|p| p[0].b == p[1].a));
        // Round a bend of 10 m it stays within 5 cm.
        let mut w = Wheel::new([10.0, 0.0], 0, 0, HALF);
        let kept: Vec<Line> = (1..300).filter_map(|i| w.roll([10.0 * (i as f32 * 0.02).cos(), 10.0 * (i as f32 * 0.02).sin()], 0, 0)).collect();
        assert!(!kept.is_empty());
        assert!(kept.iter().all(|l| ((l.a[0] + l.b[0]) * 0.5).hypot((l.a[1] + l.b[1]) * 0.5) > 9.95));
    }

    /// The reds (0 to 31) of a packed block, as a card reads them.
    fn unpack(b: u64) -> [u32; 16] {
        assert_eq!((b & 0x1F, b >> 16 & 0x1F, b & 0x07E0), (0x1F, 0x1F, b >> 16 & 0x07E0)); // one height, and no vehicle
        let (p, q) = ((b >> 11 & 31) as u32, (b >> 27 & 31) as u32);
        assert!(b & 0xFFFF >= b >> 16 & 0xFFFF); // else a card reads one of the four as black
        std::array::from_fn(|i| match b >> (32 + i * 2) & 3 {
            0 => p,
            1 => q,
            2 => (2 * p + q) / 3,
            _ => (p + 2 * q) / 3,
        })
    }

    #[test]
    fn packed_points_are_close_to_what_they_were() {
        assert!(unpack(pack([255; 16], 63)).iter().all(|&v| v == 31));
        assert!(unpack(pack([0; 16], 63)).iter().all(|&v| v == 0));
        for by in [17, 9, 3] {
            let slope: [u8; 16] = std::array::from_fn(|i| (i * by) as u8);
            for (was, now) in slope.iter().zip(unpack(pack(slope, 63))) {
                assert!((u32::from(*was) >> 3).abs_diff(now) <= 6, "{was} {now}");
            }
        }
    }

    #[test]
    fn the_packed_picture_follows_the_drawing_and_thins_out() {
        let mut s = Sheet::new([0.0, 0.0], SIDE, FADE, 180_000, 0);
        s.draw(&Line { a: [-400.0, 1.0], b: [400.0, 1.0], at: 0, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] });
        let row = ((s.from[1] + SPAN - 1.0) / STEP) as usize;
        let at = |x: f32| {
            let x = ((x - s.from[0]) / STEP) as usize;
            unpack(s.packed[row / 4 * BLOCKS + x / 4])[row % 4 * 4 + x % 4]
        };
        assert!(at(0.0) < 7 && at(-150.0) < 7);
        assert!((7..20).contains(&at(SPAN * (0.5 - FADE * 0.35))));
        assert!(at(SPAN * 0.5 - 0.5) >= 24);
    }

    #[test]
    fn what_was_only_expected_is_taken_back() {
        for (side, fade) in [(SIDE, FADE), (NEAR_SIDE, 0.0)] {
            let mut s = Sheet::new([0.0, 0.0], side, fade, 180_000, 0);
            s.draw(&Line { a: [0.0, 0.0], b: [5.0, 0.0], at: 0, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] });
            let (cover, packed, fine) = (s.cover.clone(), s.packed.clone(), s.fine.clone());
            let mut was = Noted::default();
            s.draw_noting(&Line { a: [5.0, 0.0], b: [7.0, 1.0], at: 0, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] }, Some(&mut was));
            s.draw_noting(&Line { a: [5.0, 0.0], b: [7.0, 0.5], at: 0, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] }, Some(&mut was));
            assert!(s.packed != packed && (s.fine != fine) == (fade == 0.0));
            s.undo(was);
            assert!(s.cover == cover && s.packed == packed && s.fine == fine);
        }
    }

    #[test]
    fn a_wheel_is_expected_where_it_goes() {
        let start = Instant::now();
        let mut w = Wheel::new([0.0, 0.0], 0, 0, HALF);
        assert!(w.ahead(0.03).is_none());
        for i in 0..10 {
            w.at = [i as f32 * 0.32, 0.0]; // 20 m/s, looked at each 16 ms
            w.look(w.at, start + std::time::Duration::from_millis(i * 16));
        }
        let l = w.ahead(0.03).unwrap();
        assert!(l.a == w.at && (l.b[0] - w.at[0] - 20.0 * 0.03).abs() < 0.05, "{l:?}");
        // Standing: nothing.
        for i in 10..20 {
            w.look(w.at, start + std::time::Duration::from_millis(i * 16));
        }
        assert!(w.ahead(0.03).is_none());
    }

    #[test]
    fn many_lines_at_once_give_the_same_picture() {
        let lines: Vec<Line> = (0..200)
            .map(|i| {
                let t = i as f32 * 0.37;
                Line { a: [t.sin() * 90.0, t.cos() * 70.0], b: [t.sin() * 90.0 + 3.0, t.cos() * 70.0 - 2.0], at: 0, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] }
            })
            .collect();
        let (mut one, mut all) = (Sheet::new([0.0, 0.0], SIDE, FADE, 180_000, 0), Sheet::new([0.0, 0.0], SIDE, FADE, 180_000, 0));
        for l in &lines {
            one.draw(l);
        }
        all.draw_all(lines.into_iter(), &[]);
        assert!(one.cover == all.cover && one.packed == all.packed);
    }

    /// The lines of a car that drives along a way (where its rear axle is after so many m, and which
    /// way it faces) at a speed (m/s): all its wheels rolled, and what is kept of them.
    fn drive(way: impl Fn(f32) -> ([f32; 2], f32), long: f32, speed: f32, from: u64, whose: Whose, stays: Stays) -> [Vec<Line>; 2] {
        const WHEELS: [[f32; 2]; 4] = [[2.7, 0.8], [2.7, -0.8], [0.0, 0.8], [0.0, -0.8]];
        let mut had = Had { head: SetHead { _other: 0, count: 4, list: 0 }, wheels: (0..4).map(|w| (w, Contact { touch: 1, _other: [0; 3], at: [0.0; 3] })).collect(), times: 0, left: VecDeque::new(), way: None, pulls: None, ask: 0 };
        let mut rolling: HashMap<usize, Wheel> = HashMap::new();
        let mut its = Way::new((from / 500) as u32);
        let (mut all, mut kept) = (Vec::new(), Vec::new());
        for i in 0.. {
            let (now, on) = (from + i * 16, i as f32 * 0.016 * speed);
            if on > long {
                break;
            }
            let (p, turn) = way(on);
            let mut ended = Vec::new();
            its.on(if i == 0 { 0.0 } else { 0.016 * speed }, 3.2);
            let place = |[ahead, left]: [f32; 2]| [p[0] + turn.cos() * ahead - turn.sin() * left, p[1] + turn.sin() * ahead + turn.cos() * left];
            let steps: Vec<_> = (0..4).filter_map(|w| Some([rolling.get(&w)?.at, place(WHEELS[w])])).collect();
            its.turn(&steps);
            for (w, at) in WHEELS.map(place).into_iter().enumerate() {
                let w_ = rolling.entry(w).or_insert_with(|| Wheel { whose, pass: its.pass(), ..Wheel::new(at, 0, now, HALF) });
                w_.seen = now;
                if (at[0] - w_.at[0]).hypot(at[1] - w_.at[1]) >= 0.05 {
                    let step = w_.step(at, 0, now, &its, its.pass_of(at, WHEELS.into_iter().map(place), false));
                    ended.extend(w_.roll(at, 0, now).map(|l| (w, l)));
                    (w_.pass, w_.tread[1]) = (step.pass, step.tread[1]);
                }
            }
            all.extend(ended.iter().map(|(_, l)| *l));
            had.keep(&ended, &rolling, stays, &mut kept);
        }
        let rests: Vec<Line> = rolling.values().filter_map(Wheel::rest).collect();
        all.extend(rests.iter().copied());
        kept.extend(rests);
        [all, kept]
    }

    /// Of a track all is kept or nothing: wherever cars drove, straight on or round a bend, close to
    /// each other's tracks and across them, the picture of what is kept is the one of all they rolled,
    /// now and while the snow closes in.
    #[test]
    fn what_is_kept_is_as_wide_as_what_was_rolled() {
        let stays = Stays([60_000, 60_000, 60_000]);
        let bend = |off: f32| move |s: f32| {
            // 40 m straight on, then round 35 m.
            let turn = ((s - 40.0).max(0.0) / 35.0).min(1.2);
            let on = s.min(40.0);
            let p = [on + 35.0 * turn.sin() + (s - 82.0).max(0.0) * 1.2f32.cos(), 35.0 * (1.0 - turn.cos()) + (s - 82.0).max(0.0) * 1.2f32.sin()];
            ([p[0] - 45.0 - turn.sin() * off, p[1] - 10.0 + turn.cos() * off], turn)
        };
        let (mut all, mut kept) = (Vec::new(), Vec::new());
        for i in 0..14u64 {
            // Side by side by some cm, each some seconds after the one before.
            let off = ((i * 7) % 13) as f32 * 0.035 - 0.2;
            let [a, k] = drive(bend(off), 90.0, [9.0, 14.0, 5.0][i as usize % 3], 1000 + i * 2500, [Others, Player][i as usize / 7], stays);
            all.extend(a);
            kept.extend(k);
        }
        // Round the bend, in shorter lines, a rear wheel goes its own way.
        assert!(kept.len() * 10 < all.len() * 9, "{} of {}", kept.len(), all.len());
        for now in [38_000, 50_000, 62_000, 74_000, 86_000] {
            let draw = |lines: &[Line]| {
                let mut s = Sheet::new([0.0, 0.0], NEAR_SIDE, 0.0, stays, now);
                s.draw_all(lines.iter().copied(), &[]);
                s
            };
            let (a, k) = (draw(&all), draw(&kept));
            // As far as the edge moves by some 3 cm and a step of the red; with this much cover nothing is
            // seen of a track.
            let most = a.cover.iter().zip(&k.cover).map(|(a, k)| (*k.min(&150)).saturating_sub(*a)).max().unwrap();
            assert!(f32::from(most) <= 0.034 / SOFT * 255.0 + 9.0, "{most} at {now}");
            let most = a.press.iter().zip(&k.press).filter(|(a, _)| **a < 160).map(|(a, k)| k.saturating_sub(*a)).max().unwrap();
            assert!(f32::from(most) <= 0.06 / PRESS * 255.0, "pressed: {most} at {now}");
            assert!(a.cover.iter().zip(&k.cover).all(|(a, k)| k >= a));
        }
    }

    /// The red of a picture's point (0 to 1), as a card reads it.
    fn point(s: &Sheet, x: usize, y: usize) -> f32 {
        match s.fine.get(y * s.side + x) {
            Some(c) => f32::from(c >> 11) / 31.0,
            None => unpack(s.packed[y / 4 * (s.side / 4) + x / 4])[y % 4 * 4 + x % 4] as f32 / 31.0,
        }
    }

    /// The same at a place: between four points.
    fn between(s: &Sheet, p: [f32; 2]) -> f32 {
        let (u, v) = ((p[0] - s.from[0]) / STEP - 0.5, (s.from[1] + s.span() - p[1]) / STEP - 0.5);
        let (x, y, a, b) = (u as usize, v as usize, u.fract(), v.fract());
        (point(s, x, y) * (1.0 - a) + point(s, x + 1, y) * a) * (1.0 - b) + (point(s, x, y + 1) * (1.0 - a) + point(s, x + 1, y + 1) * a) * b
    }

    /// Near the camera a track's sides are straight wherever it lies: on a road, where the snow ends
    /// between the first two of these covers, and on a lawn, where it does between the others and the
    /// track is a little wider. (In blocks they swing by 6 cm.)
    #[test]
    fn near_the_camera_the_sides_are_straight() {
        for (i, half) in [HALF_THIN, HALF, 0.17, HALF_WIDE].into_iter().cycle().take(40).enumerate() {
            let ((sin, cos), off) = ((i as f32 * 0.16 + 0.05).sin_cos(), i as f32 * 0.013);
            let mut s = Sheet::new([0.0, 0.0], 128, 0.0, 15_000, 1);
            let to = |t: f32, side: f32| [t * cos - (side + off) * sin, t * sin + (side + off) * cos];
            s.draw(&Line { a: to(-6.0, 0.0), b: to(6.0, 0.0), at: 1, half, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] });
            for (cover, swings, wider) in [(EDGE, 0.02, 0.0), (0.5, 0.012, 0.025), (0.6, 0.012, 0.045), (0.75, 0.022, 0.08)] {
                for way in [-1.0, 1.0] {
                    let (mut least, mut most) = (9.0f32, 0.0f32);
                    for along in 0..160 {
                        let ends = (0..80).map(|n| half - 0.03 + n as f32 * 0.002).find(|&n| between(&s, to(along as f32 * 0.025 - 2.0, n * way)) >= cover).unwrap();
                        (least, most) = (least.min(ends), most.max(ends));
                    }
                    assert!(most - least < swings, "{half} at {cover}, {i}: {least} to {most}");
                    assert!(((least + most) * 0.5 - half - wider).abs() < 0.007, "{half} at {cover}, {i}: {least} to {most}");
                }
            }
        }
    }

    /// Its softer sides do not keep a track there open till all of it goes at once: also on a lawn the
    /// snow has closed in on it by then (how many cm are bare of the most snow it needs).
    #[test]
    fn near_the_camera_a_track_ends_bit_by_bit() {
        for half in [HALF_THIN, HALF, 0.17, HALF_WIDE] {
            let [new, later, last] = [0.0, 0.6, 0.99].map(|late| {
                let mut s = Sheet::new([0.0, 0.0], 128, 0.0, 100_000, 50_001 + (late * 50_000.0) as u64);
                s.draw(&Line { a: [-5.0, -2.0], b: [5.0, 1.7], at: 1, half, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] });
                (0..20_000).filter(|n| between(&s, [(n / 200) as f32 * 0.03 - 1.5, (n % 200) as f32 * 0.01 - 1.15]) < 0.675).count() as f32 / 100.0
            });
            assert!(new > half * 200.0 && (new * 0.3..new * 0.7).contains(&later) && last < 1.0, "{half}: {new} {later} {last}");
        }
    }

    /// Only a line of the same vehicle, just before, there and at that height, spares another.
    #[test]
    fn a_rear_wheel_in_its_front_wheels_track_keeps_no_line() {
        let stays = Stays([64_000, 640_000, 64_000]);
        let l = Line { a: [0.0, 0.0], b: [3.0, 0.5], at: 100_000, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] };
        let front = [Line { a: [-2.0, -0.333], b: [1.0, 0.167], at: 99_000, ..l }, Line { a: [1.0, 0.167], b: [4.0, 0.667], at: 99_500, ..l }];
        let nothing = |l: &Line, others: &[Line]| adds_nothing(l, others.iter(), stays);
        assert!(nothing(&l, &front) && !nothing(&l, &front[..1]) && !nothing(&l, &[]));
        let by = |v: f32| Line { a: [l.a[0], l.a[1] + v], b: [l.b[0], l.b[1] + v], ..l };
        assert!(nothing(&by(0.015), &front) && !nothing(&by(0.03), &front) && !nothing(&by(-0.03), &front));
        assert!(!nothing(&Line { half: HALF + 0.05, ..l }, &front) && nothing(&Line { half: HALF - 0.05, ..by(0.05) }, &front));
        assert!(nothing(&Line { at: 101_000, ..l }, &front) && !nothing(&Line { at: 101_600, ..l }, &front));
        assert!(!nothing(&Line { whose: Player, ..l }, &front) && !nothing(&Line { z: [high(3.0); 2], ..l }, &front));
        // Straight on only the front wheels' lines are kept, and of one that backs up again not all.
        let [all, kept] = drive(|s| ([s, 5.0], 0.0), 60.0, 10.0, 1000, Others, stays);
        assert!(kept.len() * 2 <= all.len() + 8, "{} of {}", kept.len(), all.len());
        let [all, kept] = drive(|s| ([if s < 30.0 { s } else { 60.0 - s }, 5.0], 0.0), 60.0, 20.0, 1000, Others, stays);
        assert!(kept.len() * 3 < all.len() * 2, "{} of {}", kept.len(), all.len());
    }

    #[test]
    fn every_length_works() {
        for (side, _) in LENGTHS {
            assert_eq!(side % 4, 0);
            let mut s = Sheet::new([50.0, 60.0], side, FADE, stays(), 0);
            let l = Line { a: [50.0, 60.0], b: [54.0, 60.0], at: 0, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] };
            assert!(s.draw(&l) && !s.draw(&l));
            assert_eq!((s.cover.len(), s.packed.len()), (side * side, side * side / 16));
        }
    }

    /// The bare points across a track of this age (ms).
    fn width(age: u64) -> usize {
        let mut s = Sheet::new([0.0, 0.0], SIDE, FADE, 6000, 100_000);
        s.draw_all([Line { a: [-5.0, 0.0], b: [5.0, 0.0], at: 100_000 - age, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] }].into_iter(), &[]);
        (-10..10).filter(|&i| f32::from(at(&s, [0.03, i as f32 * STEP])) < EDGE * 255.0 - 1.0).count()
    }

    #[test]
    fn the_snow_closes_in_on_an_old_track() {
        assert!(width(0) >= 2 && width(0) == width(2900));
        assert!((1..=width(0)).contains(&width(4000)));
        assert_eq!((width(5900), width(6000), width(9000)), (0, 0, 0));
    }

    #[test]
    fn what_a_wheel_left_stays_his_who_drove() {
        let mut w = Wheel::new([0.0, 0.0], 0, 0, HALF);
        w.roll([1.0, 0.0], 0, 100);
        w.seen = 100;
        assert!(w.taken(Others, 200).is_none() && w.rest().is_some());
        let before = w.taken(Player, 200).unwrap();
        assert_eq!((before.a, before.b, before.at, before.whose), ([0.0, 0.0], [1.0, 0.0], 100, Others));
        assert!(w.rest().is_none());
        w.roll([2.0, 0.0], 0, 300);
        let after = w.rest().unwrap();
        assert_eq!((after.a, after.b, after.whose), ([1.0, 0.0], [2.0, 0.0], Player));
    }

    /// The bare points across a line of each, as old as said (ms): the others', then the player's.
    fn widths(s: &Sheet) -> [usize; 2] {
        [-5.0, 5.0].map(|y: f32| {
            let x = s.side / 2;
            let y = ((s.from[1] + s.span() - y) / STEP) as usize;
            (y - 10..y + 10).filter(|y| f32::from(s.cover[y * s.side + x]) < EDGE * 255.0 - 1.0).count()
        })
    }

    fn one_of_each(age: u64, now: u64) -> [Line; 2] {
        [(-5.0, Others), (5.0, Player)].map(|(y, whose)| Line { a: [-5.0, y], b: [5.0, y], at: now - age, half: HALF, z: [0; 2], whose, pressed: false, pass: 0, tread: [0; 2] })
    }

    #[test]
    fn his_tracks_and_the_others_go_by_their_own_times() {
        let look = |[others, his]: [u64; 2], age: u64| {
            let mut s = Sheet::new([0.0, 0.0], NEAR_SIDE, 0.0, Stays([others, his, others]), 1_000_000);
            s.draw_all(one_of_each(age, 1_000_000).into_iter(), &[]);
            widths(&s)
        };
        let [whole, same] = look([15_000, 600_000], 1000);
        assert!(whole >= 2 && whole == same);
        // Of the same age: the one is gone, the other as it was; and the other way round.
        assert_eq!((look([15_000, 600_000], 15_000), look([600_000, 15_000], 15_000)), ([0, whole], [whole, 0]));
        assert_eq!(look([15_000, 600_000], 600_000), [0, 0]);
        let [others, his] = look([60_000, 15_000], 12_000);
        assert!(others == whole && his < whole, "{others} {his}");
    }

    #[test]
    fn what_stays_longer_is_kept_longer() {
        let mut s = Store::default();
        for l in (0..100).flat_map(|i| one_of_each(0, 1000 + i)) {
            s.add(l);
        }
        assert_eq!(s.count, [100, 100]);
        s.prune(1050 + 15_000, Stays([15_000, 600_000, 15_000]));
        assert_eq!((s.count, s.all()), ([49, 100], 149));
        s.prune(1050 + 600_000, Stays([15_000, 600_000, 15_000]));
        assert_eq!(s.count, [0, 49]);
        // Of too many the oldest go, but none of the few of the player's.
        for i in 0..=LINES as u64 {
            s.add(Line { a: [i as f32 * 0.001, 0.0], ..one_of_each(0, 600_000 + i % 1000)[0] });
        }
        s.prune(601_050, Stays([1060, 600_000, 1060]));
        assert!(s.count[1] == 49 && s.count[0] > LINES / 2 && s.all() <= LINES, "{:?}", s.count);
    }

    /// The times are those the menu's choices say, and "as others" is what the others have.
    #[test]
    fn the_menu_says_how_long_each_stay() {
        use crate::settings as set;
        let time = |t: &str| {
            let (n, unit) = t.split_once(' ').unwrap();
            n.parse::<u64>().unwrap() * if unit.starts_with("minute") { 60_000 } else { 1000 }
        };
        for (snowing, others, yours) in [(false, set::TRACKS_STAY, set::YOUR_TRACKS_STAY), (true, set::TRACKS_SNOWING, set::YOUR_TRACKS_SNOWING)] {
            let (others, yours) = (&set::CHOICES[others], &set::CHOICES[yours]);
            assert_eq!((yours.choices[0], yours.default), ("as others", 0));
            for (o, other) in others.choices.iter().enumerate() {
                for (y, your) in yours.choices.iter().enumerate() {
                    // The two of the other weather say nothing.
                    let mut to = Choices {
                        length: 1, stay: 3, stay_snowing: 3, yours: 2, yours_snowing: 2, bare: 1, around: None, bubble: 0, never_bare: false, feet: false,
                        marks: false, wind: 0.0, cars: false, lies: 0.0, fell: 0.0, snowing, water: false,
                    };
                    *(if snowing { &mut to.stay_snowing } else { &mut to.stay }) = o as u8;
                    *(if snowing { &mut to.yours_snowing } else { &mut to.yours }) = y as u8;
                    assert_eq!(Stays::chosen(&to), Stays([time(other), if y == 0 { time(other) } else { time(your) }, 60_000]), "{other}, {your}");
                }
            }
            assert_eq!(yours.choices.last(), Some(&"10 minutes"));
        }
    }

    /// A picture as it is looked after: at each look a part, from the first of these times to the
    /// last; how often lines were asked for.
    fn look_after(s: &mut Sheet, store: &Store, from: u64, to: u64) -> usize {
        let mut asked = 0;
        for now in (from..=to).step_by(15) {
            s.now = now;
            s.refresh(|from, span| {
                asked += 1;
                store.around(from, span)
            });
        }
        asked
    }

    #[test]
    fn another_choice_in_the_menu_is_seen_at_once() {
        let mut store = Store::default();
        one_of_each(20_000, 1_000_000).into_iter().for_each(|l| store.add(l));
        let mut s = Sheet::new([0.0, 0.0], NEAR_SIDE, 0.0, Stays([300_000, 300_000, 300_000]), 1_000_000);
        s.draw_all(store.around(s.from, s.span()).lines.into_iter(), &[]);
        let whole = widths(&s);
        assert!(whole[0] >= 2 && whole[0] == whole[1]);
        // For both, for lines already there: in one round, and back again.
        let mut now = 1_000_000;
        for (stays, seen) in [([15_000, 300_000], [0, whole[1]]), ([60_000, 15_000], [whole[0], 0]), ([120_000, 120_000], whole)] {
            s.tell(now, Stays([stays[0], stays[1], stays[0]]));
            look_after(&mut s, &store, now, now + 1300);
            now += 1300;
            assert_eq!((widths(&s), s.hurry), (seen, 0), "{stays:?}");
        }
    }

    /// What is drawn anew only where something looks another way by now is in the end as if all
    /// of it was; and where nothing does, nothing is even asked for.
    #[test]
    fn a_picture_looked_after_is_the_one_drawn_anew() {
        let line = |i: u64, whose: Whose| {
            let t = i as f32 * 0.77 + if whose == Player { 0.4 } else { 0.0 };
            let p = [t.sin() * 50.0, (t * 1.3).cos() * 50.0];
            Line { a: p, b: [p[0] + 3.5 * t.cos(), p[1] + 3.5 * t.sin()], at: 1000 + i * 25, half: if i % 7 == 0 { -0.5 } else { HALF }, z: [0; 2], whose, pressed: i % 7 > 4, pass: if i % 3 == 0 || i % 7 == 0 { 0 } else { Way::new(i as u32 / 5).pass() }, tread: [i as u16 * 37, i as u16 * 37 + 6400] }
        };
        let lines: Vec<Line> = (0..400).flat_map(|i| [line(i, Others), line(i, Player)]).collect();
        for (side, fade) in [(NEAR_SIDE, 0.0), (2048, FADE)] {
            let mut store = Store::default();
            lines.iter().for_each(|l| store.add(*l));
            let mut s = Sheet::new([3.0, 7.0], side, fade, Stays([15_000, 80_000, 15_000]), 11_000);
            s.draw_all(lines.iter().copied(), &[]);
            // By then the others' are all gone, and the snow closes in on none of his.
            let end = 11_000 + 15_000 + 5500;
            let asked = look_after(&mut s, &store, 11_000, end);
            let mut anew = Sheet::new([3.0, 7.0], side, fade, Stays([15_000, 80_000, 15_000]), end);
            anew.draw_all(lines.iter().copied(), &[]);
            assert!(s.packed == anew.packed && s.cover == anew.cover && s.height == anew.height && s.press == anew.press && s.fine == anew.fine, "{side}");
            assert!(anew.marked.iter().any(|&m| m));
            // A twelfth of the longer time goes by with little to do, and before that nothing at all.
            let more = look_after(&mut s, &store, end, end + 1500);
            assert!(asked > 100 && more < 20, "{side}: {asked} {more}");
            let mut quiet = Sheet::new([3.0, 7.0], side, fade, Stays([15_000, 600_000, 15_000]), 11_000);
            quiet.draw_all(lines.iter().copied().filter(|l| l.whose == Player), &[]);
            assert_eq!(look_after(&mut quiet, &store, 11_000, 11_000 + 45_000), 0);
        }
    }

    /// While the snow closes in, a picture looked after is never far behind one drawn anew.
    #[test]
    fn the_snow_closes_in_on_each_in_its_time() {
        let mut store = Store::default();
        let lines = one_of_each(0, 1000);
        lines.into_iter().for_each(|l| store.add(l));
        let mut s = Sheet::new([0.0, 0.0], NEAR_SIDE, 0.0, Stays([15_000, 60_000, 15_000]), 1000);
        s.draw_all(lines.into_iter(), &[]);
        // What is bare of the two, as a card may see it.
        let bare = |s: &Sheet| [-5.0, 5.0].map(|y: f32| {
            let y = ((s.from[1] + s.span() - y) / STEP) as usize;
            (y - 6..y + 6).map(|y| 255 - i32::from(s.cover[y * s.side + s.side / 2])).sum::<i32>()
        });
        let whole = bare(&s);
        for now in (1000..68_000).step_by(500) {
            look_after(&mut s, &store, now, now + 485);
            let anew = |now: u64| {
                let mut s = Sheet::new([0.0, 0.0], NEAR_SIDE, 0.0, Stays([15_000, 60_000, 15_000]), now);
                s.draw_all(lines.into_iter(), &[]);
                bare(&s)
            };
            // Not before its time, and no later than a twelfth of it and a round.
            let (is, now) = (bare(&s), now + 485);
            for (i, late) in [(0, 2600), (1, 6300)] {
                assert!((anew(now)[i]..=anew(now.saturating_sub(late).max(1000))[i]).contains(&is[i]), "{i} at {now}: {is:?}, whole {whole:?}");
            }
        }
        assert_eq!(bare(&s), [0, 0]);
    }

    fn bubble(cam: [f32; 2], far: f32, out: impl Into<Stays>, stays: impl Into<Stays>) -> Bubble {
        Bubble { cam, far, out: out.into(), stays: stays.into() }
    }

    /// A picture and the store as he goes about with the bubble (which is as `he` says by the time, s).
    /// `see`: ten times a second.
    fn goes_about(store: &mut Store, (side, fade): (usize, f32), ms: std::ops::Range<u64>, he: impl Fn(f32) -> Bubble, mut see: impl FnMut(&mut Store, &mut Sheet)) -> Sheet {
        let (mut s, mut last) = (None::<Sheet>, None::<Bubble>);
        for now in ms.step_by(20) {
            let b = he(now as f32 / 1000.0);
            if now % HOLDS == 0 || last.replace(b).is_none_or(|l| b != Bubble { cam: b.cam, ..l }) {
                store.hold(b, now);
                store.prune(now, b.out);
            }
            if s.as_ref().is_none_or(|s| s.off(b.cam, if fade == 0.0 { NEAR_LOOSE } else { s.span() * LOOSE })) {
                let found = store.around(b.cam.map(|v| v - side as f32 * STEP * 0.5), side as f32 * STEP);
                Sheet::lay(&mut s, b.cam, side, fade, now, &found);
            }
            let s = s.as_mut().unwrap();
            s.tell(now, b.out);
            s.hold(b);
            s.refresh(|from, span| store.around(from, span));
            if now % 100 == 0 {
                see(store, s);
            }
        }
        s.unwrap()
    }

    /// How bare or pressed the points about a place are, all of them together.
    fn seen_about(s: &Sheet, p: [f32; 2]) -> u32 {
        let (x, y) = (((p[0] - s.from[0]) / STEP) as usize, ((s.from[1] + s.span() - p[1]) / STEP) as usize);
        let all = (y - 8..y + 8).flat_map(|y| (x - 8..x + 8).map(move |x| y * s.side + x));
        all.map(|i| 255 - u32::from(s.cover[i]) + s.press.get(i).map_or(0, |p| 255 - u32::from(*p))).sum()
    }

    /// A wheel's line, a print, and where something burnt, at these places.
    fn one_of_all(at: [[f32; 2]; 3], when: u64) -> [Line; 3] {
        let l = Line { a: at[0], b: [at[0][0] + 3.0, at[0][1]], at: when, half: HALF, z: [high(2.0); 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] };
        [l, feet::print_at([at[1][0], at[1][1], 2.0], [1.0, 0.0], [-0.03, 0.11], 0.0, when, Player), Line { a: at[2], b: at[2], half: -1.0, whose: Nobody, ..l }]
    }

    /// In the bubble all stays as it was left until he leaves, while snow falls too, or for the bubble's own
    /// time, whatever it is; what lies farther off goes in its time. Once he left, it goes by the usual times
    /// from there.
    #[test]
    fn in_the_bubble_all_stays_longer() {
        let (near, off) = ([[3.0, 4.0], [-6.0, 1.0], [2.0, -12.0]], [[41.0, 4.0], [-44.0, 1.0], [2.0, -45.0]]);
        for (kind, inside) in [((NEAR_SIDE, 0.0), FOR_GOOD), ((2048, FADE), FOR_GOOD), ((NEAR_SIDE, 0.0), 60_000), ((2048, FADE), 60_000)] {
            // He stands for 3 minutes, with a minute of snowfall in it, then walks 45 m off.
            let he = |t: f32| bubble([(t - 180.0).clamp(0.0, 9.0) * 5.0, 0.0], 25.0, if (60.0..120.0).contains(&t) { Stays([10_000, 10_000, 30_000]) } else { Stays([15_000, 15_000, 30_000]) }, inside);
            let mut store = Store::default();
            store.hold(he(1.0), 1000);
            one_of_all(near, 1000).into_iter().chain(one_of_all(off, 1000)).for_each(|l| store.add(l));
            for (x, i) in [(-14.0, 0..40), (-44.0, 0..40)].into_iter().flat_map(|(x, i)| i.map(move |i| (x, i))) {
                store.blow(&wind::Gust { by: 0, mid: [x, 14.0], z: 2.0, wind: 1.0, passed: 0.05, now: 1000 + i * 50 }, 30_000);
            }
            let places = [near[0], [-5.96, 1.0], near[2], [-14.0, 14.0], off[0], [-43.96, 1.0], off[2], [-44.0, 14.0]];
            let mut told: Vec<(f32, [u32; 8])> = Vec::new();
            goes_about(&mut store, kind, 3000..230_000, he, |_, s| {
                let all = places.map(|p| if s.off(p, s.span() * 0.5 - 3.0) { 0 } else { seen_about(s, p) });
                told.push((s.now as f32 / 1000.0, all));
            });
            let first = told[0].1;
            // The large one has no prints.
            assert!((0..8).all(|i| (first[i] > 500) == (i % 4 != 1 || kind.1 == 0.0)), "{first:?}");
            let at = |t: f32| told.iter().find(|v| v.0 >= t).unwrap().1;
            for (t, all) in &told {
                assert!(*t < 36.0 || all[4..] == [0; 4], "{inside} at {t}: {all:?}");
                if inside == FOR_GOOD {
                    assert!(*t > 185.0 || all[..4] == first[..4], "at {t}: {all:?}");
                    // By then he was 35 m away from the last of them for longer than what burnt stays.
                    assert!(*t < 188.0 + 34.0 || all[..4] == [0; 4], "at {t}: {all:?}");
                } else {
                    // The wind was gone 2 s after the others.
                    assert!(*t > 30.0 || all[..4] == first[..4], "at {t}: {all:?}");
                    assert!(*t < 70.0 || all[..4] == [0; 4], "at {t}: {all:?}");
                }
            }
            let line = |t: f32| at(t)[0];
            if inside == FOR_GOOD {
                // The others' line is whole half its time after he left, and gone after all of it.
                assert!(line(195.0) == first[0] && (1..first[0]).contains(&line(199.5)) && line(207.0) == 0, "{} {} {} {}", first[0], line(195.0), line(199.5), line(207.0));
            } else {
                assert!((1..first[0]).contains(&line(47.0)) && line(31.0) > line(58.0) && line(58.0) > 0, "{} {} {}", line(31.0), line(47.0), line(58.0));
            }
            assert_eq!((store.all(), store.swept.len(), store.inside), (0, 0, 0));
        }
    }

    /// As something goes in and out, as snowfall begins and ends, the times or the radius are others, and the
    /// bubble is off for a while, as much of its time is gone as before: it goes on by the time it has where it
    /// is, never comes back and never goes all at once.
    #[test]
    fn nothing_jumps_whatever_changes() {
        for (kind, turns) in [((NEAR_SIDE, 0.0), 0..2u32), ((2048, FADE), 2..3)] {
            for turn in turns {
                let of = |t: f32, n: u32, every: f32| (((t / every) as u32).wrapping_add(turn).wrapping_mul(2_654_435_761) >> (n * 3 + 4)) as usize;
                let he = |t: f32| {
                    let (snowing, on) = (of(t, 0, 13.0) % 2 == 1, of(t, 1, 31.0) % 4 != 0);
                    // Without the bubble another usual time is seen at once, as ever.
                    let to = Choices {
                        length: 1, stay: 1, stay_snowing: if on { 1 } else { 3 }, yours: 0, yours_snowing: 0, bare: 0, around: on.then_some([[of(t, 2, 17.0) as u8 % 3, of(t, 3, 23.0) as u8 % 5], [1, of(t, 4, 19.0) as u8 % 5]]),
                        bubble: 0, never_bare: false, feet: false, marks: false, wind: 0.0, cars: false, lies: 0.0, fell: 0.0, snowing, water: false,
                    };
                    let cam = [(t * 0.21 + turn as f32).sin() * 40.0, 0.0];
                    Bubble { cam, ..Bubble::chosen(&to, cam, Stays::chosen(&to)) }
                };
                let mut store = Store::default();
                let l = one_of_all([[3.0, 4.0], [-6.0, 1.0], [2.0, -12.0]], 1000)[0];
                store.hold(he(1.0), 1000);
                store.add(l);
                // How much is gone, by the time it has at each moment.
                let (gone, last) = (std::cell::Cell::new(0.0f64), std::cell::Cell::new(1.0f32));
                let was = std::cell::Cell::new(false);
                let mut told = Vec::new();
                goes_about(&mut store, kind, 1000..400_000, |t| {
                    let b = he(t);
                    was.set(b.holds([4.5, 4.0], was.get()));
                    gone.set(gone.get() + f64::from(t - last.replace(t)) * 1000.0 / b.stay(Others).0[usize::from(was.get())] as f64);
                    b
                }, |store, s| {
                    if let Some(is) = store.squares.values().flatten().next() {
                        let used = store.bubble.stay(Others).used(is.at, s.now);
                        // It is looked at twice a second.
                        assert!((used - gone.get()).abs() < 0.12, "{turn} at {}: {used} for {}", s.now, gone.get());
                    } else {
                        assert!(gone.get() > 0.9, "{turn} at {}: {}", s.now, gone.get());
                    }
                    let there = !s.off([4.5, 4.0], s.span() * 0.5 - 3.0);
                    told.push((s.now, gone.get(), if there { Some(seen_about(s, [4.5, 4.0])) } else { None }));
                });
                let whole = told.iter().find_map(|t| t.2).unwrap();
                for w in told.windows(2) {
                    let (Some(a), Some(b)) = (w[0].2, w[1].2) else { continue };
                    assert!(b <= a && a - b < whole * 45 / 100, "{turn} at {}: {a} {b} of {whole}", w[1].0);
                    assert!(w[1].1 > 0.42 || b == whole, "{turn} at {}: {}", w[1].0, w[1].1);
                }
                assert!(told.last().unwrap().1 > 1.0 && told.last().unwrap().2.is_none_or(|v| v == 0));
            }
        }
    }

    /// The camera goes to and fro where it ends: what was in it stays in it all the while, and nothing that was
    /// covered is ever bare again.
    #[test]
    fn nothing_flickers_where_it_ends() {
        let he = |t: f32| bubble([(t * 1.7).sin() * 4.5, (t * 1.1).cos() * 4.5], 25.0, 15_000, FOR_GOOD);
        let mut store = Store::default();
        store.hold(bubble([0.0; 2], 25.0, 15_000, FOR_GOOD), 1000);
        // By how far off they are.
        let ways: Vec<f32> = (0..24).map(|i| 14.0 + i as f32 * 1.3).collect();
        ways.iter().for_each(|x| store.add(Line { a: [*x, -1.0], b: [*x, 1.0], at: 1000, half: HALF, z: [high(2.0); 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] }));
        let mut told: Vec<Vec<u32>> = Vec::new();
        goes_about(&mut store, (NEAR_SIDE, 0.0), 1000..90_000, he, |_, s| told.push(ways.iter().map(|x| seen_about(s, [*x, 0.0])).collect()));
        let first = told[0].clone();
        for (i, x) in ways.iter().enumerate() {
            assert!(told.windows(2).all(|w| w[1][i] <= w[0][i]), "{x}");
            assert!(*x > 25.0 || told.iter().all(|t| t[i] == first[i]), "{x}");
            assert!(*x < 36.0 || told.last().unwrap()[i] == 0, "{x}");
        }
    }

    /// Without the bubble all goes as if there were no such thing, to the bit.
    #[test]
    fn without_the_bubble_all_is_as_it_was() {
        let lines: Vec<Line> = (0..900).map(|i| {
            let t = i as f32 * 0.77;
            let p = [t.sin() * 50.0, (t * 1.3).cos() * 50.0];
            Line { a: p, b: [p[0] + 3.5 * t.cos(), p[1] + 3.5 * t.sin()], at: 1000 + i * 25, half: if i % 7 == 0 { -0.5 } else { HALF }, z: [high(t % 3.0); 2], whose: [Others, Player, Nobody][i as usize % 3], pressed: i % 7 > 4, pass: if i % 7 == 0 { 0 } else { Way::new(i as u32 / 5).pass() }, tread: [i as u16 * 37, i as u16 * 37 + 6400] }
        }).collect();
        for (side, fade) in [(NEAR_SIDE, 0.0), (2048, FADE)] {
            let mut both = [(); 2].map(|_| (Store::default(), Sheet::new([0.0; 2], side, fade, 15_000, 1000)));
            let mut next = lines.iter();
            for now in (1000..45_000).step_by(20) {
                let off = bubble([0.0; 2], 0.0, 15_000, FOR_GOOD);
                if now % HOLDS == 0 {
                    both[0].0.hold(off, now);
                }
                both[0].1.hold(off);
                let new = if now % 40 == 0 { next.next().map(|l| Line { at: now, ..*l }) } else { None };
                for (store, s) in &mut both {
                    s.tell(now, 15_000.into());
                    new.iter().for_each(|l| (store.add(*l), _ = s.draw(l)).0);
                    s.refresh(|from, span| store.around(from, span));
                    if now % 5000 == 0 {
                        store.prune(now, 15_000);
                    }
                }
                let [a, b] = [&both[0].1, &both[1].1];
                assert!(now % 1000 != 0 || a.packed == b.packed && a.fine == b.fine && a.height == b.height && a.dues == b.dues);
            }
            let all = |s: &Store| { let mut all: Vec<Line> = s.squares.values().flatten().copied().collect(); all.sort_by_key(|l| l.at); all };
            assert!(all(&both[0].0) == all(&both[1].0) && both[0].0.inside == 0 && both[1].0.all() > 100);
        }
    }

    /// Whatever goes in and out and is drawn anew as he goes about: in the end the picture is the one of what
    /// is there; and once he left nothing of it is.
    #[test]
    fn a_picture_he_stood_in_is_the_one_drawn_anew() {
        for (kind, inside) in [((NEAR_SIDE, 0.0), FOR_GOOD), ((2048, FADE), FOR_GOOD), ((NEAR_SIDE, 0.0), 300_000)] {
            let mut store = Store::default();
            let line = |i: u64, now: u64| {
                let t = i as f32 * 0.77;
                let p = [t.sin() * 48.0, (t * 1.3).cos() * 48.0];
                Line { a: p, b: [p[0] + 3.5 * t.cos(), p[1] + 3.5 * t.sin()], at: now, half: if i % 11 == 0 { -0.5 } else { HALF }, z: [high(2.0); 2], whose: [Others, Player][i as usize % 2], pressed: i % 11 > 7, pass: if i % 11 < 6 { Way::new(i as u32 / 5).pass() } else { 0 }, tread: [i as u16 * 37, i as u16 * 37 + 6400] }
            };
            let mut n = 0;
            // About for a minute, then he stands till all that is farther off is gone.
            let he = |t: f32| bubble(if t < 60.0 { [(t * 0.4).sin() * 20.0, (t * 0.27).sin() * 16.0] } else { [24.0f32.sin() * 20.0, 16.2f32.sin() * 16.0] }, 35.0, 15_000, inside);
            let s = goes_about(&mut store, kind, 1000..82_000, he, |store, s| {
                if s.now < 60_000 {
                    let l = line(n, s.now);
                    (store.add(l), _ = s.draw(&l), n += 1).0
                }
            });
            assert!(store.inside > 40 && store.all() < 500, "{} {}", store.inside, store.all());
            let found = store.around(s.from, s.span());
            let mut anew = Some(Sheet::new([900.0; 2], kind.0, kind.1, 15_000, s.now));
            Sheet::lay(&mut anew, s.mid(), kind.0, kind.1, s.now, &found);
            let anew = anew.unwrap();
            assert_eq!(anew.from, s.from);
            // One that he came to while the snow closed in on it is seen as it was a moment before.
            let (other, some) = (s.cover.iter().zip(&anew.cover).filter(|(a, b)| a.abs_diff(**b) > 60).count(), s.cover.iter().filter(|c| **c < 200).count());
            assert!(other * 50 < some, "{other} of {some}");
            if found.lines.iter().all(|l| s.stay(l.whose).used(l.at, s.now) <= 0.5) {
                assert!(s.packed == anew.packed && s.fine == anew.fine);
            }
            // Then he goes away: nothing is left, in what of it is still seen.
            let from = s.now + 20 - s.now % 20;
            let s = goes_about(&mut store, kind, from..from + 60_000, |t| bubble([he(90.0).cam[0] + (t - from as f32 / 1000.0).min(30.0) * 5.0, he(90.0).cam[1]], 35.0, 15_000, inside), |_, _| ());
            assert_eq!((store.all(), s.cover.iter().filter(|c| **c < 255).count(), s.press.iter().filter(|p| **p < 255).count()), (0, 0, 0));
        }
    }

    /// The ground under a parked car the game took away is white again within a second or so, with the bubble
    /// and without, and all else is as it was.
    #[test]
    fn the_ground_of_a_car_taken_away_is_white_again() {
        for far in [0.0, 50.0] {
            let b = if far > 0.0 { bubble([0.0; 2], far, 60_000, FOR_GOOD) } else { Bubble::default() };
            let car = |x: f32| Line { a: [x, 3.0], b: [x, 6.5], at: 0, half: 0.8, z: [high(2.0); 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] };
            let mut store = Store::default();
            store.hold(b, 1000);
            // A track goes by between the two.
            store.add(Line { a: [12.0, -9.0], b: [12.0, -6.0], at: 1000, half: HALF, ..car(0.0) });
            store.add(Line { a: [6.0, -3.0], b: [6.2, 2.0], at: 1000, half: HALF, ..car(0.0) });
            let found = |cars: &[Line], from: [f32; 2], span: f32| {
                let mut found = store.around(from, span);
                found.lines.extend(cars);
                found
            };
            let of = |cars: &[Line]| {
                let mut s = Some(Sheet::new([900.0; 2], NEAR_SIDE, 0.0, 60_000, 2000));
                Sheet::lay(&mut s, [0.0; 2], NEAR_SIDE, 0.0, 2000, &found(cars, [-60.0; 2], 120.0));
                s.unwrap()
            };
            let (mut s, without) = (of(&[car(2.0), car(10.0)]), of(&[car(10.0)]));
            assert!(s.cover != without.cover);
            s.again(&car(2.0));
            let mut took = None;
            for now in (2000..5000).step_by(20) {
                s.tell(now, 60_000.into());
                s.refresh(|from, span| found(&[car(10.0)], from, span));
                took = took.or((s.packed == without.packed && s.cover == without.cover).then_some(now - 2000));
            }
            assert!(took.is_some_and(|t| t <= 1100), "{far}: {took:?}");
            assert!(s.packed == without.packed && s.fine == without.fine && s.height == without.height);
        }
    }

    /// What lies about him is drawn anew only as it looks another way: not at all where nothing grows old, and
    /// a twelfth of the bubble's time apart where it does. Not one line of it is drawn while the times are
    /// others than the picture was told.
    #[test]
    fn what_lies_about_him_is_drawn_once() {
        for (inside, most) in [(FOR_GOOD, 0), (120_000, 14)] {
            let (mut store, b) = (Store::default(), bubble([0.0; 2], 50.0, 15_000, inside));
            store.hold(b, 1000);
            for i in 0..2000u64 {
                let t = i as f32 * 0.77;
                store.add(Line { a: [t.sin() * 40.0, (t * 1.3).cos() * 25.0], b: [t.sin() * 40.0 + 2.0, (t * 1.3).cos() * 25.0], at: 1000 + i, half: HALF, z: [high(2.0); 2], whose: Others, pressed: i % 3 == 0, pass: 0, tread: [0; 2] });
            }
            let mut s = Some(Sheet::new([900.0; 2], NEAR_SIDE, 0.0, 15_000, 3000));
            Sheet::lay(&mut s, [0.0; 2], NEAR_SIDE, 0.0, 3000, &store.around([-60.0; 2], 120.0));
            let mut s = s.unwrap();
            let (cover, mut drawn, mut times) = (s.cover.clone(), s.drawn.clone(), vec![0; s.drawn.len()]);
            for now in (3000..240_000).step_by(20) {
                s.tell(now, 15_000.into());
                s.refresh(|from, span| store.around(from, span));
                times.iter_mut().zip(s.drawn.iter().zip(&drawn)).for_each(|(n, (is, was))| *n += usize::from(is != was));
                drawn.copy_from_slice(&s.drawn);
            }
            let least = times.iter().filter(|n| **n > 0).min().copied().unwrap_or(0);
            assert!(*times.iter().max().unwrap() <= most && (least >= 3 || most == 0), "{inside}: {least} to {:?}", times.iter().max());
            assert!(if inside == FOR_GOOD { s.cover == cover } else { s.cover.iter().all(|c| *c == 255) });
            // The store goes by other times now, and the picture not yet.
            let (cover, other) = (s.cover.clone(), bubble([0.0; 2], 50.0, 15_000, 60_000));
            store.hold(other, 240_000);
            store.add(Line { a: [1.0, 1.0], b: [4.0, 1.0], at: 240_000, half: HALF, z: [high(2.0); 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] });
            s.dues.fill(0);
            (0..64).for_each(|i| (s.now = 240_000 + i * 100, assert!(!s.refresh(|from, span| store.around(from, span)))).0);
            assert!(s.cover == cover);
            s.hold(other);
            (s.dues.fill(0), s.looks.fill(0)).0;
            (0..64).for_each(|i| (s.now = 250_000 + i * 100, _ = s.refresh(|from, span| store.around(from, span))).0);
            assert!(s.cover != cover);
        }
    }

    /// A square never has more than so many lines in the bubble. The oldest go out first, some at a time and
    /// bit by bit, the player's last; and the new ones stay.
    #[test]
    fn of_too_many_the_oldest_go() {
        let (mut store, b) = (Store::default(), bubble([32.0; 2], 50.0, 15_000, FOR_GOOD));
        store.hold(b, 1000);
        let line = |i: usize, at: u64, whose: Whose| {
            let p = [(i % 61) as f32 + 0.5, (i / 61 % 200) as f32 * 0.3 + 0.7];
            Line { a: p, b: [p[0] + 0.4, p[1]], at, half: HALF_THIN, z: [high(2.0); 2], whose, pressed: false, pass: 0, tread: [0; 2] }
        };
        (0..50).for_each(|i| store.add(line(i * 7 + 3000, 1000, Player)));
        let mut s = Sheet::new([32.0; 2], NEAR_SIDE, 0.0, 15_000, 1000);
        s.hold(b);
        let (mut n, mut most, mut looks) = (0, 0, Vec::new());
        for now in (1000..130_000u64).step_by(20) {
            // A hundred a second, for 90 of them.
            for _ in 0..if n < 9000 { 2 } else { 0 } {
                store.add(line(n, now, Others));
                (s.now, _, n) = (now, s.draw(&line(n, now, Others)), n + 1);
            }
            if now % HOLDS == 0 {
                store.hold(b, now);
                most = most.max(store.inside);
            }
            if now % 5000 == 0 {
                store.prune(now, 15_000);
            }
            s.tell(now, 15_000.into());
            s.refresh(|from, span| store.around(from, span));
            looks.push((left(&s, line(5, 0, Others).a).0 * 100.0) as u32);
        }
        assert_eq!((most <= MOST_IN + 50, store.squares.len(), store.count[1]), (true, 1, 50));
        assert!((MOST_IN - OLDEST..=MOST_IN).contains(&store.inside) && store.all() == store.inside, "{} {}", store.inside, store.all());
        let all = &store.squares[&[0, 0]];
        let old = |l: &&Line| l.whose == Others && !(0..n).skip(n + 50 - all.len()).any(|i| line(i, 0, Others).a == l.a);
        assert_eq!(all.iter().filter(old).count(), 0, "the newest stay");
        // The snow closed in on one of the first over some seconds, and it is gone.
        let (bare, part) = (looks[1000], looks.iter().filter(|v| (looks[1000] + 1..95).contains(*v)).count() * 20);
        assert!(bare < 45 && looks[1000..1900].iter().all(|v| *v == bare) && looks.last() == Some(&100), "{bare}");
        assert!((4000..9000).contains(&part) && looks[1000..].windows(2).all(|w| (w[0]..w[0] + 25).contains(&w[1])), "{part} ms");
    }

    /// Where many lie a line is kept only if it still took some of the snow: nearly none does where all go,
    /// but one beside them does.
    #[test]
    fn where_all_go_hardly_a_line_is_kept() {
        let b = bubble([0.0; 2], 50.0, 15_000, FOR_GOOD);
        let mut s = Sheet::new([0.0; 2], NEAR_SIDE, 0.0, 15_000, 1000);
        s.hold(b);
        let wheel = |y: f32, n: u32| Line { a: [0.0, y], b: [3.8, y], at: 1000, half: HALF, z: [high(2.0); 2], whose: Others, pressed: false, pass: Way::new(n).pass(), tread: [0, 100] };
        let foot = |x: f32, y: f32| feet::print_at([x, y, 2.0], [1.0, 0.0], [-0.03, 0.11], 0.0, 1000, Others);
        let mut little = |l: Line| {
            s.draw(&l);
            l.is_little(s.took)
        };
        // The first presses the snow, the second takes it, all others change nothing; half beside them one does.
        assert_eq!([1, 2, 3, 4].map(|n| little(wheel(5.0, n))), [false, false, true, true]);
        assert!(!little(wheel(5.13, 5)) && !little(wheel(4.9, 6)) && little(wheel(5.01, 7)));
        assert_eq!([0.0, 0.0, 0.3].map(|x| little(foot(x, -3.0))), [false, true, false]);
        assert!(little(foot(2.0, 5.0)), "in a bare track");
        // Of some hundred that drive about there, each a little beside the other, soon next to none is.
        let mut kept = [0; 4];
        (0..400u32).for_each(|i| kept[i as usize / 100] += usize::from(!little(wheel(10.0 + grain_at(i64::from(i) * 7, 3) * 0.4, i))));
        assert!(kept[0] < 60 && kept[3] <= 3, "{kept:?}");
        // Farther out than the picture nobody knows, nor does anybody ask without the bubble.
        assert!(!little(wheel(59.5, 1)) && !little(wheel(59.5, 1)));
        s.hold(Bubble::default());
        assert!((0..3).all(|n| { s.draw(&wheel(-9.0, n)); !wheel(-9.0, n).is_little(s.took) }));
        // It goes by how many lie about.
        let mut store = Store::default();
        store.hold(b, 1000);
        (0..=CROWD).for_each(|i| { assert!(!store.crowded(&wheel(5.0, 1))); store.add(wheel(i as f32 * 0.05, 1)) });
        assert!(store.crowded(&wheel(5.0, 1)) && !store.crowded(&wheel(-5.0, 1)));
        store.hold(Bubble { cam: [70.0, 0.0], ..b }, 1000);
        assert!(!store.crowded(&wheel(5.0, 1)), "farther off all are kept");
    }

    /// As something goes in or out or stays for another time, as much of it is gone as before, to the ms; and
    /// what is not to come in again does not.
    #[test]
    fn as_much_is_gone_as_before() {
        let now = 1_000_000;
        let stays = [Stay([15_000, FOR_GOOD]), Stay([10_000, 300_000]), Stay([600_000, 600_000]), Stay([15_000, 60_000])];
        for (age, longer) in [(0, 0), (4000, 0), (14_000, 0), (0, 90_000)] {
            let at = now + longer - age;
            let used = stays[0].used(at, now);
            let (mut is, mut was) = (at, stays[0]);
            for (i, to) in stays.into_iter().cycle().take(40).enumerate() {
                is = was.turn(is, i % 3 != 0, to, now);
                assert_eq!(is_in(is), i % 3 != 0);
                assert!((to.used(is, now) - used).abs() < 2e-4 * (i + 1) as f64 && to.turn(is, i % 3 != 0, to, now + 9000) == is, "{i}: {used} {}", to.used(is, now));
                was = to;
            }
            // Till he leaves no time goes by.
            let is = stays[0].turn(at, true, stays[0], now);
            assert!((stays[0].used(is, now + 3_600_000) - used).abs() < 1e-5);
            assert!(stays[0].turn(is, false, stays[0], now + 3_600_000).abs_diff(at + 3_600_000) <= 1);
            // One that goes for good is half gone at least, and stays out.
            let out = stays[0].goes_out(is, now);
            assert!((stays[0].used(out, now) - used.max(0.5)).abs() < 1e-3 && !is_in(out) && stays[0].turn(out, true, stays[1], now) >> 60 == 1);
        }
        // Nor does what is over.
        assert!(!is_in(stays[0].turn(now - 15_000, true, stays[0], now)));
    }

    /// The bubble is as the menu says, by the weather, and nothing goes sooner in it than out of it.
    #[test]
    fn the_menu_says_what_the_bubble_is() {
        use crate::settings as set;
        let number = |c: &str| c.split(' ').next().unwrap().parse::<f32>().ok();
        for (snowing, radius, stay, usual) in [(false, set::BUBBLE_RADIUS, set::BUBBLE_STAY, 0), (true, set::BUBBLE_RADIUS_SNOWING, set::BUBBLE_STAY_SNOWING, 0), (false, set::BUBBLE_RADIUS, set::BUBBLE_STAY, 6)] {
            for (r, far) in set::CHOICES[radius].choices.iter().enumerate() {
                for (t, time) in set::CHOICES[stay].choices.iter().enumerate() {
                    let its = [r as u8, t as u8];
                    let to = Choices {
                        length: 1, stay: 0, stay_snowing: 1, yours: usual, yours_snowing: usual, bare: 1, around: Some(if snowing { [[9; 2], its] } else { [its, [9; 2]] }), bubble: 0, never_bare: false, feet: false,
                        marks: false, wind: 0.0, cars: false, lies: 0.0, fell: 0.0, snowing, water: false,
                    };
                    let (out, long) = (Stays::chosen(&to), number(time).map_or(FOR_GOOD, |m| m as u64 * 60_000));
                    assert_eq!(Bubble::chosen(&to, [3.0, 4.0], out), bubble([3.0, 4.0], number(far).unwrap(), out, Stays(out.0.map(|o| o.max(long)))), "{far}, {time}");
                    assert_eq!(Bubble::chosen(&Choices { around: None, ..to }, [3.0, 4.0], out).far, 0.0);
                }
            }
        }
        let default = |i: usize| set::CHOICES[i].choices[usize::from(set::CHOICES[i].default)];
        assert_eq!([set::BUBBLE, set::BUBBLE_RADIUS, set::BUBBLE_STAY, set::BUBBLE_RADIUS_SNOWING, set::BUBBLE_STAY_SNOWING].map(default), ["on", "50 m", "until you leave", "50 m", "5 min"]);
    }

    #[test]
    #[ignore]
    fn time_to_redraw() {
        for n in [1_000, 70_000, 300_000] {
            let lines: Vec<Line> = (0..n).map(|i| {
                let t = i as f32 * 0.77;
                let p = [t.sin() * 230.0, (t * 1.3).cos() * 230.0];
                Line { a: p, b: [p[0] + 3.5, p[1] + 1.5], at: 0, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] }
            }).collect();
            let t = Instant::now();
            let mut s = Sheet::new([0.0, 0.0], 6144, FADE, 6000, 0);
            s.draw_all(lines.iter().copied(), &[]);
            let whole = t.elapsed().as_micros();
            let found = Found { lines, swept: Vec::new(), by: None };
            let t = Instant::now();
            s.move_to([31.0, 5.0], &found);
            println!("{n}: {whole} us, moved {} us", t.elapsed().as_micros());
        }
    }

    /// The next small picture comes at once for what moved near him, later for what did farther off or far
    /// below, and not at all while nothing is another way.
    #[test]
    fn a_picture_comes_when_it_is_needed() {
        let mut t = Tracks::new();
        let first = |t: &Tracks| (0..1000).find(|ms| t.wants(*ms));
        assert_eq!(first(&t), None);
        for (off, ms) in [(NEAR_END + NEAR_LOOSE, EVERY_OUT), (CALM + 0.1, EVERY_CALM), (CALM, EVERY)] {
            *waits(off, [&mut t.dirty, &mut t.dirty_calm, &mut t.dirty_out]) = true;
            assert_eq!(first(&t), Some(ms));
        }
    }

    /// Where the snow pass reads the small picture for a place, as its shader does.
    #[test]
    fn the_near_tile_lies_where_it_was_drawn() {
        for mid in [[1000.0, -2000.0], [-5024.3, 3203.7], [-3.0, 8.0]] {
            let mut s = Sheet::new(mid, NEAR_SIDE, 0.0, stays(), 0);
            s.draw(&Line { a: [mid[0] + 10.0, mid[1] + 20.0], b: [mid[0] + 14.0, mid[1] + 20.0], at: 0, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] });
            let w = tile_words(s.from, 0.0);
            let f = |i: usize| f32::from_bits(w[i]);
            let size = (w[7] >> 16) as f32;
            assert_eq!((w[7] & 0xFFFF, size, f(0)), (NEAR_SIDE as u32, NEAR_SPAN, NEAR_SPAN));
            let cover = |x: f32, y: f32| {
                let u = (x - f(2) + 0.5 * f(0)) / size;
                let v = (0.5 * f(1) - y - f(3)) / size;
                let at = |t: f32| ((t - t.floor()) * NEAR_SIDE as f32) as usize;
                s.cover[at(v) * NEAR_SIDE + at(u)]
            };
            assert!(cover(mid[0] + 12.0, mid[1] + 20.0) < 200);
            assert_eq!([cover(mid[0] + 12.0, mid[1] + 20.6), cover(mid[0] + 12.0, mid[1] - 20.0), cover(mid[0] - 12.0, mid[1] + 20.0)], [255; 3]);
        }
    }

    #[test]
    fn the_near_tile_is_used_where_it_reaches() {
        let part = |d: f32| (1.0 - NEAR_LOOK[1] - d * NEAR_LOOK[0]).clamp(0.0, 1.0);
        assert!(part(0.0) == 1.0 && part(NEAR_FULL - 0.1) == 1.0 && part(NEAR_END + 0.1) == 0.0);
        // With the camera off its middle, and some way on by the time it is seen.
        assert!(NEAR_END + NEAR_LOOSE + 2.0 < NEAR_SPAN * 0.5);
    }

    #[test]
    fn lines_are_found_by_their_place_and_go_with_age() {
        let mut s = Store::default();
        for i in 0..1000 {
            let x = i as f32 * 3.0 - 1500.0;
            s.add(Line { a: [x, 5.0], b: [x + 3.0, 5.0], at: 1000 + i, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] });
        }
        let near = s.around([-60.0, -60.0], 120.0).lines;
        assert!(near.len() < 120 && (-20..20).all(|i| near.iter().any(|l| (l.a[0] - i as f32 * 3.0).abs() < 0.1)));
        s.prune(1500 + stay(Others), stays());
        assert_eq!(s.count, [499, 0]);
    }

    /// Drawn anew part by part, a picture is the one drawn anew at once.
    #[test]
    fn parts_make_the_whole() {
        let lines: Vec<Line> = (0..4000)
            .map(|i| {
                let t = i as f32 * 0.77;
                let p = [t.sin() * 130.0, (t * 1.3).cos() * 130.0];
                Line { a: p, b: [p[0] + 3.5 * t.cos(), p[1] + 3.5 * t.sin()], at: 1 + i * 4, half: if i % 5 == 0 { HALF_THIN } else { HALF }, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] }
            })
            .collect();
        for (side, fade) in [(NEAR_SIDE, 0.0), (2048, FADE)] {
            let mut store = Store::default();
            lines.iter().for_each(|l| store.add(*l));
            for i in 0..300 {
                store.blow(&wind::Gust { by: 0, mid: [i as f32 * 0.2, 20.0], z: 0.0, wind: 0.9, passed: 0.03, now: 8_000 + i * 30 }, stay(Nobody));
            }
            let swept: Vec<_> = store.swept.values().cloned().collect();
            let mut s = Sheet::new([3.0, 7.0], side, fade, 15_000, 16_001);
            s.draw_all(lines.iter().copied(), &swept);
            // Older by now, and some of them gone.
            let now = 21_000;
            s.dues.fill(0);
            let mut parts = 0;
            for _ in 0..64 {
                (s.now, s.due) = (now, 0);
                parts += usize::from(s.refresh(|from, span| store.around(from, span)));
            }
            assert!(parts > 8);
            let mut anew = Sheet::new([3.0, 7.0], side, fade, 15_000, now);
            anew.draw_all(lines.iter().copied(), &swept);
            assert!(s.packed == anew.packed && s.cover == anew.cover && s.marked == anew.marked);
        }
    }

    /// The green of a packed block at a place, as a height (m, from 0 to 23.6); none: nothing there.
    fn height_at(s: &Sheet, p: [f32; 2]) -> Option<f32> {
        let (x, y) = (((p[0] - s.from[0]) / STEP) as usize, ((s.from[1] + s.span() - p[1]) / STEP) as usize);
        let g = s.packed[y / 4 * (s.side / 4) + x / 4] >> 5 & 63;
        (g != NO_HEIGHT).then_some(g as f32 * STEP_UP)
    }

    /// Wherever a card may read a track its height is known, also as it is seen between points.
    #[test]
    fn all_of_a_track_has_its_height() {
        for i in 0..200 {
            let mut s = Sheet::new([0.0, 0.0], NEAR_SIDE, 0.0, 15_000, 1);
            let t = i as f32 * 0.7;
            let (a, b) = ([t.sin() * 3.0, t.cos() * 2.0], [t.sin() * 3.0 + (t * 3.0).cos() * 3.0, t.cos() * 2.0 + (t * 3.0).sin() * 3.0]);
            s.draw(&Line { a, b, at: 1, half: [HALF, HALF_THIN, DOT, HALF_WIDE][i % 4], z: [high(5.0), high(6.0)], whose: Others, pressed: false, pass: 0, tread: [0; 2] });
            let side = s.side;
            for (n, _) in s.cover.iter().enumerate().filter(|(_, c)| **c < 255) {
                for (dx, dy) in [(0, 0), (-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1), (1, -1), (-1, 1)] {
                    let (x, y) = ((n % side) as i32 + dx, (n / side) as i32 + dy);
                    let g = s.packed[y as usize / 4 * (side / 4) + x as usize / 4] >> 5 & 63;
                    assert!((4.6..6.4).contains(&(g as f32 * STEP_UP)), "{i}: {g}");
                }
            }
        }
        const DOT: f32 = 0.035;
    }

    /// Of a track over another the newer counts, wherever they meet, whichever was drawn first.
    #[test]
    fn the_newest_height_counts() {
        let line = |a, b, at, z| Line { a, b, at, half: HALF, z: [high(z); 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] };
        let (road, bridge) = (line([-5.0, 0.0], [5.0, 0.0], 1000, 2.0), line([0.0, -5.0], [0.0, 5.0], 3000, 9.0));
        let of = |lines: [Line; 2]| {
            let mut s = Sheet::new([0.0, 0.0], NEAR_SIDE, 0.0, 15_000, 4000);
            lines.iter().for_each(|l| _ = s.draw(l));
            ([[0.0, 0.0], [3.0, 0.0], [0.0, 3.0], [3.0, 3.0]].map(|p| height_at(&s, p)), s.packed)
        };
        let (one, two) = (of([road, bridge]), of([bridge, road]));
        assert_eq!(one.0, [Some(9.0), Some(1.875), Some(9.0), None]);
        assert!(one.1 == two.1);
        // What is only expected is taken back, its height too.
        let mut s = Sheet::new([0.0, 0.0], NEAR_SIDE, 0.0, 15_000, 4000);
        s.draw(&road);
        let (packed, height, mut was) = (s.packed.clone(), s.height.clone(), Noted::default());
        s.draw_noting(&Line { at: 0, ..bridge }, Some(&mut was));
        assert!(s.packed != packed);
        s.undo(was);
        assert!(s.packed == packed && s.height == height);
    }

    #[test]
    fn what_the_wind_bared_has_its_height() {
        let (mut s, mut store) = (Sheet::new([0.0, 0.0], NEAR_SIDE, 0.0, 15_000, 1000), Store::default());
        for i in 0..40 {
            let g = wind::Gust { by: 0, mid: [0.0; 2], z: 12.1, wind: 1.0, passed: 0.05, now: 1000 + i * 50 };
            store.blow(&g, stay(Nobody)).iter().for_each(|w| _ = s.sweep(w, true));
        }
        assert_eq!([height_at(&s, [3.0, 0.0]), height_at(&s, [0.5, 0.5]), height_at(&s, [20.0, 0.0])], [Some(12.0), Some(12.0), None]);
    }

    /// A bicycle's track is thinner than a car's and has no holes, wherever it lies.
    #[test]
    fn a_thin_track_is_whole() {
        for turn in 0..40 {
            let (d, off) = ([(turn as f32 * 0.16).cos(), (turn as f32 * 0.16).sin()], turn as f32 * 0.013);
            let wide = |half: f32| {
                let mut s = Sheet::new([0.0, 0.0], NEAR_SIDE, 0.0, 15_000, 1);
                s.draw(&Line { a: [-d[0] * 9.0 + off, -d[1] * 9.0], b: [d[0] * 9.0 + off, d[1] * 9.0], at: 0, half, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] });
                let bare = |p: [f32; 2]| between(&s, p) < EDGE;
                (0..320).map(|i| {
                    let t = i as f32 * 0.05 - 8.0;
                    (-40..=40).filter(|&j| bare([d[0] * t - d[1] * j as f32 * 0.01 + off, d[1] * t + d[0] * j as f32 * 0.01])).count()
                }).fold((usize::MAX, 0, 0), |m, n| (m.0.min(n), m.1.max(n), m.2 + n))
            };
            let (thin, car) = (wide(HALF_THIN), wide(HALF));
            // In cm.
            assert!(thin.0 >= 4, "a hole at turn {turn}: {thin:?}");
            assert!(thin.1 <= 24 && thin.2 * 100 < car.2 * 85, "turn {turn}: {thin:?} {car:?}");
        }
    }

    /// Whether a colour of the small picture is one of pressed snow.
    fn is_pressed(c: u16) -> bool {
        (15..31).contains(&(c & 31))
    }

    /// How far down the snow is pressed at a place, 0 to 1, as the pass has it (IN, DOWN there): smooth
    /// between nine points. A bare one among them is as deep as the deepest.
    fn down(s: &Sheet, p: [f32; 2]) -> f32 {
        let at = [(p[0] - s.from[0]) / STEP, (s.from[1] + s.span() - p[1]) / STEP];
        let part = |v: f32| {
            let d = v.fract() - 0.5;
            [(0.5 - d).powi(2) * 0.5, 0.75 - d * d, (0.5 + d).powi(2) * 0.5]
        };
        let (u, v) = (part(at[0]), part(at[1]));
        let points: [(bool, f32); 9] = std::array::from_fn(|n| {
            let c = s.fine[(at[1] as usize + n / 3 - 1) * s.side + at[0] as usize + n % 3 - 1];
            (is_pressed(c), 1.0 - f32::from(c >> 11) / 31.0)
        });
        let most = points.iter().filter(|p| p.0).map(|p| p.1).fold(0.0, f32::max);
        let deep = |(pressed, red): (bool, f32)| if pressed { red } else if red > 0.2 { most } else { 0.0 };
        let far: f32 = points.iter().enumerate().map(|(n, p)| u[n % 3] * v[n / 3] * deep(*p)).sum();
        let t = ((far - SEEN) / 0.2).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// Feet press the snow down and take none of it. A small paw's print is a dot of its own, wherever
    /// it was set down, and a boot's is about as large as a boot.
    #[test]
    fn a_print_is_small_and_always_there() {
        for i in 0..60 {
            let foot = [1.0 + i as f32 * 0.031, 2.0 - i as f32 * 0.017, 0.0];
            let look = |l: Line| {
                let mut s = Sheet::new([0.0, 0.0], 128, 0.0, 15_000, 1);
                assert!(s.draw(&l) && s.cover.iter().all(|&c| c == 255));
                let all = (0..6400).map(|n| down(&s, [foot[0] + (n % 80 - 40) as f32 * 0.01, foot[1] + (n / 80 - 40) as f32 * 0.01]));
                all.fold((0, 0.0f32), |(n, most), d| (n + usize::from(d > 0.5), most.max(d)))
            };
            let (dot, boot) = (look(feet::dot_at(foot, 0.0, 1, Others)), look(feet::print_at(foot, [(i as f32).cos(), (i as f32).sin()], [-0.03, 0.11], 0.0, 1, Others)));
            // In square cm.
            assert!((40..200).contains(&dot.0) && dot.1 > 0.6 && (260..420).contains(&boot.0) && boot.1 > 0.95, "{dot:?} {boot:?}");
        }
    }

    /// The pressed snow fills up over the second half of its time, all of it: at last nothing is left.
    #[test]
    fn pressed_snow_fills_up() {
        let look = |used: f32| {
            let mut s = Sheet::new([0.0, 0.0], 128, 0.0, 15_000, 15_001);
            let at = 15_001 - (15_000.0 * used) as u64;
            s.draw(&Line { a: [-1.0, 1.0], b: [1.0, 1.0], at, half: 0.2, z: [0; 2], whose: Others, pressed: true, pass: 0, tread: [0; 2] });
            s.draw(&feet::print_at([0.0, -1.0, 0.0], [1.0, 0.0], [-0.03, 0.11], 0.0, 1, Others));
            s.draw(&Line { at, ..feet::print_at([0.0, -2.0, 0.0], [1.0, 0.0], [-0.03, 0.11], 0.0, 1, Others) });
            [down(&s, [0.0, 1.0]), down(&s, [0.04, -2.0])]
        };
        let all: Vec<[f32; 2]> = [0.0, 0.5, 0.7, 0.8, 0.9, 0.99].map(look).into();
        assert!(all[0] == all[1] && all[0].iter().all(|d| *d > 0.95), "{all:?}");
        assert!(all.windows(2).all(|w| w[1][0] <= w[0][0] && w[1][1] <= w[0][1]) && all[3].iter().all(|d| (0.02..0.95).contains(d)) && all[4][0] > 0.02 && all[5].iter().all(|d| *d < 0.02), "{all:?}");
    }

    /// A wheel takes the snow, whoever walked there before or after; a print beside its track stays,
    /// and there is none in a picture that has no room for it, nor a hole. A car's number goes before it.
    #[test]
    fn a_wheel_goes_before_a_foot() {
        let wheel = Line { a: [-3.0, 0.0], b: [3.0, 0.0], at: 900, half: HALF, z: [high(4.0); 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] };
        let print = |y: f32| feet::print_at([0.0, y, 4.0], [1.0, 0.0], [-0.03, 0.11], 0.0, 900, Others);
        let look = |lines: &[Line], side: usize, fade: f32| {
            let mut s = Sheet::new([0.0, 0.0], side, fade, 15_000, 1000);
            lines.iter().for_each(|l| _ = s.draw(l));
            s
        };
        let (alone, both) = (look(&[wheel], 128, 0.0), [[wheel, print(0.0)], [print(0.0), wheel]].map(|l| look(&l, 128, 0.0)));
        assert!(both.iter().all(|s| s.fine.iter().zip(&alone.fine).all(|(a, b)| a == b || is_pressed(*a) && *b == red(255) | *b & 0x7FF)));
        assert!(both[0].fine == both[1].fine && down(&both[0], [0.0, 0.0]) == 0.0);
        let mut beside = look(&[wheel, print(0.6)], 128, 0.0);
        assert!(down(&beside, [0.04, 0.6]) > 0.95 && height_at(&beside, [0.0, 0.6]) == Some(4.125));
        // Under a car it is there too, with the car's number, and then as it was.
        let was = beside.fine.clone();
        let had: Vec<(usize, u64)> = beside.packed.iter().copied().enumerate().collect();
        had.iter().for_each(|&(i, p)| beside.packed[i] = p & !0x1F_001F | 3 << 16 | 3);
        beside.put(&had);
        let first = |i: usize| i % 128 % 4 == 0 && i / 128 % 4 == 0;
        assert!(beside.fine.iter().zip(&was).enumerate().all(|(i, (c, was))| c & 0x1F == if !is_pressed(*was) { 3 } else if first(i) { 19 } else { 15 } && c >> 5 == was >> 5));
        beside.take_out(had);
        assert!(beside.fine == was);
        for (side, fade) in [(2048, FADE), (128, 0.0)] {
            let mut s = Sheet::new([0.0, 0.0], side, fade, 15_000, 1000);
            s.fine = Vec::new();
            assert!(!s.draw(&print(0.6)) && s.packed.iter().all(|&p| p == WHITE));
        }
    }

    /// A picture 120 m wide about the middle, and the store, under a helicopter: `fly` gives
    /// where it is, how fast its rotor turns and how high it is by the time (s); `see` is
    /// called after each look. `stay`: how long what it bares stays.
    fn under_a_helicopter(ms: u64, stay: u64, fly: impl Fn(f32) -> ([f32; 2], f32, f32), mut see: impl FnMut(&Sheet, u64)) -> (Sheet, Store) {
        let (mut s, mut store) = (Sheet::new([0.0, 0.0], NEAR_SIDE, 0.0, stay, 1000), Store::default());
        for t in (0..ms).step_by(25) {
            let (mid, turns, high) = fly(t as f32 / 1000.0);
            s.now = 1000 + t;
            let g = wind::Gust { by: 0, mid, z: 0.0, wind: wind::strength(turns, high, 12.0), passed: 0.025, now: s.now };
            if g.blows() {
                for w in store.blow(&g, stay) {
                    s.sweep(&w, true);
                }
            }
            s.refresh(|from, span| store.around(from, span));
            see(&s, t);
        }
        (s, store)
    }

    fn seen(s: &Sheet, p: [f32; 2]) -> f32 {
        point(s, ((p[0] - s.from[0]) / STEP) as usize, ((s.from[1] + s.span() - p[1]) / STEP) as usize)
    }

    /// The snow at a place, 0 to 1, about as the snow pass shows it on a lawn; a road has more.
    fn snow(s: &Sheet, p: [f32; 2]) -> f32 {
        ((seen(s, p) - 0.3) / 0.4).clamp(0.0, 1.0)
    }

    /// The same about the middle, as a ring's mean.
    fn ring(s: &Sheet, r: f32) -> f32 {
        (0..64).map(|i| snow(s, [(i as f32 * 0.0982).cos() * r, (i as f32 * 0.0982).sin() * r])).sum::<f32>() / 64.0
    }

    /// Under a low helicopter the snow gets thinner bit by bit, first in a ring, soon in
    /// the middle, then farther out; higher up there is less of it, and then none.
    #[test]
    fn the_wind_sweeps_the_snow_away_bit_by_bit() {
        let mut last = [1.0f32; 400];
        let mut told = Vec::new();
        under_a_helicopter(4000, 60_000, |_| ([0.0; 2], 1.0, 4.0), |s, t| {
            // No large patch goes at once: of 12 m by 12 m, little in a look.
            let now: [f32; 400] = std::array::from_fn(|i| snow(s, [(i % 20) as f32 * 0.6 - 6.0, (i / 20) as f32 * 0.6 - 6.0]));
            let less = last.iter().zip(&now).map(|(a, b)| a - b).sum::<f32>() / 400.0;
            assert!((-0.01..0.13).contains(&less), "{less} at {t}");
            last = now;
            told.push([ring(s, 0.5), ring(s, 3.2), ring(s, 6.0), ring(s, 9.0), ring(s, 12.5)]);
        });
        let at = |ms: usize| told[ms / 25];
        assert!(at(300)[1] < 0.7 && at(300)[1] < at(300)[0] && at(300)[2] < at(300)[3], "{:?}", at(300));
        assert!(at(1200)[0] < 0.6 && at(1200)[1] < 0.6, "{:?}", at(1200));
        assert!(at(500)[2] > at(3900)[2] + 0.05 && at(3900)[2] < 0.6, "{:?} {:?}", at(500), at(3900));
        assert!((0.55..0.99).contains(&at(3900)[3]) && at(3900)[4] == 1.0, "{:?}", at(3900));
        let high = |h: f32| ring(&under_a_helicopter(4000, 60_000, |_| ([0.0; 2], 1.0, h), |_, _| ()).0, 3.2);
        assert!(high(6.0) < 0.6 && (0.6..0.98).contains(&high(10.0)) && high(12.0) == 1.0, "{} {} {}", high(6.0), high(10.0), high(12.0));
    }

    /// However long and strong it blows, wherever the helicopter goes meanwhile, a thin layer stays all
    /// over, in streaks, and after a minute there is as much of it as after some seconds. In both pictures.
    #[test]
    fn the_wind_never_takes_all_the_snow() {
        let ways: [fn(f32) -> [f32; 2]; 3] = [|_| [0.0; 2], |t| [(t * 0.5).sin() * 1.2, (t * 0.37).cos()], |t| [(t * 0.6).sin() * 14.0, 0.0]];
        for (way, high) in [(0, 2.0), (0, 4.0), (1, 2.0), (1, 4.0), (2, 4.0)] {
            let (mut store, mut told) = (Store::default(), Vec::new());
            for t in 0..600u64 {
                let now = 1000 + t * 100;
                store.blow(&wind::Gust { by: 0, mid: ways[way](t as f32 * 0.1), z: 0.0, wind: wind::strength(1.0, high, 12.0), passed: 0.1, now }, 60_000);
                if ![50, 599].contains(&t) {
                    continue;
                }
                let swept: Vec<_> = store.swept.values().cloned().collect();
                let [near, far] = [0.0, 0.01].map(|fade| {
                    let mut s = Sheet::new([0.0; 2], 256, fade, 60_000, now);
                    s.draw_all([].into_iter(), &swept);
                    s
                });
                // As the pictures have it: of 31 steps.
                let there = |c: u16| c >> 11 >= 14;
                assert!(near.fine.iter().all(|&c| there(c)) && far.packed.iter().all(|&b| there(b as u16) && there((b >> 16) as u16)));
                let all: Vec<f32> = (0..200).map(|i| (i as f32 * 0.0314).sin_cos()).map(|(y, x)| snow(&near, [x * 3.2, y * 3.2])).collect();
                let part = |of: fn(f32) -> bool| all.iter().filter(|v| of(**v)).count() as f32 / 200.0;
                told.push([all.iter().sum::<f32>() / 200.0, part(|v| v < 0.45), part(|v| v > 0.65)]);
            }
            let [first, last] = [told[0], told[1]];
            assert!((0.45..0.6).contains(&last[0]) && last[1] > 0.25 && last[2] > 0.1 && (first[0] - last[0]).abs() < 0.02, "{way} {high}: {told:?}");
        }
    }

    /// New snow closes in on it from half the time on, bit by bit, and all is gone in the end.
    #[test]
    fn new_snow_covers_what_the_wind_bared() {
        let mut told = Vec::new();
        let (_, mut store) = under_a_helicopter(17_500, 15_000, |t| ([0.0; 2], if t < 2.0 { 1.0 } else { 0.0 }, 4.0), |s, _| told.push(ring(s, 3.2)));
        let at = |ms: usize| told[ms / 25];
        assert!(at(2000) < 0.6 && at(9000) < at(2000) + 0.02 && at(17_400) == 1.0, "{} {} {}", at(2000), at(9000), at(17_400));
        assert!(told[8000 / 25..].windows(8).all(|w| w[7] >= w[0] - 0.02 && w[7] - w[0] < 0.1));
        assert!(at(11_000) > at(9000) + 0.03 && at(11_000) < 0.95, "{}", at(11_000));
        store.prune(2000 + 1000 + stay(Nobody) + 1, stays());
        assert!(store.swept.is_empty());
    }

    /// Blown on again while new snow closes in, it goes on from what is seen there.
    #[test]
    fn the_wind_comes_back() {
        let (s, _) = under_a_helicopter(14_500, 15_000, |t| ([0.0; 2], if t < 2.0 || t > 14.0 { 1.0 } else { 0.0 }, 4.0), |_, _| ());
        assert!(ring(&s, 3.2) < 0.9);
        let (s, _) = under_a_helicopter(16_000, 15_000, |t| ([0.0; 2], if t < 2.0 || t > 14.0 { 1.0 } else { 0.0 }, 4.0), |_, _| ());
        assert!(ring(&s, 3.2) < 0.6);
    }

    /// The wind levels the dents in the snow: where it left thin snow a track is a line that is thinner yet,
    /// but not bare, whether it was there before the wind or came after it. All points it blew on say so, and
    /// a block has the height the wheels gave it, however little the wind knows of that.
    #[test]
    fn in_thin_snow_a_track_is_a_thinner_line() {
        let swept = |z: f32| -> Vec<_> {
            let mut store = Store::default();
            (0..120).for_each(|i| _ = store.blow(&wind::Gust { by: 0, mid: [0.0; 2], z, wind: 1.0, passed: 0.05, now: 1000 + i * 50 }, 60_000));
            store.swept.into_values().collect()
        };
        let track = Line { a: [-11.0, 1.31], b: [11.0, 1.31], at: 6990, half: HALF, z: [high(2.0); 2], whose: Others, pressed: false, pass: Way::new(5).pass(), tread: [0, 9000] };
        let print = Line { a: [-3.0, -2.6], b: [-2.8, -2.6], half: feet::print_at([0.0; 3], [1.0, 0.0], [-0.03, 0.11], 0.0, 1, Others).half, pressed: true, pass: 0, tread: [0; 2], ..track };
        let of = |first: bool, z: f32| {
            let mut s = Sheet::new([0.0; 2], NEAR_SIDE, 0.0, 60_000, 7000);
            s.draw_all([track, print].into_iter().filter(|_| first), &swept(z));
            if !first {
                assert!(s.draw(&track) && s.draw(&print));
            }
            s
        };
        assert!(of(true, 2.0).fine == of(false, 2.0).fine);
        let s = of(true, 2.9);
        let (mut dents, mut thin) = (0, 0);
        for (i, c) in s.fine.iter().enumerate().filter(|(i, _)| i % 4 > 1 || i / NEAR_SIDE % 4 > 0) {
            let (red, green, blew) = (c >> 11, c >> 5 & 63, s.blown[i] < BLEW);
            if is_pressed(*c) {
                assert!(s.blown[i] > LEVELS_OUT);
                dents += 1;
            } else {
                let height = (s.packed[i / NEAR_SIDE / 4 * (NEAR_SIDE / 4) + i % NEAR_SIDE / 4] >> 5) as u16 & 63;
                assert_eq!((green, c & 31), (if blew { (height + 32) % 64 } else { height }, 31));
                assert!(red >= red_of(THINNEST), "{red}");
                thin += usize::from(red < red_of(s.cover[i]));
            }
        }
        assert!(dents > 30 && thin > 100, "{dents} {thin}");
        // In the middle of the track and of the print, and half a metre beside it.
        let at = |p: [f32; 2]| {
            let [x, y] = [(p[0] - s.from[0]) / STEP, (s.from[1] + s.span() - p[1]) / STEP].map(|v| v as usize);
            s.fine[y * NEAR_SIDE + x] >> 11
        };
        let (on, by): (Vec<_>, Vec<_>) = (0..60).map(|i| i as f32 * 0.1 - 3.0).map(|x| (at([x, 1.31]), at([x, 1.9]))).unzip();
        assert!(on.iter().filter(|r| **r == red_of(THINNEST)).count() > 50 && by.iter().all(|r| *r > red_of(THINNEST)), "{on:?} {by:?}");
        assert_eq!([height_at(&s, [3.0, 1.3]), height_at(&s, [3.0, 6.0])], [Some(1.875), Some(3.0)]);
    }

    /// The large picture has the same, drawn when it moves and as it comes.
    #[test]
    fn both_pictures_show_the_wind() {
        let (near, mut store) = under_a_helicopter(2000, 60_000, |t| ([t * 5.0, 0.0], 1.0, 5.0), |_, _| ());
        let mut far = Some(Sheet::new([90.0, 40.0], 2048, FADE, 60_000, near.now));
        for w in store.take_fresh().swept {
            far.as_mut().unwrap().sweep(&w, true);
        }
        let found = store.around([-150.0, -150.0], 300.0);
        let mut moved = Some(Sheet::new([-95.0, 3.0], NEAR_SIDE, 0.0, 60_000, near.now));
        for w in &found.swept {
            moved.as_mut().unwrap().sweep(w, true);
        }
        Sheet::lay(&mut moved, [0.0, 0.0], NEAR_SIDE, 0.0, near.now, &found);
        let mut off = 0.0;
        for i in 0..2000 {
            let p = [(i % 50) as f32 * 0.5 - 7.0, (i / 50) as f32 * 0.5 - 10.0];
            let (a, b, c) = (snow(&near, p), snow(far.as_ref().unwrap(), p), snow(moved.as_ref().unwrap(), p));
            assert!((a - b).abs() < 0.7 && (a - c).abs() < 0.7, "{p:?}: {a} {b} {c}");
            off += (a - b).abs() + (a - c).abs();
        }
        assert!(off / 4000.0 < 0.03, "{off}");
        assert!(store.take_fresh().swept.is_empty());
    }

    /// If the game makes no picture with a colour for each point (here it makes none at all), it gets
    /// them in blocks, for good, and they are tried as often as ever.
    #[test]
    fn without_the_finer_kind_it_is_blocks() {
        let sheet = || Some(Sheet::new([0.0; 2], 128, 0.0, 15_000, 1));
        // With a console's memory from the start.
        let mut small = Tracks::new();
        small.sheet = sheet();
        small.hand_over(0, 0);
        assert!(small.coarse && small.sheet.unwrap().fine.is_empty());
        super::super::there(0x71C_2838, 0xF000_0000u64);
        let mut t = Tracks::new();
        t.sheet = sheet();
        let mut tries = |n: usize| {
            (0..n).for_each(|_| t.hand_over(0, 0));
            (t.coarse, t.failed, t.sheet.as_ref().unwrap().fine.is_empty())
        };
        assert_eq!([tries(4), tries(1), tries(1), tries(18)], [(false, 4, false), (true, 0, false), (true, 1, true), (true, 19, true)]);
        // One begun anew, as after a leap, too.
        t.sheet = Some(Sheet::new([900.0; 2], 128, 0.0, 15_000, 1));
        t.hand_over(0, 0);
        assert!(t.coarse && t.failed == 20 && t.sheet.unwrap().fine.is_empty());
    }

    /// Pictures of tracks and of what a helicopter blows away, packed, to be looked at with
    /// the snow pass' rule.
    #[test]
    #[ignore = "writes pictures"]
    fn pictures_to_look_at() {
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        let write = |s: &Sheet, name: String| {
            let all: Vec<u8> = s.packed.iter().flat_map(|b| b.to_le_bytes()).collect();
            std::fs::write(format!("{dir}/{name}.bc1"), all).unwrap();
        };
        let mut s = Sheet::new([0.0, 0.0], NEAR_SIDE, 0.0, 15_000, 1000);
        for (y, half) in [(6.0, HALF), (4.6, HALF), (2.6, HALF_THIN), (0.6, HALF_WIDE)] {
            let at = |i: i32| [i as f32 - 12.0, y + (i as f32 * 0.2).sin()];
            (0..24).for_each(|i| _ = s.draw(&Line { a: at(i), b: at(i + 1), at: 1000, half, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] }));
        }
        for i in 0..30 {
            let x = i as f32 * 0.7 - 10.0;
            s.draw(&Line { a: [x, -2.0 + (i % 2) as f32 * 0.25], b: [x + 0.2, -2.0 + (i % 2) as f32 * 0.25], at: 1000, half: HALF_THIN, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] });
            s.draw(&feet::dot_at([x * 0.4, -3.4 + (i % 2) as f32 * 0.12, 0.0], 0.0, 1000, Others));
        }
        s.draw(&Line { a: [9.5, -2.2], b: [9.5, -2.2], at: 1000, half: -0.9, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] }); // an explosion's
        write(&s, "tracks".into());
        for (name, ms, fly) in [
            ("ground", 8000, (|t| ([0.0; 2], (t / 4.0).min(1.0), 1.5)) as fn(f32) -> ([f32; 2], f32, f32)),
            ("four", 6000, |_| ([0.0; 2], 1.0, 4.0)),
            ("nine", 6000, |_| ([0.0; 2], 1.0, 9.0)),
            ("over", 6000, |t| ([t * 5.0 - 15.0, 0.0], 1.0, 5.0)),
            ("after", 17_500, |t| ([0.0; 2], if t < 3.0 { 1.0 } else { 0.0 }, 4.0)),
        ] {
            under_a_helicopter(ms, 15_000, fly, |s, t| if t % 100 == 0 { write(s, format!("{name}_{t:05}")) });
        }
    }

    /// Both pictures of a yard: a car drove along the ground, under a roof at 3 m, up on a slab
    /// 0.18 m high and over a bridge across its own track; people walked on the roof, down
    /// stairs and up a slope; a helicopter blew on the slab and something burnt there.
    #[test]
    #[ignore = "writes pictures"]
    fn surfaces_to_look_at() {
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        let now = 10_000;
        let mut store = Store::default();
        let mut way = |at: &dyn Fn(f32) -> [f32; 3], half: f32, when: u64| {
            for i in 0..60 {
                let (a, b) = (at(i as f32 / 60.0), at((i + 1) as f32 / 60.0));
                store.add(Line { a: [a[0], a[1]], b: [b[0], b[1]], at: when, half, z: [high(a[2]), high(b[2])], whose: Others, pressed: false, pass: 0, tread: [0; 2] });
            }
        };
        for side in [-0.75, 0.75] {
            // Along x under the roof, then up on the slab.
            way(&|t| [t * 30.0 - 15.0, side, if t * 30.0 - 15.0 > 6.0 { 0.18 } else { 0.0 }], HALF, 9_000);
            // Over a bridge, later.
            way(&|t| [-10.0 + side, t * 24.0 - 12.0, 4.5], HALF, 9_500);
        }
        let mut print = |p: [f32; 3], d: [f32; 2]| store.add(feet::print_at(p, d, [-0.03, 0.11], 0.0, now - 500, Player));
        for i in 0..14 {
            let side = if i % 2 == 0 { 0.1 } else { -0.1 };
            print([-4.0 + i as f32 * 0.6, 1.6 + side, 3.0], [1.0, 0.0]); // on the roof, askew over the track
            print([9.0 + side, -6.0 + i as f32 * 0.28, 0.18 + (i as f32 * 0.17 - 1.0).max(0.0)], [0.0, 1.0]);
            print([-2.0 + i as f32 * 0.6, 6.0 + side, i as f32 * 0.6 * 0.5], [1.0, 0.0]); // up a slope
        }
        store.add(Line { a: [11.0, 3.0], b: [11.0, 3.0], at: now - 100, half: -0.9, z: [high(0.18); 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] });
        for i in 0..60 {
            store.blow(&wind::Gust { by: 0, mid: [14.0, -9.0], z: 0.18, wind: 0.7, passed: 0.03, now: now - 1800 + i * 30 }, stay(Nobody));
        }
        for (name, side, fade) in [("near", NEAR_SIDE, 0.0), ("far", 2048, FADE)] {
            let mut s = Sheet::new([1.0, 2.0], side, fade, 60_000, now);
            let found = store.around(s.from, s.span());
            s.draw_all(found.lines.iter().copied(), &found.swept);
            let mut packed = s.packed.clone();
            if fade == 0.0 {
                coats::tests::some_cars(&mut packed, s.from, &mut Vec::new());
            }
            let all: Vec<u8> = packed.iter().flat_map(|b| b.to_le_bytes()).collect();
            std::fs::write(format!("{dir}/{name}.bc1"), all).unwrap();
            let words: Vec<String> = tile_words(s.from, 0.0).iter().map(u32::to_string).collect();
            std::fs::write(format!("{dir}/{name}.txt"), format!("{} {} {}\n{}", s.from[0], s.from[1], s.span(), words.join(" "))).unwrap();
        }
    }

    /// A sheet of the small kind with these lines.
    fn with(lines: &[Line], stays: impl Into<Stays>, now: u64) -> Sheet {
        let mut s = Sheet::new([0.0; 2], NEAR_SIDE, 0.0, stays, now);
        s.draw_all(lines.iter().copied(), &[]);
        s
    }

    /// The cover at a place, and how far down the snow is pressed there.
    fn left(s: &Sheet, p: [f32; 2]) -> (f32, f32) {
        let i = ((s.from[1] + s.span() - p[1]) / STEP) as usize * s.side + ((p[0] - s.from[0]) / STEP) as usize;
        (f32::from(s.cover[i]) / 255.0, down(s, p))
    }

    /// The first vehicle to roll somewhere presses the snow with all its wheels, however slow it is; the
    /// next one takes it where it rolls in the same place, and there alone.
    #[test]
    fn only_a_second_vehicle_takes_the_snow() {
        for speed in [1.0, 14.0] {
            let along = |off: f32| move |s: f32| ([s - 20.0, off], 0.0);
            let [all, first] = drive(along(0.0), 40.0, speed, 1000, Others, 600_000.into());
            let s = with(&all, 600_000, 60_000);
            assert!(s.cover.iter().all(|&c| c == 255));
            (0..80).for_each(|i| [-0.8, 0.8].iter().for_each(|y| assert!(left(&s, [i as f32 * 0.4 - 15.0, *y]).1 > 0.95)));
            assert!(left(&s, [0.0, 0.0]) == (1.0, 0.0));
            // One in its tracks, one with half of its wheels' width beside them, one across.
            let [_, same] = drive(along(0.0), 40.0, 9.0, 3000, Others, 600_000.into());
            let [_, half] = drive(along(0.13), 40.0, 9.0, 3500, Others, 600_000.into());
            let [_, over] = drive(|s| ([0.0, s - 20.0], std::f32::consts::FRAC_PI_2), 40.0, 9.0, 4000, Others, 600_000.into());
            let with = |more: &[Line]| with(&[&first[..], more].concat(), 600_000, 60_000);
            let s = with(&same);
            (0..80).for_each(|i| assert!(left(&s, [i as f32 * 0.4 - 15.0, 0.8]).0 < 0.1));
            let s = with(&half);
            assert!(left(&s, [3.0, 0.865]).0 < 0.4 && left(&s, [3.0, 0.72]).0 > 0.56 && left(&s, [3.0, 0.72]).1 > 0.9 && left(&s, [3.0, 1.04]).0 > 0.6, "{:?}", [0.865, 0.72, 1.04].map(|y| left(&s, [3.0, y])));
            let s = with(&over);
            assert!(left(&s, [0.8, 0.8]).0 < 0.1 && left(&s, [1.4, 0.8]) == (1.0, 1.0) && left(&s, [0.8, 1.4]) == (1.0, 1.0));
        }
    }

    /// One that comes back over its own tracks takes the snow there, but for where it turned back just now.
    #[test]
    fn a_vehicle_counts_again_once_it_comes_back() {
        let [_, kept] = drive(|s| ([if s < 50.0 { s } else { 100.0 - s } - 25.0, 0.0], 0.0), 100.0, 10.0, 1000, Player, 600_000.into());
        let s = with(&kept, 600_000, 60_000);
        assert!((0..30).all(|i| left(&s, [i as f32 - 24.0, 0.8]).0 < 0.1));
        assert!((0..2).all(|i| left(&s, [26.5 - i as f32, 0.8]) == (1.0, 1.0)), "{:?}", left(&s, [26.5, 0.8]));
        // Round and round.
        let round = |s: f32| ([6.0 * (s / 6.0).sin(), 6.0 - 6.0 * (s / 6.0).cos()], s / 6.0);
        let [_, once] = drive(round, 37.0, 6.0, 1000, Player, 600_000.into());
        let [_, twice] = drive(round, 78.0, 6.0, 1000, Player, 600_000.into());
        let bare = |lines: &[Line]| with(lines, 600_000, 60_000).cover.iter().filter(|&&c| c < 100).count();
        assert!(bare(&once) < 260 && bare(&twice) > 1500, "{} {}", bare(&once), bare(&twice));
    }

    /// The wheels of a long vehicle and of what it pulls are one pass, however far apart its looks are.
    #[test]
    fn a_trailer_goes_in_its_trucks_pass() {
        for (long, step) in [(2.7f32, 0.05f32), (2.7, 11.0), (15.0, 0.3), (15.0, 3.0), (1.4, 1.0)] {
            let mut way = Way::new(30);
            let mut passes = Vec::new();
            while (passes.len() as f32) * step < 900.0 {
                passes.push(way.pass());
                way.on(step, long);
            }
            assert!(passes.iter().all(|p| *p != 0 && *p < 1 << 11));
            // A line of its last wheel ends up to its length and a line's length later than one of its first.
            let (near, far) = (((long + LONG.max(step)) / step) as usize, ((long + LONG.max(step) + 1.0 + step) * 2.0 / step) as usize + 1);
            assert!((0..passes.len() - near).all(|i| (i..=i + near).all(|k| same_pass(passes[i], passes[k]))), "{long} {step}");
            assert!((0..passes.len() - far * 2).all(|i| (i + far..i + far * 2).all(|k| !same_pass(passes[i], passes[k]))), "{long} {step}");
        }
        assert!((1..31).all(|n| !same_pass(Way::new(n).pass(), Way::new(n + 1).pass())));
        assert!(same_pass(3 << 6 | 63, 3 << 6) && same_pass(3 << 6, 3 << 6 | 63) && !same_pass(3 << 6 | 63, 4 << 6));
        let at = |x: f32| (1, Contact { touch: 1, _other: [0; 3], at: [x, 0.0, 0.0] });
        let had = Had { head: SetHead { _other: 0, count: 2, list: 0 }, wheels: vec![at(0.0), at(-3.5)], times: 0, left: VecDeque::new(), way: None, pulls: None, ask: 0 };
        assert_eq!([had.long(&[]), had.long(&[at(-9.0), at(-14.0)])], [3.5, 14.0]);
    }

    /// What the picture says of a tyre at a place, as the pass has it: how far its pattern has come (of its
    /// length), which way it rolled, how far left of its middle the place is and half how wide it is (m).
    /// None where its points say nothing, or are not of one mind.
    fn print_at(s: &Sheet, p: [f32; 2]) -> Option<(f32, [f32; 2], f32, f32)> {
        let at = [(p[0] - s.from[0]) / STEP - 0.5, (s.from[1] + s.span() - p[1]) / STEP - 0.5];
        let (x, y, u, v) = (at[0] as usize, at[1] as usize, at[0].fract(), at[1].fract());
        let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(i, j)| {
            let c = s.fine[(y + j) * s.side + x + i];
            let says = (16..31).contains(&(c & 31)) && ((x + i) % 4 != 0 || (y + j) % 4 != 0);
            let weight = (if i == 0 { 1.0 - u } else { u }) * (if j == 0 { 1.0 - v } else { v }) + 0.001;
            ((x + i + y + j) % 2 == 0, [(u - i as f32) * STEP, (j as f32 - v) * STEP], c & 31, c >> 5 & 63, if says { weight } else { 0.0 })
        });
        let all = |even: bool| four.iter().filter(move |f| f.0 == even && f.4 > 0.0);
        let sum = |even: bool, of: &dyn Fn([f32; 2], u16, u16) -> f32| all(even).map(|&(_, d, b, g, w)| of(d, b, g) * w).sum::<f32>() / all(even).map(|f| f.4).sum::<f32>();
        let says = |b: u16, g: u16| f32::from((b - 16) * 64 + g);
        let way = |b: u16, g: u16| ((says(b, g) / PARTS_OF_IT as f32).floor() / TURN as f32 * std::f32::consts::TAU).sin_cos();
        let come = |d: [f32; 2], b: u16, g: u16| says(b, g) / PARTS_OF_IT as f32 % 1.0 + (d[0] * way(b, g).1 + d[1] * way(b, g).0) / TREAD;
        let &(_, d, b, g, _) = all(true).next()?;
        let first = come(d, b, g);
        let apart = |d, b, g| (come(d, b, g) - first + 0.5).rem_euclid(1.0) - 0.5;
        let half = all(false).next().map(|f| says(f.2, f.3) % 5.0)? * WIDER + NARROW;
        let ahead = [sum(true, &|_, b, g| way(b, g).1), sum(true, &|_, b, g| way(b, g).0)];
        let left = sum(false, &|d, b, g| ((says(b, g) / 5.0).floor() / (PLACES as f32 - 1.0) * 2.0 - 1.0) * ASIDE_MOST as f32 + d[1] * ahead[0] - d[0] * ahead[1]);
        (all(true).all(|&(_, d, b, g, _)| apart(d, b, g).abs() < 0.3)).then(|| (first + sum(true, &apart), ahead, left, half))
    }

    /// Where a wheel's middle is after so many m, and where it goes: 9 m straight on, round a bend, back
    /// again, and straight on.
    fn bends(at: [f32; 2], turn: f32, bend: f32) -> impl Fn(f32) -> ([f32; 2], f32) {
        move |s| {
            let (mut p, mut t) = (at, turn);
            for i in 0..(s / 0.02).round() as i32 {
                let b = [0.0, bend, -bend, 0.0][(i / 450).min(3) as usize];
                p = [p[0] + t.cos() * 0.02, p[1] + t.sin() * 0.02];
                t += b * 0.02;
            }
            (p, t)
        }
    }

    /// With "tracks stay snowy" what many roll is as deep as what one does, in both pictures, and still
    /// what spins clears it; and as the menu goes over to it and back, all follows.
    #[test]
    fn only_what_spins_clears_the_ground() {
        let one = Line { a: [-6.0, 0.0], b: [6.0, 0.0], at: 1000, half: HALF, z: [high(2.0); 2], whose: Others, pressed: false, pass: Way::new(1).pass(), tread: [0, 9000] };
        let all: Vec<Line> = (1..9).map(|n| Line { pass: Way::new(n).pass(), at: 1000 + u64::from(n), ..one }).collect();
        for (side, fade) in [(NEAR_SIDE, 0.0), (NEAR_SIDE, FADE)] {
            let drawn = |lines: &[Line], never: bool| {
                let mut s = Sheet::new([0.0; 2], side, fade, Stays([600_000; 3]), 2000);
                s.never_bare = never;
                s.draw_all(lines.iter().copied(), &[]);
                s
            };
            let bare = |s: &Sheet| s.cover.iter().filter(|&&c| c < 60).count();
            assert!(bare(&drawn(&all, false)) > 100);
            let (many, single) = (drawn(&all, true), drawn(&[one], true));
            assert!(bare(&many) == 0 && many.cover == single.cover && many.packed == single.packed && many.fine == single.fine);
            let spun = Line { pass: 0, ..one };
            for lines in [vec![one, spun], vec![spun, one], vec![spun]] {
                assert!(bare(&drawn(&lines, true)) > 100);
            }
        }
    }

    /// A wheel digs only once it has spun for a while, not as it rolls, slides locked or its numbers are
    /// nonsense; standing it clears one place, and again only when that gets old; and what it rolled before
    /// stays as it was.
    #[test]
    fn a_wheel_that_spins_digs() {
        let (wheel, state) = (0x5000_0000usize, 0x5100_0000usize);
        let told = |turns: f32, goes: [f32; 3], radius: f32| {
            crate::snow::native::there(wheel + WHEEL_TURNS, state);
            crate::snow::native::there(wheel + WHEEL_RADIUS, radius);
            let mut s = [0.0f32; 24];
            s[5] = turns;
            s[20..23].copy_from_slice(&goes);
            crate::snow::native::there(state, s);
            spins(wheel)
        };
        assert_eq!(spins(wheel), None);
        assert!(told(60.0, [0.0, 21.0, 0.0], 0.35).unwrap().abs() < 0.1 && told(0.0, [9.0, 21.0, 0.0], 0.35).unwrap() < 0.0);
        assert!(told(-60.0, [0.5, 0.0, 0.0], 0.35).unwrap() > SPINS);
        assert!([told(f32::NAN, [0.0; 3], 0.35), told(60.0, [f32::NAN; 3], 0.35), told(60.0, [0.0; 3], 0.0), told(1.0e9, [0.0; 3], 0.35)].iter().all(Option::is_none));
        let mut w = Wheel { pass: 77, ..Wheel::new([3.0, 4.0], 0, 0, HALF) };
        (w.at, w.tread[1]) = ([3.5, 4.0], 500);
        assert!((0..100).all(|i| !w.digs(i * 10, || Some(3.0))) && !w.digs(1000, || None));
        let began = (100..200).map(|i| i * 10).find(|&t| w.digs(t, || Some(9.0))).unwrap();
        assert!((1000 + SPIN_FOR..1100 + SPIN_FOR).contains(&began), "{began}");
        let before = w.begins().unwrap();
        assert!((before.a, before.b, before.pass, w.rest().is_none()) == ([3.0, 4.0], [3.5, 4.0], 77, true));
        let l = w.dig([1.0, 0.0], began).unwrap();
        assert!(l.pass == 0 && (l.b[0] - l.a[0] - 2.0 * DIG_LONG).abs() < 1e-3 && l.a[0] < 3.5 && 3.5 < l.b[0]);
        assert!(w.dig([1.0, 0.0], began + 500).is_none() && w.dig([1.0, 0.0], began + DIGS_AGAIN).is_some());
        assert!(!w.digs(began + 500, || Some(0.0)));
    }

    /// The pattern of a tyre goes on with the wheel, wherever it goes: with each cm by about a cm, with no
    /// jump where the way changes from one step to the next or the line ends; and it is in the middle of it.
    #[test]
    fn a_tyres_print_has_no_seam() {
        for (i, bend) in [0.0f32, 0.01, 0.03, 0.08, 0.17].into_iter().cycle().take(20).enumerate() {
            // One that goes on its own, as a front wheel of a car would.
            let way = bends([-9.0, i as f32 * 0.03], i as f32 * 0.33, bend);
            let (mut its, mut w) = (Way::new(3), Wheel::new(way(0.0).0, 0, 1, HALF));
            let mut lines = Vec::new();
            for n in 1..216 {
                let to = way(n as f32 * 0.16).0;
                its.turn(&[[w.at, to]]);
                let step = w.step(to, 0, 1, &its, its.pass());
                lines.extend(w.roll(to, 0, 1));
                (w.pass, w.tread[1]) = (its.pass(), step.tread[1]);
            }
            lines.extend(w.rest());
            let s = with(&lines, 60_000, 1);
            let (mut had, mut said, mut jumps): (Option<f32>, i32, f32) = (None, 0, 0.0);
            for n in 30..1650 {
                let (p, t) = way(n as f32 * 0.02);
                for off in [0.0, 0.08, -0.1] {
                    let Some((come, ahead, left, half)) = print_at(&s, [p[0] - t.sin() * off, p[1] + t.cos() * off]) else { continue };
                    assert!((left - off).abs() < 0.036 && (half - HALF).abs() < WIDER * 0.51, "{bend}: {left} at {off}, {half}");
                    assert!(ahead[0] * t.cos() + ahead[1] * t.sin() > 0.994, "{bend}: {ahead:?} {t}");
                    if off == 0.0 {
                        said += 1;
                        if let Some(had) = had.replace(come) {
                            jumps = jumps.max(((come - had - 0.02 / TREAD + 0.5).rem_euclid(1.0) - 0.5).abs());
                        }
                    }
                }
            }
            // A few mm: a step of what the points say; round a bend one line goes over to the next.
            assert!(said == 1620 && jumps * TREAD < if bend == 0.0 { 0.0075 } else { 0.0155 }, "{bend}: {said} of 1620, {jumps}");
        }
    }

    /// The print of a rear wheel falls into the one its front wheel left, after a bend too: what is drawn
    /// as they roll is what is drawn from the lines that are kept. One that backs up over its own way goes
    /// into it as well.
    #[test]
    fn the_wheels_of_a_side_leave_one_print() {
        let stays: Stays = 600_000.into();
        let round = |s: f32| {
            let turn = ((s - 12.0).max(0.0) / 9.0).min(1.3);
            let on = (s - 12.0 - 1.3 * 9.0).max(0.0);
            ([s.min(12.0) + 9.0 * turn.sin() + on * turn.cos() - 20.0, 9.0 * (1.0 - turn.cos()) + on * turn.sin() - 8.0], turn)
        };
        let back = |s: f32| round(if s < 44.0 { s } else { 88.0 - s });
        for (long, way) in [(44.0, &round as &dyn Fn(f32) -> ([f32; 2], f32)), (54.0, &back)] {
            let [all, kept] = drive(way, long, 9.0, 1000, Others, stays);
            assert!(kept.len() < all.len());
            let (a, k) = (with(&all, stays, 60_000), with(&kept, stays, 60_000));
            let mut seen = 0;
            // On the straight before the bend and the one after it.
            for n in (30..115).chain(280..400) {
                let (p, t) = round(n as f32 * 0.1);
                for left in [0.8, -0.8] {
                    let at = [p[0] - t.sin() * left, p[1] + t.cos() * left];
                    let (Some(a), Some(k)) = (print_at(&a, at), print_at(&k, at)) else { continue };
                    let apart = (a.0 - k.0 + 0.5).rem_euclid(1.0) - 0.5;
                    assert!(apart.abs() * TREAD < 0.006 && (a.2 - k.2).abs() < 0.02 && a.2.abs() < 0.03, "{long}, {n}: {a:?} {k:?}");
                    assert!(a.1[0] * t.cos() + a.1[1] * t.sin() > 0.99);
                    seen += 1;
                }
            }
            // Farther back the one that came back took the snow.
            assert!(if long < 50.0 { seen == 410 } else { (270..400).contains(&seen) }, "{long}: {seen}");
        }
    }

    /// A block's first point keeps its height and its car's number, and says nothing of the tyre; the others
    /// do, under a car too. A foot's print says nothing of one, nor does ground no wheel was on.
    #[test]
    fn a_blocks_first_point_keeps_its_height() {
        let [_, lines] = drive(|s| ([s - 20.0, 0.0], 0.0), 40.0, 9.0, 1000, Others, 600_000.into());
        let lines: Vec<Line> = lines.iter().map(|l| Line { z: [high(7.5); 2], ..*l }).collect();
        let mut s = with(&lines, 600_000, 60_000);
        s.draw(&feet::print_at([0.0, 3.0, 7.5], [1.0, 0.0], [-0.03, 0.11], 0.0, 900, Others));
        let row = NEAR_SIDE / 4;
        let had: Vec<(usize, u64)> = (0..row * row).filter(|i| i % 3 == 0).map(|i| (i, s.packed[i])).collect();
        had.iter().for_each(|&(i, p)| s.packed[i] = p & !0x1F_001F | 5 << 16 | 5);
        s.put(&had);
        let (mut firsts, mut others, mut feet) = (0, 0, 0);
        for i in 0..NEAR_SIDE * NEAR_SIDE {
            let ([x, y], c) = ([i % NEAR_SIDE, i / NEAR_SIDE], s.fine[i]);
            let (block, pressed) = (y / 4 * row + x / 4, red(s.press[i]) != red(255));
            let car = if block % 3 == 0 { 5 } else { coats::NOBODY as u16 };
            if x % 4 == 0 && y % 4 == 0 {
                assert_eq!((u64::from(c >> 5 & 63), c & 31), (green(s.height[block]), if pressed { coats::pressed(car) } else { car }));
                firsts += usize::from(pressed);
            } else if !pressed {
                assert_eq!((u64::from(c >> 5 & 63), c & 31), (green(s.height[block]), car));
            } else if s.tread[i] == SMOOTH {
                assert_eq!((u64::from(c >> 5 & 63), c & 31), (green(s.height[block]), coats::EVEN));
                feet += 1;
            } else {
                assert!(c & 0x7FF == s.tread[i] as u16 && c & 31 > coats::EVEN && c & 31 < 31);
                others += 1;
            }
        }
        assert!(firsts > 60 && others > firsts * 12 && feet > 6, "{firsts} {others} {feet}");
    }

    /// Of a bare track, once its first pass is old, the second one's is left, pressed, and then that fills
    /// up too: nothing of it goes at once, and never is more of it seen again.
    #[test]
    fn a_bare_track_is_a_pressed_one_before_it_is_gone() {
        let along = |s: f32| ([s - 20.0, 0.0], 0.0);
        let lines = [drive(along, 40.0, 14.0, 1000, Others, 60_000.into())[1].clone(), drive(along, 40.0, 14.0, 21_000, Others, 60_000.into())[1].clone()].concat();
        // The darkness there, about: bare ground is all of it, pressed snow a third.
        let look = |now: u64| {
            let s = with(&lines, 60_000, now);
            let (cover, deep) = left(&s, [0.0, 0.8]);
            let bare = 1.0 - ((cover - 0.39) / 0.11).clamp(0.0, 1.0);
            (bare, deep, bare.max(deep * 0.35))
        };
        let all: Vec<_> = (0..70).map(|i| look(24_000 + i * 1000)).collect();
        assert!(all[0].0 == 1.0 && all.last().unwrap().2 == 0.0);
        assert!(all.iter().any(|v| v.0 == 0.0 && v.1 > 0.9), "{all:?}");
        assert!(all.windows(2).all(|w| w[1].2 <= w[0].2 + 0.01), "{all:?}");
    }

    /// Whichever comes first, drawn one by one, at once, anew bit by bit or moved on: the picture is the same.
    #[test]
    fn the_order_of_the_passes_does_not_matter() {
        let mut lines = Vec::new();
        for i in 0..12u64 {
            let (turn, off) = ((i % 3) as f32 * 0.8, (i / 3) as f32 * 0.1);
            let way = |s: f32| ([(s - 25.0) * turn.cos() - off * turn.sin(), (s - 25.0) * turn.sin() + off * turn.cos()], turn);
            lines.extend(drive(way, 50.0, 12.0, 1000 + i * 2100, [Others, Player][i as usize % 2], 40_000.into())[1].iter().map(|l| Line { z: [(i as i16 % 3) * 16; 2], ..*l }));
        }
        for (side, fade) in [(NEAR_SIDE, 0.0), (2048, FADE)] {
            let mut store = Store::default();
            lines.iter().for_each(|l| store.add(*l));
            let draw = |lines: &mut dyn Iterator<Item = &Line>, from: [f32; 2]| {
                let mut s = Sheet::new(from, side, fade, 40_000, 32_000);
                lines.for_each(|l| _ = s.draw(l));
                s
            };
            assert!(lines.len() > 100);
            let (one, back) = (draw(&mut lines.iter(), [0.0; 2]), draw(&mut lines.iter().rev(), [0.0; 2]));
            let same = |a: &Sheet, b: &Sheet| a.packed == b.packed && a.fine == b.fine && a.cover == b.cover;
            assert!(one.cover.iter().filter(|&&c| c < 60).count() > 50 && one.first.iter().zip(&one.cover).any(|(f, c)| f >> 11 < 8 && *c > 130));
            assert!(same(&one, &back));
            let mut all = Sheet::new([0.0; 2], side, fade, 40_000, 32_000);
            all.draw_all(lines.iter().copied(), &[]);
            assert!(same(&one, &all));
            for _ in 0..64 {
                all.due = 0;
                all.dues.fill(0);
                all.refresh(|from, span| store.around(from, span));
            }
            assert!(same(&one, &all));
            // What is only expected leaves nothing behind.
            let mut was = Noted::default();
            for l in lines.iter().step_by(7) {
                all.draw_noting(&Line { at: 0, a: l.b, b: [l.b[0] + 1.0, l.b[1] + 0.3], pass: 99, ..*l }, Some(&mut was));
            }
            assert!(!same(&one, &all));
            all.undo(was);
            assert!(same(&one, &all) && one.height == all.height);
            if fade == 0.0 {
                let by = one.piece().0 as f32 * STEP;
                let mut moved = draw(&mut lines.iter(), [by, -2.0 * by]);
                assert!(moved.move_to([0.0; 2], &store.around([-70.0; 2], 140.0)));
                assert!(moved.from == one.from && same(&one, &moved));
            }
        }
    }

    /// A road over another: where both were driven on a block has the tracks of the upper one alone,
    /// whoever came last, so nothing changes there while cars go by below.
    #[test]
    fn the_upper_road_has_its_own_tracks() {
        let at = |z: f32, l: &[Line]| l.iter().map(|l| Line { z: [high(z); 2], ..*l }).collect::<Vec<_>>();
        let below = |from: u64| at(2.0, &drive(|s| ([s - 20.0, 0.0], 0.0), 40.0, 12.0, from, Others, 60_000.into())[1]);
        let above = |from: u64| at(7.5, &drive(|s| ([0.0, s - 20.0], std::f32::consts::FRAC_PI_2), 40.0, 12.0, from, Others, 60_000.into())[1]);
        let up = [above(1000), above(6000)].concat();
        let (alone, both) = (with(&up, 60_000, 30_000), with(&[&below(500)[..], &below(3000), &up].concat(), 60_000, 30_000));
        let row = NEAR_SIDE / 4;
        let mut shared = 0;
        for i in 0..row * row {
            if alone.height[i] & 0xFFFF != 0 {
                shared += usize::from(alone.marked[i]);
                assert!(both.packed[i] == alone.packed[i] && (0..16).all(|k| both.point((i / row * NEAR_SIDE + i % row) * 4 + k / 4 * NEAR_SIDE + k % 4) == alone.point((i / row * NEAR_SIDE + i % row) * 4 + k / 4 * NEAR_SIDE + k % 4)));
            }
        }
        // Beside the bridge the lower road has its own.
        assert!(shared > 100 && left(&both, [5.0, 0.8]).0 < 0.1 && height_at(&both, [5.0, 0.8]) == Some(1.875) && height_at(&both, [0.8, 5.0]) == Some(7.5));
        // One more goes by below, seen and expected: nothing is another one above.
        let (mut s, was) = (with(&[&below(500)[..], &up].concat(), 60_000, 30_000), both.packed.clone());
        for l in below(20_000) {
            s.draw(&l);
            let mut noted = Noted::default();
            s.draw_noting(&Line { at: 0, ..l }, Some(&mut noted));
            assert!((0..row * row).filter(|&i| alone.height[i] & 0xFFFF != 0).all(|i| s.packed[i] == was[i]));
            s.undo(noted);
        }
        // Whichever was drawn first.
        let turned = with(&[&up[..], &below(3000), &below(500)].concat(), 60_000, 30_000);
        assert!(turned.packed == both.packed && turned.fine == both.fine && turned.height == both.height);
        // One the ramp leads up from there is no other road.
        assert!(!lies_over(height_key(4.3, 0), height_key(2.0, 0)) && lies_over(height_key(5.0, 0), height_key(2.0, 0)) && !lies_over(height_key(5.0, 0), 0));
        // What the wind bared below stays there, too.
        let mut store = Store::default();
        for i in 0..40 {
            store.blow(&wind::Gust { by: 0, mid: [0.0; 2], z: 2.0, wind: 1.0, passed: 0.05, now: 20_000 + i * 50 }, 60_000);
        }
        let mut s = with(&up, 60_000, 30_000);
        store.swept.values().for_each(|w| _ = s.sweep(w, true));
        assert!((0..row * row).filter(|&i| alone.height[i] & 0xFFFF != 0).all(|i| s.packed[i] == alone.packed[i]) && left(&s, [2.0, 0.0]).0 < 0.8);
    }

    /// Whether a colour of the small picture is one of pressed snow, and its red.
    fn shown(c: u16) -> (bool, f32) {
        (is_pressed(c), f32::from(c >> 11))
    }

    /// The same of what is at a point without him who lies there, as the pass has it for ground well below him.
    fn without_him(s: &Sheet, n: usize) -> (bool, f32) {
        let (x, y, c) = (n % s.side, n / s.side, s.fine[n]);
        let two = x % 4 < 2 && y % 4 == 0;
        let from = s.fine[if two { n + s.side } else { n }];
        let [first, second] = [0, 1].map(|i| s.fine[y / 4 * 4 * s.side + x / 4 * 4 + i]);
        let more = |c: u16| ((c >> 5 & 63) + 64 - (first >> 5 & 63)) % 64;
        let tyre = |c: u16| (16..31).contains(&(c & 31));
        let says = more(from);
        if tyre(second) || more(second) == 0 || !is_pressed(c) || tyre(from) || !(2..61).contains(&says) || two && says < 32 {
            return shown(c);
        }
        match (says + 28) % 30 {
            v @ ..9 => (false, (14 + v * 2) as f32),
            v => (true, (v as f32 - 11.0).clamp(0.0, 15.0) / 15.0 * 31.0),
        }
    }

    /// Who lay on a bench left his back and his head there, with snow at its ends. Whatever comes after him,
    /// his own feet as he gets up, a car or the wind, no part of the bench gets its snow back for that or loses
    /// any; and a floor under it that is no ground keeps its prints. However high both are.
    #[test]
    fn a_bench_keeps_the_print_of_who_lay_on_it() {
        // Whether a block's height is near enough for what is so high and no ground (the pass' TOL).
        let suits = |s: &Sheet, p: [f32; 2], z: f32| {
            let round = NO_HEIGHT as f32 * STEP_UP;
            height_at(s, p).is_none_or(|had| ((z - had + round * 0.5).rem_euclid(round) - round * 0.5).abs() < 0.65)
        };
        let drawn = |now: u64, lines: &[&[Line]]| {
            let mut s = Sheet::new([0.0; 2], 128, 0.0, 15_000, now);
            lines.concat().iter().for_each(|l| _ = s.draw(l));
            s
        };
        let mut lost = [0; 2];
        for i in 0..100 {
            let (floor, bench, turn) = (3.0 + i as f32 * 0.0131, [0.4, 0.45, 0.5, 0.55, 0.65][i % 5], i as f32 * 0.37);
            // So far ahead of his hips and to the left.
            let at = |ahead: f32, left: f32| [(i as f32 * 0.7).sin() + turn.cos() * ahead - turn.sin() * left, (i as f32 * 1.1).cos() + turn.sin() * ahead + turn.cos() * left];
            let line = |a: [f32; 2], b: [f32; 2], when: u64, half: f32, z: f32, lain: bool| Line { a, b, at: when, half, z: [high(z); 2], whose: Others, pressed: lain, pass: 0, tread: if lain { LAIN } else { [0; 2] } };
            let feet = |when: u64, left: f32, from: f32| {
                let print = |p: [f32; 2]| feet::print_at([p[0], p[1], floor], [turn.cos(), turn.sin()], [-0.03, 0.11], 0.0, when, Others);
                // Those of shoes are kept apart.
                [0.0, 0.3, 0.6].map(|by| Line { tread: [i as u16 % 2 * soles::SOLE, 0], ..print(at(from + by, left)) })
            };
            let car = |when: u64| line(at(-3.0, 0.65), at(3.0, 0.65), when, HALF, floor, false);
            let before = [&feet(1000, 0.37, 0.0)[..], &feet(1000, -0.37, 0.1), &[car(2000)]].concat();
            let body = [line(at(0.07, 0.0), at(0.33, 0.0), 5000, 0.15, floor + bench, true), line(at(0.7, 0.0), at(0.7, 0.0), 5000, HALF_THIN, floor + bench, true)];
            let after = [&feet(6000, -0.37, -0.1)[..], &feet(7000, 0.37, 0.2), &[car(8000)]].concat();
            // What is seen of the bench, 1.2 m by 0.3 m: its cover, and how far down it is pressed.
            let ahead = |n: usize| (n % 61) as f32 * 0.02 - 0.35;
            let seen = |s: &Sheet| (0..61 * 7).map(|n| at(ahead(n), (n / 61) as f32 * 0.045 - 0.135)).map(|p| if suits(s, p, floor + bench) { left(s, p) } else { (1.0, 0.0) }).collect::<Vec<_>>();
            let lay = seen(&drawn(9000, &[&before, &body]));
            for (x, (cover, down)) in lay.iter().enumerate().map(|(n, v)| (ahead(n), *v)) {
                assert!(cover == 1.0 && (down > 0.6 || !(0.0..0.4).contains(&x)) && (down < 0.02 || (-0.2..0.85).contains(&x)), "{i}: {down} at {x}");
            }
            // A foot right beside it lowers some cm of its edge a little.
            let same = |s: &Sheet| seen(s).iter().zip(&lay).all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() < 0.25);
            let s = drawn(9000, &[&before, &body, &after]);
            assert!(same(&s) && before[..6].iter().all(|l| suits(&s, l.a, floor) && down(&s, [(l.a[0] + l.b[0]) * 0.5, (l.a[1] + l.b[1]) * 0.5]) > 0.9), "{i}");
            let turned = drawn(9000, &[&after, &body, &before]);
            assert!(turned.height == s.height && turned.fine == s.fine);
            // The ground under it has nothing of him: of each point the picture says what it would be then.
            let nothing_of_him = |s: &Sheet, alone: &Sheet| {
                (0..127 * 128).filter(|&n| is_pressed(s.fine[n])).all(|n| {
                    // A step more or less; not at all is no cover less, too.
                    let same = |a: (bool, f32), b: (bool, f32)| (a.0 == b.0 || a.1.min(b.1) > 29.9) && (a.1 - b.1).abs() < 1.1;
                    let (is, below) = (without_him(s, n), shown(alone.fine[n + 128]));
                    // A block's first two are as the one below, or as they are if only others pressed that.
                    let two = n % 4 < 2 && n / 128 % 4 == 0;
                    same(is, shown(alone.fine[n])) || two && (same(is, below) || is == shown(s.fine[n]) && below.0 && is.1 > below.1 - 16.0)
                })
            };
            let mut alone = drawn(9000, &[&before, &after]);
            assert!(nothing_of_him(&s, &alone), "{i}");
            if i % 30 == 0 {
                let (mut store, mut s) = (Store::default(), s);
                (0..4).for_each(|n| _ = store.blow(&wind::Gust { by: 0, mid: at(2.0, 0.0), z: floor, wind: 1.0, passed: 0.05, now: 7000 + n * 50 }, 15_000));
                assert!(store.swept.values().fold(false, |any, w| s.sweep(w, true) | any) && s.height != turned.height);
                store.swept.values().for_each(|w| _ = alone.sweep(w, true));
                assert!(nothing_of_him(&s, &alone) && (-5..30).any(|n| (0.5..0.8).contains(&left(&s, at(n as f32 * 0.02, 0.0)).0)));
                assert!((-10..50).all(|n| suits(&s, at(n as f32 * 0.02, 0.0), floor + bench)));
            }
            // As all other prints some of it would be lost, on a bench this high.
            lost[usize::from(bench > 0.46)] += usize::from(!same(&drawn(9000, &[&before, &body.map(|l| Line { tread: [0; 2], ..l }), &after])));
            // Once it is gone the blocks are the floor's again.
            let (gone, never) = (drawn(20_500, &[&before, &body, &after]), drawn(20_500, &[&after]));
            assert!(gone.height == never.height && gone.fine == never.fine);
        }
        assert!(lost[0] == 0 && lost[1] > 10, "{lost:?}");
    }

    /// What a tyre says of its points stays as it is beside somebody who lies. Where it ran through his print
    /// a block's second point says how high he lies instead.
    #[test]
    fn a_tyre_beside_who_lies_keeps_its_word() {
        let body = Line { a: [0.0, 0.0], b: [0.3, 0.1], at: 1500, half: 0.15, z: [high(0.45); 2], whose: Others, pressed: true, pass: 0, tread: LAIN };
        for (off, all) in [(0.8, true), (0.1, false)] {
            let car = drive(|s| ([s - 20.0, off + 0.8], 0.0), 40.0, 9.0, 1000, Others, 600_000.into())[1].clone();
            let (alone, s) = (with(&car, 600_000, 9000), with(&[&car[..], &[body]].concat(), 600_000, 9000));
            let said: Vec<usize> = (0..NEAR_SIDE * NEAR_SIDE).filter(|&n| [n % 4, n / NEAR_SIDE % 4] != [0, 0] && (16..31).contains(&(alone.fine[n] & 31))).collect();
            let lost: Vec<usize> = said.iter().copied().filter(|&n| s.fine[n] & 0x7FF != alone.fine[n] & 0x7FF).collect();
            assert!(said.len() > 1000 && lost.is_empty() == all && lost.len() < 5 && lost.iter().all(|n| [n % 4, n / NEAR_SIDE % 4] == [1, 0]), "{off}: {lost:?}");
            assert!((0..NEAR_SIDE * NEAR_SIDE / 16).filter(|&i| s.height[i] & HIS != 0).count() > 6);
        }
    }

    /// The pictures with no room for what is pressed have half of the red where one pass was, which is
    /// pressed snow for the pass, and next to none where two were.
    #[test]
    fn far_off_one_pass_has_half_of_the_red() {
        let car = |off: f32, from: u64| drive(move |s| ([s - 20.0, off], 0.0), 40.0, 12.0, from, Others, 60_000.into())[1].clone();
        let lines = [car(0.0, 1000), car(6.0, 1000), car(6.0, 7000)].concat();
        let mut far = Sheet::new([0.0; 2], 2048, FADE, 60_000, 20_000);
        far.draw_all(lines.iter().copied(), &[]);
        let mut near = Tracks::new();
        near.sheet = Some(with(&lines, 60_000, 20_000));
        near.hand_over(0, 0); // little memory
        let near = near.sheet.unwrap();
        for s in [&far, &near] {
            assert!(s.fine.is_empty());
            for i in 0..100 {
                let x = i as f32 * 0.3 - 15.0;
                let (one, two) = (point_at(s, [x, 0.8]), point_at(s, [x, 6.8]));
                assert!((0.45..0.58).contains(&one) && two < 0.12, "{one} {two}");
                assert_eq!(point_at(s, [x, 3.0]), 1.0);
            }
        }
    }

    fn point_at(s: &Sheet, p: [f32; 2]) -> f32 {
        point(s, ((p[0] - s.from[0]) / STEP) as usize, ((s.from[1] + s.span() - p[1]) / STEP) as usize)
    }

    /// Both pictures of what wheels leave, for the pass: as it is, and as if each took the snow at once. A
    /// car, one that is followed and crossed, a truck, a motorbike, a car that turns and comes back, people
    /// across the tracks, old ones, and a road over another.
    #[test]
    #[ignore = "writes pictures"]
    fn wheels_in_the_snow_to_look_at() {
        use std::f32::consts::{FRAC_PI_2, PI};
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        let now = 1_000_000;
        let stays = Stays([60_000; 3]);
        let mut lines = Vec::new();
        let mut n = 0;
        let mut car = |way: &dyn Fn(f32) -> ([f32; 2], f32), long: f32, used: f32, z: f32, half: f32| {
            n += u64::from(half == HALF || z > 0.0 || used != 0.011);
            let from = now - (60_000.0 * used) as u64;
            lines.extend(drive(way, long, 12.0, 500 * n, Others, stays)[1].iter().map(|l| Line { at: from, z: [high(z); 2], half, ..*l }));
        };
        let along = |y: f32, from: f32| move |s: f32| ([from + s, y + ((from + s) * 0.09).sin() * 0.25], (((from + s) * 0.09).cos() * 0.0225).atan());
        car(&along(0.0, -57.0), 112.0, 0.01, 0.0, HALF); // one alone
        car(&along(6.0, -57.0), 112.0, 0.01, 0.0, HALF); // followed from the middle on
        car(&along(6.04, 0.0), 55.0, 0.01, 0.0, HALF);
        car(&|s| ([3.0 + s * 0.1, s - 6.0], FRAC_PI_2 - 0.1), 18.0, 0.01, 0.0, HALF); // across
        for (i, (one, two)) in [(0.65, 0.3), (0.8, 0.5), (0.92, 0.7)].into_iter().enumerate() {
            let y = -12.0 - i as f32 * 3.0;
            car(&along(y, -20.0), 18.0, one, 0.0, HALF);
            car(&along(y, 2.0), 18.0, one, 0.0, HALF);
            car(&along(y, 2.0), 18.0, two, 0.0, HALF);
        }
        for by in [0.0, 0.33] {
            car(&along(-6.0 + by, -20.0), 40.0, 0.011, 0.0, 0.15); // a truck's, two and two
        }
        // One that turns and comes back over its own way.
        car(&|s| if s < 20.0 { ([s - 20.0, 14.0], 0.0) } else if s < 20.0 + 5.5 * PI { let t = (s - 20.0) / 5.5; ([5.5 * t.sin(), 19.5 - 5.5 * t.cos()], t) } else { let u = s - 20.0 - 5.5 * PI; ([-u, 25.0 - u * 0.62], PI + 0.55) }, 60.0, 0.01, 0.0, HALF);
        // Below, along y, twice; above, along x, once and across it twice.
        for x in [-10.0, -10.0, -3.0] {
            let way = move |s: f32| ([x, s - 55.0], FRAC_PI_2);
            car(&way, 25.0, 0.01, 0.0, HALF);
        }
        car(&|s| ([s - 25.0, -42.0], 0.0), 40.0, 0.02, 5.5, HALF);
        let bike = |s: f32| [s - 20.0, 30.0 + (s * 0.3).sin() * 0.5];
        (0..100).for_each(|i| lines.push(Line { a: bike(i as f32 * 0.4), b: bike(i as f32 * 0.4 + 0.4), at: now, half: HALF_THIN, z: [0; 2], whose: Others, pressed: false, pass: Way::new(7000).pass(), tread: [0; 2] }));
        for i in 0..16 {
            let side = if i % 2 == 0 { 0.1 } else { -0.1 };
            lines.push(feet::print_at([-5.0 + side, i as f32 * 0.68 - 2.5, 0.0], [side * 1.3, 1.0], [-0.03, 0.11], 0.0, now, Others));
        }
        for name in ["now", "was"] {
            let lines: Vec<Line> = lines.iter().map(|l| if name == "was" { Line { pass: 0, ..*l } } else { *l }).collect();
            for (which, side, fade) in [("near", NEAR_SIDE, 0.0), ("far", 2048, FADE)] {
                let mut s = Sheet::new([0.0; 2], side, fade, stays, now);
                s.draw_all(lines.iter().copied(), &[]);
                let all: Vec<u8> = if fade == 0.0 { s.fine.iter().flat_map(|c| c.to_le_bytes()).collect() } else { s.packed.iter().flat_map(|c| c.to_le_bytes()).collect() };
                std::fs::write(format!("{dir}/{which}_{name}.{}", if fade == 0.0 { "565" } else { "bc1" }), all).unwrap();
                let words: Vec<String> = tile_words(s.from, 0.0).iter().map(u32::to_string).collect();
                std::fs::write(format!("{dir}/{which}.txt"), format!("{} {} {}\n{}", s.from[0], s.from[1], s.span(), words.join(" "))).unwrap();
                if fade == 0.0 {
                    s.in_blocks();
                    let all: Vec<u8> = s.packed.iter().flat_map(|c| c.to_le_bytes()).collect();
                    std::fs::write(format!("{dir}/blocks_{name}.bc1"), all).unwrap();
                }
            }
        }
    }

    /// The small picture of tyres' patterns, for the pass: straight on (y = 0, by a slight angle), a wide
    /// bend (35 m, then 12 m), a tight one (6 m), a car that turns round in the road and comes back, one across
    /// another's way, a truck with twin wheels, a motorbike, one that backs up, and an old track. And a car
    /// that goes on: some pictures as they were handed over one after the other.
    #[test]
    #[ignore = "writes pictures"]
    fn treads_to_look_at() {
        use std::f32::consts::{FRAC_PI_2, PI};
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        let now = 1_000_000;
        let stays = Stays([60_000; 3]);
        // Where a car is and faces that goes along stretches (m, and 1 / m to the left).
        let along = |at: [f32; 2], turn: f32, of: &'static [(f32, f32)]| move |s: f32| {
            let (mut p, mut t, mut left) = (at, turn, s);
            for &(long, bend) in of {
                let on = left.min(long);
                let n = (on / 0.05).ceil().max(1.0);
                for _ in 0..n as usize {
                    let step = on / n;
                    t += bend * step * 0.5;
                    p = [p[0] + t.cos() * step, p[1] + t.sin() * step];
                    t += bend * step * 0.5;
                }
                left -= on;
            }
            (p, t)
        };
        let mut lines = Vec::new();
        let mut n = 0;
        let mut car = |way: &dyn Fn(f32) -> ([f32; 2], f32), long: f32, speed: f32, half: f32, used: f32| {
            n += 1;
            let at = now - (60_000.0 * used) as u64;
            lines.extend(drive(way, long, speed, 500 * n, Others, stays)[1].iter().map(|l| Line { at, half, ..*l }));
        };
        car(&along([-50.0, 0.0], 0.07, &[(60.0, 0.0)]), 60.0, 13.0, HALF, 0.01);
        car(&along([-50.0, 10.0], 0.0, &[(8.0, 0.0), (30.0, 1.0 / 35.0), (16.0, -1.0 / 12.0), (20.0, 0.0)]), 74.0, 11.0, HALF, 0.01);
        car(&along([-50.0, -12.0], 0.0, &[(6.0, 0.0), (9.4, 1.0 / 6.0), (9.4, -1.0 / 6.0), (8.0, 0.0)]), 32.0, 5.0, HALF, 0.01);
        car(&along([-50.0, -30.0], 0.0, &[(12.0, 0.0), (5.5 * PI, 1.0 / 5.5), (14.0, 0.0)]), 43.0, 5.0, HALF, 0.01);
        car(&along([-50.0, -45.0], 0.2, &[(20.0, 0.0)]), 20.0, 9.0, HALF, 0.01);
        car(&along([-38.0, -52.0], 1.35, &[(16.0, 0.0)]), 16.0, 9.0, HALF, 0.01);
        car(&along([10.0, -45.0], 0.1, &[(14.0, 0.0), (12.0, 1.0 / 20.0), (10.0, 0.0)]), 36.0, 9.0, 0.36, 0.011);
        car(&along([10.0, -52.0], 0.1, &[(20.0, 0.0)]), 20.0, 9.0, 0.175, 0.011);
        n = n.max(100);
        let bike = along([10.0, -20.0], 0.15, &[(10.0, 0.0), (8.0, 1.0 / 14.0), (8.0, -1.0 / 9.0), (10.0, 0.0)]);
        let mut its = Way::new(50);
        let mut had = [bike(0.0).0; 2];
        for i in 1..180 {
            let to = [1.4, 0.0].map(|by| bike(i as f32 * 0.2 + by).0);
            if i > 1 {
                its.turn(&[[had[0], to[0]], [had[1], to[1]]]);
                for w in 0..2 {
                    lines.push(Line { a: had[w], b: to[w], at: now, half: HALF_THIN, z: [0; 2], whose: Others, pressed: false, pass: 77 << 6, tread: [0; 2] });
                    let l = lines.last_mut().unwrap();
                    l.tread = [its.tread(l.a), its.tread(l.b)];
                }
            }
            had = to;
        }
        let mut car = |way: &dyn Fn(f32) -> ([f32; 2], f32), long: f32, speed: f32, half: f32, used: f32| {
            n += 1;
            let at = now - (60_000.0 * used) as u64;
            lines.extend(drive(way, long, speed, 500 * n, Others, stays)[1].iter().map(|l| Line { at, half, ..*l }));
        };
        // Two and two of its wheels in others' tracks, and far off the way they came.
        car(&along([-14.0, 33.0], 0.0, &[(8.0, 0.0), (30.0, 1.0 / 25.0), (12.0, 0.0)]), 48.0, 11.0, HALF, 0.01);
        car(&|s| ([if s < 14.0 { s } else { 28.0 - s } + 15.0, 14.0 + (s - 14.0).max(0.0) * 0.02], 0.0), 28.0, 5.0, HALF, 0.01);
        for (i, used) in [0.55, 0.65, 0.75, 0.85, 0.95].into_iter().enumerate() {
            car(&along([15.0, 24.0 + i as f32 * 3.0], 0.05, &[(14.0, 0.0)]), 14.0, 8.0, HALF, used);
        }
        for i in 0..14 {
            let side = if i % 2 == 0 { 0.1 } else { -0.1 };
            lines.push(feet::print_at([-20.0 + side, i as f32 * 0.68 - 4.0, 0.0], [side * 1.3, 1.0], [-0.03, 0.11], 0.0, now, Others));
        }
        let write = |s: &Sheet, name: &str| {
            std::fs::write(format!("{dir}/{name}.565"), s.fine.iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
            let words: Vec<String> = tile_words(s.from, 0.0).iter().map(u32::to_string).collect();
            std::fs::write(format!("{dir}/{name}.txt"), format!("{} {} {}\n{}", s.from[0], s.from[1], s.span(), words.join(" "))).unwrap();
        };
        write(&with(&lines, stays, now), "tread");
        // One that goes on, looked at each 16 ms: drawn as it came, with what is only expected ahead; and at
        // last drawn anew from what is kept, on a picture that lies elsewhere.
        let (mut s, mut its, mut rolling, mut kept) = (Sheet::new([0.0; 2], NEAR_SIDE, 0.0, stays, now), Way::new(9), Vec::<Wheel>::new(), Vec::new());
        let way = along([-20.0, -2.0], 0.3, &[(9.0, 0.0), (20.0, 1.0 / 14.0)]);
        for i in 0..100 {
            let (p, turn) = way(i as f32 * 0.17);
            let at = [[2.7, 0.8], [2.7, -0.8], [0.0, 0.8], [0.0, -0.8]].map(|[ahead, left]| [p[0] + turn.cos() * ahead - turn.sin() * left, p[1] + turn.sin() * ahead + turn.cos() * left]);
            let steps: Vec<_> = rolling.iter().zip(at).map(|(w, at)| [w.at, at]).collect();
            its.turn(&steps);
            if rolling.is_empty() {
                rolling = at.map(|at| Wheel { pass: its.pass(), ..Wheel::new(at, 0, now, HALF) }).into();
                continue;
            }
            its.on(0.17, 2.7);
            let places = at;
            for (w, at) in rolling.iter_mut().zip(at) {
                let step = w.step(at, 0, now, &its, its.pass_of(at, places.into_iter(), false));
                s.draw(&step);
                kept.extend(w.roll(at, 0, now));
                (w.pass, w.tread[1]) = (step.pass, step.tread[1]);
            }
            std::fs::write(format!("{dir}/on_{i}.at"), format!("{at:?}")).unwrap();
            if i > 80 && i % 3 == 0 {
                let mut was = Noted::default();
                for w in &rolling {
                    let rate = [w.tread[1], w.tread[1].wrapping_add((w.comes * 0.4) as i16 as u16)];
                    let d = way(i as f32 * 0.17 + 1.35).1;
                    s.draw_noting(&Line { a: w.at, b: [w.at[0] + d.cos() * 0.4, w.at[1] + d.sin() * 0.4], at: 0, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: w.pass, tread: rate }, Some(&mut was));
                }
                write(&s, &format!("on_{i}"));
                s.undo(was);
            }
        }
        kept.extend(rolling.iter().filter_map(Wheel::rest));
        write(&s, "on_drawn");
        write(&with(&kept, stays, now), "on_again");
        let mut moved = Sheet::new([7.5, -3.2], NEAR_SIDE, 0.0, stays, now);
        moved.draw_all(kept.into_iter(), &[]);
        write(&moved, "on_anew");
        let _ = FRAC_PI_2;
    }

    /// What people and animals leave, for the pass: pressed as it is, and as if it was gone. A walk
    /// along x at y = 0 with a car's track across it, the same half and more filled up, a dog's and a
    /// cat's way, one who lay and one who crawled, a path of many, a walk up a slope and one who crawled
    /// down it.
    #[test]
    #[ignore = "writes pictures"]
    fn prints_in_the_snow_to_look_at() {
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        let now = 1_000_000;
        let mut lines = Vec::new();
        let foot = |i: usize, y: f32, z: f32, used: f32, animal: bool| {
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            let (step, by, turn, print) = if animal { (0.29, 0.07, 0.0, [-0.02, 0.03]) } else { (0.68, 0.1, side * 0.13, [-0.03, 0.11]) };
            let at = [i as f32 * step - 6.0 + (i * 7 % 5) as f32 * 0.02, y + side * by, z];
            Line { at: now - (stay(Others) as f32 * used) as u64, ..feet::print_at(at, [turn.cos(), turn.sin()], print, 0.0, now, Others) }
        };
        for (y, used) in [(0.0, 0.01), (-2.0, 0.65), (-3.0, 0.8), (-4.0, 0.92)] {
            lines.extend((0..18).map(|i| foot(i, y, 0.0, used, false)));
        }
        lines.extend((0..40).map(|i| foot(i, 1.5, 0.0, 0.01, true)));
        lines.extend((0..40).map(|i| feet::dot_at([i as f32 * 0.24 - 6.0, 2.3 + (i % 2) as f32 * 0.1, 0.0], 0.0, now, Others)));
        let body = |a: [f32; 2], b: [f32; 2], half: f32| Line { a, b, at: now, half, z: [0; 2], whose: Others, pressed: true, pass: 0, tread: [0; 2] };
        lines.extend([
            body([-4.0, 5.0], [-3.5, 5.1], 0.2),
            body([-4.0, 5.0], [-4.9, 4.8], 0.09),
            body([-4.0, 5.0], [-4.9, 5.2], 0.09),
            body([-3.5, 5.1], [-3.3, 5.7], HALF_THIN),
            body([-3.5, 5.1], [-3.0, 4.6], HALF_THIN),
        ]);
        for i in 0..14 {
            let x = i as f32 * 0.2;
            lines.push(body([x, 5.0], [x + 0.5, 5.0 + (x * 2.0).sin() * 0.05], 0.2));
            lines.extend([-0.2, 0.2].map(|y| body([x, 5.0], [x - 0.8, 5.0 + y], 0.09)));
        }
        for i in 0..260 {
            let (t, much) = (i as f32 * 0.618, 3.0 * (1.0 - (i as f32 / 130.0 - 1.0).abs()));
            let at = [t % 12.0 - 6.0, 8.0 + (t * 7.3).sin() * 0.35, 0.0];
            let d = if i % 3 == 0 { [-1.0, 0.05] } else { [0.99, 0.1] };
            lines.push(feet::print_at(at, d, [-0.03, 0.11], much, now, Others));
        }
        lines.extend((0..16).map(|i| foot(i, 14.0, (i as f32 * 0.68 - 6.0) * 0.6, 0.01, false)));
        for i in 0..28 {
            let (x, y) = (i as f32 * 0.16 - 1.0, 17.0 + (i as f32 * 0.3).sin() * 0.1);
            let on = |l: Line| Line { z: [high(l.a[0] * 0.6), high(l.b[0] * 0.6)], ..l };
            lines.push(on(body([x, y], [x + 0.5, y], 0.2)));
            lines.extend([-0.22, 0.25].map(|by| on(body([x, y], [x - 0.8, y + by], 0.09))));
            lines.extend([-0.35, 0.3].map(|by| on(body([x + 0.5, y], [x + 0.1, y + by], HALF_THIN))));
        }
        for y in [-0.7, 0.8] {
            lines.push(Line { a: [3.0 + y, -6.0], b: [3.4 + y, 6.0], at: now, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] });
        }
        for (name, pressed) in [("pressed", true), ("gone", false)] {
            let mut s = Sheet::new([0.0; 2], NEAR_SIDE, 0.0, stays(), now);
            s.draw_all(lines.iter().map(|l| Line { pressed: l.pressed && pressed, ..*l }), &[]);
            let all: Vec<u8> = s.fine.iter().flat_map(|c| c.to_le_bytes()).collect();
            std::fs::write(format!("{dir}/{name}.565"), all).unwrap();
            let words: Vec<String> = tile_words(s.from, 0.0).iter().map(u32::to_string).collect();
            std::fs::write(format!("{dir}/prints.txt"), words.join(" ")).unwrap();
        }
    }

    /// For a look at what a helicopter leaves on a road and beside it, on tracks that were there: two lanes
    /// many drove, one car's own tracks, one across them and people's prints. The road rises, so the helicopter
    /// knows its height only about.
    #[test]
    #[ignore = "writes pictures"]
    fn wind_on_a_road_to_look_at() {
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        let (now, stays) = (1_000_000, Stays([60_000; 3]));
        let mut lines = Vec::new();
        let rise = |l: Line| Line { z: [high(l.a[0] * 0.06), high(l.b[0] * 0.06)], ..l };
        let mut car = |from: [f32; 2], turn: f32, long: f32, n: u64| {
            let way = move |s: f32| ([from[0] + turn.cos() * s, from[1] + turn.sin() * s], turn);
            lines.extend(drive(&way, long, 9.0, 500 * n, Others, stays)[1].iter().map(|l| rise(Line { at: now - 9000, half: HALF, ..*l })));
        };
        for n in 0..6 {
            car([-30.0, 3.0 + n as f32 * 0.03], 0.0, 60.0, n + 1);
        }
        car([-30.0, -2.0], 0.1, 60.0, 10);
        car([-4.0, -20.0], 1.4, 40.0, 11);
        lines.extend((0..30).map(|i| {
            let side = if i % 2 == 0 { 0.1 } else { -0.1 };
            rise(Line { at: now - 9000, ..feet::print_at([i as f32 * 0.7 - 10.0, -6.0 + side, 0.0], [1.0, side], [-0.03, 0.11], 0.0, now, Others) })
        }));
        for (name, high, till) in [("before", 0.0, 0), ("low", 0.4, 6000), ("four", 4.0, 6000), ("short", 4.0, 500), ("by", 4.0, 6000)] {
            let mut store = Store::default();
            for t in (0..till).step_by(25) {
                let mid = if name == "by" { [t as f32 * 0.005 - 15.0, 0.0] } else { [0.0; 2] };
                store.blow(&wind::Gust { by: 0, mid, z: 0.8, wind: wind::strength(1.0, high, 12.0), passed: 0.025, now: now - till + t }, 60_000);
            }
            let mut s = Sheet::new([0.0; 2], NEAR_SIDE, 0.0, stays, now);
            s.draw_all(lines.iter().copied(), &store.swept.values().cloned().collect::<Vec<_>>());
            std::fs::write(format!("{dir}/{name}.565"), s.fine.iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
            let words: Vec<String> = tile_words(s.from, 0.0).iter().map(u32::to_string).collect();
            std::fs::write(format!("{dir}/{name}.txt"), format!("{} {} {}\n{}", s.from[0], s.from[1], s.span(), words.join(" "))).unwrap();
        }
    }

    /// How long it takes to hand over the small picture with 20 cars that drive (without the
    /// game's part) and to draw a part of it anew, with many lines.
    #[test]
    #[ignore = "tells times"]
    fn time_of_the_pictures() {
        let mut store = Store::default();
        for i in 0..30_000 {
            let t = i as f32 * 0.77;
            let p = [t.sin() * 58.0, (t * 1.3).cos() * 58.0];
            store.add(Line { a: p, b: [p[0] + 2.5, p[1] + 1.5], at: 1000, half: HALF, z: [high(1.0); 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] });
        }
        for (name, side, fade) in [("near", NEAR_SIDE, 0.0), ("far", 6144, FADE)] {
            let mut s = Sheet::new([0.0; 2], side, fade, 15_000, 2000);
            let found = store.around(s.from, s.span());
            let t = Instant::now();
            s.draw_all(found.lines.iter().copied(), &[]);
            let whole = t.elapsed().as_micros();
            let t = Instant::now();
            (0..32).for_each(|_| {
                s.due = 0;
                s.dues.fill(0);
                s.refresh(|from, span| store.around(from, span));
            });
            let part = t.elapsed().as_micros() / 32;
            let t = Instant::now();
            s.move_to([6.2, 3.0], &found);
            let moved = t.elapsed().as_micros();
            let t = Instant::now();
            for i in 0..1000 {
                s.draw(&Line { a: [i as f32 * 0.05 - 25.0, 0.0], b: [i as f32 * 0.05 - 24.6, 0.0], at: 3000 + i * 65, half: HALF, z: [high(4.0); 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] });
            }
            println!("{name}: whole {whole} us, a part anew {part} us, moved {moved} us, a wheel's step {} ns", t.elapsed().as_nanos() / 1000);
            if fade == 0.0 {
                let t = Instant::now();
                let mut n = 0;
                (0..100).for_each(|_| {
                    let mut was = Vec::new();
                    coats::tests::some_cars(&mut s.packed, s.from, &mut was);
                    s.put(&was);
                    n = was.len();
                    s.take_out(was);
                });
                println!("20 cars in and out, {n} blocks: {} us", t.elapsed().as_micros() / 100);
                let (row, t) = (side / 4, Instant::now());
                (0..row * row).for_each(|i| _ = s.spread(i % row, i / row, false));
                println!("all blocks point by point: {} us", t.elapsed().as_micros());
            }
        }
    }

    #[test]
    #[ignore = "tells times"]
    fn time_of_the_wind() {
        let (mut s, mut store) = (Sheet::new([0.0, 0.0], NEAR_SIDE, 0.0, 15_000, 1000), Store::default());
        for name in ["hover", "fly"] {
            let mut all: Vec<[u128; 3]> = Vec::new();
            for i in 0..400u64 {
                s.now = 1000 + i * 25;
                let g = wind::Gust { by: 0, mid: [if name == "fly" { i as f32 * 0.1 - 20.0 } else { 0.0 }, 0.0], z: 0.0, wind: 1.0, passed: 0.025, now: s.now };
                let t = Instant::now();
                let swept = store.blow(&g, stay(Nobody));
                let blown = t.elapsed().as_micros();
                swept.iter().for_each(|w| _ = s.sweep(w, true));
                let drawn = t.elapsed().as_micros() - blown;
                drop(swept);
                let t = Instant::now();
                s.due = 0;
                s.dues.fill(0);
                s.refresh(|from, span| store.around(from, span));
                all.push([blown, drawn, t.elapsed().as_micros()]);
            }
            all.sort_by_key(|a| a[0] + a[1]);
            println!("{name}: the wind and its drawing, middle {:?} us, slowest {:?} us; a part anew {} us", all[200], all[395], all.iter().map(|a| a[2]).sum::<u128>() / 400);
        }
    }
}
