//! Rain farther off. The game makes its rain in a box in front of the camera that is 20 m deep, and as
//! wide and high as what the camera sees at its far end. Beyond it the air is empty, however hard it rains.
//!
//! That box stays as it is. In a deeper one there would be less rain around the camera: what the wind takes
//! out of it at the far end comes in again at the near one, but higher, and falls past the player. So one
//! to three kinds of the game's table that no weather asks for and the snow does not take ([`FREE`]) fall
//! with it. They are made into the same rain, each in a deeper box of its own ([`boxes`]) and with a part of
//! what comes in the game's ([`PARTS`]). So it rains less and less the farther off it is, and near the
//! camera as ever.
//!
//! A drop is 3 mm wide. At the far end of the game's own box that is a quarter of a pixel, and farther off
//! nobody would see one. So the farther ones are drawn wider the farther off they are: at each distance as
//! wide in the picture as the game's own near the end of their box, and as long for that. Near the camera
//! they are thinner than those, and right at it there is nothing of them ([`drawn`]). Where the menu has rain
//! better seen they are some times wider and longer than that ([`seen::Step`]), as far as they are made wide enough.
//!
//! A drop far off crosses the picture slowly. One that is as large there as those near by looks like them in slow
//! motion then. So a box is the game's own made larger as a whole: its drops fall as many times as fast as it is
//! deeper, and go as many times as far with the wind. They cross the picture as the game's own do then, along the
//! same lines. But of the game's own only the nearer ones are seen, and those cross it faster than the rest, while here
//! all are seen alike. So that both look as fast these are some more times as fast ([`NEARER`]). And as they are down
//! sooner, more of them come: so as many are in the air as before ([`Place::more`]).
//!
//! The menu can have all rain fall a little faster or slower than the game has it ([`QUICK`]). For the drops near the
//! camera, too, more or fewer come then, and as many are in the air as ever. The same goes for our snow, which has a
//! choice of its own ([`SNOW_QUICK`]). And while the game is slowed and a weather is picked in the menu, both fall as many
//! times as fast as the game is slower, so that they are seen as ever ([`Falls`]).
//!
//! They need more room than the game's list of particles has, which the hardest rain fills by itself. So
//! that is longer while no snow falls ([`super::flakes`] sees to it). But in a longer one there is room for
//! more of the game's own rain, too: a third more of the hardest, and high up in the air, where a drop does
//! not land for a long time, some four times as many. So of that no more come in each frame than its own
//! list would have had room for ([`frame`]).

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

use super::super::builder::fnv1a;
use super::blood::RAINS;
use super::drops::{RECORD, Record};
use super::flakes::{BEYOND, DEPTH, DEPTH_COPY, HERE, KIND_LEN, KINDS, LIKE_OURS, LONGEST, MOST_ALL, Mem, NEAR_COPY, OWN_ROOM, RISE_COPY, RVA_KINDS, RVA_KINDS_COUNT, RVA_RAINS, RVA_ROOM, Words, come, keep_ours, listed_for};
use super::{SNOW_RECORD, rd_all, seen};
use crate::slow::Falls;

/// How far off it rains with each choice in the menu after the game's own (m), and what part of the rain
/// comes in each box then: there are as many of them as the place of the choice.
const FAR: [f32; 3] = [40.0, 60.0, 90.0];
const PARTS: [f32; 3] = [0.35, 0.3, 0.25];
/// How many times as fast as they would be in the game's own box made larger those are. What is seen of that box is as
/// fast in the picture, all taken together, as a drop at a third of its depth: the nearer one is, the larger it is there.
/// Of a box where all are as large in the picture it is as fast as at two thirds.
const NEARER: f32 = 2.0;
/// How fast rain falls with each choice in the menu, against the game.
const QUICK: [f32; 10] = [0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.1, 1.2, 1.35, 1.5];
/// How fast our snow falls with each choice in the menu, against what its kind has ([`super::kinds`]). That is near the
/// game's own numbers, but much for flakes: 4.5 to 10 m/s, where real ones have 1 to 2.
const SNOW_QUICK: [f32; 12] = [0.1, 0.15, 0.2, 0.25, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0];
/// The kinds that fall as our snow: near the camera, and in the boxes beyond.
const SNOWS: [usize; 1 + BEYOND.len()] = [SNOW_RECORD, BEYOND[0].0, BEYOND[1].0, BEYOND[2].0];
/// The kinds that fall there, by their place in the table and their name, the first in the deepest box:
/// "blizzard2_ground", "blizzard_ground" and "ground_blizzard_drop". Those are made the largest of all that
/// nothing asks for (6.5, 5.5 and 3.8 cm wide), and the larger they are, the farther off they can still be drawn
/// wider. The first two lie on the ground by themselves, but here they fall as the rain does ([`put_in`]).
const FREE: [(usize, u32); 3] = [(14, 0xB46D_48C2), (13, 0x1396_FA50), (3, 0x5F2D_3EF0)];
/// So deep the game's own box is at the most (m).
const DEEPEST: f32 = 30.0;

/// In the table: how large drops are made, by how strong the rain is (across and along from, across and
/// along to, in cm); how long one is there (from, to, in s); and whether splashes about the camera come with
/// the kind (a byte).
pub(super) const SIZES: usize = 0x100;
pub(super) const LIVES: usize = 0xB8;
const SPLASHES: usize = 0x21C;
/// In the shaders' copy: what a drop does (bit 0: it lies along its way), and by how much it is longer the
/// faster it is. That is so many times at the most, from this speed on (m/s), and one over how much faster
/// it is with the most.
const DOES: usize = 0xE4;
pub(super) const LONGER: [usize; 3] = [0x50, 0x54, 0x58];
/// The farther ones are as wide in the picture as the game's own so far off, for how deep its box is.
const SEEN_AT: f32 = 0.75;

/// A record of what falls: which kind, how much of what comes with it, and how hard. Bit 0 of its flags says
/// that it is of splashes about the camera, and then there is the kind whose drops they come with.
pub(super) const PART: usize = 0x04;
pub(super) const HARD: usize = 0x08;
const COMES_WITH: usize = 0x10;
const FLAGS: usize = 0x2C;
const RECORD_LEN: usize = 0x38;

/// What a frame has of each kind, worked out anew from the table: where that is, and how long. Then where the
/// middle of the kind's box is, how wide, deep and high it is, and how fast drops fall (from, to) with how
/// far the wind takes them.
pub(super) const RVA_FRAME: usize = 0x9E6_FDB8;
pub(super) const FRAME_LEN: usize = 0x98;
pub(super) const MIDDLE: usize = 0x0C;
pub(super) const BOX: usize = 0x18;
pub(super) const FALLS: std::ops::Range<usize> = 0x24..0x30;
/// The records it goes by: where they are, and how many. Only what makes the drops reads this list.
pub(super) const RVA_LIST: usize = 0x9E6_FCB0;
pub(super) const RVA_LIST_COUNT: usize = 0x9E6_FDB0;
/// Where the camera's right, ahead and up are, in the order of the box's sides.
pub(super) const RVA_AXES: [usize; 3] = [0x9E6_FDD0, 0x9E6_FDF0, 0x9E6_FDE0];

/// The game's function for how high the highest thing in an area is (x and y from, x and y to). It only reads,
/// and the game asks it for the rain in each frame, too. This says that the map for it is there: a byte
/// of 1, and an address.
const RVA_HIGHEST: usize = 0x8A_EDB0;
const RVA_MAP: usize = 0x76D_5B50;
const RVA_WHOLE_MAP: usize = 0x76D_5918;
/// What tells that the program is the one known ([`fnv1a`] of so many bytes): where the list is put for a
/// frame and where it is read; and three parts of that function.
const LIST_CODE: [(usize, usize, u64); 2] = [(0x22_F9DC, 55, 0x4ADF_5B7D_F67C_B7FB), (0x33A_167D, 38, 0x8FE1_6D83_0710_B542)];
const HIGHEST_CODE: [(usize, usize, u64); 3] = [(RVA_HIGHEST, 64, 0x9F2D_6FF7_4D2B_58C3), (0x8A_EF4D, 62, 0x2C24_D77D_F58B_9FBD), (0x8A_EFF5, 47, 0xF147_B1CA_FFAB_4B3A)];

/// How long a splash is there (s), and how high the camera is at the least above what drops land on (m).
const SPLASH: f32 = 0.175;
const STANDS: f32 = 1.8;
/// Of how many drops along each side of the box it is worked out how long they are there.
const SOME: usize = 5;

/// A record of ours that the thread that draws gets in place of the game's.
#[repr(align(8))]
struct Instead([AtomicU32; RECORD_LEN / 4]);

/// What the game's thread is told, and what it keeps.
struct Told {
    /// It is to rain farther off, and the list may be longer for that.
    on: AtomicBool,
    /// Which kind of rain the farther ones are made into, how deep the box of each is (the bits; 0: none falls
    /// in it), and what part of the rain comes in each (the bits).
    like: AtomicU32,
    deep: [AtomicU32; FREE.len()],
    part: AtomicU32,
    /// How many times as fast as the game's own those of each fall (the bits).
    fast: [AtomicU32; FREE.len()],
    /// How fast all rain is to fall against the game (the bits), and which kind of it fell last near the camera.
    quick: AtomicU32,
    near: AtomicU32,
    /// How fast our snow is to fall (the bits); 1 while there is none.
    snow: AtomicU32,
    /// The numbers for that in the frame, of the rain near the camera and of [`SNOWS`]: what the game had there, and
    /// what was put in.
    falls: [[[AtomicU32; 2]; 3]; 1 + SNOWS.len()],
    /// How much of the game's own rain has room, for the log (the bits).
    held: AtomicU32,
    /// Where the function for the highest thing is. 0: it is not known.
    highest: AtomicUsize,
    /// The game's records of the farther ones, as it has one of its own for the rain. 0: there is none.
    records: [AtomicUsize; FREE.len()],
    instead: [Instead; MOST_ALL as usize],
}

impl Told {
    const fn new() -> Told {
        Told {
            on: AtomicBool::new(false),
            like: AtomicU32::new(KINDS),
            deep: [const { AtomicU32::new(0) }; FREE.len()],
            part: AtomicU32::new(0),
            fast: [const { AtomicU32::new(1.0f32.to_bits()) }; FREE.len()],
            quick: AtomicU32::new(1.0f32.to_bits()),
            near: AtomicU32::new(KINDS),
            snow: AtomicU32::new(1.0f32.to_bits()),
            falls: [const { [const { [const { AtomicU32::new(0) }; 2] }; 3] }; 1 + SNOWS.len()],
            held: AtomicU32::new(1.0f32.to_bits()),
            highest: AtomicUsize::new(0),
            records: [const { AtomicUsize::new(0) }; FREE.len()],
            instead: [const { Instead([const { AtomicU32::new(0) }; RECORD_LEN / 4]) }; MOST_ALL as usize],
        }
    }
}

static TOLD: Told = Told::new();

/// How deep the boxes are where it rains so far off in so many of them, and the game's own is so deep. Each is
/// as many times as deep as the one after it, and the last as the game's.
fn boxes(n: usize, own: f32) -> [f32; FREE.len()] {
    std::array::from_fn(|i| if i < n { own * (FAR[n - 1] / own).powf((n - i) as f32 / n as f32) } else { 0.0 })
}

fn table(base: usize, m: &Mem) -> Option<usize> {
    m.ptr(base + RVA_KINDS).filter(|_| m.word(base + RVA_KINDS_COUNT) == Some(KINDS))
}

/// The middle of two numbers.
fn between(a: f32, b: f32) -> f32 {
    (a + b) * 0.5
}

/// How large a kind's drops are made, across and along (cm): a middle one.
fn size(entry: usize, m: &Mem) -> Option<[f32; 2]> {
    let [across, along, across_to, along_to] = listed_for::<4>(entry + SIZES, 0.5, m)?;
    Some([between(across, across_to), between(along, along_to)]).filter(|is| is.iter().all(|v| (0.01..100.0).contains(v)))
}

/// How the shaders are to draw drops of one size as more of a `rain` of another: (where, what). They are as
/// wide as they are far off, from nothing at the camera. And they have the shape of the rain's at every
/// speed: those are made in some shape and get longer with it, up to so many times, and so do these. All that
/// goes by how large the game draws its own. With a `step` they are some times as wide and as long, but for a
/// picture that stands still, and longer in slow rain, too ([`seen::soon`]). `fast`: they fall so many times as fast.
fn drawn(rain: &Rain, made: [f32; 2], step: Option<&seen::Step>, fast: f32) -> Option<[(usize, f32); 7]> {
    let fast = fast * rain.falls.times;
    let of = |o: usize| f32::from_bits(rain.own[o / 4]);
    let (at, near, own) = (of(DEPTH_COPY) * SEEN_AT, of(NEAR_COPY), rain.size);
    let times = step.map_or([1.0; 2], |s| [s.wide, s.long]);
    let wide = times[0] * own[0] * (near + (at * of(RISE_COPY)).min(1.0) * (1.0 - near)) / at;
    let long = times[1] / times[0] * own[1] / own[0] * made[0] / made[1];
    let [most, from, by] = step.and_then(|_| seen::soon(&rain.own)).unwrap_or(LONGER.map(of));
    let (from, by) = (from * fast, by / fast);
    let [most, from, by] = if by > 0.0 && most > 1.0 && most * long > 1.0 {
        let first = from + (1.0 / long - 1.0) / (by * (most - 1.0));
        [most * long, first, 1.0 / (from + 1.0 / by - first)]
    } else {
        [long, 0.0, 1.0]
    };
    let [still_wide, still_long] = seen::still(&rain.own, times, rain.falls.ever);
    let to = [(NEAR_COPY, 0.0), (RISE_COPY, wide / made[0]), (LONGER[0], most), (LONGER[1], from), (LONGER[2], by), still_wide, still_long];
    to.iter().all(|(_, v)| v.is_finite()).then_some(to)
}

