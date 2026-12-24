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
//! they are thinner than those, and right at it there is nothing of them ([`drawn`]).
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
use super::flakes::{DEPTH, DEPTH_COPY, HERE, KIND_LEN, KINDS, LIKE_OURS, LONGEST, MOST_ALL, Mem, NEAR_COPY, OWN_ROOM, RISE_COPY, RVA_KINDS, RVA_KINDS_COUNT, RVA_RAINS, RVA_ROOM, Words, come, keep_ours, listed_for};
use super::rd_all;

/// How far off it rains with each choice in the menu after the game's own (m), and what part of the rain
/// comes in each box then: there are as many of them as the place of the choice.
const FAR: [f32; 3] = [40.0, 60.0, 90.0];
const PARTS: [f32; 3] = [0.35, 0.3, 0.25];
/// The kinds that fall there, by their place in the table and their name, the first in the deepest box:
/// "ground_blizzard_drop", "sleet_drop" and "blizzard_drop". The larger they are made, the farther off
/// they can still be drawn wider.
const FREE: [(usize, u32); 3] = [(3, 0x5F2D_3EF0), (7, 0x28A1_EEFC), (0, 0xFA37_E4E2)];
/// So deep the game's own box is at the most (m).
const DEEPEST: f32 = 30.0;

/// In the table: how large drops are made, by how strong the rain is (across and along from, across and
/// along to, in cm); how long one is there (from, to, in s); and whether splashes about the camera come with
/// the kind (a byte).
const SIZES: usize = 0x100;
const LIVES: usize = 0xB8;
const SPLASHES: usize = 0x21C;
/// In the shaders' copy: what a drop does (bit 0: it lies along its way), and by how much it is longer the
/// faster it is. That is so many times at the most, from this speed on (m/s), and one over how much faster
/// it is with the most.
const DOES: usize = 0xE4;
const LONGER: [usize; 3] = [0x50, 0x54, 0x58];
/// The farther ones are as wide in the picture as the game's own so far off, for how deep its box is.
const SEEN_AT: f32 = 0.75;

/// A record of what falls: which kind, how much of what comes with it, and how hard. Bit 0 of its flags says
/// that it is of splashes about the camera, and then there is the kind whose drops they come with.
const PART: usize = 0x04;
const HARD: usize = 0x08;
const COMES_WITH: usize = 0x10;
const FLAGS: usize = 0x2C;
const RECORD_LEN: usize = 0x38;

