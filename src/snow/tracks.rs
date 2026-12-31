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
use super::rubber::Snow;
use super::{AREA_FROM, CAM_AT, RVA_CITY_AREA, RVA_GROUNDTEX, RVA_SNOWREND, RVA_WHITETEX, rd, wr, wr_const};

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
#[path = "bodies.rs"]
mod bodies;
#[path = "worn.rs"]
mod worn;
#[path = "layer.rs"]
mod layer;
#[path = "roads.rs"]
mod roads;
#[path = "streets.rs"]
mod streets;
#[path = "ruts.rs"]
mod ruts;
#[path = "afar.rs"]
mod afar;
#[path = "paths.rs"]
mod paths;
#[path = "blasts.rs"]
mod blasts;
use coats::Bared;
use soles::{Print, Said, Sole};
pub(super) use wet::Ground;
pub(crate) use wet::{Passed, frame as dry_him};
use wind::Swept;
use worn::{Life, Went};

/// See [`marks::ANEW`].
pub(super) fn stands_anew(slept: bool) {
    // That first: whoever finds the other one changed goes by it.
    if slept {
        marks::SLEPT.fetch_add(1, Ordering::Release);
    }
    marks::ANEW.fetch_add(1, Ordering::Release);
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
pub(super) const STEP: f32 = 0.1171875;
/// For each length in the menu (low, normal, high, ultra): how many points the large
/// picture has on its side (240, 360, 480 and 720 m), and how often it is handed over at
/// most (ms).
const LENGTHS: [(usize, u64); 4] = [(2048, 220), (3072, 220), (4096, 280), (6144, 400)];
/// The small picture's points on its side (120 m), how far the camera may be from its
/// middle (m), and how often it is handed over at most (ms). It is used in full up to
/// NEAR_FULL m from the camera and not at all from NEAR_END on.
pub(super) const NEAR_SIDE: usize = 1024;
const NEAR_SPAN: f32 = NEAR_SIDE as f32 * STEP;
const NEAR_LOOSE: f32 = 6.0;
/// The middle of the next one is as far ahead of a camera on the move as it goes in so long (s): one that comes late still has the ground up to NEAR_END then. But no
/// farther than so many m to the east or west, to the north, and to the south: else what is written at its edges would lie where it is used behind the camera, the words
/// of prints in its last rows sooner than the vehicles' records and tiles and the water in the first ones. (It moves on by whole pieces, so it may be half of one, 1.9 m, farther.)
/// These rows take up its last 15 m, so it always lies by the last of these (m) farther south than that.
const NEAR_AHEAD: f32 = 0.4;
const NEAR_FARTHEST: [f32; 3] = [7.5, 4.25, 5.0];
const NEAR_DOWN: f32 = 5.5;
fn near_ahead([east, north]: [f32; 2]) -> [f32; 2] {
    let [aside, up, down] = NEAR_FARTHEST;
    [east.clamp(-aside, aside), north.clamp(-down, up) - NEAR_DOWN]
}
const EVERY: u128 = 14;
/// The same while all that moves is farther than CALM m from his eyes, or for a print, which is still under
/// its foot (ms).
const EVERY_CALM: u128 = 33;
const CALM: f32 = 25.0;
/// The same while it is where the picture is not used or as far below him, and for tracks that grow old (ms).
const EVERY_OUT: u128 = 100;
const NEAR_FULL: f32 = 30.0;
const NEAR_END: f32 = 44.0;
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
/// menu, and how long all stays in it (ms), then the same while snow falls.
const RADII: [f32; 4] = [25.0, 50.0, 75.0, 100.0];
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
const LITTLE: f32 = 20.0;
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
    /// How long others' tracks stay out of it as old ones after that ([`worn`]; 0: they do not).
    worn: u64,
}

impl Default for Bubble {
    fn default() -> Bubble {
        Bubble { cam: [0.0; 2], far: 0.0, out: STAYS[0].into(), stays: FOR_GOOD.into(), worn: 0 }
    }
}

impl Bubble {
    /// As the menu has it. Nothing goes sooner in it than out of it.
    fn chosen(to: &Choices, cam: [f32; 2], out: Stays) -> Bubble {
        let worn = if to.snowing { out.of(Whose::Others) } else { worn::WORN_STAYS };
        let Some(all) = to.around else { return Bubble { out, worn, ..Bubble::default() } };
        let ([far, stay], times) = (all[usize::from(to.snowing)], if to.snowing { STAYS_IN_SNOWING } else { STAYS_IN });
        let stay = *times.get(usize::from(stay)).unwrap_or(&FOR_GOOD);
        Bubble { cam, far: *RADII.get(usize::from(far)).unwrap_or(&RADII[1]), out, stays: Stays(out.0.map(|o| o.max(stay))), worn }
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
        if l.at != 0 && l.is_rolled() {
            let (mut l, life) = (l, self.life(l.whose));
            l.go_by(&life, self, &life, now);
            return l;
        }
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
/// Before that, from such a part of it on, snow comes to lie where the ground is bare: from the air the streets that traffic wore down
/// would end in a line. It is as good as none at first (the first cover), and in the end all of it. (Where our pass draws they go on: see [`afar`].)
const FADE_BARE: f32 = 0.22;
const AS_BARE: f32 = 0.37;
/// How the snow pass takes the cover, with the look it is given (LEVEL there): on a road
/// there is no snow under about EDGE, all of it from 0.5 on, and between them it is thin,
/// with the pass' own grain in it. What leans, as a lawn's rough ground, needs more.
const EDGE: f32 = 0.39;
const WHOLE: f32 = 0.5;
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
/// A wheel is on pressed snow from the first of these on, and on nothing else from the second: that goes over within some cm at a track's edge.
const PRESSED: [f32; 2] = [0.35, 0.65];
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
const THINS_SLUSH: [f32; 2] = [0.2, 0.5];
/// Snow with less of its cover than this (of 1) is thin for the pass.
const THIN_THERE: f32 = 0.5;
fn thinned(press: u8, by: [f32; 2]) -> u8 {
    let deep = ((f32::from(255 - press) / 255.0 - by[0]) / (by[1] - by[0])).clamp(0.0, 1.0);
    255 - (f32::from(255 - THINNEST) * deep) as u8
}
/// The cover of a point and how it is pressed, as both are seen, where the wind left so much of the snow and so many of 15 parts of it are slush.
fn as_seen(cover: u8, press: u8, blown: u8, slush: u8) -> (u8, u8) {
    let level = levelled(blown);
    let cover = if level == 255 { cover.min(thinned(press, THINS)) } else { cover };
    if slush == 0 || press == 255 {
        return (cover, press.max(level));
    }
    let soft = |t: f32| t.clamp(0.0, 1.0).powi(2) * (3.0 - 2.0 * t.clamp(0.0, 1.0));
    let slush = f32::from(slush) / 15.0;
    let thin = f32::from(255 - thinned(press, THINS_SLUSH)) * soft((slush - THIN_IN_SLUSH[0]) / (THIN_IN_SLUSH[1] - THIN_IN_SLUSH[0]));
    let deep = f32::from(255 - press.max(level)) / 255.0 * (1.0 - soft(slush / FADES_IN_SLUSH));
    (cover.min(255 - thin as u8), if deep < SEEN { 255 } else { 255 - (deep * 255.0) as u8 })
}
/// The large picture has no room for how the snow is pressed: a line only one vehicle rolled has this
/// much of it (of 255), and so much is all of the snow for the pass, pressed down.
const ONCE: u8 = 128;
/// The snow beside what traffic bared is dirty, in so many steps. The points of the small picture say that by their blue, all but a block's first,
/// whose blue is a car's number: it is as much less than 15 as the snow has steps. From the second of these on it is slush and takes no print, as
/// wheels and feet go through to the ground.
const DIRTS: u8 = 15;
const SLUSH: u8 = 2;
/// How much of slush a point is, beside how dirty it is: the upper half of the same byte. Where a wheel gets into it from snow that is clean its track is no
/// dent with an edge there: that gets shallower up to the first of these parts, and between the others the track gets thin instead.
const ALL_SLUSH: u8 = 0xF0;
const FADES_IN_SLUSH: f32 = 0.6;
const THIN_IN_SLUSH: [f32; 2] = [0.25, 0.75];
/// On a street that traffic wears so much less of the snow lies loose where it is only dirty, and where all of it is slush (of 1).
const ON_A_STREET: [f32; 2] = [0.5, 0.85];
fn slush(much: f32) -> u8 {
    (much.clamp(0.0, 1.0) * 15.0).round() as u8 * 16
}
/// Soot is dry: what an explosion threw on the snow is slush only from the first of these steps on, bit by bit up to the second. With fewer the snow takes prints as
/// clean snow does, and with more what is trodden is as dark as all about it.
const SOOT_DEEP: [f32; 2] = [6.0, 12.0];
/// The large picture has no room for it but in the cover: that is the first of these for the first step and by the second less for each one more, so
/// it is even, and what anything else leaves so much of is odd ([`less`]). The steps there are how dark snow looks with its dirt, and with less than all of
/// it there ([`ruts::from_far`]); and these are the covers the pass gets for them (see [`afar`]).
const DIRTY: u8 = 254;
const DIRTIER: u8 = 4;
const DIRT_AFAR: [u8; 8] = [181, 173, 165, 107, 99, 90, 82, 74];
const DIRTIEST: u8 = DIRTY - (DIRT_AFAR.len() as u8 - 1) * DIRTIER;
fn dirty(steps: u8) -> u8 {
    if steps == 0 { 255 } else { DIRTY - (steps - 1) * DIRTIER }
}
fn how_dirty(cover: u8) -> Option<usize> {
    (cover % 2 == 0 && cover >= DIRTIEST).then(|| usize::from((DIRTY - cover) / DIRTIER))
}
/// Thin snow is seldom as dark there as one of the picture's reds, which are far apart for covers like these: every second point, as on a chessboard, has so much more of it
/// and the others as much less, a quarter from the one red to the next. Of a block with other snow, too, where all that is thin has the one red, that is every second block.
const THIN_AFAR: std::ops::RangeInclusive<u8> = 48..=66;
const BETWEEN: u8 = 2;
fn dither(points: &mut [u8; 16], is_second: bool) {
    let (all, n) = points.iter().filter(|p| THIN_AFAR.contains(p)).fold((0, 0), |(all, n), p| (all + u16::from(*p), n + 1));
    if n == 0 {
        return;
    }
    let mean = (n < 16).then(|| ((all + n / 2) / n) as u8);
    for (i, p) in points.iter_mut().enumerate().filter(|(_, p)| THIN_AFAR.contains(p)) {
        let (cover, more) = mean.map_or((*p, (i + i / 4) % 2 == 0), |mean| (mean, is_second));
        *p = if more { cover + BETWEEN } else { cover - BETWEEN };
    }
}
/// Below a roof the ground is bare and dry. The pass knows it by a cover of nothing at all, and by less than this that it is dry in part: so what is bare elsewhere
/// has this much of it in both pictures, which is the second step of their red.
const NOT_DRY: u8 = 13;
/// The first of the bits of [`Sheet::dry`] that say where snow is thin or slush ([`ruts::from_far`]).
const THIN_FAR: usize = 16;
/// The cover of a point with so much after something that leaves so much of the snow, which is no dirt.
fn less(had: u8, left: u8) -> u8 {
    if left < had { left | u8::from(left >= DIRTIEST) } else { had }
}
/// In the large picture a track has the cover that goes with its depth: from each of these depths on, so much of what one
/// vehicle takes. By that the pass makes it as wide and as dark there as it is near the camera, an old one, a broad one and a
/// lane too, or it would come up as the camera comes near.
const AFAR: [[f32; 2]; 6] = [[0.3, 0.56], [0.36, 0.82], [0.41, 1.0], [0.75, 1.0], [0.86, 0.8], [1.0, 0.706]];
static AFAR_OF: LazyLock<[u8; 256]> = LazyLock::new(|| {
    std::array::from_fn(|press| {
        let deep = 1.0 - press as f32 / 255.0;
        let Some([a, b]) = AFAR.array_windows().rfind(|[a, _]| deep >= a[0]) else { return 255 };
        255 - ((a[1] + (deep - a[0]) / (b[0] - a[0]) * (b[1] - a[1])).min(1.0) * 255.0) as u8
    })
});
/// The cover of a point in the large picture, by how the snow is pressed there, the first pass over it, and its cover; `thin`: whether that is thin snow of a street,
/// or slush where all of it is there ([`ruts::from_far`]). In slush a track is thin snow, as near by, and it takes some of what is thin.
fn afar(press: u8, first: u16, cover: u8, thin: bool) -> u8 {
    let of = |all: u8, part: u8| (u16::from(all) * u16::from(part) / 255) as u8;
    let (dirt, cover, press, thin) = match how_dirty(cover) {
        None if thin && cover % 2 == 1 => (255, cover.min(thinned(press, THINS_SLUSH)), press, true),
        None => (255, cover, press, thin),
        Some(d) if !thin => (DIRT_AFAR[d], 255, press, false),
        Some(d) => match thinned(press, THINS_SLUSH) {
            thin if f32::from(thin) < THIN_THERE * 255.0 => (DIRT_AFAR[d], thin, 255, true),
            _ => (DIRT_AFAR[d], 255, 255, false),
        },
    };
    // The game's own shader goes by the cover alone and would show all of the snow with [`ONCE`]: there it is thin snow.
    if super::plain() {
        return cover.min(THINNEST + of(255 - THINNEST, of_red(first >> 11)));
    }
    // Of pressed snow all is there with [`ONCE`]: so where some is missing it is that part of it. The same goes for thin snow.
    let left = if cover < 255 && (press < 255 || thin) { of(ONCE, cover) } else { cover };
    left.min(ONCE + of(255 - ONCE, AFAR_OF[usize::from(press)])).min(dirt)
}

/// As a track fills up at last it is said to be shallower there: this part of what it is, by how much of its depth is left.
fn fades_afar(left: f32) -> f32 {
    0.7 + 0.3 * ((left - 0.42) / 0.18).clamp(0.0, 1.0)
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
/// The same for what has two wheels, and the least of what the points show by how far they are pressed. And
/// the most.
const HALF_THIN: f32 = 0.075;
const HALF_WIDE: f32 = 0.42;
/// A tyre that is round in section, a bicycle's or a motorcycle's, leaves a groove, and that may be much narrower than
/// the points are apart. So what they are pressed says nothing of it, but is too little to be seen: the pass makes the
/// groove from how far beside the tyre's middle a place is. Its points say that as those of other tyres ([`TREAD`]) in
/// turns, but finer. One says which way the wheel rolled, in GROOVE_TURN steps of a turn, and by its red, from the 24th to
/// the 30th, how much of the groove is not filled up yet. The next one how far beside its middle it is, and which of these
/// half widths (m) the tyre has: that is a number from 0 on, the tens of it as a place no other tyre has
/// ([`Groove::place`]), the ones as the red below the 31st. For each of the first three widths there are so many steps, so
/// long (m), and for each of the others the second. (The pass has all these numbers too.)
const GROOVES: [f32; 6] = [0.0195, 0.0263, 0.0369, 0.0515, 0.0699, 0.0923];
const GROOVE_TURN: f64 = 960.0;
const GROOVE_PARTS: [(u32, f64); 2] = [(120, 0.003_3), (80, 0.006_6)];
const GROOVE_LEFT: u32 = 7;
/// So far (m) beside the edge of the tyre its points say so: as far as the points of a cell are apart from corner to corner, as
/// where two wheels part one of its four alone says it of each. No farther from its middle than this.
const GROOVE_ASIDE: f32 = 0.169;
const GROOVE_MOST: f32 = 0.261;
/// Where others pressed the snow, but no more than this red says, it is seen: that is beyond the edges of their tracks.
const GROOVE_OVER: u16 = 23;
/// Of two in the same place the one less filled up is told: a step of that is as much as so many m farther off.
const GROOVE_FILLS: f32 = 0.01;
/// A point that knows of no groove; and of one, the parts of a m and the bits its distance has ([`Groove::at`]).
const NO_GROOVE: u32 = u32::MAX;
const GROOVE_FAR: f32 = 3100.0;
fn groove_far(of: u32) -> u32 {
    of >> 21 & 0x3FF
}
/// How dark a groove is all across, as a part of one that is as dark as in its middle and half as wide (the pass': all of
/// it less the eighth power of how far it is to the edge).
const SECTION: f32 = 16.0 / 9.0;
/// What is half as wide as this (m), whatever has such wheels, takes none of the snow, however many go there: at the
/// points' distance that would be a wide bare strip. With two wheels, all up to the second of these leave a groove.
const SLIM: f32 = 0.04;
const ROUND_MOST: f32 = 0.11;
/// In a line's pass, that it is of something with two wheels ([`ROUND_MOST`]).
const SINGLE: u64 = 1 << 15;
/// The large picture has only a shade of it: how much of the light it takes, as the points it lies between have parts of it by how
/// near they are. Beside other tracks there is no telling it from those, and it has one of these reds, by how much it takes.
const SHADES: [(f32, u16); 3] = [(0.66, 19), (0.38, 20), (0.12, 21)];
/// Half a wheel's width (m), by what the game has for its width, and how many its vehicle has.
fn half_of(width: Option<f32>, wheels: u32) -> f32 {
    match width.filter(|v| (0.02..1.0).contains(v)).map(|v| v * 0.5) {
        Some(half) if wheels == 2 || half < SLIM => half.min(HALF_WIDE),
        Some(half) => half.clamp(HALF_THIN, HALF_WIDE),
        None => if wheels == 2 { HALF_THIN } else { HALF },
    }
}
/// New snow comes sooner here and later there by so much, by a pattern of the ground.
const COVERED_BY: f32 = 0.12;
/// What wheels bared is covered again all over at a time, not from its sides: from this much cover to this in its last half;
/// from the last of these on it is all of the snow at once. So what two of them bared is pressed snow again here and there,
/// then all over and as wide as it was, before that fills up. From its sides, the hollow would come back later.
const COVERED_AGAIN: [f32; 3] = [0.22, 0.68, 0.42];
/// A wheel that spins does not dig down to the bare ground: a thin layer of snow stays in its hollow. This part of the
/// snow is gone there, the first as it rolls on and the second where it stood and spun for long, more or less by the third
/// with the pattern of the ground. Where it begins and ends that comes bit by bit ([`DIG_EASES`]), sooner or later by so
/// much with a pattern of lumps ([`lump_at`]), which make the hollow's sides uneven, too (by this part of its half
/// width). New snow has covered it again before the hollow is full, a little sooner here than there.
const GONE: [f32; 3] = [0.67, 0.8, 0.12];
const LUMPY: f32 = 0.35;
const UNEVEN: f32 = 0.12;
const DUG_AGAIN: f32 = 1.5;
/// The small picture's points say it where the snow is pressed, in place of how a tyre lay (less than any tyre has there,
/// so what is dug stays that whoever rolls over it): 16 for nothing down to 0 for all of it is gone. The pass has its
/// sides from the hollow: it ends at its foot. So this goes that much farther than half the wheel's width, and then to
/// nothing over so much (m).
const DUG: u32 = 16;
const DUG_ASIDE: [f32; 2] = [0.02, 0.12];
/// A picture in blocks has no room for it: there it is thin snow for the pass, from this much cover down by this much.
const THIN: [f32; 2] = [0.58, 0.25];
/// (The pass takes the cover of such a one this many times, see [`ONCE`].)
const ONCE_TIMES: f32 = 2.1;
/// What the first number of a line's `tread` says where no wheel rolled and nobody lies, and where a wheel dug an odd one is:
/// the ground a vehicle kept the snow off, hard or soft, and where something scraped over the snow, as a body on its side or
/// a tyre that slid. That one has in the second number which way it went (in 65536ths of a turn from the east on).
const STOOD: [u16; 2] = [2, 4];
const SCRAPED: u16 = 6;
/// The same with a rough edge, for what an explosion leaves: all of what one like a grenade's or a larger one does ([`blasts`]), and one of the spots of
/// a flash, smoke or a flare, with softer sides and a little soot.
const BLAST: u16 = 8;
const SPOT: u16 = 10;
/// Below a vehicle that stood there as the snow came there is a shallow hollow with a thin layer, which drifted in: from the
/// outline on it gets deeper over so many m, by the lumps of the ground sooner here than there, and over so much more at its
/// open ends. In its middle it is so deep (of 1), and so much of the snow is missing (of 1), more or less by those with the
/// pattern of the ground and from point to point: on a road, and on what is soft, where the blades hold more of it.
const DRIFTS: [f32; 2] = [0.45, 1.05];
const DRIFTS_ENDS: f32 = 0.55;
struct Below {
    deep: f32,
    missing: f32,
    by: [f32; 2],
}
const BELOW: [Below; 2] = [Below { deep: 0.75, missing: 0.72, by: [0.1, 0.12] }, Below { deep: 0.6, missing: 0.45, by: [0.15, 0.15] }];
/// What scrapes over the snow presses it down so far at most (of 1), and takes up to so much of it in streaks along its way,
/// about so wide (m); over so many m from its sides on it does so more and more.
const SCRAPES: [f32; 2] = [0.62, 0.4];
const STREAKS: f32 = 0.16;
const SCRAPED_SOFT: f32 = 0.4;
/// What a fire bared has a rough edge, and so have the spots of a small explosion ([`SPOT`]): this part of its half width in or out, by a
/// pattern of the ground, and a rise over this many m, so that thin snow is left there. For such a spot that is the next one, and it has soot, too: so many
/// steps of it at the most ([`DIRTS`]), and none so far (m) from the edge.
const ROUGH: f32 = 0.6;
const SOFTER: f32 = 0.8;
const SOFTEST: f32 = 2.0;
const SOOT: f32 = 5.0;
const SOOT_ASIDE: f32 = 0.45;
const GRAIN: usize = 256;
/// The most lines kept, and squares of ground the wind blew on (10 KB each).
const LINES: usize = 300_000;
const SQUARES: usize = 3000;
/// A line kept is at most this long (m); a wheel's line ends sooner where its way was more than CHORD m beside it.
/// (By how much it bends it would be up to 4 cm beside a wide bend, and seen to be where a piece of the picture is
/// drawn anew next to one that has the way as it was rolled.)
const LONG: f32 = 4.0;
/// The strip a spinning wheel digs ends its line where it turns more than this (radians); its soft edges hide the rest.
const BEND: f32 = 0.04;
const CHORD: f32 = 0.008;
/// A wheel this far on at the next look was put there, not rolled (m). One that is known to be put there with its vehicle
/// stands elsewhere from so far on (m).
const JUMP: f32 = 12.0;
const SET_DOWN: f32 = 1.0;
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
/// One found just now is looked at each time for so long (ms), wherever it is, and as it begins all are: for one that goes shows that
/// by then.
const NEW: u64 = 300;
const SEEN_TO_GO: Duration = Duration::from_millis(100);
/// What was found of them is as it is now for so long.
const JUST: Duration = Duration::from_millis(100);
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
/// A wheel's place in memory is about this far ahead of the car on the screen (s). Lines are drawn on by the time the picture takes to make
/// and a quarter of the time to the next, less this, for that picture only: a track that
/// ends a little behind the wheel is under the car, one ahead of it is seen. That is until the
/// frames have said how much later they are ([`Ends`]).
const LEAD: f32 = -0.01;
/// How far from the camera wheels are followed (m), for each choice in the menu.
const REACHES: [f32; 5] = [100.0, 200.0, 300.0, 500.0, 700.0];
/// But so much farther than the bubble (m), at least: what stands there is known before it comes into it.
const BEFORE_IT: f32 = 40.0;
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
/// narrow there. So that its edge has no step either, the first one kept begins on the other's, and after it
/// one is left out only if it begins there, too, but for so many m.
const ASIDE: f32 = 0.01;
const ON_IT_AGAIN: f32 = 0.003;
const APART: f32 = 1.5;
const LATER: u64 = 32;
const LATER_MOST: u64 = 10_000;
/// What lies this much higher (m) than something else is another road over it. A block of the pictures
/// has one height, so where there is something on both it has one level's alone, whatever is newer: that
/// of the level the camera is on ([`Level`]). If they took turns, all would flicker as cars go by.
const LEVELS: f32 = 2.5;
/// Whoever looks from below a road is at least so much below it with his camera as this is more than the half
/// of the least room there; and who looks from on top of it is less than that much over it (m).
const OVER_LEVEL: f32 = 2.5;
/// Another level is looked for once the camera is so much higher or lower (in [`STEP_UP`]).
const CLIMBS: u16 = 3;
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
/// A load is told of for some time (ms): with no more than this between two of them they are the same one.
const ONE_LOAD: u64 = 15_000;
/// The city's rectangle as the game has it.
pub(super) const AREA: [f32; 4] = [AREA_FROM[0], AREA_FROM[1], 4608.0, 4096.0];
/// The first pictures are made without what traffic wore on the streets if that is not laid out within so long (ms).
const RUTS_WAIT: u64 = 1200;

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
    /// presses the snow, and takes it where another one lies as well. 0: it takes it at once. That is in the lowest
    /// 16 bits, the highest of them for something with two wheels ([`SINGLE`]); over them is when its beginning was rolled, if that is another time ([`Line::times`]).
    pass: u64,
    /// And how far its tyre's pattern had come at both ends (see [`FINE`]). Of what is pressed, whether
    /// somebody lies there (see [`LAIN`]) or which shoe trod there (see [`soles::SOLE`]). Of what is not, how
    /// deep a wheel that spun dug at both ends (see [`deep`]), or what else it is (see [`STOOD`] and [`BLAST`]): 0 at both for what is bare.
    tread: [u16; 2],
}

impl Line {
    /// How far from it anything is changed at most (m).
    fn reach(&self) -> f32 {
        let (side, wide) = if self.pressed || self.pass != 0 {
            (PRESS * 0.5, 1.0)
        } else if self.is_blast() {
            (0.0, blasts::MOST)
        } else if self.half < 0.0 {
            (RISE * if self.is_spot() { SOFTEST } else { SOFTER }, 1.0 + ROUGH)
        } else {
            (RISE * SOFT, if self.is_dug() || self.scraped().is_some() { 1.0 + UNEVEN } else { 1.0 })
        };
        let half = if self.is_rolled() { self.half.max(HALF_THIN) } else { self.half.abs() };
        half * wide + side + (ROUND + 1.0) * STEP
    }

    /// Whether the tyre that rolled it is round in section ([`GROOVES`]).
    fn is_round(&self) -> bool {
        self.is_rolled() && (self.half < HALF_THIN || self.pass & SINGLE != 0)
    }

    /// Whether a wheel dug it as it spun: thin snow is left there.
    fn is_dug(&self) -> bool {
        self.pass == 0 && !self.pressed && self.half > 0.0 && self.tread[0] & 1 == 1
    }

    /// Whether it is the ground a vehicle kept the snow off, and if that is soft.
    fn stood(&self) -> Option<bool> {
        let is = STOOD.iter().position(|s| *s == self.tread[0]).filter(|_| self.pass == 0 && !self.pressed);
        is.map(|i| i == 1)
    }

    /// The way something went that scraped over the snow there (east and north).
    fn scraped(&self) -> Option<[f32; 2]> {
        let turn = f32::from(self.tread[1]) / 65536.0 * std::f32::consts::TAU;
        (self.pass == 0 && !self.pressed && self.tread[0] == SCRAPED).then(|| [turn.cos(), turn.sin()])
    }

    /// Whether it is all that an explosion left ([`BLAST`]), or one of the spots of a small one ([`SPOT`]).
    fn is_blast(&self) -> bool {
        self.half < 0.0 && !self.pressed && self.tread[0] == BLAST
    }

    fn is_spot(&self) -> bool {
        self.half < 0.0 && !self.pressed && self.tread[0] == SPOT
    }

    /// Where something scraped over the snow that way: that is no more than pressed there, and thinner in streaks.
    fn scrape(a: [f32; 2], b: [f32; 2], z: [i16; 2], half: f32, way: [f32; 2], whose: Whose, at: u64) -> Line {
        let turn = (way[1].atan2(way[0]) / std::f32::consts::TAU * 65536.0).round() as i32 as u16;
        Line { a, b, at, half, z, whose, pressed: false, pass: 0, tread: [SCRAPED, turn] }
    }

    /// Whether it is the print of a shoe, or of a paw.
    fn is_sole(&self) -> bool {
        self.pressed && self.tread[0] >= soles::SOLE
    }

    /// Whether it is that of a paw: much smaller than the points of the pictures, so it is only said, near the camera.
    fn is_paw(&self) -> bool {
        self.pressed && self.tread[0] >= soles::PAW
    }

    /// Whether it is that of a hand on a vehicle.
    fn is_hand(&self) -> bool {
        !self.pressed && self.tread[0] & !soles::RIGHT == soles::HAND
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

/// How deep a wheel dug (0 to 1) as its line has it: never 0, which says that it did not.
fn deep(by: f32) -> u16 {
    (by * 65535.0) as u16 | 1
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

/// Of several levels over each other a picture shows the one nearer to who looks.
struct Level {
    /// How high that is, as the lowest bits of [`height_key`] have it. Till it is known the uppermost level counts.
    seen: u16,
    /// For each piece from which height on, and up to which, it is as it is drawn.
    holds: Vec<[u16; 2]>,
}

impl Level {
    /// Nothing there lies over something else.
    const ALL: [u16; 2] = [0, u16::MAX];

    /// How high who looks is, by the height of his camera.
    fn of(camera: f32) -> u16 {
        (height_key(camera - OVER_LEVEL, 0) & 0xFFFF) as u16
    }

    /// How far below the camera of who is so high ([`Self::of`]) what has this height is (m), or 0 where that is not known.
    fn below(seen: u16, key: u64) -> f32 {
        if seen == 0 { 0.0 } else { (f32::from(seen) - (key & 0xFFFF) as f32) * STEP_UP + OVER_LEVEL }
    }

    /// Whether of two levels the upper one counts for a piece, by the middle between them.
    fn is_upper(&mut self, piece: usize, a: u64, b: u64) -> bool {
        let mid = (((a & 0xFFFF) + (b & 0xFFFF)) / 2) as u16;
        let upper = self.seen >= mid;
        if let Some([from, to]) = self.holds.get_mut(piece) {
            if upper { *from = mid.max(*from) } else { *to = mid.min(*to) }
        }
        upper
    }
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

/// What a point has: its cover, how it is pressed, the first line there, how the tyre lay, how shoes
/// pressed it, the groove there, and how dirty it is ([`DIRTS`]). And one with all the snow.
type Point = (u8, u8, u16, u32, u8, u32, u8);
const UNTOUCHED: Point = (255, 255, NO_FIRST, SMOOTH, 255, NO_GROOVE, 0);

/// What a line drawn only to be seen changed: points and blocks' heights.
#[derive(Default)]
struct Noted {
    points: Vec<(usize, Point)>,
    heights: Vec<(usize, u64)>,
    dry: Vec<(usize, u32)>,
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
    /// room for it. They keep it of wheels only, to say it as cover ([`afar`]).
    press: Vec<u8>,
    deep: Vec<u8>,
    /// How a tyre lay there, for that one too: the lowest of what all of them have there ([`Lies::at`]), or
    /// [`SMOOTH`].
    tread: Vec<u32>,
    /// How the groove of a round tyre lies there, for that one too ([`Groove::at`]), or [`NO_GROOVE`]; and for the
    /// others how much of the light its shade leaves (255: all), from the first one on that is drawn.
    groove: Vec<u32>,
    shade: Vec<u8>,
    /// The cover a helicopter's wind left there (255: it did not blow), for that one too.
    blown: Vec<u8>,
    /// How shoes pressed it, apart from all else: near the camera their prints are said in words, and nothing is
    /// to be seen of these dents (`told`: that is being done, see [`soles`]). The lowest bit is not set on a street or a pavement: where the
    /// snow is thin there it says how much of that they left.
    sole: Vec<u8>,
    told: bool,
    /// How thin the snow is on such ground ([`soles::thin`]).
    thin: u32,
    /// How dirty the snow is there ([`DIRTS`]) and how much of slush ([`ALL_SLUSH`]), for that one too, but where the game's own shader draws.
    dirt: Vec<u8>,
    /// The blocks that are not all snow.
    marked: Vec<bool>,
    /// Of the picture near the camera, whatever it has: the blocks that may have other points than when the hooks for wheels were told of them last
    /// ([`super::skids`]).
    others: Vec<bool>,
    /// How high what touched each block lies (see [`height_key`]).
    height: Vec<u64>,
    /// Which of the points of each block are dry, if only in part, as they lie below a roof ([`NOT_DRY`]): a bit for each, row by row from the north. And from the bit
    /// [`THIN_FAR`] on which of them are thin snow of a street, in the large picture.
    dry: Vec<u32>,
    /// The time now, how long tracks stay, and whether it has any.
    now: u64,
    stays: Stays,
    /// Wheels that roll take no snow in it ([`NEVER_BARE`]).
    never_bare: bool,
    /// Till when something may be in it that a wheel dug: the pass looks for that only then ([`DUG_THERE`]).
    dug_till: u64,
    /// The same of a groove ([`GROOVES_THERE`]).
    groove_till: u64,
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
    /// What traffic wore on the streets ([`ruts`]), as it is drawn there.
    ruts: ruts::Drawn,
    level: Level,
    /// Its outer band shows the streets beyond ([`afar`]), but where the game's own shader draws, which knows of none; and what is in the band
    /// and before it, once that is made for where the picture lies.
    banded: bool,
    beyond: Option<afar::Beyond>,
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
    let (i, over, from) = (i.min(side - 1 - i) as f32, side as f32 * fade, side as f32 * FADE_BARE);
    if fade == 0.0 || i >= from {
        return 0;
    }
    let bare = (WHOLE - (WHOLE - AS_BARE) * ((i - over) / (from - over)).max(0.0)) * 255.0;
    let ends = if i < over { (1.0 - i / over).powi(2) * 255.0 } else { 0.0 };
    bare.max(ends) as u8
}

/// How deep the hollow below a vehicle is and how much of the snow is missing there (of 1), so far within its outline and so far
/// beyond the ends of its middle line (m).
fn drifted(within: f32, beyond: f32, on: [i64; 2], soft: bool) -> (f32, f32) {
    let far = DRIFTS[0] + (DRIFTS[1] - DRIFTS[0]) * lump_at(on) + DRIFTS_ENDS * (beyond * 2.0).min(1.0);
    let t = (within / far).clamp(0.0, 1.0);
    let in_it = t * t * (3.0 - 2.0 * t);
    let Below { deep, missing, by } = &BELOW[usize::from(soft)];
    let missing = missing + by[0] * grain_at(on[0] + 37, on[1] + 91) + by[1] * (lump_at([on[0] * 3 + 5, on[1] * 3 + 9]) - 0.5);
    (deep * (in_it * 1.25).min(1.0), missing.clamp(0.0, 1.0) * in_it.powf(1.2))
}

/// The streaks of what scrapes over the snow, 0 to 1: how much more it takes so far beside its middle (m).
fn streak_at(beside: f32) -> f32 {
    let at = beside / STREAKS;
    let (i, f) = (at.floor() as i64, at - at.floor());
    let [a, b] = [i, i + 1].map(|i| lump_at([i * 5 + 11, 3]));
    a + (b - a) * f * f * (3.0 - 2.0 * f)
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
            behind: (l.pass >> 11 & 31) as u32,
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

/// How the groove of a round tyre lies along a line, for its points ([`GROOVES`]).
struct Groove {
    /// Where the line begins (m), which way the wheel rolled (east and north), and that as points have it.
    from: [f64; 2],
    ahead: [f64; 2],
    turn: u32,
    /// Which rows of points tell of it before others: every other one, those between for a wheel that follows the first
    /// one. So where the two part each cell of points knows of both.
    rows: usize,
    /// The number of its vehicle.
    whose: u32,
    /// Which of the widths it has, and how far from its middle points tell of it (m).
    wide: usize,
    reach: f32,
    /// How much of the light it takes from as much ground as is a point's.
    shade: f32,
}

impl Groove {
    /// None if it goes nowhere.
    fn new(l: &Line) -> Option<Groove> {
        let d = [0, 1].map(|i| f64::from(l.b[i]) - f64::from(l.a[i]));
        let long = d[0].hypot(d[1]);
        let back = (l.tread[1].wrapping_sub(l.tread[0]) as i16) < 0;
        let ahead = d.map(|v| if back { -v } else { v } / long);
        let apart = |i: &usize| (GROOVES[*i] - l.half).abs();
        let wide = (0..GROOVES.len()).min_by(|a, b| apart(a).total_cmp(&apart(b))).unwrap_or(0);
        let (parts, part) = GROOVE_PARTS[wide / 3];
        (long > 0.0).then(|| Groove {
            from: l.a.map(f64::from),
            ahead,
            turn: (ahead[1].atan2(ahead[0]) / std::f64::consts::TAU * GROOVE_TURN).round().rem_euclid(GROOVE_TURN) as u32,
            rows: usize::from(l.pass >> 11 & 15 != 0) ^ (l.pass >> 6 & 1) as usize,
            whose: (l.pass >> 6 & 31) as u32,
            wide,
            reach: (GROOVE_ASIDE + l.half).min((parts - 1) as f32 * 0.5 * part as f32),
            shade: SECTION * l.half / STEP,
        })
    }

    /// What a point of the ground (from the map's middle east and north) has of it, so far (m) from the line, if so much
    /// of it is `left` there: its colour in the lowest 16 bits, then its vehicle's number, how far it is, and whether its row
    /// is one for others. The lowest of all is told. `at`: the point in the picture.
    fn at(&self, p: [i64; 2], at: [usize; 2], off: f32, left: f32) -> u32 {
        // It gets less here sooner and there later, so that nothing changes all over at a time.
        let steps = GROOVE_LEFT as f32;
        let level = (left * steps + 0.5 + 0.45 * grain_at(p[0], p[1])).floor().min(steps) as i32;
        if off >= self.reach || level < 1 {
            return NO_GROOVE;
        }
        let less = GROOVE_LEFT - level as u32;
        let p = [0, 1].map(|i| (p[i] as f64 + 0.5) * f64::from(STEP) - self.from[i]);
        let (red, says) = if (at[0] + at[1]) % 2 == 0 {
            (30 - less, self.turn)
        } else {
            let ((parts, part), last) = (GROOVE_PARTS[self.wide / 3], f64::from(GROOVE_PARTS[self.wide / 3].0 - 1));
            let aside = p[1] * self.ahead[0] - p[0] * self.ahead[1];
            let n = (self.wide / 3) as u32 * 3 * GROOVE_PARTS[0].0 + (self.wide % 3) as u32 * parts + (aside / part + last * 0.5).round().clamp(0.0, last) as u32;
            (31 - n % 10, Groove::place(n / 10))
        };
        let colour = red << 11 | (says & 63) << 5 | u32::from(coats::EVEN) + 1 + (says >> 6);
        let far = ((off + GROOVE_FILLS * less as f32) * GROOVE_FAR) as u32;
        u32::from(at[1] % 2 != self.rows) << 31 | far << 21 | self.whose << 16 | colour
    }

    /// The `n`th (0 to 59) of the numbers from 0 to 959 that no point of another tyre has for how far beside its middle it is
    /// ([`Lies::at`]): those of the two least widths where that is farther than such a one presses the snow. 20 at both ends of
    /// the first, and 10 of the second.
    fn place(n: u32) -> u32 {
        let (wide, n, ends) = if n < 40 { (0, n, 20) } else { (1, n - 40, 10) };
        (if n < ends { n } else { PLACES as u32 - 1 - (n - ends) }) * 5 + wide
    }

    /// The same for the large picture, as how much of the light is left (255: all): spread over the points about it, so that as
    /// much is taken wherever it lies between them.
    fn shade(&self, off: f32, left: f32) -> u32 {
        let x = off / STEP;
        let part = if x < 0.5 { 0.75 - x * x } else { (1.5 - x).max(0.0).powi(2) * 0.5 };
        match 255 - ((self.shade * part * left).min(1.0) * 255.0) as u32 {
            255 => NO_GROOVE,
            left => left,
        }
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
        // Whole points, so lines do not shimmer as the picture moves on, and whole blocks, as those of the ground are ([`layer`]).
        let snap = |v: f32| ((v - span * 0.5) / (STEP * 4.0)).round() * STEP * 4.0;
        Sheet {
            from: [snap(mid[0]), snap(mid[1])],
            side,
            fade,
            cover: vec![255; side * side],
            first: vec![NO_FIRST; side * side],
            packed: vec![WHITE; blocks * blocks],
            fine: vec![u16::MAX; if fade == 0.0 { side * side } else { 0 }],
            press: vec![255; if fade == 0.0 { side * side } else { 0 }],
            deep: vec![255; if fade == 0.0 { 0 } else { side * side }],
            tread: vec![SMOOTH; if fade == 0.0 { side * side } else { 0 }],
            groove: vec![NO_GROOVE; if fade == 0.0 { side * side } else { 0 }],
            shade: Vec::new(),
            blown: vec![255; if fade == 0.0 { side * side } else { 0 }],
            sole: vec![255; if fade == 0.0 { side * side } else { 0 }],
            dirt: vec![0; if fade == 0.0 && !super::plain() { side * side } else { 0 }],
            told: false,
            thin: thin_at(mid),
            marked: vec![false; blocks * blocks],
            others: vec![true; if fade == 0.0 { blocks * blocks } else { 0 }],
            height: vec![0; blocks * blocks],
            dry: vec![0; blocks * blocks],
            now,
            stays: stays.into(),
            never_bare: NEVER_BARE.load(Ordering::Relaxed),
            dug_till: 0,
            groove_till: 0,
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
            ruts: ruts::Drawn::default(),
            level: Level { seen: u16::MAX, holds: vec![Level::ALL; (parts(fade) * PIECES).pow(2)] },
            banded: fade > 0.0 && !super::plain(),
            beyond: None,
            took: 0,
        }
    }

    /// Who looks is so high now ([`Level::of`]; 0: not known): the pieces that have another level then are drawn anew.
    fn see(&mut self, high: u16) {
        if high == 0 || high.abs_diff(self.level.seen) < CLIMBS {
            return;
        }
        self.level.seen = high;
        let others = |[from, to]: [u16; 2]| high < from || high >= to && to != u16::MAX;
        for at in (0..self.level.holds.len()).filter(|&i| others(self.level.holds[i])).collect::<Vec<_>>() {
            (self.dues[at], self.looks[at]) = (0, 0);
            (self.due, self.hurry) = (self.due.min(self.now), parts(self.fade).pow(2));
        }
    }

    /// Where something is to be drawn in a block that has something on another level: whether it takes its place, or is left out.
    fn on_another(&mut self, block: usize, key: u64) -> Option<bool> {
        let had = self.height[block];
        let over = lies_over(key, had);
        if !over && !lies_over(had, key) {
            return None;
        }
        let ((size, across), row) = (self.piece(), self.side / 4);
        Some(self.level.is_upper(block / row * 4 / size * across + block % row * 4 / size, had, key) == over)
    }

    fn span(&self) -> f32 {
        self.side as f32 * STEP
    }

    fn mid(&self) -> [f32; 2] {
        [self.from[0] + self.span() * 0.5, self.from[1] + self.span() * 0.5]
    }

    /// What the snow is like about a place: the worst of its nine nearest points. (The picture says nothing of a level that it does not show.)
    fn snow_at(&self, p: [f32; 3]) -> Snow {
        const ALL: u8 = 200;
        let [x, y] = [(p[0] - self.from[0]) / STEP, (self.from[1] + self.span() - p[1]) / STEP];
        let last = self.side as f32 - 1.0;
        if !(1.0..last).contains(&x) || !(1.0..last).contains(&y) || self.press.is_empty() || self.tread.is_empty() {
            return Snow::Unknown;
        }
        let (x, y) = (x as usize, y as usize);
        let (own, had) = (height_key(p[2], 0), self.height[y / 4 * (self.side / 4) + x / 4]);
        if lies_over(own, had) || lies_over(had, own) {
            return Snow::Unknown;
        }
        let about = || (y - 1..=y + 1).flat_map(|y| (x - 1..=x + 1).map(move |x| y * self.side + x));
        if about().any(|i| self.cover[i] < ALL || self.tread[i] < DUG) {
            Snow::Thin
        } else if about().any(|i| self.press[i] < ALL || groove_far(self.groove[i]) < 256) {
            Snow::Pressed
        } else {
            Snow::Whole
        }
    }

    /// How much of the snow is gone at a point (of 255): where it is bare, thin or dug out, and not where it is only pressed.
    fn gone_there(&self, i: usize) -> u8 {
        if self.cover[i] == 255 && self.tread.get(i).is_none_or(|t| *t >= DUG) {
            return 0;
        }
        let thin = (WHOLE - f32::from(self.cover[i]) / 255.0) / (WHOLE - EDGE);
        let dug = self.tread.get(i).map_or(0, |&t| DUG.saturating_sub(t)) as f32 / DUG as f32;
        (thin.max(dug).clamp(0.0, 1.0) * 255.0) as u8
    }

    /// How much less of the snow lies loose at a point than where nobody drove (of 255): none of what is gone, and on a street that traffic wears only a
    /// part of the rest, the less the more of it is slush.
    fn less_there(&self, i: usize) -> u8 {
        255 - ((1.0 - self.packed_there(i)) * f32::from(255 - self.gone_there(i))) as u8
    }

    /// How much of the snow at a point traffic packed, on a street that it wears (of 1).
    fn packed_there(&self, i: usize) -> f32 {
        let is = self.dirt.get(i).copied().unwrap_or(0);
        if is == 0 { 0.0 } else { ON_A_STREET[0] + (ON_A_STREET[1] - ON_A_STREET[0]) * f32::from(is >> 4) / 15.0 }
    }

    /// How pressed what is left of the snow is at a point (of 255): all of it in a track of wheels or feet, from its edge on, and on a street that traffic wears.
    fn pressed_there(&self, i: usize) -> u8 {
        let deep = self.press.get(i).map_or(0.0, |p| f32::from(255 - p) / 255.0);
        (((deep - PRESSED[0]) / (PRESSED[1] - PRESSED[0])).clamp(self.packed_there(i), 1.0) * 255.0) as u8
    }

    /// What the hooks for wheels are told of a point: how much of the snow is gone, how much less lies loose, and how pressed the rest is.
    fn told_there(&self, i: usize) -> [u8; 3] {
        [self.gone_there(i), self.less_there(i), self.pressed_there(i)]
    }

    /// The points of a piece on its side, and how many pieces the picture has across.
    fn piece(&self) -> (usize, usize) {
        let across = parts(self.fade) * PIECES;
        (self.side / across, across)
    }

    /// It is this late, and tracks stay so long: if that is new, all is to be drawn anew.
    fn tell(&mut self, now: u64, stays: Stays) {
        self.now = now;
        let (never_bare, thin) = (NEVER_BARE.load(Ordering::Relaxed), thin_at(self.mid()));
        if self.stays != stays || self.never_bare != never_bare || self.thin != thin {
            (self.stays, self.never_bare, self.thin, self.due, self.hurry) = (stays, never_bare, thin, now, parts(self.fade).pow(2));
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

    /// The same of what wheels rolled.
    fn life(&self, whose: Whose) -> Life {
        Life { fresh: self.stay(whose), worn: self.bubble.worn_for(whose) }
    }

    /// When a line looks another way than at a time before.
    fn line_turns(&self, l: &Line, since: u64) -> u64 {
        if l.at == 0 {
            u64::MAX
        } else if l.is_rolled() {
            let life = self.life(l.whose);
            l.times().iter().map(|t| life.turns(*t, since, 12, self.round() / 2)).fold(u64::MAX, u64::min)
        } else {
            self.turns(self.stay(l.whose).of(l.at), since, 12)
        }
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
            count(self.pieces_of(l), &|since| self.line_turns(l, since));
        }
        for s in found.swept.iter().filter(|s| self.wind_turns(s, 0) != u64::MAX) {
            count(self.pieces(s.corners(), 0.0), &|since| self.wind_turns(s, since));
        }
        self.plots_turn(&found.plots, first, |i, turns, lines| (turned[i], many[i]) = (turned[i] || turns, many[i] + lines));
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

    /// Over how many m the cover rises at the side of a line, and up to how many times as wide it is.
    fn sides(&self, l: &Line) -> (f32, f32) {
        if l.is_blast() {
            (0.0, blasts::MOST)
        } else if l.half < 0.0 {
            (if l.is_spot() { SOFTEST } else { SOFTER }, 1.0 + ROUGH)
        } else {
            (if l.half < HALF_THIN || self.fine.is_empty() { STEEP } else { SOFT }, 1.0)
        }
    }

    /// Whether a block is one of those that are every second one on the map, as on a chessboard: the picture moves on by blocks.
    fn is_second(&self, bx: usize, by: usize) -> bool {
        let [west, south] = self.from.map(|v| (v / (STEP * 4.0)).round() as i64);
        (west + south + (bx + by + self.side / 4) as i64) % 2 != 0
    }

    /// Whether that point of the large picture is thin snow of a street, or slush there.
    fn is_thin(&self, x: usize, y: usize) -> bool {
        self.dry[y / 4 * (self.side / 4) + x / 4] >> (THIN_FAR + y % 4 * 4 + x % 4) & 1 != 0
    }

    /// The cover of a point and how dirty it is, with so much of both after something that threw soot about: the large picture has no room for
    /// how dirty it is but in the cover ([`ruts::from_far`]), and the game's own shader knows nothing of it.
    fn sooted(&self, had: (u8, u8), [cover, dirt]: [u8; 2], plain: bool, thin: bool) -> (u8, u8) {
        if !self.dirt.is_empty() {
            // Slush stays slush.
            let is = slush((f32::from(dirt) - SOOT_DEEP[0]) / (SOOT_DEEP[1] - SOOT_DEEP[0]));
            (less(had.0, cover), (had.1 & DIRTS).max(dirt) | (had.1 & ALL_SLUSH).max(is))
        } else if plain {
            (less(had.0, cover), 0)
        } else {
            // Where a street's snow is thin half of it is told in any case. (A track there is a dent also where the soot is deep.)
            let ([cover, _], half) = ruts::from_far([cover, 255, dirt]);
            (had.0.min(if half && dirt > 0 && !thin { cover / 2 } else { cover }), 0)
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
        if found.by.is_some_and(|b| (b.out, b.stays, b.worn) != (self.stays, self.bubble.stays, self.bubble.worn)) {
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
                    self.dirt.get_mut(y * side + left..y * side + left + size).into_iter().for_each(|d| d.fill(0));
                    self.groove[y * side + left..y * side + left + size].fill(NO_GROOVE);
                }
                if !self.shade.is_empty() {
                    self.shade[y * side + left..y * side + left + size].fill(255);
                }
                if !self.deep.is_empty() {
                    self.deep[y * side + left..y * side + left + size].fill(255);
                }
            }
            for by in top / 4..(top + size) / 4 {
                let at = by * row + left / 4..by * row + (left + size) / 4;
                self.marked[at.clone()].fill(false);
                self.dry[at.clone()].fill(0);
                self.height[at].fill(0);
            }
            let at = (first[1] + i / PIECES) * wide + first[0] + i % PIECES;
            (self.dues[at], self.looks[at], self.drawn[at]) = (u64::MAX, u64::MAX, self.now);
            self.ruts.none_at(at);
            self.level.holds[at] = Level::ALL;
        }
        if anew.contains(&false) {
            for i in (0..anew.len()).filter(|&i| anew[i]) {
                self.clip = points(i);
                self.wears(&found.ruts, false);
                self.lie(&found.plots, false);
            }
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
            self.wears(&found.ruts, false);
            self.lie(&found.plots, false);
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
                    if self.banded && afar::Beyond::is_band(side, bx, by) {
                        continue; // it says nothing of the ground there
                    }
                    let was = self.packed[i];
                    let points = if self.marked[i] {
                        self.pack_block(bx, by)
                    } else {
                        self.packed[i] = WHITE;
                        self.others.get_mut(i).into_iter().for_each(|o| *o = true);
                        self.spread(bx, by, false)
                    };
                    changed |= points || self.packed[i] != was;
                }
            }
        }
        changed
    }

    /// Whether a small picture says how dirty the snow is just where our pass draws, which is only known once the game asks for that: the game's own
    /// shader takes the blue for snow on what is not ground. (Of the large one [`Large::round`] sees to it.)
    fn suits(&self) -> bool {
        self.fine.is_empty() || self.dirt.is_empty() == super::plain()
    }

    /// Whether `to` is this far from its middle.
    fn off(&self, to: [f32; 2], by: f32) -> bool {
        let m = self.mid();
        (to[0] - m[0]).abs() > by || (to[1] - m[1]).abs() > by
    }

    /// Has the picture lie around `mid` with what was found there: moved on if it can be.
    fn lay(sheet: &mut Option<Sheet>, mid: [f32; 2], side: usize, fade: f32, now: u64, found: &Found) {
        let told = |s: &mut Sheet| {
            if let Some(by) = found.by {
                s.tell(now, by.out);
                s.hold(by);
            }
            s.wear(found.left);
            s.see(found.seen);
        };
        if let Some(s) = sheet.as_mut().filter(|s| s.side == side && s.suits()) {
            s.now = now;
            told(s);
            if s.move_to(mid, found) {
                return;
            }
        }
        // Not two of them at once, even for a moment: the largest is 184 MB.
        *sheet = None;
        let mut s = Sheet::new(mid, side, fade, stays(), now);
        told(&mut s);
        (s.looks.fill(u64::MAX), s.drawn.fill(now)).0; // all of it is drawn now
        s.wears(&found.ruts, false);
        s.lie(&found.plots, false);
        s.draw_all(found.lines.iter().copied(), &found.swept);
        *sheet = Some(s);
    }

    /// Where a track goes on: one half as wide as this comes to `at` this way (radians) and ends there, some cm beside an
    /// older one it lies in. That is a step in its edge, so it is to go over into the other one: a place in that one some
    /// way on. None where there is none, or it goes elsewhere.
    fn goes_on(&self, at: [f32; 2], turn: f32, half: f32) -> Option<[f32; 2]> {
        let (sin, cos) = turn.sin_cos();
        // The other's middle there, or as much of it as this one fits into, how far to the left of its own way.
        let middle = |on: f32| {
            let is_in = |off: f32| self.is_low([at[0] + cos * on - sin * off, at[1] + sin * on + cos * off]);
            let next = (0..=INTO / 2).flat_map(|i| [i, -i]).map(|i| i as f32 * 0.02).find(|off| is_in(*off))?;
            let ends = |way: f32| next + way * (1..=INTO).map(|i| i as f32 * 0.02).find(|by| !is_in(next + way * by)).map_or(INTO as f32 * 0.02, |by| by - 0.01);
            let (right, left) = (ends(-1.0), ends(1.0));
            let (lo, hi) = (right + half, left - half);
            (hi - lo > -0.06).then(|| if lo < hi { 0.0f32.clamp(lo, hi) } else { (lo + hi) * 0.5 }).filter(|off| off.abs() < BESIDES)
        };
        let [first, mid, last] = [middle(GOES_OVER / 3.0)?, middle(GOES_OVER / 1.5)?, middle(GOES_OVER)?];
        // One that only crosses it is somewhere else at each.
        (last.abs() > 0.003 && (first - mid).abs() < 0.04 && (mid - last).abs() < 0.04).then(|| [at[0] + cos * GOES_OVER - sin * last, at[1] + sin * GOES_OVER + cos * last])
    }

    /// Whether a wheel was here: more than half as low as it presses the snow, or bare.
    fn is_low(&self, p: [f32; 2]) -> bool {
        let (u, v) = ((p[0] - self.from[0]) / STEP - 0.5, (self.from[1] + self.span() - p[1]) / STEP - 0.5);
        if self.press.is_empty() || !(0.0..self.side as f32 - 1.0).contains(&u) || !(0.0..self.side as f32 - 1.0).contains(&v) {
            return false;
        }
        let (x, y, a, b) = (u as usize, v as usize, u.fract(), v.fract());
        let at = |x: usize, y: usize| f32::from(self.press[y * self.side + x].min(self.cover[y * self.side + x]));
        (at(x, y) * (1.0 - a) + at(x + 1, y) * a) * (1.0 - b) + (at(x, y + 1) * (1.0 - a) + at(x + 1, y + 1) * a) * b < 128.0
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
        self.beyond = None;
        // By whole pieces, east and south; then in blocks.
        let by = [mid[0] - was[0], was[1] - mid[1]].map(|v| (v / (STEP * size as f32)).round());
        if by.iter().any(|v| v.abs() >= across as f32) {
            return false;
        }
        shift(&mut self.dues, across, by[0] as isize, by[1] as isize, u64::MAX);
        shift(&mut self.looks, across, by[0] as isize, by[1] as isize, u64::MAX);
        shift(&mut self.drawn, across, by[0] as isize, by[1] as isize, self.now);
        self.ruts.shift(across, by[0] as isize, by[1] as isize);
        shift(&mut self.level.holds, across, by[0] as isize, by[1] as isize, Level::ALL);
        if self.hurry > 0 {
            self.hurry = parts(self.fade).pow(2); // those still to be drawn anew lie elsewhere now
        }
        let by = by.map(|v| v * (size / 4) as f32);
        let (dx, dy) = (by[0] as isize, by[1] as isize);
        self.from = [self.from[0] + by[0] * 4.0 * STEP, self.from[1] - by[1] * 4.0 * STEP];
        shift(&mut self.cover, side, dx * 4, dy * 4, 255);
        shift(&mut self.first, side, dx * 4, dy * 4, NO_FIRST);
        if !self.shade.is_empty() {
            shift(&mut self.shade, side, dx * 4, dy * 4, 255);
        }
        if !self.deep.is_empty() {
            shift(&mut self.deep, side, dx * 4, dy * 4, 255);
        }
        shift(&mut self.marked, row, dx, dy, false);
        if !self.others.is_empty() {
            shift(&mut self.others, row, dx, dy, true);
        }
        shift(&mut self.height, row, dx, dy, 0);
        shift(&mut self.dry, row, dx, dy, 0);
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
                shift(&mut self.groove, side, dx * 4, dy * 4, NO_GROOVE);
                shift(&mut self.sole, side, dx * 4, dy * 4, 255);
                if !self.dirt.is_empty() {
                    shift(&mut self.dirt, side, dx * 4, dy * 4, 0);
                }
            }
            self.lie_new([dx, dy], found);
            for l in lines {
                self.draw_noting(&l, None);
            }
            for s in &found.swept {
                self.sweep(s, true);
            }
        } else {
            self.lie_new([dx, dy], found);
            self.draw_all(lines, &found.swept);
        }
        true
    }

    /// Moved on by so many blocks (east and south), it draws what the ground has where it was not before. (What is in both of
    /// the strips is drawn twice, and is the same then.)
    fn lie_new(&mut self, by: [isize; 2], found: &Found) {
        let all = [0, self.side - 1];
        let new = |by: isize| if by > 0 { [self.side - by as usize * 4, self.side - 1] } else { [0, by.unsigned_abs() * 4 - 1] };
        let strips = [(by[0] != 0).then(|| [new(by[0]), all]), (by[1] != 0).then(|| [all, new(by[1])])];
        for [x, y] in strips.into_iter().flatten() {
            self.clip = [x[0], x[1], y[0], y[1]];
            self.wears(&found.ruts, self.fade == 0.0);
            self.lie(&found.plots, self.fade == 0.0);
        }
        self.clip = [0, self.side - 1, 0, self.side - 1];
    }

    /// From here on it goes to the game in blocks, as the large one. So its cover says from then on how dirty the snow is, and what is bare beside that
    /// is told as there ([`ruts::from_far`]).
    fn in_blocks(&mut self) {
        let side = self.side;
        for (i, dirt) in std::mem::take(&mut self.dirt).into_iter().enumerate().filter(|(_, dirt)| *dirt & DIRTS > 0) {
            let ([cover, _], thin) = ruts::from_far([self.cover[i], 255, dirt]);
            self.cover[i] = cover;
            let (x, y) = (i % side, i / side);
            self.dry[y / 4 * (side / 4) + x / 4] |= u32::from(thin) << (THIN_FAR + y % 4 * 4 + x % 4);
        }
        self.deep = std::mem::take(&mut self.press);
        (self.fine, self.tread, self.blown, self.sole, self.groove) = Default::default();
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
        let shade = || self.shade.get(i).filter(|f| **f < 255).map_or(NO_GROOVE, |f| u32::from(*f));
        let groove = self.groove.get(i).copied().unwrap_or_else(shade);
        let press = of(if self.press.is_empty() { &self.deep } else { &self.press });
        (self.cover[i], press, self.first[i], self.tread.get(i).copied().unwrap_or(SMOOTH), of(&self.sole), groove, self.dirt.get(i).copied().unwrap_or(0))
    }

    fn set(&mut self, i: usize, (cover, press, first, tread, sole, groove, dirt): Point) {
        (self.cover[i], self.first[i]) = (cover, first);
        if let Some(d) = self.dirt.get_mut(i) {
            *d = dirt;
        }
        if let Some(g) = self.groove.get_mut(i) {
            *g = groove;
        }
        if let Some(f) = self.shade.get_mut(i) {
            *f = groove.min(255) as u8;
        }
        if let Some(d) = self.deep.get_mut(i) {
            *d = press;
        }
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
        let dry = std::mem::take(&mut self.dry[block]);
        was.into_iter().filter(|_| dry != 0).for_each(|was| was.dry.push((block, dry)));
        self.marked[block] = true;
        self.others.get_mut(block).into_iter().for_each(|o| *o = true);
    }

    /// Marks a line in the cover only; if it changed anything, the blocks (first and last
    /// column, first and last row) whose height it may have, and those whose cover.
    fn mark(&mut self, l: &Line, mut was: Option<&mut Noted>) -> Option<[[usize; 2]; 4]> {
        // The snow closes in on an old one, till nothing is left.
        let (at, stay) = self.stay(l.whose).of(l.at);
        let age = if l.at == 0 { 0 } else { (self.now as i64 - at).max(0) as u64 };
        let at = at.max(0) as u64;
        let (rolled, life) = (l.is_rolled(), self.life(l.whose));
        // A picture in blocks has no room for a groove: there it is as wide as what the points show.
        let round = l.is_round() && !(self.fine.is_empty() && self.fade == 0.0);
        // In the large picture it is but a shade, and a slim one takes no snow in the small one either.
        let only = round && (l.half < SLIM || self.fade > 0.0);
        let times = l.times();
        let gone = if rolled && l.at != 0 { times.iter().all(|t| life.is_gone(*t, self.now)) } else { age >= stay };
        if gone || l.pressed && self.fine.is_empty() {
            return None;
        }
        let (rough, whole) = (l.half < 0.0 && !l.pressed, if rolled { l.half.max(HALF_THIN) } else { l.half.abs() });
        let (dug, below_one, scraped) = (l.is_dug(), l.stood(), l.scraped());
        let (spot, plain) = (l.is_spot(), super::plain());
        let late = (age as f32 / stay as f32 * 2.0 - 1.0).max(0.0);
        let shallow = below_one.is_some() || scraped.is_some();
        let (soft, wide) = self.sides(l);
        let wide = if dug || shallow { 1.0 + UNEVEN } else { wide };
        // A softer side reaches farther out where more cover is needed, on a lawn: there it is to end as
        // a steep one does, with nothing left.
        let more = if rough { 0.0 } else { (soft - STEEP) * 0.3 };
        let body = bodies::Part::of(l);
        let half = if l.pressed { whole.max(PRESS_LEAST) } else { whole * (1.0 - late * 1.1) - late * more };
        let half = if rolled || dug || shallow || l.is_blast() { whole } else { half };
        let [from, by, all] = COVERED_AGAIN;
        // Of a wheel's line how far that is at both its ends.
        let lates = if rolled && l.at != 0 { times.map(|t| life.late(t, self.now)) } else { [0.0; 2] };
        let closes = lates.map(|late| if late > 0.0 { from + (by - from) * late } else { 0.0 });
        // In points, x east, y south (the picture's first row is the north edge).
        let side = self.side;
        let to = |p: [f32; 2]| [(p[0] - self.from[0]) / STEP - 0.5, (self.from[1] + self.span() - p[1]) / STEP - 0.5];
        let (a, b) = (to(l.a), to(l.b));
        let reach = if l.pressed { half + PRESS * 0.5 + body.map_or(0.0, |_| bodies::Part::MOST) } else { half * wide + RISE * soft } / STEP;
        let reach = if rolled || dug { reach.max((half * wide + PRESS * 0.5) / STEP) } else { reach };
        let reach = if round { reach.max(GROOVE_MOST / STEP) } else { reach };
        let reach = if l.is_sole() { reach.max(soles::DENTED / STEP - 0.5) } else { reach };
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
        if (dug || shallow) && !self.press.is_empty() {
            // One that stands there still has no time of its own.
            self.dug_till = self.dug_till.max(if l.at == 0 { self.now + STAYS_LONGEST } else { at + stay });
        }
        if round && !self.press.is_empty() {
            self.groove_till = self.groove_till.max(self.now + life.fresh.0[0].max(life.fresh.0[1]) + life.worn[0].max(life.worn[1]));
        }
        let blast = blasts::Blast::of(l, late);
        // The heights, a little farther out than its edge; whether it is left out below or over something, or is in its place.
        let (mut below, mut above) = (false, false);
        // (Of an explosion that is as far as its hole goes: the soot beyond takes the place of nothing on another level.)
        let near_by = if blast.is_some() { 1.0 } else { wide };
        let (far, near) = (reach + ROUND, half.max(0.0) * near_by / STEP + ROUND - 1.5);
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
                match self.on_another(block, key) {
                    Some(over) if !over || blast.is_some() && off >= half2 => {
                        below = true;
                        continue;
                    }
                    Some(_) => {
                        self.clear(block, was.as_deref_mut());
                        (above, changed) = (true, true);
                    }
                    None if key <= had => continue,
                    None => (),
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
        let again = |v: u8, x: usize, y: usize, covered: f32| {
            if covered == 0.0 {
                return v;
            }
            let by = covered + COVERED_BY * grain_at(grain[0] + x as i64, grain[1] - y as i64);
            let by = if by < all { by } else { 1.0 };
            v.max((by.clamp(0.0, 1.0) * 255.0) as u8)
        };
        let lies = if rolled && !round && !self.tread.is_empty() { Lies::new(l) } else { None };
        let groove = if round { Groove::new(l) } else { None };
        if groove.is_some() && self.tread.is_empty() && self.shade.is_empty() {
            self.shade = vec![255; side * side];
        }
        // The first of the new snow is seen least: more of it goes in then. A part of a body is only so deep.
        let most = body.map_or(1.0, |b| b.deep).min(deepest(half));
        let filled = |late: f32| most / deepest(half) * (1.0 - late.powf(FILLS) * (1.0 - (SEEN / most).min(1.0)));
        let (left_of_it, lefts, seen) = (filled(late), lates.map(filled), lates.map(|late| 1.0 - late.powf(FILLS)));
        let firm = if self.thin > 0 && l.is_sole() { Sole::of(l, late.powf(FILLS)).map(|s| s.firm(self.begins())) } else { None };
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
                let along = if len2 > 0.0 { (p[0] * d[0] + p[1] * d[1]) / len2 } else { 0.0 };
                let t = along.clamp(0.0, 1.0);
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
                if below {
                    let (had, own) = (self.height[y / 4 * (side / 4) + x / 4], height_key(z[0] + (z[1] - z[0]) * t, 0));
                    if lies_over(had, own) || lies_over(own, had) {
                        continue;
                    }
                }
                if l.is_paw() {
                    continue; // it only says how high the ground is there
                }
                let off = off.sqrt() * STEP;
                let mut to = had;
                if l.pressed {
                    let (half, left_of_it) = body.map_or((half, left_of_it), |b| {
                        let (wide, by) = b.at(whole, t, grain_at(grain[0] + x as i64, grain[1] - y as i64));
                        (wide.max(PRESS_LEAST), left_of_it * by)
                    });
                    let deep = pressed_at(off - half, left_of_it);
                    if l.is_sole() {
                        let at = [(along - 0.5) * long, (p[0] * d[1] - p[1] * d[0]) / long].map(|v| v * STEP);
                        let left = match firm.filter(|_| to.4 & 1 == 0) {
                            Some(firm) => soles::through(l.tread[1], at, firm, self.thin),
                            None => soles::dent_of(l, at, 1.0 - late.powf(FILLS)),
                        };
                        to.4 = to.4.min(left & !1 | to.4 & 1);
                    } else {
                        if lain && deep < 255 && to.3 == SMOOTH {
                            to.3 = UNDER_HIM | u32::from(to.1);
                        } else if !lain && under_him(to.3) {
                            to.3 = UNDER_HIM | (to.3 & 255).min(u32::from(deep));
                        }
                        to.1 = to.1.min(deep);
                    }
                } else if rolled {
                    let on = |[a, b]: [f32; 2]| a + (b - a) * t;
                    let left = on(lefts);
                    let deep = if round { 255 } else { pressed_at(off - half, if self.press.is_empty() { left * fades_afar(left) } else { left }) };
                    to.1 = to.1.min(deep);
                    let ground = [grain[0] + x as i64, grain[1] - 1 - y as i64];
                    if let Some(lies) = lies.as_ref().filter(|_| deep < 255) {
                        to.3 = to.3.min(lies.at(ground, (x + y) % 2 == 0, deep));
                    }
                    if let Some(groove) = &groove {
                        // Beyond its end it gets less over as much as the points are apart.
                        let left = on(seen) * (1.0 - ((along - t).abs() * long - 0.1).clamp(0.0, 1.0));
                        to.5 = to.5.min(if self.tread.is_empty() { groove.shade(off, left) } else { groove.at(ground, [x, y], off, left) });
                    }
                    // (Of a slim one's groove nothing of the snow is taken.)
                    if !only {
                        let c = again(cover_at((off - half) / soft), x, y, on(closes));
                        (to.0, to.2) = layer::passed((to.0, to.2), red_of(c), (l.pass & 0x7FF) as u16, self.never_bare);
                    }
                } else if dug {
                    let [from, by] = l.tread.map(|v| f32::from(v) / 65535.0);
                    let (deep, on) = (from + (by - from) * t, [grain[0] + x as i64, grain[1] - y as i64]);
                    let off = off - half * (1.0 + UNEVEN * (lump_at([on[0] + 101, on[1] + 57]) * 2.0 - 1.0));
                    let filled = if late > 0.0 { (late * DUG_AGAIN + COVERED_BY * grain_at(on[0], on[1])).clamp(0.0, 1.0) } else { 0.0 };
                    let gone = self.gone(deep, on) * (1.0 - filled);
                    if self.press.is_empty() {
                        to.0 = less(to.0, thin(gone * (1.0 - EDGE - off / soft).clamp(0.0, 1.0)));
                    } else {
                        // It is a hollow in any case.
                        to.1 = to.1.min(pressed_at(off, left_of_it * (deep / DIGS).min(1.0)));
                        let gone = gone * (1.0 - (off - DUG_ASIDE[0]) / DUG_ASIDE[1]).clamp(0.0, 1.0);
                        to.3 = to.3.min(match (gone * DUG as f32).round() as u32 {
                            0 => SMOOTH,
                            n => DUG - n,
                        });
                    }
                } else if shallow {
                    let on = [grain[0] + x as i64, grain[1] - y as i64];
                    let filled = if late > 0.0 { (late * DUG_AGAIN + COVERED_BY * grain_at(on[0], on[1])).clamp(0.0, 1.0) } else { 0.0 };
                    let (deep, missing, smooth) = if let Some(way) = scraped {
                        let lump = lump_at(on);
                        let side = ((half * (1.0 + UNEVEN * (lump * 2.0 - 1.0)) - off) / SCRAPED_SOFT.min(half)).clamp(0.0, 1.0);
                        let there = side * side * (3.0 - 2.0 * side);
                        let streak = streak_at(((p[0] - d[0] * 0.5) * way[1] + (p[1] - d[1] * 0.5) * way[0]) * STEP);
                        (there * (SCRAPES[0] + 0.2 * (streak - 0.5)), SCRAPES[1] * streak * (0.6 + 0.4 * lump) * there, there * (1.0 - filled) > 0.5)
                    } else {
                        let t = if len2 > 0.0 { (p[0] * d[0] + p[1] * d[1]) / len2 } else { 0.0 };
                        let (deep, missing) = drifted(half - off, (-t).max(t - 1.0).max(0.0) * long * STEP, on, below_one == Some(true));
                        (deep, missing, false)
                    };
                    let (deep, missing) = (deep * (1.0 - filled), missing * (1.0 - filled));
                    if self.press.is_empty() {
                        to.0 = less(to.0, thin(missing));
                    } else {
                        to.1 = to.1.min(255 - (deep * 255.0) as u8);
                        // Where something scraped, some of it is gone in any case: so no tyre's pattern is left there.
                        to.3 = to.3.min(match ((missing * DUG as f32).round() as u32).max(u32::from(smooth)) {
                            0 => SMOOTH,
                            n => DUG - n,
                        });
                    }
                } else if let Some(blast) = &blast {
                    (to.0, to.6) = self.sooted((to.0, to.6), blast.at([grain[0] + x as i64, grain[1] - 1 - y as i64]), plain, self.is_thin(x, y));
                } else {
                    let half = if rough { half * (1.0 + ROUGH * grain_at(grain[0] + x as i64, grain[1] - y as i64)) } else { half };
                    let cover = cover_at((off - half) / soft);
                    if spot {
                        let soot = SOOT * (1.0 - late) * (1.0 - (off - half) / SOOT_ASIDE).clamp(0.0, 1.0);
                        (to.0, to.6) = self.sooted((to.0, to.6), [cover, soot.round() as u8], plain, self.is_thin(x, y));
                    } else {
                        to.0 = less(to.0, cover);
                    }
                }
                if self.press.is_empty() && !rolled {
                    to.1 = had.1; // nothing is kept of it, so it is no change
                }
                if to != had {
                    let pressed = |p: Point| if self.press.is_empty() { 0 } else { u32::from(p.1.min(p.4)) };
                    self.took = self.took.saturating_add(u32::from(had.0 - to.0) + pressed(had) - pressed(to) + u32::from(of_red(had.2 >> 11) - of_red(to.2 >> 11)));
                    // Of a groove what is told here, by how much nearer it is: 5 for each cm, at the most 40.
                    self.took = self.took.saturating_add((groove_far(had.5).abs_diff(groove_far(to.5)) / 7).min(40));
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
        let turns = self.line_turns(l, self.now);
        self.note(points, if rolled && life.worn[0] > 0 && l.at != 0 { turns } else { self.changes(at, stay) }, turns);
        // What the points of a groove say goes by those beside them, too ([`Self::grooved`]).
        let by = usize::from(round);
        let bared = [[left.saturating_sub(by) / 4, (right + by).min(side - 1) / 4], [top.saturating_sub(by) / 4, (bottom + by).min(side - 1) / 4]];
        changed.then_some(if above { [cols, rows, cols, rows] } else { [cols, rows, bared[0], bared[1]] })
    }

    /// How much of the snow is gone (of 1) in the middle of what a wheel dug so deep, by the pattern of the ground.
    fn gone(&self, deep: f32, on: [i64; 2]) -> f32 {
        let more = ((deep - DIGS) / (1.0 - DIGS)).clamp(0.0, 1.0);
        let all = if self.never_bare { (GONE[0] + (GONE[1] - GONE[0]) * more + GONE[2] * grain_at(on[0], on[1])).min(1.0) } else { 1.0 };
        let there = (deep / DIGS * (1.0 + LUMPY) - LUMPY * lump_at(on)).clamp(0.0, 1.0);
        all * there * there * (3.0 - 2.0 * there)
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
                if v == 255 {
                    return;
                }
                let (i, block, key) = (y * side as usize + x, y / 4 * row + x / 4, height_key(z, when));
                // (Before anything is compared with what is there: on another level that does not count.)
                match self.on_another(block, key) {
                    Some(false) => return,
                    Some(true) => {
                        self.clear(block, None);
                        self.height[block] = key;
                    }
                    None => (),
                }
                // Where wheels bared more, it still says that it blew there, to what they pressed.
                let (cover, blown) = (v < self.cover[i], self.blown.get(i).is_some_and(|b| v < *b));
                if cover || blown {
                    self.cover[i] = less(self.cover[i], v);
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

    /// Packs a block; towards the picture's edge, or the band there, its tracks thin out, and the outermost
    /// points are snow: beyond the picture they are repeated. As [`Self::spread`] says.
    fn pack_block(&mut self, bx: usize, by: usize) -> bool {
        let (side, fade) = (self.side, self.fade);
        let outer = self.banded && afar::Beyond::is_outer(side, bx, by);
        if outer && (self.beyond.is_none() || afar::Beyond::is_band(side, bx, by)) {
            return false; // [`Sheet::show`] does it
        }
        let (mut points, dry) = ([0; 16], self.dry[by * (side / 4) + bx]);
        for (y, to) in points.chunks_exact_mut(4).enumerate() {
            let at = (by * 4 + y) * side + bx * 4;
            to.copy_from_slice(&self.cover[at..at + 4]);
            if self.fine.is_empty() {
                // No room for what is only pressed: there it is a little less snow.
                let deep = self.deep.get(at..at + 4).unwrap_or_default();
                for (i, (to, deep)) in to.iter_mut().zip(deep).enumerate() {
                    let thin = dry >> (THIN_FAR + y * 4 + i) & 1 != 0;
                    if *deep < 255 || thin || how_dirty(*to).is_some() {
                        *to = afar(*deep, self.first[at + i], *to, thin);
                    }
                }
            }
        }
        if dry >> THIN_FAR != 0 && self.fine.is_empty() && !super::plain() {
            dither(&mut points, self.is_second(bx, by));
        }
        let height = green(self.height[by * (side / 4) + bx]);
        let height = self.shaded(bx, by, &mut points).unwrap_or(height);
        if let Some(beyond) = self.beyond.as_ref().filter(|_| outer) {
            beyond.blend(bx, by, &mut points, height == NO_HEIGHT);
        }
        // By its point nearest to the edge: most blocks are too far from it.
        if !self.banded && [bx, by].iter().any(|b| least((b * 4).min(side - 4 - b * 4), side, fade) > 0) {
            for (i, p) in points.iter_mut().enumerate() {
                *p = (*p).max(least(bx * 4 + i % 4, side, fade)).max(least(by * 4 + i / 4, side, fade));
            }
        }
        let i = by * (side / 4) + bx;
        points.iter_mut().enumerate().filter(|(k, _)| dry >> k & 1 == 0).for_each(|(_, p)| *p = (*p).max(NOT_DRY));
        self.packed[i] = pack(points, height);
        self.others.get_mut(i).into_iter().for_each(|o| *o = true);
        self.spread(bx, by, false)
    }

    /// Puts into its outer part what that shows of the streets beyond.
    fn show(&mut self, beyond: afar::Beyond) {
        let side = self.side;
        for (bx, by) in afar::Beyond::outer(side).filter(|(bx, by)| afar::Beyond::is_band(side, *bx, *by)) {
            self.packed[by * (side / 4) + bx] = beyond.block(bx, by);
        }
        self.beyond = Some(beyond);
        for (bx, by) in afar::Beyond::outer(side).filter(|(bx, by)| !afar::Beyond::is_band(side, *bx, *by)) {
            let i = by * (side / 4) + bx;
            if self.marked[i] {
                self.pack_block(bx, by);
            } else {
                self.packed[i] = WHITE;
            }
        }
    }

    /// Puts the shade of grooves into a block of the large picture. Where nothing else is it has no height then: by that the
    /// pass knows it for one, however little it is, and takes it as it is.
    fn shaded(&self, bx: usize, by: usize, points: &mut [u8; 16]) -> Option<u64> {
        let left = |i: usize| self.shade.get((by * 4 + i / 4) * self.side + bx * 4 + i % 4).copied().unwrap_or(255);
        if self.shade.is_empty() || (0..16).all(|i| left(i) == 255) {
            return None;
        }
        if points.iter().all(|p| *p == 255) {
            points.iter_mut().enumerate().for_each(|(i, p)| *p = left(i));
            return Some(NO_HEIGHT);
        }
        for (i, p) in points.iter_mut().enumerate() {
            let taken = 1.0 - f32::from(left(i)) / 255.0;
            *p = SHADES.iter().find(|s| taken >= s.0).map_or(*p, |s| of_red(s.1).min(*p));
        }
        None
    }

    /// Whether a point of the small picture knows of a groove that is seen there: there is all the snow, and nobody else
    /// pressed much of it.
    fn has_groove(&self, at: usize) -> bool {
        let there = |at: usize| {
            let (cover, press) = self.seen(at, self.press[at], !self.told);
            cover >= LEFT_THERE && red_of(press) >= GROOVE_OVER && self.tread[at] >= DUG && self.blown[at] >= BLEW
        };
        self.groove[at] != NO_GROOVE && there(at)
    }

    /// The colour of such a point. One that says how far beside its middle a place is says so only if those beside it that say
    /// which way it goes are of the same vehicle: with another's way it would be a groove that is nowhere. A block's first
    /// point has no room for that, and the next row says it in its place.
    fn grooved(&self, at: usize) -> Option<u16> {
        let (groove, side) = (self.groove[at], self.side);
        let ([x, y], other) = ([at % side, at / side], |n: usize| self.has_groove(n) && (self.groove[n] ^ groove) >> 16 & 31 != 0);
        let lone = |x: usize| x % 4 == 0 && y % 4 == 0;
        let is_way = (x + y) % 2 == 0 || x == 0 || y == 0 || x + 1 == side || y + 1 == side;
        let muddled = || other(at - 1) || other(at + 1) || (lone(x - 1) || lone(x + 1)) && (other(at - side) || other(at + side));
        (self.has_groove(at) && (is_way || !muddled())).then_some(groove as u16)
    }

    /// Whether a point beside it says how far off a groove is, so that it may not say which way another tyre rolled.
    fn by_groove(&self, at: usize) -> bool {
        let (side, [x, y]) = (self.side, [at % self.side, at / self.side]);
        x > 0 && y > 0 && x + 1 < side && y + 1 < side && [at - 1, at + 1, at - side, at + side].into_iter().any(|n| self.has_groove(n))
    }

    /// Gives a block's points in the small picture their colours: the cover as it is, all else as the
    /// block has it, but where the wind blew the green is 32 more (of 64, beginning again); or all as the
    /// block has it (`whole`), where that is no cover. Where the snow is pressed the red says how, and the
    /// blue that it does; in a wheel's dent the green and the blue say how its tyre lay, or how much it dug out
    /// ([`DUG`]), and about a groove all three say how that lies ([`GROOVES`]), but for the block's first point, which the pass has its height and its car's number from.
    /// Whether any is another one now.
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
            let block = by * (self.side / 4) + bx;
            let (mut colours, key, dry) = ([0; 16], self.height[block], self.dry[block]);
            let grooves = self.groove_till > self.now;
            for (i, c) in colours.iter_mut().enumerate() {
                let of = line(i / 4).start + i % 4;
                let (cover, press) = self.seen(of, self.press[of], !self.told);
                let how = red(press);
                *c = if let Some(says) = self.grooved(of) {
                    // The block's first point keeps its height and its car's number, and is pressed as little as any.
                    if i == 0 { 30 << 11 | packed as u16 & 0x7E0 | coats::pressed(packed as u16 & 0x1F) } else { says }
                } else if how != red(255) && (cover >= LEFT_THERE || press < 128 && cover >= LEFT_DEEP) {
                    // Where no tyre was, it is smooth.
                    how | match self.tread[of] {
                        _ if i == 0 => packed as u16 & 0x7E0 | coats::pressed(packed as u16 & 0x1F),
                        UNDER_HIM.. => packed as u16 & 0x7E0 | coats::EVEN,
                        // How much of it a wheel dug out: as so much more height than the block's, and 4, which no slope
                        // makes of it. (The second point's height says how high somebody lies.)
                        dug @ ..DUG => {
                            let gone = if i > 1 { 4 + DUG - dug } else { 0 } as u16;
                            ((packed as u16 >> 5) + gone & 63) << 5 | coats::EVEN
                        }
                        _ if grooves && (i + i / 4) % 2 == 0 && how >> 11 >= GROOVE_OVER && self.by_groove(of) => packed as u16 & 0x7E0 | coats::EVEN,
                        tread => tread as u16,
                    }
                } else {
                    // The first two, and about somebody who lies those below them, say other things.
                    let blew = if self.blown[of] < BLEW && i > 1 && (i / 2 != 2 || key & HIS == 0) { 32 << 5 } else { 0 };
                    let blue = match self.dirt.get(of).map(|dirt| dirt & DIRTS) {
                        Some(0) if i > 0 => coats::NOBODY as u16,
                        Some(dirt) if i > 0 => u16::from(DIRTS - dirt),
                        _ => packed as u16 & 0x1F,
                    };
                    let cover = if dry >> i & 1 != 0 { cover } else { cover.max(NOT_DRY) };
                    red(cover) | blue | (packed as u16 & 0x7E0).wrapping_add(blew) & 0x7E0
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

    /// Whether the snow is so dirty at a point of the small picture that it takes no print ([`SLUSH`], [`SOOT_DEEP`]).
    fn is_slush(&self, at: usize) -> bool {
        self.dirt.get(at).is_some_and(|d| *d > ALL_SLUSH / 2)
    }

    /// The cover a point of the small picture is to have, and how the snow there is pressed (`press`: by what
    /// lies on it, `shoes`: and by those), with what the wind left of both.
    fn seen(&self, at: usize, press: u8, shoes: bool) -> (u8, u8) {
        let (cover, press) = if shoes { self.trodden_at(at, press) } else { (self.cover[at], press) };
        as_seen(cover, press, self.blown[at], self.dirt.get(at).map_or(0, |d| d / 16))
    }

    /// What shoes left of its cover, and how it is pressed with that: thin snow on hard ground they took, all else they pressed. (Not where it is pressed and as
    /// good as all is left: a point says only one of both.)
    fn trodden_at(&self, at: usize, press: u8) -> (u8, u8) {
        let (cover, sole) = (self.cover[at], self.sole[at]);
        match sole & 1 == 0 && self.thin > 0 {
            false => (cover, press.min(sole)),
            true if press < 255 && sole >= LEFT_DEEP => (cover, press),
            true => (cover.min(sole | 1), press),
        }
    }

    /// Where its points begin, at the north-west, from the middle of the map (points, east and north): the words of prints say places from there.
    fn begins(&self) -> [f64; 2] {
        let [x, y] = self.from.map(|v| f64::from(v) / f64::from(STEP));
        [x, y + self.side as f64]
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
        let pressed = |i: usize| self.tread[of(i)] as u8;
        let others = |i: usize| self.trodden_at(of(i), pressed(i)).1;
        let his = |i: usize| {
            let (press, tread) = (self.press[of(i)], self.tread[of(i)]);
            blue[i] == if i == 0 { coats::pressed(none) } else { coats::EVEN } && under_him(tread) && red(press) < red(others(i))
        };
        let says = |i: usize| {
            let (cover, press) = self.seen(of(i), pressed(i), true);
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
            } else if above && !(coats::EVEN..coats::NOBODY as u16).contains(&blue[i]) {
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
        // Where the wind left thin snow, in slush, and about somebody who lies, the points have other things to say: a print
        // there is the dent that is seen farther off, as a whole. (In slush its names would leave none that say how dirty it is.)
        let taken = |i: usize| self.blown[i] < BLEW || self.is_slush(i) || self.height[block(i)] & HIS != 0;
        let (dents, told): (Vec<&Print>, Vec<_>) = all.prints.iter().partition(|p| p.names.is_empty() || p.names.iter().map(|n| n.0).chain(p.dent.iter().copied()).any(taken));
        let was: Vec<(usize, (u8, u8))> = dents.iter().flat_map(|p| &p.dent).map(|&i| (i, (self.cover[i], self.press[i]))).collect();
        was.iter().for_each(|&(i, (_, press))| (self.cover[i], self.press[i]) = self.trodden_at(i, press));
        self.told = true;
        all.blocks.iter().for_each(|&i| _ = self.spread(i % row, i / row, false));
        self.told = false;
        was.into_iter().rev().for_each(|(i, had)| (self.cover[i], self.press[i]) = had);
        let pressed = |c: u16| (coats::EVEN..coats::NOBODY as u16).contains(&(c & 31));
        let lies_by = |b: usize| (0..9).any(|k| self.height.get((b + k / 3 * row + k % 3).wrapping_sub(row + 1)).is_some_and(|h| h & HIS != 0));
        let is_name = |c: u16| c & !0x7E0 == 31 << 11 | coats::EVEN;
        let mut put = |&(i, name, under): &(usize, u16, bool)| {
            // Not where much of the snow is gone, or pressed by others: what is not to be seen of that goes. Nor
            // below a block's first two, if they are pressed, beside who lies: there it would be for these.
            let goes = red_of(match pressed(self.fine[i]) {
                false if under => LEFT_DEEP,
                _ => LEFT_THERE,
            });
            let theirs = i % 4 < 2 && i / side % 4 == 1 && pressed(self.fine[i - side]) && lies_by(block(i));
            let is_to = self.fine[i] >> 11 > goes && !theirs && !is_name(self.fine[i]);
            if is_to {
                self.fine[i] = name;
            }
            is_to
        };
        // Where one cannot say it others do.
        let lacks: Vec<&&Print> = told.iter().filter(|p| p.names.iter().filter(|n| !put(n)).count() > 0).collect();
        lacks.iter().flat_map(|p| &p.others).for_each(|n| _ = put(n));
        for &i in told.iter().flat_map(|p| &p.about) {
            // (Nor a block's first two beside who lies: then those below would be for these.)
            let first = i % 4 < 2 && i / side % 4 == 0;
            if self.fine[i] & !0x7E0 == 31 << 11 | coats::NOBODY as u16 && !(first && lies_by(block(i))) {
                self.fine[i] = self.fine[i] & 0x7E0 | soles::PRESSED;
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
        was.dry.into_iter().rev().for_each(|(at, dry)| self.dry[at] = dry);
        for (at, had) in was.points.into_iter().rev() {
            self.set(at, had);
            blocks.insert((at % self.side / 4, at / self.side / 4));
        }
        for (bx, by) in blocks {
            self.pack_block(bx, by);
        }
    }
}

/// A number that goes by these three and looks like chance.
fn mixed(x: u32, y: u32, seed: u32) -> u32 {
    let mut n = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
    n = (n ^ n >> 15).wrapping_mul(0x2C1B_3C6D);
    n = (n ^ n >> 12).wrapping_mul(0x297A_2D39);
    n ^ n >> 15
}

/// The same as one from -1 to 1.
fn chance(x: u32, y: u32, seed: u32) -> f32 {
    (mixed(x, y, seed) & 0xFFFF) as f32 / 32767.5 - 1.0
}

/// What the pattern of something at a place goes by: another one some mm farther on.
fn seed_of(at: [f32; 2]) -> u32 {
    mixed(at[0].to_bits(), at[1].to_bits(), 0)
}

/// A pattern of soft lumps of this size, -1 to 1, that repeats after `whole` (both ways).
fn lumps(at: [usize; 2], whole: [usize; 2], size: [usize; 2], seed: u32) -> f32 {
    let ease = |i: usize| {
        let t = (at[i] % size[i]) as f32 / size[i] as f32;
        t * t * (3.0 - 2.0 * t)
    };
    let (u, v) = (ease(0), ease(1));
    let on = |i: usize, j: usize| chance(((at[0] / size[0] + i) % (whole[0] / size[0])) as u32, ((at[1] / size[1] + j) % (whole[1] / size[1])) as u32, seed);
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

/// The cover of a picture in blocks where so much of the snow is gone (of 1): with the noise of the pass about as much of
/// it is seen then as is left, and none where none is. The first of it is still taken from all of the snow.
fn thin(gone: f32) -> u8 {
    let low = (THIN[0] - THIN[1] * gone) * ((1.0 - gone) * 8.0).min(1.0) / if super::plain() { 1.0 } else { ONCE_TIMES };
    ((1.0 - (1.0 - low) * (gone * 7.0).min(1.0)) * 255.0) as u8
}

/// The pattern of what a wheel digs out, 0 to 1, by the pictures' points: lumps of 0.5 m, 0.2 m and single points. It
/// repeats every 7.5 m.
fn lump_at(at: [i64; 2]) -> f32 {
    const SIDE: usize = 64;
    static ALL: LazyLock<Vec<f32>> = LazyLock::new(|| {
        let of = |i: usize, size: usize| lumps([i % SIDE, i / SIDE], [SIDE; 2], [size; 2], 91 + size as u32);
        (0..SIDE * SIDE).map(|i| (0.5 + of(i, 4) * 0.4 + of(i, 2) * 0.25 + of(i, 1) * 0.2).clamp(0.0, 1.0)).collect()
    });
    let [x, y] = at.map(|v| v.rem_euclid(SIDE as i64) as usize);
    ALL[y * SIDE + x]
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
    /// over it (4 bits: 0 to 7, and 8 more for what is pulled).
    fn pass_of(&self, at: [f32; 2], all: impl Iterator<Item = [f32; 2]>, pulled: bool) -> u64 {
        let on = |p: [f32; 2]| (p[0] * self.ahead[0] + p[1] * self.ahead[1]) * self.back;
        let before = all.filter(|p| on(*p) > on(at) + 0.5).count().min(7) as u64;
        (before + u64::from(pulled) * 8) << 11 | self.pass()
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
    fn pass(&self) -> u64 {
        u64::from(self.vehicle << 6 | self.stretch)
    }
}

/// Whether two lines are of one pass of a vehicle, whichever of its wheels each is of.
fn same_pass(a: u64, b: u64) -> bool {
    (a ^ b) & 0x7C0 == 0 && (a.wrapping_sub(b).wrapping_add(1) & 63) <= 2
}

/// A wheel's places are kept for so long (s) and over so many m, but no more of them; three so far apart (m) say how
/// its way bends, and two of all its vehicle's wheels, so far apart, how that turns.
const TRAIL: f32 = 0.17;
const WAY: f32 = 1.2;
const MOST_OF_IT: usize = 40;
const PLACES_APART: f32 = 0.5;
const TOGETHER: f32 = 0.8;
/// From this speed on (m/s) it is said where it goes.
const ROLLS: f32 = 1.0;
/// So much farther (m) than where it is expected a wheel's track is drawn, for a vehicle's first ones and for those
/// behind them: up to there its sides are straight, and from there it is round. That is to be under the tyre.
const FARTHER: [f32; 2] = [0.05, 0.15];
/// And no farther than this in all (m); behind a vehicle's first wheels their track ends so far before the place of those, for
/// from there on it would be seen if it goes another way.
const AHEAD_MOST: f32 = 2.0;
const SHORT_OF: f32 = 0.3;
/// A vehicle's first wheels are taken to go on only so much (of 1) of the way they should: they may brake, slide or hit something
/// before the frame, and a track that ends within the tyre's radius behind where it touches the ground is hidden by it.
const SURELY: f32 = 0.5;
/// Nor is it drawn from where it gets this far (m) beside the line from its wheel to the one before it, as in a narrow bend or
/// as the wheel slides: there it is no longer below the vehicle.
const BESIDE_IT: f32 = 0.12;

/// A track that ends no farther than BESIDES m beside the middle of an older one goes over into that within so many m; that
/// one's edges are looked for as many times 2 cm to each side.
const GOES_OVER: f32 = 0.9;
const BESIDES: f32 = 0.13;
const INTO: i32 = 18;

/// How all wheels of a vehicle go on together with each m of its way: where their middle is, how far that comes (east
/// and north), and how much all turns about it (radians).
#[derive(Clone, Copy, Debug)]
struct Moves {
    mid: [f32; 2],
    by: [f32; 2],
    turn: f32,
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
    pass: u64,
    /// How far its tyre's pattern had come at both, and comes on with each m lately (see [`FINE`]).
    tread: [u16; 2],
    comes: f32,
    /// How much of the snow its line took ([`Sheet::took`]).
    took: u32,
    /// When it is asked next whether it spins, and since when it does (0: it does not).
    asks: u64,
    spins: u64,
    /// Whether it slid at that look, so that it leaves rubber on the road.
    slides: bool,
    /// How deep it digs now (0 to 1), and when it did so last without rolling on.
    deep: f32,
    deep_at: u64,
    /// Where the strip it dug and that is not kept yet began, how high that lies and how deep it is there. Its line goes on
    /// below it as ever.
    strip: Option<([f32; 2], i16, f32)>,
    /// The same of the groove it leaves as it slides: where that began, and how high it lies there.
    groove: Option<([f32; 2], i16)>,
    /// Where it stands and since when, and how deep that place was when it was told of last, and when.
    stands: ([f32; 2], u64),
    told: (f32, u64),
    /// Which way the first step of its line went, and how far to the left of that (radians, from the one to the other)
    /// it can end with all its way since then no more than CHORD beside it.
    toward: [f32; 2],
    within: [f32; 2],
    /// Where it was found anew lately, and when: over the last TRAIL s and WAY m at least; and when it was looked at.
    trail: VecDeque<([f32; 2], Instant)>,
    looked: Option<Instant>,
    /// How much it came of the way over which its track begins for no reason (from 1 on all, or there was one) and how long that is (m),
    /// when it was where its line began, by the time out of the bubble, and when it came to where it is.
    begun: f32,
    over: f32,
    since: i64,
    came: u64,
}

/// What a wheel's last places say of where it goes on: how fast (m/s), which way (radians), how much that turns with
/// each m, and how long ago (s) it was there.
#[derive(Clone, Copy, Debug)]
struct Goes {
    at: [f32; 2],
    speed: f32,
    turn: f32,
    bend: f32,
    ago: f32,
}

impl Wheel {
    fn new(at: [f32; 2], z: i16, seen: u64, half: f32) -> Wheel {
        Wheel { from: at, at, z: [z; 2], seen, half, whose: Whose::Others, pass: 0, tread: [0; 2], comes: 0.0, took: 0, asks: 0, spins: 0, slides: false, deep: 0.0, deep_at: seen, strip: None, groove: None, stands: (at, seen), told: (0.0, 0), toward: [0.0; 2], within: [0.0; 2], trail: VecDeque::new(), looked: None, begun: f32::MAX, over: worn::FADES, since: seen as i64, came: seen }
    }

    /// The game put its vehicle there, and it came only such a part of the way since `over` which its track begins bit by bit (m).
    fn appears(self, begun: f32, over: f32, now: u64) -> Wheel {
        if begun < 1.0 { Wheel { begun, over, since: now as i64 - Life::now(self.whose).begins(begun), ..self } } else { self }
    }

    /// Its line between two of its places, by when it was at the first and how much of that way it had come at the second.
    fn timed(&self, l: Line, from: i64, begun: f32) -> Line {
        let to = l.at as i64 - Life::now(self.whose).begins(begun);
        l.timed([from, to].map(|at| worn::Time { inside: false, at }))
    }

    /// Its step to `to`, which it was not told of yet, as a line.
    fn step(&mut self, to: [f32; 2], z: i16, now: u64, way: &Way, pass: u64) -> Line {
        if self.from == self.at {
            self.tread = [way.tread(self.at); 2]; // it only stood there yet, maybe before its vehicle's way was known
        }
        let tread = [self.tread[1], way.tread(to)];
        self.comes = f32::from(tread[1].wrapping_sub(tread[0]) as i16) / (to[0] - self.at[0]).hypot(to[1] - self.at[1]).max(0.01);
        let l = Line { a: self.at, b: to, at: now, half: self.half, z: [self.z[1], z], whose: self.whose, pressed: false, pass, tread };
        if self.begun >= 1.0 {
            return l;
        }
        self.timed(l, now as i64 - Life::now(self.whose).begins(self.begun), self.begun + (to[0] - self.at[0]).hypot(to[1] - self.at[1]) / self.over)
    }

    fn look(&mut self, at: [f32; 2], when: Instant) {
        self.looked = Some(when);
        // The game moves it on once a frame.
        if self.trail.back().is_some_and(|(p, _)| (p[0] - at[0]).hypot(p[1] - at[1]) < 0.004) {
            return;
        }
        self.trail.push_back((at, when));
        let old = |(p, t): &([f32; 2], Instant)| when.duration_since(*t).as_secs_f32() > TRAIL && (p[0] - at[0]).hypot(p[1] - at[1]) > WAY;
        while self.trail.len() > 3 && (self.trail.len() > MOST_OF_IT || old(&self.trail[1])) {
            self.trail.pop_front();
        }
    }

    /// Where it goes, if it does.
    fn goes(&self) -> Option<Goes> {
        let (&(at, last), looked) = (self.trail.back()?, self.looked?);
        let off = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        let n = self.trail.len() - 1;
        // How fast, by the frames of the last TRAIL s.
        let from = (0..n).find(|&i| last.duration_since(self.trail[i].1).as_secs_f32() <= TRAIL).unwrap_or(n.checked_sub(1)?);
        let took = last.duration_since(self.trail[from].1).as_secs_f32();
        let ago = looked.duration_since(last).as_secs_f32();
        // It stands if the next frame should long have been there.
        if took <= 0.0 || ago > (took / (n - from) as f32 * 2.5).max(0.06) {
            return None;
        }
        let speed = (from..n).map(|i| off(self.trail[i].0, self.trail[i + 1].0)).sum::<f32>() / took;
        if speed < ROLLS {
            return None; // it may only sway
        }
        // The bend through three of its places some way from each other.
        let back = |of: usize| (0..of).rev().find(|&i| off(self.trail[i].0, self.trail[of].0) >= PLACES_APART).unwrap_or(0);
        let mid = back(n);
        let way = |a: usize, b: usize| {
            let (a, b) = (self.trail[a].0, self.trail[b].0);
            ((b[1] - a[1]).atan2(b[0] - a[0]), off(a, b))
        };
        let (turn, long) = way(mid, n);
        let bend = if mid > 0 {
            let (was, before) = way(back(mid), mid);
            let by = (turn - was + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            if by.abs() < 0.8 { (by * 2.0 / (long + before)).clamp(-0.4, 0.4) } else { 0.0 }
        } else {
            0.0
        };
        Some(Goes { at, speed, turn: turn + bend * long * 0.5, bend, ago })
    }

    /// Where it stands, if it rolled there.
    fn stands(&self) -> Option<Goes> {
        let &(at, _) = self.trail.back()?;
        let (from, _) = self.trail.iter().rev().find(|(p, _)| (p[0] - at[0]).hypot(p[1] - at[1]) > 0.1)?;
        Some(Goes { at, speed: 0.0, turn: (at[1] - from[1]).atan2(at[0] - from[0]), bend: 0.0, ago: 0.0 })
    }

    /// Its track goes over into an older one from here on, if there is one, as it ends or begins here ([`Sheet::goes_on`]).
    /// (Its tyre's pattern is only seen where no other is.)
    fn over_into(&self, s: &Sheet, at: [f32; 2], turn: f32, now: u64) -> Option<Line> {
        // (One whose track only begins to be there has nothing to go over with.)
        let b = if self.pass == 0 || self.deep > 0.0 || self.begun < 1.0 { None } else { s.goes_on(at, turn, self.half) }?;
        let tread = [self.tread[1], self.tread[1].wrapping_add((GOES_OVER / TREAD * FINE) as u16)];
        Some(Line { a: at, b, at: now, half: self.half, z: [self.z[1]; 2], whose: self.whose, pressed: false, pass: 15 << 11 | self.pass & (SINGLE | 0x7FF), tread })
    }

    /// Whether other wheels of its vehicle go before it.
    fn is_behind(&self) -> bool {
        self.pass >> 11 & 15 != 0
    }

    /// The same, but as all its vehicle goes on ([`Had::moves`]): what follows does not steer itself, and many places
    /// together say better which way it goes than its own few.
    fn goes_with(&self, whole: Option<Moves>) -> Option<Goes> {
        let g = self.goes()?;
        let Some(m) = whole.filter(|_| self.is_behind()) else { return Some(g) };
        let off = [g.at[0] - m.mid[0], g.at[1] - m.mid[1]];
        let by = [m.by[0] - m.turn * off[1], m.by[1] + m.turn * off[0]];
        let fast = by[0].hypot(by[1]);
        Some(if fast > 0.2 { Goes { turn: by[1].atan2(by[0]), bend: (m.turn / fast).clamp(-1.0, 1.0), ..g } } else { g })
    }

    /// From where its line ends to so far (m) beyond where it was found last: round the bend it goes round.
    fn ahead(&self, g: &Goes, long: f32) -> Vec<Line> {
        if !(0.03..=AHEAD_MOST).contains(&long) {
            return Vec::new();
        }
        let parts = (long * 3.0).ceil().clamp(1.0, 8.0);
        let (mut from, mut tread) = (self.at, self.tread[1]);
        (1..=parts as u32)
            .map(|i| {
                let on = long * i as f32 / parts;
                let turn = g.turn + g.bend * on * 0.5;
                let to = [g.at[0] + turn.cos() * on, g.at[1] + turn.sin() * on];
                let come = tread.wrapping_add_signed((self.comes * (to[0] - from[0]).hypot(to[1] - from[1])) as i16);
                let l = Line { a: from, b: to, at: 0, half: self.half, z: [self.z[1]; 2], whose: self.whose, pressed: false, pass: self.pass, tread: [tread, come] };
                (from, tread) = (to, come);
                l
            })
            .collect()
    }

    /// Rolls on to `to`; the line up to here if it ends now, as it is long enough or its way would be beside it.
    fn roll(&mut self, to: [f32; 2], z: i16, now: u64) -> Option<Line> {
        let (had, step, all) = ([self.at[0] - self.from[0], self.at[1] - self.from[1]], [to[0] - self.at[0], to[1] - self.at[1]], [to[0] - self.from[0], to[1] - self.from[1]]);
        let (long, far) = (had[0].hypot(had[1]), step[0].hypot(step[1]));
        let turned = |[x, y]: [f32; 2], v: [f32; 2]| (x * v[1] - y * v[0]).atan2(x * v[0] + y * v[1]);
        let beside = !(self.within[0]..=self.within[1]).contains(&turned(self.toward, all));
        let back = had[0] * step[0] + had[1] * step[1] < 0.0;
        let ends = long > 0.0 && (beside || back || long + far > LONG);
        let ended = ends.then(|| self.timed(Line { a: self.from, b: self.at, at: now, half: self.half, z: self.z, whose: self.whose, pressed: false, pass: self.pass, tread: self.tread }, self.since, self.begun));
        if ends || long == 0.0 {
            self.since = now as i64 - Life::now(self.whose).begins(self.begun);
        }
        self.begun += far / self.over;
        if ends {
            (self.from, self.z[0], self.tread[0]) = (self.at, self.z[1], self.tread[1]);
        }
        if ends || long == 0.0 {
            (self.toward, self.within) = (step, [-9.0, 9.0]);
        }
        let all = [to[0] - self.from[0], to[1] - self.from[1]];
        let (turn, by) = (turned(self.toward, all), (CHORD / all[0].hypot(all[1])).min(1.0).asin());
        self.within = [self.within[0].max(turn - by), self.within[1].min(turn + by)];
        (self.at, self.z[1], self.came) = (to, z, now);
        ended
    }

    /// Whether it digs now, as it `spins` (m/s, if that is known) faster than it goes and has for a while; it
    /// is asked for that only now and then.
    fn digs(&mut self, now: u64, spins: impl Fn() -> Option<f32>) -> bool {
        if now >= self.asks {
            self.asks = now + SPIN_LOOKS;
            let by = spins();
            self.slides = by.is_some_and(|by| by.abs() >= super::rubber::SLIDES);
            self.spins = if by.is_some_and(|by| by >= SPINS) { if self.spins == 0 { now } else { self.spins } } else { 0 };
        }
        self.spins != 0 && now - self.spins >= SPIN_FOR
    }

    /// A line of the strip it digs.
    fn digs_out(&self, a: [f32; 2], b: [f32; 2], z: [i16; 2], by: [f32; 2], at: u64) -> Line {
        Line { a, b, at, half: self.half.max(HALF_THIN), z, whose: self.whose, pressed: false, pass: 0, tread: by.map(deep) }
    }

    /// It rolls on to `to`, digging or not any more, before [`Wheel::roll`] is told of it: what is dug on the way, to be
    /// drawn. What of the strip ends goes to `keep`.
    fn tears(&mut self, to: [f32; 2], z: i16, digs: bool, now: u64, keep: &mut Vec<Line>) -> Option<Line> {
        let (was, at, high) = (self.deep, self.at, self.z[1]);
        let by = (to[0] - at[0]).hypot(to[1] - at[1]) / DIG_EASES;
        self.deep = if digs && was < DIGS { (was + by).min(DIGS) } else { (was - by).max(if digs { DIGS } else { 0.0 }) };
        if was <= 0.0 && self.deep <= 0.0 {
            return None;
        }
        let step = self.digs_out(at, to, [high, z], [was, self.deep], now);
        let (from, low, began) = *self.strip.get_or_insert((at, high, was));
        let (had, on) = ([at[0] - from[0], at[1] - from[1]], [to[0] - at[0], to[1] - at[1]]);
        let (long, far) = (had[0].hypot(had[1]), on[0].hypot(on[1]));
        let bends = (had[0] * on[1] - had[1] * on[0]).abs() > BEND * long * far || had[0] * on[0] + had[1] * on[1] < 0.0;
        // How deep it would be here if it was one line up to there.
        let here = began + (self.deep - began) * long / (long + far).max(0.01);
        if long > 0.0 && (bends || long + far > LONG || (here - was).abs() > 0.05) {
            keep.push(self.digs_out(from, at, [low, high], [began, was], now));
            self.strip = Some((at, high, was));
        }
        if self.deep <= 0.0 && let Some((from, low, began)) = self.strip.take() {
            keep.push(self.digs_out(from, to, [low, z], [began, 0.0], now));
        }
        Some(step)
    }

    /// It slides on to `to`, or does not any more, before [`Wheel::roll`] is told of it: a smooth groove with streaks along it in
    /// place of its tyre's pattern, to be drawn. What of it ends goes to `keep`. A tyre that is round in section leaves its own
    /// groove all the same: the points cannot show a smooth one that narrow.
    fn scrapes(&mut self, to: [f32; 2], z: i16, slides: bool, now: u64, keep: &mut Vec<Line>) -> Option<Line> {
        let slides = slides && self.half >= HALF_THIN && self.pass & SINGLE == 0;
        let on = [to[0] - self.at[0], to[1] - self.at[1]];
        if let Some((from, _)) = self.groove {
            let had = [self.at[0] - from[0], self.at[1] - from[1]];
            let (long, far) = (had[0].hypot(had[1]), on[0].hypot(on[1]));
            let bends = (had[0] * on[1] - had[1] * on[0]).abs() > BEND * long * far || had[0] * on[0] + had[1] * on[1] < 0.0;
            if !slides || long > 0.0 && (bends || long + far > LONG) {
                keep.extend(self.scraped());
                self.groove = None;
            }
        }
        if !slides {
            return None;
        }
        self.groove.get_or_insert((self.at, self.z[1]));
        Some(Line::scrape(self.at, to, [self.z[1], z], self.half, on, self.whose, now))
    }

    /// The groove that is not kept yet.
    fn scraped(&self) -> Option<Line> {
        let (from, z) = self.groove.filter(|g| g.0 != self.at)?;
        Some(Line::scrape(from, self.at, [z, self.z[1]], self.half, [self.at[0] - from[0], self.at[1] - from[1]], self.whose, self.seen))
    }

    /// What it digs where it stands and spins: the longer the deeper, and less and less of it to both sides of the place.
    /// Told of as it gets deeper, and again before that gets old.
    fn dig(&mut self, ahead: [f32; 2], now: u64) -> [Option<Line>; 2] {
        if self.stands.0 != self.at {
            (self.stands, self.told) = ((self.at, now), (0.0, 0));
        }
        let passed = now.saturating_sub(std::mem::replace(&mut self.deep_at, now)).min(100) as f32;
        if now - self.stands.1 < DIG_STANDS {
            return [None; 2];
        }
        self.deep = (self.deep + passed / DIG_FOR[usize::from(self.deep >= DIGS)]).min(1.0);
        let (was, when) = self.told;
        if self.deep < was + 0.15 && (self.deep < 1.0 || was >= 1.0) && now < when + DIGS_AGAIN {
            return [None; 2];
        }
        self.told = (self.deep, now);
        let (at, z, by) = (self.at, [self.z[1]; 2], self.deep);
        DIG_LONG.map(|long| Some(self.digs_out(at, [at[0] + ahead[0] * long, at[1] + ahead[1] * long], z, [by, 0.0], now)))
    }

    /// The strip that is not kept yet.
    fn torn(&self) -> Option<Line> {
        self.strip.filter(|s| s.0 != self.at).map(|(from, z, began)| self.digs_out(from, self.at, [z, self.z[1]], [began, self.deep], self.seen))
    }

    /// All that is not kept yet.
    fn rests(&self) -> impl Iterator<Item = Line> {
        self.rest().into_iter().chain(self.torn()).chain(self.scraped())
    }

    /// The same as it leaves the ground, or is somewhere else all at once: what it dug does not end there as if cut.
    fn leaves(&self) -> impl Iterator<Item = Line> {
        let ends = || {
            let (&(a, _), &(b, _)) = (self.trail.front()?, self.trail.back()?);
            let (long, by) = ((b[0] - a[0]).hypot(b[1] - a[1]), self.deep * DIG_EASES * 0.5);
            let to = [0, 1].map(|i| self.at[i] + (b[i] - a[i]) / long * by);
            (by > 0.0 && (0.02..JUMP).contains(&long)).then(|| self.digs_out(self.at, to, [self.z[1]; 2], [self.deep, 0.0], self.seen))
        };
        self.rests().chain(ends())
    }

    /// Its vehicle is this one's from now on; what is to be kept of what it left before.
    fn taken(&mut self, whose: Whose, now: u64) -> Option<Line> {
        if self.whose == whose {
            return None;
        }
        let before = self.rest();
        let (deep, strip, groove) = (self.deep, self.strip, self.groove);
        *self = Wheel { whose, pass: self.pass, tread: [self.tread[1]; 2], deep, strip, groove, ..Wheel::new(self.at, self.z[1], now, self.half) };
        before
    }

    /// The line that has not ended yet.
    fn rest(&self) -> Option<Line> {
        (self.from != self.at).then(|| self.timed(Line { a: self.from, b: self.at, at: self.seen, half: self.half, z: self.z, whose: self.whose, pressed: false, pass: self.pass, tread: self.tread }, self.since, self.begun))
    }
}

/// Which of these lines, of other wheels of its vehicle, were left just before one, in the same pass: in another one
/// it takes the snow those only pressed.
fn before<'a>(l: Line, others: impl Iterator<Item = &'a Line> + Clone, stays: Stays) -> impl Iterator<Item = &'a Line> + Clone {
    let later = (stays.of(l.whose) / LATER).min(LATER_MOST);
    let high = move |o: &Line| f32::from((o.z[0] - l.z[0]).abs().max((o.z[1] - l.z[1]).abs())) <= APART * PARTS;
    // Nor does one count where it begins bit by bit, or that of a wheel farther back: it ends sooner.
    let behind = |l: &Line| l.pass >> 11 & 15;
    let lasts = |l: &Line| { let [a, b] = l.times(); b.at - a.at };
    let most = stays.of(l.whose) as i64 / 3;
    others.filter(move |o| o.whose == l.whose && same_pass(o.pass, l.pass) && behind(o) <= behind(&l) && l.at.saturating_sub(o.at) <= later && lasts(o) <= most && high(o))
}

/// The place in the middle of one of these lines that is next to `p`, if a line half as wide as this has nothing more
/// than `by` m beside that one there.
fn lies_on<'a>(p: [f32; 2], half: f32, mut others: impl Iterator<Item = &'a Line>, by: f32) -> Option<[f32; 2]> {
    others.find_map(|o| {
        let (d, q) = ([o.b[0] - o.a[0], o.b[1] - o.a[1]], [p[0] - o.a[0], p[1] - o.a[1]]);
        let len2 = d[0] * d[0] + d[1] * d[1];
        let t = if len2 > 0.0 { ((q[0] * d[0] + q[1] * d[1]) / len2).clamp(0.0, 1.0) } else { 0.0 };
        ((q[0] - d[0] * t).hypot(q[1] - d[1] * t) + half <= o.half + by).then_some([o.a[0] + d[0] * t, o.a[1] + d[1] * t])
    })
}

/// Whether all of a line lies in what these left there just before ([`before`]); it goes on after one that was `kept`.
fn adds_nothing<'a>(l: &Line, others: impl Iterator<Item = &'a Line> + Clone, stays: Stays, kept: bool) -> bool {
    let others = before(*l, others, stays);
    (0..5).all(|i| {
        let t = i as f32 * 0.25;
        let p = [l.a[0] + (l.b[0] - l.a[0]) * t, l.a[1] + (l.b[1] - l.a[1]) * t];
        lies_on(p, l.half, others.clone(), if kept && i == 0 { ON_IT_AGAIN } else { ASIDE }).is_some()
    })
}

/// The lines and the squares the wind blew on about a place.
#[derive(Default)]
struct Found {
    lines: Vec<Line>,
    /// What lay there for long: it is part of the ground.
    plots: Vec<Arc<layer::Plot>>,
    /// What traffic wore there before, and how much of the snow that left.
    ruts: Vec<Arc<ruts::Plot>>,
    left: ruts::Left,
    seen: u16,
    swept: Vec<Arc<Swept>>,
    /// While the bubble is on, by which times their own are.
    by: Option<Bubble>,
    /// Those of which the large picture has to draw all anew.
    others: Vec<Line>,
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
    /// What wheels left as part of the ground, where the lines begin that wheels are rolling now, and when to look next how long
    /// lines have been there ([`Store::settle`]).
    layer: layer::Layer,
    ruts: ruts::Ruts,
    /// How high who looks is ([`Level::of`]; 0: not known).
    seen: u16,
    live: Vec<[f32; 2]>,
    next_count: u64,
    /// The lines that look another way since the large picture was told last.
    others: Vec<Line>,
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

    /// The prints of shoes no farther than that (m) from a place, the newest of each square first, and then those that are laid out on pavements.
    fn soles(&self, mid: [f32; 2], by: f32, now: u64) -> Vec<Sole> {
        let [lo, hi] = [-by, by].map(|by| Store::square(mid.map(|v| v + by)));
        let all = (lo[0]..=hi[0]).flat_map(|x| (lo[1]..=hi[1]).filter_map(move |y| self.squares.get(&[x, y])));
        all.flat_map(|v| v.iter().rev())
            .filter(|l| l.is_sole() && (l.b[0] - mid[0]).powi(2) + (l.b[1] - mid[1]).powi(2) < by * by)
            .filter_map(|l| Some(Sole::of(l, l.filled(now, self.bubble.stay(l.whose)))?.below(Level::below(self.seen, height_key(f32::from(l.z[0]) / PARTS, 0))).on(self.ruts.is_paved([0, 1].map(|i| (l.a[i] + l.b[i]) * 0.5)))))
            .chain(self.ruts.soles(mid, by, self.seen))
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
        (self.bubble.far > 0.0 || self.bubble.worn > 0).then_some(self.bubble)
    }

    /// The bubble is there now, and all stays so long: what came into it or went out of it goes by the other
    /// time from now on, and so do the oldest of too many.
    fn hold(&mut self, to: Bubble, now: u64) {
        let was = std::mem::replace(&mut self.bubble, to);
        (self.held, self.inside) = (now, 0);
        self.layer.hold(&was.life(Whose::Others), &to, now);
        if was.far == 0.0 && to.far == 0.0 && (was.out, was.worn) == (to.out, to.worn) {
            return;
        }
        // Of the squares only these have lines that are in it, or are to be; but other times are for all.
        let others = (was.out, was.stays, was.worn) != (to.out, to.stays, to.worn);
        let lives = [Whose::Others, Whose::Player, Whose::Nobody].map(|w| (was.life(w), to.life(w)));
        let about = [was, to].map(|b| [-1.0, 1.0].map(|by| Store::square(b.cam.map(|v| v + by * (b.far + ROOM + JUMP)))));
        let within = |at: &[i32; 2]| others || about.iter().any(|[lo, hi]| (0..2).all(|i| (lo[i]..=hi[i]).contains(&at[i])));
        for v in self.squares.iter_mut().filter(|(at, _)| within(at)).map(|(_, v)| v) {
            for l in v.iter_mut() {
                if l.is_rolled() {
                    let (was, by) = &lives[l.whose as usize];
                    l.go_by(was, &to, by, now);
                } else {
                    l.at = was.stay(l.whose).turn(l.at, to.line(l), to.stay(l.whose), now);
                }
            }
            let mut all = v.iter().filter(|l| is_in(l.at)).count();
            if all > MOST_IN {
                // Those that came first are first; the player's go last. What wheels rolled does not go, but becomes part of the
                // ground.
                let (his, rest): (Vec<&mut Line>, Vec<_>) = v.iter_mut().filter(|l| is_in(l.at)).partition(|l| l.whose == Whose::Player);
                for l in rest.into_iter().chain(his).take(OLDEST) {
                    if !l.is_rolled() {
                        l.at = to.stay(l.whose).goes_out(l.at, now);
                    } else if to.worn == 0 {
                        l.go_out(&to.life(l.whose), now);
                    } else {
                        let his = usize::from(l.whose == Whose::Player);
                        (self.count[1], self.count[0]) = (self.count[1] - his, self.count[0] + his);
                        l.joins(&to.life(l.whose), &to.life(Whose::Others), now);
                    }
                }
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
        Found { lines: std::mem::take(&mut self.fresh), swept, by: self.by(), others: std::mem::take(&mut self.others), left: self.ruts.left, seen: self.seen, ..Found::default() }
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
        let swept = self.swept.values().filter(|s| s.near(from, span)).cloned().collect();
        Found { lines: out, plots: self.layer.around(from, span), ruts: self.ruts.around(from, span), left: self.ruts.left, seen: self.seen, swept, by: self.by(), others: Vec::new() }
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
        self.layer.prune(&self.bubble.life(Whose::Others), self.bubble.cam, now);
        let lives = [Whose::Others, Whose::Player, Whose::Nobody].map(|w| Life { fresh: Stay([stays.of(w), inside.of(w)]), worn: self.bubble.worn_for(w) });
        loop {
            let mut count = [0; 2];
            self.squares.retain(|_, v| {
                v.retain(|l| {
                    let (at, stay) = Stay([stays.of(l.whose), inside.of(l.whose)]).of(l.at);
                    let there = if l.is_rolled() {
                        let life = &lives[l.whose as usize];
                        l.times().iter().any(|t| {
                            let is_old = life.worn[0] > 0 && life.used(*t, now) >= 1.0;
                            if is_old { !life.is_gone(*t, now) } else { now as i64 - t.at < [stays.of(l.whose), inside.of(l.whose)][usize::from(t.inside)] as i64 }
                        })
                    } else {
                        now as i64 - at < stay as i64
                    };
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
    /// Since when the vehicles about are known: no picture is made before that, and one at once then.
    known: Option<Instant>,
    /// Its texture in use, and when that was made.
    now: usize,
    when: Option<Instant>,
    old: Old,
    /// Streets are worn; that is laid out, or what lies below roofs; and it still is being done, so the first picture waits for it.
    ruts: bool,
    laid: bool,
    waits: bool,
}

struct Shared {
    /// The roads about, for [`ruts_thread`], whether it has laid out all of them, and whether it has let go of them and needs them once more.
    roads: Mutex<Option<Vec<roads::Road>>>,
    laid: AtomicBool,
    again: AtomicBool,
    /// The streets beyond the large picture.
    streets: Mutex<Option<Arc<afar::Streets>>>,
    lines: Mutex<Store>,
    /// The vehicles with less snow on them, and those beside them that have all of it.
    cars: Mutex<[Vec<Bared>; 2]>,
    far: Mutex<Far>,
}

/// The large picture, on a thread of its own: it takes long to draw and to hand over.
fn far_thread(shared: &Shared) {
    let mut large = Large::default();
    super::pace::comes(super::pace::Comes::Soon);
    loop {
        super::pace::round("the large picture", 700);
        super::pace::to(super::pace::SLEEPS);
        std::thread::sleep(Duration::from_millis(20));
        super::pace::to("waiting for the lines");
        large.round(shared);
    }
}

/// What that thread keeps of it.
#[derive(Default)]
struct Large {
    sheet: Option<Sheet>,
    /// When it was made last, and whether it is another one since.
    last: Option<Instant>,
    dirty: bool,
    /// How often it went off by then ([`Far::offs`]), and what it says of the vehicles.
    offs: u32,
    said: u64,
    /// The streets beyond as they are shown, how far, by how much snow is left there and by how strong it is.
    shown: Option<(Option<Arc<afar::Streets>>, f32, ruts::Left, usize)>,
}

impl Large {
    fn round(&mut self, shared: &Shared) {
        let Large { sheet, last, dirty, offs, said, shown } = self;
        let now = super::time();
        let (base, length, cam, going, known, when, ruts) = {
            let mut f = held(&shared.far);
            let (base, done) = (f.base, f.old.done());
            if !done.is_empty() {
                // Not while the other thread may wait.
                drop(f);
                done.into_iter().for_each(|tex| free(base, tex));
                return;
            }
            if f.offs != *offs {
                (*offs, *sheet) = (f.offs, None);
            }
            // With many not let go of yet (no frames drawn), none is added.
            if !f.on || f.old.len() > MOST_FAR || f.waits && sheet.is_none() {
                return;
            }
            (base, f.length.min(f.largest), f.cam, f.going, f.known, f.when, f.ruts)
        };
        if sheet.as_ref().is_some_and(|s| s.banded == super::plain()) {
            *sheet = None;
        }
        if known > when {
            (*dirty, *last) = (true, None);
        }
        let (side, every) = LENGTHS[length];
        let to = [cam[0] + going[0], cam[1] + going[1]];
        if sheet.as_ref().is_none_or(|s| s.side != side) || sheet.as_ref().is_some_and(|s| s.off(to, s.span() * LOOSE)) {
            let span = side as f32 * STEP;
            // Moved on, it takes only those from where it was not: the fresh ones come after.
            let found = held(&shared.lines).around([to[0] - span * 0.5, to[1] - span * 0.5], span);
            super::pace::to("moving on");
            super::pace::soon(true, || Sheet::lay(sheet, to, side, FADE, now, &found));
            super::pace::to("waiting for the lines");
            (*dirty, *last) = (true, None);
        }
        let (fresh, laid) = {
            let mut lines = held(&shared.lines);
            (lines.take_fresh(), lines.ruts.take(1))
        };
        let Some(s) = sheet else { return };
        super::pace::to("drawing");
        // The times of what it is given now are by these.
        s.tell(now, fresh.by.map_or_else(stays, |b| b.out));
        s.hold(fresh.by.unwrap_or_default());
        s.wear(fresh.left);
        s.see(fresh.seen);
        laid.into_iter().for_each(|(from, span)| s.laid(from, span));
        for l in &fresh.lines {
            *dirty |= s.draw(l);
        }
        for w in &fresh.swept {
            *dirty |= s.sweep(w, true);
        }
        fresh.others.iter().for_each(|l| s.again(l));
        *dirty |= s.refresh(|from, span| held(&shared.lines).around(from, span));
        // Where nobody drives it is made anew for the vehicles alone.
        *dirty |= coats::said_far(&held(&shared.cars)[0]) != *said;
        let mut others = None;
        if s.banded {
            let streets = ruts.then(|| held(&shared.streets).clone()).flatten();
            // (Where none were shown before all are at once: also after a jump, as none are known about there at first.)
            let far = afar::known(streets.as_deref(), s.mid(), shown.as_ref().filter(|s| s.0.is_some() && s.1 > 0.0).map(|s| s.1));
            let strength = super::strengths()[usize::from(super::in_city(s.mid()) > 0.5)];
            let same = |(had, to, by, was): &(Option<Arc<_>>, f32, ruts::Left, usize)| {
                had.as_ref().map(Arc::as_ptr) == streets.as_ref().map(Arc::as_ptr) && (*to - far).abs() < 1.0 && !fresh.left.differs(by) && *was == strength
            };
            if s.beyond.is_none() || !shown.as_ref().is_some_and(same) {
                (others, *dirty) = (Some((streets, far, fresh.left, strength)), true);
            }
        }
        if known.is_none() || !*dirty || last.is_some_and(|t| (t.elapsed().as_millis() as u64) < every) {
            return;
        }
        let started = Instant::now();
        if let Some((streets, far, left, strength)) = others {
            s.show(afar::Beyond::of(side, s.mid(), streets.as_deref(), far, &left, strength));
            *shown = Some((streets, far, left, strength));
        }
        // On all the way they take until the next picture.
        let mut was = Vec::new();
        let [cars, whole] = held(&shared.cars).clone();
        *said = coats::said_far(&cars);
        coats::put_far(&cars, &whole, (-0.1, every as f32 / 1000.0 + 0.1), &mut s.packed, s.from, side / 4, &mut was, |i| s.banded && afar::Beyond::is_band(side, i % (side / 4), i / (side / 4)));
        super::pace::to("the texture");
        let tex = make(base, &s.packed, side, BC1, false);
        was.into_iter().rev().for_each(|(i, p)| s.packed[i] = p);
        if tex != 0 && super::finished() {
            std::thread::sleep(LATE * 3);
        }
        let mut f = held(&shared.far);
        if tex == 0 {
            // Too large for it, maybe: the next smaller one from now on.
            f.largest = length.saturating_sub(1);
            tracing::warn!("snow tracks: the game made no texture of {side} points");
            drop(f);
            std::thread::sleep(Duration::from_secs(if length == 0 { 60 } else { 1 }));
            return;
        }
        if !f.on || f.offs != *offs {
            free(base, tex);
            return;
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
        (f.now, f.when) = (tex, Some(started));
        (*dirty, *last) = (false, Some(started));
    }
}

/// What takes a while and is always the same: before it is needed.
pub(super) fn makes_ready() {
    ruts::makes_ready();
}

/// Lays out what traffic wore on the streets about, on a thread of its own: where all is new that takes some tenths of a second.
fn ruts_thread(shared: &Shared) {
    let (mut laid, mut said) = (ruts::Laid::default(), 0);
    super::pace::comes(super::pace::Comes::Soon);
    loop {
        super::pace::round("worn streets", 700);
        super::pace::to(super::pace::SLEEPS);
        std::thread::sleep(Duration::from_millis(30));
        super::pace::to("looking");
        lay_out(shared, &mut laid, &mut said);
    }
}

/// `said`: how often the log was told of it.
fn lay_out(shared: &Shared, laid: &mut ruts::Laid, said: &mut u32) {
    let (on, base, cam, length, ruts) = {
        let f = held(&shared.far);
        (f.on && f.laid, f.base, f.cam, f.length.min(f.largest), f.ruts)
    };
    if !on {
        if laid.rests(super::instant()) {
            // Some 50 MB where streets are many: that takes a while, in which nobody is to wait for the lines.
            shared.again.store(true, Ordering::Release);
            *laid = ruts::Laid::default();
            *held(&shared.streets) = None;
            let gone = std::mem::take(&mut held(&shared.lines).ruts);
            drop(gone);
        }
        return;
    }
    let (roads, mut any) = (held(&shared.roads).take(), false);
    if let Some(roads) = roads {
        any = !roads.is_empty();
        laid.others(base, roads);
    }
    laid.look(base, cam, super::ticks());
    let far = LENGTHS[length].0 as f32 * STEP * (0.5 + AHEAD + LOOSE);
    let from = Instant::now();
    let others = || held(&shared.roads).is_some();
    // Nobody waits for more than what is near.
    let all = laid.goes_on(cam, far, &|with| with(&mut held(&shared.lines).ruts), &others, &|| shared.laid.store(true, Ordering::Release));
    shared.laid.store(all && !others(), Ordering::Release);
    if ruts && !super::plain() && let Some(streets) = laid.far_off(base, cam, super::ticks()) {
        if !streets.pieces.is_empty() && *said < 3 {
            tracing::info!("snow tracks: streets far off: {}", streets.says(cam));
        }
        *held(&shared.streets) = Some(Arc::new(streets));
    }
    if all && any && *said < 3 {
        *said += 1;
        tracing::info!("snow tracks: worn streets within {far:.0} m, laid out in {:.0} ms: {}", from.elapsed().as_secs_f32() * 1000.0, laid.says(&held(&shared.lines).ruts, base, cam));
    }
}

/// The small picture the snow pass is to take for its near tiles: its texture and
/// south-west corner, and the renderer it is for.
struct Tile {
    tex: usize,
    /// It is in blocks: one pass of wheels is seen as in the large one.
    blocks: bool,
    /// It says where water stands, and how much of the snow wheels dug out.
    water: bool,
    dug: bool,
    /// Whether a groove is in it, and a print that is worn out.
    grooves: bool,
    worn: bool,
    from: [f32; 2],
    rend: usize,
    /// When the vehicles were where their records say.
    when: Option<Instant>,
    /// A wheel that rolls, and where it was and went as this was made ([`Ends`]).
    wheel: Option<(usize, Goes)>,
    /// The nearest of them, for each frame.
    riders: Option<coats::Riders>,
}

/// Pictures the pass has not taken yet, each with when the wheels in it were looked at. The game moves its world on while the
/// last frame is still to be drawn: a picture made then has tracks up to where the wheels are in the next one, ahead of where
/// this one shows them. So a frame takes the newest picture made before it was closed.
struct Queue<T> {
    next: VecDeque<(Instant, T)>,
    /// When the last frame of each number was closed.
    closed: [Option<Instant>; 2],
    /// Those that are never used.
    skipped: Vec<T>,
}

impl<T> Queue<T> {
    const fn new() -> Queue<T> {
        Queue { next: VecDeque::new(), closed: [None; 2], skipped: Vec::new() }
    }

    fn add(&mut self, made: Instant, one: T) {
        // The last one is for a frame that was closed before this one was made, or for none.
        if let Some((was, _)) = self.next.back() && !self.closed.iter().flatten().any(|c| (*was..made).contains(c)) {
            self.skipped.extend(self.next.pop_back().map(|n| n.1));
        }
        self.next.push_back((made, one));
        // No frame that is still to be drawn was closed before the first of these.
        if let Some(first) = self.closed.iter().flatten().min() {
            let old = self.next.iter().skip(1).take_while(|n| n.0 <= *first).count();
            self.skipped.extend(self.next.drain(..old).map(|n| n.1));
        }
    }

    /// The one for the frame with this number, if it is another than the last taken; the newest, if it is not known when that
    /// was closed.
    fn take(&mut self, frame: Option<usize>) -> Option<T> {
        let closed = frame.and_then(|f| self.closed.get(f).copied().flatten());
        let n = self.next.iter().take_while(|n| closed.is_none_or(|c| n.0 <= c)).count().checked_sub(1)?;
        self.skipped.extend(self.next.drain(..n).map(|n| n.1));
        self.next.pop_front().map(|n| n.1)
    }

    /// None of those that wait is used.
    fn drop_all(&mut self) {
        self.skipped.extend(self.next.drain(..).map(|n| n.1));
    }
}

/// Held only while [`TILE`] is, or alone.
static WAITING: Mutex<Queue<(Tile, Vec<Bared>)>> = Mutex::new(Queue::new());

impl Tile {
    /// The pass takes another picture from now on; what this one was goes to those that are let go.
    fn turn(&mut self, to: Tile, bared: &[Bared], skipped: &mut Vec<(Tile, Vec<Bared>)>) {
        let mut riders = self.riders.take().unwrap_or_default();
        riders.now(bared);
        let was = std::mem::replace(self, Tile { riders: Some(riders), ..to });
        skipped.push((was, Vec::new()));
    }
}

static TILE: Mutex<Tile> = Mutex::new(Tile { tex: 0, blocks: false, water: false, dug: false, grooves: false, worn: false, from: [0.0; 2], rend: 0, when: None, wheel: None, riders: None });
static ORIG_BIND: AtomicUsize = AtomicUsize::new(0);
/// How much later (s) a wheel is where the frames that take a picture show it than where it was found as that was made.
/// It depends on the layer and on how many frames there are, so one that rolls is looked at as each frame is closed (see
/// [`coats::Riders`] for why then): at least and at most lately. A track that ends behind its wheel is below the car, and one
/// ahead of it is seen from the front. So the least is for a vehicle's first wheels, before which nothing may be seen in
/// any frame, and the most for those behind them, before which there is a track anyhow.
struct Ends {
    wheel: usize,
    /// Where it was as the last frame of each number was closed.
    closed: [Option<[f32; 2]>; 2],
    late: [f32; 2],
    known: u32,
}

static ENDS: Mutex<Ends> = Mutex::new(Ends { wheel: 0, closed: [None; 2], late: [0.0; 2], known: 0 });

impl Ends {
    /// So many frames say enough; and with each the least and the most come so much (of 1) nearer to it.
    const ENOUGH: u32 = 10;
    const BACK: f32 = 0.01;
    /// One frame changes the most by no more than this (s).
    const STEP: f32 = 0.02;
    /// Slower (m/s) a wheel says little.
    const FAST: f32 = 3.0;

    /// Both times, if they are known, and the wheel looked at for them with where it goes: the same one as long as
    /// it rolls, else the player's or the fastest.
    fn of(&mut self, wheels: &HashMap<usize, Wheel>, mid: [f32; 2]) -> (Option<[f32; 2]>, Option<(usize, Goes)>) {
        let goes = |w: &Wheel| w.goes().filter(|g| g.speed > Ends::FAST && (g.at[0] - mid[0]).hypot(g.at[1] - mid[1]) < CLOSE);
        let one = wheels.get(&self.wheel).and_then(goes).map(|g| (self.wheel, g)).or_else(|| {
            let all = wheels.iter().filter_map(|(at, w)| Some((w.whose == Whose::Player, *at, goes(w)?)));
            let (_, at, g) = all.max_by(|a, b| a.0.cmp(&b.0).then(a.2.speed.total_cmp(&b.2.speed)))?;
            (self.wheel, self.closed) = (at, [None; 2]);
            Some((at, g))
        });
        ((self.known >= Ends::ENOUGH).then_some(self.late), one)
    }

    /// A frame with this number takes a picture made when a wheel was there and went so.
    fn seen(&mut self, wheel: usize, g: &Goes, frame: usize) {
        let Some(at) = self.closed.get(frame).copied().flatten().filter(|_| wheel == self.wheel) else { return };
        let (off, (sin, cos)) = ([at[0] - g.at[0], at[1] - g.at[1]], g.turn.sin_cos());
        let (late, aside) = ((off[0] * cos + off[1] * sin) / g.speed - g.ago, off[1] * cos - off[0] * sin);
        if aside.abs() > 1.0 || !(-0.1..0.25).contains(&late) {
            return; // it was put elsewhere, or stopped
        }
        let [least, most] = if self.known == 0 { [late; 2] } else { self.late };
        // (One that the game was long about says little of the others.)
        let upper = late.min(most.max(0.0) + Ends::STEP);
        let back = |was: f32| was + (late - was) * Ends::BACK;
        self.late = [late.min(back(least)), upper.max(back(most))];
        self.known = self.known.saturating_add(1);
        if self.known == 300 {
            tracing::info!("snow tracks: a wheel is at least {:.0} ms farther on in the frame than in the picture, at most {:.0}", self.late[0] * 1000.0, self.late[1] * 1000.0);
        }
    }
}

/// The pass was told of the nearest vehicles once: that works here.
static TELLS: AtomicBool = AtomicBool::new(false);

/// In the last word, the age (less than 2 s, so its number has no such bit): the small picture says where water
/// stands ([`water`]).
const WATER_THERE: u32 = 1 << 30;
/// And in its last bit, which is less than a millionth of a second: there is something in it that a wheel dug.
const DUG_THERE: u32 = 1;
/// And in the one before that, that there is a groove in it ([`GROOVES`]).
const GROOVES_THERE: u32 = 2;
/// The bits above these two, which are less than 30 microseconds: how dark and how smooth the ground is that tracks bared
/// ([`wet::bared`]).
const BARED: u32 = 0x3FF << 2;
/// And above those, half a millisecond at the most with the next one: how thin the snow is on hard ground ([`soles::thin`]).
const HOW_THIN: u32 = 7 << 12;
/// And above those, whether a print in it is worn out ([`soles::Said::worn`]).
const WORN_THERE: u32 = 1 << 15;

/// That about a place. (One for a whole picture, as the city's edge is far from any street.)
fn thin_at(mid: [f32; 2]) -> u32 {
    soles::thin(super::strengths()[usize::from(super::in_city(mid) > 0.5)])
}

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
            if which == 0 {
                let mut next = held(&WAITING);
                if next.next.back().is_some_and(|n| n.1.0.rend == r) && let Some((tile, bared)) = next.take(drawn_frame()) {
                    t.turn(tile, &bared, &mut next.skipped);
                }
            }
            let ago = t.when.map_or(0.0, |w| w.elapsed().as_secs_f32().min(MOST_AGO));
            let ours = if t.rend == r && which == 0 { t.tex } else { 0 };
            let frame = if ours != 0 { drawn_frame() } else { None };
            if let (Some(frame), Some((wheel, goes))) = (frame, &t.wheel) {
                held(&ENDS).seen(*wheel, goes, frame);
            }
            let told = t.riders.as_mut().filter(|r| ours != 0 && r.any()).map(|r| r.told(frame, frame.and_then(drawn_from)));
            let mut words = tile_words(t.from, ago);
            words[8] += u32::from(t.blocks);
            let thin = thin_at(t.from.map(|v| v + NEAR_SPAN * 0.5));
            words[11] = words[11] & !(DUG_THERE | GROOVES_THERE | BARED | HOW_THIN | WORN_THERE) | if t.worn { WORN_THERE } else { 0 } | thin << HOW_THIN.trailing_zeros() | wet::bared() << BARED.trailing_zeros() | if t.water { WATER_THERE } else { 0 } | if t.dug { DUG_THERE } else { 0 } | if t.grooves { GROOVES_THERE } else { 0 };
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

/// Where the last frame that was made is seen from (east, north); the middle of the map if that is not known.
pub(super) fn seen_from(base: usize) -> [f32; 3] {
    let frame = rd::<u32>(base + RVA_FRAME_MADE).filter(|&n| n < 2).unwrap_or(0);
    drawn_from(frame as usize).map_or([0.0; 3], |c| [c[0], c[1], 0.0])
}

/// A place as the game keeps it, with the squares it is in or without, in metres from the middle of the map (east, north, up). None: that is no place.
pub(crate) fn in_metres(v: [f32; 4]) -> Option<[f32; 3]> {
    [place(v), [v[0], v[1], v[2]]].into_iter().find(|c| c.iter().all(|v| v.abs() < 20_000.0))
}

/// From where the last frame that was made is seen, with how high that is, and which way it looks (east, north, up). None: that is not known.
pub(crate) fn eye_and_way() -> Option<([f32; 3], [f32; 3])> {
    let base = super::BASE.load(Ordering::Acquire);
    let frame = rd::<u32>(base + RVA_FRAME_MADE).filter(|&n| base != 0 && n < 2)? as usize;
    let at = base + RVA_CAMERAS + frame * CAMERA + CAMERA_AT;
    let eye = in_metres(rd::<[f32; 4]>(at)?)?;
    // Its axes stand before that: to the right, up, and back.
    let back = rd::<[f32; 4]>(at - 0x10)?;
    let long = back[..3].iter().map(|v| v * v).sum::<f32>().sqrt();
    let way = if (long - 1.0).abs() < 0.02 { [-back[0], -back[1], -back[2]] } else { [0.0; 3] };
    Some((eye, way))
}

/// The game closing a frame: all in it is as it will be drawn, and nothing moves on before this
/// is back.
unsafe extern "C" fn my_close() {
    let base = super::BASE.load(Ordering::Acquire);
    if let Some(made) = rd::<u32>(base + RVA_FRAME_MADE).filter(|&n| base != 0 && n < 2) {
        if let Some(r) = held(&TILE).riders.as_mut().filter(|r| r.any()) {
            r.closed(made as usize);
        }
        held(&WAITING).closed[made as usize] = Some(super::instant());
        let mut e = held(&ENDS);
        if e.wheel != 0 {
            e.closed[made as usize] = rd::<Contact>(e.wheel + 0xA0).filter(|c| c.touch != 0).map(|c| [c.at[0], c.at[1]]);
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
/// Its tyre's width (m), as wide as the game's own bounds of the wheel are.
const WHEEL_WIDTH: usize = 0x1298;
/// The log has had the widths of so many wheels of what has two.
static TWO_WHEELS_SAID: AtomicUsize = AtomicUsize::new(0);
/// It spins from so many m/s on that its tread is faster than it goes itself, and takes the snow once it has
/// for so long (ms). So often it is looked at.
const SPINS: f32 = 5.0;
const SPIN_FOR: u64 = 200;
const SPIN_LOOKS: u64 = 50;
/// How deep it digs, 0 to 1: as it rolls on so deep, and all of it only where it stands and spins on. Of its way it takes so
/// many m from none to the deepest, and back; where it stands so long (ms), up to the first and from there on.
const DIGS: f32 = 0.75;
const DIG_EASES: f32 = 2.4;
const DIG_FOR: [f32; 2] = [660.0, 16_000.0];
/// It stands if it did not roll on for so long (ms). Then it digs so far behind it and ahead of it (m), too, and that is told
/// again after so long (ms).
const DIG_STANDS: u64 = 250;
const DIG_LONG: [f32; 2] = [-1.5, 0.6];
const DIGS_AGAIN: u64 = 3000;

/// Notes in the log which sets of snow tiles of its own the game's renderer knows, and how many tiles are registered: this
/// only reads, and tells whether the game's data has a layout for them.
fn game_tiles(rend: usize) {
    /// The set of the detailed winter snow ("xmas_coverage"), and the bytes from one set to the next.
    const WINTER: u32 = 0x9F35_EDC1;
    const SET: usize = 0x38;
    let count = rd::<u16>(rend + 0x70).unwrap_or_default();
    let list = rd::<usize>(rend + 0x68).filter(|&l| l > 0x10000);
    let sets: Vec<u32> = list.map(|l| (0..usize::from(count).min(16)).filter_map(|i| rd::<u32>(l + i * SET)).collect()).unwrap_or_default();
    let tiles = rd::<u32>(rend + 0x38).unwrap_or_default();
    let map = [0xF0, 0xF4, 0xFC].map(|at| rd::<u32>(rend + at).unwrap_or_default());
    tracing::info!("snow tiles of the game: {count} sets {sets:08x?}, winter set {}, {tiles} tiles registered, map {map:x?}", if sets.contains(&WINTER) { "there" } else { "not there" });
}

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

/// The game's table of materials. And what a wheel has of the ground below it: the number of its material.
pub(super) const RVA_MATERIALS: usize = 0xA9B_33C0;
const WHEEL_MATERIAL: usize = 0x128;
/// What kind of ground a material is to the game's effects, by its place in the list of these: from sand to leaves and twigs all
/// but ice is soft. Before them are concrete, tarmac and other stone, after them metal, wood and what things are made of.
pub(super) const MATERIAL_KIND: usize = 0x40;
const SOFT_KINDS: std::ops::RangeInclusive<u32> = 12..=88;
/// The game has the names of the kinds in a list (0x652_41E0) that begins with the one of -1, none: there 23 is ice, 24 loose
/// snow, 25 pressed snow and 26 slush.
const ICE: u32 = 23;

/// The table as it is read: which bits of a material's number are its place there (+0x10), how many there are, how large each
/// is and where the first is.
pub(super) struct Materials {
    bits: u64,
    pub many: u32,
    size: u32,
    first: usize,
}

impl Materials {
    pub(super) fn of(base: usize) -> Option<Materials> {
        let table = rd::<usize>(base + RVA_MATERIALS).filter(|t| *t > 0x10000)?;
        let [many, size] = rd::<[u32; 2]>(table + 0x18)?;
        Some(Materials { bits: rd(table + 0x10)?, many, size, first: rd(table + 0x20)? })
    }

    /// Which bits of a material's number say which one it is.
    pub(super) fn bits(&self) -> u64 {
        self.bits
    }

    /// Where the material with this number is.
    pub(super) fn at(&self, number: u64) -> Option<usize> {
        let n = u32::try_from(number & self.bits).ok().filter(|n| *n < self.many)?;
        Some(self.first + n as usize * self.size as usize)
    }

    /// The kind of ground it is.
    pub(super) fn kind(&self, number: u64) -> Option<u32> {
        rd(self.at(number)? + MATERIAL_KIND)
    }
}

/// The kinds of ground below the wheels of a set, as far as they are to be had.
fn kinds_below(base: usize, set: usize) -> Vec<u32> {
    let Some(all) = Materials::of(base) else { return Vec::new() };
    let wheels = rd::<SetHead>(set + 0x90).map(|h| wheels_of(&h)).unwrap_or_default();
    let touch = wheels.into_iter().filter(|&w| w > 0x10000 && rd::<u32>(w + 0xA0).is_some_and(|t| t != 0));
    touch.filter_map(|w| all.kind(rd(w + WHEEL_MATERIAL)?)).collect()
}

/// Whether most of such ground is soft: then more snow lies below what stands there, as it does where nothing says.
fn is_soft(kinds: &[u32]) -> bool {
    kinds.iter().filter(|k| SOFT_KINDS.contains(k) && **k != ICE).count() * 2 >= kinds.len()
}

/// Draws the wheels' tracks on, for one picture, to where they will be once that is seen, and from there over into the
/// track that is there before them: their vehicle's first wheels' or an older one. `late`: how much later that is
/// ([`Ends`]) than they were found where they are, or (s) than now, as far as can be guessed. What that changed, and
/// whether any rolls.
fn draw_on(s: &mut Sheet, had: &HashMap<usize, Had>, wheels: &HashMap<usize, Wheel>, late: Result<[f32; 2], f32>) -> (Noted, bool) {
    let (mut was, mut rolls, mid) = (Noted::default(), false, s.mid());
    for had in had.values() {
        let whole = had.moves(wheels);
        for w in had.wheels.iter().filter_map(|(w, _)| wheels.get(w)) {
            let goes = w.goes_with(whole);
            rolls |= goes.is_some();
            // Under one that stands farther off its end is not told from where the last step ended.
            let near = (w.at[0] - mid[0]).hypot(w.at[1] - mid[1]) < CALM;
            let Some(g) = goes.or_else(|| w.stands().filter(|_| near)) else { continue };
            // How far it goes on: as a vehicle's first wheels, before which nothing hides a track, or up to them. (A guess is not
            // good enough for the first, and no number is no way at all.)
            let lead = |n: usize| late.map_or_else(|by| if n == 0 { by.min(0.0) } else { by }, |by| by[n] + g.ago);
            let on = |n: usize, most: f32| Some(g.speed * lead(n) * [SURELY, 1.0][n] + FARTHER[n]).filter(|v| v.is_finite()).unwrap_or(0.0).min(most);
            let first = if w.is_behind() { had.wheels.iter().filter_map(|(o, _)| wheels.get(o)).filter(|o| !o.is_behind()).map(|o| [o.at[0] - w.at[0], o.at[1] - w.at[1]]).min_by(|a, b| a[0].hypot(a[1]).total_cmp(&b[0].hypot(b[1]))) } else { None };
            let short = on(0, AHEAD_MOST);
            let long = match first {
                _ if !w.is_behind() => short,
                None => on(1, AHEAD_MOST),
                Some(o) => {
                    let (far, off) = (o[0].hypot(o[1]), (g.turn - o[1].atan2(o[0])).sin());
                    let below = (1..=20).map(|i| i as f32 * AHEAD_MOST / 20.0).take_while(|d| (d * off + d * d * g.bend * 0.5).abs() < BESIDE_IT && *d < far - SHORT_OF).last();
                    on(1, below.unwrap_or(0.0)).max(short)
                }
            };
            let ahead = w.ahead(&g, long);
            ahead.iter().for_each(|l| _ = s.draw_noting(l, Some(&mut was)));
            // The strip it digs lies on its track, and none is before it yet.
            if w.deep > 0.0 {
                w.ahead(&g, short.min(long)).iter().for_each(|l| _ = s.draw_noting(&Line { pass: 0, tread: [deep(w.deep); 2], ..*l }, Some(&mut was)));
            }
            let end = ahead.last().map_or((w.at, g.turn), |l| (l.b, (l.b[1] - l.a[1]).atan2(l.b[0] - l.a[0])));
            // Before a vehicle's first wheels nothing hides that.
            if (w.is_behind() || g.speed == 0.0) && let Some(l) = w.over_into(s, end.0, end.1, 0) {
                s.draw_noting(&l, Some(&mut was));
            }
        }
    }
    (was, rolls)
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

/// So many times a vehicle may be taken to be as it was (see [`Had`]), and for so long (ms) its wheels to be where they were on it.
const SAME: u8 = 15;
const MEASURED: u64 = 500;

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
    /// What else is known of it by now, and the wheels of one that was here before it, or of itself at an earlier time.
    seen: worn::Seen,
    before: Vec<usize>,
    /// Where its wheels are on it: how far ahead, to the left and up (m), when that is measured next, and whether they are taken to
    /// be there now ([`Had::by_its_body`]).
    on_it: Vec<(usize, [f32; 3])>,
    measured: u64,
    by_body: bool,
    /// Where its track begins for no reason once it goes on, and why, for the log.
    begins: Option<([f32; 2], String)>,
    /// How much its track is beside its wheels now (0 to 1).
    strays: f32,
    /// What its first wheel had as it was read last: the places here may be beside those of the wheels ([`Had::stray`]).
    read: Option<Contact>,
}

/// The game's drivers all go just along the middle of a lane, and their tracks would lie in each other as rails. So those of others are put beside their wheels
/// by some dm, now to the one side and now to the other, by where they are ([`ruts::strays`]): wholly from the second of these on from the camera (m), and
/// nothing up to the first, as they are to begin below the wheels where that is seen. That comes over no less than the first of these m of a vehicle's way and goes over
/// the second, and by nothing else: one that stands stays where it is in the snow. A vehicle slower than the last (m/s) strays the less the slower it is, so it stops
/// on its track.
const STRAYS_FROM: [f32; 2] = [25.0, 55.0];
const STRAYS_AFTER: [f32; 2] = [20.0, 8.0];
const STRAYS_FAST: f32 = 10.0;
#[cfg(test)]
thread_local! {
    /// The tests go by where wheels are, but for the one of this.
    static STRAY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl Had {
    /// Puts its wheels where its track is to be. Those of one axle by the same, and those behind just as those before them were there.
    fn stray(&mut self, way: &Way) {
        #[cfg(test)]
        if !STRAY.get() {
            return;
        }
        let there = || self.wheels.iter().filter(|(_, c)| c.touch != 0 && c.at.iter().all(|v| v.is_finite()));
        let many = there().count();
        if self.strays <= 0.0 || way.ahead == [0.0; 2] || many == 0 {
            return;
        }
        let mid = [0, 1].map(|i| there().map(|(_, c)| c.at[i]).sum::<f32>() / many as f32);
        let [x, y] = way.ahead;
        for (_, c) in self.wheels.iter_mut().filter(|(_, c)| c.touch != 0 && c.at.iter().all(|v| v.is_finite())) {
            let along = (c.at[0] - mid[0]) * x + (c.at[1] - mid[1]) * y;
            let by = ruts::strays([mid[0] + x * along, mid[1] + y * along], usize::from(way.vehicle)) * self.strays;
            (c.at[0], c.at[1]) = (c.at[0] + y * by, c.at[1] - x * by);
        }
    }

    /// It went on so far (m): how much its track is beside its wheels from now on.
    fn strays_on(&mut self, went: f32, cam: [f32; 3]) {
        let Some((_, c)) = self.wheels.iter().find(|(_, c)| c.touch != 0 && c.at.iter().all(|v| v.is_finite())) else { return };
        let far = (((c.at[0] - cam[0]).hypot(c.at[1] - cam[1]) - STRAYS_FROM[0]) / (STRAYS_FROM[1] - STRAYS_FROM[0])).clamp(0.0, 1.0);
        let fast = self.seen.goes.map_or(0.0, |v| v[0].hypot(v[1]));
        let to = far * far * (3.0 - 2.0 * far) * (fast / STRAYS_FAST).min(1.0);
        self.strays += (to - self.strays).clamp(-went / STRAYS_AFTER[1], went / STRAYS_AFTER[0]);
    }

    /// The wheels as they are now. The game moves a vehicle on once a frame, all of it, and we
    /// look more often: while its first wheel touches the very same point, so do the others.
    fn look(was: Option<Had>, set: usize, now: u64) -> Option<Had> {
        let same = |h: &Had| h.times < SAME && h.wheels.first().zip(h.read).is_some_and(|((w, _), c)| c.touch != 0 && rd(w + 0xA0) == Some(c));
        if was.as_ref().is_some_and(same) {
            return was.map(|h| Had { times: h.times + 1, ..h });
        }
        let id = worn::id_of(set);
        let head = rd::<SetHead>(set + 0x90)?;
        let wheels: Vec<(usize, Contact)> = wheels_of(&head).into_iter().filter(|&w| w > 0x10000).filter_map(|w| Some((w, rd(w + 0xA0)?))).collect();
        let read = wheels.first().map(|(_, c)| *c);
        match was {
            Some(h) if h.seen.id == id => Some(Had { head, wheels, times: 0, read, ..h }),
            // The game keeps another vehicle there now.
            was => {
                let before = was.iter().flat_map(|h| &h.wheels).chain(&wheels).map(|(w, _)| *w).collect();
                Some(Had { head, wheels, times: 0, left: VecDeque::new(), way: None, pulls: None, ask: 0, seen: worn::Seen::new(id, now), before, on_it: Vec::new(), measured: 0, by_body: false, begins: None, strays: 0.0, read })
            }
        }
    }

    /// The game does not always say what is under the wheels of others: for all of a vehicle it may say nothing for some seconds while
    /// that drives on. As long as it stands upright on a road, as high over that as before, its wheels are taken to be where it has them.
    fn by_its_body(&mut self, set: usize, roads: &roads::Lanes, now: u64) {
        let touches = self.wheels.iter().any(|(_, c)| c.touch != 0);
        self.by_body &= !touches;
        // (Where they are on it is measured now and then, as the game has just moved both.)
        if touches && (self.times > 0 || now < self.measured) {
            return;
        }
        let Some((at, faces)) = marks::upright(set) else { return };
        if touches {
            self.measured = now + MEASURED;
            for (w, c) in self.wheels.iter().filter(|(_, c)| c.touch != 0) {
                let d = [c.at[0] - at[0], c.at[1] - at[1]];
                let place = [d[0] * faces[0] + d[1] * faces[1], d[1] * faces[0] - d[0] * faces[1], c.at[2] - at[2]];
                match self.on_it.iter_mut().find(|p| p.0 == *w) {
                    Some(p) => p.1 = place,
                    None => self.on_it.push((*w, place)),
                }
            }
            return;
        }
        let now = |[ahead, left, up]: [f32; 3]| [at[0] + faces[0] * ahead - faces[1] * left, at[1] + faces[1] * ahead + faces[0] * left, at[2] + up];
        let all: Vec<(usize, Contact)> = self.on_it.iter().map(|(w, p)| (*w, Contact { touch: 1, _other: [0; 3], at: now(*p) })).collect();
        self.by_body = !all.is_empty() && all.iter().all(|(_, c)| roads.is_road(c.at));
        if self.by_body {
            self.wheels = all;
        }
    }

    /// How far its wheels, and these of what it pulls, are from its first (m).
    fn long(&self, pulled: &[(usize, Contact)]) -> f32 {
        let Some((_, Contact { at: a, .. })) = self.wheels.first() else { return 0.0 };
        self.wheels.iter().chain(pulled).map(|(_, c)| (c.at[0] - a[0]).hypot(c.at[1] - a[1])).filter(|v| *v < 40.0).fold(0.0, f32::max)
    }

    /// How it moves as a whole, by where its wheels were at one look some way back and where they are now.
    fn moves(&self, wheels: &HashMap<usize, Wheel>) -> Option<Moves> {
        let trails: Vec<_> = self.wheels.iter().filter(|(_, c)| c.touch != 0).filter_map(|(w, _)| Some(&wheels.get(w)?.trail)).collect();
        let first = trails.first()?;
        let &(at, last) = first.back()?;
        let &(_, from) = first.iter().rev().find(|(p, _)| (p[0] - at[0]).hypot(p[1] - at[1]) >= TOGETHER).or(first.front())?;
        // Those that were looked at both times.
        let when = |t: &VecDeque<([f32; 2], Instant)>, when: Instant| t.iter().rev().find(|(_, w)| *w == when).map(|(p, _)| *p);
        let both: Vec<_> = trails.iter().filter_map(|t| Some([when(t, from)?, when(t, last)?])).collect();
        let mid = |n: usize| [0, 1].map(|i| both.iter().map(|b| b[n][i]).sum::<f32>() / both.len() as f32);
        let (a, b) = (mid(0), mid(1));
        let (mut across, mut along) = (0.0, 0.0);
        for [p, q] in &both {
            let (p, q) = ([p[0] - a[0], p[1] - a[1]], [q[0] - b[0], q[1] - b[1]]);
            across += p[0] * q[1] - p[1] * q[0];
            along += p[0] * q[0] + p[1] * q[1];
        }
        let (turn, d) = (across.atan2(along), [b[0] - a[0], b[1] - a[1]]);
        let long = d[0].hypot(d[1]);
        // It came round an arc, and goes on from the end of that.
        let (sin, cos) = (turn * 0.5).sin_cos();
        (both.len() > 1 && long > 0.1 && turn.abs() < 0.6).then(|| Moves { mid: b, by: [(d[0] * cos - d[1] * sin) / long, (d[0] * sin + d[1] * cos) / long], turn: turn / long })
    }

    /// Whether it has two wheels one behind the other, as a bicycle has, and not beside each other, as a trailer. `ahead`: which
    /// way it faces.
    fn is_single(&self, ahead: [f32; 2]) -> bool {
        let [(_, a), (_, b)] = self.wheels[..] else { return false };
        let d = [a.at[0] - b.at[0], a.at[1] - b.at[1]];
        a.touch == 0 || b.touch == 0 || (d[0] * ahead[1] - d[1] * ahead[0]).abs() <= (d[0] * ahead[0] + d[1] * ahead[1]).abs()
    }

    /// Of the lines its wheels ended now, and which wheels did, those to be kept. `rolling`: what
    /// each wheel rolled since its last one ended.
    fn keep(&mut self, ended: &[(usize, Line)], rolling: &HashMap<usize, Wheel>, stays: Stays, keep: &mut Vec<Line>) {
        if ended.is_empty() {
            return;
        }
        let rests: Vec<(usize, Line)> = self.wheels.iter().filter_map(|(w, _)| Some((*w, rolling.get(w)?.rest()?))).collect();
        let (mut out, mut ended) = (vec![false; ended.len()], ended.to_vec());
        for i in 0..ended.len() {
            let (w, l) = ended[i];
            let (nothing, on) = {
                // Its own last one ends where this one begins, and says nothing about the rest of it.
                let now = ended.iter().zip(&out).filter(|(_, out)| !**out).map(|(l, _)| l);
                let others = self.left.iter().chain(now).chain(&rests).filter(|(o, _)| *o != w).map(|(_, l)| l);
                let kept = self.left.iter().rev().find(|(o, _)| *o == w).is_some_and(|(_, o)| o.b == l.a);
                let nothing = adds_nothing(&l, others.clone(), stays, kept);
                // The first one kept begins where the others' track is.
                (nothing, if nothing || kept { None } else { lies_on(l.a, l.half, before(l, others, stays), ASIDE) })
            };
            out[i] = nothing;
            ended[i].1.a = on.unwrap_or(l.a);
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
    /// People leave footprints, and on vehicles also prints of their hands.
    pub(super) feet: bool,
    pub(super) hands: bool,
    /// So do vehicles that stood, explosions and fires.
    pub(super) marks: bool,
    /// Helicopters blow it away, from this high (m) on; 0: they do not.
    pub(super) wind: f32,
    /// Snow lies on vehicles, and how much on those that stand (0 to 1).
    pub(super) cars: bool,
    pub(super) lies: f32,
    /// How much those have that come over the road.
    pub(super) fell: f32,
    pub(super) snowing: bool,
    /// The snow is to be seen by now. Before that all is made ready for it.
    pub(super) shown: bool,
    /// No snow under the sea.
    pub(super) water: bool,
    /// Tires that roll only press it.
    pub(super) never_bare: bool,
    /// Streets are worn by their traffic: the game's clock (s), how hard it snows (1: heavy snow), and whether busy ones get bare.
    pub(super) ruts: Option<(i64, f32, bool)>,
    /// No snow lies below roofs, awnings and bridges.
    pub(super) roofs: bool,
}

impl Choices {
    /// Whether something of the ground is laid out by the game's roads and its pedestrians' ways.
    fn is_laid_out(&self) -> bool {
        self.ruts.is_some() || self.roofs
    }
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
    /// The lanes about, what traffic did there, and when to look at that next.
    roads: roads::Lanes,
    traffic: ruts::Traffic,
    next_traffic: u64,
    rubber: super::rubber::Rubber,
    skids: super::skids::Told,
    with_marks: bool,
    with_hands: bool,
    /// The snow on vehicles, and those with less of it now; whether to look, and whether snow falls.
    coats: coats::Coats,
    bared: Vec<Bared>,
    bared_at: Option<Instant>,
    bared_was: Vec<[u8; 5]>,
    /// When it was turned on (ms).
    first: Option<u64>,
    /// The one that flew alone in the last picture (0: none did).
    lone: usize,
    with_cars: bool,
    snowing: bool,
    /// How often he slept ([`marks::SLEPT`]).
    slept: u32,
    /// How often he slept or loaded a game ([`marks::ANEW`]), and when that was seen last (see [`Self::forget`]).
    anew: (u32, u64),
    /// He sees the snow: till then all is made ready for that ([`Self::ready`]). Since when all vehicles about are looked at each
    /// time, as it begins, and since when they are known by that; and when any were looked at last.
    shown: bool,
    begins: Option<Instant>,
    known: Option<Instant>,
    at: Option<Instant>,
    /// The wheel sets of the vehicles about, those found lately and till when they are looked at each time (ms), those of the
    /// round under way, and how far it is.
    sets: Vec<usize>,
    new: Vec<(usize, u64)>,
    had: HashMap<usize, Had>,
    /// How many vehicles were given a number (see [`Way`]), and by whose way what is pulled goes.
    ways: u32,
    towed: HashMap<usize, Way>,
    /// The wheels of vehicles that are gone, and what the log is told of the ways made up.
    gone: Vec<usize>,
    made_up: worn::MadeUp,
    loose: worn::Loose,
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
    /// Where tracks ended for no reason at this look, as the game took the car away or put it elsewhere, and over how many m they do.
    lost: Vec<([f32; 2], f32)>,
    /// The camera a while ago, for where it goes.
    was_cam: [f32; 2],
    was_at: u64,
    going: [f32; 2],
    near_going: [f32; 2],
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
    now: bool,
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
            roads: roads::Lanes::default(),
            traffic: ruts::Traffic::default(),
            next_traffic: 0,
            rubber: super::rubber::Rubber::default(),
            skids: super::skids::Told::default(),
            with_marks: false,
            with_hands: false,
            coats: Default::default(),
            bared: Vec::new(),
            bared_at: None,
            bared_was: Vec::new(),
            first: None,
            lone: 0,
            with_cars: false,
            snowing: false,
            slept: 0,
            anew: (0, 0),
            shown: true,
            begins: None,
            known: None,
            at: None,
            sets: Vec::new(),
            new: Vec::new(),
            had: HashMap::new(),
            ways: 0,
            towed: HashMap::new(),
            gone: Vec::new(),
            made_up: worn::MadeUp::default(),
            loose: worn::Loose::default(),
            near: Vec::new(),
            turn: 0,
            finding: Vec::new(),
            next: 0,
            next_find: 0,
            block: Vec::new(),
            bubble: Bubble::default(),
            next_hold: 0,
            little: Vec::new(),
            lost: Vec::new(),
            was_cam: [0.0; 2],
            was_at: 0,
            going: [0.0; 2],
            near_going: near_ahead([0.0; 2]),
            dirty: false,
            dirty_calm: false,
            dirty_out: false,
            close: false,
            last: None,
            gap: 0.0,
            took: 0.0,
            now: false,
            old: Old::default(),
            late: VecDeque::new(),
            failed: 0,
            coarse: false,
            made: 0,
            next_prune: 0,
        }
    }

    /// Looks through all entities for vehicles near `cam`. Where they can be read only one by one a round takes some ticks.
    fn find_sets(&mut self, base: usize, cam: [f32; 3], now: u64) {
        while self.find_some(base, cam, now) {}
    }

    /// The same for the next of them; whether to go on at once.
    fn find_some(&mut self, base: usize, cam: [f32; 3], now: u64) -> bool {
        let (Some(per), Some(slots), Some(pool)) =
            (rd::<u32>(base + RVA_SLOTS_PER), rd::<usize>(base + RVA_SLOTS), rd::<usize>(base + RVA_WHEELS))
        else {
            return false;
        };
        let (Some(first), Some(size)) = (rd::<usize>(pool + 0x320), rd::<usize>(pool + 0x328)) else { return false };
        if per == 0 || per > 4096 || slots == 0 || first == 0 || size == 0 || size > 1 << 20 {
            return false;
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
                // It is looked at now, and its tracks begin at once.
                if !self.sets.contains(&set) {
                    self.sets.push(set);
                    self.new.push((set, now + NEW));
                }
            }
        }
        self.next = to;
        if self.next >= rows {
            self.next = 0;
            self.sets = std::mem::take(&mut self.finding);
            let (sets, gone) = (&self.sets, &mut self.gone);
            self.had.retain(|set, had| {
                let there = sets.contains(set);
                gone.extend(had.wheels.iter().filter(|_| !there).map(|(w, _)| *w));
                there
            });
            // Without the one that pulled it a trailer goes its own way.
            self.towed.retain(|set, _| self.had.values().any(|h| h.pulls == Some(*set)));
            return false;
        }
        whole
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
        if self.marks.eyes(cam, self.shown, now) {
            (self.begins, self.known) = (None, None); // there others are about
        }
        // Before the first of the vehicles, as what stands on a lane is not parked.
        self.roads.look(base, cam, now);
        self.turn = (self.turn + 1) % TURNS;
        if now >= self.next_find || self.known.is_none() {
            self.next_find = now + FINDS;
            self.find_sets(base, cam, now);
        }
        // The near ones each time, of the others some, and those that are new; and all as it begins.
        let mut todo = std::mem::take(&mut self.near);
        let near = todo.len();
        let (from, by) = if self.known.is_some() { (self.turn, TURNS) } else { (0, 1) };
        for set in self.sets.iter().skip(from).step_by(by) {
            if !todo[..near].contains(set) {
                todo.push(*set);
            }
        }
        self.new.retain(|n| now < n.1 && self.sets.contains(&n.0));
        for (set, _) in &self.new {
            if !todo.contains(set) {
                todo.push(*set);
            }
        }
        // (Not with only some of them found yet.)
        if self.known.is_none() && self.next == 0 {
            let when = super::instant();
            self.known = Some(when).filter(|when| when.duration_since(*self.begins.get_or_insert(*when)) >= SEEN_TO_GO);
        }
        self.close = false;
        let mut keep = Vec::new();
        for w in std::mem::take(&mut self.gone) {
            self.ends(w, cam, true, "its vehicle is gone", &mut keep);
        }
        let mut close_by = Vec::new();
        for (n, set) in todo.into_iter().enumerate() {
            let Some(mut had) = Had::look(self.had.remove(&set), set, now) else { continue };
            for w in std::mem::take(&mut had.before) {
                self.ends(w, cam, true, "another vehicle has its wheels now", &mut keep);
            }
            let whose = self.player.whose(set);
            if whose == Whose::Others {
                had.by_its_body(set, &self.roads, now);
            }
            let asks = now >= had.ask;
            if asks {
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
            // (Once for each time they are read.)
            if whose == Whose::Others && had.times == 0 {
                had.stray(&way);
            }
            let (pass, mut went) = (way.pass(), 0.0f32);
            // How far they went since they were last taken to have rolled: so it faces. What is pulled goes by
            // what pulls it.
            let pulled = self.towed.contains_key(&set);
            let known = || had.wheels.iter().filter(|(_, c)| c.touch != 0 && c.at.iter().all(|v| v.is_finite())).filter_map(|(w, c)| Some((self.wheels.get(w)?, [c.at[0], c.at[1]])));
            // (Without those that had no ground for a while: they were elsewhere at another time.)
            let last = known().map(|(w, _)| w.came).max().unwrap_or(now);
            let steps: Vec<_> = known().filter(|(w, _)| last - w.came < 200).map(|(w, at)| [w.at, at]).collect();
            // Far off, or as a frame took long, it may have come far since: the way there is made up, if it drove there.
            let most = steps.iter().map(|[a, b]| (b[0] - a[0]).hypot(b[1] - a[1])).fold(0.0, f32::max);
            let mean = [0, 1].map(|i| steps.iter().map(|[a, b]| b[i] - a[i]).sum::<f32>() / steps.len().max(1) as f32);
            let fast = if most < worn::NUDGE { None } else { worn::fast(&had.wheels) };
            let went_on = worn::went(&steps, way.ahead, &had.seen, (last, now), fast, whose == Whose::Player);
            let took = now.saturating_sub(last);
            self.made_up.count(&went_on, mean[0].hypot(mean[1]), took, fast);
            if most >= 0.05 {
                had.seen.moved(mean, took, matches!(went_on, Went::Put(_)));
            } else if !steps.is_empty() {
                had.seen.stands(took);
            }
            had.seen.looked = now;
            let parts = match went_on {
                Went::Far(_, parts) => parts,
                _ => 1,
            };
            let on = |a: [f32; 2], b: [f32; 2], part: usize| match went_on {
                Went::Far(faces, _) if part < parts => worn::between(a, b, faces, part as f32 / parts as f32),
                _ => b,
            };
            let ways: Vec<Way> = (1..=parts)
                .map(|part| {
                    if !pulled && !matches!(went_on, Went::Put(_)) {
                        let steps: Vec<_> = steps.iter().map(|&[a, b]| [if part == 1 { a } else { on(a, b, part - 1) }, on(a, b, part)]).collect();
                        way.turn(&steps);
                    }
                    way
                })
                .collect();
            let single = had.is_single(way.ahead);
            // One of others that was not followed yet is there for no reason: its track begins bit by bit, from where it goes on. The
            // player's own was there before.
            if had.way.is_none() || had.seen.begun == 0.0 && !steps.is_empty() && most < 0.05 {
                had.seen.over = worn::fades_over(had.wheels.first().map_or(0.0, |(_, c)| (c.at[0] - cam[0]).hypot(c.at[1] - cam[1])));
            }
            if had.way.is_none() {
                had.seen.found = (now, marks::entity_of(set).and_then(marks::place_of).map_or([cam[0], cam[1]], |p| [p[0], p[1]]));
                if whose == Whose::Player {
                    had.seen.begun = f32::MAX;
                }
            }
            // One of others that has no ground under any wheel for a while is in the air, or the game does not say.
            let flies = whose == Whose::Others && had.wheels.iter().all(|(_, c)| c.touch == 0);
            let (mut rolled, mut here, mut ground) = (false, false, Vec::new());
            let (mut jumped, mut new_wheels, mut ended) = (false, false, Vec::new());
            let looked = super::instant();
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
                let without = if off > CLOSE { worn::WITHOUT } else { worn::HOPS };
                if !touch && near && self.wheels.get(&w).is_some_and(|w| w.whose == Whose::Others && now.saturating_sub(w.seen) < without) {
                    continue;
                }
                if !touch || !near {
                    // Near the camera it may be seen to leave the ground: it did that there.
                    let (all, far) = (flies || !near, off > CLOSE && (flies || !near));
                    if off > CLOSE || flies {
                        if let Some(was) = self.wheels.get(&w).filter(|_| all) {
                            had.seen.left.get_or_insert((was.seen, was.at));
                        }
                        self.ends(w, cam, far, if near { "its wheels have no ground" } else { "it is too far off" }, &mut keep);
                    }
                    if all && whose == Whose::Others {
                        had.seen.appears(if far { worn::fades_over(off) } else { worn::FADES });
                    }
                    keep.extend(self.wheels.remove(&w).iter().flat_map(Wheel::leaves));
                    continue;
                }
                if !had.by_body {
                    self.marks.at_ground(at);
                }
                let (at, z) = ([at[0], at[1]], high(at[2]));
                ground.push(z);
                let Some(was) = self.wheels.get_mut(&w) else {
                    let width = rd::<f32>(w + WHEEL_WIDTH);
                    let half = half_of(width, had.head.count);
                    if had.head.count == 2 && TWO_WHEELS_SAID.fetch_add(1, Ordering::Relaxed) < 8 {
                        tracing::info!("snow tracks: a wheel of two, {:.3} m wide: its groove is {:.3} m", width.unwrap_or_default(), half * 2.0);
                    }
                    let new = Wheel { whose, pass, ..Wheel::new(at, z, now, half) };
                    // One that comes down again nearby has its reason, and before the vehicle's tracks are all there it is as far as those.
                    let anew = off > CLOSE && whose == Whose::Others && had.seen.begun >= 1.0;
                    if had.seen.begun == 0.0 && had.begins.is_none() {
                        had.begins = Some((at, had.seen.why(at, now)));
                    }
                    self.wheels.insert(w, if anew { new.appears(0.0, worn::FADES, now) } else { new.appears(had.seen.begun, had.seen.over, now) });
                    (new_wheels, here) = (true, true);
                    continue;
                };
                if !single && was.half >= SLIM {
                    was.half = was.half.max(HALF_THIN);
                }
                let half = was.half;
                keep.extend(was.taken(whose, now));
                here = true;
                // Where its line began no time goes by in the bubble.
                if self.bubble.holds(was.from, false) {
                    let [out, inside] = self.bubble.stay(whose).0.map(|v| v as f64);
                    was.since += (now.saturating_sub(was.seen) as f64 * (1.0 - out / inside)) as i64;
                }
                was.seen = now;
                was.look(at, looked);
                if was.begun == 0.0 && was.from == was.at {
                    was.over = had.seen.over;
                }
                let digs = off < CLOSE && was.digs(now, || spins(w));
                if digs && !std::mem::replace(&mut self.said_spin, true) {
                    tracing::info!("snow tracks: a wheel spins, {:.1} m/s faster than it goes: down to a thin layer", spins(w).unwrap_or_default());
                }
                // Without the hook the game lays its marks on the snow. Where a wheel only rolls it leaves none: the places of all
                // wheels would soon be too many to keep.
                if off < CLOSE && was.slides && !super::skids::hooked() {
                    self.rubber.slid([at[0], at[1], f32::from(z) / PARTS], self.bubble.stays.of(whose).max(stay(whose)), now);
                }
                let gone = (at[0] - was.at[0]).hypot(at[1] - was.at[1]);
                if digs && gone < 0.05 {
                    for l in was.dig(way.ahead, now).into_iter().flatten() {
                        *waits(eyes, [&mut self.dirty, &mut self.dirty_calm, &mut self.dirty_out]) |= self.sheet.as_mut().is_some_and(|s| s.draw(&l));
                        keep.push(l);
                    }
                }
                let odd = gone >= worn::NUDGE && (at[0] - was.at[0] - mean[0]).hypot(at[1] - was.at[1] - mean[1]) > worn::ODD;
                let put = matches!(went_on, Went::Put(_)) && gone >= 0.05 || odd;
                rolled |= gone >= 0.05 && !put;
                if put {
                    // Put elsewhere, not rolled: far from there, or some m on. (Of one that is there only now it is not known yet how fast it
                    // goes: its track begins as it would.)
                    let far = gone >= worn::FARTHEST;
                    let (begun, over) = if far { (0.0, worn::fades_over(off)) } else if had.seen.begun < 1.0 { (had.seen.begun, had.seen.over) } else { (0.0, worn::FADES) };
                    self.lost.push((was.at, if far { worn::fades_over((was.at[0] - cam[0]).hypot(was.at[1] - cam[1])) } else { worn::FADES }));
                    if let Went::Put(why) = went_on && (far || had.seen.begun >= 1.0) && whose == Whose::Others {
                        self.loose.add(was.at, false, now, cam, || format!("its vehicle was put {gone:.0} m on ({why:?})"));
                        had.begins = Some((at, format!("its vehicle was put there from {gone:.0} m off ({why:?})")));
                    }
                    keep.extend(was.leaves());
                    *was = Wheel { whose, pass, ..Wheel::new(at, z, now, half) }.appears(begun, over, now);
                    if matches!(went_on, Went::Put(_)) {
                        (had.seen.begun, had.seen.over) = (begun, over);
                    }
                    jumped |= gone >= if matches!(went_on, Went::Put(_)) { SET_DOWN } else { JUMP };
                    continue;
                }
                let (from, from_z, whole, to) = (was.at, was.z[1], gone, at);
                for (n, way) in ways.iter().enumerate().filter(|_| whole >= 0.05) {
                    let (at, z) = (on(from, at, n + 1), from_z + ((z - from_z) as f32 * (n + 1) as f32 / parts as f32) as i16);
                    self.close |= off < CLOSE;
                    let places = had.wheels.iter().filter(|(_, c)| c.touch != 0).map(|(_, c)| [c.at[0], c.at[1]]);
                    let single = if single && half < ROUND_MOST { SINGLE } else { 0 };
                    let pass = way.pass_of(to, places, pulled) | single; // (they are all there, not on the way)
                    let torn = was.tears(at, z, digs, now, &mut keep);
                    let scraped = was.scrapes(at, z, off < CLOSE && was.slides && !digs, now, &mut keep);
                    // Where it turns back, or begins to roll, its track goes over into an older one that is there.
                    let back = [was.at[0] - was.from[0], was.at[1] - was.from[1]];
                    let ends = back[0] * (at[0] - was.at[0]) + back[1] * (at[1] - was.at[1]) < 0.0;
                    let other = if ends { Some(back) } else if was.from == was.at && was.comes == 0.0 { Some([was.at[0] - at[0], was.at[1] - at[1]]) } else { None };
                    let over = other.zip(self.sheet.as_ref()).and_then(|(to, s)| was.over_into(s, was.at, to[1].atan2(to[0]), now));
                    keep.extend(over);
                    let step = was.step(at, z, now, way, pass);
                    over.iter().for_each(|l| _ = self.sheet.as_mut().is_some_and(|s| s.draw(l)));
                    let (mut drawn, took) = self.sheet.as_mut().map_or((false, ALL_OF_IT), |s| (s.draw(&step), s.took));
                    for l in [torn, scraped].into_iter().flatten() {
                        drawn |= self.sheet.as_mut().is_some_and(|s| s.draw(&l));
                    }
                    // Farther out it is drawn, but not used yet.
                    *waits(eyes, [&mut self.dirty, &mut self.dirty_calm, &mut self.dirty_out]) |= drawn;
                    if let Some(l) = was.roll(at, z, now) {
                        self.little.extend(Some(l).filter(|l| l.is_little(was.took)));
                        ended.push((w, l));
                        was.took = 0;
                    }
                    was.took = was.took.saturating_add(took);
                    (was.pass, was.tread[1], went) = (pass, step.tread[1], went.max(whole));
                }
            }
            if went > 0.0 && let Some((at, why)) = had.begins.take() && whose == Whose::Others {
                self.loose.add(at, true, now, cam, || why);
            }
            if had.by_body {
                self.made_up.by_body += went;
            } else if asks && rolled && whose == Whose::Others && let Some((_, c)) = had.wheels.iter().find(|(_, c)| c.touch != 0) && let Some(says) = self.roads.rolls(c.at, way.ahead) {
                tracing::info!("snow tracks: {says}");
            }
            had.seen.went(went);
            had.strays_on(went, cam);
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
                let under = self.marks.vehicle(base, set, rolled, mean, self.snowing, now, whose, &self.roads, || player::empty(base, set));
                if let Some(l) = under {
                    self.dirty |= self.sheet.as_mut().is_some_and(|s| s.draw(&l));
                    if l.at != 0 {
                        keep.push(l);
                    }
                }
            }
            if self.with_cars {
                if !here {
                    self.marks.without_wheels(base, set, &self.roads, now);
                }
                self.coats.look(base, set, n < near, self.marks.since(set), now);
                // Farther off than the tracks go, or moved by the game without its wheels on the ground.
                if !here && self.coats.goes(set) {
                    self.marks.goes_far_off(set, now);
                }
            }
            self.had.insert(set, had);
        }
        if self.marks.slept_now() {
            self.coats.night(now);
        }
        for (set, at_once) in self.marks.turned() {
            self.coats.loses(set, at_once);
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
        let gone: Vec<usize> = self.wheels.iter().filter(|(_, w)| now.saturating_sub(w.seen) >= 2000).map(|(w, _)| *w).collect();
        gone.into_iter().for_each(|w| self.ends(w, cam, true, "its wheels are not read any more", &mut keep));
        for says in [self.made_up.says(now), self.loose.says(cam, now)].into_iter().flatten() {
            tracing::info!("snow tracks: {says}");
        }
        keep
    }

    /// A wheel is not there any more, for no reason that is to be seen: its track ends bit by bit, and over the more m the farther it is
    /// from the camera if all of its vehicle is gone or `far` off.
    fn ends(&mut self, wheel: usize, cam: [f32; 3], far: bool, why: &str, keep: &mut Vec<Line>) {
        if let Some(w) = self.wheels.remove(&wheel) {
            if w.whose == Whose::Others && w.comes != 0.0 {
                self.loose.add(w.at, false, w.seen, cam, || why.into());
            }
            let over = if far { worn::fades_over((w.at[0] - cam[0]).hypot(w.at[1] - cam[1])) } else { worn::FADES };
            self.lost.extend(Some((w.at, over)).filter(|_| w.whose == Whose::Others));
            keep.extend(w.leaves());
        }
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
        super::pace::to("drawing");
        let started = super::instant();
        if let Some(t) = self.last {
            self.gap = self.gap * 0.7 + t.elapsed().as_secs_f32().min(0.05) * 0.3;
        }
        let lead = LEAD + self.took + self.gap * 0.25 + if super::finished() { LATE.as_secs_f32() } else { 0.0 };
        let (known, wheel) = held(&ENDS).of(&self.wheels, sheet.mid());
        let (was, rolls) = draw_on(sheet, &self.had, &self.wheels, known.ok_or(lead));
        let mut cars = Vec::new();
        // From what is on the screen by now till after the next picture came.
        let seen = (-0.03, lead.max(0.0) + self.gap * 1.5 + 0.03);
        coats::put_all(&self.bared, &self.coats.whole, seen, &mut sheet.packed, sheet.from, sheet.side / 4, &mut cars);
        let by_point = !sheet.fine.is_empty();
        self.coats.put_prints(&self.bared, sheet.now, &mut sheet.packed, sheet.side / 4, by_point, &mut cars);
        sheet.put(&cars);
        if by_point {
            self.coats.say_prints(&self.bared, &mut sheet.fine, sheet.side);
        }
        let tex = if sheet.fine.is_empty() {
            super::pace::to("the texture");
            make(base, &sheet.packed, sheet.side, BC1, true)
        } else {
            let said = self.soles.said(sheet.from, sheet.side);
            let was = sheet.say(said);
            self.water.swap(&mut sheet.fine, sheet.side);
            super::pace::to("the texture");
            let tex = make(base, &sheet.fine, sheet.side, B5G6R5, true);
            self.water.swap(&mut sheet.fine, sheet.side);
            sheet.unsay(said, was);
            tex
        };
        super::pace::to("drawing");
        sheet.take_out(cars);
        // Without what was only expected: the next picture has it as it came, and is due at once when it does.
        (self.dirty, self.dirty_calm, self.dirty_out) = (false, rolls, false);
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
        let worn = !sheet.fine.is_empty() && self.soles.said(sheet.from, sheet.side).worn;
        self.late.push_back((started, Tile { tex, blocks: sheet.fine.is_empty(), water, dug: sheet.dug_till > sheet.now, grooves: sheet.groove_till > sheet.now, worn, from: sheet.from, rend, when: self.bared_at, wheel, riders: None }, self.bared.clone()));
        if self.failed >= 20 {
            tracing::info!("snow tracks: small textures again");
        }
        (self.failed, self.lone) = (0, self.bared.first().map_or(0, Bared::lone));
        self.made += 1;
        self.show();
    }

    /// The pictures that may be used go to where the snow pass takes them from as their frames come (see [`Queue`], and
    /// [`LATE`] for Darner).
    fn show(&mut self) {
        while let Some((made, tile, bared)) = self.late.pop_front_if(|l| !super::finished() || l.0.elapsed() >= LATE) {
            let (mut t, mut next) = (held(&TILE), held(&WAITING));
            self.now = true;
            next.add(made, (tile, bared));
            // The first one after a while without any, or if nothing is known of frames, is in place at once.
            if (t.tex == 0 || !super::NEAR_TILE.load(Ordering::Acquire) || next.closed == [None; 2]) && let Some((tile, bared)) = next.take(None) {
                t.turn(tile, &bared, &mut next.skipped);
            }
            drop((t, next));
            // From here on the look may have it used.
            super::NEAR_TILE.store(true, Ordering::Release);
        }
        self.take_skipped();
    }

    /// The textures the pass is done with, or never takes, are let go in a while.
    fn take_skipped(&mut self) {
        let skipped = std::mem::take(&mut held(&WAITING).skipped);
        skipped.iter().filter(|(t, _)| t.tex != 0).for_each(|(t, _)| self.old.add(t.tex));
    }

    /// Those not used yet never are.
    fn drop_late(&mut self) {
        self.late.drain(..).for_each(|(_, t, _)| self.old.add(t.tex));
        held(&WAITING).drop_all();
        self.take_skipped();
    }

    /// The vehicle the player drives or drove last, and what it pulls; 0 for none ([`player::Player::drives`]).
    pub(super) fn his(&self) -> [usize; 2] {
        self.player.drives()
    }

    /// The vehicle the player is in or was in last, whoever drives it; 0 for none.
    pub(super) fn is_in(&self) -> usize {
        self.player.vehicle()
    }

    /// The sets of wheels of the vehicles about.
    pub(super) fn sets(&self) -> &[usize] {
        &self.sets
    }

    /// No snow lies on the ground: the game's marks of tyres are laid as ever.
    pub(super) fn none_lies(&mut self) {
        self.skids.none();
        self.skids.says(super::ticks());
    }

    /// Lets go of the textures no longer in use.
    pub(super) fn let_go(&mut self, base: usize, now: u64) {
        self.rubber.lies(false, [0.0; 3], super::ticks());
        // Off for longer than the look takes to change (looked at twice a second): the
        // small one too.
        if !self.on && self.now && now.saturating_sub(self.was_at) > 1500 {
            self.now = false;
            let tex = std::mem::take(&mut held(&TILE).tex);
            if tex != 0 {
                self.old.add(tex);
            }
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

    /// Whether all of it can be shown now as it is to be seen, so that nothing of it changes a moment later: the vehicles about
    /// are known, and looked at just now, a roof above one close by is, too, and the small picture says which have less snow;
    /// `far`: so does the large one, of those farther off.
    pub(super) fn ready(&self, far: bool) -> bool {
        let just = self.at.is_some_and(|at| super::instant().duration_since(at) < JUST);
        let small = !self.hooked || self.failed > 0 || super::NEAR_TILE.load(Ordering::Acquire) && !self.dirty;
        let large = || self.shared.as_ref().is_some_and(|s| held(&s.far).when >= self.known);
        // (No longer than the pictures wait for them.)
        let streets = || self.shared.as_ref().is_some_and(|s| !held(&s.far).waits);
        self.on && self.known.is_some() && just && small && self.lies() && (!far || large() && streets()) && !self.marks.waits()
    }

    /// The small picture may be out of place by now: not used till the next one. Vehicles may be others, too.
    pub(super) fn pause(&mut self) {
        (self.begins, self.known, self.first) = (None, None, None);
        self.shared.iter().for_each(|s| held(&s.far).known = None);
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
            (self.on, self.begins, self.known) = (false, None, None);
            self.traffic.ends();
            self.first = None;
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
            let rests: Vec<Line> = self.wheels.drain().flat_map(|(_, w)| w.rests().collect::<Vec<_>>()).collect();
            if let Some(s) = &self.shared {
                // (By then he may be elsewhere.)
                s.laid.store(false, Ordering::Release);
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
                (f.on, f.known) = (false, None);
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

    /// A night went by, in which snow fell on all that lay there, or another game was loaded, in which nobody was here:
    /// nothing is left in the snow of what was before.
    fn forget(&mut self, shared: &Shared) {
        {
            let mut lines = held(&shared.lines);
            *lines = Store { bubble: lines.bubble, held: lines.held, ruts: std::mem::take(&mut lines.ruts), ..Store::default() };
        }
        // The large picture is begun again, too.
        held(&shared.far).offs += 1;
        (self.sheet, self.dirty) = (None, true);
        self.wheels.clear();
        self.lost.clear();
        // Nor does a track go on from there: it begins anew, bit by bit.
        self.had.values_mut().for_each(|h| (h.left.clear(), h.seen.appears(worn::FADES)).0);
        self.feet.clear();
        self.soles.clear();
    }

    /// Puts the hook in, at the start: it holds the game up for a moment.
    pub(super) fn hook(&mut self, base: usize) {
        self.hooked = hook_bind(base);
    }

    /// What it shares with the two threads that make the large picture and lay the streets out; they begin with it.
    fn threads(&mut self, base: usize) -> Arc<Shared> {
        Arc::clone(self.shared.get_or_insert_with(|| {
            let far = Far {
                on: false,
                offs: 0,
                base,
                length: 0,
                largest: LENGTHS.len() - 1,
                cam: [0.0; 2],
                going: [0.0; 2],
                known: None,
                now: 0,
                when: None,
                old: Old::default(),
                ruts: false,
                laid: false,
                waits: false,
            };
            let s = Arc::new(Shared { roads: Mutex::default(), laid: AtomicBool::new(false), again: AtomicBool::new(false), streets: Mutex::default(), lines: Mutex::default(), cars: Mutex::default(), far: Mutex::new(far) });
            for (name, run) in [("dws-tracks", far_thread as fn(&Shared)), ("dws-ruts", ruts_thread)] {
                let its = Arc::clone(&s);
                if let Err(e) = std::thread::Builder::new().name(name.into()).spawn(move || run(&its)) {
                    tracing::warn!("snow tracks: no thread for them ({name}): {e}");
                }
            }
            s
        }))
    }

    /// Snow is to lie, but the game has no cover of the ground yet, as while it loads. What traffic wore is laid out by then, and the large picture made with it,
    /// about where the camera is or, before that is known, the player: so all of it is there soon after the first picture of the world.
    pub(super) fn prepares(&mut self, base: usize, to: &Choices, now: u64) {
        let Some(length) = usize::from(to.length).checked_sub(1) else { return };
        let is_there = |p: &[f32; 3]| p.iter().all(|v| v.is_finite() && v.abs() < 1.0e5) && p[0].abs().max(p[1].abs()) > 1.0;
        let camera = || rd::<[f32; 3]>(rd::<usize>(base + RVA_SNOWREND).filter(|r| *r != 0)? + CAM_AT).filter(is_there);
        let Some(cam) = camera().or_else(|| marks::place_of(player::who(base)?).filter(is_there)) else { return };
        let shared = self.threads(base);
        if !self.on {
            (self.on, self.was_at) = (true, 0);
            tracing::info!("snow tracks: made ready while the game loads, about {:.0} {:.0} {:.0} ({})", cam[0], cam[1], cam[2], if camera().is_some() { "the camera" } else { "the player" });
        }
        self.roads.look(base, cam, now);
        if to.ruts.is_some() && let Some(roads) = self.roads.others() {
            shared.laid.store(false, Ordering::Release);
            *held(&shared.roads) = Some(roads);
        }
        {
            let mut lines = held(&shared.lines);
            let left = to.ruts.map_or_else(Default::default, |(clock, snows, bare)| ruts::Traffic::default().goes_on(clock, snows, [bare, wet::shows()]));
            (lines.seen, lines.ruts.left) = (Level::of(cam[2]), left.roofs(to.roofs));
        }
        let mut f = held(&shared.far);
        (f.on, f.base, f.length, f.cam, f.going) = (true, base, length.min(LENGTHS.len() - 1), [cam[0], cam[1]], [0.0; 2]);
        (f.ruts, f.laid, f.waits) = (to.ruts.is_some(), to.is_laid_out(), to.is_laid_out() && !shared.laid.load(Ordering::Acquire));
    }

    /// Every 5 to 15 ms while snow lies on the ground.
    pub(super) fn tick(&mut self, base: usize, to: Choices, now: u64) {
        let Some(length) = usize::from(to.length).checked_sub(1) else {
            // Without tracks nothing says where the snow is gone, but it lies there, and is slippery for the player's vehicle.
            self.player.look(base, now);
            self.skids.all();
            self.skids.says(super::ticks());
            return self.stop(base, now);
        };
        let Some(r) = rd::<usize>(base + RVA_SNOWREND).filter(|&r| r != 0) else { return };
        let Some(cam) = rd::<[f32; 3]>(r + CAM_AT).filter(|c| c.iter().all(|v| v.is_finite() && v.abs() < 1.0e5)) else { return };
        self.reach = REACHES[usize::from(to.bubble).min(REACHES.len() - 1)];
        if !self.on {
            self.on = true;
            self.was_at = 0;
        }
        if self.rend != r {
            self.rend = r; // a new world
            self.dirty = true;
            game_tiles(r);
        }
        let hooked = self.hooked;
        super::pace::to("lines");
        let shared = self.threads(base);
        // It is told of again and again for a while: that is one load.
        let anew = marks::ANEW.load(Ordering::Relaxed);
        if anew != self.anew.0 {
            let slept = marks::SLEPT.load(Ordering::Relaxed);
            let by_night = std::mem::replace(&mut self.slept, slept) != slept;
            if self.anew.1 == 0 || now.saturating_sub(self.anew.1) > ONE_LOAD {
                self.forget(&shared);
                // (Over a night the vehicles stay the same: see [`marks::Marks::slept_now`].)
                if !by_night {
                    self.coats.loaded(now);
                }
                self.rubber.all_covered(cam);
            }
            self.anew = (anew, now);
        }
        // Before anybody goes by the new times.
        let stays = Stays::chosen(&to);
        let bubble = Bubble::chosen(&to, [cam[0], cam[1]], stays);
        self.reach = self.reach.max(bubble.far + BEFORE_IT);
        if now >= self.next_hold || bubble != (Bubble { cam: bubble.cam, ..self.bubble }) {
            self.next_hold = now + HOLDS;
            let mut lines = held(&shared.lines);
            lines.live = self.wheels.values().map(|w| w.from).collect();
            lines.hold(bubble, now);
        }
        {
            let mut lines = held(&shared.lines);
            let most = worn::AT_A_TIME + lines.all() / worn::OF_ALL;
            lines.settle(now, most);
        }
        self.bubble = bubble;
        NEVER_BARE.store(to.never_bare, Ordering::Relaxed);
        worn::WORN_NOW.store(bubble.worn, Ordering::Relaxed);
        STAY_NOW.iter().zip(stays.0).for_each(|(now, to)| now.store(to, Ordering::Relaxed));
        // Ahead of a camera on the move, more the faster it goes.
        let passed = now.saturating_sub(self.was_at);
        if passed >= 500 {
            let by = [cam[0] - self.was_cam[0], cam[1] - self.was_cam[1]];
            let speed = by[0].hypot(by[1]) / passed as f32 * 1000.0;
            let ahead = LENGTHS[length.min(LENGTHS.len() - 1)].0 as f32 * STEP * AHEAD;
            let part = |far: f32| if passed < 2000 && (3.0..150.0).contains(&speed) { far / by[0].hypot(by[1]) } else { 0.0 };
            self.going = by.map(|v| v * part((speed / 15.0).min(1.0) * ahead));
            self.near_going = near_ahead(by.map(|v| v * part(speed * NEAR_AHEAD)));
            (self.was_cam, self.was_at) = ([cam[0], cam[1]], now);
        }
        if now >= self.next_traffic || to.ruts.is_none() {
            self.next_traffic = now + 500;
            let left = to.ruts.map_or_else(Default::default, |(clock, snows, bare)| self.traffic.goes_on(clock, snows, [bare, wet::shows()]));
            held(&shared.lines).ruts.left = left.roofs(to.roofs);
        }
        held(&shared.lines).seen = Level::of(cam[2]);
        super::pace::to("roads");
        self.roads.look(base, cam, now);
        if to.ruts.is_some() && shared.again.swap(false, Ordering::AcqRel) {
            self.roads.again();
        }
        if to.ruts.is_some() && let Some(roads) = self.roads.others() {
            shared.laid.store(false, Ordering::Release);
            *held(&shared.roads) = Some(roads);
        }
        // The first pictures have what traffic wore from the start on.
        let first = *self.first.get_or_insert(now);
        let not_laid = to.is_laid_out() && now.saturating_sub(first) < RUTS_WAIT && !shared.laid.load(Ordering::Acquire);
        {
            let mut f = held(&shared.far);
            (f.on, f.base, f.length, f.cam, f.going) = (true, base, length.min(LENGTHS.len() - 1), [cam[0], cam[1]], self.going);
            (f.ruts, f.laid, f.waits) = (to.ruts.is_some(), to.is_laid_out(), not_laid);
        }
        let mid = [cam[0], cam[1]];
        super::pace::to("moving on");
        let its = [0, 1].map(|i| mid[i] + self.near_going[i]);
        if hooked && self.sheet.as_ref().map_or(!not_laid, |s| s.off(its, NEAR_LOOSE) || !s.suits()) {
            let mut found = held(&shared.lines).around(its.map(|v| v - NEAR_SPAN * 0.5), NEAR_SPAN);
            found.lines.extend(self.wheels.values().flat_map(Wheel::rests).chain(self.marks.under()));
            Sheet::lay(&mut self.sheet, its, NEAR_SIDE, 0.0, now, &found);
            self.dirty = true;
        }
        super::pace::to("growing old");
        if let Some(s) = &mut self.sheet {
            s.tell(now, stays);
            s.hold(bubble);
            let (left, laid, seen) = {
                let mut lines = held(&shared.lines);
                (lines.ruts.left, lines.ruts.take(0), lines.seen)
            };
            s.wear(left);
            s.see(seen);
            laid.into_iter().for_each(|(from, span)| s.laid(from, span));
            let (wheels, marks) = (&self.wheels, &self.marks);
            self.dirty_out |= s.refresh(|from, span| {
                let mut found = held(&shared.lines).around(from, span);
                found.lines.extend(wheels.values().flat_map(Wheel::rests).chain(marks.under()).map(|l| bubble.new_line(l, now)));
                found
            });
        }
        super::pace::to("water");
        if let Some(s) = &self.sheet {
            self.dirty_out |= self.water.look(base, to.water && hooked && !self.coarse && !super::plain(), (s.from, NEAR_SPAN), cam[2], now);
        }
        (self.with_cars, self.snowing, self.shown, self.at) = (to.cars, to.snowing, to.shown, Some(super::instant()));
        self.player.look(base, now);
        if now >= self.dries {
            self.dries = now + 500;
            wet::dry(base);
        }
        super::pace::to("wheels");
        self.coats.begins(now);
        let mut keep = self.follow(base, cam, now);
        super::pace::to("marks of tyres");
        self.rubber.lies(true, cam, super::ticks());
        if let Some(s) = &mut self.sheet {
            let wheels: Vec<[f32; 2]> = self.wheels.values().map(|w| w.at).collect();
            self.rubber.look(now, mid, |p| s.snow_at(p), &wheels);
            // Marks of tyres are laid only where the picture has no snow, and go once it has some there again.
            let long = self.bubble.stays.longest().max(stays.longest());
            self.skids.laid().for_each(|p| self.rubber.slid(p, long, now));
            let mut others = std::mem::take(&mut s.others);
            self.skids.tell(super::ticks(), s.from.map(|v| (v / STEP).round() as i64), &s.marked, &mut others, |i| s.told_there(i));
            s.others = others;
        } else {
            self.skids.all();
        }
        self.skids.says(super::ticks());
        super::pace::to("vehicles");
        if to.cars || to.wind > 0.0 {
            // Helicopters, and what else has no wheels.
            let found = self.marks.find(base, cam, self.player.vehicle(), now);
            self.coats.found(base, if to.cars { &found } else { &[] }, now);
        }
        if to.cars {
            self.coats.round(base, cam, now);
            (self.coats.fell, self.coats.tells, self.coats.bubble) = (to.fell, TELLS.load(Ordering::Acquire), bubble);
            self.coats.his = marks::entity_of(self.player.last());
            self.bared = self.coats.bared(cam, to.snowing, to.lies, now);
            self.bared_at = Some(Instant::now());
            // Those that move each time, of the others what changes, and which one flies alone.
            let near = || self.bared.iter().filter(|c| c.off(mid) < NEAR_END + NEAR_LOOSE);
            for c in near().filter(|c| c.moves()) {
                *waits(c.from(cam), [&mut self.dirty, &mut self.dirty_calm, &mut self.dirty_out]) = true;
            }
            self.dirty |= self.bared.first().map_or(0, Bared::lone) != self.lone;
            // One with all its snow that is put beside these has its blocks from then on, too.
            let whole = self.coats.whole.iter().filter(|c| c.off(mid) < NEAR_END + NEAR_LOOSE).map(Bared::place);
            let state: Vec<[u8; 5]> = near().map(Bared::state).chain(whole).collect();
            // One more of them, or one less, is not to wait.
            self.dirty |= state.len() != self.bared_was.len();
            self.dirty_out |= state != self.bared_was;
            self.bared_was = state;
            super::shed::tell(self.coats.shedding(cam, now), super::ticks());
            // What a crash or a turn over takes falls all at once.
            self.coats.fallen(cam).into_iter().for_each(|f| super::shed::falls_off(f, super::ticks()));
        } else {
            self.bared.clear();
            super::shed::tell(Vec::new(), now);
        }
        {
            let [cars, whole] = &mut *held(&shared.cars);
            cars.clone_from(&self.bared);
            whole.clone_from(&self.coats.whole);
        }
        if self.known.is_some() {
            held(&shared.far).known = self.known; // the first large picture has them, too
        }
        super::pace::to("feet");
        let mut trod = false;
        if to.feet {
            let (coats, marks) = (&self.coats, &self.marks);
            let mut prints = self.feet.follow(base, cam, now, self.player.ped, |p| to.cars && coats.beside(p), |p| coats.holds(p), |p, z| marks.ground_near(p, z, 0));
            for l in self.feet.touched.iter().filter(|l| to.hands || !l.is_hand()) {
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
        if std::mem::replace(&mut self.with_hands, to.hands) && !to.hands {
            self.coats.without_hands();
        }
        self.with_marks = to.marks;
        if to.marks {
            let melted = self.marks.melt(base, cam, now);
            for l in &melted {
                self.dirty_calm |= self.sheet.as_mut().is_some_and(|s| s.draw(l));
            }
            self.coats.burnt(&melted);
            keep.extend(melted);
        }
        for g in self.marks.blow(to.wind, now, |id| super::rotor::below(id, now)) {
            self.coats.blown(&g);
            let swept = held(&shared.lines).blow(&g, stays.of(Whose::Nobody));
            if let Some(s) = &mut self.sheet {
                self.dirty_calm |= swept.iter().fold(false, |any, w| s.sweep(w, true) | any);
            }
        }
        super::pace::to("new lines");
        if !keep.is_empty() || !self.lost.is_empty() || now >= self.next_prune {
            let mut lines = held(&shared.lines);
            for l in keep {
                // One that stays longer than what lies there may counts, whatever that is.
                let little = self.little.contains(&l) && bubble.stays.of(l.whose) == FOR_GOOD && stays.of(l.whose) <= stays.shorter();
                if lines.keeps(&l, little) {
                    lines.add(l);
                }
            }
            for (p, over) in self.lost.drain(..) {
                let others = lines.ends(p, over, now);
                if let Some(s) = &mut self.sheet {
                    others.iter().for_each(|l| s.again(l));
                }
                lines.others.extend(others);
            }
            if now >= self.next_prune || lines.all() > LINES + LINES / 8 {
                self.next_prune = now + (stays.shorter() / 4).clamp(5_000, 60_000);
                lines.prune(now, stays);
            }
            self.made_up.ground = lines.layer.bytes;
        }
        self.little.clear();
        // The game's own shader cannot read the words for them: there they are dents, as farther off.
        if hooked && !self.coarse && !super::plain() {
            self.dirty_calm |= self.soles.look(mid, trod, now, |mid, by| held(&shared.lines).soles(mid, by, now));
        }
        // After many failures in a row, tried again only now and then.
        let may = self.old.len() <= MOST_NEAR && (self.failed < 20 || self.last.is_none_or(|t| super::instant().duration_since(t).as_secs() >= 10));
        let since = self.last.map_or(u128::MAX, |t| super::instant().duration_since(t).as_millis());
        self.show();
        // What waits for that waits for nothing else.
        self.dirty |= !to.shown && (self.dirty_calm || self.dirty_out);
        if hooked && may && self.wants(since) {
            self.hand_over(base, r);
        }
        super::pace::to("old textures");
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
        if tex != 0 && super::finished() {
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
fn make<T>(_: usize, picture: &[T], _: usize, _: u8, _: bool) -> usize {
    lab::made(picture)
}

#[cfg(test)]
fn free(_: usize, _: usize) {}

#[cfg(test)]
#[path = "lab.rs"]
mod lab;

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

    /// The tracks of traffic do not lie in each other: each is beside its wheels by some dm, to both sides, and without a bend that is seen. Its wheels stay as
    /// far apart, and those behind go just where the ones before them went. Near the camera, as a vehicle is first seen and as it stops it is below its wheels, and
    /// from the one to the other it goes over some m of its way alone.
    #[test]
    fn tracks_of_traffic_lie_beside_each_other() {
        STRAY.set(true);
        let at = |x: f32, y: f32| Contact { touch: 1, _other: [0; 3], at: [x, y, 0.0] };
        let one = |x: f32, much: f32| {
            let wheels = [[1.4, 0.8], [1.4, -0.8], [-1.35, 0.8], [-1.35, -0.8]].map(|p| at(x + p[0], p[1])).into_iter().enumerate().collect();
            Had { head: SetHead { _other: 0, count: 4, list: 0 }, wheels, times: 0, left: VecDeque::new(), way: None, pulls: None, ask: 0, seen: Default::default(), before: Vec::new(), on_it: Vec::new(), measured: 0, by_body: false, begins: None, strays: much, read: None }
        };
        let off = |n: u32, x: f32, much: f32| {
            let mut had = one(x, much);
            had.stray(&Way { ahead: [1.0, 0.0], ..Way::new(n) });
            let y = |i: usize| had.wheels[i].1.at[1];
            assert!((y(0) - y(1) - 1.6).abs() < 1e-4 && (y(2) - y(3) - 1.6).abs() < 1e-4 && (0..4).all(|i| (had.wheels[i].1.at[0] - x - [1.4, 1.4, -1.35, -1.35][i]).abs() < 1e-4));
            [y(0) - 0.8, y(2) - 0.8]
        };
        let mut all = Vec::new();
        for n in 0..12 {
            let of: Vec<[f32; 2]> = (0..1200).map(|i| off(n, i as f32 * 0.25, 1.0)).collect();
            assert!(of.array_windows().all(|[a, b]| (a[0] - b[0]).abs() < 0.04) && of.iter().all(|v| v[0].abs() < 0.451), "{n}");
            assert!((11..1200).all(|i| (of[i - 11][0] - of[i][1]).abs() < 0.01), "{n}");
            assert!((0..1200).step_by(40).all(|i| off(n, i as f32 * 0.25, 0.0) == [0.0; 2]));
            all.push(of.into_iter().map(|v| v[0]).collect::<Vec<f32>>());
        }
        STRAY.set(false);
        let much = |v: &[f32]| (v.iter().map(|v| v * v).sum::<f32>() / v.len() as f32).sqrt();
        assert!(all.iter().all(|of| (0.08..0.4).contains(&much(of)) && of.iter().any(|v| *v > 0.05) && of.iter().any(|v| *v < -0.05)));
        // At one place they are spread over some dm.
        let there = |i: usize| all.iter().map(|of| of[i]).fold([f32::MAX, f32::MIN], |[lo, hi], v| [lo.min(v), hi.max(v)]);
        assert!((0..1200).step_by(100).all(|i| { let [lo, hi] = there(i); hi - lo > 0.25 }));
        // So much of that is there after so many steps of 1 m each at such a speed, so far from the camera.
        let mut had = one(0.0, 0.0);
        let mut goes = |many: usize, fast: f32, cam: f32| {
            had.seen.goes = Some([fast, 0.0]);
            (0..many).for_each(|_| had.strays_on(1.0, [0.0, cam, 0.0]));
            (had.strays * 100.0).round() / 100.0
        };
        assert_eq!([goes(10, 15.0, 80.0), goes(10, 15.0, 80.0), goes(4, 15.0, 20.0), goes(20, 15.0, 20.0), goes(20, 5.0, 80.0), goes(20, 0.0, 80.0)], [0.5, 1.0, 0.5, 0.0, 0.5, 0.0]);
        // It stands: nothing changes, wherever the camera is.
        goes(20, 15.0, 80.0);
        assert!([0.0, 30.0, 80.0].iter().all(|cam| { had.strays_on(0.0, [0.0, *cam, 0.0]); had.strays == 1.0 }));
    }

    #[test]
    fn the_threads_own_values_are_found_with_and_without_a_layers_call() {
        assert_eq!(own_by(OWN, 0x1000), Some(None));
        assert_eq!(own_by([0xE8, 0xFB, 0xFF, 0xFF, 0xFF, 0x0F, 0x1F, 0x40, 0], 0x1000), Some(Some(0x1000)));
        assert_eq!(own_by([0xE8, 0, 1, 0, 0, 0x0F, 0x1F, 0x40, 0], 0x1000), Some(Some(0x1105)));
        assert_eq!(own_by([0x90; 9], 0x1000), None);
    }

    /// The hollow below where a car stood fills up all over at a time, a little sooner here than there, and keeps its width till
    /// little of it is left. No ground is ever bare in it.
    #[test]
    fn where_a_car_stood_is_covered_all_over() {
        for soft in [false, true] {
            let look = |part: f32| {
                let now = 1 + (180_000.0 * part) as u64;
                let mut s = Sheet::new([1000.0, -2000.0], NEAR_SIDE, 0.0, 180_000, now);
                s.draw(&Line { a: [999.0, -2000.0], b: [1002.0, -2000.0], at: 1, half: 0.85, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [STOOD[usize::from(soft)], 0] });
                assert!(s.cover.iter().all(|c| *c == 255));
                // Along lines across it: how wide it is in the mean; and how much is missing in its middle, at least and at most.
                let mid = NEAR_SIDE / 2;
                let wide = (0..NEAR_SIDE).map(|y| (0..16).filter(|x| s.press[y * NEAR_SIDE + mid - 8 + x] < 200).count()).sum::<usize>() as f32 / 16.0 * STEP;
                let inside: Vec<f32> = (0..16 * 4).map(|i| DUG.saturating_sub(s.tread[(mid - 2 + i / 16) * NEAR_SIDE + mid + i % 16]) as f32 / DUG as f32).collect();
                (wide, inside.iter().sum::<f32>() / 64.0, inside.iter().fold(0.0f32, |a, b| a.max(*b)) - inside.iter().fold(1.0f32, |a, b| a.min(*b)))
            };
            let (wide, missing, grain) = look(0.4);
            assert!((0.9..1.6).contains(&wide) && if soft { 0.3..0.55 } else { 0.55..0.85 }.contains(&missing) && grain > 0.1, "{soft}: {wide} {missing} {grain}");
            let (half, later) = (look(0.65), look(0.95));
            assert!(half.0 > wide * 0.6 && (0.4..0.8).contains(&(half.1 / missing)) && later.0 == 0.0 && later.1 < 0.03, "{soft}: {half:?} {later:?}");
            assert_eq!(look(1.01).0, 0.0);
        }
    }

    #[test]
    fn ice_is_hard_ground_and_snow_is_soft() {
        // As the game numbers them: tarmac, brittle sandstone, sand, ice, loose and pressed snow, slush, metal.
        let soft = [3, 11, 12, 23, 24, 25, 26, 89].map(|kind| is_soft(&[kind; 4]));
        assert_eq!(soft, [false, false, true, false, true, true, true, false]);
        // Two wheels of four are enough for it, and it is so where nothing says.
        assert!(is_soft(&[3, 3, 24, 24]) && !is_soft(&[3, 3, 3, 24]) && is_soft(&[]));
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
        // (What is not dry below a roof has some cover in any case.)
        let one = |n: usize| {
            // Nothing before the streets beyond are known.
            if s.banded && afar::Beyond::is_outer(side, n % row, n / row) {
                return WHITE;
            }
            let at = |i: usize| (n % row * 4 + i % 4, n / row * 4 + i / 4);
            let mut points: [u8; 16] = std::array::from_fn(|i| {
                let (x, y) = at(i);
                let (i, thin) = (y * side + x, s.is_thin(x, y));
                s.deep.get(i).filter(|d| **d < 255 || thin || how_dirty(s.cover[i]).is_some()).map_or(s.cover[i], |d| afar(*d, s.first[i], s.cover[i], thin))
            });
            if s.dry[n] >> THIN_FAR != 0 && s.fine.is_empty() {
                dither(&mut points, s.is_second(n % row, n / row));
            }
            let points: [u8; 16] = std::array::from_fn(|i| {
                let ((x, y), cover) = (at(i), points[i]);
                let cover = if s.banded { cover } else { cover.max(least(x, side, s.fade)).max(least(y, side, s.fade)) };
                if s.dry[n] >> i & 1 != 0 { cover } else { cover.max(NOT_DRY) }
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
            let (dirt, slush) = (s.dirt.get(i).copied().unwrap_or(0) % 16, s.dirt.get(i).copied().unwrap_or(0) / 16);
            let blue = if x + y == 0 || s.dirt.is_empty() { of(i) & 31 } else if dirt > 0 { 15 - u16::from(dirt) } else { 31 };
            let (cover, press) = as_seen(s.cover[i], pressed, blown, slush);
            match five(press) {
                how if how < 31 && cover >= if press < 128 { LEFT_DEEP } else { LEFT_THERE } => {
                    let gone = if s.tread[i] < DUG && x + y * 4 > 1 { 20 - s.tread[i] as u16 } else { 0 };
                    how * 0x800 + if x + y == 0 { (of(i) & 0x7E0) + (of(i) & 31).wrapping_add(16) % 32 } else if s.tread[i] == SMOOTH || s.tread[i] < DUG { ((of(i) >> 5) + gone) % 64 * 32 + 15 } else { s.tread[i] as u16 & 0x7FF }
                }
                _ => five(if s.dry[i / s.side / 4 * (s.side / 4) + i % s.side / 4] >> (y * 4 + x) & 1 != 0 { cover } else { cover.max(NOT_DRY) }) * 0x800 + if blown < BLEW && (x > 1 || y > 0) { blue | ((of(i) >> 5) + 32) % 64 * 32 } else { blue | of(i) & 0x7E0 },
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
                let l = Line { a, b: [a[0] + t.cos() * 3.5, a[1] + t.sin() * 3.5], at: s.now, half, z: [high(t % 9.0), high(t % 7.0)], whose: [Others, Player][i as usize / 3 % 2], pressed: i % 5 == 1, pass: if i % 4 < 2 && i % 8 != 5 { Way::new(i as u32 / 6).pass() } else { 0 }, tread: if i % 4 < 2 || i % 16 < 8 { [i as u16 * 37, i as u16 * 37 + 6400] } else { [0; 2] } };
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
        let found = Found { lines: lines.clone(), ..Found::default() };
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
        s.banded = false; // as where the game's own shader draws
        s.draw(&Line { a: [-400.0, 1.0], b: [400.0, 1.0], at: 0, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] });
        let row = ((s.from[1] + SPAN - 1.0) / STEP) as usize;
        let at = |x: f32| {
            let x = ((x - s.from[0]) / STEP) as usize;
            unpack(s.packed[row / 4 * BLOCKS + x / 4])[row % 4 * 4 + x % 4]
        };
        assert!(at(0.0) < 7 && at(-SPAN * (0.5 - FADE_BARE) + 2.0) < 7);
        // Where it is bare it gets some snow long before the track ends.
        let thin: Vec<u32> = (0..=8).map(|i| at(SPAN * (0.5 - FADE_BARE + 0.01 + (FADE_BARE - FADE - 0.01) * i as f32 / 8.0))).collect();
        assert!(thin.is_sorted() && (11..=12).contains(&thin[0]) && thin.contains(&14) && thin[8] == 15, "{thin:?}");
        assert!((15..20).contains(&at(SPAN * (0.5 - FADE * 0.35))));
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
        assert!(w.goes().is_none());
        for i in 0..10 {
            w.at = [i as f32 * 0.32, 0.0]; // 20 m/s, looked at each 16 ms
            w.look(w.at, start + std::time::Duration::from_millis(i * 16));
        }
        let g = w.goes().unwrap();
        assert!((g.speed - 20.0).abs() < 0.1, "{g:?}");
        let l = w.ahead(&g, 0.6);
        let end = l.last().unwrap().b;
        assert!(l[0].a == w.at && l.windows(2).all(|l| l[0].b == l[1].a) && (end[0] - w.at[0] - 0.6).abs() < 0.02 && end[1].abs() < 0.001, "{l:?}");
        // Standing: nothing.
        for i in 10..20 {
            w.look(w.at, start + std::time::Duration::from_millis(i * 16));
        }
        assert!(w.goes().is_none());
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
        let mut had = Had { head: SetHead { _other: 0, count: 4, list: 0 }, wheels: (0..4).map(|w| (w, Contact { touch: 1, _other: [0; 3], at: [0.0; 3] })).collect(), times: 0, left: VecDeque::new(), way: None, pulls: None, ask: 0, seen: Default::default(), before: Vec::new(), on_it: Vec::new(), measured: 0, by_body: false, begins: None, strays: 0.0, read: None };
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
        let nothing = |l: &Line, others: &[Line]| adds_nothing(l, others.iter(), stays, false);
        assert!(nothing(&l, &front) && !nothing(&l, &front[..1]) && !nothing(&l, &[]));
        let by = |v: f32| Line { a: [l.a[0], l.a[1] + v], b: [l.b[0], l.b[1] + v], ..l };
        assert!(nothing(&by(0.008), &front) && !nothing(&by(0.015), &front) && !nothing(&by(-0.015), &front));
        // After one that was kept only what begins on them.
        let begins = |v: f32| Line { a: [l.a[0], l.a[1] + v], ..l };
        assert!(nothing(&begins(0.008), &front) && adds_nothing(&begins(0.002), front.iter(), stays, true) && !adds_nothing(&begins(0.006), front.iter(), stays, true));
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
                        shown: true, length: 1, stay: 3, stay_snowing: 3, yours: 2, yours_snowing: 2, bare: 1, around: None, bubble: 0, never_bare: false, ruts: None, roofs: false, feet: false, hands: false,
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
        Bubble { cam, far, out: out.into(), stays: stays.into(), worn: 0 }
    }

    /// A picture and the store as he goes about with the bubble (which is as `he` says by the time, s).
    /// `see`: ten times a second.
    fn goes_about(store: &mut Store, (side, fade): (usize, f32), ms: std::ops::Range<u64>, he: impl Fn(f32) -> Bubble, mut see: impl FnMut(&mut Store, &mut Sheet)) -> Sheet {
        let (mut s, mut last) = (None::<Sheet>, None::<Bubble>);
        for now in ms.step_by(20) {
            let b = he(now as f32 / 1000.0);
            if now % HOLDS == 0 || last.replace(b).is_none_or(|l| b != Bubble { cam: b.cam, ..l }) {
                store.hold(b, now);
                store.settle(now, usize::MAX);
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
                        shown: true, length: 1, stay: 1, stay_snowing: if on { 1 } else { 3 }, yours: 0, yours_snowing: 0, bare: 0, around: on.then_some([[of(t, 2, 17.0) as u8 % 3, of(t, 3, 23.0) as u8 % 5], [1, of(t, 4, 19.0) as u8 % 5]]),
                        bubble: 0, never_bare: false, ruts: None, roofs: false, feet: false, hands: true, marks: false, wind: 0.0, cars: false, lies: 0.0, fell: 0.0, snowing, water: false,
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
            let dug = |s: &Sheet, i: usize| s.tread.get(i).map_or(0, |&t| DUG.saturating_sub(t));
            let differ = |i: &usize| s.cover[*i].abs_diff(anew.cover[*i]) > 60 || dug(&s, *i).abs_diff(dug(&anew, *i)) > 4;
            let (other, some) = ((0..s.cover.len()).filter(differ).count(), (0..s.cover.len()).filter(|&i| s.cover[i] < 200 || dug(&s, i) > 0).count());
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
                        shown: true, length: 1, stay: 0, stay_snowing: 1, yours: usual, yours_snowing: usual, bare: 1, around: Some(if snowing { [[9; 2], its] } else { [its, [9; 2]] }), bubble: 0, never_bare: false, ruts: None, roofs: false, feet: false, hands: false,
                        marks: false, wind: 0.0, cars: false, lies: 0.0, fell: 0.0, snowing, water: false,
                    };
                    let (out, long) = (Stays::chosen(&to), number(time).map_or(FOR_GOOD, |m| m as u64 * 60_000));
                    let old = if snowing { out.of(Others) } else { worn::WORN_STAYS };
                    assert_eq!(Bubble::chosen(&to, [3.0, 4.0], out), Bubble { worn: old, ..bubble([3.0, 4.0], number(far).unwrap(), out, Stays(out.0.map(|o| o.max(long)))) }, "{far}, {time}");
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
            let found = Found { lines, ..Found::default() };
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

    /// How far down the snow is pressed at a place, 0 to 1, as the pass has it (IN, DOWN there).
    fn down(s: &Sheet, p: [f32; 2]) -> f32 {
        let t = ((far_in(s, p) - SEEN) / 0.2).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// How far in from the edge of what is pressed a place is, as the pass has it: smooth between nine points. A bare
    /// one among them is as deep as the deepest.
    fn far_in(s: &Sheet, p: [f32; 2]) -> f32 {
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
        points.iter().enumerate().map(|(n, p)| u[n % 3] * v[n / 3] * deep(*p)).sum()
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
        assert!(beside.fine.iter().zip(&was).enumerate().all(|(i, (c, was))| c & 0x1F == match (is_pressed(*was), first(i)) {
            (false, true) => 3,
            (false, _) => 31,
            (_, true) => 19,
            _ => 15,
        } && c >> 5 == was >> 5));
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

    /// Of what the wind bared on the level that is seen no point is missing where something was drawn on another one before.
    #[test]
    fn the_wind_goes_by_its_own_level() {
        let mut store = Store::default();
        (0..40).for_each(|i| _ = store.blow(&wind::Gust { by: 0, mid: [0.0; 2], z: 0.0, wind: 0.6, passed: 0.05, now: 1000 + i * 50 }, 60_000));
        // On a road above it there is a wheel's line at each metre, and another wind.
        let mut above = Store::default();
        (0..80).for_each(|i| _ = above.blow(&wind::Gust { by: 0, mid: [3.0, 1.0], z: 10.0, wind: 1.0, passed: 0.05, now: 1000 + i * 25 }, 60_000));
        for (side, fade) in [(NEAR_SIDE, 0.0), (2048, FADE)] {
            let drawn = |both: bool| {
                let mut s = Sheet::new([0.0; 2], side, fade, 60_000, 4000);
                s.see(Level::of(2.0));
                for y in (-20..20).filter(|_| both) {
                    s.draw(&Line { a: [-30.0, y as f32], b: [30.0, y as f32 + 0.5], at: 3500, half: HALF, z: [high(10.0); 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] });
                }
                above.swept.values().filter(|_| both).for_each(|w| _ = s.sweep(w, true));
                store.swept.values().for_each(|w| _ = s.sweep(w, true));
                s
            };
            let (alone, both, row) = (drawn(false), drawn(true), side / 4);
            let its = |s: &Sheet, i: usize| (0..16).map(|k| (i / row * 4 + k / 4) * side + i % row * 4 + k % 4).map(|k| (s.point(k), s.blown.get(k).copied())).collect::<Vec<_>>();
            let blown: Vec<usize> = (0..row * row).filter(|&i| (0..16).any(|k| alone.cover[(i / row * 4 + k / 4) * side + i % row * 4 + k % 4] < 255)).collect();
            assert!(blown.len() > 1000 && both.marked.iter().filter(|m| **m).count() > blown.len());
            let wrong = blown.iter().filter(|&&i| its(&alone, i) != its(&both, i) || alone.packed[i] != both.packed[i]).count();
            assert_eq!(wrong, 0, "{side}");
        }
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
        let had = Had { head: SetHead { _other: 0, count: 2, list: 0 }, wheels: vec![at(0.0), at(-3.5)], times: 0, left: VecDeque::new(), way: None, pulls: None, ask: 0, seen: Default::default(), before: Vec::new(), on_it: Vec::new(), measured: 0, by_body: false, begins: None, strays: 0.0, read: None };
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
            let (spun, burnt) = (Line { pass: 0, tread: [deep(DIGS); 2], ..one }, Line { pass: 0, tread: [0; 2], ..one });
            // How many points say that more than half of it is gone, and the most that is (of 16).
            let gone = |s: &Sheet| {
                let all: Vec<u32> = if fade == 0.0 { s.tread.iter().filter(|&&t| t < DUG).map(|t| DUG - t).collect() } else { s.cover.iter().map(|&c| if c < 5 { 16 } else { u32::from(c < 60) * 10 }).collect() };
                (all.iter().filter(|&&n| n > 8).count(), all.into_iter().max().unwrap_or(0))
            };
            for lines in [vec![one, spun], vec![spun, one], vec![spun]] {
                let (thin, none) = (drawn(&lines, true), drawn(&lines, false));
                assert!(gone(&thin).0 > 100 && gone(&thin).1 < 16 && gone(&none).0 > 100 && gone(&none).1 == 16, "{fade}: {:?} {:?}", gone(&thin), gone(&none));
                // The snow about it is as ever, and in the small picture so is the cover.
                assert!(fade != 0.0 || thin.cover.iter().all(|&c| c == 255));
            }
            // Whichever was first.
            let (a, b) = (drawn(&[one, spun], true), drawn(&[spun, one], true));
            assert!(a.packed == b.packed && a.fine == b.fine && a.tread == b.tread && a.press == b.press);
            assert!(bare(&drawn(&[one, burnt], true)) > 100);
        }
    }

    /// A car on its own in the game's memory, for [`Tracks::follow`]: four wheels, the two at the back driven.
    const TITLE: usize = 0x1_4000_0000;
    fn a_car(never_bare: bool) -> Tracks {
        use crate::snow::native::there;
        let (slots, pool, set, list) = (0x3000_0000usize, 0x3100_0000usize, 0x3200_0000usize, 0x3300_0000usize);
        (there(TITLE + RVA_ROWS, 1u32), there(TITLE + RVA_SLOTS_PER, WHEEL_SLOT as u32 + 1));
        (there(TITLE + RVA_SLOTS, slots), there(TITLE + RVA_WHEELS, pool), there(slots + WHEEL_SLOT * 2, 0u16));
        (there(pool + 0x320, set), there(pool + 0x328, 0x1000usize), there(set + 0x90, [4u64 << 32, list as u64]));
        for i in 0..4 {
            let (w, state) = (0x3400_0000 + i * 0x2000, 0x3500_0000 + i * 0x100);
            (there(list + i * 8, w), there(w + WHEEL_TURNS, state), there(w + WHEEL_RADIUS, 0.35f32), there(w + 0x1298, 0.27f32));
        }
        let mut t = Tracks::new();
        t.reach = 100.0;
        t.sheet = Some(Sheet::new([0.0; 2], NEAR_SIDE, 0.0, Stays([600_000; 3]), 1000));
        t.sheet.as_mut().unwrap().never_bare = never_bare;
        t
    }

    /// Where the middle of its axle at the back is after so many s, the way it faces, how fast it goes and how much
    /// faster its wheels there turn (m/s).
    type Drives<'a> = &'a dyn Fn(f32) -> ([f32; 2], f32, f32, f32);

    /// It drives for so long (s), looked at as often as in the game; what is to be kept.
    fn goes_on(t: &mut Tracks, way: Drives, from: f32, to: f32) -> Vec<Line> {
        use crate::snow::native::there;
        let mut kept = Vec::new();
        for i in 0..((to - from) / 0.015) as usize {
            let s = from + i as f32 * 0.015;
            let (p, turn, speed, slips) = way(s);
            let (sin, cos) = turn.sin_cos();
            for (n, [ahead, left]) in [[2.72, 0.8], [2.72, -0.8], [0.0, 0.8], [0.0, -0.8]].into_iter().enumerate() {
                let at = [p[0] + cos * ahead - sin * left, p[1] + sin * ahead + cos * left, 0.0f32];
                there(0x3400_0000 + n * 0x2000 + 0xA0, 1u32);
                there(0x3400_0000 + n * 0x2000 + 0xA4, [0u32; 3]);
                there(0x3400_0000 + n * 0x2000 + 0xB0, at);
                let mut state = [0.0f32; 24];
                state[5] = (speed + if n > 1 { slips } else { 0.0 }) / 0.35;
                state[20..22].copy_from_slice(&[speed * cos, speed * sin]);
                there(0x3500_0000 + n * 0x100, state);
            }
            kept.extend(t.follow(TITLE, [0.0, 0.0, 5.0], 1000 + (s * 1000.0) as u64));
        }
        kept
    }

    /// It rolls to a stop, stands and spins its wheels, sets off with them still spinning, and drives on: straight, or
    /// round a bend from 1 m on.
    fn a_burnout(bend: f32) -> impl Fn(f32) -> ([f32; 2], f32, f32, f32) {
        move |s| {
            // Up to -4 m, 2 s there, then 4 m/s more each second.
            let (on, speed) = if s < 2.0 { (-10.0 + 6.0 * s - 1.5 * s * s, 6.0 - 3.0 * s) } else { let t = (s - 4.0).max(0.0); (-4.0 + 2.0 * t * t, 4.0 * t) };
            let slips = if (2.4..5.7).contains(&s) { 12.0 } else { 0.0 };
            let turn = (on - 1.0).max(0.0) * bend;
            let p = if turn > 0.0 { [1.0 + turn.sin() / bend, (1.0 - turn.cos()) / bend] } else { [on, 0.0] };
            (p, turn, speed, slips)
        }
    }

    /// A wheel that slides, locked or spinning a little, leaves a smooth groove: none of the tyre's pattern, a little of the snow
    /// gone in it, and none of the ground bare. Before and after that it has its pattern, and beside it all is as ever.
    #[test]
    fn a_wheel_that_slides_leaves_no_tread() {
        let mut t = a_car(true);
        // The wheels at the back are locked from 1 s to 2 s: from -10 m to 0 m.
        goes_on(&mut t, &|s| ([s * 10.0 - 20.0, 0.0], 0.0, 10.0, if (1.0..2.0).contains(&s) { -10.0 } else { 0.0 }), 0.0, 3.0);
        let s = t.sheet.as_ref().unwrap();
        let of = |x: f32| ((s.from[1] + s.span() - 0.8) / STEP) as usize * s.side + ((x - s.from[0]) / STEP) as usize;
        let tyre = |x: f32| s.tread[of(x)] != SMOOTH && s.tread[of(x)] >= DUG;
        let along = |from: f32, to: f32| (0..=((to - from) / STEP) as usize).map(move |i| from + i as f32 * STEP);
        assert!(along(-18.0, -11.0).all(tyre) && along(2.0, 8.0).all(tyre));
        let gone: Vec<u32> = along(-9.0, -1.0).map(|x| DUG.saturating_sub(s.tread[of(x)])).collect();
        assert!(gone.iter().all(|g| (1..=7).contains(g)) && gone.iter().any(|g| *g > 1), "{gone:?}");
        assert!(s.cover.iter().all(|&c| c == 255) && along(-18.0, 8.0).all(|x| s.press[of(x)] < 40));
    }

    #[test]
    fn a_round_tyre_that_slides_leaves_its_groove() {
        for (half, pass, scrapes) in [(0.0195, 0, false), (0.0195, SINGLE, false), (0.09, SINGLE, false), (0.11, 0, true)] {
            let mut w = Wheel { pass, ..Wheel::new([0.0; 2], 0, 1000, half) };
            assert_eq!(w.scrapes([1.0, 0.0], 0, true, 1100, &mut Vec::new()).is_some(), scrapes, "{half} {pass}");
        }
    }

    /// The game's marks of tyres are laid in the hollow of a wheel that spun, and nowhere else: not where a wheel rolled.
    #[test]
    fn rubber_is_seen_only_where_a_wheel_dug() {
        use crate::snow::native::skids::{Told, tests::laid_at};
        for never in [true, false] {
            let mut t = a_car(never);
            goes_on(&mut t, &a_burnout(0.0), 0.0, 7.0);
            let (s, mut told) = (t.sheet.as_ref().unwrap(), Told::default());
            told.tell(1000, s.from.map(|v| (v / STEP).round() as i64), &s.marked, &mut vec![true; s.marked.len()], |i| s.told_there(i));
            let along: Vec<f32> = (0..150).map(|i| laid_at([i as f32 * 0.1 - 9.0, 0.8])).collect();
            assert!(along[..30].iter().all(|v| *v == 0.0) && along[125..].iter().all(|v| *v == 0.0), "{never}: {along:?}");
            assert!(along[50..60].iter().sum::<f32>() > 8.0, "{never}: {along:?}");
            // It gets there bit by bit, and beside the hollow there is none.
            assert!(along.windows(2).all(|w| (w[1] - w[0]).abs() < 0.75), "{never}: {along:?}");
            assert!((0..120).all(|i| laid_at([i as f32 * 0.1 - 9.0, 0.0]) == 0.0 && laid_at([i as f32 * 0.1 - 9.0, 1.3]) == 0.0));
        }
    }

    /// Writes the small pictures of what is left where a car stood, slid on its side and braked, as before and as now, for
    /// the pass to be run on.
    #[test]
    #[ignore]
    fn stood_and_scraped_to_look_at() {
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        let line = |a: [f32; 2], b: [f32; 2], half: f32, tread: [u16; 2]| Line { a, b, at: 1000, half, z: [high(0.0); 2], whose: Others, pressed: false, pass: 0, tread };
        let write = |name: &str, lines: &[Line], part: f32| {
            let mut s = Sheet::new([0.0; 2], NEAR_SIDE, 0.0, Stays([600_000; 3]), 1000 + (600_000.0 * part) as u64);
            s.never_bare = true;
            s.draw_all(lines.iter().copied(), &[]);
            let all: Vec<u8> = s.fine.iter().flat_map(|c| c.to_le_bytes()).collect();
            std::fs::write(format!("{dir}/{name}"), all).unwrap();
            let words: Vec<String> = tile_words(s.from, 0.0).iter().map(u32::to_string).collect();
            std::fs::write(format!("{dir}/words"), format!("{} {} {}\n{}", s.from[0], s.from[1], s.span(), words.join(" "))).unwrap();
        };
        // A pick-up of 2 by 5.4 m along x, and a car of 1.8 by 4.4 m beside it.
        let stood = |now: Option<usize>| match now {
            None => vec![line([-1.7, 0.0], [1.7, 0.0], 0.5, [0; 2]), line([-1.3, 3.4], [1.3, 3.4], 0.4, [0; 2])],
            Some(k) => vec![line([-1.7, 0.0], [1.7, 0.0], 0.9, [STOOD[k], 0]), line([-1.3, 3.4], [1.3, 3.4], 0.8, [STOOD[k], 0])],
        };
        for (part, late) in [("", 0.0), ("_later", 0.8)] {
            write(&format!("stood_before{part}"), &stood(None), late);
            write(&format!("stood_hard{part}"), &stood(Some(0)), late);
            write(&format!("stood_soft{part}"), &stood(Some(1)), late);
        }
        // A jeep that slides 4 m to the north on its side, and turns by 40 degrees meanwhile.
        let at = |i: i32| { let t = i as f32 / 20.0; let u = t * (2.0 - t); ([0.4 * u, 4.0 * u - 2.0], 0.7 * u) };
        let (mut before, mut after) = (Vec::new(), Vec::new());
        for i in 1..=20 {
            let ((from, _), (to, turn)) = (at(i - 1), at(i));
            let (by, along) = ([to[0] - from[0], to[1] - from[1]], [turn.cos(), turn.sin()]);
            before.push(line(from, to, 1.3, [0; 2]));
            after.push(Line::scrape([to[0] - along[0] * 1.3, to[1] - along[1] * 1.3], [to[0] + along[0] * 1.3, to[1] + along[1] * 1.3], [high(0.0); 2], 0.56, by, Others, 1000));
        }
        write("slid_before", &before, 0.0);
        write("slid_now", &after, 0.0);
        // One that brakes hard, all of its wheels locked or none.
        for (name, slides) in [("brakes_before", false), ("brakes_now", true)] {
            let mut t = a_car(true);
            let way = |s: f32| { let t = (s - 0.8).clamp(0.0, 1.6); ([s.min(0.8) * 11.0 + 11.0 * t - 11.0 / 3.2 * t * t - 12.0, 0.0], 0.0, 11.0 - 11.0 / 1.6 * t, if slides && (0.8..2.4).contains(&s) { 11.0 / 1.6 * t - 11.0 } else { 0.0 }) };
            let mut kept = goes_on(&mut t, &way, 0.0, 2.6);
            kept.extend(t.wheels.values().flat_map(Wheel::rests));
            write(name, &kept, 0.0);
        }
    }

    /// Both pictures of what explosions leave, as before and as now, for the pass: grenades, flashes, a car, and one with tracks over it.
    #[test]
    #[ignore = "writes pictures"]
    fn blasts_to_look_at() {
        use blasts::tests::{as_spots, one};
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        let all = [([0.0, 0.0], 2.1), ([20.0, 0.5], 2.1), ([-25.3, 1.1], 3.5), ([33.2, 14.1], 2.1), ([-25.0, 25.0], 2.1), ([0.3, 20.0], 0.6), ([20.0, 20.7], 0.6), ([12.4, -8.3], 0.6)];
        for (name, now) in [("blasts_before", false), ("blasts_now", true)] {
            for (part, late) in [("", 0.0), ("_later", 0.7)] {
                let mut store = Store::default();
                let when = SINCE - (stay(Nobody) as f64 * late) as u64;
                for (at, size) in all {
                    let lines = match (now, size > 1.0) {
                        (true, true) => vec![one(at, size)],
                        (_, small) => as_spots(at, size).into_iter().map(|l| Line { tread: [if now && !small { SPOT } else { 0 }, 0], ..l }).collect(),
                    };
                    lines.into_iter().for_each(|l| store.add(Line { at: when, ..l }));
                }
                let [_, its] = drive(|s| ([-45.0 + s, 25.6], 0.0), 40.0, 9.0, SINCE - 4000, Others, 600_000.into());
                its.into_iter().for_each(|l| store.add(l));
                for i in 0..40 {
                    let (on, side) = (i as f32 * 0.38, if i % 2 == 0 { 0.09 } else { -0.09 });
                    store.add(feet::print_at([-26.0 + side, 17.0 + on, 0.0], [0.0, 1.0], [-0.03, 0.11], 0.0, SINCE - 3000, Others));
                }
                write_pictures(&store, 2048, SINCE, &dir, &format!("{name}{part}"));
            }
        }
    }

    /// How much of the snow (of 1) the pass leaves at a place of the ground, by the small picture's points about it: of
    /// what a wheel dug out, as far as the hollow goes; of all else by the cover.
    fn left_at(s: &Sheet, p: [f32; 2]) -> f32 {
        let q = [(p[0] - s.from[0]) / STEP - 0.5, (s.from[1] + s.span() - p[1]) / STEP - 0.5];
        let ([x, y], [u, v]) = (q.map(|v| v as usize), q.map(f32::fract));
        let of = |says: &dyn Fn(usize, usize) -> f32| (says(x, y) * (1.0 - u) + says(x + 1, y) * u) * (1.0 - v) + (says(x, y + 1) * (1.0 - u) + says(x + 1, y + 1) * u) * v;
        let gone = of(&|x, y| {
            // The first two of a block say other things: there it takes what is below them.
            let (c, block) = (s.fine[(y + usize::from(y % 4 == 0 && x % 4 < 2)) * s.side + x], s.fine[y / 4 * 4 * s.side + x / 4 * 4]);
            let higher = ((c >> 5 & 63) + 96 - (block >> 5 & 63)) % 64;
            if c & 31 == coats::EVEN { ((f32::from(higher) - 36.0) / 16.0).clamp(0.0, 1.0) } else { 0.0 }
        });
        let cover = of(&|x, y| if is_pressed(s.fine[y * s.side + x]) { 1.0 } else { f32::from(s.fine[y * s.side + x] >> 11) / 31.0 });
        ((cover - EDGE) / 0.16).clamp(0.0, 1.0) * (1.0 - gone * ((far_in(s, p) - SEEN) / 0.3).clamp(0.0, 1.0))
    }

    /// The same along the middle of a tyre's track (0.8 m left of the car's), from -9 m to 6 m in steps of 2 cm.
    fn left_along(s: &Sheet) -> Vec<(f32, f32)> {
        (0..750).map(|i| i as f32 * 0.02 - 9.0).map(|x| (x, [-0.04, 0.0, 0.04].iter().map(|y| left_at(s, [x, 0.8 + y])).sum::<f32>() / 3.0)).collect()
    }

    /// A burnout leaves a thin layer of snow, and from the ordinary track it goes over into it bit by bit, as it does back.
    /// With "tracks stay snowy" off it goes down to the ground, but not as if cut there either.
    #[test]
    fn a_burnout_has_soft_ends_and_thin_snow() {
        for never in [true, false] {
            let mut t = a_car(never);
            goes_on(&mut t, &a_burnout(0.0), 0.0, 7.0);
            let all = left_along(t.sheet.as_ref().unwrap());
            // Over a third of a metre: its lumps are no ends of it.
            let even: Vec<(f32, f32)> = all.windows(17).map(|w| (w[8].0, w.iter().map(|w| w.1).sum::<f32>() / 17.0)).collect();
            let less = |a: &&(f32, f32)| a.1 < 0.5;
            let mid = (all.iter().find(less).unwrap().0 + all.iter().rfind(less).unwrap().0) * 0.5;
            // Where so much is left last before its middle, and first after it.
            let left = |to: f32| (even.iter().rfind(|w| w.0 < mid && w.1 >= to).unwrap().0, even.iter().find(|w| w.0 > mid && w.1 >= to).unwrap().0);
            let (outer, inner) = (left(0.9), left(0.5));
            let within: Vec<f32> = all.iter().filter(|a| a.0 > inner.0 + 0.5 && a.0 < inner.1 - 0.5).map(|a| a.1).collect();
            let (mean, least) = (within.iter().sum::<f32>() / within.len() as f32, within.iter().copied().fold(1.0, f32::min));
            println!("{never}: from 0.9 of it at {} to half at {}, {mean} (at the least {least}), and from half at {} to 0.9 at {}", outer.0, inner.0, inner.1, outer.1);
            // (A cut would be 0.14 m long in that mean. It goes by its lumps, and those by when the car is looked at first.)
            assert!(inner.0 - outer.0 > 0.3 && outer.1 - inner.1 > 0.3, "{never}: it ends as if cut, from {outer:?} to {inner:?}");
            assert!(outer.0 > -6.0 && inner.0 < -3.7 && inner.1 > 1.0 && outer.1 < 4.5, "{never}: {outer:?} {inner:?}");
            assert!(if never { (0.18..0.4).contains(&mean) && least > 0.05 } else { mean < 0.12 }, "{never}: {mean} is left, {least} at the least");
        }
    }

    /// New snow covers what a wheel dug before the hollow is full; whoever rolls over it leaves it as thin.
    #[test]
    fn a_thin_layer_gets_thicker_before_the_hollow_is_full() {
        let line = Line { a: [-6.0, 0.0], b: [6.0, 0.0], at: 1000, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: Way::new(1).pass(), tread: [0, 9000] };
        let look = |used: f32, more: &[Line]| {
            let mut s = Sheet::new([0.0; 2], NEAR_SIDE, 0.0, Stays([100_000; 3]), 1000 + (100_000.0 * used) as u64);
            s.never_bare = true;
            s.draw_all([line, Line { pass: 0, tread: [deep(DIGS); 2], ..line }].into_iter().chain(more.iter().copied()), &[]);
            ((0..200).map(|i| left_at(&s, [i as f32 * 0.04 - 4.0, 0.0])).sum::<f32>() / 200.0, down(&s, [0.0, 0.0]))
        };
        let all = [0.1, 0.5, 0.6, 0.7, 0.8, 0.9].map(|used| look(used, &[]));
        assert!((0.2..0.4).contains(&all[0].0) && all[1] == all[0] && all[4].0 > 0.95 && all[4].1 > 0.5, "{all:?}");
        assert!(all[1..].windows(2).all(|w| w[1].0 > w[0].0 + 0.02 && w[1].1 <= w[0].1), "{all:?}");
        let over = look(0.1, &[Line { a: [-6.0, 0.02], b: [6.0, 0.02], pass: Way::new(2).pass(), ..line }]);
        assert!((over.0 - all[0].0).abs() < 0.03, "{over:?} {:?}", all[0]);
    }

    /// Both pictures of a burnout, for the pass: as it was drawn while the car went, and as it is kept.
    #[test]
    #[ignore = "writes pictures"]
    fn a_burnout_to_look_at() {
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        for never in [true, false] {
            let mut t = a_car(never);
            let mut kept = goes_on(&mut t, &a_burnout(1.0 / 22.0), 0.0, 7.0);
            kept.extend(t.wheels.values().flat_map(Wheel::rests));
            let live = t.sheet.as_ref().unwrap();
            let write = |s: &Sheet, name: &str| {
                let all: Vec<u8> = if s.fine.is_empty() { s.packed.iter().flat_map(|c| c.to_le_bytes()).collect() } else { s.fine.iter().flat_map(|c| c.to_le_bytes()).collect() };
                std::fs::write(format!("{dir}/{name}_{never}"), all).unwrap();
            };
            write(live, "live");
            for (part, name) in [(0.0, "kept"), (0.55, "old"), (0.75, "older"), (0.9, "oldest")] {
                for (side, fade) in [(NEAR_SIDE, 0.0), (2048, FADE)] {
                    let mut s = Sheet::new([0.0; 2], side, fade, Stays([600_000; 3]), 8000 + (600_000.0 * part) as u64);
                    s.never_bare = never;
                    s.draw_all(kept.iter().copied(), &[]);
                    write(&s, &format!("{name}{side}"));
                    let words: Vec<String> = tile_words(s.from, 0.0).iter().map(u32::to_string).collect();
                    std::fs::write(format!("{dir}/words{side}"), format!("{} {} {}\n{}", s.from[0], s.from[1], s.span(), words.join(" "))).unwrap();
                }
            }
            let lines: Vec<String> = kept.iter().map(|l| format!("{:?}", l)).collect();
            std::fs::write(format!("{dir}/lines_{never}.txt"), lines.join("\n")).unwrap();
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
        // Its line goes on as ever. Standing it digs behind it and ahead of it, deeper by and by, and that is told of a few times.
        assert_eq!(w.rest().map(|l| (l.a, l.b, l.pass)), Some(([3.0, 4.0], [3.5, 4.0], 77)));
        let told: Vec<(u64, Line)> = (0..2000).map(|i| began + i * 15).flat_map(|t| w.dig([1.0, 0.0], t).into_iter().flatten().map(move |l| (t, l))).collect();
        assert!(told[0].0 >= began + DIG_STANDS && (20..40).contains(&told.len()), "{}", told.len());
        assert!(told.iter().all(|(_, l)| l.is_dug() && l.a == [3.5, 4.0] && l.b[1] == 4.0 && l.tread[1] == deep(0.0)));
        assert!(told[0].1.b[0] < 3.0 && told[1].1.b[0] > 3.7 && told.windows(2).all(|t| t[0].1.tread[0] <= t[1].1.tread[0]) && told.last().unwrap().1.tread[0] == deep(1.0));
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
                assert_eq!((u64::from(c >> 5 & 63), c & 31), (green(s.height[block]), if coats::is_said(block, row) { car } else { coats::NOBODY as u16 }));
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
            assert!(same(&s) && before[..6].iter().all(|l| suits(&s, l.a, floor) && down(&s, [(l.a[0] + l.b[0]) * 0.5, (l.a[1] + l.b[1]) * 0.5]) > if l.is_sole() { 0.0 } else { 0.9 }), "{i}");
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

    /// What the ground is without him is told as well where the snow of his blocks is a little dirty, and where they have a vehicle's number:
    /// neither is a word of what presses the snow there.
    #[test]
    fn what_is_below_who_lies_is_told_beside_vehicles_and_in_dirty_snow() {
        let row = NEAR_SIDE / 4;
        let mut told = 0;
        for i in 0..12 {
            let [x, y] = [i as f32 * 0.043, i as f32 * 0.031];
            let body = Line { a: [x, y], b: [x + 0.3, y + 0.1], at: 1500, half: 0.15, z: [high(0.45); 2], whose: Others, pressed: true, pass: 0, tread: LAIN };
            let mut s = with(&[body], 600_000, 9000);
            let was = s.fine.clone();
            let his: Vec<usize> = (0..row * row).filter(|b| s.height[*b] & HIS != 0).collect();
            // The points below a block's first two, where only those are his.
            let below = his.iter().flat_map(|&b| [0, 1].map(|k| (b / row * 4 + 1) * NEAR_SIDE + b % row * 4 + k));
            told += below.filter(|n| !is_pressed(was[*n]) && is_pressed(was[*n - NEAR_SIDE])).count();
            for (number, dirt) in [(coats::NOBODY, SLUSH - 1), (3, 0), (3, SLUSH - 1)] {
                s.dirt.fill(dirt);
                let had: Vec<(usize, u64)> = his.iter().map(|b| (*b, s.packed[*b])).collect();
                had.iter().for_each(|&(b, p)| s.packed[b] = p & !0x1F_001F | number << 16 | number);
                s.put(&had);
                let other = (0..was.len()).filter(|n| (s.fine[*n] ^ was[*n]) & 0x7E0 != 0).count();
                assert_eq!(other, 0, "{i} {number} {dirt}");
                s.take_out(had);
            }
        }
        assert!(told > 5, "{told}");
    }

    /// The pictures with no room for what is pressed have half of the red where one pass was, or a little more on the floor of its
    /// track, which is pressed snow for the pass; and next to none where two were.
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
                assert!((0.45..0.7).contains(&one) && two < 0.12, "{one} {two}");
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
            let lines: Vec<Line> = lines.iter().map(|l| if name == "was" { Line { pass: 0, tread: [0; 2], ..*l } } else { *l }).collect();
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

    /// The lines kept of something with two wheels, the rear one so far (m) behind the front one, which goes this way: the rear
    /// one follows it. Half as wide are its tyres; it is the `n`th vehicle, and they were rolled at `at`.
    fn ride(way: impl Fn(f32) -> [f32; 2], long: f32, half: [f32; 2], base: f32, n: u32, at: u64, stays: Stays) -> Vec<Line> {
        let mut had = Had { head: SetHead { _other: 0, count: 2, list: 0 }, wheels: (0..2).map(|w| (w, Contact { touch: 1, _other: [0; 3], at: [0.0; 3] })).collect(), times: 0, left: VecDeque::new(), way: None, pulls: None, ask: 0, seen: Default::default(), before: Vec::new(), on_it: Vec::new(), measured: 0, by_body: false, begins: None, strays: 0.0, read: None };
        let mut rolling: HashMap<usize, Wheel> = HashMap::new();
        let (mut its, mut kept) = (Way::new(n), Vec::new());
        let (from, next) = (way(0.0), way(0.1));
        let turn = (next[1] - from[1]).atan2(next[0] - from[0]);
        let mut rear = [from[0] - turn.cos() * base, from[1] - turn.sin() * base];
        for i in 0..=(long / 0.1) as usize {
            let front = way(i as f32 * 0.1);
            let d = [front[0] - rear[0], front[1] - rear[1]];
            let by = 1.0 - base / d[0].hypot(d[1]);
            rear = [rear[0] + d[0] * by, rear[1] + d[1] * by];
            let places = [front, rear];
            its.on(if i == 0 { 0.0 } else { 0.1 }, base);
            its.turn(&(0..2).filter_map(|w| Some([rolling.get(&w)?.at, places[w]])).collect::<Vec<_>>());
            let mut ended = Vec::new();
            for (w, to) in places.into_iter().enumerate() {
                let single = if half[w] < ROUND_MOST { SINGLE } else { 0 };
                let wheel = rolling.entry(w).or_insert_with(|| Wheel { pass: its.pass() | single, ..Wheel::new(to, 0, 1000, half[w]) });
                if (to[0] - wheel.at[0]).hypot(to[1] - wheel.at[1]) >= 0.05 {
                    let step = wheel.step(to, 0, 1000, &its, its.pass_of(to, places.into_iter(), false) | single);
                    ended.extend(wheel.roll(to, 0, 1000).map(|l| (w, l)));
                    (wheel.pass, wheel.tread[1]) = (step.pass, step.tread[1]);
                }
            }
            had.keep(&ended, &rolling, stays, &mut kept);
        }
        kept.extend(rolling.values().filter_map(Wheel::rest));
        kept.into_iter().map(|l| Line { at, pass: l.pass & 0xFFFF, ..l }).collect()
    }

    /// A way of stretches (m, and 1 / m to the left) from a place on.
    fn way_of(at: [f32; 2], turn: f32, of: &[(f32, f32)]) -> impl Fn(f32) -> [f32; 2] {
        let (mut p, mut t, mut all) = (at, turn, vec![at]);
        for &(long, bend) in of {
            for _ in 0..(long / 0.02).round() as usize {
                t += bend * 0.01;
                p = [p[0] + t.cos() * 0.02, p[1] + t.sin() * 0.02];
                t += bend * 0.01;
                all.push(p);
            }
        }
        move |s| {
            let i = (s / 0.02).max(0.0);
            let (a, b) = (all[(i as usize).min(all.len() - 1)], all[(i as usize + 1).min(all.len() - 1)]);
            [0, 1].map(|k| a[k] + (b[k] - a[k]) * i.fract())
        }
    }

    /// Both pictures of what round tyres leave, for the pass; and as wide as the points show what is pressed. From the north on:
    /// bicycles, motorcycles and cars, each straight on at 0, 10, 30 and 45 degrees; tight and wide bends of the first two;
    /// bicycles across a car's way and along it, others across each other's; old ones; one over what a wheel dug and one with
    /// feet on it.
    #[test]
    #[ignore = "writes pictures"]
    fn grooves_to_look_at() {
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        let (now, stays) = (1_000_000, Stays([60_000; 3]));
        let (bike, motor) = ([0.026; 2], [0.055, 0.08]);
        let mut lines: Vec<Line> = Vec::new();
        let mut n = 0;
        let mut two = |at: [f32; 2], turn: f32, of: &[(f32, f32)], half: [f32; 2], used: f32| {
            n += 1;
            let long = of.iter().map(|v| v.0).sum::<f32>() - 0.1;
            lines.extend(ride(way_of(at, turn, of), long, half, if half[1] > 0.05 { 1.4 } else { 0.98 }, n, now - (60_000.0 * used) as u64, stays));
        };
        for (i, turn) in [0.0f32, 10.0, 30.0, 45.0].into_iter().map(f32::to_radians).enumerate() {
            for (y, half) in [(40.0, bike), (20.0, motor)] {
                let mid = [i as f32 * 20.0 - 40.0, y];
                two([mid[0] - turn.cos() * 8.0, mid[1] - turn.sin() * 8.0], turn, &[(16.0, 0.0)], half, 0.01);
            }
        }
        two([-52.0, -13.0], 0.1, &[(4.0, 0.0), (5.0, 0.25), (8.0, -0.25), (6.0, 0.2), (5.0, 0.0)], bike, 0.01);
        two([-52.0, -22.0], 0.0, &[(4.0, 0.0), (9.0, 1.0 / 12.0), (12.0, -1.0 / 12.0), (5.0, 0.0)], bike, 0.01);
        two([-14.0, -20.0], 0.0, &[(4.0, 0.0), (9.0, 1.0 / 12.0), (12.0, -1.0 / 9.0), (5.0, 0.0)], motor, 0.01);
        // About a car's way along x at y = -10, its wheels 0.8 m beside that.
        two([30.0, -14.0], std::f32::consts::FRAC_PI_2, &[(8.0, 0.0)], bike, 0.01);
        two([34.0, -13.0], 0.6, &[(10.0, 0.0)], bike, 0.01);
        two([18.0, -10.0 - 0.8 - HALF - 0.10], 0.0, &[(11.0, 0.0)], bike, 0.01);
        two([18.0, -9.2], 0.0, &[(30.0, 0.0)], bike, 0.01);
        two([46.0, -14.0], 1.2, &[(9.0, 0.0)], motor, 0.01);
        two([28.0, 10.0], 0.0, &[(14.0, 0.0)], bike, 0.01);
        two([33.0, 4.0], 1.4, &[(12.0, 0.0)], bike, 0.01);
        two([33.0, 7.0], 0.5, &[(11.0, 0.0)], motor, 0.01);
        for (i, used) in [0.55, 0.65, 0.75, 0.85, 0.95].into_iter().enumerate() {
            two([-50.0, -40.0 - i as f32 * 2.0], 0.05, &[(14.0, 0.0)], bike, used);
            two([-30.0, -40.0 - i as f32 * 2.0], 0.05, &[(14.0, 0.0)], motor, used);
        }
        two([8.0, -47.0], 1.1, &[(6.0, 0.0)], bike, 0.01);
        two([5.0, -34.0], 0.1, &[(12.0, 0.0)], bike, 0.01);
        let straight = |mid: [f32; 2], turn: f32, half: f32| move |s: f32| ([mid[0] + (s - half) * turn.cos(), mid[1] + (s - half) * turn.sin()], turn);
        for (i, turn) in [0.0f32, 10.0, 30.0, 45.0].into_iter().map(f32::to_radians).enumerate() {
            lines.extend(drive(straight([i as f32 * 20.0 - 40.0, 0.0], turn, 8.0), 14.0, 8.0, 20_000 + 500 * i as u64, Others, stays)[1].iter().map(|l| Line { at: now, pass: l.pass & 0xFFFF, ..*l }));
        }
        lines.extend(drive(straight([35.0, -10.0], 0.0, 17.0), 32.0, 8.0, 30_000, Others, stays)[1].iter().map(|l| Line { at: now, pass: l.pass & 0xFFFF, ..*l }));
        let (a, b, c) = ([4.0, -44.0], [8.0, -44.0], [14.0, -44.0]);
        for (a, b, by) in [(a, b, [0.0, DIGS]), (b, c, [DIGS, DIGS])] {
            lines.push(Line { a, b, at: now, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: by.map(deep) });
        }
        for i in 0..14 {
            let side = if i % 2 == 0 { 0.1 } else { -0.1 };
            lines.push(feet::print_at([6.0 + i as f32 * 0.68, -33.3 + side, 0.0], [1.0, side], [-0.03, 0.11], 0.0, now, Others));
        }
        for name in ["grooves", "was"] {
            let lines: Vec<Line> = lines.iter().map(|l| if name == "was" && l.is_rolled() { Line { half: l.half.max(HALF_THIN), pass: l.pass & !SINGLE, ..*l } } else { *l }).collect();
            let near = with(&lines, stays, now);
            std::fs::write(format!("{dir}/{name}.565"), near.fine.iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
            let mut far = Sheet::new([0.0; 2], 2048, FADE, stays, now);
            far.draw_all(lines.iter().copied(), &[]);
            std::fs::write(format!("{dir}/{name}.bc1"), far.packed.iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
            let mut words = tile_words(near.from, 0.0);
            words[11] |= u32::from(near.dug_till > now) | GROOVES_THERE * u32::from(near.groove_till > now);
            std::fs::write(format!("{dir}/{name}.txt"), format!("{} {} {}\n{}\n{} {} {}", near.from[0], near.from[1], near.span(), words.map(|w| w.to_string()).join(" "), far.from[0], far.from[1], far.span())).unwrap();
        }
    }

    /// What both rows of points about a place say of a groove, as the pass has it: how far to the left of its middle the place
    /// is, half how wide the tyre is (m), and how much of it is left (0 to 1).
    fn grooves_at(s: &Sheet, p: [f32; 2]) -> Vec<(f32, f32, f32)> {
        let at = [(p[0] - s.from[0]) / STEP - 0.5, (s.from[1] + s.span() - p[1]) / STEP - 0.5];
        let ([x, y], [u, v]) = (at.map(|v| v as usize), at.map(f32::fract));
        let point = |i: usize, j: usize| s.fine[(y + j) * s.side + x + i];
        let says = |c: u16| (16..31).contains(&(c & 31)).then(|| u32::from((c & 31) - 16) * 64 + u32::from(c >> 5 & 63));
        let way = |j: usize| {
            let i = (x + y + j) % 2;
            let red = point(i, j) >> 11;
            let there = (24..31).contains(&red) && ((x + i) % 4 != 0 || (y + j) % 4 != 0);
            says(point(i, j)).filter(|_| there).map(|w| ((w as f32 / GROOVE_TURN as f32 * std::f32::consts::TAU).sin_cos(), f32::from(red - 23) / 7.0))
        };
        let row = |j: usize| {
            let i = 1 - (x + y + j) % 2;
            let place = (0..60).find(|n| says(point(i, j)) == Some(Groove::place(*n)))?;
            let n = place * 10 + 31 - u32::from(point(i, j) >> 11);
            let (wide, part, long, mid) = if n < 360 { (n / 120, n % 120, 0.0033, 59.5) } else { ((n - 360) / 80 + 3, (n - 360) % 80, 0.0066, 39.5) };
            let ((sin, cos), left) = way(j).or_else(|| way(1 - j))?;
            Some(((part as f32 - mid) * long + (j as f32 - v) * STEP * cos - (u - i as f32) * STEP * sin, GROOVES[wide as usize], left))
        };
        (0..2).filter_map(row).collect()
    }

    /// A line of a round tyre, straight on through a place.
    fn groove(mid: [f32; 2], turn: f32, long: f32, half: f32, at: u64, vehicle: u64) -> Line {
        let d = [turn.cos() * long * 0.5, turn.sin() * long * 0.5];
        let single = if half < SLIM { 0 } else { SINGLE };
        Line { a: [mid[0] - d[0], mid[1] - d[1]], b: [mid[0] + d[0], mid[1] + d[1]], at, half, z: [0; 2], whose: Others, pressed: false, pass: vehicle << 6 | single, tread: [0, (long / TREAD * FINE) as u16] }
    }

    /// In the pass' own reading of its points a bicycle's line is as wide as its tyre and has no gap, whichever way it lies
    /// against the points; so is a motorcycle's. Beside it nothing of the snow is pressed or gone.
    #[test]
    fn a_groove_is_as_wide_as_its_tyre() {
        for (n, half) in [0.026, 0.0195, 0.0369, 0.0515, 0.0699, 0.0923].into_iter().cycle().take(72).enumerate() {
            let (turn, mid) = ((n as f32 * 7.3).to_radians(), [n as f32 * 0.037, n as f32 * -0.021]);
            let s = with(&[groove(mid, turn, 8.0, half, 1000, 5)], 600_000, 1000);
            let its = GROOVES.into_iter().find(|g| (g - half).abs() < 0.0005).unwrap();
            for on in (-58..58).map(|i| i as f32 * 0.061) {
                let is_in = |off: f32| grooves_at(&s, [mid[0] + turn.cos() * on - turn.sin() * off, mid[1] + turn.sin() * on + turn.cos() * off]).iter().any(|g| g.0.abs() < g.1);
                let there: Vec<f32> = (-120..=120).map(|i| i as f32 * 0.002).filter(|off| is_in(*off)).collect();
                let (from, to) = (there[0], *there.last().unwrap());
                let room = if half < SLIM { 0.005 } else { 0.009 };
                assert!((-46..=46).map(|i| i as f32 * 0.002).filter(|off| off.abs() < its - room).all(is_in), "{half} {turn} {on}: a gap");
                assert!((to - from - its * 2.0).abs() < room && (from + to).abs() < room, "{half} {turn} {on}: {from} to {to}");
            }
            assert!(s.press.iter().all(|p| *p == 255) && s.cover.iter().all(|c| *c == 255));
            // Its points press too little for the pass to see it as other tracks.
            assert!(s.fine.iter().filter(|c| is_pressed(**c)).all(|c| c >> 11 >= 22) && (half >= SLIM) == s.first.iter().any(|f| *f != NO_FIRST));
        }
    }

    /// Round bends both wheels of a bicycle leave their own groove, each unbroken wherever the other one is, and between them is
    /// snow; on a straight way they leave one.
    #[test]
    fn each_wheel_leaves_its_own_groove() {
        let of = [(4.0, 0.0), (7.0, 0.2), (6.0, -0.25), (6.0, 0.0)];
        for turn in [0.0f32, 0.4, 0.9, 1.7, 2.9] {
            let way = way_of([-3.0, 2.0], turn, &of);
            let s = with(&ride(&way, 22.9, [0.026; 2], 0.98, 5, 1000, 600_000.into()), 600_000, 1000);
            let mut rear = way(0.0);
            let (mut apart, mut between) = (0.0f32, 0);
            for i in 1..229 {
                let front = way(i as f32 * 0.1);
                let d = [front[0] - rear[0], front[1] - rear[1]];
                let by = 1.0 - 0.98 / d[0].hypot(d[1]);
                if by <= 0.0 {
                    continue;
                }
                rear = [rear[0] + d[0] * by, rear[1] + d[1] * by];
                if i < 25 || i > 215 {
                    continue;
                }
                // (A line may be CHORD beside its wheel's way, and a point says where it is as if it went straight on.)
                for p in [front, rear] {
                    assert!(grooves_at(&s, p).iter().any(|g| g.0.abs() < 0.016 && g.2 == 1.0), "{turn} {i}: {:?}", grooves_at(&s, p));
                }
                // How far the rear one goes beside the way of the front one.
                let (off, at) = (0..i * 5).map(|k| way(k as f32 * 0.02)).map(|q| ((q[0] - rear[0]).hypot(q[1] - rear[1]), q)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
                apart = apart.max(off);
                if off > 0.075 {
                    between += 1;
                    let mid = grooves_at(&s, [(rear[0] + at[0]) * 0.5, (rear[1] + at[1]) * 0.5]);
                    assert!(mid.iter().all(|g| g.0.abs() > g.1), "{turn} {i}, {off} apart: {mid:?}");
                }
            }
            assert!(apart > 0.09 && between > 30, "{apart} {between}");
        }
    }

    /// No point of another tyre has a number that says how far beside a groove a place is, however wide it is, wherever beside
    /// it or beyond its end the point is, and however much is filled up.
    #[test]
    fn no_other_tyre_says_what_a_groove_does() {
        let all: HashSet<u32> = (0..60).map(Groove::place).collect();
        assert!(all.len() == 60 && all.iter().all(|n| *n < 960));
        let mut seen = HashSet::new();
        for i in 0..350 {
            let (half, turn) = (HALF_THIN + i as f32 * 0.001, i as f32 * 0.77);
            let l = Line { b: [turn.cos() * 1.5, turn.sin() * 1.5], ..Line { pass: 77 << 6, ..groove([0.0; 2], 0.0, 1.0, half, 0, 1) } };
            let l = Line { a: [0.0; 2], ..l };
            let lies = Lies::new(&l).unwrap();
            for (x, y) in (-18..19i64).flat_map(|y| (-18..19i64).map(move |x| (x, y))) {
                let p = [x, y].map(|v| (v as f32 + 0.5) * STEP);
                let t = ((p[0] * l.b[0] + p[1] * l.b[1]) / 2.25).clamp(0.0, 1.0);
                if pressed_at((p[0] - l.b[0] * t).hypot(p[1] - l.b[1] * t) - half, 1.0) < 255 {
                    let c = lies.at([x, y], false, 0) as u16;
                    seen.insert(u32::from((c & 31) - 16) * 64 + u32::from(c >> 5 & 63));
                }
            }
        }
        assert!(seen.len() > 850 && seen.is_disjoint(&all), "{}", seen.len());
        // The pass has the numbers of the widths, and those of the steps.
        let tail = crate::snow::patch::SNOW_PASS.tail;
        let has = |v: f32| tail.chunks_exact(4).any(|w| (f32::from_le_bytes(w.try_into().unwrap()).abs() - v).abs() < 1.0e-7);
        assert!([0.0195, 0.0048, 0.001_95, 1.0 / GROOVE_TURN as f32, GROOVE_PARTS[0].1 as f32].into_iter().all(has) && GROOVE_PARTS[1].1 == GROOVE_PARTS[0].1 * 2.0);
        assert!(GROOVES.iter().enumerate().all(|(k, g)| (0.0195 + 0.0048 * k as f32 + 0.001_95 * (k * k) as f32 - g).abs() < 1.0e-4));
    }

    /// The points of cars' and trucks' tyres in both pictures are to the bit what they were before there were grooves; and one
    /// that crosses their tracks changes none of them that is pressed enough to be seen.
    #[test]
    fn other_tyres_are_told_as_ever() {
        let mut lines = Vec::new();
        for (n, half) in [HALF, 0.1, 0.17, 0.36].into_iter().enumerate() {
            let its = drive(bends([-30.0, n as f32 * 9.0 - 14.0], 0.3, 0.1), 40.0, 9.0, 500 * (n as u64 + 3), Others, 600_000.into());
            lines.extend(its[1].iter().map(|l| Line { half, ..*l }));
        }
        let near = with(&lines, 60_000, 30_000);
        let mut far = Sheet::new([0.0; 2], 2048, FADE, 60_000, 30_000);
        far.draw_all(lines.iter().copied(), &[]);
        let sum = |all: Vec<u8>| crate::snow::builder::fnv1a(&all);
        let sums = [sum(near.fine.iter().flat_map(|c| c.to_le_bytes()).collect()), sum(far.packed.iter().flat_map(|c| c.to_le_bytes()).collect())];
        assert_eq!(sums, [4661104706395628271, 8619208960078180626]);
        assert!(near.groove_till == 0 && far.shade.is_empty());
        lines.extend((0..12).map(|i| groove([i as f32 * 3.0 - 28.0, 0.0], 1.2 + i as f32 * 0.03, 50.0, 0.026, 30_000, i + 1)));
        let with_them = with(&lines, 60_000, 30_000);
        assert!(with_them.groove_till > 30_000);
        let (mut crossed, mut same) = (0, 0);
        for i in (0..near.fine.len()).filter(|&i| near.fine[i] != with_them.fine[i]) {
            crossed += 1;
            let was = near.fine[i];
            assert!(!is_pressed(was) || was >> 11 >= 23 || i % 4 == 0 && i / NEAR_SIDE % 4 == 0, "{i}: {was:x}");
        }
        for i in (0..near.fine.len()).filter(|&i| is_pressed(near.fine[i]) && near.fine[i] >> 11 < 22) {
            same += usize::from(near.fine[i] == with_them.fine[i]);
        }
        assert!(crossed > 10_000 && same > 5_000, "{crossed} {same}");
    }

    /// Whichever of them is drawn first, the points are the same; a groove fills up bit by bit, till nothing is left; and it
    /// goes with the picture as that moves on.
    #[test]
    fn grooves_go_as_other_tracks_do() {
        let lines: Vec<Line> = (0..24).map(|i| groove([(i % 5) as f32 * 0.31, (i % 7) as f32 * 0.23], i as f32 * 0.61, 5.0, [0.02, 0.026, 0.06][i % 3], 1000 + i as u64 * 1500, i as u64 % 9 + 1)).collect();
        let (all, back) = (with(&lines, 60_000, 40_000), with(&lines.iter().rev().copied().collect::<Vec<_>>(), 60_000, 40_000));
        assert!(all.fine == back.fine && all.packed == back.packed && all.groove.iter().any(|g| *g != NO_GROOVE));
        let mut s = with(&lines[..12], 60_000, 40_000);
        let was = (s.fine.clone(), s.groove.clone(), s.first.clone());
        let mut noted = Noted::default();
        lines[12..].iter().for_each(|l| _ = s.draw_noting(l, Some(&mut noted)));
        assert!(s.groove == all.groove);
        s.undo(noted);
        assert!((s.groove.clone(), s.first.clone()) == (was.1, was.2) && s.fine.iter().zip(&was.0).filter(|(a, b)| a != b).count() < 40);
        let mut had = 1.1;
        for used in [0.3, 0.55, 0.62, 0.7, 0.78, 0.86, 0.93, 1.01] {
            let s = with(&[groove([0.0; 2], 0.4, 20.0, 0.026, 100_000 - (60_000.0 * used) as u64, 5)], 60_000, 100_000);
            let left: Vec<f32> = (-140..140).map(|i| i as f32 * 0.07).map(|on| grooves_at(&s, [on * 0.4f32.cos(), on * 0.4f32.sin()]).iter().map(|g| g.2).fold(0.0, f32::max)).collect();
            let mean = left.iter().sum::<f32>() / left.len() as f32;
            let to = 1.0 - (used * 2.0f32 - 1.0).clamp(0.0, 1.0).powf(FILLS);
            assert!(mean < had && (mean - to).abs() < 0.12 && (used < 1.0 || mean == 0.0), "{used}: {mean} for {to}");
            had = mean + 0.001;
        }
        let (mut moved, by) = (Some(back), [PIECES as f32 * STEP * 4.0, 0.0]);
        Sheet::lay(&mut moved, by, NEAR_SIDE, 0.0, 40_000, &Found { lines: lines.clone(), ..Found::default() });
        let mut anew = Sheet::new(by, NEAR_SIDE, 0.0, 60_000, 40_000);
        (anew.from, anew.now) = (moved.as_ref().unwrap().from, 40_000);
        anew.draw_all(lines.iter().copied(), &[]);
        assert!((0..all.groove.len()).all(|i| moved.as_ref().unwrap().groove[i] as u16 == anew.groove[i] as u16));
    }

    /// The large picture has a shade for a groove, as much of it as the pass makes of it near by: without a height where it is
    /// alone, so that the pass knows it; beside a car's track as little as is seen of one. It takes no snow, whoever went there
    /// before.
    #[test]
    fn a_groove_is_a_shade_from_afar() {
        let red = |s: &Sheet, x: usize, y: usize| {
            let block = s.packed[y / 4 * (s.side / 4) + x / 4];
            (unpacked(block)[y % 4 * 4 + x % 4] >> 11, block >> 5 & 63)
        };
        for (half, y) in [(0.026, 0.0), (0.026, 0.03), (0.026, 0.06), (0.08, 0.02)] {
            let mut s = Sheet::new([0.0; 2], 2048, FADE, 60_000, 1000);
            s.draw_all([groove([0.0, y], 0.0, 20.0, half, 1000, 5)].into_iter(), &[]);
            for x in 960..1090 {
                let taken: f32 = (1016..1032).map(|y| 1.0 - f32::from(red(&s, x, y).0) / 31.0).sum::<f32>() * STEP;
                assert!((taken / (SECTION * half) - 1.0).abs() < 0.2, "{half} {y}: {taken}");
                assert!((1016..1032).all(|y| red(&s, x, y).0 == 31 || red(&s, x, y).1 == NO_HEIGHT));
            }
            let ends = Line { pass: 9 << 6, half: HALF, ..groove([0.0, y + 0.3], 0.0, 20.0, 0.026, 1000, 9) };
            let [mut car, mut both] = [(); 2].map(|()| Sheet::new([0.0; 2], 2048, FADE, 60_000, 1000));
            car.draw_all([ends].into_iter(), &[]);
            both.draw_all([ends, groove([0.0, y], 0.0, 20.0, half, 1000, 5)].into_iter(), &[]);
            let least = if half < SLIM { 21 } else { 19 };
            for (x, y) in (960..1090).flat_map(|x| (1000..1040).map(move |y| (x, y))) {
                let (was, now) = (red(&car, x, y), red(&both, x, y));
                assert!(now.0 == was.0 || (18..31).contains(&now.0) && now.0 <= was.0, "{was:?} {now:?}");
                assert!(now.0 >= least.min(was.0).saturating_sub(4) && (now.1 != NO_HEIGHT || now.0 == 31 || was.0 == 31));
            }
            assert!(both.cover.iter().all(|c| *c == 255));
        }
    }

    /// Half a wheel's width is the game's own number, but no car's is less than what the points show; without one it goes by how
    /// many wheels there are. And only thin wheels, or those of what has two, leave a groove.
    #[test]
    fn a_wheels_width_is_its_own() {
        assert_eq!([Some(0.05), Some(0.12), Some(0.3), None, Some(0.004), Some(f32::NAN)].map(|w| half_of(w, 2)), [0.025, 0.06, 0.15, HALF_THIN, HALF_THIN, HALF_THIN]);
        assert_eq!([Some(0.05), Some(0.12), Some(0.24), Some(0.95), None].map(|w| half_of(w, 4)), [0.025, HALF_THIN, 0.12, HALF_WIDE, HALF]);
        let line = |half: f32, pass: u64| Line { half, pass, ..groove([0.0; 2], 0.0, 1.0, 0.02, 0, 1) };
        assert!([(0.025, 77 << 6), (0.06, 77 << 6 | SINGLE), (0.1, 77 << 6 | SINGLE | 1 << 11)].iter().all(|(h, p)| line(*h, *p).is_round()));
        assert!([(HALF_THIN, 77 << 6), (HALF, 77 << 6 | 3 << 11), (0.025, 0)].iter().all(|(h, p)| !line(*h, *p).is_round()));
        // Two wheels beside each other are a trailer's, and leave what a car's do.
        let on = |x: f32, y: f32, touch: u32| (1, Contact { touch, _other: [0; 3], at: [x, y, 0.0] });
        let of = |wheels: Vec<(usize, Contact)>| Had { head: SetHead { _other: 0, count: wheels.len() as u32, list: 0 }, wheels, times: 0, left: VecDeque::new(), way: None, pulls: None, ask: 0, seen: Default::default(), before: Vec::new(), on_it: Vec::new(), measured: 0, by_body: false, begins: None, strays: 0.0, read: None };
        let faces = [0.6f32, 0.8];
        assert!(of(vec![on(0.0, 0.0, 1), on(-0.7, -1.2, 1)]).is_single(faces) && of(vec![on(0.0, 0.0, 1), on(9.0, 0.0, 0)]).is_single(faces));
        assert!(!of(vec![on(0.0, 0.0, 1), on(1.2, -0.9, 1)]).is_single(faces) && !of(vec![on(0.0, 0.0, 1); 4]).is_single(faces));
        // A picture in blocks has them as wide as it can show, and what a wheel digs is that wide, too.
        let mut coarse = with(&[], 60_000, 1000);
        coarse.in_blocks();
        assert!(coarse.draw(&groove([0.0; 2], 0.3, 6.0, 0.026, 1000, 5)) && coarse.first.iter().any(|f| f >> 11 < 8) && coarse.groove.is_empty());
        assert_eq!(Wheel::new([0.0; 2], 0, 0, 0.026).digs_out([0.0; 2], [1.0, 0.0], [0; 2], [1.0; 2], 5).half, HALF_THIN);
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

    /// Where the middle of a car's rear axle is each cm of its way, and which way it faces.
    type Path = Vec<([f32; 2], f32)>;

    /// A way of stretches (m, and 1 / m to the left: each bend comes on over 3 m), turned by so much, in the middle of
    /// the map.
    fn path(of: &[(f32, f32)], turn: f32) -> Path {
        let (mut p, mut t, mut bend, mut out) = ([0.0f64; 2], f64::from(turn), 0.0f64, Vec::new());
        for &(long, to) in of {
            let was = bend;
            for i in 0..(long * 100.0) as usize {
                bend = was + (f64::from(to) - was) * (i as f64 / 300.0).min(1.0);
                out.push((p, t));
                let mid = t + bend * 0.005;
                (p, t) = ([p[0] + mid.cos() * 0.01, p[1] + mid.sin() * 0.01], t + bend * 0.01);
            }
        }
        let mid = [0, 1].map(|i| {
            let all = || out.iter().map(|(p, _)| p[i]);
            (all().fold(f64::MAX, f64::min) + all().fold(f64::MIN, f64::max)) * 0.5
        });
        out.iter().map(|(p, t)| ([0, 1].map(|i| (p[i] - mid[i]) as f32), *t as f32)).collect()
    }

    /// The wheels of a car, of one with wider rear tyres and of a truck: ahead of its rear axle, to the left, and half as
    /// wide (m). And where one is.
    const CAR: [[f32; 3]; 4] = [[2.7, 0.8, HALF], [2.7, -0.8, HALF], [0.0, 0.8, HALF], [0.0, -0.8, HALF]];
    const WIDE_BEHIND: [[f32; 3]; 4] = [[2.7, 0.8, HALF], [2.7, -0.8, HALF], [0.0, 0.8, 0.16], [0.0, -0.8, 0.16]];
    const TRUCK: [[f32; 3]; 4] = [[5.5, 1.0, 0.15], [5.5, -1.0, 0.15], [0.0, 1.0, 0.15], [0.0, -1.0, 0.15]];
    fn wheel_at((p, t): ([f32; 2], f32), [ahead, left, _]: [f32; 3]) -> [f32; 2] {
        [p[0] + t.cos() * ahead - t.sin() * left, p[1] + t.sin() * ahead + t.cos() * left]
    }

    /// A vehicle as the game has it in its memory, followed as on the snow's thread, in a picture with so many points on
    /// its side where wheels only press.
    fn followed(wheels: &[[f32; 3]; 4], side: usize) -> Tracks {
        use crate::snow::native::there;
        there(SET + 0x90, SetHead { _other: 0, count: 4, list: SET + 0x1000 });
        for (i, w) in wheels.iter().enumerate() {
            there(SET + 0x1000 + i * 8, wheel(i));
            there(wheel(i) + 0x1298, w[2] * 2.0);
        }
        let mut t = Tracks::new();
        (t.sets, t.next_find, t.reach) = (vec![SET], u64::MAX, 100.0);
        t.sheet = Some(Sheet { never_bare: true, ..Sheet::new([0.0; 2], side, 0.0, 600_000, 1000) });
        t
    }
    const SET: usize = 0x6000_0000;
    fn wheel(i: usize) -> usize {
        SET + 0x10_0000 + i * 0x2000
    }

    /// It is there now, and is looked at so many ms after `start`: what is to be kept.
    fn looks(t: &mut Tracks, wheels: &[[f32; 3]; 4], at: ([f32; 2], f32), start: Instant, ms: u64) -> Vec<Line> {
        for (i, w) in wheels.iter().enumerate() {
            let p = wheel_at(at, *w);
            crate::snow::native::there(wheel(i) + 0xA0, Contact { touch: 1, _other: [0; 3], at: [p[0], p[1], 0.0] });
        }
        super::super::REAL.set(Some(start + Duration::from_millis(ms)));
        t.follow(0x5000_0000, [at.0[0], at.0[1], 5.0], 1000 + ms)
    }

    /// Drives it along a way: the picture as it was drawn live, and all that is kept of it.
    fn follows(way: &Path, wheels: &[[f32; 3]; 4], speed: f32, fps: f32) -> (Sheet, Vec<Line>) {
        let (mut t, start, mut kept, mut ms) = (followed(wheels, NEAR_SIDE), Instant::now(), Vec::new(), 0);
        for n in 0.. {
            let Some(at) = way.get(((ms as f32 / 1000.0 * fps).floor() / fps * speed * 100.0) as usize) else { break };
            kept.extend(looks(&mut t, wheels, *at, start, ms));
            ms += [13, 15, 14, 12, 16][n % 5];
        }
        kept.extend(t.wheels.values().filter_map(Wheel::rest));
        (t.sheet.unwrap(), kept)
    }

    /// Dug out, pressed and untouched snow are told apart, and nothing is said of what lies beyond the picture.
    #[test]
    fn the_snow_at_a_place_is_known() {
        let mut s = Sheet { never_bare: true, ..Sheet::new([0.0; 2], NEAR_SIDE, 0.0, 600_000, 1000) };
        let l = |y: f32, pass, tread| Line { a: [-5.0, y], b: [5.0, y], at: 1000, half: HALF, z: [0; 2], whose: Others, pressed: false, pass, tread };
        s.draw(&l(0.0, 1, [0; 2]));
        s.draw(&l(5.0, 1, [0; 2]));
        s.draw(&l(5.0, 0, [deep(DIGS); 2]));
        assert_eq!([[0.0, 0.0], [0.0, 5.0], [0.0, 10.0], [200.0, 0.0]].map(|[x, y]| s.snow_at([x, y, 0.0])), [Snow::Pressed, Snow::Thin, Snow::Whole, Snow::Unknown]);
        // Beside the track of a wheel on a road 6 m over it nothing is known of the place below, and on that road all the snow is there.
        s.draw(&Line { a: [-5.0, 20.0], b: [5.0, 20.0], at: 1000, half: HALF, z: [high(6.0); 2], whose: Others, pressed: false, pass: 1 << 11 | 5, tread: [0; 2] });
        assert_eq!([0.0, 6.0].map(|z| s.snow_at([0.0, 20.5, z])), [Snow::Unknown, Snow::Whole]);
    }

    /// Lines for all of what its wheels rolled, to 4 cm, and a picture of that.
    fn as_lines(way: &Path, wheels: &[[f32; 3]; 4]) -> Vec<Line> {
        let of = |w: &[f32; 3]| {
            let at: Vec<[f32; 2]> = way.iter().step_by(4).map(|at| wheel_at(*at, *w)).collect();
            at.windows(2).map(|p| Line { a: p[0], b: p[1], at: 1000, half: w[2], z: [0; 2], whose: Others, pressed: false, pass: 1, tread: [0; 2] }).collect::<Vec<_>>()
        };
        wheels.iter().flat_map(of).collect()
    }
    fn as_it_went(way: &Path, wheels: &[[f32; 3]; 4]) -> Sheet {
        pressed_by(as_lines(way, wheels))
    }

    /// A picture of these lines where wheels only press.
    fn pressed_by(lines: impl IntoIterator<Item = Line>) -> Sheet {
        let mut s = Sheet { never_bare: true, ..Sheet::new([0.0; 2], NEAR_SIDE, 0.0, 600_000, 1000) };
        s.draw_all(lines.into_iter(), &[]);
        s
    }

    /// The outermost edges of a track as the pass sees them (m to the left of a place and to its right), looked for
    /// from 75 cm out.
    fn edges(s: &Sheet, p: [f32; 2], turn: f32) -> [f32; 2] {
        [1.0, -1.0].map(|side| {
            let is_in = |off: f32| down(s, [p[0] - turn.sin() * off * side, p[1] + turn.cos() * off * side]) >= 0.5;
            let out = (0..75).map(|i| 0.75 - i as f32 * 0.02).find(|&off| is_in(off)).unwrap_or(-0.75);
            let (lo, _) = (0..7).fold((out, out + 0.02), |(lo, hi), _| if is_in((lo + hi) * 0.5) { ((lo + hi) * 0.5, hi) } else { (lo, (lo + hi) * 0.5) });
            lo * side
        })
    }

    /// The edges of a track go on without a step, on a straight road and round any bend: as it is drawn live, laid anew
    /// from the lines that are kept, and where a piece of the one lies beside one of the other.
    #[test]
    fn the_edges_of_a_track_are_even() {
        let ways: [(f32, &[(f32, f32)]); 6] = [
            (9999.0, &[(50.0, 0.0)]),
            (8.0, &[(14.0, 0.0), (12.0, 1.0 / 8.0), (15.0, 0.0)]),
            (15.0, &[(14.0, 0.0), (18.0, 1.0 / 15.0), (14.0, 0.0)]),
            (30.0, &[(12.0, 0.0), (18.0, 1.0 / 30.0), (18.0, -1.0 / 30.0), (12.0, 0.0)]),
            (60.0, &[(10.0, 0.0), (50.0, 1.0 / 60.0), (10.0, 0.0)]),
            (150.0, &[(10.0, 0.0), (50.0, 1.0 / 150.0), (10.0, 0.0)]),
        ];
        for (n, (wheels, speed, fps)) in [(CAR, 8.0, 30.0), (CAR, 20.0, 60.0), (WIDE_BEHIND, 11.0, 60.0), (TRUCK, 11.0, 60.0)].into_iter().enumerate() {
            for (radius, of) in ways.iter().filter(|w| speed * speed / w.0 < 13.0 && (w.0 > 20.0 || wheels != TRUCK)) {
                let way = path(of, 0.3 + n as f32 * 0.8 + radius * 0.01);
                let (live, kept) = follows(&way, &wheels, speed, fps);
                let true_to = as_it_went(&way, &wheels);
                let anew = pressed_by(kept.iter().copied());
                let look = |s: &Sheet, what: &str| {
                    for w in &wheels[..2] {
                        let mut had: VecDeque<[f32; 2]> = VecDeque::new();
                        for i in (400..way.len() - 700).step_by(4) {
                            let (p, q) = (wheel_at(way[i], *w), wheel_at(way[i + 1], *w));
                            let turn = (q[1] - p[1]).atan2(q[0] - p[0]);
                            let (is, right) = (edges(s, p, turn), edges(&true_to, p, turn));
                            let off = [0, 1].map(|k| is[k] - right[k]);
                            // Within 12 cm along the way, and altogether.
                            for (h, k) in had.iter().flat_map(|h| [(h, 0), (h, 1)]) {
                                assert!((off[k] - h[k]).abs() < 0.0105, "{what}, {radius} m, {n}: {off:?} after {h:?} at {i} cm");
                            }
                            assert!(off.iter().all(|v| v.abs() < 0.018), "{what}, {radius} m, {n}: {off:?} at {i} cm");
                            had.push_front(off);
                            had.truncate(3);
                        }
                    }
                };
                look(&live, "live");
                look(&anew, "anew");
                // Each second piece of the live one anew.
                let (mut half, mut store) = (live, Store::default());
                kept.iter().for_each(|l| store.add(*l));
                let across = half.piece().1;
                half.dues.iter_mut().enumerate().for_each(|(i, d)| *d = if (i % across + i / across) % 2 == 0 { 0 } else { u64::MAX });
                (0..parts(0.0).pow(2)).for_each(|_| {
                    half.due = 0;
                    half.refresh(|from, span| store.around(from, span));
                });
                look(&half, "both");
            }
        }
    }

    /// Of a car on a road in the country and in town no more lines are kept than its way has bends for, and on a straight
    /// one its rear wheels keep none.
    #[test]
    fn no_more_lines_are_kept_than_are_seen() {
        let curves = [1.0f32, -0.6, 0.0, -1.0, 0.3, 0.0];
        // (So fast that the front ones' lines are not old yet: see LATER.)
        for (of, speed, most) in [
            ((0..12).map(|i| (25.0, if i % 2 == 0 { 4.0e-4 } else { -4.0e-4 })).collect::<Vec<_>>(), 20.0, 560),
            ((0..6).map(|i| (50.0, curves[i] / 110.0)).collect(), 20.0, 1250),
            ((0..3).flat_map(|i| [(75.0, 0.0), (13.0, if i == 2 { -1.0 } else { 1.0 } / 9.0), (3.0, 0.0)]).collect(), 13.0, 1700),
        ] {
            let way = path(&of, 0.7);
            let (_, kept) = follows(&way, &CAR, speed, 60.0);
            let per_km = kept.len() * 100_000 / way.len();
            assert!((most * 7 / 10..most).contains(&per_km), "{per_km} lines per km, not {most}");
        }
    }

    /// A car drives along a way, and frames take the pictures made meanwhile: a frame's world is moved on, `moved` of its
    /// time later it is closed, and 6 ms after that its snow is recorded, with the newest picture that was made `late` s
    /// before. `see` gets each with the picture it has and where the car is in it (cm of its way).
    fn frames_of(way: &Path, speed: f32, fps: f32, late: f32, moved: f32, mut see: impl FnMut(&Sheet, usize)) {
        let (mut t, start) = (followed(&CAR, 256), Instant::now());
        let mut ends = Ends { wheel: 0, closed: [None; 2], late: [0.0; 2], known: 0 };
        // (Of a picture only what the pass sees of it.)
        let mut made: VecDeque<(f32, Vec<u16>, Option<(usize, Goes)>)> = VecDeque::new();
        let mut shown = Sheet::new([0.0; 2], 256, 0.0, 600_000, 1000);
        let place = |n: usize| (n as f32 / fps * speed * 100.0) as usize;
        let (mut ms, mut drawn) = (0, 0);
        while let Some(at) = way.get(place((ms as f32 / 1000.0 * fps) as usize)) {
            while (drawn as f32 + moved) / fps + 0.006 <= ms as f32 / 1000.0 {
                let (n, recorded) = (drawn, (drawn as f32 + moved) / fps + 0.006);
                drawn += 1;
                let Some(at) = way.get(place(n)) else { break };
                ends.closed[n % 2] = (0..4).find(|i| wheel(*i) == ends.wheel).map(|i| wheel_at(*at, CAR[i]));
                let Some((_, fine, wheel)) = made.iter().rev().find(|m| m.0 + late + 0.001 <= recorded) else { continue };
                wheel.iter().for_each(|(w, g)| ends.seen(*w, g, n % 2));
                shown.fine.copy_from_slice(fine);
                see(&shown, place(n));
            }
            looks(&mut t, &CAR, *at, start, ms);
            let (known, wheel) = ends.of(&t.wheels, [0.0; 2]);
            let s = t.sheet.as_mut().unwrap();
            let (was, _) = draw_on(s, &t.had, &t.wheels, known.ok_or(late));
            made.push_back((ms as f32 / 1000.0, s.fine.clone(), wheel));
            made.truncate(12);
            if made.len() == 12 {
                made.pop_front();
            }
            s.undo(was);
            ms += 14;
        }
    }

    /// A car turns with its speed changing all at once, its rear wheels spinning now and then, and frames of uneven length are
    /// recorded only after the game moved its world on for the next one. `see` gets each frame's picture and where the car is
    /// in it (cm of its way).
    fn uneven_frames(way: &Path, moved: f32, waits: bool, mut see: impl FnMut(&Sheet, usize)) {
        let (mut t, start) = (followed(&CAR, 512), Instant::now());
        let mut ends = Ends { wheel: 0, closed: [None; 2], late: [0.0; 2], known: 0 };
        let mut queue: Queue<(Vec<u16>, Option<(usize, Goes)>)> = Queue::new();
        let mut shown = (Sheet::new([0.0; 2], 512, 0.0, 600_000, 1000), None);
        // When each frame's world is moved on (ms), and where it is then.
        let (mut moves, mut on) = (vec![(0u64, 0usize)], 0.0f32);
        while let Some(&(at, _)) = moves.last().filter(|m| m.1 < way.len()) {
            let (n, long) = (moves.len(), [25, 48, 33, 55, 22, 40][moves.len() % 6]);
            on += [5.0, 13.0, 6.0, 16.0, 4.0][n / 9 % 5] * long as f32 * 0.1;
            moves.push((at + long, on as usize));
        }
        let (mut now, mut next) = (0, 0);
        for ms in 0..moves[moves.len() - 2].0 {
            let at = |ms: u64| start + Duration::from_millis(ms);
            if now + 1 < moves.len() && moves[now + 1].0 == ms {
                now += 1;
            }
            let place = way[moves[now].1];
            if ms == moves[now].0 + ((moves[now + 1].0 - moves[now].0) as f32 * moved) as u64 {
                queue.closed[now % 2] = Some(at(ms));
                ends.closed[now % 2] = (0..4).find(|i| wheel(*i) == ends.wheel).map(|i| wheel_at(place, CAR[i]));
            }
            if now > 0 && ms == moves[now].0 + 4 {
                let frame = now - 1;
                if let Some((fine, wheel)) = queue.take(Some(frame % 2).filter(|_| waits)) {
                    shown.0.fine = fine;
                    shown.1 = wheel;
                }
                shown.1.iter().for_each(|(w, g)| ends.seen(*w, g, frame % 2));
                see(&shown.0, moves[frame].1);
            }
            if ms == next {
                next += [14, 15, 14, 18, 14][ms as usize % 5];
                looks(&mut t, &CAR, place, start, ms);
                let spins = now / 9 % 5 % 2 == 1;
                t.wheels.values_mut().filter(|w| w.is_behind()).for_each(|w| w.deep = if spins { DIGS } else { 0.0 });
                let (known, wheel) = ends.of(&t.wheels, [0.0; 2]);
                let s = t.sheet.as_mut().unwrap();
                let (was, _) = draw_on(s, &t.had, &t.wheels, known.ok_or(0.02));
                queue.add(at(ms), (s.fine.clone(), wheel));
                s.undo(was);
            }
        }
    }

    /// How far the farthest point that is pressed or dug out lies from where a wheel has been by then (m), if it is not below
    /// the car, and how far ahead of the car's rear axle and to the left that is.
    fn farthest(s: &Sheet, way: &Path, on: usize) -> (f32, [f32; 2]) {
        let (p, turn) = way[on];
        let ((sin, cos), mut most) = (turn.sin_cos(), (0.0f32, [0.0; 2]));
        for (x, y) in (-10..60).flat_map(|x| (-25..=25).map(move |y| (x as f32 * 0.1, y as f32 * 0.1))) {
            let q = [p[0] + cos * x - sin * y, p[1] + sin * x + cos * y];
            if (0.0..2.7).contains(&x) && y.abs() < 1.05 || q.iter().any(|v| v.abs() > 12.0) || down(s, q) < 0.5 && left_at(s, q) > 0.5 {
                continue;
            }
            let been = || (0..=on).rev().step_by(4).flat_map(|i| CAR.map(|w| wheel_at(way[i], w)));
            let is = been().map(|b| (b[0] - q[0]).hypot(b[1] - q[1])).fold(f32::MAX, f32::min);
            if is > most.0 {
                most = (is, [x, y]);
            }
        }
        most
    }

    /// In no frame a track is seen beyond the tyre that leaves it, however unevenly the frames come and the car goes.
    #[test]
    fn no_track_is_seen_before_its_tyre() {
        for bend in [1.0 / 7.0, -1.0 / 7.0] {
            let way = path(&[(5.0, 0.0), (32.0, bend)], 0.4);
            for moved in [0.2, 0.7] {
                let (mut seen, mut most) = (0, 0.0f32);
                uneven_frames(&way, moved, true, |s, on| {
                    seen += 1;
                    let (is, there) = farthest(s, &way, on);
                    assert!(is < HALF + 0.2, "{is} m from any wheel, {there:?}, at {on} cm, {bend}, {moved}");
                    most = most.max(is);
                });
                assert!(seen > 60 && most > HALF * 0.5, "{seen} {most}");
                // It would be with each picture as soon as it is made.
                let mut most = 0.0f32;
                uneven_frames(&way, moved, false, |s, on| most = most.max(farthest(s, &way, on).0));
                assert!(most > HALF + 0.3, "{most}");
            }
        }
    }

    /// Frames that show a wheel where it was before the picture was made, over and over, leave both times finite, and a
    /// time that is no number draws nothing.
    #[test]
    fn how_late_frames_are_stays_in_bounds() {
        let g = Goes { at: [0.0; 2], speed: 10.0, turn: 0.0, bend: 0.0, ago: 0.0 };
        let mut e = Ends { wheel: 7, closed: [None; 2], late: [0.0; 2], known: 0 };
        for n in 0..5000 {
            let late = if n == 0 { 0.1 } else { [-0.05, -0.03, -0.06, 0.01][n % 4] };
            e.closed[0] = Some([late * 10.0, 0.0]);
            e.seen(7, &g, 0);
            assert!(e.late.iter().all(|l| (-0.1..0.25).contains(l)) && e.late[0] <= late + 1.0e-6, "{n}: {:?}", e.late);
        }
        assert!(e.late[1] < 0.03, "{:?}", e.late);
        let w = Wheel::new([0.0; 2], 0, 1000, HALF);
        assert!([f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, 9.0].iter().all(|by| w.ahead(&g, *by).is_empty()) && !w.ahead(&g, 0.5).is_empty());
    }

    /// A frame takes the newest picture made before it was closed, no picture twice, and few wait.
    #[test]
    fn pictures_wait_for_their_frame() {
        let (start, mut q) = (Instant::now(), Queue::new());
        let at = |ms: u64| start + Duration::from_millis(ms);
        q.add(at(0), 0);
        q.add(at(5), 1); // nothing is known of frames
        assert_eq!((q.take(Some(0)), q.take(Some(0)), std::mem::take(&mut q.skipped)), (Some(1), None, vec![0]));
        q.add(at(10), 2);
        q.closed[0] = Some(at(12));
        [(14, 3), (20, 4)].iter().for_each(|(t, n)| q.add(at(*t), *n));
        assert_eq!((q.take(Some(0)), std::mem::take(&mut q.skipped)), (Some(2), vec![3]));
        q.closed[1] = Some(at(22));
        q.add(at(24), 5);
        assert_eq!((q.take(Some(0)), q.take(Some(1)), q.take(None)), (None, Some(4), Some(5)));
        for n in 0..100u64 {
            q.closed[n as usize % 2] = Some(at(100 + n * 30));
            [5, 19].iter().for_each(|t| q.add(at(100 + n * 30 + t), 6));
            assert!(q.next.len() <= 3, "{}", q.next.len());
        }
        q.drop_all();
        assert!(q.next.is_empty() && q.skipped.len() == 200);
    }

    /// Where a car stopped its track is as wide up to its tyres as farther back.
    #[test]
    fn a_track_is_as_wide_where_a_car_stopped() {
        let way = path(&[(9.0, 0.0), (12.0, 1.0 / 15.0)], 0.4);
        for (speed, last) in [(8.0, 1503), (3.0, 1511), (0.7, 1522)] {
            // It rolls for 1.5 s. (Its first looks may come some cm later than its way begins, so no front wheel's track is
            // to begin where a rear wheel stops.)
            let (mut t, start, first) = (followed(&CAR, 256), Instant::now(), last - (speed * 150.0) as usize);
            let right = as_it_went(&way[first..last + 40].to_vec(), &CAR);
            for n in 0..200u64 {
                let on = first + ((n * 14 * 60 / 1000) as f32 / 60.0 * speed * 100.0) as usize;
                looks(&mut t, &CAR, way[on.min(last)], start, n * 14);
            }
            let s = t.sheet.as_mut().unwrap();
            assert!(!draw_on(s, &t.had, &t.wheels, Ok([0.0; 2])).1, "it rolls");
            for w in CAR {
                for i in (last - 50..=last - 6).step_by(4) {
                    let (p, q) = (wheel_at(way[i], w), wheel_at(way[i + 1], w));
                    let turn = (q[1] - p[1]).atan2(q[0] - p[0]);
                    let (is, to) = (edges(s, p, turn), edges(&right, p, turn));
                    assert!((0..2).all(|k| (is[k] - to[k]).abs() < 0.0105), "{speed} m/s: {is:?}, not {to:?}, {} cm behind", last - i);
                }
            }
        }
    }

    /// At a rear tyre a track is as it is farther back: in each frame its edges go on to it, straight ahead and round a
    /// bend, at any speed and however long a layer takes to show a picture. And before it they go over into those of the front one's without a step.
    #[test]
    fn a_track_is_even_up_to_its_tyre() {
        for (of, over) in [(&[(9.0, 0.0), (12.0, 1.0 / 15.0), (3.0, 0.0)][..], false), (&[(7.0, 0.0), (9.0, 1.0 / 50.0), (9.0, -1.0 / 50.0)], true), (&[(26.0, 0.0)], true)] {
            let way = path(of, 0.4);
            let right = as_it_went(&way, &CAR);
            for (speed, fps) in [(8.0, 30.0), (14.0, 30.0), (14.0, 60.0), (24.0, 60.0)] {
                if of[1..].iter().any(|w| speed * speed * w.1.abs() > 14.0) {
                    continue;
                }
                for (late, moved) in [(0.03, 0.3), (0.03, 0.8), (0.0, 0.3), (0.0, 0.8)] {
                    let mut seen = 0;
                    frames_of(&way, speed, fps, late, moved, |s, on| {
                        // Once it knows how late frames are, and far enough from the picture's edge.
                        if !(700..way.len() - 480).contains(&on) || (on as f32) < speed * 45.0 {
                            return;
                        }
                        seen += 1;
                        for w in &CAR[2..] {
                            let look = |s: &Sheet, i: usize| {
                                let (p, q) = (wheel_at(way[i], *w), wheel_at(way[i + 1], *w));
                                edges(s, p, (q[1] - p[1]).atan2(q[0] - p[0]))
                            };
                            let what = format!("{speed} m/s, {fps} fps, {late} s late, {moved}, at {on} cm");
                            // As near as it is seen from behind, where the tyre touches the ground.
                            for i in (on - 60..=on - 6).step_by(6) {
                                let (is, to) = (look(s, i), look(&right, i));
                                assert!((0..2).all(|k| (is[k] - to[k]).abs() < 0.0105), "{what}: {is:?}, not {to:?}, {} cm behind", on - i);
                            }
                            let all: Vec<[f32; 2]> = if over { (on - 60..on + 160).step_by(12).map(|i| look(s, i)).collect() } else { Vec::new() };
                            for (n, two) in all.windows(2).enumerate() {
                                // (Before it one goes over to 7 cm beside within GOES_OVER.)
                                assert!((0..2).all(|k| (two[1][k] - two[0][k]).abs() < if n < 5 { 0.02 } else { 0.03 }), "{what}: {two:?} at {} cm", n as i32 * 12 - 60);
                            }
                        }
                    });
                    assert!(seen > 5, "{seen}");
                }
            }
        }
    }

    /// Where a car turns back some cm beside an older track there is no step in its edge, nor where one stands in it.
    #[test]
    fn a_track_goes_over_into_an_older_one() {
        let along = |off: f32| path(&[(24.0, 0.0)], 0.35).iter().map(|(p, t)| ([p[0] - t.sin() * off, p[1] + t.cos() * off], *t)).collect::<Path>();
        for off in [0.03, -0.05, 0.08, 0.3] {
            let (old, way) = (along(0.0), along(off));
            let mut t = followed(&CAR, 256);
            t.sheet.as_mut().unwrap().draw_all(as_lines(&old, &CAR).into_iter(), &[]);
            let start = Instant::now();
            // To the middle, where it stands for a while, and back.
            let mut kept = as_lines(&old, &CAR);
            for (ms, i) in (0..1200).step_by(8).chain(std::iter::repeat_n(1200, 60)).chain((400..1200).step_by(8).rev()).enumerate() {
                kept.extend(looks(&mut t, &CAR, way[i], start, ms as u64 * 14));
                let stands = (150..210).contains(&ms);
                if !stands && ms != 300 || ms % 50 != 0 {
                    continue;
                }
                let s = t.sheet.as_mut().unwrap();
                let (was, rolls) = draw_on(s, &t.had, &t.wheels, Err(0.0));
                kept.extend(t.wheels.values().filter_map(Wheel::rest));
                let anew = pressed_by(kept.iter().copied());
                for (s, what) in [(&*s, "live"), (&anew, "anew")] {
                    // (While it stands only the live one has it go over.)
                    if stands && what == "anew" {
                        continue;
                    }
                    // (The first wheels' own goes over only once they stand: as they roll their tyres hide where it ends.)
                    for w in CAR.into_iter().filter(|w| !(stands && rolls && w[0] > 0.0)) {
                        // From well before where its wheels turned back to well after that.
                        let all: Vec<[f32; 2]> = (1050..1360).step_by(12).map(|i| edges(s, wheel_at(old[i], w), old[i].1)).collect();
                        let most = all.windows(2).flat_map(|two| [0, 1].map(|k| (two[1][k] - two[0][k]).abs())).fold(0.0, f32::max);
                        // Farther beside it is a track of its own, and ends as such (the rear one in that of the front one).
                        assert!(if off < 0.13 || w[0] == 0.0 { most < 0.02 } else { most > 0.05 }, "{off} beside, {what} after {ms}: {most}");
                    }
                }
                assert!(ms < 160 || rolls != stands, "{ms}");
                s.undo(was);
            }
        }
    }

    /// The deepest any wheel's track is about a place (of 255), across a way that goes along `turn`.
    fn deepest_at(s: &Sheet, p: [f32; 2], turn: f32, by: f32) -> u8 {
        let (sin, cos) = turn.sin_cos();
        let n = (by / 0.04) as i32;
        (-n..=n).map(|i| i as f32 * 0.04).map(|off| {
            let q = [p[0] - sin * off, p[1] + cos * off];
            let (x, y) = (((q[0] - s.from[0]) / STEP) as usize, ((s.from[1] + s.span() - q[1]) / STEP) as usize);
            255 - s.press[y * s.side + x]
        }).max().unwrap()
    }

    /// Nothing of a track is to be seen that is no deeper than this ([`SEEN`]).
    const UNSEEN: u8 = 86;

    /// Where a track is all at once this much deeper, or no more there, from one of these places along it to the next.
    fn steps(deep: &[u8]) -> Vec<(usize, [u8; 2])> {
        let seen = deep.windows(2).enumerate().map(|(i, w)| (i, [w[0].max(UNSEEN), w[1].max(UNSEEN)]));
        seen.filter(|(_, [a, b])| a.abs_diff(*b) >= 25).collect()
    }

    /// Its wheels say that it goes so fast (m/s), and which vehicle it is.
    fn says(speed: f32, id: u32) {
        use crate::snow::native::there;
        const STATES: usize = 0x6200_0000;
        const ENTITY: usize = 0x6300_0000;
        for i in 0..4 {
            there(wheel(i) + WHEEL_TURNS, STATES + i * 0x100);
            there(STATES + i * 0x100 + 0x50, [speed, 0.0]);
        }
        there(SET + 8, ENTITY);
        there(ENTITY + 0x9C, id);
    }

    /// By then the clock has run for longer than anything stays.
    const SINCE: u64 = 2_000_000;

    /// A car that was looked at now and then, `every` ms, from its first place to its last, and is no more there then:
    /// what is kept of it. `at`: where the middle of its axle at the back is and which way it faces, by the time (s).
    fn seen_now_and_then(at: impl Fn(f32) -> ([f32; 2], f32), long: f32, every: u64, worn: u64) -> Store {
        let mut t = followed(&CAR, NEAR_SIDE);
        let b = Bubble { worn, ..bubble([0.0; 2], 0.0, 15_000, FOR_GOOD) };
        (t.bubble, t.with_marks, t.with_cars) = (b, false, false);
        STAY_NOW.iter().for_each(|s| s.store(15_000, Ordering::Relaxed));
        worn::WORN_NOW.store(worn, Ordering::Relaxed);
        let (start, mut store) = (Instant::now(), Store::default());
        store.hold(b, SINCE);
        let end = (long * 1000.0) as u64;
        for ms in (0..end + 2500).step_by(20) {
            if ms > end {
                (t.sets, t.near) = (Vec::new(), Vec::new());
            }
            // The game moves it on only so often.
            let when = (ms.min(end) / every * every) as f32 / 1000.0;
            let (its, next) = (at(when), at(when + 0.01));
            says((next.0[0] - its.0[0]).hypot(next.0[1] - its.0[1]) * 100.0, 7);
            looks(&mut t, &CAR, its, start, SINCE - 1000 + ms).into_iter().for_each(|l| store.add(l));
            t.lost.drain(..).for_each(|(p, over)| _ = store.ends(p, over, SINCE + ms));
        }
        worn::WORN_NOW.store(0, Ordering::Relaxed);
        store
    }

    fn picture_of(store: &Store, now: u64) -> Sheet {
        let mut s = Some(Sheet { never_bare: true, ..Sheet::new([900.0; 2], NEAR_SIDE, 0.0, 15_000, now) });
        Sheet::lay(&mut s, [0.0; 2], NEAR_SIDE, 0.0, now, &store.around([-60.0; 2], 120.0));
        s.unwrap()
    }

    /// Where the game puts a car on the road and where it takes it away its track comes and goes over some metres, and
    /// in between it is whole; with old tracks and without them.
    #[test]
    fn a_track_begins_and_ends_bit_by_bit() {
        for (worn, every) in [(0, 20), (600_000, 20), (600_000, 400), (600_000, 600)] {
            let store = seen_now_and_then(|t| ([-30.0 + t * 15.0, 1.0], 0.0), 3.65, every, worn);
            let s = picture_of(&store, SINCE + 3650 + 2500);
            let end = -30.0 + (3650 / every * every) as f32 * 0.015;
            for side in [0.8, -0.8] {
                let deep: Vec<u8> = (0..700).map(|i| deepest_at(&s, [-35.0 + i as f32 * 0.1, 1.0 + side], 0.0, 0.1)).collect();
                let on = |x: f32| deep[((x + 35.0) / 0.1).round() as usize];
                assert!(steps(&deep).is_empty(), "{worn} {every}: {:?}", steps(&deep));
                assert!(on(-30.3) <= UNSEEN + 12 && on(end + 3.0) <= UNSEEN + 12, "{worn} {every}: {} {}", on(-30.3), on(end + 3.0));
                assert!((-262..(end * 10.0) as i32 - 15).all(|x| on(x as f32 * 0.1) > 190), "{worn} {every}: {deep:?}");
                assert!((95..190).contains(&on(-28.0)), "{worn} {every}: {}", on(-28.0));
            }
        }
    }

    /// Far off the game may move cars on only each some frames. Whatever a car did in between, its track goes on as it drove,
    /// with no step to the side, as long as that is sure; and one that was put elsewhere leaves nothing on the way there.
    #[test]
    fn a_car_seldom_moved_leaves_a_whole_track() {
        // It changes its lane, 3 m over 40.
        let way = |t: f32| {
            let on = t * 20.0;
            let by = ((on - 20.0) / 40.0).clamp(0.0, 1.0);
            ([-45.0 + on, 3.0 * by * by * (3.0 - 2.0 * by) - 1.5], (3.0 / 40.0 * 6.0 * by * (1.0 - by)).atan())
        };
        for every in [20, 300, 600, 1400] {
            let store = seen_now_and_then(way, 4.3, every, 600_000);
            let s = picture_of(&store, SINCE + 4300 + 2500);
            for i in 0..190 {
                let (p, turn) = way(0.25 + i as f32 * 0.02);
                let p = wheel_at((p, turn), [0.0, 0.8, HALF]);
                let end = -45.0 + (4300 / every * every) as f32 * 0.02;
                if p[0] < end - 1.0 {
                    assert!(deepest_at(&s, p, turn, 0.2) > 170, "{every} {p:?}");
                }
            }
        }
        // Seen each 56 m nobody knows how it went.
        assert_eq!(seen_now_and_then(way, 5.8, 2800, 600_000).all(), 0);
        // The game puts it some metres aside and on: two tracks, each with its end.
        let store = seen_now_and_then(|t| if t < 1.5 { ([-30.0 + t * 10.0, 0.0], 0.0) } else { ([-28.0 + t * 10.0, 5.0], 0.0) }, 3.2, 20, 600_000);
        let s = picture_of(&store, SINCE + 3200 + 2500);
        assert!((0..100).all(|i| deepest_at(&s, [-20.0 + i as f32 * 0.1, 2.9], 0.0, 0.6) == 0));
        let rows = |y: f32| (0..500).map(|i| deepest_at(&s, [-34.0 + i as f32 * 0.1, y], 0.0, 0.1)).collect::<Vec<_>>();
        for y in [0.8, 5.8] {
            assert!(steps(&rows(y)).is_empty() && rows(y).iter().any(|d| *d > 200), "{y}: {:?}", steps(&rows(y)));
        }
    }

    /// What others left goes on as an old track where the time of a new one is over, and that for long, or till it
    /// snows for so long. Along a pass that comes through the edge of the bubble that has no step.
    #[test]
    fn others_tracks_grow_old() {
        // It goes by some way off, and through the bubble.
        let b = |snowing: bool| Bubble { worn: if snowing { 15_000 } else { 600_000 }, ..bubble([0.0, 20.0], 22.0, 15_000, FOR_GOOD) };
        let mut store = seen_now_and_then(|t| ([-50.0 + t * 15.0, 1.0], 0.0), 6.6, 20, 600_000);
        let his = Line { a: [-20.0, -9.0], b: [-17.0, -9.0], at: SINCE, half: HALF, z: [0; 2], whose: Player, pressed: false, pass: 1, tread: [0; 2] };
        store.add(his);
        let along = |s: &Sheet| (0..800).map(|i| deepest_at(s, [-40.0 + i as f32 * 0.1, 1.8], 0.0, 0.1)).collect::<Vec<_>>();
        let mut told = Vec::new();
        goes_about(&mut store, (NEAR_SIDE, 0.0), SINCE + 7000..SINCE + 700_000, |_| b(false), |_, s| {
            s.never_bare = true;
            if s.now % 20_000 == 0 {
                told.push((s.now - SINCE, along(s), left(s, [-18.0, -9.0]).1));
            }
        });
        for (now, deep, his) in &told {
            assert!(steps(deep).is_empty(), "{now}: {:?}", steps(deep));
            assert!((380..420).all(|i| deep[i] > 230), "in the bubble all is as it was: {now}");
            // (Beside the bubble a track goes over some metres from the one to the other.)
            let (off, most) = (deep[..50].iter().chain(&deep[750..]).copied().max().unwrap(), deep[..50].iter().copied().min().unwrap());
            assert!(*now < 25_000 || (110..190).contains(&off) && most > 110 || *now > 300_000, "{now}: {most} {off}");
            assert!(*now < 640_000 || off <= UNSEEN, "{now}: {off}");
            assert!(*now < 20_000 || *his == 0.0, "his go as they did: {his}");
        }
        // Snow falls on another one.
        let mut store = seen_now_and_then(|t| ([-50.0 + t * 15.0, 1.0], 0.0), 6.6, 20, 600_000);
        goes_about(&mut store, (NEAR_SIDE, 0.0), SINCE + 7000..SINCE + 80_000, |t| b(t > (SINCE + 40_000) as f32 / 1000.0), |_, s| {
            let now = s.now - SINCE;
            let deep = along(s)[..50].iter().copied().max().unwrap();
            assert!(!(30_000..40_000).contains(&now) || deep > 110);
            assert!(now < 60_000 || deep == 0, "{now}: {deep}");
        });
    }

    /// What cars leave becomes part of the ground: on a road where they go for an hour there is no more of it than after some
    /// minutes, and few lines. Of too much, the ground farthest off goes.
    #[test]
    fn old_tracks_are_no_more_than_the_roads_have_room_for() {
        let b = Bubble { worn: 600_000, ..bubble([0.0, 900.0], 50.0, 15_000, FOR_GOOD) };
        let (mut store, mut most, mut now) = (Store::default(), Vec::new(), 1000);
        store.hold(b, now);
        for car in 0..1800u32 {
            // One every 2 s, each a little beside the others.
            let off = (grain_at(i64::from(car) * 7, 3) - 0.5) * 0.7;
            for side in [0.8, -0.8] {
                for i in 0..25 {
                    let x = i as f32 * 4.0 + (car % 9) as f32 * 0.4;
                    let y = |x: f32| off + side + (x * 0.05 + car as f32).sin() * 0.08;
                    store.add(Line { a: [x, y(x)], b: [x + 4.0, y(x + 4.0)], at: now, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: Way::new(car).pass(), tread: [0; 2] });
                }
            }
            now += 2000;
            if car % 3 == 0 {
                (store.hold(b, now), store.settle(now, usize::MAX), store.prune(now, b.out)).0;
                assert_eq!(store.all(), store.squares.values().map(Vec::len).sum::<usize>());
            }
            if car % 300 == 299 {
                most.push((store.all(), store.layer.bytes / 1024));
            }
        }
        println!("lines on 100 m of a lane, and KB of ground, after each 10 minutes, a car each 2 s: {most:?}");
        assert!(most.iter().all(|(lines, _)| *lines <= 600) && most[5].1 < most[1].1 * 6 / 5 && most[5].1 < 400, "{most:?}");
        // Snow all over with tracks for 2.6 km, 130 m wide: that is too much.
        let mut store = Store::default();
        store.hold(b, 1000);
        for i in 0..130_000 {
            let p = [(i % 650) as f32 * 4.0, (i / 650) as f32 * 0.65];
            store.layer.draw(&Line { a: p, b: [p[0] + 4.0, p[1]], at: 1000, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: 1, tread: [0; 2] }, [0.1; 2], &b, 1000);
        }
        let t = Instant::now();
        store.prune(10_000, b.out);
        println!("{} MB of it are kept, {} us", store.layer.bytes >> 20, t.elapsed().as_micros());
        assert!((50 << 20..=64 << 20).contains(&store.layer.bytes));
        let there = |x: f32| store.layer.around([x, 10.0], 20.0).len();
        assert!(there(0.0) > 5 && there(2500.0) == 0, "{} {}", there(0.0), there(2500.0));
    }

    #[test]
    #[ignore = "tells times"]
    fn time_of_the_old_tracks() {
        let b = Bubble { worn: 600_000, ..bubble([300.0, 300.0], 100.0, 15_000, FOR_GOOD) };
        for many in [0, 20_000, 100_000] {
            let mut store = Store::default();
            store.hold(b, 1000);
            for i in 0..many {
                // Eight lanes 600 m long, one car after the other.
                let (wheel, along, car) = (i % 16, i / 16 % 150, i / 2400);
                let off = (grain_at(i64::from(car) * 7, 3) - 0.5) * 0.7;
                let p = [along as f32 * 4.0, (wheel / 2) as f32 * 75.0 + (wheel % 2) as f32 * 1.6 + off];
                store.add(Line { a: p, b: [p[0] + 4.0, p[1]], at: 1000, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: Way::new(car as u32).pass(), tread: [0; 2] });
            }
            store.take_fresh();
            let time = |of: &mut dyn FnMut()| { let t = Instant::now(); of(); t.elapsed().as_micros() };
            let tells = |store: &mut Store, what: &str| {
                let prune = time(&mut || store.prune(12_000, b.out));
                let hold = time(&mut || store.hold(b, 12_500));
                let part = time(&mut || _ = store.around([285.0, 285.0], 30.0));
                let mut s = Some(Sheet::new([9000.0; 2], 4096, FADE, 15_000, 12_500));
                let lay = time(&mut || Sheet::lay(&mut s, [300.0; 2], 4096, FADE, 12_500, &store.around([60.0; 2], 480.0)));
                let mut near = Some(Sheet::new([9000.0; 2], NEAR_SIDE, 0.0, 15_000, 12_500));
                let small = time(&mut || Sheet::lay(&mut near, [300.0; 2], NEAR_SIDE, 0.0, 12_500, &store.around([240.0; 2], 120.0)));
                let mut s = s.unwrap();
                let round = time(&mut || (0..64).for_each(|i| { s.now = 13_000 + i * 40; s.due = 0; s.dues.fill(0); s.looks.fill(0); s.refresh(|from, span| store.around(from, span)); }));
                println!("{many} {what} ({} lines, {} KB of ground): a prune {prune} us, a hold {hold} us, what is on a part {part} us, large picture whole {lay} us, small one {small} us, all parts of the large one anew {round} us", store.all(), store.layer.bytes / 1024);
            };
            store.next_count = u64::MAX;
            tells(&mut store, "lines");
            let goes = time(&mut || while store.all() > 0 { store.next_count = 0; store.settle(12_500, usize::MAX); });
            println!("each {} ns to go over", goes * 1000 / many.max(1) as u128);
            store.prune(12_500, b.out);
            println!("{} KB for each km of a lane", store.layer.bytes * 10 / 48 / 1024);
            tells(&mut store, "in the ground");
        }
    }

    /// Far off the game does not always say what is under a wheel: a car that has no ground for a moment leaves one track all
    /// the same.
    #[test]
    fn a_car_without_ground_for_a_moment_leaves_one_track() {
        let mut t = followed(&CAR, NEAR_SIDE);
        (t.with_marks, t.with_cars) = (false, false);
        let (start, mut kept) = (Instant::now(), Vec::new());
        for ms in (0..4000u64).step_by(20) {
            for (i, w) in CAR.iter().enumerate() {
                let p = wheel_at(([-30.0 + ms as f32 * 0.015, 0.0], 0.0), *w);
                let touch = u32::from(ms % 600 < 300);
                says(15.0, 7);
                crate::snow::native::there(wheel(i) + 0xA0, Contact { touch, _other: [0; 3], at: [p[0], p[1], 0.0] });
            }
            super::super::REAL.set(Some(start + Duration::from_millis(ms)));
            kept.extend(t.follow(0x5000_0000, [0.0, 90.0, 5.0], SINCE + ms));
        }
        kept.extend(t.wheels.values().filter_map(Wheel::rest));
        let s = pressed_by(kept);
        let deep: Vec<u8> = (-250..200).map(|x| deepest_at(&s, [x as f32 * 0.1, 0.8], 0.0, 0.1)).collect();
        assert!(t.lost.is_empty() && deep.iter().all(|d| *d > 190), "{:?} {deep:?}", t.lost);
    }

    /// Cars that go through one after the other for so long (ms), one each 900 ms: along a road with two lanes each way
    /// (y = -5.25, -1.75, 1.75 and 5.25), some of them turn off it, and across it. Each goes a little beside the others and none
    /// quite straight. What is to be kept of them, in the order it is.
    fn traffic(from: u64, long: u64) -> Vec<Line> {
        use std::f32::consts::{FRAC_PI_2, PI};
        let (mut seed, mut all) = (7u32, Vec::new());
        let mut chance = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1 << 24) as f32
        };
        for n in 0..long / 900 {
            let beside = (0..4).map(|_| chance() - 0.5).sum::<f32>() * 0.35;
            let (sways, by, at) = (0.05 + chance() * 0.12, 8.0 + chance() * 7.0, chance() * 6.28);
            let speed = 9.0 + chance() * 6.0;
            let off = |on: f32| beside + sways * (on / by + at).sin();
            let turned = |on: f32| (sways / by * (on / by + at).cos()).atan();
            let when = from + n * 900;
            let lines = match n % 8 {
                // Along the road, to the east on the one side of it and back on the other.
                lane @ (0 | 1 | 4 | 5) => drive(move |s| ([s - 66.0, [-5.25, -1.75][lane as usize % 4] + off(s)], turned(s)), 130.0, speed, when, Others, Stays::from(15_000)),
                lane @ (2 | 6 | 7) => drive(move |s| ([66.0 - s, [5.25, 1.75][usize::from(lane == 7)] - off(s)], PI + turned(s)), 130.0, speed, when, Others, Stays::from(15_000)),
                // Across it, and round the corner.
                _ if n % 16 == 3 => drive(move |s| ([21.75 - off(s), s - 66.0], FRAC_PI_2 + turned(s)), 130.0, speed, when, Others, Stays::from(15_000)),
                _ => drive(move |s| {
                    let (r, on) = (7.0, (s - 77.0).clamp(0.0, 7.0 * FRAC_PI_2));
                    let turn = on / r;
                    let rest = (s - 77.0 - 7.0 * FRAC_PI_2).max(0.0);
                    let p = [s.min(77.0) - 66.0 + r * turn.sin(), -5.25 - r * (1.0 - turn.cos()) - rest];
                    ([p[0] + turn.sin() * beside, p[1] + turn.cos() * beside], -turn)
                }, 120.0, 7.0, when, Others, Stays::from(15_000)),
            };
            all.extend(lines[1].iter().copied());
        }
        all.sort_by_key(|l| l.at);
        all
    }

    /// Whether a new line is kept, as [`Tracks::tick`] has it.
    fn is_kept(store: &mut Store, s: &Sheet, l: &Line) -> bool {
        store.keeps(l, l.is_little(s.took) && store.bubble.stays.of(l.whose) == FOR_GOOD)
    }

    /// That traffic goes by for so long (ms), seen from a place that `he` says by the time (ms) with the bubble there, and then
    /// nobody for as long as the second: what is kept of it. `see`: each 5 s.
    fn under_traffic([long, after]: [u64; 2], he: impl Fn(u64) -> Bubble, mut see: impl FnMut(&mut Store, u64)) -> Store {
        let (mut store, mut lines) = (Store::default(), traffic(SINCE, long).into_iter().peekable());
        let mut s = Sheet::new([0.0; 2], NEAR_SIDE, 0.0, 15_000, SINCE);
        worn::WORN_NOW.store(600_000, Ordering::Relaxed);
        STAY_NOW.iter().for_each(|s| s.store(15_000, Ordering::Relaxed));
        store.hold(he(0), SINCE);
        for ms in (0..=long + after).step_by(100) {
            let (b, now) = (he(ms), SINCE + ms);
            s.now = now;
            s.hold(b);
            while let Some(l) = lines.next_if(|l| l.at <= now) {
                s.draw(&l);
                if is_kept(&mut store, &s, &l) {
                    store.add(l);
                }
            }
            if now % HOLDS == 0 {
                store.hold(b, now);
                store.settle(now, 300);
            }
            if now % 5000 == 0 {
                store.prune(now, b.out);
                store.take_fresh();
                see(&mut store, now);
            }
        }
        worn::WORN_NOW.store(0, Ordering::Relaxed);
        store
    }

    /// The bubble, no farther than the first of these from (0, -8), and as he walks off from there after so long (ms).
    fn walks(far: f32, after: u64) -> impl Fn(u64) -> Bubble {
        move |ms| Bubble { worn: 600_000, ..bubble([0.0, -8.0 - ms.saturating_sub(after) as f32 * 0.0015], far, 15_000, FOR_GOOD) }
    }

    /// Where any row along the road is all at once deeper or not as deep, from 0.1 m to the next: how many places, up to where
    /// some turn off. (A line is up to 8 mm beside its wheel's way, and that of a rear one is left out up to 1 cm beside the front
    /// one's: a side that moves by less than 3 cm is no cut.)
    fn cuts(s: &Sheet) -> usize {
        let row = |y: f32| (0..580).map(|i| deepest_at(s, [-50.0 + i as f32 * 0.1, y], 0.0, 0.03)).collect::<Vec<_>>();
        (0..140).map(|i| steps(&row(-7.0 + i as f32 * 0.1)).iter().filter(|(_, [a, b])| a.abs_diff(*b) >= 32).count()).sum()
    }

    /// Many cars went along a road, each a little beside the others: no piece of their tracks is missing and none lies alone,
    /// in the bubble and out of it, where its edge is and where it goes along, till nothing is left.
    #[test]
    fn lanes_have_no_cut_and_no_loose_piece() {
        for (name, far, walks_off) in [("in", 100.0, 1 << 40), ("out", 0.0, 0), ("edge", 30.0, 1 << 40), ("goes out", 30.0, 170_000)] {
            let (mut cut, mut deep) = (Vec::new(), Vec::new());
            under_traffic([150_000, 650_000], walks(far, walks_off), |store, now| {
                // (Once the last of them is gone: till then there are the ends of their tracks.)
                if now >= SINCE + 170_000 && (now - SINCE) % if now < SINCE + 260_000 { 10_000 } else { 60_000 } == 0 {
                    let s = picture_of(store, now);
                    cut.push(cuts(&s));
                    deep.push(deepest_at(&s, [-49.0, -1.0], 0.0, 0.4));
                }
            });
            // (Where a new track lies over an old one time begins to go by some seconds apart as the bubble's edge goes over it: for
            // so long there may be steps, 30 m from the camera and farther.)
            let most = |look: usize| if name == "goes out" && look == 1 { 100 } else { 0 };
            assert!(cut.iter().enumerate().all(|(look, n)| *n <= most(look)), "{name}: {cut:?}");
            assert!(deep[0] > 140 && if far == 100.0 { *deep.last().unwrap() == 255 } else { *deep.last().unwrap() <= UNSEEN }, "{name}: {deep:?}");
        }
    }

    /// Wherever a wheel pressed the snow it is pressed after hundreds of cars, too: in the bubble as far as it was, and out of it as
    /// an old track is, for as long as those stay. No piece of any track is missing.
    #[test]
    fn nothing_of_a_track_is_missing() {
        let all = pressed_by(traffic(SINCE, 300_000));
        for (far, left) in [(100.0, 1.0), (0.0, 0.6)] {
            let mut missing = Vec::new();
            under_traffic([300_000, 20_000], walks(far, 1 << 40), |store, now| {
                if now == SINCE + 320_000 {
                    let is = picture_of(store, now);
                    let off = |i: usize| (255.0 - f32::from(all.press[i])) * left - (255.0 - f32::from(is.press[i]));
                    missing = (0..is.press.len()).filter(|i| off(*i) > 8.0).map(|i| ((i % NEAR_SIDE) as f32 * STEP - 60.0, 60.0 - (i / NEAR_SIDE) as f32 * STEP, off(i) as i32)).collect();
                }
            });
            let pressed = all.press.iter().filter(|p| **p < 128).count();
            assert!(missing.is_empty(), "{far}: less at {} points of {pressed}, {:?}", missing.len(), &missing[..missing.len().min(12)]);
        }
    }

    /// Lines look the same as part of the ground, in both pictures, whatever is there already and however old they are.
    #[test]
    fn what_becomes_part_of_the_ground_looks_as_it_did() {
        let far_of = |store: &Store, now: u64| {
            let mut s = Some(Sheet::new([9000.0; 2], 2048, FADE, 15_000, now));
            Sheet::lay(&mut s, [0.0; 2], 2048, FADE, now, &store.around([-120.0; 2], 240.0));
            s.unwrap()
        };
        for (never_bare, far) in [(true, 100.0), (true, 30.0), (true, 0.0), (false, 100.0), (false, 0.0)] {
            NEVER_BARE.store(never_bare, Ordering::Relaxed);
            let mut looked = 0;
            under_traffic([60_000, 30_000], walks(far, 1 << 40), |store, now| {
                // At first none goes over.
                if now < SINCE + 90_000 {
                    store.next_count = u64::MAX;
                    return;
                }
                let (was, was_far, lines) = (picture_of(store, now), far_of(store, now), store.all());
                for _ in 0..40 {
                    store.next_count = 0;
                    store.settle(now, usize::MAX);
                }
                let (is, is_far) = (picture_of(store, now), far_of(store, now));
                looked += usize::from(lines > store.all() + 200);
                let most = |a: &[u8], b: &[u8]| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
                let what = format!("{never_bare} {far} at {}: {lines} lines", now - SINCE);
                assert!(most(&was.press, &is.press) <= 4, "{what}: pressed {}", most(&was.press, &is.press));
                // (On a road all of it is there from half of it on.)
                let [a, b] = [&was, &is].map(|s| s.cover.iter().map(|c| (*c).min(150)).collect::<Vec<u8>>());
                assert!(most(&a, &b) <= 9, "{what}: cover {}", most(&a, &b));
                let others = was.height.iter().zip(&is.height).filter(|(a, b)| green(**a) != green(**b)).count();
                assert_eq!(others, 0, "{what}: heights");
                // As the large picture has it, in steps of its red.
                let reds = |s: &Sheet| (0..s.cover.len()).map(|i| red_of(afar(s.deep[i], s.first[i], s.cover[i], s.is_thin(i % s.side, i / s.side)).max(50)) as u8).collect::<Vec<_>>();
                let (a, b) = (reds(&was_far), reds(&is_far));
                let off: Vec<_> = a.iter().zip(&b).filter(|(a, b)| a.abs_diff(**b) > 2).collect();
                assert!(off.len() * 200 < a.iter().filter(|a| **a < 31).count(), "{what}: the large picture: {} {:?}", off.len(), &off[..off.len().min(12)]);
                // How the tyres lay is only told from another one where two are as deep.
                let (all, others) = was.tread.iter().zip(&is.tread).filter(|(a, _)| **a != SMOOTH).fold((0, 0), |(n, o), (a, b)| (n + 1, o + usize::from(*a as u16 != *b as u16)));
                assert!(others * 8 < all, "{what}: {others} of {all} points of tyres");
            });
            assert_eq!(looked, 1);
        }
        NEVER_BARE.store(false, Ordering::Relaxed);
    }

    /// In the bubble new tracks come to lie over old ones, some beside their middle. Once time goes by there again all of it is as
    /// deep as the lines would be: as deep as an old track is.
    #[test]
    fn a_new_track_over_an_old_one_becomes_as_old() {
        let line = |y: f32, n: u32, at: u64| (0..10).map(move |i| Line { a: [i as f32 * 4.0 - 20.0, y], b: [i as f32 * 4.0 - 16.0, y], at, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: Way::new(n).pass(), tread: [0, 7300] });
        for off in [0.0, 0.05, 0.1, 0.15, 0.2, 0.3] {
            // The one of them keeps its lines.
            let [is, lines] = [true, false].map(|goes| {
                let mut store = Store::default();
                let there = |far: f32| Bubble { worn: 600_000, ..bubble([0.0; 2], far, 15_000, FOR_GOOD) };
                let mut looks = Vec::new();
                store.hold(there(0.0), SINCE);
                line(1.0, 1, SINCE).for_each(|l| store.add(l));
                for ms in (500..=120_000).step_by(500) {
                    let now = SINCE + ms;
                    store.hold(there(if (30_000..60_000).contains(&ms) { 100.0 } else { 0.0 }), now);
                    if ms == 31_000 {
                        line(1.0 + off, 2, now).for_each(|l| store.add(l));
                    }
                    store.next_count = if goes { 0 } else { u64::MAX };
                    store.settle(now, usize::MAX);
                    if [40_000, 59_500, 90_000, 120_000].contains(&ms) {
                        looks.push(picture_of(&store, now).press);
                    }
                }
                assert_eq!(store.all() == 0, goes);
                looks
            });
            for (n, (is, lines)) in is.iter().zip(&lines).enumerate() {
                let most = is.iter().zip(lines).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
                assert!(most <= 9, "{off} beside, look {n}: {most}");
            }
        }
    }

    /// Roads over each other: as part of the ground, too, each block has what is on the one that is seen from where the
    /// camera is, whichever came first and however long ago.
    #[test]
    fn a_bridge_keeps_its_tracks_in_the_ground() {
        let b = Bubble { worn: 600_000, ..bubble([0.0; 2], 0.0, 15_000, FOR_GOOD) };
        // The way it goes (0: to the east, 1: to the north), and how high.
        let road = |way: usize, z: f32, n: u32| -> Vec<Line> {
            (0..10).map(|i| {
                let at = |i: usize| { let on = i as f32 * 4.0 - 20.0; if way == 0 { [on, 0.0] } else { [0.0, on] } };
                Line { a: at(i), b: at(i + 1), at: SINCE + u64::from(n) * 500, half: HALF, z: [high(z); 2], whose: Others, pressed: false, pass: Way::new(n).pass(), tread: [0, 7300] }
            }).collect()
        };
        for order in [[0, 1, 2], [2, 1, 0], [1, 2, 0]] {
            let mut store = Store::default();
            store.hold(b, SINCE);
            let roads = [(0, 1.0), (1, 6.5), (0, 12.0)];
            order.into_iter().enumerate().flat_map(|(n, i)| road(roads[i].0, roads[i].1, n as u32 + 1)).for_each(|l| store.add(l));
            // From above all of them, and from between.
            let look = |store: &mut Store| [u16::MAX, Level::of(8.0), Level::of(3.0)].map(|seen| {
                store.seen = seen;
                picture_of(store, SINCE + 6000)
            });
            let was = look(&mut store);
            while store.all() > 0 {
                store.next_count = 0;
                store.settle(SINCE + 6000, usize::MAX);
            }
            let is = look(&mut store);
            for (n, (was, is)) in was.iter().zip(&is).enumerate() {
                assert!(was.press.iter().zip(&is.press).all(|(a, b)| a.abs_diff(*b) <= 2) && was.height.iter().zip(&is.height).all(|(a, b)| green(*a) == green(*b)), "{order:?} {n}");
                let deep = [([10.0, 0.0], 0.0), ([0.0, 10.0], 1.57), ([10.0, 10.0], 0.0)].map(|(p, turn)| deepest_at(is, p, turn, 0.1));
                assert!(deep[0] > 190 && deep[1] > 190 && deep[2] == 0, "{deep:?}");
                // To the east goes the one on top, or the one at the bottom.
                assert_eq!(height_at(is, [10.0, 0.0]).map(|z| z.round()), Some([12.0, 1.0, 1.0][n]), "{order:?} {n}");
                assert_eq!(height_at(is, [0.0, 10.0]).map(|z| z.round()), Some(6.0), "{order:?} {n}");
            }
            // Of more than there is room for the first ones stay as they are.
            let had = store.layer.plots();
            road(0, 20.0, 5).into_iter().for_each(|l| store.add(l));
            while store.all() > 0 {
                store.next_count = 0;
                store.settle(SINCE + 6000, usize::MAX);
            }
            assert!(store.layer.plots() >= had);
            let [_, middle, low] = look(&mut store);
            assert!([&middle, &low].iter().all(|s| deepest_at(s, [10.0, 0.0], 0.0, 0.1) > 190), "{order:?}");
        }
    }

    /// Too many lines of the player's own on a square become part of the ground, the oldest first, and nothing of them goes.
    #[test]
    fn too_many_of_his_become_part_of_the_ground() {
        let b = Bubble { worn: 600_000, ..bubble([32.0; 2], 60.0, 15_000, FOR_GOOD) };
        let mut store = Store::default();
        store.hold(b, SINCE);
        for i in 0..MOST_IN + 300 {
            let p = [(i % 30) as f32 * 2.0 + 1.0, (i / 30) as f32 * 0.4 + 1.0];
            store.add(Line { a: p, b: [p[0] + 1.9, p[1]], at: SINCE, half: HALF, z: [0; 2], whose: Player, pressed: false, pass: Way::new(i as u32 / 30).pass(), tread: [0, 3000] });
        }
        let of = |store: &Store, now: u64| {
            let mut s = Some(Sheet::new([900.0; 2], NEAR_SIDE, 0.0, 15_000, now));
            Sheet::lay(&mut s, [32.0; 2], NEAR_SIDE, 0.0, now, &store.around([-28.0; 2], 120.0));
            s.unwrap()
        };
        let was = of(&store, SINCE + 500);
        for i in 1..=8 {
            store.hold(b, SINCE + i * HOLDS);
            store.settle(SINCE + i * HOLDS, 300);
            assert_eq!(store.all(), store.squares.values().map(Vec::len).sum::<usize>());
        }
        let is = of(&store, SINCE + 4500);
        assert!((MOST_IN - OLDEST..=MOST_IN).contains(&store.all()) && store.count[1] == store.all(), "{:?}", store.count);
        assert!(was.press.iter().zip(&is.press).all(|(a, b)| a.abs_diff(*b) <= 2));
    }

    /// Between where a vehicle was and where it is nothing is drawn if the game put it there: one that stood, one that drove, and
    /// another one in its place. Where it only moved it on late, its track goes on.
    #[test]
    fn nothing_is_drawn_where_no_wheel_rolled() {
        // How far it is put on and aside (m), how long it was not moved before that (ms), how fast its wheels say it went till then
        // and goes on from there (m/s), whether it is another one, and whether it drove there.
        let all = [(20.0, 0.0, 5000, [0.0, 0.0], false, false), (20.0, 0.0, 5000, [0.0, 12.0], false, false), (14.0, 0.0, 20, [12.0, 12.0], false, false), (7.0, 3.5, 500, [12.0, 12.0], false, false), (6.0, 0.0, 500, [12.0, 12.0], true, false), (6.0, 0.0, 500, [12.0, 12.0], false, true), (30.0, 0.0, 2500, [12.0, 12.0], false, false)];
        for (n, (on, aside, still, speeds, other, drove)) in all.into_iter().enumerate() {
            let mut t = followed(&CAR, NEAR_SIDE);
            let b = Bubble { worn: 600_000, ..bubble([0.0, -30.0], 100.0, 15_000, FOR_GOOD) };
            (t.bubble, t.with_marks, t.with_cars) = (b, false, false);
            STAY_NOW.iter().for_each(|s| s.store(15_000, Ordering::Relaxed));
            worn::WORN_NOW.store(600_000, Ordering::Relaxed);
            let (start, mut store) = (Instant::now(), Store::default());
            store.hold(b, SINCE);
            let from = -15.0;
            for ms in (0..4000 + still).step_by(20) {
                let at = if ms < 2000 { [from - (2000 - ms) as f32 * 0.001 * speeds[0], 0.0] } else if ms < 2000 + still { [from, 0.0] } else { [from + on + (ms - 2000 - still) as f32 * 0.001 * speeds[1], aside] };
                says(speeds[usize::from(ms >= 2000 + still)], if other && ms >= 2000 + still { 9 } else { 7 });
                for (i, w) in CAR.iter().enumerate() {
                    let p = wheel_at((at, 0.0), *w);
                    crate::snow::native::there(wheel(i) + 0xA0, Contact { touch: 1, _other: [0; 3], at: [p[0], p[1], 0.0] });
                }
                super::super::REAL.set(Some(start + Duration::from_millis(ms)));
                t.follow(0x5000_0000, [0.0, -30.0, 5.0], SINCE + ms).into_iter().for_each(|l| store.add(l));
                t.lost.drain(..).for_each(|(p, over)| _ = store.ends(p, over, SINCE + ms));
            }
            t.wheels.values().filter_map(Wheel::rest).for_each(|l| store.add(l));
            worn::WORN_NOW.store(0, Ordering::Relaxed);
            let s = picture_of(&store, SINCE + 4000 + still);
            // From before its first wheels, where they were last, to behind the last ones, where they are then.
            let gap: Vec<u8> = (0..((on - 2.7 - 0.8) * 10.0) as usize).map(|i| deepest_at(&s, [from + 2.7 + 0.4 + i as f32 * 0.1, aside * 0.5], 0.0, 0.9 + aside * 0.5)).collect();
            assert!(!gap.is_empty() && gap.iter().all(|d| if drove { *d > 200 } else { *d == 0 }), "{n}: {gap:?}");
            for side in [0.8, -0.8] {
                let deep: Vec<u8> = (0..700).map(|i| deepest_at(&s, [-45.0 + i as f32 * 0.1, side], 0.0, 0.1)).collect();
                // (Its last wheels are still there, on a track that ends under them.)
                assert!(steps(&deep[..260 + (on * 10.0) as usize]).is_empty(), "{n}: {:?}", steps(&deep));
            }
        }
    }

    /// What speaks for a vehicle's way between two looks and what against it.
    #[test]
    fn a_way_is_made_up_only_for_who_drove_it() {
        use worn::{Seen, Why, went};
        let steps = |on: f32, aside: f32| CAR.iter().map(|w| [wheel_at(([0.0; 2], 0.0), *w), wheel_at(([on, aside], 0.0), *w)]).collect::<Vec<_>>();
        let mut seen = Seen::new(Some(1), 1000);
        seen.moved([2.0, 0.0], 100, false); // 20 m/s
        let goes = |on: f32, aside: f32, ms: u64, fast: f32, his: bool| went(&steps(on, aside), [1.0, 0.0], &Seen { looked: 990 + ms, ..seen }, (1000, 1000 + ms), Some(fast), his);
        assert!(matches!(goes(6.0, 0.0, 300, 20.0, false), Went::Far(_, 6)));
        assert!(matches!(goes(6.0, 1.0, 300, 20.0, false), Went::Far(..)));
        assert_eq!(goes(6.0, 0.0, 300, 20.0, true), Went::On);
        assert_eq!([goes(1.6, 0.1, 80, 20.0, false), goes(0.3, 0.2, 5000, 0.0, false)], [Went::On; 2]);
        assert_eq!(goes(13.0, 0.0, 650, 20.0, true), Went::Put(Why::Far));
        assert_eq!(goes(5.0, 3.5, 300, 20.0, false), Went::Put(Why::Aside));
        // Straight on it may have been moved farther than it goes in that time, or less far; the player's own may not, and nobody a little aside.
        assert!([(13.0, 300, 13), (2.0, 600, 2), (9.0, 100, 9), (19.0, 640, 19), (44.0, 1900, 44)].iter().all(|(on, ms, n)| matches!(goes(*on, 0.0, *ms, 20.0, false), Went::Far(_, parts) if parts == *n) || *on < 2.5 && goes(*on, 0.0, *ms, 20.0, false) == Went::On));
        assert_eq!([goes(7.0, 0.0, 100, 20.0, true), goes(9.0, 1.2, 100, 20.0, false), goes(16.0, 0.0, 100, 20.0, false)], [Went::Put(Why::Speed); 3]);
        assert_eq!([goes(19.0, 2.4, 640, 30.0, false), goes(46.0, 0.0, 1900, 20.0, false)], [Went::Put(Why::Far); 2]);
        assert_eq!(goes(1.5, 2.0, 120, 20.0, false), Went::Put(Why::Aside));
        let late = |aside: f32, ms: u64| went(&steps(14.0, aside), [1.0, 0.0], &Seen { looked: 1000, ..seen }, (1000, 1000 + ms), Some(20.0), false);
        assert!(matches!(late(0.0, 700), Went::Far(_, 14)) && [late(2.0, 700), late(0.0, 2100)] == [Went::Put(Why::Late); 2]);
        // Nothing is known of how fast it goes.
        assert_eq!(went(&steps(1.0, 0.0), [1.0, 0.0], &Seen::new(None, 1000), (1000, 1080), None, false), Went::Put(Why::Speed));
        // It stood: how long that is ago counts for nothing.
        let mut stood = Seen::new(Some(1), 60_900);
        stood.stands(60_000);
        assert_eq!(went(&steps(8.0, 0.0), [1.0, 0.0], &stood, (1000, 61_000), Some(0.0), false), Went::Put(Why::Speed));
        // The log is told of them, once a minute.
        let mut told = worn::MadeUp::default();
        for (on, ms, fast) in [(6.0, 300, 20.0), (4.0, 200, 0.0), (16.0, 100, 20.0)] {
            told.count(&goes(on, 0.0, ms, 20.0, false), on, ms, Some(fast));
        }
        let says = told.says(5000).unwrap();
        assert!(says.starts_with("2 ways between two looks made up (mean 5.0 m, longest 6.0 m, 300 ms at most), 1 refused: 0 too long ago, 0 too far, 1 not as fast") && says.contains("; 1 looks at one"), "{says}");
        told.count(&Went::Put(Why::Far), 90.0, 100, None);
        assert!(told.says(64_000).is_none() && told.says(65_000).is_some() && told.says(200_000).is_none());
    }

    /// Where a car comes and goes some 35 m from the camera the tracks of all its wheels begin and end bit by bit, over half as many m,
    /// and alike: also if they come to the ground one after the other.
    #[test]
    fn all_wheels_begin_and_end_alike() {
        for (late, speed) in [(0, 12.0), (40, 12.0), (130, 4.0)] {
            let mut t = followed(&CAR, NEAR_SIDE);
            let b = Bubble { worn: 600_000, ..bubble([0.0, -20.0], 100.0, 15_000, FOR_GOOD) };
            (t.bubble, t.with_marks, t.with_cars) = (b, false, false);
            STAY_NOW.iter().for_each(|s| s.store(15_000, Ordering::Relaxed));
            worn::WORN_NOW.store(600_000, Ordering::Relaxed);
            let (start, mut store, end) = (Instant::now(), Store::default(), (60_000.0 / speed) as u64);
            store.hold(b, SINCE);
            for ms in (0..end + 2500).step_by(10) {
                says(speed, 7);
                for (i, w) in CAR.iter().enumerate() {
                    let p = wheel_at(([-30.0 + ms as f32 * 0.001 * speed, 0.0], 0.0), *w);
                    crate::snow::native::there(wheel(i) + 0xA0, Contact { touch: u32::from(ms >= i as u64 * late), _other: [0; 3], at: [p[0], p[1], 0.0] });
                }
                if ms > end {
                    (t.sets, t.near) = (Vec::new(), Vec::new());
                }
                super::super::REAL.set(Some(start + Duration::from_millis(ms)));
                t.follow(0x5000_0000, [0.0, -20.0, 5.0], SINCE + ms).into_iter().for_each(|l| store.add(l));
                t.lost.drain(..).for_each(|(p, over)| _ = store.ends(p, over, SINCE + ms));
            }
            worn::WORN_NOW.store(0, Ordering::Relaxed);
            for now in [SINCE + end + 2500, SINCE + end + 2_000_000] {
                let s = picture_of(&store, now);
                let rows = [0.8, -0.8].map(|side| (0..800).map(|i| deepest_at(&s, [-40.0 + i as f32 * 0.1, side], 0.0, 0.1)).collect::<Vec<u8>>());
                for deep in &rows {
                    assert!(steps(deep).is_empty(), "{late}: {:?}", steps(deep));
                    assert!(deep[..90].iter().chain(&deep[740..]).all(|d| *d <= UNSEEN), "{late}: {deep:?}");
                    assert!((120..200).contains(&deep[170]) && deep[270..550].iter().all(|d| *d > 200) && (120..200).contains(&deep[650]), "{late}: {deep:?}");
                }
                let most = rows[0].iter().zip(&rows[1]).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
                assert!(late > 0 || most < 12, "{late}: {most}");
            }
        }
    }

    /// Cars went the same way at other times, the first one just now: near and far off, as the pass gets them.
    #[test]
    #[ignore = "writes pictures"]
    fn new_and_old_tracks_to_look_at() {
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        NEVER_BARE.store(true, Ordering::Relaxed);
        let now = SINCE + 600_000;
        let b = Bubble { worn: 600_000, ..bubble([0.0; 2], 0.0, 15_000, FOR_GOOD) };
        // Not along the points, so that what they make of it is the mean of all places it may have between them.
        let lines = |n: usize, half: f32| {
            let mid = -1.0 - n as f32 * 4.0;
            let at = move |x: f32, y: f32| [x, y + x * 0.02];
            (0..56).flat_map(move |i| [mid - 0.8, mid + 0.8].map(|y| (i as f32 * 4.0 - 40.0, y))).enumerate().map(move |(i, (x, y))| {
                Line { a: at(x, y), b: at(x + 4.0, y), at: now, half, z: [0; 2], whose: Others, pressed: false, pass: Way::new(n as u32 + 1).pass(), tread: [i / 2, i / 2 + 1].map(|i| (i as u16).wrapping_mul(7300)) }
            })
        };
        // By age, as the ground keeps them; and by width, all just now, as lines.
        let (mut ages, mut widths) = (Store::default(), Store::default());
        ages.hold(b, now);
        widths.hold(b, now);
        for (n, used) in [0.0, 0.8, 1.0, 1.6, 1.7, 1.8].into_iter().enumerate() {
            lines(n, HALF).for_each(|l| ages.layer.draw(&l, [used; 2], &b, now));
        }
        for (n, half) in [HALF_THIN, 0.1, HALF, 0.17, 0.24, 0.36].into_iter().enumerate() {
            lines(n, half).for_each(|l| widths.add(l));
        }
        // Broad strips, as deep as new ones are once new snow filled so much of them.
        let mut floors = Store::default();
        floors.hold(Bubble { worn: 0, ..bubble([0.0; 2], 0.0, 15_000, FOR_GOOD) }, now);
        for (n, deep) in [1.0f32, 0.9, 0.8, 0.7, 0.6, 0.5, 0.45, 0.4, 0.36].into_iter().enumerate() {
            let late = ((1.0 - deep) / (1.0 - SEEN)).powf(1.0 / FILLS);
            let y = 16.0 - n as f32 * 4.0;
            floors.add(Line { a: [-50.0, y], b: [50.0, y], at: now - ((0.5 + late * 0.5) * 15_000.0) as u64, half: 1.2, z: [0; 2], whose: Others, pressed: false, pass: Way::new(1).pass(), tread: [0, 7300] });
        }
        write_pictures(&floors, 4096, now, &dir, "floors");
        write_pictures(&ages, 4096, now, &dir, "ages");
        write_pictures(&widths, 4096, now, &dir, "widths");
        NEVER_BARE.store(false, Ordering::Relaxed);
    }

    /// Both pictures of what is there about the middle of the map, for the script that renders them with the pass's program.
    fn write_pictures(store: &Store, side: usize, now: u64, dir: &str, name: &str) {
        write_seen(store, side, now, dir, name, &[]);
    }

    /// The same, and the small one as it is handed over for who looks from each of these places: with the prints about him in words.
    fn write_seen(store: &Store, side: usize, now: u64, dir: &str, name: &str, from: &[(&str, [f32; 2])]) {
        let (near, mut far, half) = (picture_of(store, now), None, side as f32 * STEP * 0.5);
        Sheet::lay(&mut far, [0.0; 2], side, FADE, now, &store.around([-half; 2], half * 2.0));
        let mut far = far.unwrap();
        if name.ends_with("exact") {
            // Up to its edges.
            (far.fade, far.banded) = (0.0, false);
            (0..far.packed.len()).filter(|i| far.marked[*i]).collect::<Vec<_>>().into_iter().for_each(|i| _ = far.pack_block(i % (side / 4), i / (side / 4)));
        }
        write_picture(&far, &near, dir, name);
        for (place, eye) in from {
            let (mut near, mut soles) = (None, soles::Soles::default());
            Sheet::lay(&mut near, *eye, NEAR_SIDE, 0.0, now, &store.around(eye.map(|v| v - NEAR_SPAN * 0.5), NEAR_SPAN));
            let mut near = near.unwrap();
            soles.look(*eye, true, now, |mid, by| store.soles(mid, by, now));
            near.say(soles.said(near.from, near.side));
            write_picture(&far, &near, dir, &format!("{name}@{place}"));
        }
    }

    fn write_picture(far: &Sheet, near: &Sheet, dir: &str, name: &str) {
        std::fs::write(format!("{dir}/{name}.565"), near.fine.iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
        std::fs::write(format!("{dir}/{name}.bc1"), far.packed.iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
        let mut words = tile_words(near.from, 0.0);
        words[11] |= near.thin << HOW_THIN.trailing_zeros() | WORN_THERE;
        std::fs::write(format!("{dir}/{name}.txt"), format!("{} {} {}\n{}", far.from[0], far.from[1], far.span(), words.map(|w| w.to_string()).join(" "))).unwrap();
    }

    /// A busy street, a quiet one that crosses it and an alley, at noon, at the end of a night with snow and in the morning after: near
    /// and far off, as the pass gets them.
    #[test]
    #[ignore = "writes pictures"]
    fn worn_streets_to_look_at() {
        use paths::made::along;
        use ruts::made::{left_at, paved, street};
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        let town = [street([-300.0, 0.0], [300.0, 0.0], [2, 2], 10), street([20.0, -300.0], [20.0, 300.0], [1, 1], 4), street([-40.0, -300.0], [-40.0, 300.0], [1, 1], 1), street([-20.0, -300.0], [-20.0, 300.0], [2, 2], 8)];
        // Pavements along the first, one with more people, and along the quiet one.
        let walks = [along([-120.0, -9.4], [120.0, -9.4], 3.2, 0.1, 5), along([-120.0, 9.4], [120.0, 9.4], 2.4, 0.1, 2), along([25.5, -100.0], [25.5, -11.0], 2.0, 0.1, 1), along([-29.0, -100.0], [-29.0, -11.0], 4.0, 0.1, 7), along([-14.0, 20.0], [14.0, 40.0], 2.6, 0.1, 4), along([-14.0, 50.0], [14.0, 50.0], 12.0, 0.1, 3)].concat();
        let mut store = Store { ruts: paved(&town, &walks, [0.0; 2], 260.0), ..Store::default() };
        let from = [("walk", [-50.0, -9.4]), ("feet", [-31.4, -8.0]), ("cross", [-8.0, -9.4]), ("corner", [22.0, -9.4]), ("side", [20.0, -34.0])];
        for (name, left) in [("noon", left_at(12.0, [0.0; 2], 0.0)), ("night", left_at(29.0, [20.0, 34.0], 1.0)), ("morning", left_at(31.5, [20.0, 30.0], 1.0))] {
            println!("{name}: {left:?}");
            store.ruts.left = left;
            write_seen(&store, 4096, SINCE, &dir, &format!("streets_{name}"), &from);
        }
        // Somebody drives across it at noon, and somebody walks.
        store.ruts.left = left_at(12.0, [0.0; 2], 0.0);
        let [_, its] = drive(|s| ([-32.0 + s * 0.8, -14.0 + s * 0.6], 0.6435), 48.0, 9.0, SINCE - 9000, Others, 600_000.into());
        its.into_iter().for_each(|l| store.add(l));
        for i in 0..40 {
            let (on, side) = (i as f32 * 0.38, if i % 2 == 0 { 0.09 } else { -0.09 });
            store.add(feet::print_at([-31.0 + side, -14.0 + on * 2.0, 0.0], [0.0, 1.0], [-0.03, 0.11], 0.0, SINCE - 5000, Others));
        }
        write_pictures(&store, 4096, SINCE, &dir, "streets_crossed");
    }

    /// A petrol station, awnings along a row of shops and a bridge over a busy street, at noon: with the ground below them dry, and as without that.
    #[test]
    #[ignore = "writes pictures"]
    fn roofs_to_look_at() {
        use paths::made::{GROUND, ROOFED, meshes};
        use ruts::made::{BASE, left_at, squares, station};
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        let road = |from: [f32; 3], to: [f32; 3], lanes: u8, ends: [u32; 2], busy: u8| {
            let mut r = roads::Road::made(from, to, [lanes; 2]);
            (r.ends, r.busy) = (ends, [busy; 2]);
            r
        };
        let ways = roads::Network::made(&[road([-150.0, 0.0, 0.0], [150.0, 0.0, 0.0], 2, [1, 2], 10), road([150.0, 0.0, 0.0], [-150.0, 0.0, 0.0], 2, [2, 1], 10),
            road([40.0, -150.0, 6.2], [40.0, 150.0, 6.2], 1, [3, 4], 8), road([40.0, 150.0, 6.2], [40.0, -150.0, 6.2], 1, [4, 3], 8)]);
        // The ground: below the bridge, and on the north pavement below the awnings, which reach 1.6 m out from the shops at 10.9.
        let below = |p: [f32; 2]| (p[0] - 40.0).abs() < 5.5 || (4.0..26.0).contains(&p[0]) && (9.3..10.9).contains(&p[1]);
        let is_there = |p: [f32; 2]| !((p[0] + 30.0).abs() < 25.0 && (p[1] - 32.0).abs() < 25.0 && p[1] > 11.0) && !((0.0..30.0).contains(&p[0]) && p[1] > 10.9);
        let mut mesh: Vec<_> = squares([[-80.0, -40.0], [100.0, 60.0]], 0.8, 0.0, |p| is_there(p).then(|| below(p)));
        for (is, corners) in &mut mesh {
            let y = (corners[0][1] + corners[2][1]) * 0.5;
            if (7.9..10.9).contains(&y.abs()) {
                *is = *is & ROOFED | 4;
            }
        }
        // (Its yard lies behind the pavement.)
        mesh.extend(station([-30.0, 32.0], 0.0).into_iter().filter(|(_, c)| c[0][1] >= 11.0));
        mesh.extend(squares([[34.5, -40.0], [45.5, 60.0]], 2.5, 6.2, |_| Some(false)));
        assert!(mesh.iter().any(|m| m.0 & GROUND == 0) && mesh.iter().any(|m| m.0 & ROOFED != 0));
        meshes(BASE, &mesh);
        let (mut laid, all) = (ruts::Laid::default(), std::cell::RefCell::new(ruts::Ruts::default()));
        laid.roads(&ways);
        laid.look(BASE, [0.0; 2], 1000);
        assert!(laid.go_on([0.0; 2], 260.0, &|with| with(&mut all.borrow_mut()), &|| false));
        let mut store = Store { ruts: all.into_inner(), seen: Level::of(2.0), ..Store::default() };
        let from = [("station", [-30.0, 26.0]), ("shops", [14.0, 6.0]), ("bridge", [32.0, -2.0])];
        for (name, roofs) in [("with", true), ("without", false)] {
            store.ruts.left = left_at(12.0, [0.0; 2], 0.0).roofs(roofs);
            write_seen(&store, 4096, SINCE, &dir, &format!("roofs_{name}"), &from);
        }
        (store.seen, store.ruts.left) = (Level::of(30.0), left_at(12.0, [0.0; 2], 0.0).roofs(true));
        write_seen(&store, 4096, SINCE, &dir, "roofs_air", &from);
    }

    /// Streets on which the lanes change, meet and cross, about some of these places.
    #[test]
    #[ignore = "writes pictures"]
    fn lanes_that_change_to_look_at() {
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        for (name, at) in [("change", [100.0, -20.0]), ("join", [100.0, -100.0]), ("fork", [100.0, -170.0]), ("cross", [100.0, -290.0]), ("end", [330.0, -290.0]), ("bend", [360.0, -50.0])] {
            let mut net = streets::made::town();
            net.roads.iter_mut().for_each(|r| [&mut r.from, &mut r.to].into_iter().for_each(|p| (0..2).for_each(|k| p[k] -= at[k])));
            let mut store = Store { ruts: ruts::made::of(&net, [0.0; 2], 260.0), ..Store::default() };
            store.ruts.left = ruts::made::left_at(12.0, [0.0; 2], 0.0);
            write_pictures(&store, 4096, SINCE, &dir, &format!("lanes_{name}"));
        }
    }

    /// Pavements on which more and fewer people walk, with bends and ends, one that leads into another one, a narrow one and a square: as they are seen
    /// from some places about at noon, at the end of a night with snow and in the morning after.
    #[test]
    #[ignore = "writes pictures"]
    fn pavements_to_look_at() {
        use paths::made::along;
        use ruts::made::{left_at, paved, street};
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        let walks = [
            // One above the other with few, the usual number and the most of people.
            along([-55.0, 4.0], [55.0, 4.0], 2.6, 0.1, 3), along([-55.0, 12.0], [55.0, 12.0], 2.6, 0.1, 0), along([-55.0, 24.0], [55.0, 24.0], 2.6, 0.1, 7),
            along([-55.0, 34.0], [55.0, 38.0], 1.0, 0.1, 3), along([-55.0, 48.0], [55.0, 48.0], 5.0, 0.1, 3),
            // Round a corner, one from another one, and a square with a way to it.
            along([-55.0, -14.0], [-10.7, -14.0], 2.6, 0.1, 3), along([-12.0, -12.7], [-12.0, -55.0], 2.6, 0.1, 3),
            along([0.0, -14.0], [55.0, -14.0], 2.6, 0.1, 3), along([28.0, -14.0], [28.0, -30.0], 2.2, 0.1, 3),
            along([20.0, -38.0], [36.0, -38.0], 16.0, 0.1, 3), along([-55.0, -50.0], [-30.0, -30.0], 2.6, 0.1, 3),
        ].concat();
        let mut store = Store { ruts: paved(&[street([-300.0, -6.0], [300.0, -6.0], [1, 1], 9)], &walks, [0.0; 2], 260.0), ..Store::default() };
        let from = [("three", [-30.0, 4.0]), ("none", [-30.0, 12.0]), ("all", [-30.0, 24.0]), ("narrow", [-30.0, 35.0]), ("wide", [-30.0, 48.0]), ("bend", [-22.0, -14.0]), ("fork", [18.0, -14.0]), ("square", [28.0, -24.0]), ("slant", [-50.0, -46.0]), ("end", [45.0, 4.0]), ("air", [0.0, -112.0])];
        // And from some 30 m off the first ones.
        let off = from[..3].iter().map(|(name, [x, y])| (format!("{name}_30"), [x - 26.0, y - 13.0])).collect::<Vec<_>>();
        let from: Vec<(&str, [f32; 2])> = from.into_iter().chain(off.iter().map(|(name, p)| (name.as_str(), *p))).collect();
        for (name, left) in [("noon", left_at(12.0, [0.0; 2], 0.0)), ("night", left_at(29.0, [20.0, 34.0], 1.0)), ("morning", left_at(31.5, [20.0, 30.0], 1.0))] {
            store.ruts.left = left;
            write_seen(&store, 4096, SINCE, &dir, &format!("walks_{name}"), &from);
        }
        // The first of them in twice as much snow.
        let deep = [crate::settings::SNOW_STRENGTH, crate::settings::SNOW_CITY];
        deep.into_iter().for_each(|i| crate::settings::choose(i, 6));
        store.ruts.left = left_at(12.0, [0.0; 2], 0.0);
        write_seen(&store, 4096, SINCE, &dir, "walks_deep", &from);
        deep.into_iter().for_each(|i| _ = crate::settings::to_default(i));
        // From above the first of them.
        store.ruts.left = left_at(12.0, [0.0; 2], 0.0);
        for high in [6, 9, 12, 25] {
            store.seen = Level::of(high as f32);
            write_seen(&store, 4096, SINCE, &dir, &format!("walks_{high}m"), &from[..3]);
        }
    }

    /// A town two kilometres wide, from two regions round the camera: main streets every 160 m, quiet ones between, alleys, and a road across.
    fn wide_town() -> Vec<roads::made::Street> {
        use ruts::made::street;
        let mut town = vec![street([-900.0, -700.0], [900.0, 820.0], [3, 3], 13)];
        for i in -12..=12 {
            let at = i as f32 * 80.0 + 11.0;
            let (lanes, traffic) = if i % 2 == 0 { ([2, 2], 10) } else if i % 3 == 0 { ([1, 1], 1) } else { ([1, 1], 4) };
            town.extend([street([-1000.0, at], [1000.0, at], lanes, traffic), street([at, -1000.0], [at, 1000.0], lanes, traffic)]);
        }
        town
    }

    /// What the outer part of a picture shows is the same whether it was moved there or made there, and what is within is as it would be without.
    #[test]
    fn streets_beyond_go_with_the_picture() {
        use ruts::made::{BASE, left_at, paved, street};
        let town = [street([-900.0, 3.0], [900.0, 3.0], [1, 1], 10), street([21.0, -900.0], [21.0, 900.0], [2, 2], 12), street([300.0, -900.0], [300.0, 900.0], [1, 1], 10)];
        let mut store = Store { ruts: paved(&town, &[], [0.0; 2], 200.0), ..Store::default() };
        store.ruts.left = left_at(12.0, [0.0; 2], 0.0);
        store.add(Line { a: [-40.0, 50.0], b: [148.0, 50.0], at: SINCE, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] });
        let streets = ruts::Laid::default().far_off(BASE, [0.0; 2], 1000).unwrap();
        let (side, half) = (2048, 1024.0 * STEP);
        let lay = |sheet: &mut Option<Sheet>, mid: [f32; 2]| {
            Sheet::lay(sheet, mid, side, FADE, SINCE, &store.around(mid.map(|v| v - half), half * 2.0));
            let s = sheet.as_mut().unwrap();
            assert!(s.banded && s.beyond.is_none());
            let far = afar::known(Some(&streets), s.mid(), None);
            s.show(afar::Beyond::of(side, s.mid(), Some(&streets), far, &store.ruts.left, 2));
        };
        let (mut moved, mut made) = (None, None);
        lay(&mut moved, [0.0; 2]);
        lay(&mut moved, [30.0, -22.0]);
        lay(&mut made, moved.as_ref().unwrap().mid());
        let (moved, made) = (moved.unwrap(), made.unwrap());
        assert!(moved.from == made.from && moved.packed == made.packed);
        // The track ends before the band, the street does not, and nothing lies beside it.
        let row = side / 4;
        let at = |x: f32, y: f32| ((x - made.from[0]) / STEP / 4.0) as usize + ((made.from[1] + half * 2.0 - y) / STEP / 4.0) as usize * row;
        let red = |i: usize| unpack(made.packed[i]).into_iter().min().unwrap();
        let ends = made.from[0] + half * 2.0 * (0.5 + 0.4375);
        assert!(red(at(ends - 14.0, 50.0)) < 18 && red(at(ends - 0.3, 50.0)) >= 28, "{} {}", red(at(ends - 14.0, 50.0)), red(at(ends - 0.3, 50.0)));
        assert!(red(at(ends - 0.3, 3.0 - 1.8 - 0.77)) < 8 && red(at(ends + 0.3, 3.0 - 1.8 - 0.77)) < 14);
        assert!(red(at(ends + 0.3, 20.0)) == 31 && red(at(ends + 0.3, 50.0)) == 31);
        // As tracks grow old, also where the band says something else than the ground there, that stays as it is.
        let (mut made, had) = (made, moved.packed);
        for i in 0..2000 {
            made.tell(SINCE + 4_000_000 + i * 20, stays());
            made.refresh(|from, span| store.around(from, span));
        }
        let of = |band: bool| (0..row * row).filter(|i| afar::Beyond::is_band(side, i % row, i / row) == band && made.packed[*i] != had[*i]).count();
        assert!(of(false) > 100 && of(true) == 0, "{} {}", of(false), of(true));
    }

    /// In each size: nothing that lies on the ground where the band is gets into it, whatever draws it, and all else is as if it were made there.
    #[test]
    fn the_band_is_never_the_ground() {
        use ruts::made::{BASE, left_at, paved, street};
        for (side, _) in LENGTHS {
            let (half, row) = (side as f32 * STEP * 0.5, side / 4);
            // Along each edge there is one in the band and one before it.
            let edges = [0.43, 0.47].into_iter().flat_map(|part| [-1.0, 1.0].map(|by| half * 2.0 * part * by));
            let town: Vec<_> = edges.flat_map(|at| [street([-900.0, at], [900.0, at], [1, 1], 10), street([at, -900.0], [at, 900.0], [2, 1], 12)]).collect();
            let mut store = Store { ruts: paved(&town, &[], [0.0; 2], half + 60.0), ..Store::default() };
            store.ruts.left = left_at(12.0, [0.0; 2], 0.0);
            let streets = ruts::Laid::default().far_off(BASE, [0.0; 2], 1000).unwrap();
            let show = |s: &mut Sheet, left: &ruts::Left| s.show(afar::Beyond::of(side, s.mid(), Some(&streets), 1000.0, left, 2));
            let lay = |sheet: &mut Option<Sheet>, store: &Store, mid: [f32; 2]| {
                Sheet::lay(sheet, mid, side, FADE, SINCE, &store.around(mid.map(|v| v - half), half * 2.0));
                let s = sheet.as_mut().unwrap();
                assert!((0..row * row).all(|i| !afar::Beyond::is_outer(side, i % row, i / row) || s.packed[i] == WHITE), "nothing till it is known");
                show(s, &store.ruts.left);
            };
            let mut moved = None;
            [[0.0; 2], [40.0, -25.0], [-30.0, 35.0]].iter().for_each(|mid| lay(&mut moved, &store, *mid));
            let (mut made, mut s) = (None, moved.unwrap());
            lay(&mut made, &store, s.mid());
            assert!(made.unwrap().packed == s.packed, "{side}");
            // Wheels, a wind, less traffic, another level and all of it drawn anew: right on both sides of where the band begins.
            let had = s.packed.clone();
            let [x, y] = s.mid();
            for (i, by) in [0.41, 0.44, 0.48].into_iter().flat_map(|part| [-1.0, 1.0].map(|by| half * 2.0 * part * by)).enumerate() {
                for (a, b) in [([x - half, y + by], [x + half, y + by + 1.0]), ([x + by, y - half], [x + by, y + half])] {
                    let l = Line { a, b, at: SINCE, half: HALF, z: [high(if i % 2 == 0 { 0.0 } else { 9.0 }); 2], whose: Others, pressed: false, pass: 0, tread: [0; 2] };
                    store.add(l);
                    assert!(s.draw(&l));
                }
                for w in store.blow(&wind::Gust { by: 0, mid: [x + by, y - by], z: 0.0, wind: 1.0, passed: 0.5, now: SINCE }, 30_000) {
                    s.sweep(&w, true);
                }
            }
            let others = |s: &Sheet, band: bool| (0..row * row).filter(|i| afar::Beyond::is_band(side, i % row, i / row) == band && s.packed[*i] != had[*i]).count();
            assert!(others(&s, true) == 0 && others(&s, false) > 500, "{side}: {} {}", others(&s, true), others(&s, false));
            (store.seen, store.ruts.left) = (Level::of(2.0), left_at(5.0, [1.0, 5.0], 1.0));
            s.see(store.seen);
            s.wear(store.ruts.left);
            for _ in 0..parts(FADE).pow(2) {
                s.due = 0;
                s.refresh(|from, span| store.around(from, span));
            }
            assert_eq!(others(&s, true), 0, "{side}");
            // Once it is made anew it has less traffic, too.
            show(&mut s, &store.ruts.left);
            assert!(others(&s, true) > 100);
        }
    }

    /// With little memory the small picture goes over into blocks as it is first handed over, all drawn: worn streets are as bare in it then as in one
    /// that was in blocks before, and the snow beside is about as dirty. (Clean snow of which less is left is not known for that of a street any more.)
    #[test]
    fn worn_streets_go_over_into_blocks() {
        use ruts::made::{left_at, paved, street};
        let mut store = Store { ruts: paved(&[street([-70.0, 0.0], [70.0, 0.0], [1, 1], 15)], &[], [0.0; 2], 60.0), ..Store::default() };
        store.ruts.left = left_at(12.0, [0.0; 2], 0.0);
        let found = store.around([-60.0; 2], 120.0);
        let mut s = None;
        Sheet::lay(&mut s, [0.0; 2], NEAR_SIDE, 0.0, SINCE, &found);
        let mut s = s.unwrap();
        let is_clean: Vec<bool> = s.dirt.iter().map(|d| d & DIRTS == 0).collect();
        s.in_blocks();
        let mut before = Sheet::new([0.0; 2], NEAR_SIDE, 0.0, stays(), SINCE);
        before.in_blocks();
        before.wear(found.left);
        before.wears(&found.ruts, true);
        let (bare, dirty) = (|c: &u8| f32::from(*c) <= EDGE * 255.0, |s: &Sheet| s.cover.iter().filter(|c| how_dirty(**c).is_some()).count());
        assert!(before.cover.iter().filter(|c| bare(c)).count() > 5000 && dirty(&before) > 5000 && dirty(&s).abs_diff(dirty(&before)) * 50 < dirty(&before), "{} {}", dirty(&s), dirty(&before));
        for (i, (a, b)) in s.cover.iter().zip(&before.cover).enumerate() {
            assert!((bare(a) == bare(b) || a.abs_diff(*b) < 4) && (is_clean[i] || a.abs_diff(*b) <= DIRTIER * 7), "{i}: {a} and {b}");
        }
        assert!(s.deep == before.deep && s.marked == before.marked && s.dry.iter().any(|d| d >> THIN_FAR != 0));
        assert!(s.dry.iter().zip(&before.dry).all(|(a, b)| a & b == *a));
    }

    /// Where traffic wore the snow of a street thin, and in the slush beside that, cars that roll there leave as much of it in the large picture as in the small one:
    /// half of it is told, once, and not once more for what they press. (What a second one takes at the side of a track is left out: tracks do not get bare here.)
    /// Where the snow is only dirty a track is a dent in both.
    #[test]
    fn cars_leave_thin_snow_as_light_from_afar() {
        use ruts::made::{left_at, paved, street};
        let car = |y: f32, turn: f32, i: u64| drive(move |s| ([s * turn.cos() - 45.0, y + s * turn.sin()], turn), 90.0, 12.0, SINCE - 20_000 + i * 900, Others, 600_000.into())[1].clone();
        let lines: Vec<Vec<Line>> = (0..8).map(|i| car(-3.6 + i as f32 * 0.9, 0.0, i)).chain([car(-6.0, 0.14, 8)]).collect();
        let mut looked = [0; 2];
        NEVER_BARE.store(true, Ordering::Relaxed);
        for (busy, hour) in [5, 6, 7, 9].into_iter().flat_map(|busy| [30.0, 31.0, 32.0, 33.5, 36.0].map(|hour| (busy, hour))) {
            let mut store = Store { ruts: paved(&[street([-70.0, 0.0], [70.0, 0.0], [1, 1], busy)], &[], [0.0; 2], 60.0), ..Store::default() };
            store.ruts.left = left_at(hour, [20.0, 30.0], 1.0);
            lines.iter().flatten().for_each(|l| store.add(*l));
            let of = |side: usize, fade: f32| {
                let (mut s, half) = (None, side as f32 * STEP * 0.5);
                Sheet::lay(&mut s, [0.0; 2], side, fade, SINCE, &store.around([-half; 2], half * 2.0));
                s.unwrap()
            };
            let (near, far) = (of(NEAR_SIDE, 0.0), of(2048, FADE));
            let by = [0, 1].map(|i| ((near.from[i] - far.from[i]) / STEP).round() as usize);
            let (mut all, mut odd) = (0, 0);
            for (x, y) in (0..NEAR_SIDE).flat_map(|y| (0..NEAR_SIDE).map(move |x| (x, y))) {
                let (n, [u, v]) = (y * NEAR_SIDE + x, [x + by[0], y + 2048 - NEAR_SIDE - by[1]]);
                let f = v * 2048 + u;
                if far.deep[f] > 100 || f32::from(near.cover[n]) <= EDGE * 255.0 {
                    continue;
                }
                let (cover, press) = near.seen(n, near.press[n], false);
                let (is, told) = (red_of(cover), red_of(afar(far.deep[f], far.first[f], far.cover[f], far.is_thin(u, v))));
                // A red of 6 to 8 looks there as one of 13 to 15 does near by, and less as bare ground. Dirt makes it one less.
                if near.dirt[n] / 16 == 15 {
                    assert!(press == 255 && (is.max(13) - 8..=is.max(13) - 6).contains(&told), "{busy} {hour}: {is} near by, {told} far off");
                    looked[usize::from(how_dirty(far.cover[f]).is_none())] += 1;
                }
                // (Between slush and dirty snow a track goes over from the one to the other near by.)
                let is_thin = is < 16 && !(red_of(press) < 31 && press < 128 && cover >= LEFT_DEEP);
                (all, odd) = (all + 1, odd + usize::from(is_thin != (told < 10)));
            }
            println!("{busy} {hour}: {odd} of {all} differ");
            assert!(odd * 20 < all, "{busy} {hour}: {odd} of {all} differ");
        }
        NEVER_BARE.store(false, Ordering::Relaxed);
        assert!(looked.iter().all(|n| *n > 1000), "{looked:?}");
    }

    /// The large picture of a town with the streets beyond it, and as large a one as there is with all of them as they are: as the pass gets them.
    #[test]
    #[ignore = "writes pictures"]
    fn a_town_to_look_at_from_the_air() {
        use ruts::made::{BASE, left_at, paved};
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        let mut store = Store { ruts: paved(&wide_town(), &[], [0.0; 2], 380.0), ..Store::default() };
        store.ruts.left = left_at(12.0, [0.0; 2], 0.0);
        write_pictures(&store, 6144, SINCE, &dir, "air_exact");
        let mut laid = ruts::Laid::default();
        let from = Instant::now();
        let streets = laid.far_off(BASE, [0.0; 2], 1000).unwrap();
        println!("{} pieces in {:?}, known for {} m", streets.pieces.len(), from.elapsed(), afar::known(Some(&streets), [0.0; 2], None));
        for (side, name) in [(2048, "air_low"), (4096, "air_high")] {
            let (mut s, half) = (None, side as f32 * STEP * 0.5);
            Sheet::lay(&mut s, [0.0; 2], side, FADE, SINCE, &store.around([-half; 2], half * 2.0));
            let mut s = s.unwrap();
            let from = Instant::now();
            let beyond = afar::Beyond::of(side, s.mid(), Some(&streets), afar::known(Some(&streets), s.mid(), None), &store.ruts.left, 2);
            let made = from.elapsed();
            s.show(beyond);
            println!("{side}: made in {made:?}, shown in {:?}", from.elapsed() - made);
            write_picture(&s, &picture_of(&store, SINCE), &dir, name);
        }
    }

    /// The small picture can be there before the game asks for the pass, and it is known only then whether ours draws: from then on it has what that
    /// one takes. Dirty snow is in the blue, which the game's own shader has for the snow on what is not ground.
    #[test]
    fn the_small_picture_is_for_the_shader_that_draws() {
        use ruts::made::{left_at, paved, street};
        let mut store = Store { ruts: paved(&[street([-70.0, 0.0], [70.0, 0.0], [1, 1], 15)], &[], [0.0; 2], 60.0), ..Store::default() };
        store.ruts.left = left_at(12.0, [0.0; 2], 0.0);
        let mut s = None;
        let dirty = [true, false, true].map(|plain| {
            super::super::FINISHED.store(plain, Ordering::Release);
            Sheet::lay(&mut s, [0.0; 2], NEAR_SIDE, 0.0, SINCE, &store.around([-60.0; 2], 120.0));
            s.as_ref().unwrap().fine.iter().filter(|c| **c & 31 < u16::from(DIRTS)).count()
        });
        super::super::FINISHED.store(false, Ordering::Release);
        assert!(dirty[0] == 0 && dirty[1] > 5000 && dirty[2] == 0, "{dirty:?}");
    }

    /// Lanes many cars went on, in the bubble and out of it, as the pass gets them.
    #[test]
    #[ignore = "writes pictures"]
    fn lanes_to_look_at() {
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        for (name, never_bare, far, at) in [("in", true, 100.0, 1 << 40), ("out", true, 0.0, 0), ("edge", true, 30.0, 1 << 40), ("left", true, 100.0, 0), ("bare_in", false, 100.0, 1 << 40), ("bare_out", false, 0.0, 0)] {
            NEVER_BARE.store(never_bare, Ordering::Relaxed);
            let t = Instant::now();
            let mut most = 0;
            let store = under_traffic([300_000, 20_000], walks(far, at), |store, _| most = most.max(store.all()));
            println!("{name}: {} lines at last, {most} at most, {} ms", store.all(), t.elapsed().as_millis());
            write_pictures(&store, 2048, SINCE + 320_000, &dir, name);
        }
        NEVER_BARE.store(false, Ordering::Relaxed);
    }
}