// ------------------------------------------------------------------ on the game's thread

/// Right after the game kept its record of the rain, which is of that `kind` now (-1: none): the farther ones
/// are kept in the same way, as hard as it.
pub(super) fn keep(base: usize, kind: i32, keeps: impl Fn(i32, u8, *mut usize)) {
    kept(base, &TOLD, kind, keeps, &HERE);
}

/// Only while the table has what was put into it: one made anew has not, and neither has the shaders' copy
/// then, which is made with it.
fn kept(base: usize, told: &Told, kind: i32, keeps: impl Fn(i32, u8, *mut usize), m: &Mem) {
    let table = table(base, m);
    let falls = |i: usize| {
        let deep = told.deep[i].load(Ordering::Acquire);
        deep != 0 && told.like.load(Ordering::Acquire) as i32 == kind && table.is_some_and(|at| m.word(at + FREE[i].0 * KIND_LEN + DEPTH) == Some(deep))
    };
    keep_ours(base, &told.records, |i| if falls(i) { FREE[i].0 as i32 } else { -1 }, keeps, m);
}

/// In each frame, right after the game put its numbers where the thread that draws takes them, and while
/// that one still waits: how many of the farther ones come, and of the game's own no more than ever.
pub(super) fn frame(base: usize) {
    put_in(base, &TOLD, crate::slow::falls().times, &|area| highest(base, area), &HERE);
}

/// How high the highest thing in an area is (x and y from, x and y to), if that can be told.
type Highest<'a> = &'a dyn Fn([f32; 4]) -> Option<f32>;

fn highest(base: usize, [x, y, x_to, y_to]: [f32; 4]) -> Option<f32> {
    let at = TOLD.highest.load(Ordering::Acquire);
    HERE.ptr(base + RVA_WHOLE_MAP).filter(|_| at != 0 && HERE.word(base + RVA_MAP).is_some_and(|w| w as u8 == 1))?;
    // SAFETY: a function of the game's that only reads, known by its code, with the map it needs there.
    let is = unsafe { std::mem::transmute::<usize, unsafe extern "C" fn(f32, f32, f32, f32) -> f32>(at)(x, y, x_to, y_to) };
    is.is_finite().then_some(is)
}

/// `faster`: so many times as fast as by the game's speed all of it is to fall now.
fn put_in(base: usize, told: &Told, faster: f32, highest: Highest, m: &Mem) -> Option<()> {
    let ours = told.records.each_ref().map(|r| r.load(Ordering::Acquire));
    let on = told.on.load(Ordering::Acquire);
    let [quick, snow] = [&told.quick, &told.snow].map(|v| f32::from_bits(v.load(Ordering::Acquire)) * faster);
    let all_own = !on && quick == 1.0 && snow == 1.0;
    if all_own && ours == [0; FREE.len()] {
        return None;
    }
    let (table, frame) = (table(base, m)?, m.ptr(base + RVA_FRAME)?);
    let rains = m.ptr(base + RVA_RAINS);
    if let Some(kind) = rains.and_then(|at| m.word(at)).filter(|kind| *kind < KINDS) {
        told.near.store(kind, Ordering::Release);
    }
    let near = told.near.load(Ordering::Acquire) as usize;
    // How many times as fast as the game has it a kind falls.
    let times = |kind: usize| if kind == near { quick } else if SNOWS.contains(&kind) { snow } else { 1.0 };
    for (kind, falls) in [near].into_iter().chain(SNOWS).zip(&told.falls) {
        if times(kind) == 1.0 || kind >= KINDS as usize {
            continue;
        }
        let at = |i: usize| frame + kind * FRAME_LEN + FALLS.start + i * 4;
        let is = [m.word(at(0))?, m.word(at(1))?, m.word(at(2))?];
        // The game puts its own there in each frame, all three. Should it not, they are not taken as many times again. One
        // alone can be by chance what was put in for another before: a light snow's 6 m/s are a blizzard's at 60%.
        let still = is.iter().zip(falls).all(|(is, [_, put])| *is == put.load(Ordering::Acquire));
        for (i, [own, put]) in falls.iter().enumerate() {
            let is = if still { own.load(Ordering::Acquire) } else { is[i] };
            let to = (f32::from_bits(is) * times(kind)).to_bits();
            own.store(is, Ordering::Release);
            put.store(to, Ordering::Release);
            (m.write)(at(i), to);
        }
    }
    // They fall as the rain does, only faster, to the last one: a drop lies along its way.
    let like = told.like.load(Ordering::Acquire);
    let fast = told.fast.each_ref().map(|f| f32::from_bits(f.load(Ordering::Acquire)));
    if like < KINDS {
        for o in FALLS.step_by(4) {
            let is = f32::from_bits(m.word(frame + like as usize * FRAME_LEN + o)?);
            FREE.iter().zip(fast).for_each(|((kind, _), fast)| _ = (m.write)(frame + kind * FRAME_LEN + o, (is * fast).to_bits()));
        }
    }
    if all_own {
        return None;
    }
    let mut list = [0; MOST_ALL as usize];
    let list = &mut list[..m.word(base + RVA_LIST_COUNT)?.min(MOST_ALL) as usize];
    for (i, at) in list.iter_mut().enumerate() {
        *at = m.ptr(base + RVA_LIST + i * 8)?;
    }
    // In this order they get their places: the game's own first.
    list.sort_by_key(|at| ours.contains(at));
    // Longer for the rain farther off. With snow it is as long as that needs, and nothing is held.
    let longer = on && m.word(base + RVA_ROOM)? > OWN_ROOM;
    let place = |kind: usize| Place::of(base, frame + kind * FRAME_LEN, m);
    let two = |at: usize| Some(between(m.float(at)?, m.float(at + 4)?));
    let speed = |kind: usize| two(frame + kind * FRAME_LEN + FALLS.start);
    // What there is of the rain, for the farther ones: how much comes, how long a drop is there at the most, and how
    // high what it lands on is. And that for all of our snow.
    let (mut room, mut rain, mut life, mut ground, mut below) = (OWN_ROOM as f32, 0.0, 0.0, None, None);
    for (at, instead) in list.iter_mut().zip(&told.instead) {
        let record = *at;
        if super::powder::is_its(record) {
            continue; // what comes off a car is as much as it is
        }
        let (part, hard) = (m.float(record + PART)?, m.float(record + HARD)?);
        let about = m.word(record + FLAGS)? & 1 != 0;
        let kind = m.word(record + if about { COMES_WITH } else { 0 }).filter(|kind| *kind < KINDS)? as usize;
        let entry = table + kind * KIND_LEN;
        let comes = if part > 0.0 { come(entry, hard, m)? } else { 0.0 };
        let to = if let Some(i) = ours.iter().position(|ours| *ours == record) {
            // A part of what comes of the rain, for what comes of this kind, and more of it as it is there for less.
            let to = if on && rain > 0.0 && comes > 0.0 {
                let ground = match ground {
                    Some(ground) => ground,
                    None => *ground.insert(place(near)?.ground(highest)),
                };
                rain * f32::from_bits(told.part.load(Ordering::Acquire)) * fast[i] / NEARER * place(kind)?.more(ground, life, speed(kind)?, NEARER) / comes
            } else {
                0.0
            };
            if to.is_finite() { to } else { 0.0 }
        } else {
            let times = if about { 1.0 } else { times(kind) };
            let quicker = times != 1.0;
            // Of splashes about the camera so many times as many come, as each is over so much sooner then ([`seen`]).
            let (mut has, mut more) = (1.0, if about { faster } else { 1.0 });
            if comes > 0.0 && (longer || quicker) {
                let fills = if about {
                    SPLASH
                } else {
                    let (is, life) = (place(kind)?, two(entry + LIVES)?);
                    let on = if SNOWS.contains(&kind) {
                        // Asked for once, about the camera: beyond it would be a large area.
                        if below.is_none() {
                            below = Some(place(SNOWS[0])?.ground(highest));
                        }
                        below?
                    } else {
                        is.ground(highest)
                    };
                    if kind == near {
                        ground = Some(on);
                    }
                    if quicker {
                        more = is.more(on, life, speed(kind)?, times);
                    }
                    more * is.lasts(on, life, speed(kind)?, SPLASH / faster)
                };
                if longer {
                    let fills = comes * part * 1000.0 * fills;
                    has = (room / fills).min(1.0);
                    room = (room - fills).max(0.0);
                }
            }
            if Some(record) == rains {
                (rain, life) = (comes * part * more * has, two(entry + LIVES)?);
                told.held.store(has.to_bits(), Ordering::Release);
            }
            part * more * has
        };
        if to != part {
            for (i, word) in instead.0.iter().enumerate() {
                word.store(if i * 4 == PART { to.to_bits() } else { m.word(record + i * 4)? }, Ordering::Release);
            }
            *at = instead as *const Instead as usize;
        }
    }
    for (i, at) in list.iter().enumerate() {
        (m.write)(base + RVA_LIST + i * 8, *at as u32);
        (m.write)(base + RVA_LIST + i * 8 + 4, (*at as u64 >> 32) as u32);
    }
    Some(())
}

/// The box a kind falls in, in this frame: its middle, how wide, deep and high it is, and where those point.
struct Place {
    middle: [f32; 3],
    sides: [f32; 3],
    axes: [[f32; 3]; 3],
}

impl Place {
    fn of(base: usize, frame: usize, m: &Mem) -> Option<Place> {
        let three = |at: usize| Some([m.float(at)?, m.float(at + 4)?, m.float(at + 8)?]);
        let [Some(right), Some(ahead), Some(up)] = RVA_AXES.map(|at| three(base + at)) else { return None };
        Some(Place { middle: three(frame + MIDDLE)?, sides: three(frame + BOX)?, axes: [right, ahead, up] })
    }

    /// How high what drops land on is. That is below the feet of whoever looks: the highest thing may be a house beside
    /// him. And it is never below the sea.
    fn ground(&self, highest: Highest) -> f32 {
        let Place { middle, sides, axes } = self;
        let half = |i: usize| (0..3).map(|k| (axes[k][i] * sides[k]).abs()).sum::<f32>() * 0.5;
        let high = highest([middle[0] - half(0), middle[1] - half(1), middle[0] + half(0), middle[1] + half(1)]);
        let eyes = middle[2] - axes[1][2] * sides[1] * 0.5;
        high.unwrap_or(f32::MAX).max(0.0).min(eyes - STANDS)
    }

    /// How long a drop has its place in the list, taken together (s): until it is down, and then so long as a `splash`.
    /// One that leaves the box comes in again on the other side, so where it is out before it lands it is there for all
    /// its `life`. Worked out with some of them, made all over the box.
    fn lasts(&self, ground: f32, life: f32, speed: f32, splash: f32) -> f32 {
        let Place { middle, sides, axes } = self;
        let one = |n: usize| {
            let at = [n % SOME, n / SOME % SOME, n / SOME / SOME].map(|i| (i as f32 + 0.5) / SOME as f32 - 0.5);
            let over = middle[2] - ground + (0..3).map(|k| at[k] * sides[k] * axes[k][2]).sum::<f32>();
            let out = (0..3).map(|k| (0.5 + at[k] * axes[k][2].signum()) * sides[k] / axes[k][2].abs().max(1.0e-6)).fold(f32::MAX, f32::min);
            match over {
                _ if over <= 0.0 => 0.0,
                _ if over > out => life,
                _ => (over / speed).min(life) + splash,
            }
        };
        let all = SOME * SOME * SOME;
        (0..all).map(one).sum::<f32>() / all as f32
    }

    /// How many times as many have to come of what falls so many `times` as fast as it would, for as many to be in the
    /// air: as many where all of them land, and no more where none does.
    fn more(&self, ground: f32, life: f32, speed: f32, times: f32) -> f32 {
        let more = self.lasts(ground, life, speed / times, 0.0) / self.lasts(ground, life, speed, 0.0);
        if more.is_finite() { more.clamp(times.min(1.0), times.max(1.0)) } else { times }
    }
}

// ------------------------------------------------------------------ the worker's part

/// The rain that falls now, as the table and the shaders have it: with its light of now, blood or whatever, and with
/// the game's `own` numbers for how large it is drawn.
struct Rain {
    entry: usize,
    copy: Record,
    own: Record,
    size: [f32; 2],
    depth: f32,
    falls: Falls,
}