/// What a frame has of each kind, worked out anew from the table: where that is, and how long. Then where the
/// middle of the kind's box is, how wide, deep and high it is, and how fast drops fall (from, to) with how
/// far the wind takes them.
const RVA_FRAME: usize = 0x9E6_FDB8;
const FRAME_LEN: usize = 0x98;
const MIDDLE: usize = 0x0C;
const BOX: usize = 0x18;
const FALLS: std::ops::Range<usize> = 0x24..0x30;
/// The records it goes by: where they are, and how many. Only what makes the drops reads this list.
const RVA_LIST: usize = 0x9E6_FCB0;
const RVA_LIST_COUNT: usize = 0x9E6_FDB0;
/// Where the camera's right, ahead and up are, in the order of the box's sides.
const RVA_AXES: [usize; 3] = [0x9E6_FDD0, 0x9E6_FDF0, 0x9E6_FDE0];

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
/// speed: those are made in some shape and get longer with it, up to so many times, and so do these.
fn drawn(rain: &Record, own: [f32; 2], made: [f32; 2]) -> Option<[(usize, f32); 5]> {
    let of = |o: usize| f32::from_bits(rain[o / 4]);
    let (at, near) = (of(DEPTH_COPY) * SEEN_AT, of(NEAR_COPY));
    let wide = own[0] * (near + (at * of(RISE_COPY)).min(1.0) * (1.0 - near)) / at;
    let long = own[1] / own[0] * made[0] / made[1];
    let [most, from, by] = LONGER.map(of);
    let [most, from, by] = if by > 0.0 && most > 1.0 && most * long > 1.0 {
        let first = from + (1.0 / long - 1.0) / (by * (most - 1.0));
        [most * long, first, 1.0 / (from + 1.0 / by - first)]
    } else {
        [long, 0.0, 1.0]
    };
    let to = [(NEAR_COPY, 0.0), (RISE_COPY, wide / made[0]), (LONGER[0], most), (LONGER[1], from), (LONGER[2], by)];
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
    put_in(base, &TOLD, &|area| highest(base, area), &HERE);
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

fn put_in(base: usize, told: &Told, highest: Highest, m: &Mem) -> Option<()> {
    let ours = told.records.each_ref().map(|r| r.load(Ordering::Acquire));
    let on = told.on.load(Ordering::Acquire);
    if !on && ours == [0; FREE.len()] {
        return None;
    }
    let (table, frame) = (table(base, m)?, m.ptr(base + RVA_FRAME)?);
    // They fall as the rain does, to the last one: a drop lies along its way.
    let like = told.like.load(Ordering::Acquire);
    if like < KINDS {
        for o in FALLS.step_by(4) {
            let is = m.word(frame + like as usize * FRAME_LEN + o)?;
            FREE.iter().for_each(|(kind, _)| _ = (m.write)(frame + kind * FRAME_LEN + o, is));
        }
    }
    if !on {
        return None;
    }
    let mut list = [0; MOST_ALL as usize];
    let list = &mut list[..m.word(base + RVA_LIST_COUNT)?.min(MOST_ALL) as usize];
    for (i, at) in list.iter_mut().enumerate() {
        *at = m.ptr(base + RVA_LIST + i * 8)?;
    }
    // In this order they get their places: the game's own first.
    list.sort_by_key(|at| ours.contains(at));
    let rains = m.ptr(base + RVA_RAINS);
    let longer = m.word(base + RVA_ROOM)? > OWN_ROOM;
    let (mut room, mut rain) = (OWN_ROOM as f32, 0.0);
    for (at, instead) in list.iter_mut().zip(&told.instead) {
        let record = *at;
        let (part, hard) = (m.float(record + PART)?, m.float(record + HARD)?);
        let about = m.word(record + FLAGS)? & 1 != 0;
        let kind = m.word(record + if about { COMES_WITH } else { 0 }).filter(|kind| *kind < KINDS)? as usize;
        let entry = table + kind * KIND_LEN;
        let comes = if part > 0.0 { come(entry, hard, m)? } else { 0.0 };
        let to = if ours.contains(&record) {
            // A part of what comes of the rain, for what comes of this kind.
            let to = rain * f32::from_bits(told.part.load(Ordering::Acquire)) / comes;
            if to.is_finite() { to } else { 0.0 }
        } else {
            let mut has = 1.0;
            if longer && comes > 0.0 {
                let fills = comes * part * 1000.0 * if about { SPLASH } else { lasts(base, entry, frame + kind * FRAME_LEN, highest, m)? };
                has = (room / fills).min(1.0);
                room = (room - fills).max(0.0);
            }
            if Some(record) == rains {
                rain = comes * part * has;
                told.held.store(has.to_bits(), Ordering::Release);
            }
            part * has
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

/// How long a drop has its place in the list, taken together (s): until it is down, and then as a splash. One
/// that leaves the box comes in again on the other side, so where it is out before it lands it is there for
/// all its time. Worked out with some of them, made all over the box.
fn lasts(base: usize, entry: usize, frame: usize, highest: Highest, m: &Mem) -> Option<f32> {
    let two = |at: usize| Some(between(m.float(at)?, m.float(at + 4)?));
    let three = |at: usize| Some([m.float(at)?, m.float(at + 4)?, m.float(at + 8)?]);
    let (life, speed) = (two(entry + LIVES)?, two(frame + FALLS.start)?);
    let (middle, sides) = (three(frame + MIDDLE)?, three(frame + BOX)?);
    let [Some(right), Some(ahead), Some(up)] = RVA_AXES.map(|at| three(base + at)) else { return None };
    let axes = [right, ahead, up];
    let half = |i: usize| (0..3).map(|k| (axes[k][i] * sides[k]).abs()).sum::<f32>() * 0.5;
    let high = highest([middle[0] - half(0), middle[1] - half(1), middle[0] + half(0), middle[1] + half(1)]);
    // The ground is below the feet of whoever looks: the highest thing may be a house beside him. And it is
    // never below the sea.
    let eyes = middle[2] - ahead[2] * sides[1] * 0.5;
    let ground = high.unwrap_or(f32::MAX).max(0.0).min(eyes - STANDS);
    let one = |n: usize| {
        let at = [n % SOME, n / SOME % SOME, n / SOME / SOME].map(|i| (i as f32 + 0.5) / SOME as f32 - 0.5);
        let over = middle[2] - ground + (0..3).map(|k| at[k] * sides[k] * axes[k][2]).sum::<f32>();
        let out = (0..3).map(|k| (0.5 + at[k] * axes[k][2].signum()) * sides[k] / axes[k][2].abs().max(1.0e-6)).fold(f32::MAX, f32::min);
        match over {
            _ if over <= 0.0 => 0.0,
            _ if over > out => life,
            _ => (over / speed).min(life) + SPLASH,
        }
    };
    let all = SOME * SOME * SOME;
    Some((0..all).map(one).sum::<f32>() / all as f32)
}

// ------------------------------------------------------------------ the worker's part

/// The rain that falls now, as the table and the shaders have it.
struct Rain {
    entry: usize,
    copy: Record,
    size: [f32; 2],
    depth: f32,
}

/// Makes the farther ones what they are to be, and says which of them fall.
pub(super) struct Showers {
    told: &'static Told,
    /// The program is the one known.
    known: bool,
    /// What is in: which kind of rain, how many boxes there are to be, and which of them there are.
    is: Option<(u32, usize, [bool; FREE.len()])>,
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

    /// At each look while no snow of ours falls; `choice` in the menu, and whether kinds of ours `can` be kept.
    /// Whether it is to rain farther off: then the list has to be longer, in dry weather already.
    pub(super) fn look(&mut self, base: usize, choice: u8, can: bool, m: &Mem, words: Words) -> bool {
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
        let rain = rain(base, kind as usize, m, words);
        let made: [Option<String>; FREE.len()] = std::array::from_fn(|i| {
            let made = rain.as_ref().filter(|_| i < n).and_then(|rain| self.same(base, i, boxes(n, rain.depth)[i], rain, m, words));
            if made.is_none() {
                self.told.deep[i].store(0, Ordering::Release);
            }
            made
        });
        let is = (kind, n, made.each_ref().map(Option::is_some));
        if self.is.replace(is) != Some(is) {
            let own = rain.map_or_else(|| "not as known".to_owned(), |r| format!("{:.2} x {:.2} cm, up to {:.0} m", r.size[0], r.size[1], r.depth));
            let boxes: Vec<String> = made.into_iter().flatten().collect();
            let missing = if boxes.len() < n { "; another kind is not as known" } else { "" };
            tracing::info!("snow: rain up to {:.0} m: beside the game's own of kind {kind} ({own}) {:.2} of it in each of {} more boxes{}{missing}", FAR[n - 1], PARTS[n - 1], boxes.len(), boxes.concat());
        }
        let held = f32::from_bits(self.told.held.load(Ordering::Acquire));
        if held < 1.0 && !std::mem::replace(&mut self.said, true) {
            tracing::info!("snow: the game's own list has room for {held:.2} of the rain near the camera now, and no more comes with the longer one");
        }
        true
    }

    /// Makes the drops of one of the free kinds more of that rain, in a box so deep, and lets them fall: what
    /// they are, for the log. While anything of it changes none falls. None: something is not as known.
    fn same(&self, base: usize, i: usize, deep: f32, rain: &Rain, m: &Mem, words: Words) -> Option<String> {
        let (kind, name) = FREE[i];
        let at = table(base, m)? + kind * KIND_LEN;
        come(at, 1.0, m).filter(|v| *v > 0.0 && m.word(at) == Some(name))?;
        let made = size(at, m)?;
        let drawn = drawn(&rain.copy, rain.size, made)?;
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
        self.told.deep[i].store(deep.to_bits(), Ordering::Release);
        let [_, (_, rise), (_, most), ..] = drawn;
        Some(format!(", {deep:.0} m of kind {kind} ({:.2} x {:.2} cm, {:.2} wide at 20 m, up to {most:.1} times as long)", made[0], made[1], made[0] * (rise * 20.0).min(1.0)))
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
fn rain(base: usize, kind: usize, m: &Mem, words: Words) -> Option<Rain> {
    let entry = table(base, m)? + kind * KIND_LEN;
    m.word(entry).filter(|name| RAINS.contains(name))?;
    let depth = m.float(entry + DEPTH).filter(|d| (1.0..=DEEPEST).contains(d))?;
    let copy = words(kind, &[]).filter(|c| c[DEPTH_COPY / 4] == depth.to_bits() && c[DOES / 4] & 1 != 0)?;
    Some(Rain { entry, copy, size: size(entry, m)?, depth })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{CHOICES, RAIN_FAR};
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
        Has(7, 0x28A1_EEFC, 15.0, [1.0, 8.4e6], [1.0, 0.0, 0.0], [3.0, 5.0], [-1; 4], &[(0.0, [0.7, 3.5, 2.2, 14.5])], &[(0.0, [0.3])], &[(0.0, [5.0, 6.0])], &[(0.0, [1.0])]),
        Has(0, 0xFA37_E4E2, 15.0, [1.0, 8.4e6], [1.0, 0.0, 0.0], [3.0, 7.0], [-1; 4], &[(0.0, [1.0, 1.0, 1.3, 1.4])], &[(0.0, [0.3])], &[(0.0, [5.0, 6.0])], &[(0.0, [1.0])]),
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
    }

    impl World {
        fn new(room: u32) -> World {
            let w = World {
                words: RefCell::default(), copies: RefCell::default(), told: Box::leak(Box::new(Told::new())), puts: Cell::new(0), looks: Cell::new(false), records: Cell::new(0),
                eyes: Cell::new([100.0, -50.0, 4.7]), up: Cell::new(-0.06), wind: Cell::new(6.0), highest: Cell::new(Some(40.0)), hail: Cell::new(None),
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
        /// The worker's look.
        fn look(&self, showers: &mut Showers, choice: u8) -> bool {
            self.looks.set(true);
            let is = self.run(|m, words| showers.look(AT, choice, true, m, words));
            self.looks.set(false);
            is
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
                self.run(|m, _| put_in(AT, self.told, &|_| self.highest.get(), m));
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

    /// What the menu says is how far the deepest box goes, and each is deeper than the game's own.
    #[test]
    fn the_choices_are_what_the_menu_says() {
        let menu = &CHOICES[RAIN_FAR];
        let said: Vec<String> = std::iter::once(20.0).chain(FAR).map(|m: f32| format!("{m:.0} m")).collect();
        assert_eq!((menu.choices.to_vec(), menu.choices[usize::from(menu.default)]), (said.iter().map(String::as_str).collect(), "40 m"));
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
    /// it comes. Beyond it comes a part of that, in boxes as deep as they should be, which falls as fast and goes
    /// as far with the wind.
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
                        assert!((comes as f32 - was[0].1 as f32 * PARTS[n - 1]).abs() <= 1.01, "{kind} {n} {hard}: {comes} of {}", was[0].1);
                        assert_eq!(w.deep(free), [boxes(n, plain.deep(kind)[0])[i]; 2]);
                        let of = |kind: usize| FALLS.step_by(4).map(|o| w.float(FRAME + kind * FRAME_LEN + o)).collect::<Vec<_>>();
                        assert_eq!(of(free), of(kind));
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
                assert!(asks.0 >= 0 && n as f32 <= was[0].1 as f32 * 0.35 + 1.0, "{t}: {n} of {}", was[0].1);
                let same = |o: usize| w.copies.borrow()[kind][o / 4] == w.copies.borrow()[rain][o / 4];
                assert!([0, 4, 8, 12, DOES].into_iter().all(same) && w.deep(kind)[0] == w.deep(kind)[1] && w.deep(kind)[0] > w.deep(rain)[0], "{t}: {kind} for {rain}");
            }
        }
        assert!(seen.iter().all(|n| *n > 300), "{seen:?}");
        assert_eq!(w.own().1, plain.own().1);
    }

    /// How wide and long a drop is drawn so far off (m), going so fast (m/s), by a kind's numbers.
    fn seen(w: &World, kind: usize, off: f32, fast: f32) -> [f32; 2] {
        let [across, along] = w.run(|m, _| size(TABLE + kind * KIND_LEN, m)).unwrap();
        let of = |o: usize| f32::from_bits(w.copies.borrow()[kind][o / 4]);
        let by = of(NEAR_COPY) + (off * of(RISE_COPY)).min(1.0) * (1.0 - of(NEAR_COPY));
        let [most, from, slope] = LONGER.map(of);
        [across * by, along * by * (1.0 + ((fast - from) * slope).clamp(0.0, 1.0) * (most - 1.0))]
    }

    /// The farther ones are as wide in the picture at each distance to the end of their box as the game's own at
    /// three quarters of theirs, and nearer by than that never wider than those. Only thunder's are so large that
    /// these are not made wide enough for all of it. And they are as long for their width as the game's own,
    /// however fast they are.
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
                        let shape = |kind: usize| seen(&w, kind, 12.0, fast)[1] / seen(&w, kind, 12.0, fast)[0];
                        assert!((shape(free) / shape(kind) - 1.0).abs() < 1.0e-2 || fast < 3.7 && shape(free) < shape(kind) * 1.7, "{kind} {free} {fast}: {} for {}", shape(free), shape(kind));
                    }
                }
            }
        }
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
        assert!(w.run(|m, _| (rain(AT, STORM, m, &|_, _| None).is_none(), table(AT, m).is_none())) == (true, true));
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
        let all = [(STORM as u32, 1400), (18, 217), (3, 490)];
        assert_eq!(falls(), all);
        assert_eq!((w.deep(3), w.copies.borrow()[3][0x78 / 4]), ([40.0; 2], 77));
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
        let (mut s, mut blood) = (showers(&w), super::super::blood::Rain::default());
        w.frame(16.0, RAIN, true);
        w.look(&mut s, 3);
        let colour = |kind: usize| -> Vec<u32> { (0x78..0x84).chain(0x98..0xA4).step_by(4).map(|o| w.copies.borrow()[kind][o / 4]).collect() };
        let water = colour(STORM);
        for on in [true, false, true] {
            let read = |at: usize| w.word(at);
            blood.look(AT, on, 1, &Mem { read: &read, write: &|_, _| false, byte: &|_, _| false }, |kind, put| w.words_of(kind, put));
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
            let falls = |kind: usize| FALLS.step_by(4).map(|o| w.word(FRAME + kind * FRAME_LEN + o)).collect::<Vec<_>>();
            for t in 1..400 {
                let made = w.frame(16.0, dry, true);
                assert!(made.iter().all(|(kind, n)| *n == 0 || FREE.iter().all(|f| f.0 as u32 != *kind)), "{how} {t}: {made:?}");
                let there = t as f32 * 0.016 <= 5.0;
                assert!((0..3).all(|i| w.is_there(i) == there), "{how} {t}");
                assert_eq!(w.ptr(AT + RVA_RAINS) != 0, there || how > 0, "{how} {t}");
                assert!(!there || FREE.iter().all(|f| falls(f.0) == falls(STORM)), "{how} {t}");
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
            w.copies.borrow_mut()[7][0x40] ^= 1;
            w.looks.set(true);
            w.run(|m, words| s.look(AT, 3, true, m, &|kind, put| if kind == 7 && refuses { None } else if put.is_empty() { words(kind, put) } else { words(kind, &[]) }));
            w.looks.set(false);
            assert_eq!(falls(&w), [true, false, true]);
        }
        // Nor does any fall where the program is another, or kinds of ours cannot be kept.
        s.known = false;
        assert!(!w.look(&mut s, 3) && falls(&w) == [false; 3]);
        s.known = true;
        assert!(w.look(&mut s, 3) && falls(&w) == [true; 3]);
        assert!(!w.run(|m, words| s.look(AT, 3, false, m, words)) && falls(&w) == [false; 3]);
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
            // How much of the rain, of its splashes and of the gust, and of the farther ones for one of the rain.
            let [rain, splash, gust] = [of(STORM)[0], of(18)[0], *of(STORM).get(1).unwrap_or(&0.0)];
            let come = |hard: f32| w.run(|m, _| come(TABLE + STORM * KIND_LEN, hard, m)).unwrap() * 100.0;
            [rain / come(hard), splash / come(hard * 0.3), gust / come(1.0) * 2.0, of(3)[0] / rain]
        };
        let near = |is: [f32; 4], to: [f32; 4]| assert!(is.iter().zip(to).all(|(a, b)| (a - b).abs() < 0.02), "{is:?} for {to:?}");
        // On the ground, beside houses: so long is a drop there until it is down.
        near(much(0.4, 1), [1.0, 1.0, 1.0, 0.35]);
        let [rain, splash, gust, far] = much(0.6, 1);
        near([rain, splash, 0.0, far], [1.0, 1.0, 0.0, 0.35]);
        assert!((0.5..0.8).contains(&gust), "{gust}");
        let [rain, splash, gust, far] = much(1.0, 3);
        assert!((0.75..0.9).contains(&rain) && (splash, gust) == (0.0, 0.0) && (far - 0.25).abs() < 0.01, "{rain} {far}");
        // High up it is there for all its time, 4.5 s.
        w.eyes.set([0.0, 0.0, 90.0]);
        near(much(0.6, 1), [16384.0 / 14000.0 / 4.5, 0.0, 0.0, 0.35]);
        near(much(1.0, 1), [16384.0 / 30000.0 / 4.5, 0.0, 0.0, 0.35]);
        near(much(0.2, 1), [1.0, 1.0, (16384.0 - 2310.0 * 4.5 - 1.3 * 175.0) / 15000.0 / 4.5, 0.35]);
        // Among higher houses, or where that cannot be told, he stands.
        for high in [Some(120.0), None] {
            w.highest.set(high);
            let is = much(0.6, 1);
            near([is[0], is[1], 0.0, is[3]], [1.0, 1.0, 0.0, 0.35]);
        }
        // Over the sea, whatever is said to be below it.
        w.highest.set(Some(-60.0));
        w.eyes.set([0.0, 0.0, 4.0]);
        assert!((much(0.6, 1)[0] - 1.0).abs() < 0.01);
        // The game's own list holds them by itself. Those farther off get what is left there, so they come last.
        w.set(AT + RVA_ROOM, OWN_ROOM);
        w.eyes.set([0.0, 0.0, 90.0]);
        near(much(1.0, 2), [1.0, 1.0, 1.0, 0.3]);
        w.hail.set(Some(0.5));
        let made = w.frame(100.0, Asks(STORM as i32, 1.0, 0.5, 1.0, true), true);
        assert_eq!(made.iter().map(|f| f.0).collect::<Vec<_>>(), [5, 18, 5, 18, 4, 3, 7, 0]);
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
            let is = w.run(|m, _| lasts(AT, TABLE + STORM * KIND_LEN, FRAME + STORM * FRAME_LEN, &|_| w.highest.get(), m)).unwrap();
            assert!((is / time - 1.0).abs() < 0.12, "{high} {up}: {is} for {time}");
        }
        // The area asked for is all that the box is over.
        w.eyes.set([1000.0, 2000.0, 50.0]);
        w.up.set(0.0);
        w.frame(16.0, RAIN, false);
        let area = Cell::new([0.0; 4]);
        w.run(|m, _| lasts(AT, TABLE + STORM * KIND_LEN, FRAME + STORM * FRAME_LEN, &|of| { area.set(of); None }, m));
        let wide = 20.0 * SEES[0] * SEES[1] * 0.5;
        assert!(area.get().iter().zip([1000.0 - wide, 2000.0, 1000.0 + wide, 2020.0]).all(|(a, b)| (a - b).abs() < 0.01), "{:?}", area.get());
    }
}