/// Makes the farther ones what they are to be, and says which of them fall.
pub(super) struct Showers {
    told: &'static Told,
    /// The program is the one known.
    pub(super) known: bool,
    /// What is in: which kind of rain, how many boxes there are to be, how well it is seen, and which of the boxes
    /// there are.
    is: Option<(u32, usize, u8, [bool; FREE.len()])>,
    /// The log has it that the game's own rain was held to what its list has room for.
    said: bool,
}

impl Default for Showers {
    fn default() -> Showers {
        Showers { told: &TOLD, known: false, is: None, said: false }
    }
}

impl Showers {
    /// At the start.
    pub(super) fn hook(&mut self, base: usize) {
        let is = |(at, long, sum): (usize, usize, u64)| {
            let mut code = vec![0u8; long];
            rd_all(base + at, &mut code) && fnv1a(&code) == sum
        };
        self.known = LIST_CODE.into_iter().all(is);
        let highest = HIGHEST_CODE.into_iter().all(is);
        self.told.highest.store(if highest { base + RVA_HIGHEST } else { 0 }, Ordering::Release);
        match (self.known, highest) {
            (true, true) => tracing::info!("snow: rain can fall farther off"),
            (true, false) => tracing::warn!("snow: rain can fall farther off, but is not held to the game's own high up in the air: other code"),
            _ => tracing::warn!("snow: rain falls no farther off than the game has it: other code"),
        }
    }

    /// How fast all rain is to fall, by the choice in the menu; at each look.
    pub(super) fn quick(&self, choice: u8) {
        self.told.quick.store(QUICK[usize::from(choice).min(QUICK.len() - 1)].to_bits(), Ordering::Release);
    }

    /// How fast our snow is to fall, by the choice in the menu; None: none of it falls any more.
    pub(super) fn snow(&self, choice: Option<u8>) {
        let to = choice.map_or(1.0, |choice| SNOW_QUICK[usize::from(choice).min(SNOW_QUICK.len() - 1)]);
        self.told.snow.store(to.to_bits(), Ordering::Release);
    }

    /// At each look while no snow of ours falls, after that of the rain near the camera (`near`); `choice` and how well
    /// it is `seen`, both in the menu, and whether kinds of ours `can` be kept.
    /// Whether it is to rain farther off: then the list has to be longer, in dry weather already.
    pub(super) fn look(&mut self, base: usize, [choice, seen]: [u8; 2], near: &seen::Rain, can: bool, m: &Mem, words: Words) -> bool {
        let n = usize::from(choice).min(FAR.len());
        if n == 0 || !can || !self.known {
            self.none();
            return false;
        }
        self.told.on.store(true, Ordering::Release);
        // The rain that falls, or the last one: so all is right when it begins again, whatever changed since.
        let now = m.ptr(base + RVA_RAINS).and_then(|at| m.word(at)).filter(|kind| *kind < KINDS);
        let (Some(kind), Some(_)) = (now.or(self.is.map(|is| is.0)), table(base, m)) else { return true };
        if self.told.like.load(Ordering::Acquire) != kind {
            self.off();
            self.told.like.store(kind, Ordering::Release);
        }
        self.told.part.store(PARTS[n - 1].to_bits(), Ordering::Release);
        let rain = rain(base, kind as usize, near, m, words);
        let step = seen::step(seen);
        let made: [Option<String>; FREE.len()] = std::array::from_fn(|i| {
            let made = rain.as_ref().filter(|_| i < n).and_then(|rain| self.same(base, i, boxes(n, rain.depth)[i], rain, step, m, words));
            if made.is_none() {
                self.told.deep[i].store(0, Ordering::Release);
            }
            made
        });
        let is = (kind, n, seen, made.each_ref().map(Option::is_some));
        if self.is.replace(is) != Some(is) {
            let own = rain.map_or_else(|| "not as known".to_owned(), |r| format!("{:.2} x {:.2} cm, up to {:.0} m", r.size[0], r.size[1], r.depth));
            let boxes: Vec<String> = made.into_iter().flatten().collect();
            let missing = if boxes.len() < n { "; another kind is not as known" } else { "" };
            tracing::info!(
                "snow: rain up to {:.0} m: beside the game's own of kind {kind} ({own}) {:.2} of it in each of {} more boxes{}, seen {} ({} times as wide and {} as long){missing}",
                FAR[n - 1], PARTS[n - 1], boxes.len(), boxes.concat(), seen::word(seen), step.map_or(1.0, |s| s.wide), step.map_or(1.0, |s| s.long)
            );
        }
        let held = f32::from_bits(self.told.held.load(Ordering::Acquire));
        if held < 1.0 && !std::mem::replace(&mut self.said, true) {
            tracing::info!("snow: the game's own list has room for {held:.2} of the rain near the camera now, and no more comes with the longer one");
        }
        true
    }

    /// Makes the drops of one of the free kinds more of that rain, in a box so deep, and lets them fall: what
    /// they are, for the log. While anything of it changes none falls. None: something is not as known.
    fn same(&self, base: usize, i: usize, deep: f32, rain: &Rain, step: Option<&seen::Step>, m: &Mem, words: Words) -> Option<String> {
        let (kind, name) = FREE[i];
        let at = table(base, m)? + kind * KIND_LEN;
        come(at, 1.0, m).filter(|v| *v > 0.0 && m.word(at) == Some(name))?;
        let made = size(at, m)?;
        let fast = NEARER * deep / rain.depth;
        let drawn = drawn(rain, made, step, fast)?;
        // The names of its pictures, as the game has loaded only the rain's, and what else it reads there in
        // each frame. But no more splashes about the camera come with it.
        let mut entry = vec![(at + DEPTH, deep.to_bits())];
        for o in LIKE_OURS.into_iter().flat_map(|o| o.step_by(4)) {
            let is = m.word(rain.entry + o)?;
            entry.push((at + o, if o == SPLASHES { is & !0xFF } else { is }));
        }
        entry.retain(|(at, v)| m.word(*at) != Some(*v));
        // And all the shaders know of the rain.
        let mut want = rain.copy;
        let lives = f32::from_bits(want[LONGEST.0 / 4]).min(LONGEST.1);
        for (o, v) in drawn.into_iter().chain([(DEPTH_COPY, deep), (LONGEST.0, lives)]) {
            want[o / 4] = v.to_bits();
        }
        let is = words(kind, &[])?;
        let copy: Vec<(usize, u32)> = (0..RECORD / 4).filter(|i| is[*i] != want[*i]).map(|i| (i * 4, want[i])).collect();
        if !entry.is_empty() || !copy.is_empty() {
            self.told.deep[i].store(0, Ordering::Release);
            if !entry.into_iter().all(|(at, v)| (m.write)(at, v)) || !copy.is_empty() && words(kind, &copy) != Some(want) {
                return None;
            }
        }
        self.told.fast[i].store(fast.to_bits(), Ordering::Release);
        self.told.deep[i].store(deep.to_bits(), Ordering::Release);
        let [_, (_, rise), (_, most), ..] = drawn;
        Some(format!(", {deep:.0} m of kind {kind} ({:.2} x {:.2} cm, {:.2} wide at 20 m, up to {most:.1} times as long, {fast:.1} times as fast)", made[0], made[1], made[0] * (rise * 20.0).min(1.0)))
    }

    /// It is to rain farther off.
    pub(super) fn on(&self) -> bool {
        self.is.is_some()
    }

    /// None falls any more, and nothing is held.
    pub(super) fn none(&mut self) {
        self.told.on.store(false, Ordering::Release);
        self.off();
        if self.is.take().is_some() {
            tracing::info!("snow: no rain farther off than the game's own any more");
        }
    }

    fn off(&self) {
        self.told.deep.iter().for_each(|deep| deep.store(0, Ordering::Release));
    }
}

/// The rain of that kind; None: it is not as known.
fn rain(base: usize, kind: usize, near: &seen::Rain, m: &Mem, words: Words) -> Option<Rain> {
    let entry = table(base, m)? + kind * KIND_LEN;
    m.word(entry).filter(|name| RAINS.contains(name))?;
    let depth = m.float(entry + DEPTH).filter(|d| (1.0..=DEEPEST).contains(d))?;
    let copy = words(kind, &[]).filter(|c| c[DEPTH_COPY / 4] == depth.to_bits() && c[DOES / 4] & 1 != 0)?;
    Some(Rain { entry, copy, own: near.own(kind, &copy), size: size(entry, m)?, depth, falls: near.falls })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{CHOICES, RAIN_FAR, RAIN_QUICK};
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;

    const AT: usize = 0x1_4000_0000;
    const TABLE: usize = 0x2_0000_0000;
    const KEYS: usize = 0x3_0000_0000;
    const FRAME: usize = 0x4_0000_0000;
    const RECORDS: usize = 0x5_0000_0000;
    const RVA_ALL: usize = 0x9E6_FEC8;
    const RVA_ALL_COUNT: usize = 0x9E6_FFC8;
    const RATE: usize = 0x98;
    const SPEED: usize = 0x60;
    const WIND: usize = 0x1F0;
    /// In a record: how strong the rain is, how far its splashes come, how long it stays (s), and the one of the
    /// splashes that comes with it.
    const THIRD: usize = 0x0C;
    const REACH: usize = 0x24;
    const LEFT: usize = 0x28;
    const SECOND: usize = 0x30;
    /// How high what the camera sees is for each metre off, and how wide for that.
    const SEES: [f32; 2] = [0.9326, 1.7778];

    /// The kinds with the game's own numbers: name, depth, near and rise, by how much longer, how long one is
    /// there, what comes of one, and the lists: how large, how many, how fast, how far with the wind.
    type Sizes = &'static [(f32, [f32; 4])];
    type Pairs = &'static [(f32, [f32; 2])];
    type Ones = &'static [(f32, [f32; 1])];
    struct Has(usize, u32, f32, [f32; 2], [f32; 3], [f32; 2], [i32; 4], Sizes, Ones, Pairs, Ones);
    const HAIL: usize = 4;
    const STORM: usize = 5;
    const RAINING: [usize; 4] = [2, STORM, 6, 11];
    const ALL: [Has; 8] = [
        Has(2, 0x349F_6E21, 5.0, [1.0, 1.0 / 3.0], [1.0, 0.0, 0.0], [3.0, 6.0], [15, -1, -1, -1], &[(0.0, [0.01, 0.1, 0.2, 5.0])], &[(0.0, [3.0])], &[(0.0, [5.0, 6.0])], &[(0.0, [1.0])]),
        Has(STORM, 0xE947_723D, 20.0, [0.666, 1.0 / 3.0], [90.0, 3.0, 1.0 / 6.3], [3.0, 6.0], [18, 21, 20, 19],
            &[(0.0, [0.29, 0.2, 0.3, 0.21]), (0.5, [0.3, 0.21, 0.333, 0.23]), (1.0, [0.3, 0.21, 0.396, 0.275])],
            &[(0.0, [0.0]), (0.01, [1.0]), (0.3, [3.0]), (0.5, [10.0]), (1.0, [30.0])], &[(0.0, [3.0, 4.0]), (0.5, [5.0, 6.0]), (1.0, [6.0, 7.5])], &[(0.0, [0.0]), (1.0, [0.75])]),
        Has(6, 0x2495_C7B4, 19.0, [0.135, 0.2], [1.0, 7.5, 1.0 / 67.5], [3.0, 6.0], [22, -1, -1, -1], &[(0.0, [0.3, 5.0, 0.4, 10.0])], &[(0.0, [4.3])], &[(0.0, [3.0, 6.0])], &[(0.0, [0.25])]),
        Has(11, 0xF469_8119, 15.0, [0.0, 5.0], [1.0, 0.0, 0.0], [2.27, 3.33], [25, -1, -1, -1], &[(0.0, [0.5, 15.0, 1.0, 25.0])], &[(0.0, [5.0])], &[(0.0, [5.0, 6.0])], &[(0.0, [1.0])]),
        Has(HAIL, 0x62F8_544C, 27.0, [1.0, 1.0 / 3.0], [1.0, 0.0, 0.0], [3.0, 6.0], [-1; 4], &[(0.0, [0.7, 0.7, 3.7, 3.7])], &[(0.0, [1.75])], &[(0.0, [6.9, 9.9])], &[(0.0, [1.0])]),
        Has(3, 0x5F2D_3EF0, 15.0, [1.0, 8.4e6], [1.0, 0.0, 0.0], [0.8, 1.5], [-1; 4], &[(0.0, [3.5, 3.5, 4.0, 4.0])], &[(0.0, [0.3])], &[(0.0, [5.0, 6.0])], &[(0.0, [1.0])]),
        Has(13, 0x1396_FA50, 15.0, [1.0, 8.4e6], [1.0, 0.0, 0.0], [1.7, 2.1], [-1; 4], &[(0.0, [5.0, 3.5, 6.0, 4.6])], &[(0.0, [0.3])], &[(0.0, [0.0, 0.0])], &[(0.0, [1.0])]),
        Has(14, 0xB46D_48C2, 15.0, [1.0, 8.4e6], [1.0, 0.0, 0.0], [3.0, 4.0], [-1; 4], &[(0.0, [5.0, 5.0, 8.0, 8.0])], &[(0.0, [0.3])], &[(0.0, [0.0, 0.0])], &[(0.0, [1.0])]),
    ];

    /// What the weather asks for: which rain, how hard, how strong, how much of it, and whether a gust blows.
    #[derive(Clone, Copy)]
    struct Asks(i32, f32, f32, f32, bool);

    /// The game as far as it is read and written here.
    struct World {
        words: RefCell<HashMap<usize, u32>>,
        copies: RefCell<Vec<Record>>,
        told: &'static Told,
        /// How many words we put into the table and the copies; they are ours to put only while this is so.
        puts: Cell<u32>,
        looks: Cell<bool>,
        records: Cell<usize>,
        /// Where the camera is, how far it looks up (rad), how hard the wind blows, and how high the highest thing is.
        eyes: Cell<[f32; 3]>,
        up: Cell<f32>,
        wind: Cell<f32>,
        highest: Cell<Option<f32>>,
        hail: Cell<Option<f32>>,
        falls: Cell<Falls>,
    }

    impl World {
        fn new(room: u32) -> World {
            let w = World {
                words: RefCell::default(), copies: RefCell::default(), told: Box::leak(Box::new(Told::new())), puts: Cell::new(0), looks: Cell::new(false), records: Cell::new(0),
                eyes: Cell::new([100.0, -50.0, 4.7]), up: Cell::new(-0.06), wind: Cell::new(6.0), highest: Cell::new(Some(40.0)), hail: Cell::new(None), falls: Cell::default(),
            };
            w.set(AT + RVA_ROOM, room);
            w.set(AT + RVA_ALL_COUNT, 0);
            [RVA_RAINS, 0x9E6_FE78, 0x9E6_FE80].iter().for_each(|at| w.set_ptr(AT + at, 0));
            w.set_ptr(AT + RVA_FRAME, FRAME);
            w.table();
            w
        }
        /// The table and the shaders' copy of it, as the game makes them.
        fn table(&self) {
            self.set(AT + RVA_KINDS_COUNT, KINDS);
            self.set_ptr(AT + RVA_KINDS, TABLE);
            *self.copies.borrow_mut() = (0..KINDS as usize).map(|k| std::array::from_fn(|i| (k * 0x1000 + i) as u32)).collect();
            for kind in 0..KINDS as usize {
                let at = TABLE + kind * KIND_LEN;
                (0..KIND_LEN).step_by(4).for_each(|o| self.set(at + o, 0));
                LIKE_OURS.into_iter().flat_map(|o| o.step_by(4)).for_each(|o| self.set(at + o, (kind << 16 | o) as u32));
                self.set(at + SPLASHES, u32::from(kind == STORM) | 0x100);
                // Of the splashes only what makes them blood is looked at.
                let copy = &mut self.copies.borrow_mut()[kind];
                [0x00, 0x04, 0x08, 0x0C].iter().for_each(|o| copy[o / 4] = u32::MAX);
                [0x6C, 0xB8, 0xC0, 0xD0].iter().for_each(|o| copy[o / 4] = 0.01f32.to_bits());
                // And by how much wider and longer it is while the game stands still.
                let still = if kind == STORM { [4.0f32, 0.1] } else { [1.0; 2] };
                [0x108, 0x10C].iter().zip(still).for_each(|(o, v)| copy[o / 4] = v.to_bits());
            }
            for Has(kind, name, depth, [near, rise], longer, lives, comes, sizes, rates, speeds, wind) in &ALL {
                let at = TABLE + kind * KIND_LEN;
                self.set(at, *name);
                self.put(at + DEPTH, *depth);
                lives.iter().enumerate().for_each(|(i, v)| self.put(at + LIVES + i * 4, *v));
                self.put(at + 0x220, 30.0);
                self.put(at + 0x224, 0.3);
                self.list(at + SIZES, sizes);
                self.list(at + RATE, rates);
                self.list(at + SPEED, speeds);
                self.list(at + WIND, wind);
                let copy = &mut self.copies.borrow_mut()[*kind];
                for (o, v) in [(DEPTH_COPY, *depth), (NEAR_COPY, *near), (RISE_COPY, *rise), (0x20, lives[0]), (LONGEST.0, lives[1])].into_iter().chain(LONGER.into_iter().zip(*longer)) {
                    copy[o / 4] = v.to_bits();
                }
                comes.iter().enumerate().for_each(|(i, v)| copy[i] = *v as u32);
                copy[DOES / 4] = 9;
            }
        }
        fn list<const N: usize>(&self, at: usize, of: &[(f32, [f32; N])]) {
            let keys = KEYS + (at - TABLE) * 0x10;
            self.set_ptr(at, keys);
            self.set(at + 8, of.len() as u32 | 7 << 16);
            for (i, (x, v)) in of.iter().enumerate() {
                self.put(keys + i * 0x20, *x);
                (0..4).for_each(|k| self.put(keys + i * 0x20 + 0x10 + k * 4, *v.get(k).unwrap_or(&0.0)));
            }
        }
        fn set(&self, at: usize, v: u32) {
            self.words.borrow_mut().insert(at, v);
        }
        fn set_ptr(&self, at: usize, v: usize) {
            self.set(at, v as u32);
            self.set(at + 4, (v >> 32) as u32);
        }
        fn put(&self, at: usize, v: f32) {
            self.set(at, v.to_bits());
        }
        /// A word of the game's, or of the records we have in place of its own.
        fn word(&self, at: usize) -> Option<u32> {
            let ours = self.told.instead.as_ptr() as usize;
            match self.words.borrow().get(&at) {
                None if (ours..ours + size_of_val(&self.told.instead)).contains(&at) => Some(self.told.instead[(at - ours) / RECORD_LEN].0[(at - ours) % RECORD_LEN / 4].load(Ordering::Acquire)),
                is => is.copied(),
            }
        }
        fn float(&self, at: usize) -> f32 {
            f32::from_bits(self.word(at).unwrap())
        }
        fn ptr(&self, at: usize) -> usize {
            self.word(at).unwrap() as usize | (self.word(at + 4).unwrap() as usize) << 32
        }
        fn is_there(&self, i: usize) -> bool {
            self.told.records[i].load(Ordering::Acquire) != 0
        }
        /// Runs something of ours. In the table and the copies it may write only to a kind that does not fall.
        fn run<T>(&self, f: impl FnOnce(&Mem, Words) -> T) -> T {
            let falls = |kind: usize| FREE.iter().position(|k| k.0 == kind).map(|i| self.told.deep[i].load(Ordering::Acquire) != 0);
            let write = |at: usize, v: u32| {
                if (TABLE..TABLE + KINDS as usize * KIND_LEN).contains(&at) {
                    assert!(self.looks.get() && falls((at - TABLE) / KIND_LEN) == Some(false), "{at:#x}");
                    self.puts.set(self.puts.get() + 1);
                }
                assert!(self.word(at).is_some_and(|is| is != v) || !self.looks.get(), "{at:#x} is {v:#x} already");
                self.set(at, v);
                true
            };
            f(&Mem { read: &|at| self.word(at), write: &write, byte: &|_, _| unreachable!() }, &|kind, put| {
                assert!(put.is_empty() || falls(kind) == Some(false), "{kind}");
                self.puts.set(self.puts.get() + put.len() as u32);
                self.words_of(kind, put)
            })
        }
        fn words_of(&self, kind: usize, put: &[(usize, u32)]) -> Option<Record> {
            let copy = &mut self.copies.borrow_mut()[kind];
            put.iter().for_each(|(at, v)| copy[at / 4] = *v);
            Some(*copy)
        }
        /// The worker's look, where rain is to be seen as the game has it.
        fn look(&self, showers: &mut Showers, choice: u8) -> bool {
            self.look_at(showers, [choice, 0], &seen::Rain::default())
        }
        /// The same with rain that is seen better, and what was made of it near the camera.
        fn look_at(&self, showers: &mut Showers, to: [u8; 2], near: &seen::Rain) -> bool {
            self.looks.set(true);
            let is = self.run(|m, words| showers.look(AT, to, near, true, m, words));
            self.looks.set(false);
            is
        }
        /// The look at the rain near the camera that comes before it: blood or not, and how well it is seen.
        fn near(&self, near: &mut seen::Rain, to: (bool, u8)) {
            let read = |at: usize| self.word(at);
            near.falls = self.falls.get();
            near.look(AT, to, 1, &Mem { read: &read, write: &|_, _| false, byte: &|_, _| false }, |kind, put| self.words_of(kind, put));
        }

        /// The game's function that keeps a record: made with the first drops, gone 5 s after the last.
        fn keeps(&self, passed: f32, Asks(_, hard, third, part, _): Asks, kind: i32, begins: u8, record: *mut usize) {
            // SAFETY: the test's own place for a record, or one of ours.
            let record = unsafe { &mut *record };
            let all = |i: usize| AT + RVA_ALL + i * 8;
            let n = self.word(AT + RVA_ALL_COUNT).unwrap() as usize;
            if kind < 0 {
                assert!(*record != 0, "asked for what is not there");
                self.put(*record + PART, 0.0);
                self.put(*record + LEFT, self.float(*record + LEFT) - passed);
                if self.float(*record + LEFT) < 0.0 {
                    let gone = [*record, self.ptr(*record + SECOND)];
                    let left: Vec<usize> = (0..n).map(|i| self.ptr(all(i))).filter(|at| !gone.contains(at)).collect();
                    left.iter().enumerate().for_each(|(i, at)| self.set_ptr(all(i), *at));
                    self.set(AT + RVA_ALL_COUNT, left.len() as u32);
                    *record = 0;
                }
                return;
            }
            let new = || {
                let (at, n) = (RECORDS + self.records.get() * 0x40, self.word(AT + RVA_ALL_COUNT).unwrap());
                self.records.set(self.records.get() + 1);
                (0..RECORD_LEN).step_by(4).for_each(|o| self.set(at + o, 0));
                self.set(at + COMES_WITH, u32::MAX);
                self.set_ptr(all(n as usize), at);
                self.set(AT + RVA_ALL_COUNT, n + 1);
                at
            };
            assert_eq!(begins == 1, *record == 0);
            if *record == 0 {
                *record = new();
            }
            let entry = TABLE + kind as usize * KIND_LEN;
            self.set(*record, kind as u32);
            [(PART, part), (HARD, hard), (THIRD, third), (LEFT, 5.0)].iter().for_each(|(o, v)| self.put(*record + o, *v));
            if self.word(entry + SPLASHES).unwrap() as u8 == 1 {
                if self.ptr(*record + SECOND) == 0 {
                    self.set_ptr(*record + SECOND, new());
                }
                let second = self.ptr(*record + SECOND);
                self.set(second, 18);
                self.set(second + FLAGS, 1);
                self.set(second + COMES_WITH, kind as u32);
                [(PART, part), (HARD, hard * 0.3), (THIRD, third), (REACH, 30.0)].iter().for_each(|(o, v)| self.put(second + o, *v));
            }
        }

        /// A frame of the game, so long after the last (ms): how many drops of each kind it makes, in the order in
        /// which they get their places. `ours`: with all we do in it.
        fn frame(&self, ms: f32, asks: Asks, ours: bool) -> Vec<(u32, i32)> {
            let Asks(kind, _, third, _, gusty) = asks;
            let keep = |asks: Asks, rva: usize, kind: i32| {
                let mut record = self.ptr(AT + rva);
                if kind >= 0 || record != 0 {
                    self.keeps(ms / 1000.0, asks, kind, u8::from(record == 0), &mut record);
                    self.set_ptr(AT + rva, record);
                }
            };
            keep(asks, RVA_RAINS, kind);
            if ours {
                self.run(|m, _| kept(AT, self.told, kind, |kind, begins, record| self.keeps(ms / 1000.0, asks, kind, begins, record), m));
            }
            let hail = self.hail.get();
            keep(Asks(0, hail.unwrap_or(0.0), third, 1.0, false), 0x9E6_FE78, if hail.is_some() { HAIL as i32 } else { -1 });
            keep(Asks(0, 1.0, third, if gusty { 0.5 } else { 0.0 }, false), 0x9E6_FE80, kind);
            // Its numbers for this frame.
            let (sin, cos) = self.up.get().sin_cos();
            let axes = [[1.0, 0.0, 0.0], [0.0, cos, sin], [0.0, -sin, cos]];
            RVA_AXES.iter().zip(axes).for_each(|(at, axis)| (0..3).for_each(|i| self.put(AT + at + i * 4, axis[i])));
            for kind in 0..KINDS as usize {
                let (entry, at) = (TABLE + kind * KIND_LEN, FRAME + kind * FRAME_LEN);
                let deep = self.float(entry + DEPTH);
                (0..3).for_each(|i| self.put(at + MIDDLE + i * 4, self.eyes.get()[i] + axes[1][i] * deep * 0.5));
                [deep * SEES[0] * SEES[1], deep, deep * SEES[0]].iter().enumerate().for_each(|(i, v)| self.put(at + BOX + i * 4, *v));
                let [from, to] = self.run(|m, _| listed_for::<2>(entry + SPEED, third, m)).unwrap_or_default();
                let [far] = self.run(|m, _| listed_for::<1>(entry + WIND, (self.wind.get() / 12.0).min(1.0), m)).unwrap_or_default();
                [from, to, far].iter().enumerate().for_each(|(i, v)| self.put(at + FALLS.start + i * 4, *v));
            }
            let n = self.word(AT + RVA_ALL_COUNT).unwrap() as usize;
            self.set(AT + RVA_LIST_COUNT, n as u32);
            (0..n * 8).step_by(4).for_each(|o| self.set(AT + RVA_LIST + o, self.word(AT + RVA_ALL + o).unwrap()));
            if ours {
                self.run(|m, _| put_in(AT, self.told, self.falls.get().times, &|_| self.highest.get(), m));
            }
            // What makes the drops.
            let made = |at: usize| {
                let word = |o: usize| self.word(at + o).unwrap();
                let of = if word(FLAGS) & 1 != 0 { word(COMES_WITH) } else { word(0) } as usize;
                let comes = self.run(|m, _| come(TABLE + of * KIND_LEN, self.float(at + HARD), m)).unwrap_or(0.0);
                (word(0), (ms * comes * self.float(at + PART)) as i32)
            };
            (0..n).map(|i| made(self.ptr(AT + RVA_LIST + i * 8))).collect()
        }
        /// How many times as fast as the rain a farther kind falls: by how much deeper its box is.
        fn faster(&self, kind: usize, rain: usize) -> f32 {
            NEARER * self.deep(kind)[0] / self.deep(rain)[0]
        }
        /// The depth of a kind's box in the table and for the shaders.
        fn deep(&self, kind: usize) -> [f32; 2] {
            [self.float(TABLE + kind * KIND_LEN + DEPTH), f32::from_bits(self.copies.borrow()[kind][DEPTH_COPY / 4])]
        }
        /// All of the game's own that is there: every word but those of the kinds nothing asks for.
        fn own(&self) -> (Vec<(usize, u32)>, Vec<Record>) {
            let free = |at: usize| FREE.iter().any(|(kind, _)| [(TABLE + kind * KIND_LEN, KIND_LEN), (FRAME + kind * FRAME_LEN, FRAME_LEN)].iter().any(|(from, len)| (*from..from + len).contains(&at)));
            let mut all: Vec<(usize, u32)> = self.words.borrow().iter().map(|(at, v)| (*at, *v)).filter(|(at, _)| !free(*at)).collect();
            all.sort_unstable();
            (all, self.copies.borrow().iter().enumerate().filter(|(kind, _)| FREE.iter().all(|k| k.0 != *kind)).map(|(_, c)| *c).collect())
        }
    }

    fn showers(w: &World) -> Showers {
        Showers { told: w.told, known: true, ..Showers::default() }
    }

    const LONG: u32 = 0x1_0000;
    const RAIN: Asks = Asks(STORM as i32, 0.6, 0.5, 1.0, false);

    /// The snow's light is for none of the kinds the farther rain is made of: with it that is white, and
    /// looks like snow (as in 0.9.0).
    #[test]
    fn farther_rain_has_not_the_light_of_snow() {
        let tail = crate::snow::patch::FLAKES.tail;
        // v_bfe_u32 v82, which, v12, 1: the number is which kinds.
        let at = tail.windows(8).position(|w| w == [0x52, 0, 0x48, 0xD5, 0xFF, 0x18, 0x06, 0x02]).unwrap() + 8;
        let lit = u32::from_le_bytes(tail[at..at + 4].try_into().unwrap());
        assert!(lit & 1 << 4 != 0 && FREE.iter().all(|(kind, _)| lit & 1 << kind == 0));
    }

    /// Nothing that falls is taken for the quad on which the sky is drawn, and none of its records holds the sky's numbers.
    #[test]
    fn no_rain_or_snow_is_the_skys() {
        use crate::snow::patch::{SKY_BLOCKS, SKY_KINDS, SKY_LAYER};
        assert!(FREE.iter().map(|k| k.0).chain(RAINING).chain(SNOWS).all(|kind| SKY_KINDS >> kind & 1 == 0 && !SKY_BLOCKS.contains(&kind)));
        assert!(SKY_BLOCKS.iter().all(|k| SKY_KINDS >> k & 1 == 0) && SKY_LAYER + 4 <= FRAME_LEN);
    }

    /// What the menu says is how far the deepest box goes, and each is deeper than the game's own.
    #[test]
    fn the_choices_are_what_the_menu_says() {
        let menu = &CHOICES[RAIN_FAR];
        let said: Vec<String> = std::iter::once(20.0).chain(FAR).map(|m: f32| format!("{m:.0} m")).collect();
        assert_eq!((menu.choices.to_vec(), menu.choices[usize::from(menu.default)]), (said.iter().map(String::as_str).collect(), "60 m"));
        let deep = |n: usize, own: f32| boxes(n, own).map(|d| d.round() as i32);
        assert_eq!([1, 2, 3].map(|n| deep(n, 20.0)), [[40, 0, 0], [60, 35, 0], [90, 55, 33]]);
        assert_eq!([deep(3, 5.0), deep(1, 15.0)], [[90, 34, 13], [40, 0, 0]]);
        assert!(PARTS.iter().enumerate().all(|(i, p)| (0.2..=0.35).contains(p) && p * (i as f32 + 1.0) < 1.0));
        // None of the kinds is the snow's, so the one can go over into the other.
        let snows = super::super::flakes::BEYOND.map(|k| k.0);
        assert!(FREE.iter().all(|(kind, _)| !snows.contains(kind) && *kind != super::super::SNOW_RECORD));
    }

    /// With 20 m not one word is another than the game's, and nothing is asked of it.
    #[test]
    fn twenty_metres_is_the_games_own() {
        let (w, plain) = (World::new(OWN_ROOM), World::new(OWN_ROOM));
        let mut s = showers(&w);
        for t in 0..600 {
            let asks = Asks(if t < 200 { STORM as i32 } else { -1 }, t as f32 / 200.0, 0.5, 1.0, t % 90 > 60);
            if t % 30 == 0 {
                assert!(!w.look(&mut s, 0));
            }
            assert_eq!(w.frame(16.0, asks, true), plain.frame(16.0, asks, false));
        }
        assert_eq!((w.words.into_inner(), w.copies.into_inner()), (plain.words.into_inner(), plain.copies.into_inner()));
        assert_eq!(w.puts.get(), 0);
    }

    /// Each rain, however hard and with each choice: of the game's own nothing is another than ever, and as much of
    /// it comes. Beyond it comes a part of that, in boxes as deep as they should be, which falls as many times as fast,
    /// and goes as many times as far with the wind, as its box is deeper; and as many times as much of it.
    #[test]
    fn near_the_camera_nothing_changes_and_beyond_it_rains() {
        for kind in RAINING {
            for n in 1..=3 {
                for (hard, part) in [(0.005, 1.0), (0.1, 1.0), (0.3, 0.7), (0.62, 1.0)] {
                    let (w, plain) = (World::new(LONG), World::new(LONG));
                    let mut s = showers(&w);
                    let asks = Asks(kind as i32, hard, 0.4, part, false);
                    assert!(w.look(&mut s, n as u8) && w.puts.get() == 0, "dry");
                    assert_eq!(w.frame(100.0, asks, true), plain.frame(100.0, asks, false), "not before the next look");
                    assert!(w.look(&mut s, n as u8));
                    let (now, was) = (w.frame(100.0, asks, true), plain.frame(100.0, asks, false));
                    let own = was.len();
                    assert_eq!((&now[..own], now.len()), (&was[..], own + n), "{kind} {n} {hard}");
                    let far: Vec<(u32, i32)> = now[own..].to_vec();
                    for (i, (free, _)) in FREE.into_iter().enumerate().take(n) {
                        let comes = far.iter().find(|f| f.0 == free as u32).unwrap().1;
                        assert_eq!(w.deep(free), [boxes(n, plain.deep(kind)[0])[i]; 2]);
                        let fast = w.faster(free, kind);
                        assert!((comes as f32 - was[0].1 as f32 * PARTS[n - 1] * fast).abs() <= 1.01 + PARTS[n - 1] * fast, "{kind} {n} {hard}: {comes} of {}", was[0].1);
                        let of = |kind: usize, fast: f32| FALLS.step_by(4).map(|o| fast * w.float(FRAME + kind * FRAME_LEN + o)).collect::<Vec<_>>();
                        assert_eq!(of(free, 1.0), of(kind, fast));
                        // What it looks like and what comes of it are the rain's, but no splashes about the camera.
                        for o in LIKE_OURS.into_iter().flat_map(|o| o.step_by(4)) {
                            let (is, rain) = (w.word(TABLE + free * KIND_LEN + o).unwrap(), w.word(TABLE + kind * KIND_LEN + o).unwrap());
                            assert_eq!(is, if o == SPLASHES { rain & !0xFF } else { rain }, "{o:#x}");
                        }
                        let copies = w.copies.borrow();
                        let others = (0..RECORD).step_by(4).filter(|o| copies[free][o / 4] != copies[kind][o / 4]).collect::<Vec<_>>();
                        assert!(others.iter().all(|o| [DEPTH_COPY, NEAR_COPY, RISE_COPY, LONGEST.0].contains(o) || LONGER.contains(o)), "{others:x?}");
                        let [is, rain] = [free, kind].map(|k| f32::from_bits(copies[k][LONGEST.0 / 4]));
                        assert_eq!(is, rain.min(5.0), "no longer than the game keeps its record");
                    }
                    // The records of ours come last in the game's list; all else is as in a game without them.
                    let but = |of: &World| {
                        let (all, copies) = of.own();
                        let lists = [(AT + RVA_LIST, 0x100), (AT + RVA_LIST_COUNT, 4), (AT + RVA_ALL, 0x100), (AT + RVA_ALL_COUNT, 4)];
                        let ours: Vec<usize> = w.told.records.iter().map(|r| r.load(Ordering::Acquire)).collect();
                        let own = |at: usize| lists.iter().all(|(from, len)| !(*from..from + len).contains(&at)) && ours.iter().all(|r| !(*r..r + RECORD_LEN).contains(&at));
                        (all.into_iter().filter(|(at, _)| *at < RECORDS && own(*at)).collect::<Vec<_>>(), copies)
                    };
                    let (mut is, mut was) = (but(&w), but(&plain));
                    // Where the gust's record is goes by how many were made before it.
                    [&mut is.0, &mut was.0].iter_mut().for_each(|all| all.retain(|(at, _)| *at != AT + 0x9E6_FE80));
                    assert_eq!(is, was, "{kind} {n} {hard}");
                    // Another look finds all as it is.
                    let puts = w.puts.get();
                    assert!(w.look(&mut s, n as u8) && w.puts.get() == puts && w.frame(100.0, asks, true) == now);
                }
            }
        }
    }

    /// Through weathers, choices and worlds at random, beside a game without ours: at every moment just as much
    /// comes of its own, and what comes of ours is a part of the very rain that falls.
    #[test]
    fn it_is_right_at_every_moment() {
        let (w, plain) = (World::new(LONG), World::new(LONG));
        let mut s = showers(&w);
        let mut dice = 11u32;
        let mut roll = |n: u32| {
            dice = dice.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (dice >> 16) % n
        };
        let (mut asks, mut choice, mut snows, mut seen) = (RAIN, 1, false, [0u32; 4]);
        for t in 0..8_000u32 {
            match roll(240) {
                0 => asks.0 = -1,
                1..6 => asks = Asks(RAINING[roll(4) as usize] as i32, roll(40) as f32 / 100.0, roll(3) as f32 * 0.5, 1.0, false),
                6 => choice = roll(4) as u8,
                7 => snows = roll(4) == 0,
                8 => [&w, &plain].iter().for_each(|w| w.table()),
                9 => [&w, &plain].iter().for_each(|w| {
                    w.set(AT + RVA_ALL_COUNT, 0);
                    [RVA_RAINS, 0x9E6_FE78, 0x9E6_FE80].iter().for_each(|at| w.set_ptr(AT + at, 0));
                }),
                10 => {
                    let colour = roll(1000);
                    [&w, &plain].iter().for_each(|w| RAINING.iter().for_each(|kind| w.copies.borrow_mut()[*kind][0x98 / 4] = colour));
                }
                _ => {}
            }
            if t % 31 == 0 {
                if snows {
                    s.none();
                } else {
                    assert_eq!(w.look(&mut s, choice), choice > 0);
                }
            }
            // With snow there is rain, too, but none that is hard at all.
            let now = Asks(asks.0, if snows { 0.0 } else { asks.1 }, asks.2, asks.3, false);
            let (is, was) = (w.frame(16.0, now, true), plain.frame(16.0, now, false));
            let ours = |kind: u32| FREE.iter().position(|f| f.0 as u32 == kind);
            assert_eq!(is.iter().filter(|f| ours(f.0).is_none()).copied().collect::<Vec<_>>(), was, "{t}");
            let falls: Vec<(usize, i32)> = is.iter().filter(|f| f.1 > 0).filter_map(|f| Some((ours(f.0)?, f.1))).collect();
            seen[falls.len()] += 1;
            for (i, n) in falls {
                let (kind, rain) = (FREE[i].0, asks.0 as usize);
                let most = 0.35 * w.faster(kind, rain);
                assert!(asks.0 >= 0 && n as f32 <= (was[0].1 as f32 + 1.0) * most + 1.0, "{t}: {n} of {}", was[0].1);
                let same = |o: usize| w.copies.borrow()[kind][o / 4] == w.copies.borrow()[rain][o / 4];
                assert!([0, 4, 8, 12, DOES].into_iter().all(same) && w.deep(kind)[0] == w.deep(kind)[1] && w.deep(kind)[0] > w.deep(rain)[0], "{t}: {kind} for {rain}");
            }
        }
        assert!(seen.iter().all(|n| *n > 300), "{seen:?}");
        assert_eq!(w.own().1, plain.own().1);
    }

    /// How wide and long a drop is drawn so far off (m), going so fast (m/s), by a kind's numbers.
    fn seen(w: &World, kind: usize, off: f32, fast: f32) -> [f32; 2] {
        slowed(w, kind, off, fast, 1.0)
    }
    /// The same while the game goes at a part of its speed.
    fn slowed(w: &World, kind: usize, off: f32, fast: f32, speed: f32) -> [f32; 2] {
        let [across, along] = w.run(|m, _| size(TABLE + kind * KIND_LEN, m)).unwrap();
        let of = |o: usize| f32::from_bits(w.copies.borrow()[kind][o / 4]);
        let by = of(NEAR_COPY) + (off * of(RISE_COPY)).min(1.0) * (1.0 - of(NEAR_COPY));
        let [most, from, slope] = LONGER.map(of);
        let [wide, long] = [0x108, 0x10C].map(|o| of(o) + speed * (1.0 - of(o)));
        [across * by * wide, along * by * long * (1.0 + ((fast - from) * slope).clamp(0.0, 1.0) * (most - 1.0))]
    }

    /// The farther ones are as wide in the picture at each distance to the end of their box as the game's own at
    /// three quarters of theirs, and nearer by than that never wider than those. Only thunder's are so large that
    /// these are not made wide enough for all of it. And they are as long for their width as the game's own that
    /// cross the picture as fast, however fast that is.
    #[test]
    fn they_are_seen_as_far_as_they_fall_and_are_thin_near_by() {
        for kind in RAINING {
            for n in 1..=3 {
                let w = World::new(LONG);
                let mut s = showers(&w);
                w.frame(16.0, Asks(kind as i32, 0.6, 0.5, 1.0, false), true);
                w.look(&mut s, n as u8);
                let own = w.deep(kind)[0];
                let at = own * SEEN_AT;
                let wide = seen(&w, kind, at, 5.0)[0] / at;
                for (free, _) in FREE.into_iter().take(n) {
                    let deep = w.deep(free)[0];
                    let made = w.run(|m, _| size(TABLE + free * KIND_LEN, m)).unwrap()[0];
                    assert!(kind == 11 || made >= wide * deep, "{kind} {free}");
                    for off in (1..=deep as i32).map(|i| i as f32) {
                        let is = seen(&w, free, off, 5.0)[0];
                        assert!((is / made.min(wide * off) - 1.0).abs() < 1.0e-3 && is / off > 2.0e-4, "{kind} {free} {off}: {is}");
                        assert!(off > at || is <= seen(&w, kind, off, 5.0)[0] * 1.001, "{kind} {free} {off}: {is}");
                    }
                    for fast in [3.6f32, 4.0, 5.5, 7.0, 9.0, 12.0] {
                        let shape = |kind: usize, fast: f32| seen(&w, kind, 12.0, fast)[1] / seen(&w, kind, 12.0, fast)[0];
                        let (is, own) = (shape(free, fast * w.faster(free, kind)), shape(kind, fast));
                        assert!((is / own - 1.0).abs() < 1.0e-2 || fast < 3.7 && is < own * 1.7, "{kind} {free} {fast}: {is} for {own}");
                    }
                }
            }
        }
    }

    /// With another speed in the menu all rain falls so many times as fast, goes as far with the wind and comes as often:
    /// with farther rain or without, however often a frame has what was put in and not the game's own again. Nothing
    /// else changes, and with 100% all is the game's at once.
    #[test]
    fn rain_can_fall_faster_and_slower() {
        let menu = &CHOICES[RAIN_QUICK];
        assert_eq!(menu.choices.to_vec(), QUICK.map(|q| format!("{:.0}%", q * 100.0)).iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!((QUICK[usize::from(menu.default)], QUICK.windows(2).all(|q| q[0] < q[1] && q[1] - q[0] < 0.16)), (0.6, true));
        let falls = |w: &World, kind: usize| FALLS.step_by(4).map(|o| w.float(FRAME + kind * FRAME_LEN + o)).collect::<Vec<_>>();
        for (choice, n) in (0..QUICK.len() as u8).flat_map(|choice| [0u8, 1, 3].map(|n| (choice, n))) {
            let (w, plain, q) = (World::new(LONG), World::new(LONG), QUICK[usize::from(choice)]);
            let (mut s, mut same) = (showers(&w), showers(&plain));
            for (w, s) in [(&w, &mut s), (&plain, &mut same)] {
                w.frame(100.0, RAIN, true);
                assert_eq!(w.look(s, n), n > 0);
            }
            s.quick(choice);
            for t in 0..3 {
                let (is, was) = (w.frame(100.0, RAIN, true), plain.frame(100.0, RAIN, true));
                assert_eq!(is.len(), was.len());
                for (is, was) in is.iter().zip(&was) {
                    // Its splashes about the camera are as many as ever.
                    let by = if was.0 == 18 { 1.0 } else { q };
                    assert!(is.0 == was.0 && (is.1 as f32 - was.1 as f32 * by).abs() <= 1.0 + by, "{choice} {n} {t}: {is:?} for {was:?}");
                }
                for kind in [STORM].into_iter().chain(FREE.iter().take(if n == 3 { 3 } else { n.into() }).map(|f| f.0)) {
                    assert!(falls(&w, kind).iter().zip(falls(&plain, kind)).all(|(a, b)| (a - b * q).abs() <= b.abs() * 1.0e-5), "{choice} {n} {kind}");
                }
                // The same frame once more, with nothing of the game's new in it.
                let own = falls(&w, STORM);
                w.run(|m, _| put_in(AT, w.told, 1.0, &|_| None, m));
                assert_eq!(falls(&w, STORM), own, "{choice} {n}");
            }
            s.quick(QUICK.iter().position(|q| *q == 1.0).unwrap() as u8);
            assert_eq!(w.frame(100.0, RAIN, true), plain.frame(100.0, RAIN, true));
            assert_eq!(falls(&w, STORM), falls(&plain, STORM));
        }
    }

    /// While the game is slowed and a weather is picked, it rains to look at as at full speed: as fast, with as many drops in
    /// the air and splashes about, and each drop as wide and as long, near by and farther off. Hail and snow, too. After
    /// that all is as before, to the word.
    #[test]
    fn it_falls_as_ever_in_a_slowed_game() {
        let falls = |w: &World, kind: usize| FALLS.step_by(4).map(|o| w.float(FRAME + kind * FRAME_LEN + o)).collect::<Vec<_>>();
        for (n, seen_as, goes) in [0u8, 1, 3].into_iter().flat_map(|n| [0u8, 1, 3].into_iter().flat_map(move |s| [0.75f32, 0.5, 0.1].map(|goes| (n, s, goes)))) {
            let what = format!("{n} {seen_as} {goes}");
            let (w, plain) = (World::new(LONG), World::new(LONG));
            let (mut s, mut same) = (showers(&w), showers(&plain));
            let mut near_by = [seen::Rain::default(), seen::Rain::default()];
            for w in [&w, &plain] {
                w.hail.set(Some(1.0));
            }
            let mut looks = |s: &mut Showers, same: &mut Showers| {
                for (w, s, near) in [(&w, s, 0), (&plain, same, 1)] {
                    s.quick(1);
                    s.snow(Some(6));
                    w.near(&mut near_by[near], (false, seen_as));
                    w.look_at(s, [n, seen_as], &near_by[near]);
                }
            };
            for w in [&w, &plain] {
                w.frame(16.0, RAIN, true);
            }
            looks(&mut s, &mut same);
            w.falls.set(Falls { times: 1.0 / goes, ever: 1.0 });
            looks(&mut s, &mut same);
            // The hardest has no room in the game's own list, and less of it comes.
            for (t, asks) in [RAIN, RAIN, Asks(STORM as i32, 1.0, 1.0, 1.0, true), Asks(STORM as i32, 0.2, 0.2, 1.0, false)].into_iter().enumerate() {
                let (is, was) = (w.frame(100.0 * goes, asks, true), plain.frame(100.0, asks, true));
                assert_eq!(is.len(), was.len(), "{what}");
                for kind in [STORM, HAIL].into_iter().chain(FREE.iter().take(if n == 3 { 3 } else { n.into() }).map(|f| f.0)) {
                    assert!(falls(&w, kind).iter().zip(falls(&plain, kind)).all(|(a, b)| (a * goes - b).abs() <= b.abs() * 1.0e-4), "{what} {kind}");
                }
                // How long a drop is there, on the clock on the wall.
                let there = |w: &World, kind: usize, goes: f32| {
                    let speed = falls(w, kind);
                    w.run(|m, _| Place::of(AT, FRAME + kind * FRAME_LEN, m)).unwrap().lasts(2.9, 4.5, between(speed[0], speed[1]), 0.0) / goes
                };
                for (is, was) in is.iter().zip(&was) {
                    let (is, was, kind) = (is.1 as f32, was.1 as f32, is.0 as usize);
                    if kind == 18 {
                        assert!((is - was).abs() <= 1.0, "{what} {t}: {is} for {was} splashes");
                    } else if was > 0.0 {
                        let air = is * there(&w, kind, goes) / (was * there(&plain, kind, 1.0));
                        assert!((air - 1.0).abs() < 0.05 && is <= was * 1.01, "{what} {t} {kind}: {is} for {was}, {air} in the air");
                    }
                }
            }
            for kind in [STORM].into_iter().chain(FREE.iter().take(if n == 3 { 3 } else { n.into() }).map(|f| f.0)) {
                for (off, fast) in [1.0f32, 5.0, 12.0, 30.0].into_iter().flat_map(|off| [3.6f32, 5.5, 9.0, 20.0].map(|fast| (off, fast))) {
                    let (is, was) = (slowed(&w, kind, off, fast / goes, goes), seen(&plain, kind, off, fast));
                    assert!(is.iter().zip(was).all(|(a, b)| (a / b - 1.0).abs() < 1.0e-3), "{what} {kind} {off} {fast}: {is:?} for {was:?}");
                }
            }
            w.falls.set(Falls::PLAIN);
            looks(&mut s, &mut same);
            assert_eq!(w.frame(100.0, RAIN, true), plain.frame(100.0, RAIN, true), "{what}");
            assert_eq!(*w.copies.borrow(), *plain.copies.borrow(), "{what}");
        }
    }

    /// With another speed in the menu our snow falls so many times as fast and goes as far with the wind, however often a
    /// frame has what was put in. Fewer flakes come then, so that as many are in the air. The rain's speed is not for it,
    /// and hail of the game's own falls as ever.
    #[test]
    fn snow_can_fall_slower() {
        let menu = &CHOICES[crate::settings::SNOW_QUICK];
        assert_eq!(menu.choices.to_vec(), SNOW_QUICK.map(|q| format!("{:.0}%", q * 100.0)).iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!((SNOW_QUICK[usize::from(menu.default)], SNOWS[0], SNOW_QUICK.last()), (0.5, HAIL, Some(&1.0)));
        let falls = |w: &World| FALLS.step_by(4).map(|o| w.float(FRAME + HAIL * FRAME_LEN + o)).collect::<Vec<_>>();
        for (choice, eyes) in (0..SNOW_QUICK.len() as u8).flat_map(|choice| [4.7f32, 60.0, 400.0].map(|z| (choice, z))) {
            let (w, plain, q) = (World::new(LONG), World::new(LONG), SNOW_QUICK[usize::from(choice)]);
            for w in [&w, &plain] {
                w.hail.set(Some(1.0));
                w.eyes.set([100.0, -50.0, eyes]);
                w.highest.set(Some(3.0));
            }
            let s = showers(&w);
            s.quick(0);
            s.snow(Some(choice));
            for t in 0..3 {
                let snows = |w: &World| w.frame(100.0, Asks(STORM as i32, 0.0, 0.5, 0.0, false), true).into_iter().find(|r| r.0 == HAIL as u32).unwrap().1 as f32;
                let (is, was) = (snows(&w), snows(&plain));
                assert!(falls(&w).iter().zip(falls(&plain)).all(|(a, b)| (a - b * q).abs() <= b.abs() * 1.0e-5), "{choice} {eyes} {t}");
                let there = |w: &World| {
                    let speed = falls(w);
                    w.run(|m, _| Place::of(AT, FRAME + HAIL * FRAME_LEN, m)).unwrap().lasts(3.0f32.min(eyes - STANDS), 4.5, between(speed[0], speed[1]), 0.0)
                };
                assert!((is * there(&w) / (was * there(&plain)) - 1.0).abs() < 0.03 && is <= was && is >= was * q - 1.0, "{choice} {eyes} {t}: {is} for {was}");
                // High up none of them lands in its time: as many come as ever.
                assert!(eyes < 300.0 || is == was, "{choice} {t}");
                let own = falls(&w);
                w.run(|m, _| put_in(AT, w.told, 1.0, &|_| None, m));
                assert_eq!(falls(&w), own, "{choice} {eyes}");
            }
            s.snow(None);
            assert_eq!(w.frame(100.0, Asks(STORM as i32, 0.0, 0.5, 0.0, false), true), plain.frame(100.0, Asks(STORM as i32, 0.0, 0.5, 0.0, false), true));
            assert_eq!(falls(&w), falls(&plain));
        }
    }

    /// After another kind of snow, or of the rain, each falls as fast as it should: also where one of its numbers is by
    /// chance what was put in for the one before it.
    #[test]
    fn what_falls_after_another_is_as_fast_as_ever() {
        let falls = |w: &World, kind: usize| FALLS.step_by(4).map(|o| w.float(FRAME + kind * FRAME_LEN + o)).collect::<Vec<_>>();
        let right = |w: &World, kind: usize, own: &[f32], q: f32| falls(w, kind).iter().zip(own).all(|(is, own)| (is - own * q).abs() < 0.01);
        let kinds: Vec<_> = (1..=6).filter_map(|kind| super::super::kinds::of(kind, 0).fall).collect();
        assert!(kinds.len() == 6 && kinds.contains(&[4.5, 6.0]));
        for (choice, q) in SNOW_QUICK.into_iter().enumerate() {
            for (from, to) in kinds.iter().flat_map(|from| kinds.iter().map(move |to| (from, to))) {
                let (w, plain) = (World::new(LONG), World::new(LONG));
                let s = showers(&w);
                s.quick(5);
                s.snow(Some(choice as u8));
                for (kind, w) in [(from, &w), (to, &w), (to, &plain)] {
                    w.hail.set(Some(1.0));
                    (0..2).for_each(|i| w.put(KEYS + (HAIL * KIND_LEN + SPEED) * 0x10 + 0x10 + i * 4, kind[i]));
                    (0..3).for_each(|_| _ = w.frame(16.0, Asks(STORM as i32, 0.0, 0.5, 0.0, false), true));
                }
                assert!(right(&w, HAIL, &falls(&plain, HAIL), q), "{q}: {from:?} {to:?}: {:?}", falls(&w, HAIL));
            }
        }
        for (choice, q) in QUICK.into_iter().enumerate() {
            for (from, to) in RAINING.into_iter().flat_map(|from| RAINING.map(|to| (from, to))) {
                for third in [0.0, 0.5, 1.0] {
                    let (w, plain) = (World::new(LONG), World::new(LONG));
                    showers(&w).quick(choice as u8);
                    for (kind, w) in [(from, &w), (to, &w), (to, &plain)] {
                        (0..3).for_each(|_| _ = w.frame(16.0, Asks(kind as i32, 0.5, third, 1.0, false), true));
                    }
                    assert!(right(&w, to, &falls(&plain, to), q), "{q} {third}: {from} {to}: {:?}", falls(&w, to));
                }
            }
        }
    }

    /// The list is as long as the snow needs, and none of it is held to what the game's own has room for: not with the
    /// rain's speed either, that all have who left it as it is (0.9.1 took most of a blizzard away).
    #[test]
    fn snow_is_never_held() {
        for (rain, snow) in [(1u8, None), (1, Some(0u8)), (1, Some(4)), (5, Some(4)), (5, Some(11))] {
            let (w, plain) = (World::new(0x4_0000), World::new(0x4_0000));
            for w in [&w, &plain] {
                w.hail.set(Some(1.0));
                w.put(KEYS + (HAIL * KIND_LEN + RATE) * 0x10 + 0x10, 1.75 * 30.0);
            }
            let s = showers(&w);
            s.quick(rain);
            s.snow(snow);
            for t in 0..3 {
                let [is, was] = [&w, &plain].map(|w| w.frame(100.0, Asks(STORM as i32, 0.0, 0.5, 0.0, false), true).into_iter().find(|r| r.0 == HAIL as u32).unwrap().1);
                let q = snow.map_or(1.0, |s| SNOW_QUICK[usize::from(s)]);
                assert!(is <= was && is as f32 >= was as f32 * q && (q < 1.0 || is == was), "{rain} {snow:?} {t}: {is} for {was}");
            }
        }
    }

    /// Where rain is to be seen better, the farther ones are so many times as wide and as long in the picture as
    /// without, at every distance and for every rain, whatever was made of the drops near the camera. No drop is wider
    /// than it is made: from where they would have to be they keep that size, and their shape. In a picture that stands
    /// still they are no larger than without, and as large where they are wide enough.
    #[test]
    fn better_seen_they_are_as_much_wider_and_longer() {
        // So fast a storm's drops are the longest.
        const FAST: f32 = 9.3;
        let mut reached = [[0; 2]; 8];
        for (kind, n, choice) in RAINING.into_iter().flat_map(|kind| (1..=3).flat_map(move |n| (1..=3).map(move |choice| (kind, n, choice)))) {
            let step = seen::step(choice).unwrap();
            let [low, w] = [0, choice].map(|to| {
                let (w, mut near) = (World::new(LONG), seen::Rain::default());
                w.frame(16.0, Asks(kind as i32, 0.6, 0.5, 1.0, false), true);
                w.near(&mut near, (false, to));
                assert!(w.look_at(&mut showers(&w), [n as u8, to], &near));
                w
            });
            for (free, _) in FREE.into_iter().take(n) {
                let ([deep, _], [made, made_long]) = (w.deep(free), w.run(|m, _| size(TABLE + free * KIND_LEN, m)).unwrap());
                assert_eq!([deep; 2], low.deep(free));
                let fast = FAST * w.faster(free, kind);
                for (i, off) in [1.0, 5.0, 10.0, 20.0, 30.0, 40.0, 60.0, 90.0].into_iter().enumerate().filter(|(_, off)| *off <= deep) {
                    let ([was, was_long], [is, is_long]) = (seen(&low, free, off, fast), seen(&w, free, off, fast));
                    // Those of thunder are not made wide enough even for what "low" is to be.
                    let to = if was < made { step.wide * was } else { continue };
                    let part = (made / to).min(1.0);
                    reached[i][usize::from(part < 1.0)] += 1;
                    assert!((is / (to * part) - 1.0).abs() < 1.0e-3, "{kind} {n} {choice} {free} {off}: {is} for {to}");
                    // None that gets longer the faster it is is shorter than it is made.
                    let least = if kind == STORM { is * made_long / made } else { 0.0 };
                    let long = step.long * was_long * part;
                    assert!((is_long / long.max(least) - 1.0).abs() < 1.0e-2, "{kind} {n} {choice} {free} {off}: {is_long} for {long}");
                    // In slow rain, where most of the storm's are dots without it, they are some more times as long.
                    let [slow, slow_was] = [&w, &low].map(|w| seen(w, free, off, 3.5 / FAST * fast)[1]);
                    assert!(slow >= slow_was * step.long * part * 0.99 && (kind != STORM || slow > slow_was * step.long * part * 3.0), "{kind} {n} {choice} {free} {off}: {slow} for {slow_was}");
                    let ([was, was_long], [is, is_long]) = (slowed(&low, free, off, fast, 0.0), slowed(&w, free, off, fast, 0.0));
                    assert!((is / (was * part) - 1.0).abs() < 1.0e-3 && (is_long / was_long / part - 1.0).abs() < 1.0e-2 || long < least, "{kind} {n} {choice} {free} {off}: {is} x {is_long}, still");
                }
            }
        }
        assert!(reached[..6].iter().all(|r| r[0] > 20), "how many are wide enough, and how many not: {reached:?}");
    }

    /// Another choice of how well it is seen, or blood, while it rains: from the next look on the farther ones have
    /// the light of those near the camera, and the size for it. And back at "low" the near ones are the game's own to
    /// the word, and the farther ones what they were.
    #[test]
    fn how_well_it_is_seen_can_change_while_it_rains() {
        let (w, plain) = (World::new(LONG), World::new(LONG));
        let (mut s, mut near) = (showers(&w), seen::Rain::default());
        let light = |kind: usize| -> Vec<u32> { [0x6C, 0xB8, 0xC0, 0xD0].into_iter().chain((0x78..0x84).chain(0x98..0xA4).step_by(4)).map(|o| w.copies.borrow()[kind][o / 4]).collect() };
        let look = |s: &mut Showers, near: &mut seen::Rain, to: (bool, u8)| {
            w.near(near, to);
            assert!(w.look_at(s, [3, to.1], near), "{to:?}");
            w.copies.borrow().clone()
        };
        w.frame(100.0, RAIN, true);
        let first = look(&mut s, &mut near, (false, 0));
        let made = w.frame(100.0, RAIN, true);
        let mut before = Vec::new();
        for to in [(false, 1), (false, 3), (true, 3), (true, 0), (true, 2), (false, 2), (false, 0), (false, 1), (false, 0)] {
            let is = look(&mut s, &mut near, to);
            assert!(FREE.iter().all(|(kind, _)| light(*kind) == light(STORM)) && is != before, "{to:?}");
            assert_eq!(w.frame(100.0, RAIN, true), made, "{to:?}: as many as ever");
            assert_eq!(is == first, to == (false, 0), "{to:?}");
            // How large they are goes by the choice alone, blood or not.
            let size = |of: &[Record]| FREE.map(|(kind, _)| [NEAR_COPY, RISE_COPY, LONGER[0], LONGER[1], LONGER[2], 0x108, 0x10C].map(|o| of[kind][o / 4]));
            assert_eq!(size(&is) == size(&first), to.1 == 0, "{to:?}");
            // Another look finds all as it is.
            let puts = w.puts.get();
            assert_eq!((look(&mut s, &mut near, to), w.puts.get()), (is.clone(), puts), "{to:?}");
            before = is;
        }
        plain.frame(100.0, RAIN, false);
        assert_eq!(w.own().1, plain.own().1);
    }

    /// Another rain, another distance or a table made anew: what falls is right from the next look on, and until
    /// then none that is made for another.
    #[test]
    fn another_rain_and_another_distance() {
        let w = World::new(LONG);
        let mut s = showers(&w);
        let far = |w: &World, kind: usize| w.frame(100.0, Asks(kind as i32, 0.6, 0.5, 1.0, false), true).into_iter().filter(|(kind, n)| *n > 0 && FREE.iter().any(|f| f.0 as u32 == *kind)).map(|f| f.0).collect::<Vec<_>>();
        for (i, (kind, n)) in [(STORM, 1), (STORM, 3), (11, 3), (6, 2), (2, 2), (STORM, 2), (STORM, 1), (STORM, 3)].into_iter().enumerate() {
            let was = w.told.like.load(Ordering::Acquire);
            assert!(was == kind as u32 || far(&w, kind).is_empty(), "{i}");
            assert!(w.look(&mut s, n));
            let mut falls = far(&w, kind);
            falls.sort_by_key(|k| FREE.iter().position(|f| f.0 as u32 == *k));
            assert_eq!(falls, FREE[..usize::from(n)].iter().map(|f| f.0 as u32).collect::<Vec<_>>(), "{i}");
        }
        w.table();
        assert!(far(&w, STORM).is_empty(), "the table is another one");
        w.look(&mut s, 3);
        assert_eq!(far(&w, STORM).len(), 3);
        w.set(AT + RVA_KINDS_COUNT, 0);
        assert!(w.run(|m, _| (rain(AT, STORM, &seen::Rain::default(), m, &|_, _| None).is_none(), table(AT, m).is_none())) == (true, true));
    }

    /// What is another in dry weather, its colour or how far it falls, is so with the first drop of the next rain.
    #[test]
    fn what_changes_in_dry_weather_is_there_when_it_rains() {
        let w = World::new(LONG);
        let mut s = showers(&w);
        w.frame(16.0, RAIN, true);
        w.look(&mut s, 3);
        let dry = Asks(-1, 0.0, 0.5, 0.0, false);
        (0..400).for_each(|_| _ = w.frame(16.0, dry, true));
        assert_eq!(w.ptr(AT + RVA_RAINS), 0);
        w.copies.borrow_mut()[STORM][0x78 / 4] = 77;
        assert!(w.look(&mut s, 1));
        let puts = w.puts.get();
        assert!(w.look(&mut s, 1) && w.puts.get() == puts);
        let falls = || w.frame(100.0, RAIN, true).into_iter().filter(|f| f.1 > 0).collect::<Vec<_>>();
        let far = FREE[0].0;
        let all = [(STORM as u32, 1400), (18, 217), (far as u32, 1960)];
        assert_eq!(falls(), all);
        assert_eq!((w.deep(far), w.copies.borrow()[far][0x78 / 4]), ([40.0; 2], 77));
        // While the table is gone all is left, and with the next one it is made again.
        w.set(AT + RVA_KINDS_COUNT, 0);
        assert!(w.look(&mut s, 1) && w.puts.get() == puts);
        w.table();
        assert!(w.look(&mut s, 1) && w.puts.get() > puts);
        assert_eq!(falls(), all);
    }

    /// Rain as blood is that all the way, and water again when it is.
    #[test]
    fn blood_falls_farther_off_too() {
        let w = World::new(LONG);
        let (mut s, mut blood) = (showers(&w), seen::Rain::default());
        w.frame(16.0, RAIN, true);
        w.look(&mut s, 3);
        let colour = |kind: usize| -> Vec<u32> { (0x78..0x84).chain(0x98..0xA4).step_by(4).map(|o| w.copies.borrow()[kind][o / 4]).collect() };
        let water = colour(STORM);
        for on in [true, false, true] {
            w.near(&mut blood, (on, 0));
            assert_eq!(colour(STORM) == water, !on);
            w.look(&mut s, 3);
            assert!(FREE.iter().all(|(kind, _)| colour(*kind) == colour(STORM) && w.copies.borrow()[*kind][0xD0 / 4] == w.copies.borrow()[STORM][0xD0 / 4]), "{on}");
            assert_eq!(w.frame(100.0, RAIN, true).iter().filter(|f| f.1 > 0).count(), 5);
        }
    }

    /// It ends with the rain: no more come at once, and the records are gone with the rain's own. The last ones
    /// fall as they did. It ends with another choice, too, and where our snow falls.
    #[test]
    fn it_ends_with_the_rain() {
        for how in 0..3 {
            let w = World::new(LONG);
            let mut s = showers(&w);
            w.frame(16.0, RAIN, true);
            w.look(&mut s, 3);
            w.frame(16.0, RAIN, true);
            assert!((0..3).all(|i| w.is_there(i)));
            let mut dry = RAIN;
            match how {
                0 => dry.0 = -1,
                1 => assert!(!w.look(&mut s, 0)),
                _ => s.none(),
            }
            let falls = |kind: usize, fast: f32| FALLS.step_by(4).map(|o| fast * w.float(FRAME + kind * FRAME_LEN + o)).collect::<Vec<_>>();
            for t in 1..400 {
                let made = w.frame(16.0, dry, true);
                assert!(made.iter().all(|(kind, n)| *n == 0 || FREE.iter().all(|f| f.0 as u32 != *kind)), "{how} {t}: {made:?}");
                let there = t as f32 * 0.016 <= 5.0;
                assert!((0..3).all(|i| w.is_there(i) == there), "{how} {t}");
                assert_eq!(w.ptr(AT + RVA_RAINS) != 0, there || how > 0, "{how} {t}");
                assert!(!there || FREE.iter().all(|f| falls(f.0, 1.0) == falls(STORM, w.faster(f.0, STORM))), "{how} {t}");
            }
            // And it can begin again.
            assert!(w.look(&mut s, 2));
            w.frame(16.0, RAIN, true);
            w.look(&mut s, 2);
            w.frame(16.0, RAIN, true);
            assert_eq!([0, 1, 2].map(|i| w.is_there(i)), [true, true, false]);
        }
    }

    /// What is not as known leaves out the box it belongs to, or all of them where it is the rain's. It rains as
    /// ever then, and all the way once it is known again.
    #[test]
    fn what_is_not_as_known_is_left_out() {
        let w = World::new(LONG);
        let mut s = showers(&w);
        let falls = |w: &World| {
            let made = w.frame(100.0, RAIN, true);
            assert_eq!(made[..2], [(STORM as u32, 1400), (18, 217)]);
            FREE.map(|(kind, _)| made.iter().any(|f| f.0 == kind as u32 && f.1 > 0))
        };
        w.frame(16.0, RAIN, true);
        w.look(&mut s, 3);
        assert_eq!(falls(&w), [true; 3]);
        let entry = |kind: usize, o: usize| TABLE + kind * KIND_LEN + o;
        for (i, (kind, _)) in FREE.into_iter().enumerate() {
            for (o, v) in [(0, 1), (RATE + 8, 400), (RATE, 0), (SIZES + 8, 99), (SIZES, 1)] {
                let was = w.word(entry(kind, o)).unwrap();
                w.set(entry(kind, o), v);
                assert!(w.look(&mut s, 3));
                assert_eq!(falls(&w), [0, 1, 2].map(|k| k != i), "{kind} {o:#x}");
                w.set(entry(kind, o), was);
                w.look(&mut s, 3);
                assert_eq!(falls(&w), [true; 3]);
            }
        }
        for (o, v) in [(0, 1), (DEPTH, 45.0f32.to_bits()), (DEPTH, 19.0f32.to_bits()), (DEPTH, f32::NAN.to_bits()), (SIZES + 8, 0)] {
            let was = w.word(entry(STORM, o)).unwrap();
            w.set(entry(STORM, o), v);
            w.look(&mut s, 3);
            assert_eq!(w.told.deep.each_ref().map(|d| d.load(Ordering::Acquire)), [0; 3], "{o:#x}");
            w.set(entry(STORM, o), was);
            w.look(&mut s, 3);
            assert_eq!(falls(&w), [true; 3]);
        }
        // Drops that do not lie along their way, and a copy that cannot be had or does not take what is put in.
        w.copies.borrow_mut()[STORM][DOES / 4] = 8;
        w.look(&mut s, 3);
        assert_eq!(falls(&w), [false; 3]);
        w.copies.borrow_mut()[STORM][DOES / 4] = 9;
        for refuses in [true, false] {
            w.look(&mut s, 3);
            assert_eq!(falls(&w), [true; 3]);
            w.copies.borrow_mut()[FREE[1].0][0x40] ^= 1;
            w.looks.set(true);
            w.run(|m, words| s.look(AT, [3, 0], &seen::Rain::default(), true, m, &|kind, put| if kind == FREE[1].0 && refuses { None } else if put.is_empty() { words(kind, put) } else { words(kind, &[]) }));
            w.looks.set(false);
            assert_eq!(falls(&w), [true, false, true]);
        }
        // Nor does any fall where the program is another, or kinds of ours cannot be kept.
        s.known = false;
        assert!(!w.look(&mut s, 3) && falls(&w) == [false; 3]);
        s.known = true;
        assert!(w.look(&mut s, 3) && falls(&w) == [true; 3]);
        assert!(!w.run(|m, words| s.look(AT, [3, 0], &seen::Rain::default(), false, m, words)) && falls(&w) == [false; 3]);
        // Or once the game let go of all its records.
        w.look(&mut s, 3);
        assert_eq!(falls(&w), [true; 3]);
        w.set(AT + RVA_ALL_COUNT, 0);
        [RVA_RAINS, 0x9E6_FE78, 0x9E6_FE80].iter().for_each(|at| w.set_ptr(AT + at, 0));
        assert_eq!(falls(&w), [true; 3], "new ones");
        assert_eq!(w.word(AT + RVA_ALL_COUNT), Some(2 + 3 + 2));
    }

    /// In a longer list no more of the game's own come than its own list has room for: the rain first, then what else
    /// falls, and the farther ones as a part of that.
    #[test]
    fn the_games_own_is_held_to_its_own_list() {
        let w = World::new(LONG);
        let mut s = showers(&w);
        let mut much = |hard: f32, choice: u8| {
            w.frame(16.0, Asks(STORM as i32, hard, 0.5, 1.0, true), true);
            w.look(&mut s, choice);
            let made = w.frame(100.0, Asks(STORM as i32, hard, 0.5, 1.0, true), true);
            let of = |kind: usize| made.iter().filter(|f| f.0 == kind as u32).map(|f| f.1 as f32).collect::<Vec<_>>();
            // How much of the rain, of its splashes and of the gust, and of the farthest ones for one of the rain.
            let [rain, splash, gust] = [of(STORM)[0], of(18)[0], *of(STORM).get(1).unwrap_or(&0.0)];
            let come = |hard: f32| w.run(|m, _| come(TABLE + STORM * KIND_LEN, hard, m)).unwrap() * 100.0;
            [rain / come(hard), splash / come(hard * 0.3), gust / come(1.0) * 2.0, of(FREE[0].0)[0] / rain]
        };
        let near = |is: [f32; 4], to: [f32; 4]| assert!(is.iter().zip(to).all(|(a, b)| (a - b).abs() < 0.02), "{is:?} for {to:?}");
        // On the ground, beside houses: so long is a drop there until it is down.
        near(much(0.4, 1), [1.0, 1.0, 1.0, 1.4]);
        let [rain, splash, gust, far] = much(0.6, 1);
        near([rain, splash, 0.0, far], [1.0, 1.0, 0.0, 1.4]);
        assert!((0.5..0.8).contains(&gust), "{gust}");
        let [rain, splash, gust, far] = much(1.0, 3);
        assert!((0.75..0.9).contains(&rain) && (splash, gust) == (0.0, 0.0) && (far - 0.25 * 9.0).abs() < 0.01, "{rain} {far}");
        // High up it is there for all its time, 4.5 s. So is a farther one, however fast it falls: no more of those come.
        w.eyes.set([0.0, 0.0, 90.0]);
        near(much(0.6, 1), [16384.0 / 14000.0 / 4.5, 0.0, 0.0, 0.7]);
        near(much(1.0, 1), [16384.0 / 30000.0 / 4.5, 0.0, 0.0, 0.7]);
        near(much(0.2, 1), [1.0, 1.0, (16384.0 - 2310.0 * 4.5 - 1.3 * 175.0) / 15000.0 / 4.5, 0.7]);
        // Among higher houses, or where that cannot be told, he stands.
        for high in [Some(120.0), None] {
            w.highest.set(high);
            let is = much(0.6, 1);
            near([is[0], is[1], 0.0, is[3]], [1.0, 1.0, 0.0, 1.4]);
        }
        // Over the sea, whatever is said to be below it.
        w.highest.set(Some(-60.0));
        w.eyes.set([0.0, 0.0, 4.0]);
        assert!((much(0.6, 1)[0] - 1.0).abs() < 0.01);
        // The game's own list holds them by itself. Those farther off get what is left there, so they come last.
        w.set(AT + RVA_ROOM, OWN_ROOM);
        w.eyes.set([0.0, 0.0, 90.0]);
        near(much(1.0, 2), [1.0, 1.0, 1.0, 0.9]);
        w.hail.set(Some(0.5));
        let made = w.frame(100.0, Asks(STORM as i32, 1.0, 0.5, 1.0, true), true);
        assert_eq!(made.iter().map(|f| f.0).collect::<Vec<_>>(), [vec![5, 18, 5, 18, 4], FREE.map(|f| f.0 as u32).to_vec()].concat());
        w.set(AT + RVA_ROOM, LONG);
        let made = w.frame(100.0, Asks(STORM as i32, 0.2, 0.5, 1.0, false), true);
        let hail = made.iter().find(|f| f.0 == 4).unwrap().1 as f32 / 175.0;
        assert!(made[0].1 == 231 && (hail - (16384.0 - 2310.0 * 4.5 - 1.3 * 175.0) / 1750.0 / 4.5).abs() < 0.02, "hail has what the rain leaves: {hail}");
    }

    /// How long a drop is there, against a simulation of what the game's shaders do: how high the camera is over
    /// the ground, how far it looks up (degrees), and for how long (s).
    #[test]
    fn a_drop_is_there_for_as_long_as_it_falls() {
        let w = World::new(LONG);
        w.highest.set(Some(3.0));
        for (high, up, time) in [(1.7, -3.4, 0.67), (1.7, 0.0, 0.73), (1.7, 10.0, 0.96), (1.7, 20.0, 1.27), (1.7, 40.0, 2.62), (5.0, -3.0, 1.10), (8.0, -20.0, 1.20), (10.0, -3.0, 3.69), (11.0, -3.0, 4.5), (12.0, -20.0, 2.76), (12.0, -45.0, 1.50), (20.0, -45.0, 4.30), (100.0, 5.0, 4.5)] {
            w.eyes.set([7.0, 9.0, 3.0 + high]);
            w.up.set(f32::to_radians(up));
            w.frame(16.0, RAIN, false);
            let [life, speed] = [TABLE + STORM * KIND_LEN + LIVES, FRAME + STORM * FRAME_LEN + FALLS.start].map(|at| between(w.float(at), w.float(at + 4)));
            let place = w.run(|m, _| Place::of(AT, FRAME + STORM * FRAME_LEN, m)).unwrap();
            let ground = place.ground(&|_| w.highest.get());
            let is = place.lasts(ground, life, speed, SPLASH);
            assert!((is / time - 1.0).abs() < 0.12, "{high} {up}: {is} for {time}");
            // Of faster ones so many more come that as many are in the air: twice as many at the most, and high up none.
            for times in [0.8, 1.5, 2.0] {
                let (more, air) = (place.more(ground, life, speed * times, times), |speed: f32| place.lasts(ground, life, speed, 0.0));
                assert!((more * air(speed * times) / air(speed) - 1.0).abs() < 1.0e-4, "{high} {up} {times}");
                assert!((times.min(1.0)..=times.max(1.0)).contains(&more) && (high < 50.0 || more == 1.0), "{high} {up} {times}: {more}");
            }
        }
        // The area asked for is all that the box is over.
        w.eyes.set([1000.0, 2000.0, 50.0]);
        w.up.set(0.0);
        w.frame(16.0, RAIN, false);
        let area = Cell::new([0.0; 4]);
        w.run(|m, _| Place::of(AT, FRAME + STORM * FRAME_LEN, m)).unwrap().ground(&|of| {
            area.set(of);
            None
        });
        let wide = 20.0 * SEES[0] * SEES[1] * 0.5;
        assert!(area.get().iter().zip([1000.0 - wide, 2000.0, 1000.0 + wide, 2020.0]).all(|(a, b)| (a - b).abs() < 0.01), "{:?}", area.get());
    }
}
