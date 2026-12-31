//! How far from the camera the flakes fall, and how many. The game makes them in a box in front of
//! the camera that is 27 m deep, and as wide and high as what the camera sees at its far end:
//! beyond it the air is empty. That depth and how many flakes come in a second are numbers of the
//! kind of drop that is our snow in the game's own table, read by the game each frame. The game
//! knows that kind as hail ([`super::drops`]).
//!
//! A deeper box alone would thin them out near the camera, so as many more come as it is larger.
//! But it is higher, too, and a flake is there for 3 to 6 s and no longer: from the game's own box
//! most are on the ground by then, from a higher one more are still in the air. With as many made in
//! each part of the box there are 1.6 times the game's own near the camera with one of 43 m, and would
//! be twice that with the largest ([`FULLER`]).
//!
//! And one deeper box is not enough. Most of what is seen is far off then, two of three flakes in a box
//! of 43 m and nine of ten in one of 108 m. And what the wind takes out of it at the far end comes in again
//! at the near one, but higher, by as much as the camera looks down over all its depth: with the wind from
//! behind it falls past the player, and before him are only the few made there. It looks as if snow fell
//! over there and not around him. So the first box is hardly deeper than the game's own and has more flakes
//! ([`FIRST`]), and one to three kinds of the game's table that nothing asks for fall with it, made into the
//! same flakes, in boxes that are deeper each, the last as deep as chosen ([`beyond`]). As many come in each
//! of them, so it snows less and less the farther off it is, and near the camera always the same.
//!
//! They must have room in the game's list of particles, which it makes once, as it starts, for 16384.
//! So [`room`] asks for a longer one just before that, and no more flakes come than the list has room
//! for. So that none falls through a roof the game draws all that is under the boxes from above, into
//! a picture of 1024 x 1024 points: under a larger box that is more work, and the edge of a roof is
//! less exact (0.05 m with the game's own box, 0.2 m with the largest).
//!
//! A flake is some 2 cm across. From 25 m on that is hardly a pixel, and less where the game is
//! drawn smaller and scaled up: it is in one frame and not in the next, and the smoothing over time
//! takes it out of the picture. However far they fell, nobody saw it. So with a deeper box they are
//! larger the farther off they are ([`Larger`]), and those near the camera as ever.
//!
//! Rain has the same list, and the game sorts all of it each frame, however few drops there are.
//! But it goes by a number of its own, not by the length of the buffers. So that number is only as
//! high as the snow needs, only while snow falls, and else the game's own: rain looks and costs
//! what it always did, but for whoever has it fall farther off, too ([`super::showers`]). With another
//! number the list has to begin empty. The game sees to that whenever rain or snow begins after none,
//! and does it once more when asked, so it is asked at once: what is in the air then is gone, and the
//! air fills again in some 5 s.

use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};

use super::super::builder::fnv1a;
use super::drops::{RECORD, Record};
use super::kinds::Kind;
use super::{BASE, rd, wr};

/// For how many particles the list may be: the game's own number, what we ask for where it has no
/// memory to spare (4 MB more), and the most (80 MB, which only heavy snow at the farthest asks
/// for). All that is made or run by it stays well within what a graphics card can do at once (4096
/// groups of 64), and a flake's place in the list is a number of 32 bits. The list is sorted by
/// halves, to and fro between two buffers, so these are powers of two. With one of those left out it
/// would end in the wrong buffer, and the game would have to copy it: with its own number it never
/// does, so nobody knows whether it can.
const ROOMS: [u32; 4] = [0x4000, 0x1_0000, 0x4_0000, 0x10_0000];
pub(super) const OWN_ROOM: u32 = ROOMS[0];
const SOME_ROOM: u32 = ROOMS[1];
const MOST_ROOM: u32 = ROOMS[3];
pub(super) const RVA_ROOM: usize = 0x9E6_FC38;
/// What stands after it: -1, then 0, 1, 1, 1 as bytes.
const AFTER_ROOM: [u32; 2] = [u32::MAX, 0x0101_0100];
/// The last of those bytes. With 1 there the game empties the list in the next frame, as after
/// making it, and puts 0 back. It does so just before it makes that frame's drops, and only then
/// reads how many come: with none to come the list stays empty.
const RVA_EMPTY: usize = 0x9E6_FC43;
/// The buffers made for that many: the particles, those free, those to be drawn. Each says for how
/// many it is, and how long one is.
const RVA_MADE: [usize; 3] = [0x9E6_EFE8, 0x9E6_F008, 0x9E6_F048];
const MADE_LEN: [u32; 2] = [0x44, 4];
const MADE_COUNT: usize = 0x08;
const MADE_ONE: usize = 0x0C;

/// The memory the game makes them in: how much there is, and how much is given out. It never grows,
/// and the game ends where something does not fit. A console's (1277 or 2199 MB) has little to
/// spare; launchers for the PC make it larger.
const RVA_MEMORY: usize = 0x71C_2808;
const MEMORY_ALL: usize = 0x30;
const MEMORY_OUT: usize = 0x58;
const MEMORY_LARGE: u64 = 0xE000_0000;
const MEMORY_SPARE: u64 = 96 << 20;

/// The table of the kinds of drops (where it is, and before that how many), each this long.
pub(super) const RVA_KINDS: usize = 0x9E6_FC60;
pub(super) const RVA_KINDS_COUNT: usize = 0x9E6_FC5C;
pub(super) const KINDS: u32 = 26;
pub(super) const KIND_LEN: usize = 0x240;
pub(super) const SNOW: usize = super::SNOW_RECORD;
/// joaat of its name, "hail_drop", at the start of its entry.
pub(super) const SNOW_NAME: u32 = 0x62F8_544C;
/// How deep the box is (m), and the numbers that tell the entry is the one known: two beside it, how
/// large a flake is drawn (see [`Larger`]), and for how long it is there (from, to, in s).
pub(super) const DEPTH: usize = 0x128;
pub(super) const OWN_DEPTH: f32 = 27.0;
const KNOWN: [(usize, f32); 5] = [(0x12C, 150.0), (0x120, 1.0), (0x124, 3.0), (0xB8, 3.0), (0xBC, 6.0)];
/// So long is one there, taken together (s): 4.5 high up in the air, but near the ground most have
/// landed long before (0.6 to 1.2). A full list does no harm: no more are made until some are gone. So
/// only in a thick snowfall, seen from high up, there can be fewer than chosen.
const LIVES: f32 = 2.0;
/// How many come (thousands a second) by how hard it snows: a list of (0 to 1, how many), each a
/// vector of four, with its length (u16) after its place. Without a list one vector for all.
pub(super) const RATE: usize = 0x98;
const RATE_ALONE: usize = 0x18;
pub(super) const MOST_KEYS: usize = 16;
const TRIES: u32 = 20;
pub(super) const KEY_LEN: usize = 0x20;
pub(super) const KEY_VALUE: usize = 0x10;
/// That of the snow is one number however hard it snows. Only to know how long a list to ask for,
/// before there is a table.
const OWN_RATE: f32 = 1.75;
/// How fast they fall by how hard it snows: such a list, too, of one that always counts (from, to, in
/// m/s).
const SPEED: usize = 0x60;
/// The same number of the depth in the copy of the entry for the shaders.
pub(super) const DEPTH_COPY: usize = super::drops::DEPTH;
/// The game makes no more than this in a frame, and we count on no less than 35 frames a second:
/// with fewer the largest choice has not quite as many.
const MOST_A_FRAME: f32 = 4096.0;
const FRAMES: f32 = 35.0;
/// What makes it rain and snow now: which kind, +4 and +8, how much of the rate, and how hard. Each
/// is there for 5 s after its last drop or flake was made. With snow there is one of rain, too, that
/// is not hard at all.
pub(super) const RVA_RAINS: usize = 0x9E6_FE70;
pub(super) const RVA_FALLS: usize = 0x9E6_FE78;
/// A frame begun before the number was changed is over after this long (ms).
const MOMENT: u64 = 100;
/// The last flakes are down after this long (ms): one lives 6 s at most. What falls then without
/// rain is hail of the game's own.
const LAST: u64 = 6500;

/// The menu's choices: how many times as large the box is, and how many times as many flakes there
/// are.
const SIZES: [f32; 6] = [1.0, 4.0, 8.0, 16.0, 32.0, 64.0];
const AMOUNTS: [f32; 4] = [0.5, 1.0, 1.5, 2.5];
/// For each of those boxes: how many times as many flakes as from the game's own are in the air near
/// the camera (up to 10 m), with as many made in each part of it. Counted in the open, in a copy of
/// what the game's shaders do. It is about how much higher the box is, but no flake falls farther
/// than some 38 m in its time.
const FULLER: [f32; 6] = [1.0, 1.6, 1.9, 2.4, 2.9, 3.2];
/// Which of them is 43 m deep. There, and with a smaller box, as many are made in each part
/// of it as the game does; with a larger one so many that there are no more near the camera than there.
/// All that is for one box alone.
const USUAL_SIZE: usize = 1;

/// With more than one: how large the first is (30 m deep) and how many times as many flakes come in it,
/// which is some twice as many near the camera as from the game's own. And how many come in each of those
/// beyond it.
const FIRST: f32 = 1.371_742;
const FIRST_GETS: f32 = 2.8;
const EACH_GETS: f32 = 0.6;
/// The kinds of the game's own that fall there, the first in the deepest box: "snow_heavy_drop",
/// "blizzard2_drop" and "snow_light_drop", with their places in the table. No weather asks for any of them,
/// and their flakes are about as large as ours: of 2, 2.5 and 1.7 cm.
pub(super) const BEYOND: [(usize, u32); 3] = [(9, 0x0B98_D9AA), (1, 0x40B9_76D2), (10, 0x79A0_00BC)];
/// What they get of our snow's in the table. The names of its pictures, four of two words each: those of
/// their own are not among the ones the game loads, and while one of what falls is missing it draws nothing
/// at all. And what else the game reads there in each frame: what comes of a drop, and how far the box goes
/// ahead of a fast camera.
pub(super) const LIKE_OURS: [std::ops::Range<usize>; 5] = [0x08..0x38, 0x50..0x60, 0xE4..0xE8, 0xF0..0xFC, 0x21C..0x228];
/// The longest any of them is there, in the shaders' copy (s): so long the game keeps its record of
/// what falls after no more is made.
pub(super) const LONGEST: (usize, f32) = (0x24, 5.0);
/// The game's function that keeps the record of one kind that falls: how long since the last frame,
/// which kind (-1: none any more), whether it begins to fall, how hard, two more numbers of the
/// record, and where it is said which record it is. It calls it for the rain and for the hail, in
/// each frame. What its first 45 bytes come to, and 41 that show what stands where in the record.
const RVA_KEEPS: usize = 0xE5_FBD0;
const KEEPS: u64 = 0xD7B7_D716_8F88_BEF4;
const RVA_KEPT: usize = 0xE5_FD8C;
const KEPT: u64 = 0xF98E_30CB_B599_D907;
/// All records of what falls: how many, and where each is.
const RVA_ALL_COUNT: usize = 0x9E6_FFC8;
const RVA_ALL: usize = 0x9E6_FEC8;
pub(super) const MOST_ALL: u32 = 32;

/// What [`room`] did: 0 not asked yet, else the numbers of [`said_room`].
static ASKED: AtomicU32 = AtomicU32::new(0);
const GOT: u32 = 1;
const MADE_ALREADY: u32 = 2;
const NOT_KNOWN: u32 = 3;

/// Memory, a word at a time.
pub(super) struct Mem<'a> {
    pub(super) read: &'a dyn Fn(usize) -> Option<u32>,
    pub(super) write: &'a dyn Fn(usize, u32) -> bool,
    /// One byte, where the game writes those beside it.
    pub(super) byte: &'a dyn Fn(usize, u8) -> bool,
}

pub(super) const GAME: Mem<'static> = Mem { read: &rd::<u32>, write: &wr::<u32>, byte: &wr::<u8> };

impl Mem<'_> {
    pub(super) fn word(&self, at: usize) -> Option<u32> {
        (self.read)(at)
    }
    pub(super) fn float(&self, at: usize) -> Option<f32> {
        self.word(at).map(f32::from_bits)
    }
    fn long(&self, at: usize) -> Option<u64> {
        Some(u64::from(self.word(at)?) | u64::from(self.word(at + 4)?) << 32)
    }
    pub(super) fn ptr(&self, at: usize) -> Option<usize> {
        let p = self.long(at)? as usize;
        (p > 0x10000 && p >> 47 == 0 && p.is_multiple_of(4)).then_some(p)
    }
    fn none(&self, at: usize) -> bool {
        self.long(at) == Some(0)
    }
    fn put(&self, at: usize, v: f32) -> bool {
        self.word(at) == Some(v.to_bits()) || (self.write)(at, v.to_bits())
    }
}

/// What is to fall, against the game's own.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Fall {
    /// How many times as many flakes come.
    many: f32,
    /// How many times as large the box is.
    size: f32,
    /// For how many particles the list has to be.
    room: u32,
    /// How large each box beyond that one is and how many times as many as the game's own come in it; 0:
    /// there is none.
    far: [[f32; 2]; BEYOND.len()],
    kind: Kind,
}

const OWN: Fall = Fall { many: 1.0, size: 1.0, room: OWN_ROOM, far: [[0.0; 2]; BEYOND.len()], kind: Kind::OWN };

impl Fall {
    /// How many times as large the whole of it is.
    fn whole(&self) -> f32 {
        self.far.iter().fold(self.size, |a, b| a.max(b[0]))
    }
}

/// [`FULLER`] for any box, by its depth.
fn fuller(size: f32) -> f32 {
    let i = SIZES.iter().rposition(|s| *s <= size).unwrap_or(0).min(SIZES.len() - 2);
    let deep = |s: f32| s.cbrt();
    FULLER[i] + (FULLER[i + 1] - FULLER[i]) * (deep(size) - deep(SIZES[i])) / (deep(SIZES[i + 1]) - deep(SIZES[i]))
}

/// How many times as many flakes a box so many times as large gets, before what is chosen.
fn gets(size: f32) -> f32 {
    size * (FULLER[USUAL_SIZE] / fuller(size)).min(1.0)
}

/// The boxes beyond the first where snow falls as far as one so large, which the first of these is. Each is as
/// many times as deep as the one after it. The farther it falls the more of them there are.
fn beyond(size: f32) -> [[f32; 2]; BEYOND.len()] {
    let by = depth(size) / depth(FIRST);
    let n = if by < 1.6 { 1 } else if by < 2.5 { 2 } else { BEYOND.len() };
    std::array::from_fn(|i| if i < n { [FIRST * by.powf(3.0 * (n - i) as f32 / n as f32), EACH_GETS] } else { [0.0; 2] })
}

/// What is chosen (which of [`SIZES`], which of [`AMOUNTS`]) with a list made for so many and the
/// game's own rates, of such a kind of snow; with `more` boxes than one if that can be. Where there is
/// no room for all of it fewer come, or from one box alone not as far off, but never less far than the
/// game's. The list is for `times` as many: as another weather may bring them, so that it does not have
/// to begin anew then.
fn falls(chosen: [u8; 2], made: u32, rates: &[f32], (kind, times): (Kind, f32), more: bool) -> Fall {
    let of = |from: &[f32], v: u8| from[usize::from(v).min(from.len() - 1)];
    let most = grows(made, rates);
    let mut size = of(&SIZES, chosen[0]);
    let mut amount = of(&AMOUNTS, chosen[1]) * kind.many;
    let least = if size > 1.0 { SOME_ROOM } else { OWN_ROOM };
    let room = |many: f32| ROOMS.into_iter().find(|r| *r >= made || *r >= least && many * times.max(1.0) <= grows(*r, rates)).unwrap_or(MOST_ROOM);
    if more && size > 1.0 {
        let far = beyond(size);
        let all = far.iter().fold(FIRST_GETS, |a, b| a + b[1]);
        amount = amount.min(most / all);
        return Fall { many: FIRST_GETS * amount, size: FIRST, room: room(all * amount), far: far.map(|[size, many]| [size, many * amount]), kind };
    }
    amount = amount.min(most);
    if gets(size) * amount > most {
        let (mut fits, mut not) = (1.0, size);
        for _ in 0..24 {
            let mid = (fits + not) * 0.5;
            if gets(mid) * amount > most { not = mid } else { fits = mid }
        }
        size = fits;
    }
    let many = gets(size) * amount;
    Fall { many, size, room: room(many), kind, ..OWN }
}

/// How long a list to ask for: as `chosen` needs, where the memory is `large`.
/// Whoever has them fall farther than the game does gets at least the second number: it takes little, and
/// most other choices work with it at once.
fn asks(chosen: [u8; 2], kind: Kind, large: bool) -> u32 {
    match falls(chosen, MOST_ROOM, &[OWN_RATE], (kind, 1.0), true).room {
        OWN_ROOM => OWN_ROOM,
        _ if !large => SOME_ROOM,
        room => room,
    }
}

/// Asks for a longer list of particles, as `chosen` before the start, with the kind of snow that needs
/// most, or as `rain` farther off needs it. Only between the start of the game's program, which sets its
/// own number, and the making of the buffers: they are then made for ours. Too late, or with another
/// number there, nothing is changed.
pub(super) fn room(base: usize, chosen: [u8; 2], kind: Kind, rain: bool) {
    ask(base, chosen, kind, rain, &GAME);
}

/// For how many the list is while no snow of ours falls. That is so in dry weather, too, when it costs
/// nothing: so nothing has to begin anew when it begins to rain.
fn resting(rain: bool) -> u32 {
    if rain { SOME_ROOM } else { OWN_ROOM }
}

/// Whether so many bytes more still leave the game some: without any left it ends.
pub(super) fn fits(base: usize, bytes: usize, m: &Mem) -> bool {
    let at = |at: usize| m.long(base + RVA_MEMORY + at);
    let (Some(all), Some(out)) = (at(MEMORY_ALL), at(MEMORY_OUT)) else { return true };
    all < out || all - out >= bytes as u64 + MEMORY_SPARE
}

/// Whether the game has more memory than a console's.
pub(super) fn roomy(base: usize, m: &Mem) -> bool {
    m.long(base + RVA_MEMORY + MEMORY_ALL).is_some_and(|all| all >= MEMORY_LARGE)
}

fn ask(base: usize, chosen: [u8; 2], kind: Kind, rain: bool, m: &Mem) {
    let large = roomy(base, m);
    let to = asks(chosen, kind, large).max(resting(rain));
    // With the game's own snow and rain all is left as it is.
    if ASKED.load(Ordering::Acquire) == GOT || to == OWN_ROOM {
        return;
    }
    let at = base + RVA_ROOM;
    let how = if RVA_MADE.iter().any(|r| !m.none(base + r)) {
        MADE_ALREADY
    } else if m.word(at) == Some(OWN_ROOM)
        && AFTER_ROOM.iter().enumerate().all(|(i, w)| m.word(at + 4 + i * 4) == Some(*w))
        && (m.write)(at, to)
    {
        GOT
    } else {
        NOT_KNOWN // or before the game's program has set it: asked again when it makes its device
    };
    ASKED.store(how, Ordering::Release);
}

fn said_room() -> &'static str {
    match ASKED.load(Ordering::Acquire) {
        GOT => "asked for in time",
        MADE_ALREADY => "made before it could be asked for",
        NOT_KNOWN => "not the number known",
        _ => "not asked for",
    }
}

/// For how many particles the buffers were made; None before that.
fn made(base: usize, m: &Mem) -> Option<u32> {
    let of = |i: usize| {
        let at = m.ptr(base + RVA_MADE[i])?;
        m.word(at + MADE_COUNT).filter(|n| ROOMS.contains(n) && m.word(at + MADE_ONE).is_some_and(|w| w & 0xFFF == MADE_LEN[i]))
    };
    of(0).filter(|n| of(1) == Some(*n))
}

/// Whether only the last flakes still fall: no more are made, and it does not rain.
fn last_ones(base: usize, m: &Mem) -> bool {
    let rains = m.ptr(base + RVA_RAINS).is_some_and(|at| [4, 8].iter().all(|o| m.float(at + o).is_some_and(|v| v > 0.0)));
    m.ptr(base + RVA_FALLS).is_some() && !rains
}

/// The snow's entry as it is now.
#[derive(Clone, Debug, PartialEq)]
struct Snow {
    at: usize,
    keys: usize,
    depth: f32,
    rates: Vec<f32>,
    /// How fast they fall, and where that is. None: not as known, and left alone.
    speed: Option<(usize, [f32; 2])>,
}

impl Snow {
    /// Whether that is the same entry, whatever its numbers.
    fn same(&self, is: &Snow) -> bool {
        (self.at, self.keys, self.rates.len()) == (is.at, is.keys, is.rates.len())
    }

    /// So many times as many flakes come as with these.
    fn come(&self, many: f32, m: &Mem) -> bool {
        self.rates.iter().enumerate().fold(true, |good, (i, r)| m.put(self.keys + i * KEY_LEN + KEY_VALUE, r * many) && good)
    }

    /// They fall as fast as that kind does.
    fn sink(&self, kind: Kind, m: &Mem) {
        if let Some((at, own)) = self.speed {
            let to = kind.fall.unwrap_or(own);
            m.put(at, to[0]);
            m.put(at + 4, to[1]);
        }
    }
}

/// Where the one speed of a kind's entry is, and what it is.
fn speed(entry: usize, m: &Mem) -> Option<(usize, [f32; 2])> {
    let at = only(entry + SPEED, m)?;
    let is = [m.float(at)?, m.float(at + 4)?];
    is.iter().all(|v| (0.5..60.0).contains(v)).then_some((at, is))
}

/// Where the only value of a list is; None: it has more, or none.
pub(super) fn only(list: usize, m: &Mem) -> Option<usize> {
    Some(m.ptr(list).filter(|_| m.word(list + 8).is_some_and(|n| n as u16 == 1))? + KEY_VALUE)
}

/// There is no table: the game has not made it yet, or has let go of it.
const NOT_YET: &str = "no table";

/// Reads it; the error says what is not as known.
fn snow(base: usize, m: &Mem) -> Result<Snow, &'static str> {
    match m.word(base + RVA_KINDS_COUNT) {
        Some(KINDS) => {}
        None | Some(0) => return Err(NOT_YET),
        _ => return Err("the number of kinds"),
    }
    let at = m.ptr(base + RVA_KINDS).ok_or(NOT_YET)? + SNOW * KIND_LEN;
    if m.word(at) != Some(SNOW_NAME) {
        return Err("the name");
    }
    if KNOWN.iter().any(|(o, v)| m.float(at + o).is_none_or(|x| (x - v).abs() > 0.01)) {
        return Err("the numbers beside the depth");
    }
    let depth = m.float(at + DEPTH).filter(|d| (1.0..1000.0).contains(d)).ok_or("the depth")?;
    let n = m.word(at + RATE + 8).ok_or("the rates")? as u16 as usize;
    if !(1..=MOST_KEYS).contains(&n) {
        return Err("how many rates");
    }
    let keys = m.ptr(at + RATE).ok_or("the rates")?;
    let key = |i: usize| Some((m.float(keys + i * KEY_LEN)?, m.float(keys + i * KEY_LEN + KEY_VALUE)?));
    let keyed: Vec<(f32, f32)> = (0..n).map_while(key).collect();
    if keyed.len() != n || keyed.iter().any(|(t, v)| !t.is_finite() || !(0.0..=1000.0).contains(v)) || keyed.windows(2).any(|w| w[1].0 < w[0].0) {
        return Err("the rates");
    }
    Ok(Snow { at, keys, depth, rates: keyed.iter().map(|k| k.1).collect(), speed: speed(at, m) })
}

/// By how much there may be more flakes than the game's: as many as a list for so many holds with
/// each there for its time, and no more than the game makes in a frame.
fn grows(room: u32, rates: &[f32]) -> f32 {
    let top = rates.iter().fold(0.0f32, |a, b| a.max(*b)) * 1000.0;
    (room as f32 / LIVES).min(MOST_A_FRAME * FRAMES).max(top) / top.max(1.0)
}

/// The depth of a box so many times as large.
fn depth(by: f32) -> f32 {
    if by == 1.0 { OWN_DEPTH } else { OWN_DEPTH * by.cbrt() }
}

/// Whether the shaders' copy may be the depth: the game's own or one of ours.
fn a_depth(v: f32) -> bool {
    (OWN_DEPTH..=depth(SIZES[SIZES.len() - 1])).contains(&v)
}

// ------------------------------------------------------------------ larger farther off

/// The game's function that puts the numbers for a frame's drops where the thread that draws takes
/// them. Once a frame, while that one waits; it takes nothing and gives nothing back.
const RVA_NUMBERS: usize = 0x22_F030;
/// What its first 28 bytes come to ([`fnv1a`]), and the 24 near its end that put what is next.
const STARTS: u64 = 0xA241_D746_9607_4EB9;
const RVA_PUTS: usize = 0x22_FA3B;
const PUTS: u64 = 0x641D_8DAE_2274_B2CE;
/// Among them, from the weather's own: how many times as large as their kind all drops of the frame
/// are made, across and along. It writes them anew each time, so nothing adds up in them. Only what
/// makes drops reads them.
pub(super) const RVA_SIZES: usize = 0x9E6_FE30;

/// A drop is drawn with near + part * (1 - near) of the size it was made with, where part goes from
/// 0 at the camera to 1 at some distance and is 1 from there on. The game has 1 for near, so all is
/// 1. In the shaders' copy that is here, and one over the distance (3 m) here. And here, which kind
/// comes of it (-1: none).
pub(super) const NEAR_COPY: usize = 0x18;
pub(super) const RISE_COPY: usize = 0x1C;
const COMES_COPY: usize = 0x00;
pub(super) const OWN_NEAR: f32 = 1.0;
pub(super) const OWN_RISE: f32 = 1.0 / 3.0;

/// How large a flake is drawn, against its own size: this much right at the camera, and by its own
/// size more with each so many m. So near the camera it is as ever, however far they fall: a tenth
/// smaller at 1 m, the same at 3 m, a tenth larger at 5 m. And a middle one (2 cm) has two pixels of
/// a picture that is 1440 high, or one where that is drawn smaller and scaled up. That is so up to
/// 60 m. From there on it does not grow any more, and is a pixel at 108 m: were they all alike to the
/// end, most of them would be there, and look like noise on the screen and not like snow in the air.
///
/// With a second box there are not too many far off, and they grow to the very end of it.
const NEAR: f32 = 0.85;
const GROWN: f32 = 20.0;
const GROWS_TO: f32 = 60.0;

/// For flakes that grow up to there (m): how many times as large they are made, and the shaders' two
/// numbers for that, by which they are drawn so large only there and farther off.
fn law(to: f32) -> (f32, [f32; 2]) {
    let by = NEAR + to / GROWN;
    (by, [NEAR / by, 1.0 / to])
}

/// Whether the shaders' copy may have this there: the game's own or one of ours.
fn a_copy(o: usize, v: f32) -> bool {
    match o {
        DEPTH_COPY => a_depth(v),
        NEAR_COPY => (0.13..=1.01).contains(&v),
        RISE_COPY => (0.009..0.334).contains(&v),
        _ => false,
    }
}

/// The gusts of the rain: how long to the next or for how much longer (s), and whether one blows now.
/// The game counts that down in each frame. They come with snow as well, and what they bring is real
/// rain, as much larger as the flakes. So none begins while those are made larger.
const RVA_GUSTS: usize = 0x9E6_FEA0;
const RVA_GUST_NOW: usize = 0x9E6_FEA4;
/// What falls in them. It is there with any rain, and not in a weather that has no gusts: then the
/// game does not count either, and one that was said to blow before is said to for ever.
const RVA_GUST: usize = 0x9E6_FE80;
const NEVER: f32 = 1.0e9;
/// How long it takes at least and at most once they may again (s).
const SOON: f32 = 1.0;
const LATE: f32 = 120.0;

/// So many frames after a number was changed none is made by the old one any more, and after so many
/// the graphics card is done with those that were.
const BEGUN: u32 = 2;
const DRAWN: u32 = 6;
/// The first at the latest after this long (ms).
const AT_LAST: u64 = 2000;
/// All of that takes half a second. After this long (ms) it is given up for this snowfall, whatever
/// is in the way of it: flakes are as the game has them then, but it snows.
const TOO_LONG: u64 = 5000;
/// From one look to the next (ms), and while something changes.
const LOOKS: u64 = 500;
const SOONER: u64 = 120;

/// What the hooks are told, and what they tell.
struct Told {
    /// How many times as large flakes are made (its bits). 0: as the game makes them.
    larger: AtomicU32,
    /// And how many times as wide and as high by their kind (the bits of both). 0: as the game's.
    shape: AtomicU64,
    /// How many frames there were, and how often the script had its turn, which is once in each as well.
    frames: AtomicU32,
    turns: AtomicU32,
    /// In which boxes beyond the first snow falls with ours, a bit for each.
    farther: AtomicU32,
}

static TOLD: Told = Told { larger: AtomicU32::new(0), shape: AtomicU64::new(0), frames: AtomicU32::new(0), turns: AtomicU32::new(0), farther: AtomicU32::new(0) };
/// What to call for the game's own functions.
static ORIG_NUMBERS: AtomicUsize = AtomicUsize::new(0);
static ORIG_KEEPS: AtomicUsize = AtomicUsize::new(0);
/// The game's records of what falls beyond the first box, as it has two of its own for the rain and the
/// hail. 0: there is none.
static ITS_RECORDS: [AtomicUsize; BEYOND.len()] = [const { AtomicUsize::new(0) }; BEYOND.len()];

fn packed(of: [f32; 2]) -> u64 {
    u64::from(of[0].to_bits()) | u64::from(of[1].to_bits()) << 32
}

fn unpacked(of: u64) -> [f32; 2] {
    if of == 0 { [1.0; 2] } else { [of as u32, (of >> 32) as u32].map(f32::from_bits) }
}

/// Memory on the game's own thread, right after it read and wrote the same itself: without a call.
pub(super) const HERE: Mem<'static> = Mem { read: &here, write: &put_here, byte: &|_, _| false };

fn here(at: usize) -> Option<u32> {
    // SAFETY: only from the hook: the title's own numbers, and its table while it says there is one.
    Some(unsafe { (at as *const u32).read() })
}

fn put_here(at: usize, v: u32) -> bool {
    // SAFETY: as above.
    unsafe { (at as *mut u32).write(v) };
    true
}

/// Makes this frame's flakes larger, and of the shape of their kind. The first only while the table has a
/// deeper box than the game's: one made anew has not, and neither has the shaders' copy ours then, which
/// is made with it.
fn make_larger(base: usize, told: u32, shape: [f32; 2], m: &Mem) {
    let deep = || {
        let kinds = m.ptr(base + RVA_KINDS).filter(|_| m.word(base + RVA_KINDS_COUNT) == Some(KINDS))?;
        m.float(kinds + SNOW * KIND_LEN + DEPTH)
    };
    let by = if told != 0 && deep().is_some_and(|d| d > OWN_DEPTH) { f32::from_bits(told) } else { 1.0 };
    for (at, by) in [base + RVA_SIZES, base + RVA_SIZES + 4].into_iter().zip(shape.map(|s| s * by)) {
        if let Some(v) = m.float(at).filter(|_| by != 1.0) {
            (m.write)(at, (v * by).to_bits());
        }
    }
}

unsafe extern "C" fn my_numbers() {
    let base = BASE.load(Ordering::Acquire);
    super::powder::comes(base);
    // SAFETY: the original, saved before the hook went on.
    unsafe {
        let orig: unsafe extern "C" fn() = std::mem::transmute(ORIG_NUMBERS.load(Ordering::Acquire));
        orig();
    }
    make_larger(base, TOLD.larger.load(Ordering::Acquire), unpacked(TOLD.shape.load(Ordering::Acquire)), &HERE);
    super::showers::frame(base);
    super::sights::frame(base);
    super::powder::goes(base);
    TOLD.frames.fetch_add(1, Ordering::AcqRel);
}

type Keeps = unsafe extern "C" fn(f32, i32, u8, f32, f32, f32, *mut usize);

/// Right after the hail the kinds beyond the first box are kept in the same way: as hard, and as much of
/// their rate. And right after the rain those that are more of it farther off.
unsafe extern "C" fn my_keeps(passed: f32, kind: i32, begins: u8, hard: f32, third: f32, part: f32, record: *mut usize) {
    // SAFETY: the original, saved before the hook went on.
    let orig: Keeps = unsafe { std::mem::transmute(ORIG_KEEPS.load(Ordering::Acquire)) };
    // SAFETY: as the game calls it, for a kind of its table or none, and with a place for its record.
    let keeps = |kind: i32, begins: u8, record: *mut usize| unsafe { orig(passed, kind, begins, hard, third, part, record) };
    keeps(kind, begins, record);
    let base = BASE.load(Ordering::Acquire);
    if record as usize == base + RVA_RAINS {
        super::showers::keep(base, kind, keeps);
    } else if record as usize == base + RVA_FALLS {
        let falls = if kind == SNOW as i32 { TOLD.farther.load(Ordering::Acquire) } else { 0 };
        keep_ours(base, &ITS_RECORDS, |i| if falls >> i & 1 != 0 { BEYOND[i].0 as i32 } else { -1 }, keeps, &HERE);
        if let Some(keeps) = keeper() {
            super::powder::keep(base, passed, &keeps);
        }
    }
}

/// Whether what is ours in each frame has its turn.
pub(super) fn has_frames() -> bool {
    ORIG_NUMBERS.load(Ordering::Acquire) != 0
}

/// The game's function for a record, for other flakes of ours ([`super::powder`]).
pub(super) fn keeper() -> Option<impl Fn(super::powder::Asks, *mut usize)> {
    let orig = Some(ORIG_KEEPS.load(Ordering::Acquire)).filter(|at| *at != 0)?;
    // SAFETY: the original, saved before the hook went on; as the game calls it.
    Some(move |a: super::powder::Asks, record: *mut usize| unsafe {
        std::mem::transmute::<usize, Keeps>(orig)(a.passed, a.kind, a.begins.into(), a.hard, 0.5, a.part, record);
    })
}

/// In which boxes beyond the first our snow falls now, a bit for each of [`BEYOND`].
pub(super) fn falls_beyond() -> u32 {
    TOLD.farther.load(Ordering::Acquire)
}

/// Has the game empty the list with the next frame.
fn empties(base: usize, m: &Mem) -> bool {
    (m.byte)(base + RVA_EMPTY, 1)
}

/// Whether so little rain falls that it is none.
pub(super) fn dry(base: usize, m: &Mem) -> bool {
    rain(base, m).is_some_and(|rain| rain * 1000.0 < FRAMES * 0.5)
}

/// Keeps records of ours as the game does its own: each is now of that kind, or of none any more (-1). Of
/// one that is of none the game counts the time down, and then lets go of it.
pub(super) fn keep_ours(base: usize, records: &[AtomicUsize; 3], kind: impl Fn(usize) -> i32, keeps: impl Fn(i32, u8, *mut usize), m: &Mem) {
    for (i, record) in records.iter().enumerate() {
        if !listed(base, record.load(Ordering::Acquire), m) {
            record.store(0, Ordering::Release);
        }
        let (kind, none) = (kind(i), record.load(Ordering::Acquire) == 0);
        if kind >= 0 || !none {
            keeps(kind, none.into(), record.as_ptr());
        }
    }
}

/// Whether the game has that record among those of all that falls. It forgets them all at once with the
/// memory they are in.
pub(super) fn listed(base: usize, record: usize, m: &Mem) -> bool {
    let n = m.word(base + RVA_ALL_COUNT).unwrap_or(0).min(MOST_ALL) as usize;
    record != 0 && (0..n).any(|i| m.ptr(base + RVA_ALL + i * 8) == Some(record))
}

/// How many drops of rain (or what the weather has in its place) are made now, in thousands a second.
/// None: it cannot be told.
fn rain(base: usize, m: &Mem) -> Option<f32> {
    let Some(at) = m.ptr(base + RVA_RAINS) else { return Some(0.0) };
    let (part, hard) = (m.float(at + 4)?, m.float(at + 8)?);
    let entry = m.ptr(base + RVA_KINDS)? + m.word(at).filter(|k| *k < KINDS)? as usize * KIND_LEN;
    Some(come(entry, hard, m)? * part).filter(|v| v.is_finite())
}

/// How many drops of a kind come where it falls so hard, in thousands a second.
pub(super) fn come(entry: usize, hard: f32, m: &Mem) -> Option<f32> {
    listed_for::<1>(entry + RATE, hard, m).map(|v| v[0])
}

/// What such a list says for that, as the game reads it: between two, or the last; or one for all.
pub(super) fn listed_for<const N: usize>(list: usize, x: f32, m: &Mem) -> Option<[f32; N]> {
    let of = |at: usize| {
        let mut is = [0.0; N];
        for (i, v) in is.iter_mut().enumerate() {
            *v = m.float(at + i * 4)?;
        }
        Some(is)
    };
    let n = m.word(list + 8)? as u16 as usize;
    if n == 0 {
        return m.ptr(list + RATE_ALONE).map_or(Some([0.0; N]), of);
    }
    let keys = m.ptr(list).filter(|_| n <= MOST_KEYS)?;
    let key = |i: usize| Some((m.float(keys + i * KEY_LEN)?, of(keys + i * KEY_LEN + KEY_VALUE)?));
    let mut was = key(0)?;
    for i in 1..n {
        let next = key(i)?;
        if next.0 > x {
            let by = (x - was.0) / (next.0 - was.0);
            return Some(std::array::from_fn(|k| was.1[k] + (next.1[k] - was.1[k]) * by));
        }
        was = next;
    }
    Some(was.1)
}

/// The worker's part of it. The shaders' two numbers change only while none of ours is in the air:
/// what was made for others would be many times too large or too small. So first none is made and the
/// list is emptied, then the numbers go in, and then flakes come again ([`Larger::turn`]).
struct Larger {
    told: &'static Told,
    /// The hook is in.
    hooked: bool,
    /// Up to where the shaders' numbers say that flakes grow (m). 0: they are the game's own; None:
    /// not known.
    is: Option<f32>,
    /// While something of it changes: the frame of the last step. No flake is made until some frames
    /// after it.
    turns: Option<u32>,
    /// None of ours is in the air: the list was emptied, and none was made since.
    empty: bool,
    /// When the last was made larger, until that is over for sure: the frame, and the time.
    off: Option<(u32, u64)>,
    /// What the game had left to the next gust, while there is to be none; and the frame it was given
    /// back in.
    gust: Option<f32>,
    gave: u32,
    /// How long no flake was made because of all this, and what it goes by: the last time, and how many
    /// frames and turns of the script there were by then.
    held: Option<(u64, u64, [u32; 2])>,
    /// How often in a row the numbers could not be put in, and how often they were not there any more.
    failed: u32,
    lost: u32,
    /// In this snowfall they stay as the game has them.
    never: bool,
}

impl Default for Larger {
    fn default() -> Larger {
        Larger { told: &TOLD, hooked: false, is: Some(0.0), turns: None, empty: false, off: None, gust: None, gave: 0, held: None, failed: 0, lost: 0, never: false }
    }
}

impl Larger {
    /// Puts the hook in, if the program has there what is expected.
    fn hook(&mut self, base: usize) {
        let at = base + RVA_NUMBERS;
        let there = rd::<[u8; 28]>(at).is_some_and(|c| fnv1a(&c) == STARTS) && rd::<[u8; 24]>(base + RVA_PUTS).is_some_and(|c| fnv1a(&c) == PUTS);
        let done = if there {
            // SAFETY: a whole function that takes nothing, whose first instructions the jump replaces.
            unsafe {
                crate::loader::create(at, my_numbers as *const () as usize).and_then(|orig| {
                    ORIG_NUMBERS.store(orig, Ordering::Release);
                    crate::loader::enable(&[at])
                })
            }
        } else {
            Err("other code".to_owned())
        };
        self.hooked = done.is_ok();
        match done {
            Ok(()) => tracing::info!("snow: flakes can be larger farther off"),
            Err(e) => tracing::warn!("snow: flakes are no larger farther off, so beyond 25 m they are hardly seen: {e}"),
        }
    }

    fn frame(&self) -> u32 {
        self.told.frames.load(Ordering::Acquire)
    }

    /// Whether so many frames went by since that one.
    fn passed(&self, since: u32, frames: u32) -> bool {
        self.frame().wrapping_sub(since) >= frames
    }

    /// Whether any is made larger now.
    fn on(&self) -> bool {
        self.told.larger.load(Ordering::Acquire) != 0
    }

    /// Up to where flakes are to grow in a box so many times as large, or where there can be `more`; 0:
    /// they are not. Only once the game has called the hook: without it they would be smaller near the
    /// camera and no larger far off. With more it is one number for all, so that nothing has to begin anew
    /// with another distance.
    fn wants(&self, size: f32, more: bool) -> f32 {
        let can = self.hooked && !self.never && self.lost < TRIES && self.frame() > 0;
        match can && size > 1.0 {
            true if more => depth(SIZES[SIZES.len() - 1]),
            true => depth(size).min(GROWS_TO),
            false => 0.0,
        }
    }

    /// Flakes are made larger from the next frame on.
    fn start(&mut self, to: f32) {
        self.off = None;
        self.told.larger.store(law(to).0.to_bits(), Ordering::Release);
    }

    /// None is from the next frame on, and none falls beyond the first box.
    fn stop(&mut self, now: u64) {
        self.told.farther.store(0, Ordering::Release);
        if self.told.larger.swap(0, Ordering::AcqRel) != 0 {
            self.off = Some((self.frame(), now));
        }
        if !self.empty {
            self.turns = None; // that was the start of what is stopped now
        }
    }

    /// Whether none is made larger any more, in the frames begun before either.
    fn stopped(&mut self, now: u64) -> bool {
        if self.off.is_some_and(|(f, t)| self.passed(f, BEGUN) || now >= t + AT_LAST) {
            self.off = None;
        }
        !self.on() && self.off.is_none()
    }

    /// Lets no gust begin; whether that was so already. The game counts its time down while we write,
    /// and may write over ours.
    fn calm(&mut self, base: usize, m: &Mem) -> bool {
        let at = base + RVA_GUSTS;
        let (Some(left), Some(now)) = (m.float(at), m.word(base + RVA_GUST_NOW)) else { return false };
        if now & 0xFF != 0 {
            if !m.none(base + RVA_GUST) {
                m.put(at, -1.0); // it ends in the next frame, which says when the next one is due
                return false;
            }
            (m.byte)(base + RVA_GUST_NOW, 0); // nothing blows, whatever is said here
        } else if left >= NEVER * 0.5 {
            return true;
        }
        if self.gust.replace(left).is_none() {
            tracing::info!("snow: no gusts of rain in the snow (the next was due in {left:.1} s)");
        }
        m.put(at, NEVER);
        false
    }

    /// The gusts may come again. Whether they do is looked at again some frames later.
    fn blow(&mut self, base: usize, m: &Mem) {
        let Some(left) = self.gust else { return };
        if m.float(base + RVA_GUSTS).is_some_and(|v| v >= NEVER * 0.5) {
            m.put(base + RVA_GUSTS, left.clamp(SOON, LATE));
            self.gave = self.frame();
        } else if self.passed(self.gave, BEGUN) {
            self.gust = None;
        }
    }

    /// What else would be made larger with the flakes; None: nothing. The rain before them is over in
    /// a frame, as a gust is.
    fn other(&mut self, base: usize, m: &Mem, copy: Copy) -> Option<String> {
        let calm = self.calm(base, m);
        // The shaders have our two numbers for one kind only. Which one falls as snow the game says anew
        // in each frame.
        if let Some(kind) = m.ptr(base + RVA_FALLS).and_then(|at| m.word(at)).filter(|kind| *kind != SNOW as u32) {
            return Some(format!("what falls as snow is of another kind ({kind})"));
        }
        match rain(base, m) {
            // Less than one drop in two frames is none.
            Some(rain) if rain * 1000.0 < FRAMES * 0.5 => {
                if copy(COMES_COPY, None).map(f32::to_bits) != Some(u32::MAX) {
                    Some("something comes of them where they land".to_owned())
                } else {
                    (!calm).then(|| "there are gusts of rain".to_owned())
                }
            }
            Some(rain) => Some(format!("it rains with the snow, {rain:.2} thousand drops a second")),
            None => Some("how hard it rains cannot be told".to_owned()),
        }
    }

    /// Whether it took too long, because of this. Then flakes are as the game has them at once.
    fn gives_up(&mut self, now: u64, why: Option<String>, copy: Copy) -> bool {
        let counts = [self.frame(), self.told.turns.load(Ordering::Acquire)];
        let (long, last, had) = self.held.unwrap_or((0, now, counts));
        // While the game stands still, as it does when it builds its shaders, nothing takes long.
        let long = if counts == had { long } else { long + now.saturating_sub(last) };
        self.held = Some((long, now, counts));
        if long < TOO_LONG {
            return false;
        }
        tracing::warn!("snow: flakes are no larger farther off in this snowfall: {}", why.unwrap_or("no frames are counted".to_owned()));
        self.empty = false;
        self.stop(now);
        (self.never, self.held) = (true, None);
        self.put(0.0, copy)
    }

    /// Another snowfall is another try.
    fn afresh(&mut self) {
        (self.never, self.held) = (false, None);
    }

    /// Whether the shaders' numbers are not the game's, or on their way back.
    fn turned(&self) -> bool {
        self.is != Some(0.0) || self.empty
    }

    /// The table is another, and with it the shaders' copy. Its flakes fall already.
    fn gone(&mut self, now: u64) {
        (self.empty, self.held) = (false, None);
        self.stop(now);
        self.is = self.is.filter(|to| *to == 0.0);
    }

    /// For the log. What a frame has shows whether the hook does its work.
    fn said(&self, base: usize, m: &Mem) -> String {
        let has = [0, 4].map(|o| m.float(base + RVA_SIZES + o).unwrap_or(f32::NAN));
        match self.is {
            Some(to) if self.on() => format!("{:.1} times as large from {to:.0} m on (a frame has {:.2} {:.2})", law(to).0, has[0], has[1]),
            _ => format!("no larger far off (a frame has {:.2} {:.2})", has[0], has[1]),
        }
    }

    /// Whether the shaders still have our numbers. The game writes them only with a new table.
    fn there(&mut self, copy: Copy) -> bool {
        let Some(to) = self.is.filter(|to| *to > 0.0 && self.turns.is_none()) else { return true };
        let has = [NEAR_COPY, RISE_COPY].map(|o| copy(o, None));
        // Where they cannot be had just now nothing is said against it.
        if has.iter().zip(law(to).1).all(|(is, v)| is.is_none_or(|is| is == v)) {
            return true;
        }
        self.is = None;
        self.lost += 1;
        tracing::warn!("snow: the shaders do not draw flakes larger any more (time {} of {TRIES}): {has:?}", self.lost);
        false
    }

    /// Puts the shaders' numbers in for flakes that grow up to there, or the game's own back.
    fn put(&mut self, to: f32, copy: Copy) -> bool {
        let [near, rise] = if to > 0.0 { law(to).1 } else { [OWN_NEAR, OWN_RISE] };
        self.is = None;
        if copy(NEAR_COPY, Some(near)).is_some() && copy(RISE_COPY, Some(rise)).is_some() {
            self.is = Some(to);
        }
        self.is.is_some()
    }

    /// Brings all of it to flakes that grow up to there, one step at a look, while none is made;
    /// whether it is so. The card is still at frames from before, and may get the shaders' new numbers
    /// in the middle of them or only with a later one. So these change some frames after the list is
    /// emptied, and flakes come only as long after that. A frame's size is said before it is read how
    /// many flakes it makes, so it is said to be larger that much earlier, too.
    fn turn(&mut self, base: usize, to: f32, alone: bool, m: &Mem, copy: Copy) -> bool {
        if self.is != Some(to) {
            if !self.empty {
                empties(base, m);
                (self.empty, self.turns) = (true, Some(self.frame()));
            } else if self.waited() {
                if !self.put(to, copy) {
                    self.failed += 1;
                    return false;
                }
                (self.failed, self.turns) = (0, Some(self.frame()));
            }
        }
        if self.is == Some(to) && to > 0.0 && !self.on() && alone {
            self.start(to);
            self.turns = Some(self.frame());
        }
        let done = self.is == Some(to) && (to == 0.0 || self.on()) && self.waited();
        if done {
            (self.empty, self.turns) = (false, None);
        }
        done
    }

    /// Whether the last step is long enough ago.
    fn waited(&self) -> bool {
        self.turns.is_none_or(|f| self.passed(f, DRAWN))
    }
}

// ------------------------------------------------------------------ the worker's part

/// Puts the numbers in and the game's own back.
#[derive(Default)]
pub(super) struct Far {
    /// The game's own, while ours are in.
    own: Option<Snow>,
    /// What is in now.
    is: Fall,
    /// When the list's number was changed, while it is not emptied yet.
    changed: Option<u64>,
    /// Once our snow has stopped: when that was last looked at, and how long ago it was by the game's time (ms).
    ended: Option<(u64, f32)>,
    /// How often they could not be put in, and how often in a row the table was made anew.
    failed: u32,
    anew: u32,
    /// Not as known: left alone.
    over: bool,
    larger: Larger,
    /// What kind of snow falls, and how many times as much of it as now any weather can bring.
    kind: (Kind, f32),
    /// More kinds of drops can fall with the first, and which do (for the log).
    more: bool,
    farther: Option<u32>,
    /// Rain is to fall farther off, too, when no snow of ours does.
    rain: bool,
}

/// Reads what the shaders' copy of the snow's entry has at a place, or puts a number there: what is
/// there then, or None where it cannot be had now, is not as known or does not stay.
type Copy<'a> = &'a dyn Fn(usize, Option<f32>) -> Option<f32>;

fn shaders(base: usize, o: usize, v: Option<f32>) -> Option<f32> {
    match v {
        Some(v) => super::drop_number(base, o, v, |is| a_copy(o, is)).then_some(v),
        None => super::drop_words(base, &[]).map(|r| f32::from_bits(r[o / 4])),
    }
}

/// Reads the numbers of any kind in the shaders' copy, by its place in the table, and puts words there.
pub(super) type Words<'a> = &'a dyn Fn(usize, &[(usize, u32)]) -> Option<Record>;

impl Far {
    /// At the start: it holds the game up for a moment.
    pub(super) fn hook(&mut self, base: usize) {
        self.larger.hook(base);
        let at = base + RVA_KEEPS;
        let there = rd::<[u8; 45]>(at).is_some_and(|c| fnv1a(&c) == KEEPS) && rd::<[u8; 41]>(base + RVA_KEPT).is_some_and(|c| fnv1a(&c) == KEPT);
        let done = if there {
            // SAFETY: a whole function, with what the game calls it with.
            unsafe {
                crate::loader::create(at, my_keeps as *const () as usize).and_then(|orig| {
                    ORIG_KEEPS.store(orig, Ordering::Release);
                    crate::loader::enable(&[at])
                })
            }
        } else {
            Err("other code".to_owned())
        };
        self.more = done.is_ok();
        match done {
            Ok(()) => tracing::info!("snow: it can fall farther off without less near the camera"),
            Err(e) => tracing::warn!("snow: farther off it falls in one box, and most of it is far away: {e}"),
        }
    }

    /// Whether what is farther off can have boxes of its own. Not where flakes cannot be larger there:
    /// nobody would see them.
    pub(super) fn more(&self) -> bool {
        self.more && self.larger.hooked
    }

    /// Whether nothing of our snow is in the game's numbers any more, nor any of its flakes in the air.
    pub(super) fn rests(&self, base: usize) -> bool {
        let l = &self.larger;
        let down = || ITS_RECORDS.iter().all(|r| !listed(base, r.load(Ordering::Acquire), &GAME));
        self.own.is_none() && !l.on() && !l.turned() && l.off.is_none() && falls_beyond() == 0 && down()
    }

    /// Whether rain is to fall `farther` off than the game's own box: the list is as long as that needs
    /// while no snow of ours falls. At each look before all else of it.
    pub(super) fn rains(&mut self, farther: bool) {
        self.rain = farther;
    }

    /// At each look while snow falls; `chosen` in the menu: how far, and how much. Another choice
    /// is there at the next look, or a few later where the flakes' size goes with it. `most`: the kind of
    /// all the weather can bring that needs most room.
    pub(super) fn tick(&mut self, base: usize, now: u64, chosen: [u8; 2], kind: Kind, most: Kind) {
        self.kind = (kind, most.many / kind.many);
        self.step(base, now, chosen, &GAME, &|o, v| shaders(base, o, v));
    }

    /// Right after that, once the shaders have the flakes' look: those beyond the first box get the same
    /// and fall, or do not where there is none.
    pub(super) fn beyond(&mut self, base: usize, words: Words) {
        self.farther(base, &GAME, words);
    }

    fn farther(&mut self, base: usize, m: &Mem, words: Words) {
        let l = &self.larger;
        // Only with the first ones, and while these are drawn by the numbers all of them are made for.
        let on = !self.over && self.own.is_some() && self.is.many > 0.0 && l.on() && l.turns.is_none();
        let want = if on { self.is.far.iter().filter(|b| b[1] > 0.0).count() } else { 0 };
        let falls = (0..want).filter(|i| self.same(base, *i, m, words).is_some()).fold(0u32, |all, i| all | 1 << i);
        l.told.farther.store(falls, Ordering::Release);
        if self.farther.replace(falls) != Some(falls) && want > 0 {
            let n = falls.count_ones() as usize;
            tracing::info!("snow: beyond {:.0} m the same flakes fall in {n} more boxes{}", depth(self.is.size), if n < want { ": another kind is not as known" } else { "" });
        }
    }

    /// Makes the flakes of one of the kinds beyond the same as the first's, in a box of their own.
    fn same(&self, base: usize, i: usize, m: &Mem, words: Words) -> Option<()> {
        let ((kind, name), [size, many]) = (BEYOND[i], self.is.far[i]);
        let table = m.ptr(base + RVA_KINDS).filter(|_| m.word(base + RVA_KINDS_COUNT) == Some(KINDS))?;
        let (first, at) = (table + SNOW * KIND_LEN, table + kind * KIND_LEN);
        if m.word(at) != Some(name) || m.word(first) != Some(SNOW_NAME) {
            return None;
        }
        let (rate, (speed, _), (_, as_fast)) = (only(at + RATE, m)?, speed(at, m)?, speed(first, m)?);
        let own = self.own.as_ref()?.rates.last()?;
        for o in LIKE_OURS.into_iter().flat_map(|o| o.step_by(4)) {
            let is = m.word(first + o)?;
            if m.word(at + o)? != is && !(m.write)(at + o, is) {
                return None;
            }
        }
        let deep = depth(size);
        let to = [(at + DEPTH, deep), (rate, own * many), (speed, as_fast[0]), (speed + 4, as_fast[1])];
        if !to.iter().all(|(at, v)| m.put(*at, *v)) {
            return None;
        }
        let mut want = words(SNOW, &[])?;
        want[DEPTH_COPY / 4] = deep.to_bits();
        want[LONGEST.0 / 4] = LONGEST.1.to_bits();
        let is = words(kind, &[])?;
        let put: Vec<(usize, u32)> = (0..RECORD / 4).filter(|i| is[*i] != want[*i]).map(|i| (i * 4, want[i])).collect();
        (put.is_empty() || words(kind, &put) == Some(want)).then_some(())
    }

    /// At each look while none does; whether its last flakes are still in the air.
    pub(super) fn back(&mut self, base: usize, now: u64) -> bool {
        self.end(base, now, &GAME, &|o, v| shaders(base, o, v))
    }

    /// While none is to fall, or snow of another kind: whether other drops of the game's may. They would
    /// be made as much larger as the flakes, and the thread that draws a frame reads what falls while
    /// the next one is already begun. So the snow's share stays ours until no frame makes any larger: a
    /// look or two.
    pub(super) fn lets_go(&mut self, base: usize, now: u64) -> bool {
        self.leave(base, now, &GAME)
    }

    /// How long until the next look (ms).
    pub(super) fn pause(&self) -> u64 {
        if self.larger.turns.is_some() || self.larger.off.is_some() { SOONER } else { LOOKS }
    }

    /// How deep the box has to be in the shaders' copy. None: that is not ours.
    pub(super) fn depth(&self) -> Option<f32> {
        self.own.as_ref().map(|_| depth(self.is.size))
    }

    fn stop(&mut self, now: u64, why: &str) -> u32 {
        self.over = true;
        self.larger.stop(now);
        tracing::warn!("snow: how far flakes fall: {why} is not as known; the game's own is left");
        OWN_ROOM
    }

    fn step(&mut self, base: usize, now: u64, chosen: [u8; 2], m: &Mem, copy: Copy) {
        self.ended = None;
        let to = self.numbers(base, now, chosen, m, copy);
        self.list(base, now, to, m);
        let shape = if self.own.is_some() && !self.over { packed(self.kind.0.size) } else { 0 };
        self.larger.told.shape.store(shape, Ordering::Release);
    }

    /// The last flakes fall as they did; once they are down, or it rains, all is the game's again.
    /// Larger ones are gone before the shaders have the game's numbers, and those are there before
    /// hail of its own is made.
    fn end(&mut self, base: usize, now: u64, m: &Mem, copy: Copy) -> bool {
        if !self.leave(base, now, m) {
            return true;
        }
        self.larger.afresh();
        let last = self.ended_for(now, crate::slow::speed()) < LAST as f32 && last_ones(base, m);
        if last && self.own.is_some() && !self.larger.empty {
            return true;
        }
        if self.larger.turned() {
            self.none(base, m);
            self.list(base, now, resting(self.rain), m);
            if self.larger.turn(base, 0.0, true, m, copy) {
                tracing::info!("snow: flakes are as large as the game has them again");
            } else if self.larger.failed < TRIES {
                return true;
            }
        }
        self.restore(base, m, copy);
        self.list(base, now, resting(self.rain), m);
        last
    }

    /// How long ago our snow stopped, by the game's time (ms): the flakes live by that, also while the game goes slower.
    fn ended_for(&mut self, now: u64, speed: f32) -> f32 {
        let (at, gone) = self.ended.get_or_insert((now, 0.0));
        *gone += now.saturating_sub(std::mem::replace(at, now)) as f32 * speed;
        *gone
    }

    /// Makes none larger any more; whether that is so in all frames.
    fn leave(&mut self, base: usize, now: u64, m: &Mem) -> bool {
        self.larger.told.shape.store(0, Ordering::Release);
        self.larger.told.farther.store(0, Ordering::Release);
        if self.larger.on() {
            self.none(base, m);
            self.larger.stop(now);
        }
        let stopped = self.larger.stopped(now);
        if stopped {
            self.larger.blow(base, m);
        }
        stopped
    }

    /// No flake is made any more; those in the air fall on.
    fn none(&mut self, base: usize, m: &Mem) {
        self.larger.told.farther.store(0, Ordering::Release);
        if let Some(own) = self.own.as_ref().filter(|own| self.is.many != 0.0 && snow(base, m).is_ok_and(|is| own.same(&is))) {
            own.come(0.0, m);
            self.is.many = 0.0;
        }
    }

    /// Tells the game for how many particles the list is, and at once to empty it: until it has,
    /// it goes by the new number with as many free places as by the old one. A frame just begun
    /// may empty it by the old number, so it is told once more a moment later.
    fn list(&mut self, base: usize, now: u64, to: u32, m: &Mem) {
        if self.changed.is_some_and(|t| now >= t + MOMENT) && empties(base, m) {
            self.changed = None;
        }
        let Some(made) = made(base, m) else { return };
        let at = base + RVA_ROOM;
        if let Some(is) = m.word(at).filter(|n| ROOMS.contains(n) && *n != to && to <= made)
            && (m.write)(at, to)
        {
            empties(base, m);
            self.changed = Some(now);
            tracing::info!("snow: the list of particles is for {to} now, not {is}");
        }
    }

    /// Puts the numbers in; for how many particles the list has to be with them.
    fn numbers(&mut self, base: usize, now: u64, chosen: [u8; 2], m: &Mem, copy: Copy) -> u32 {
        if self.over {
            // Flakes go on as whoever has the numbers now wants them, and as large as the game does.
            if self.leave(base, now, m) && self.larger.turned() {
                self.larger.turn(base, 0.0, true, m, copy);
            }
            return OWN_ROOM;
        }
        let is = match snow(base, m) {
            Ok(s) => s,
            // Nothing of ours is left there.
            Err(NOT_YET) => {
                self.gone(now);
                return OWN_ROOM;
            }
            Err(why) => return self.stop(now, why),
        };
        // A table made anew has the game's numbers again, and may be where the last one was.
        let anew = |o: &Snow| !o.same(&is) || self.is != OWN && is == *o;
        if self.own.as_ref().is_some_and(anew) {
            self.gone(now);
            self.anew += 1;
            if self.anew >= TRIES {
                return self.stop(now, "a number put in before");
            }
        } else if self.own.is_some() {
            self.anew = 0;
        }
        let first = self.own.is_none();
        if first {
            if is.depth != OWN_DEPTH {
                return self.stop(now, "the depth");
            }
            self.is = OWN;
            self.own = Some(is.clone());
        }
        let Some(own) = self.own.clone() else { return OWN_ROOM };
        // Whoever else changes them has them, but not with none at all left of a change of ours.
        if is.depth != depth(self.is.size) || is.rates.iter().zip(&own.rates).any(|(a, b)| *a != b * self.is.many) {
            if is.rates.iter().all(|r| *r == 0.0) {
                own.come(1.0, m);
            }
            self.own = None;
            return self.stop(now, "a number put in before");
        }
        let made = made(base, m).unwrap_or(OWN_ROOM);
        let to = falls(chosen, made, &own.rates, self.kind, self.more());
        if first {
            let mb = |at: usize| m.long(base + RVA_MEMORY + at).unwrap_or(0) >> 20;
            tracing::info!(
                "snow: how far flakes fall: room for {made} particles ({}), {} of {} MB for such things in use; {OWN_DEPTH} m of the game's, up to {:.1} m; rates {:?}",
                said_room(), mb(MEMORY_OUT), mb(MEMORY_ALL), depth(falls([5, 1], made, &own.rates, self.kind, self.more()).whole()), own.rates
            );
        }
        // Flakes of another size, or no more drawn by ours: none is made until all of that is in.
        let wants = self.larger.wants(to.size, self.more());
        let other = if wants > 0.0 { self.larger.other(base, m, copy) } else { None };
        let there = self.larger.there(copy) && self.larger.is == Some(wants);
        if wants == 0.0 && self.larger.stopped(now) {
            self.larger.blow(base, m);
        }
        if !there || other.is_some() || self.larger.on() != (wants > 0.0) || self.larger.turns.is_some() {
            self.none(base, m);
            if !there || other.is_some() {
                self.larger.stop(now);
            }
            // Before any is made larger: with the game's own box none is.
            let good = self.reach(&own, to.size, m, copy);
            let turned = good && self.larger.turn(base, wants, other.is_none(), m, copy);
            if !good || self.larger.failed >= TRIES {
                return self.fails(base, now, to, m, copy);
            }
            if !turned && !self.larger.gives_up(now, other, copy) {
                return to.room;
            }
            self.larger.held = None;
        }
        if first || to != self.is {
            if to != self.is && !self.put(&own, to, m, copy) {
                return self.fails(base, now, to, m, copy);
            }
            self.failed = 0;
            tracing::info!(
                "snow: flakes fall up to {:.1} m from the camera, {:.1} times as many up to {:.1} m with{}, {:?}, {}{}",
                depth(to.whole()), to.many, depth(to.size), to.far.iter().filter(|b| b[1] > 0.0).map(|b| format!(" {:.1} up to {:.0} m", b[1], depth(b[0]))).collect::<String>(), to.kind, self.larger.said(base, m), falls_now(base, m)
            );
        }
        to.room
    }

    /// The table is not the one with ours in it any more, and the shaders' copy is made with it.
    fn gone(&mut self, now: u64) {
        self.own = None;
        self.larger.gone(now);
    }

    /// The shaders' copy may be in use: tried again at the next looks, with the game's own numbers
    /// until then.
    fn fails(&mut self, base: usize, now: u64, to: Fall, m: &Mem, copy: Copy) -> u32 {
        self.larger.stop(now);
        self.restore(base, m, copy);
        self.failed += 1;
        if self.failed >= TRIES || self.larger.failed >= TRIES {
            return self.stop(now, "what is written there");
        }
        to.room
    }

    /// A box so many times as large.
    fn reach(&mut self, own: &Snow, size: f32, m: &Mem, copy: Copy) -> bool {
        self.is.size = size;
        m.put(own.at + DEPTH, depth(size)) && copy(DEPTH_COPY, Some(depth(size))).is_some()
    }

    /// A box so many times as large, and so many times the flakes.
    fn put(&mut self, own: &Snow, to: Fall, m: &Mem, copy: Copy) -> bool {
        let good = self.reach(own, to.size, m, copy);
        self.is = to;
        own.sink(to.kind, m);
        own.come(to.many, m) && good
    }

    /// The game's own numbers again, only where ours still are.
    fn restore(&mut self, base: usize, m: &Mem, copy: Copy) {
        let Some(own) = self.own.take() else { return };
        if self.is == OWN {
            return;
        }
        if snow(base, m).is_ok_and(|is| own.same(&is)) {
            self.put(&own, OWN, m, copy);
            tracing::info!("snow: flakes fall as far as the game has them again");
        }
    }
}

/// How hard it snows now, for the log.
fn falls_now(base: usize, m: &Mem) -> String {
    let Some(at) = m.ptr(base + RVA_FALLS) else { return String::new() };
    match (m.float(at + 8), m.float(at + 4), m.float(at + 12)) {
        (Some(hard), Some(part), Some(third)) => format!(" (it snows {hard:.2}, x{part:.2}, {third:.2})"),
        _ => String::new(),
    }
}

/// From the script, each frame: it runs.
pub(crate) fn frame() {
    TOLD.turns.fetch_add(1, Ordering::AcqRel);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{CHOICES, SNOW_AMOUNT, SNOW_FAR};
    use std::cell::{Cell, RefCell};
    use std::collections::{HashMap, VecDeque};

    const AT: usize = 0x1_4000_0000;
    const TABLE: usize = 0x2_0000_0000;
    const KEYS: usize = 0x3_0000_0000;
    const BUFFERS: usize = 0x4_0000_0000;
    /// The records of the rain, of the snow and of the rain's gusts while they fall.
    const FALLING: [usize; 3] = [0x5_0000_0080, 0x5_0000_0100, 0x5_0000_0180];
    const RATES: [f32; 3] = [1.0, 1.5, 1.75];
    /// The rain's kind, and its rates: none where it is not hard at all. And one of the game's snow.
    const RAIN: usize = 8;
    const RAINS: [f32; 2] = [0.0, 6.0];
    const OTHER: usize = 12;
    const OTHERS: [f32; 2] = [2.0, 9.0];
    /// How fast hail falls and snow of the game's own, and where that is in the tests: of the hail, then of
    /// the kinds beyond. And where how many of those come is.
    const FALLS: [[f32; 2]; 2] = [[6.9, 9.9], [5.0, 6.0]];
    const SPEEDS: [usize; 4] = [KEYS + 0x4000, KEYS + 0x4100, KEYS + 0x4200, KEYS + 0x4300];
    const COME: [usize; 3] = [KEYS + 0x5000, KEYS + 0x5100, KEYS + 0x5200];
    /// 43 m, and as many as the game has.
    const USUAL: [u8; 2] = [1, 1];

    /// What falls in one box, of the game's own kind.
    fn fall(chosen: [u8; 2], made: u32, rates: &[f32]) -> Fall {
        falls(chosen, made, rates, (Kind::OWN, 1.0), false)
    }

    fn all_choices() -> impl Iterator<Item = [u8; 2]> {
        (0..6).flat_map(|far| (0..4).map(move |amount| [far, amount]))
    }

    struct World(RefCell<HashMap<usize, u32>>);

    impl World {
        /// The game once its table and its buffers are made, as far as it is read here.
        fn new() -> World {
            World::of(MOST_ROOM)
        }
        fn of(room: u32) -> World {
            let w = World(RefCell::default());
            w.set(AT + RVA_KINDS_COUNT, KINDS);
            w.set_ptr(AT + RVA_KINDS, TABLE);
            w.table();
            w.set(AT + RVA_ROOM, room);
            for (i, len) in MADE_LEN.into_iter().enumerate() {
                let at = BUFFERS + i * 0x40;
                w.set_ptr(AT + RVA_MADE[i], at);
                w.set(at + MADE_COUNT, room);
                w.set(at + MADE_ONE, len | 0x8D_3000);
            }
            for (i, r) in [RVA_RAINS, RVA_FALLS].into_iter().enumerate() {
                w.falls(i, r, None);
            }
            for (at, v) in [(RVA_GUSTS, 7.0f32), (RVA_SIZES, 1.0), (RVA_SIZES + 4, 1.0)] {
                w.set(AT + at, v.to_bits());
            }
            w.set(AT + RVA_GUST_NOW, 0);
            w.set_ptr(AT + RVA_GUST, 0);
            w
        }
        /// The table and the shaders' copy, as the game makes them.
        fn table(&self) {
            let s = TABLE + SNOW * KIND_LEN;
            self.set(s, SNOW_NAME);
            self.set(s + DEPTH, OWN_DEPTH.to_bits());
            for (o, v) in KNOWN {
                self.set(s + o, v.to_bits());
            }
            let list = |entry: usize, keys: usize, rates: &[f32]| {
                self.set_ptr(entry + RATE, keys);
                self.set(entry + RATE + 8, rates.len() as u32 | 7 << 16);
                for (i, r) in rates.iter().enumerate() {
                    self.set(keys + i * KEY_LEN, (i as f32 / (rates.len() - 1) as f32).to_bits());
                    self.set(keys + i * KEY_LEN + KEY_VALUE, r.to_bits());
                }
            };
            list(s, KEYS, &RATES);
            list(TABLE + RAIN * KIND_LEN, KEYS + 0x1000, &RAINS);
            list(TABLE + OTHER * KIND_LEN, KEYS + 0x3000, &OTHERS);
            // The kinds beyond: one number however hard it snows, and all else is not as the hail's.
            let others = || LIKE_OURS.into_iter().flat_map(|o| o.step_by(4));
            others().for_each(|o| self.set(s + o, 0x100 + o as u32));
            let falls = |entry: usize, at: usize, v: [f32; 2]| {
                self.set_ptr(entry + SPEED, at - KEY_VALUE);
                self.set(entry + SPEED + 8, 1);
                self.set(at, v[0].to_bits());
                self.set(at + 4, v[1].to_bits());
            };
            falls(s, SPEEDS[0], FALLS[0]);
            for (i, (kind, name)) in BEYOND.into_iter().enumerate() {
                let at = TABLE + kind * KIND_LEN;
                self.set(at, name);
                self.set(at + DEPTH, 15.0f32.to_bits());
                self.set_ptr(at + RATE, COME[i]);
                self.set(at + RATE + 8, 1);
                self.set(COME[i] + KEY_VALUE, 0.3f32.to_bits());
                others().for_each(|o| self.set(at + o, 0x900 + o as u32));
                falls(at, SPEEDS[1 + i], FALLS[1]);
            }
            for (o, v) in [(DEPTH_COPY, OWN_DEPTH), (NEAR_COPY, 1.0), (RISE_COPY, 1.0 / (3.0 + f32::EPSILON))] {
                self.set(o, v.to_bits());
            }
            self.set(COMES_COPY, u32::MAX);
        }
        /// The record of rain (0) or snow (1): how much of the rate, and how hard. None: not there.
        fn falls(&self, i: usize, rva: usize, now: Option<[f32; 2]>) {
            self.set_ptr(AT + rva, if now.is_some() { FALLING[i] } else { 0 });
            self.set(FALLING[i], if i == 1 { SNOW } else { RAIN } as u32);
            for (o, v) in [4, 8].into_iter().zip(now.unwrap_or_default()) {
                self.set(FALLING[i] + o, v.to_bits());
            }
        }
        fn set(&self, at: usize, v: u32) {
            self.0.borrow_mut().insert(at, v);
        }
        fn set_ptr(&self, at: usize, v: usize) {
            self.set(at, v as u32);
            self.set(at + 4, (v >> 32) as u32);
        }
        fn get(&self, at: usize) -> u32 {
            self.0.borrow()[&at]
        }
        fn float(&self, at: usize) -> f32 {
            f32::from_bits(self.get(at))
        }
        fn run<T>(&self, f: impl FnOnce(&Mem, Copy) -> T) -> T {
            self.run_beside(&|_| {}, f)
        }
        /// As the worker does it, and before each of its looks and writes what else goes on: told where
        /// in the shaders' copy it is to write.
        fn run_beside<T>(&self, beside: &dyn Fn(Option<usize>), f: impl FnOnce(&Mem, Copy) -> T) -> T {
            let read = |at: usize| {
                beside(None);
                self.0.borrow().get(&at).copied()
            };
            let write = |at: usize, v: u32| {
                beside(None);
                self.0.borrow_mut().insert(at, v).is_some()
            };
            let byte = |at: usize, v: u8| {
                beside(None);
                self.set(at, v.into());
                true
            };
            f(&Mem { read: &read, write: &write, byte: &byte }, &|o, v| {
                assert!([DEPTH_COPY, NEAR_COPY, RISE_COPY, COMES_COPY].contains(&o));
                beside(v.map(|_| o));
                if let Some(v) = v {
                    assert!(a_copy(o, v) && a_copy(o, self.float(o)), "{o:#x}: {v} for {}", self.float(o));
                    self.set(o, v.to_bits());
                }
                Some(self.float(o))
            })
        }
        /// The depth, its copy, and the rates.
        fn now(&self) -> (f32, f32, Vec<f32>) {
            (self.float(TABLE + SNOW * KIND_LEN + DEPTH), self.float(DEPTH_COPY), (0..RATES.len()).map(|i| self.float(KEYS + i * KEY_LEN + KEY_VALUE)).collect())
        }
        /// How fast flakes fall.
        fn sinks(&self) -> [f32; 2] {
            [0, 4].map(|o| self.float(SPEEDS[0] + o))
        }
        /// What a flake is drawn by.
        fn drawn(&self) -> [f32; 2] {
            [NEAR_COPY, RISE_COPY].map(|o| self.float(o))
        }
        fn room(&self) -> u32 {
            self.get(AT + RVA_ROOM)
        }
        /// Whether the game was told to empty its list since the last time.
        fn emptied(&self) -> bool {
            self.0.borrow_mut().remove(&(AT + RVA_EMPTY)) == Some(1)
        }
    }

    /// With the hook in, and so many frames since.
    fn grown(frames: u32) -> Far {
        let told = Box::leak(Box::new(Told { larger: AtomicU32::new(0), shape: AtomicU64::new(0), frames: AtomicU32::new(frames), turns: AtomicU32::new(0), farther: AtomicU32::new(0) }));
        Far { larger: Larger { told, hooked: true, ..Larger::default() }, ..Far::default() }
    }

    /// So many frames are counted. The script has its turns all the same.
    fn passes(far: &Far, frames: u32) {
        far.larger.told.frames.fetch_add(frames, Ordering::AcqRel);
        far.larger.told.turns.fetch_add(1, Ordering::AcqRel);
    }

    /// How many times as large flakes are made now.
    fn made_larger(far: &Far) -> Option<f32> {
        let v = far.larger.told.larger.load(Ordering::Acquire);
        (v != 0).then(|| f32::from_bits(v))
    }

    /// How large they are to be made in such a box, and the shaders' numbers for that.
    fn ours(size: f32) -> (f32, [f32; 2]) {
        law(depth(size).min(GROWS_TO))
    }

    // -------------------------------------------------------------- how many, and how far

    /// Near the camera there are as many flakes as chosen, at every distance and whatever the list has
    /// room for; and it has room for each for all its time.
    #[test]
    fn near_the_camera_there_are_as_many_as_chosen() {
        for made in ROOMS {
            for chosen in all_choices() {
                let to = fall(chosen, made, &RATES);
                assert!(to.room <= made && ROOMS.contains(&to.room), "{made} {chosen:?}: {to:?}");
                assert!(to.size >= 1.0 && to.size <= SIZES[usize::from(chosen[0])], "{made} {chosen:?}: {to:?}");
                assert!(to.many * RATES[2] * 1000.0 * LIVES <= to.room as f32 * 1.0001, "{made} {chosen:?}: {to:?}");
                let amount = AMOUNTS[usize::from(chosen[1])].min(grows(made, &RATES));
                let each = to.many / (depth(to.size) / OWN_DEPTH).powi(3);
                let near = if to.size <= SIZES[USUAL_SIZE] { each } else { each * fuller(to.size) / FULLER[USUAL_SIZE] };
                assert!((near / amount - 1.0).abs() < 1e-3, "{made} {chosen:?}: {near} for {amount}, {to:?}");
            }
        }
        assert!(SIZES.iter().zip(FULLER).all(|(s, f)| (fuller(*s) - f).abs() < 1e-5) && fuller(6.0) > 1.6 && fuller(6.0) < 1.9);
        let more: Vec<f32> = (10..=640).map(|s| gets(s as f32 * 0.1)).collect();
        assert!(more.windows(2).all(|w| w[1] > w[0]), "a larger box needs more");
        assert_eq!((depth(1.0), depth(64.0)), (27.0, 108.0));
        assert!((depth(4.0) - 42.86).abs() < 0.01 && (depth(8.0) - 54.0).abs() < 0.01);
        // The game's own snow leaves room for four times as many in the game's own list. No more than the
        // game makes in a frame, and never less than its own.
        assert!((grows(OWN_ROOM, &[OWN_RATE]) - 4.68).abs() < 0.01 && (grows(MOST_ROOM, &[OWN_RATE]) - 81.9).abs() < 0.1);
        assert_eq!((grows(SOME_ROOM, &[500.0]), grows(OWN_ROOM, &[9.0])), (1.0, 1.0));
    }

    /// What each choice needs: how many times as many flakes come, how many there can be at once
    /// (thousands), and for how many the list is (thousands of 1024).
    #[test]
    fn what_each_choice_needs() {
        let needs = |chosen: [u8; 2]| {
            let to = fall(chosen, MOST_ROOM, &[OWN_RATE]);
            assert_eq!(to.size, SIZES[usize::from(chosen[0])], "as far as chosen, however much");
            ((to.many * 10.0).round() / 10.0, (to.many * OWN_RATE * LIVES).round() as u32, to.room / 1024)
        };
        let all: Vec<[(f32, u32, u32); 4]> = (0..6).map(|far| [0, 1, 2, 3].map(|amount| needs([far, amount]))).collect();
        let known = [
            [(0.5, 2, 16), (1.0, 4, 16), (1.5, 5, 16), (2.5, 9, 16)],
            [(2.0, 7, 64), (4.0, 14, 64), (6.0, 21, 64), (10.0, 35, 64)],
            [(3.4, 12, 64), (6.7, 24, 64), (10.1, 35, 64), (16.8, 59, 64)],
            [(5.3, 19, 64), (10.7, 37, 64), (16.0, 56, 64), (26.7, 93, 256)],
            [(8.8, 31, 64), (17.7, 62, 64), (26.5, 93, 256), (44.1, 154, 256)],
            [(16.0, 56, 64), (32.0, 112, 256), (48.0, 168, 256), (80.0, 280, 1024)],
        ];
        assert_eq!(all, known);
        // In more boxes: how deep they are, how many come in all of them, and for how many the list is.
        let more = |chosen: [u8; 2], kind: (Kind, f32)| {
            let to = falls(chosen, MOST_ROOM, &[OWN_RATE], kind, true);
            assert!((to.whole() / SIZES[usize::from(chosen[0])] - 1.0).abs() < 1e-4, "{chosen:?}: {to:?}");
            let deep: Vec<i32> = to.far.iter().filter(|b| b[1] > 0.0).map(|b| depth(b[0]).round() as i32).collect();
            (deep, (to.far.iter().fold(to.many, |a, b| a + b[1]) * 10.0).round() / 10.0, to.room / 1024)
        };
        let usual = (Kind::OWN, 1.0);
        assert_eq!(more([0, 1], usual), (vec![], 1.0, 16));
        assert_eq!([1, 2, 3].map(|far| more([far, 1], usual)), [(vec![43], 3.4, 64), (vec![54, 40], 4.0, 64), (vec![68, 45], 4.0, 64)]);
        assert_eq!([4, 5].map(|far| more([far, 1], usual)), [(vec![86, 60, 43], 4.6, 64), (vec![108, 70, 46], 4.6, 64)]);
        // A blizzard, as another weather may bring it, and the thickest one there can be.
        let blizzard = Kind { many: 2.0, ..Kind::OWN };
        assert_eq!([more([1, 1], (Kind::OWN, 2.0)).2, more([5, 3], (blizzard, 1.0)).2, more([1, 3], (blizzard, 1.0)).2], [64, 256, 64]);
    }

    /// However far snow falls, near the camera there is as much of it, and more than from the game's own box.
    /// With each farther choice more is seen, but always less for each metre the farther off it is: never
    /// is most of it far away.
    #[test]
    fn farther_is_more_and_never_somewhere_else() {
        // How many are in each part of the air so far off (m), and how many are seen up to there: what is seen
        // gets wider with the square of the distance.
        let each = |to: &Fall, off: f32| std::iter::once([to.size, to.many]).chain(to.far).filter(|b| depth(b[0]) >= off).map(|b| b[1] * fuller(b[0]) / b[0]).sum::<f32>();
        let seen = |to: &Fall, up: f32| (0..).map(|i| i as f32 * 0.5 + 0.25).take_while(|d| *d < up).map(|d| each(to, d) * d * d).sum::<f32>();
        for amount in 0..4 {
            let of = |far: u8| falls([far, amount], MOST_ROOM, &RATES, (Kind::OWN, 1.0), true);
            assert_eq!(of(0), fall([0, amount], MOST_ROOM, &RATES), "one box is enough");
            let (own, mut was) = (of(0), 0.0);
            for far in 1..6 {
                let (to, deep) = (of(far), depth(SIZES[usize::from(far)]));
                assert_eq!((to.many, to.size), (of(1).many, FIRST));
                let near = each(&to, 5.0) / each(&own, 5.0);
                assert!((2.0..3.2).contains(&near), "{far}: {near}");
                let (some, all) = (seen(&to, 30.0), seen(&to, deep));
                assert!(some > all * 0.4 && all > was * 1.05, "{far}: {some} of {all}, {was} before");
                assert!((1..deep as i32 - 1).all(|d| each(&to, d as f32) >= each(&to, d as f32 + 1.0)));
                assert!(each(&to, deep - 0.5) > 0.0 && each(&to, deep + 0.5) == 0.0);
                was = all;
            }
        }
        // Where there is no room for all of it fewer come, near and far alike, and it falls as far.
        let to = falls([5, 3], OWN_ROOM, &RATES, (Kind::OWN, 1.0), true);
        let all = to.far.iter().fold(to.many, |a, b| a + b[1]);
        assert!((all / grows(OWN_ROOM, &RATES) - 1.0).abs() < 1e-3 && depth(to.whole()).round() == 108.0, "{to:?}");
        assert!((to.many / all - FIRST_GETS / (FIRST_GETS + 3.0 * EACH_GETS)).abs() < 1e-3);
    }

    /// What the menu says is what falls.
    #[test]
    fn the_choices_are_what_the_menu_says() {
        let far = &CHOICES[SNOW_FAR];
        let said: Vec<String> = SIZES.iter().map(|s| format!("{:.0} m", depth(*s))).collect();
        assert_eq!((far.choices.to_vec(), CHOICES[SNOW_AMOUNT].choices.len()), (said.iter().map(String::as_str).collect(), AMOUNTS.len()));
        // By default all of it has room in the list asked for without a large memory.
        let chosen = [far.default, CHOICES[SNOW_AMOUNT].default];
        assert_eq!((chosen, asks(chosen, Kind::OWN, false)), ([4, 1], SOME_ROOM));
        let to = falls(chosen, SOME_ROOM, &RATES, (Kind::OWN, 1.0), true);
        assert_eq!((depth(to.whole()).round(), to), (86.0, falls(chosen, MOST_ROOM, &RATES, (Kind::OWN, 1.0), true)));
        let usual = Fall { many: 4.0, size: 4.0, room: SOME_ROOM, ..OWN };
        assert!(ROOMS[1..].iter().all(|made| fall(USUAL, *made, &RATES) == usual));
        assert!(ROOMS.iter().all(|made| fall([0, 1], *made, &RATES) == OWN), "27 m is the game's own");
        // With that list and one box most is there at once, all else as far as it has room.
        let deep = |chosen: [u8; 2]| depth(fall(chosen, SOME_ROOM, &RATES).size).round();
        assert_eq!([0, 1, 2, 3].map(|amount| deep([5, amount])), [108.0, 88.0, 73.0, 57.0]);
        assert_eq!((depth(fall([5, 1], OWN_ROOM, &RATES).size).round(), depth(fall([5, 0], OWN_ROOM, &RATES).size).round()), (46.0, 64.0));
        // A number no menu has is the last.
        assert_eq!(fall([9, 9], MOST_ROOM, &RATES), fall([5, 3], MOST_ROOM, &RATES));
        // A list that long is sorted in an even number of steps, and is for whole groups of 1024.
        assert!(ROOMS.iter().all(|r| r.is_power_of_two() && r.trailing_zeros().is_multiple_of(2) && r.is_multiple_of(1024)));
    }

    #[test]
    fn it_is_larger_and_the_games_own_comes_back() {
        for chosen in all_choices() {
            let w = World::new();
            let mut far = Far::default();
            let own = w.now();
            let to = fall(chosen, MOST_ROOM, &RATES);
            let mut seen = Vec::new();
            for t in 0..200 {
                w.run(|m, c| far.step(AT, t * 500, chosen, m, c));
                let (d, copy, rates) = w.now();
                assert!(copy == d && rates.iter().zip(RATES).all(|(a, b)| *a == b * to.many), "{t}: {d} {copy} {rates:?}");
                assert!(w.room() == to.room);
                seen.push(d);
            }
            seen.dedup();
            assert!(seen[0] == depth(to.size) && seen.len() == 1, "{chosen:?}: {seen:?}");
            w.run(|m, c| far.end(AT, 100_000, m, c));
            assert_eq!((w.now(), w.room()), (own.clone(), OWN_ROOM));
            // And on again.
            w.run(|m, c| far.step(AT, 200_000, chosen, m, c));
            assert_eq!((w.now().0, w.room()), (depth(to.size), to.room));
            w.run(|m, c| far.end(AT, 200_500, m, c));
            assert_eq!((w.now(), w.room()), (own, OWN_ROOM));
            // Without the hook a flake is drawn as ever, wherever it is.
            assert_eq!((w.drawn(), made_larger(&far)), ([1.0, OWN_RISE], None));
        }
    }
    /// The game beside it, through weathers and choices at random for two hours. It begins its list
    /// anew when something falls after nothing, and when told to. With rain, that is by the game's
    /// own number and nothing else is ours; with snow, by the one for what is chosen. The last
    /// flakes of a snowfall come down undisturbed.
    #[test]
    fn rain_has_the_games_own_list_and_snow_a_longer_one() {
        let w = World::new();
        let own = w.now();
        let mut far = Far::default();
        let mut dice = 7u32;
        let mut roll = |n: u32| {
            dice = dice.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (dice >> 16) % n
        };
        // Dry, rain or snow, and since when; how long something still falls into a dry spell, and
        // whether that is snow: rain is turned to snow and back only at the next look.
        let (mut sky, mut since, mut chosen) = (0, 0u64, USUAL);
        let (mut late, mut white) = (0u64, false);
        // Until when each record is there; how the list was begun.
        let (mut until, mut there) = ([0u64; 2], false);
        let (mut begun, mut snowed, mut seen, mut begins) = (0, false, [0u32; 3], 0);
        for now in (0..7_200_000u64).step_by(20) {
            if roll(1500) == 0 {
                let was = (sky, now - since);
                (sky, since, late) = (roll(3) as usize, now, u64::from(roll(480)));
                snowed = was.0 == 2 && was.1 > 1600 && sky == 0;
                if roll(2) == 0 {
                    chosen = [roll(6) as u8, roll(4) as u8];
                }
            }
            let much = if sky != 0 || now < since + late { 0.6 } else { 0.0 };
            // With snow there is a rain's record, too, of one that is not hard at all.
            for (i, rva, hard) in [(0, RVA_RAINS, if white { 0.0 } else { much }), (1, RVA_FALLS, if white { much } else { 0.0 })] {
                if hard > 0.0 || (i == 0 && much > 0.0) {
                    until[i] = now + 5000;
                    w.falls(i, rva, Some([1.0, hard]));
                } else {
                    w.falls(i, rva, (now < until[i]).then_some([0.0, 0.6]));
                }
            }
            let was = std::mem::replace(&mut there, w.get(AT + RVA_RAINS) != 0 || w.get(AT + RVA_FALLS) != 0);
            if w.emptied() || (there && !was) {
                begun = w.room();
                begins += 1;
                assert!(!(snowed && w.get(AT + RVA_FALLS) != 0), "{now}: the last flakes are gone at once");
            }
            assert!(w.room() <= MOST_ROOM);
            if now - since > 1600 {
                let to = fall(chosen, MOST_ROOM, &RATES);
                match sky {
                    1 => assert!(w.room() == OWN_ROOM && begun == OWN_ROOM && w.now() == own, "{now}: {} {begun}", w.room()),
                    2 => assert!(w.room() == to.room && begun == to.room && w.now().0 == depth(to.size), "{now}: {} {begun} {to:?}", w.room()),
                    _ => assert!(now - since < 6600 || (w.room() == OWN_ROOM && w.now() == own), "{now}: {}", w.room()),
                }
                seen[sky] += 1;
            }
            if now % 500 == 0 {
                if sky == 2 {
                    w.run(|m, c| far.step(AT, now, chosen, m, c));
                } else {
                    let last = w.run(|m, c| far.end(AT, now, m, c));
                    assert!(last || w.now() == own, "{now}");
                }
                white = sky == 2;
            }
        }
        assert!(seen.iter().all(|n| *n > 30_000) && begins > 100, "{seen:?} {begins}");
    }

    /// For rain that falls farther off the list is longer in dry weather already, so nothing begins anew when it
    /// begins to rain, nor with snow that needs the same. Any other snow has what it needs. It is never longer
    /// than the buffers, and the game's own again without such rain.
    #[test]
    fn rain_farther_off_has_its_room_before_it_falls() {
        for (made, chosen, snows) in [(MOST_ROOM, USUAL, SOME_ROOM), (SOME_ROOM, [5, 1], SOME_ROOM), (MOST_ROOM, [5, 3], MOST_ROOM), (MOST_ROOM, [0, 1], OWN_ROOM), (OWN_ROOM, [1, 0], OWN_ROOM)] {
            let w = World::of(made);
            let own = w.now();
            let rains = made.min(SOME_ROOM);
            let mut far = Far::default();
            let mut t = 0;
            // For some looks: how long the list is then, and whether it began anew.
            let mut looks = |far: &mut Far, snow: bool| {
                let mut anew = false;
                for _ in 0..20 {
                    t += 500;
                    w.run(|m, c| if snow { far.step(AT, t, chosen, m, c) } else { _ = far.end(AT, t, m, c) });
                    anew |= w.emptied();
                }
                (w.room(), anew)
            };
            far.rains(true);
            assert_eq!(looks(&mut far, false), (rains, made > SOME_ROOM), "{made} {chosen:?}: dry");
            w.falls(0, RVA_RAINS, Some([1.0, 0.8]));
            assert_eq!(looks(&mut far, false), (rains, false), "{made} {chosen:?}: rain");
            assert_eq!(looks(&mut far, true), (snows, snows != rains), "{made} {chosen:?}: snow");
            assert_eq!(looks(&mut far, false), (rains, snows != rains), "{made} {chosen:?}: rain again");
            assert_eq!(w.now(), own);
            far.rains(false);
            assert_eq!(looks(&mut far, false), (OWN_ROOM, made != OWN_ROOM), "{made} {chosen:?}: as the game has it");
        }
    }

    /// Hail of the game's own right after our snow: it has the game's numbers once ours is down.
    #[test]
    fn hail_of_the_games_own_after_snow_is_its_own() {
        let w = World::new();
        let own = w.now();
        let mut far = Far::default();
        assert!(!w.run(|m, c| far.end(AT, 0, m, c)) && far.depth().is_none());
        w.run(|m, c| far.step(AT, 500, USUAL, m, c));
        assert_eq!(far.depth(), Some(depth(4.0)));
        w.falls(1, RVA_FALLS, Some([1.0, 0.7]));
        for t in 2..40 {
            let last = w.run(|m, c| far.end(AT, t * 500, m, c));
            let down = (t - 2) * 500 >= LAST;
            assert_eq!((last, w.now() == own, w.room() == OWN_ROOM, far.depth().is_none()), (!down, down, down, down), "{t}");
        }
    }

    /// The last flakes are there as long as they live in the game's time, however slow that goes meanwhile.
    #[test]
    fn the_last_flakes_live_by_the_games_time() {
        let mut far = Far::default();
        let looks: Vec<f32> = [(1000, 1.0), (2000, 1.0), (4000, 0.1), (14_000, 0.1), (15_000, 0.5), (15_000, 1.0), (14_000, 1.0), (16_000, 1.0)].map(|(now, speed)| far.ended_for(now, speed)).into();
        let right = [0.0, 1000.0, 1200.0, 2200.0, 2700.0, 2700.0, 2700.0, 4700.0];
        assert!(looks.iter().zip(right).all(|(is, right)| (is - right).abs() < 0.1), "{looks:?}");
    }

    #[test]
    fn a_table_that_is_not_the_known_one_is_left_alone() {
        let s = TABLE + SNOW * KIND_LEN;
        for (at, v) in [(s, 1), (s + DEPTH, 30.0f32.to_bits()), (s + KNOWN[0].0, 0), (s + RATE + 8, 0), (s + RATE + 8, 400), (KEYS + KEY_VALUE, f32::NAN.to_bits()), (AT + RVA_KINDS_COUNT, 25)] {
            let w = World::of(OWN_ROOM);
            w.set(at, v);
            let before = w.0.borrow().clone();
            let mut far = Far::default();
            w.run(|m, c| (far.step(AT, 0, USUAL, m, c), far.step(AT, 60_000, USUAL, m, c), far.end(AT, 60_500, m, c)));
            assert_eq!(*w.0.borrow(), before, "{at:#x}");
            // Nor is a longer list used for it.
            let w = World::new();
            w.set(at, v);
            let mut far = Far::default();
            w.run(|m, c| (far.step(AT, 0, USUAL, m, c), far.step(AT, 500, USUAL, m, c)));
            assert!(w.room() == OWN_ROOM && w.emptied(), "{at:#x}");
        }
    }

    /// With the game's own list they fall as far as it has room for, and numbers somebody else put in
    /// are left.
    #[test]
    fn only_with_room_and_only_our_own_numbers() {
        let w = World::of(OWN_ROOM);
        let mut far = Far::default();
        for t in 0..100 {
            w.run(|m, c| far.step(AT, t * 500, [1, 2], m, c));
            assert!((w.now().0 - 39.5).abs() < 0.1 && (w.now().2[2] - 8.19).abs() < 0.01, "{:?}", w.now());
            assert_eq!((w.room(), w.emptied()), (OWN_ROOM, false));
        }
        // It has all the room a light snow needs, so that falls as far as chosen.
        w.run(|m, c| far.step(AT, 60_000, [1, 0], m, c));
        assert_eq!((w.now().0, w.now().2[2], w.room()), (depth(4.0), 1.75 * 2.0, OWN_ROOM));
        let w = World::new();
        let mut far = Far::default();
        w.run(|m, c| far.step(AT, 0, USUAL, m, c));
        w.set(TABLE + SNOW * KIND_LEN + DEPTH, 60.0f32.to_bits());
        w.run(|m, c| (far.step(AT, 500, USUAL, m, c), far.step(AT, 60_000, USUAL, m, c)));
        assert_eq!((w.now().0, w.room()), (60.0, OWN_ROOM));
        // A number of the list that is none of ours stays, and one longer than the buffers never is.
        for (made, is, to) in [(MOST_ROOM, 20_000, 20_000), (SOME_ROOM, OWN_ROOM, SOME_ROOM), (MOST_ROOM, OWN_ROOM, ROOMS[2])] {
            let w = World::of(made);
            w.set(AT + RVA_ROOM, is);
            let mut far = Far::default();
            w.run(|m, c| (far.step(AT, 0, [3, 3], m, c), far.step(AT, 500, [3, 3], m, c)));
            assert_eq!(w.room(), to);
        }
        // Before the buffers are there nothing is said of the list.
        let w = World::new();
        w.set_ptr(AT + RVA_MADE[1], 0);
        let mut far = Far::default();
        w.run(|m, c| (far.end(AT, 0, m, c), far.step(AT, 500, [1, 2], m, c)));
        assert!(w.room() == MOST_ROOM && (w.now().0 - 39.5).abs() < 0.1, "no more than the game's own has room for");
    }

    /// A table made anew (another world) has the game's numbers, and gets ours again.
    #[test]
    fn a_table_made_anew_is_changed_again() {
        let w = World::new();
        let mut far = Far::default();
        w.run(|m, c| far.step(AT, 0, USUAL, m, c));
        w.set(AT + RVA_KINDS_COUNT, 0);
        w.run(|m, c| far.step(AT, 500, USUAL, m, c));
        assert_eq!(w.room(), OWN_ROOM);
        w.table();
        w.set(AT + RVA_KINDS_COUNT, KINDS);
        w.run(|m, c| far.step(AT, 1000, USUAL, m, c));
        let ours = (depth(4.0), 1.75 * 4.0, SOME_ROOM);
        assert_eq!((w.now().0, w.now().2[2], w.room()), ours);
        // In the same place, and too fast to be missed in between; but not without an end.
        for t in 2..60 {
            w.table();
            w.run(|m, c| far.step(AT, t * 1000, USUAL, m, c));
            assert_eq!((w.now().0, w.now().2[2], w.room()), if t < 22 - 1 { ours } else { (27.0, 1.75, OWN_ROOM) }, "{t}");
        }
        assert!(far.over);
    }

    /// Where the shaders' copy cannot be written the game's own numbers stay, and it is given up.
    #[test]
    fn without_the_shaders_copy_nothing_stays_changed() {
        let w = World::new();
        let own = w.now();
        let mut far = Far::default();
        for t in 0..u64::from(TRIES) + 2 {
            w.run(|m, _| far.step(AT, t * 500, USUAL, m, &|_, _| None));
            assert_eq!(w.now(), own);
        }
        assert!(far.over && w.room() == OWN_ROOM);
        assert!(a_depth(27.0) && a_depth(depth(4.0)) && a_depth(depth(64.0)) && !a_depth(0.0) && !a_depth(20.0) && !a_depth(f32::NAN));
    }

    /// The list is asked for only after the program has set its number and before any buffer is, not
    /// for the game's own snow, and only a little longer where the game has no memory to spare.
    #[test]
    fn the_longer_list_is_asked_for_in_time_or_not_at_all() {
        let w = World(RefCell::default());
        let at = AT + RVA_ROOM;
        for r in RVA_MADE {
            w.set_ptr(AT + r, 0);
        }
        w.set(at, 0);
        w.set(at + 4, 0);
        w.set(at + 8, 0);
        w.run(|m, _| ask(AT, USUAL, Kind::OWN, false, m));
        assert_eq!((w.get(at), said_room()), (0, "not the number known"));
        w.set(at, OWN_ROOM);
        w.set(at + 4, u32::MAX);
        w.set(at + 8, 0x0101_0100);
        w.set_ptr(AT + RVA_MADE[2], 0x5_0000_0000);
        w.run(|m, _| ask(AT, USUAL, Kind::OWN, false, m));
        assert_eq!((w.get(at), said_room()), (OWN_ROOM, "made before it could be asked for"));
        w.set_ptr(AT + RVA_MADE[2], 0);
        for own in [[0, 0], [0, 1], [0, 2], [0, 3]] {
            w.run(|m, _| ask(AT, own, Kind::OWN, false, m));
            assert_eq!(w.get(at), OWN_ROOM);
        }
        for (memory, to) in [(None, SOME_ROOM), (Some(1277 << 20), SOME_ROOM), (Some(2199 << 20), SOME_ROOM), (Some(3840 << 20), SOME_ROOM)] {
            ASKED.store(0, Ordering::Release);
            w.set(at, OWN_ROOM);
            if let Some(all) = memory {
                w.set_ptr(AT + RVA_MEMORY + MEMORY_ALL, all);
            }
            w.run(|m, _| ask(AT, [1, 0], Kind::OWN, false, m));
            assert_eq!((w.get(at), said_room()), (to, "asked for in time"));
        }
        // Rain farther off needs the second, and the snow what it did.
        for (chosen, rain, to) in [([0, 1], true, SOME_ROOM), ([0, 1], false, OWN_ROOM), ([1, 0], true, SOME_ROOM)] {
            ASKED.store(0, Ordering::Release);
            w.set(at, OWN_ROOM);
            w.run(|m, _| ask(AT, chosen, Kind::OWN, rain, m));
            assert_eq!(w.get(at), to, "{chosen:?} {rain}");
        }
    }

    /// Nothing is made where the game would have too little left, as far as that is known.
    #[test]
    fn a_picture_only_where_it_fits() {
        let w = World::new();
        let fits = |all: Option<u64>, out: u64, mb: usize| {
            if let Some(all) = all {
                w.set_ptr(AT + RVA_MEMORY + MEMORY_ALL, (all << 20) as usize);
            }
            w.set_ptr(AT + RVA_MEMORY + MEMORY_OUT, (out << 20) as usize);
            w.run(|m, _| fits(AT, mb << 20, m))
        };
        assert!(fits(None, 5000, 19));
        assert!(fits(Some(3840), 1485, 19) && fits(Some(2199), 2084, 19) && fits(Some(1277), 1179, 2));
        assert!(!fits(Some(2199), 2085, 19) && !fits(Some(1277), 1180, 2) && !fits(Some(1277), 1277, 2));
        assert!(fits(Some(1277), 1278, 2)); // no such numbers
    }

    /// Whoever leaves the menu as it is has a list no longer than that needs.
    #[test]
    fn no_longer_a_list_than_chosen() {
        // Whoever has them fall farther has the second at least.
        let few = [([0, 1], OWN_ROOM), ([0, 3], OWN_ROOM), ([1, 0], SOME_ROOM), (USUAL, SOME_ROOM), ([1, 3], SOME_ROOM), ([5, 0], SOME_ROOM), ([5, 3], SOME_ROOM)];
        let blizzard = Kind { many: 2.0, ..Kind::OWN };
        let many = [(USUAL, SOME_ROOM), ([5, 1], SOME_ROOM), ([5, 2], SOME_ROOM), ([1, 3], SOME_ROOM), ([2, 3], ROOMS[2]), ([5, 3], ROOMS[2])];
        for (kind, (chosen, to)) in few.into_iter().map(|c| (Kind::OWN, c)).chain(many.into_iter().map(|c| (blizzard, c))) {
            assert_eq!(asks(chosen, kind, true), to, "{chosen:?} {kind:?}");
            assert_eq!(asks(chosen, kind, false), to.min(SOME_ROOM));
        }
    }

    /// With each other number the game is told to empty the list at the same look, and once more later.
    #[test]
    fn the_list_is_emptied_at_once_and_once_more() {
        let w = World::new();
        let mut far = Far::default();
        let look = |far: &mut Far, t: u64, chosen: [u8; 2]| {
            w.run(|m, c| far.step(AT, t, chosen, m, c));
            (w.room(), w.emptied())
        };
        assert_eq!(look(&mut far, 0, USUAL), (SOME_ROOM, true));
        assert_eq!([50, 500, 1000].map(|t| look(&mut far, t, USUAL).1), [false, true, false]);
        assert_eq!(look(&mut far, 1500, [4, 2]), (ROOMS[2], true));
        assert_eq!([2000, 2500].map(|t| look(&mut far, t, [4, 2]).1), [true, false]);
        // Not where it is long enough as it is: the flakes in the air go on.
        assert_eq!(look(&mut far, 2600, [5, 2]), (ROOMS[2], false));
        w.falls(0, RVA_RAINS, Some([1.0, 0.6]));
        w.run(|m, c| far.end(AT, 3000, m, c));
        assert_eq!((w.room(), w.emptied()), (OWN_ROOM, true));
    }

    // -------------------------------------------------------------- a kind of snow, and what falls beyond

    const HEAVY: Kind = Kind { size: [0.9, 1.1], fall: Some([5.0, 6.5]), many: 1.5 };

    /// With each kind flakes come, fall and look by its numbers from the next look on, and nothing has to
    /// begin anew for that. The game's own are back with its hail.
    #[test]
    fn each_kind_falls_in_its_own_way() {
        let w = World::new();
        let own = (w.now(), w.sinks());
        let mut far = grown(100);
        let shape = |far: &Far| unpacked(far.larger.told.shape.load(Ordering::Acquire));
        for t in 0..5 {
            w.run(|m, c| far.step(AT, t * 120, USUAL, m, c));
            passes(&far, DRAWN);
        }
        assert_eq!((w.now().2[2], w.sinks(), shape(&far)), (1.75 * 4.0, FALLS[0], [1.0; 2]), "as hail does");
        w.emptied();
        let light = Kind { size: [0.7; 2], fall: Some([4.0, 5.0]), many: 0.5 };
        for (i, kind) in [HEAVY, light, Kind::OWN, HEAVY].into_iter().enumerate() {
            far.kind = (kind, 1.5 / kind.many);
            w.run(|m, c| far.step(AT, 1000 + i as u64 * 500, USUAL, m, c));
            assert_eq!((w.now().2[2], w.sinks(), shape(&far)), (1.75 * 4.0 * kind.many, kind.fall.unwrap_or(FALLS[0]), kind.size));
            assert!(!w.emptied() && w.now().0 == depth(4.0) && made_larger(&far).is_some());
        }
        w.run(|m, _| far.leave(AT, 5000, m));
        assert_eq!(shape(&far), [1.0; 2], "at once: rain may come");
        for t in 0..8 {
            passes(&far, DRAWN);
            w.run(|m, c| far.end(AT, 5120 + t * 120, m, c));
        }
        assert_eq!((w.now(), w.sinks()), own);
        // A speed that is not as known is left, and it snows all the same.
        w.set(SPEEDS[0], 0);
        let mut far = grown(100);
        far.kind = (HEAVY, 1.0);
        for t in 0..5 {
            w.run(|m, c| far.step(AT, t * 120, USUAL, m, c));
            passes(&far, DRAWN);
        }
        assert_eq!((w.now().2[2], w.get(SPEEDS[0])), (1.75 * 4.0 * 1.5, 0));
        // The size of a frame's drops: by the kind, and by how much larger all are made.
        for (told, shape, to) in [(0u32, [0.5, 3.0], [0.5, 3.0]), (3.0f32.to_bits(), [0.5, 3.0], [1.5, 9.0]), (3.0f32.to_bits(), [1.0; 2], [3.0; 2])] {
            [0, 4].iter().for_each(|o| w.set(AT + RVA_SIZES + o, 1.0f32.to_bits()));
            w.run(|m, _| make_larger(AT, told, shape, m));
            assert_eq!([0, 4].map(|o| w.float(AT + RVA_SIZES + o)), to);
        }
        assert_eq!([[1.0f32, 1.0], [0.65, 3.2], [1.1, 1.2]].map(|v| unpacked(packed(v)) == v), [true; 3]);
        assert_eq!(unpacked(0), [1.0; 2]);
    }

    /// The shaders' copy of the first kind and of those beyond, a word at a time.
    struct Copies(RefCell<[Record; 4]>, Cell<u32>);

    impl Copies {
        fn words(&self, kind: usize, put: &[(usize, u32)]) -> Option<Record> {
            let mut of = self.0.borrow_mut();
            let is = &mut of[if kind == SNOW { 0 } else { 1 + BEYOND.iter().position(|k| k.0 == kind)? }];
            put.iter().for_each(|(at, v)| is[at / 4] = *v);
            self.1.set(self.1.get() + put.len() as u32);
            Some(*is)
        }
    }

    /// Beyond the first box fall the same flakes in boxes of their own, but only while the first do and are
    /// drawn larger farther off; and no word is written twice.
    #[test]
    fn beyond_the_first_box_the_same_flakes_fall() {
        let w = World::new();
        let copies = Copies(RefCell::new(std::array::from_fn(|n| std::array::from_fn(|i| 1000 + (n * 2000 + i) as u32))), Cell::new(0));
        let mut far = Far { more: true, ..grown(100) };
        far.kind = (HEAVY, 1.0);
        let falls_too = |far: &Far| far.larger.told.farther.load(Ordering::Acquire);
        let all = |boxes: usize| (1u32 << boxes) - 1;
        let mut t = 0;
        let mut look = |far: &mut Far, chosen: [u8; 2]| {
            t += 120;
            w.run(|m, c| far.step(AT, t, chosen, m, c));
            w.run(|m, _| far.farther(AT, m, &|kind, put| copies.words(kind, put)));
            passes(far, DRAWN);
        };
        // The game's own distance is one box.
        (0..5).for_each(|_| look(&mut far, [0, 1]));
        assert!(falls_too(&far) == 0 && copies.1.get() == 0 && made_larger(&far).is_none() && far.is.many == 1.5);
        // The first of the others begins anew. From then on nothing does: near the camera it is the same.
        (0..5).for_each(|_| look(&mut far, USUAL));
        w.emptied();
        let near = (w.now(), w.drawn(), made_larger(&far));
        assert!(near.0.0 == depth(FIRST) && (near.0.2[2] - 1.75 * 1.5 * FIRST_GETS).abs() < 1e-4 && near.2.is_some());
        for (i, (chosen, boxes)) in [([5, 1], 3), ([2, 1], 2), ([1, 1], 1), ([3, 1], 2), ([4, 1], 3), ([5, 1], 3)].into_iter().enumerate() {
            look(&mut far, chosen);
            assert_eq!((falls_too(&far), w.emptied()), (all(boxes), false), "{chosen:?}");
            assert_eq!((w.now(), w.drawn(), made_larger(&far)), near);
            let want = beyond(SIZES[usize::from(chosen[0])]);
            for (n, (kind, _)) in BEYOND.into_iter().enumerate().take(boxes) {
                let (at, deep) = (TABLE + kind * KIND_LEN, depth(want[n][0]));
                assert_eq!(w.float(at + DEPTH), deep);
                assert!((w.float(COME[n] + KEY_VALUE) - 1.75 * 1.5 * EACH_GETS).abs() < 1e-4, "{chosen:?}");
                assert_eq!([0, 4].map(|o| w.float(SPEEDS[1 + n] + o)), HEAVY.fall.unwrap());
                assert!(LIKE_OURS.into_iter().flat_map(|o| o.step_by(4)).all(|o| w.get(at + o) == 0x100 + o as u32));
                let of = copies.0.borrow();
                assert!((0..RECORD / 4).all(|k| match k * 4 {
                    DEPTH_COPY => of[1 + n][k] == deep.to_bits(),
                    o if o == LONGEST.0 => of[1 + n][k] == LONGEST.1.to_bits(),
                    _ => of[1 + n][k] == of[0][k],
                }));
            }
            let puts = copies.1.get();
            look(&mut far, chosen);
            // All words of each once, and the depth of the one that fell before.
            assert!(copies.1.get() == puts && (i > 0 || puts == 3 * RECORD as u32 / 4 + 1), "{puts}");
        }
        // Another look of the first is another of all.
        copies.0.borrow_mut()[0][0x98 / 4] = 7;
        look(&mut far, [5, 1]);
        assert!(copies.0.borrow().iter().all(|c| c[0x98 / 4] == 7) && falls_too(&far) == all(3));
        // Where a kind or its copy is not as known none falls in its box, but in all others.
        for n in 0..3 {
            for at in [TABLE + BEYOND[n].0 * KIND_LEN, TABLE + BEYOND[n].0 * KIND_LEN + RATE + 8, SPEEDS[1 + n]] {
                let was = w.get(at);
                w.set(at, 0);
                look(&mut far, [5, 1]);
                assert!(falls_too(&far) == all(3) ^ 1 << n && w.now() == near.0, "{at:#x}");
                w.set(at, was);
                look(&mut far, [5, 1]);
                assert_eq!(falls_too(&far), all(3));
            }
        }
        w.run(|m, _| far.farther(AT, m, &|_, _| None));
        assert_eq!(falls_too(&far), 0);
        look(&mut far, [5, 1]);
        // It ends with the first ones, at once.
        assert_eq!(falls_too(&far), all(3));
        w.run(|m, _| far.leave(AT, 90_000, m));
        assert_eq!(falls_too(&far), 0);
        // Never while the first are held up, nor where flakes cannot be larger far off: then it is one box.
        let w = World::new();
        let mut far = Far { more: true, ..grown(100) };
        for i in 0..5 {
            w.run(|m, c| far.step(AT, 91_000 + i * 120, [5, 1], m, c));
            w.run(|m, _| far.farther(AT, m, &|kind, put| copies.words(kind, put)));
            assert_eq!((falls_too(&far) == all(3), i), (w.now().2[2] > 0.0, i));
            passes(&far, DRAWN);
        }
        assert_eq!(falls_too(&far), all(3));
        let w = World::new();
        let mut far = Far { more: true, ..grown(100) };
        far.larger.hooked = false;
        w.run(|m, c| far.step(AT, 0, [5, 1], m, c));
        assert_eq!((w.now().0, far.is.far, w.now().2[2]), (depth(64.0), OWN.far, 1.75 * 32.0));
    }

    /// Our record is one of the game's list, or none at all: the game forgets all with their memory.
    #[test]
    fn a_record_the_game_forgot_is_none() {
        let w = World::new();
        let of = |record: usize| w.run(|m, _| listed(AT, record, m));
        w.set(AT + RVA_ALL_COUNT, 0);
        assert!(!of(0) && !of(FALLING[1]));
        FALLING.iter().enumerate().for_each(|(i, at)| w.set_ptr(AT + RVA_ALL + i * 8, *at));
        for n in 0..4 {
            w.set(AT + RVA_ALL_COUNT, n);
            assert_eq!([0, 1, 2].map(|i| of(FALLING[i as usize])), [0, 1, 2].map(|i| i < n));
        }
        assert!(!of(0) && !of(FALLING[0] + 0x38));
    }

    // -------------------------------------------------------------- larger farther off

    /// How many times as large as the game's a flake is drawn so far off (m), made so many times as
    /// large, with these numbers of the shaders.
    fn seen(by: f32, [near, rise]: [f32; 2], off: f32) -> f32 {
        by * (near + (off * rise).min(1.0) * (1.0 - near))
    }

    #[test]
    fn near_the_camera_they_are_as_ever_and_far_off_they_can_be_seen() {
        for size in SIZES[1..].iter().copied().chain([1.001, 1.5, 2.9, 40.0]) {
            let deep = depth(size);
            let (by, to) = ours(size);
            assert!(a_copy(NEAR_COPY, to[0]) && a_copy(RISE_COPY, to[1]) && by < 4.0, "{size}");
            for (off, v) in [(1.0, 0.9), (2.0, 0.95), (3.0, 1.0), (4.0, 1.05), (5.0, 1.1), (20.0, 1.85)] {
                assert!((seen(by, to, off) - v).abs() < 1e-3, "{size}: {} at {off} m", seen(by, to, off));
            }
            // One of 2 cm in a picture 1440 high that shows 50 degrees from top to bottom.
            let high = |off: f32| 0.02 * seen(by, to, off) / off * 720.0 / 25f32.to_radians().tan();
            let all: Vec<f32> = (10..).map(|i| i as f32 * 0.1).take_while(|off| *off <= deep).map(high).collect();
            assert!(all.windows(2).all(|w| w[1] < w[0]) && *all.last().unwrap() > 1.09, "{size}: {:?}", all.last());
            assert!(all.iter().take(591).all(|h| *h > 1.98), "{size}: two pixels up to 60 m");
        }
        assert_eq!((ours(16.0), ours(64.0).0), (ours(64.0), 3.85));
        assert!(a_copy(NEAR_COPY, OWN_NEAR) && a_copy(RISE_COPY, OWN_RISE) && a_copy(DEPTH_COPY, 27.0));
        assert!([0.0, 1.5, f32::NAN].iter().all(|v| !a_copy(NEAR_COPY, *v) && !a_copy(RISE_COPY, *v)) && !a_copy(COMES_COPY, 1.0));
    }

    /// The game's thread: each frame's sizes once, by the number that is told, and only while the
    /// table has a deeper box than the game's.
    #[test]
    fn a_frame_is_made_larger_only_with_our_table() {
        let w = World::new();
        let own = [0.8f32, 1.2];
        let frame = |told: u32| {
            for (o, v) in [0, 4].into_iter().zip(own) {
                w.set(AT + RVA_SIZES + o, v.to_bits());
            }
            w.run(|m, _| make_larger(AT, told, [1.0; 2], m));
            [0, 4].map(|o| w.float(AT + RVA_SIZES + o))
        };
        let mut l = grown(9).larger;
        let told = |l: &Larger| l.told.larger.load(Ordering::Acquire);
        assert_eq!(frame(told(&l)), own);
        l.start(43.0);
        assert_eq!(frame(told(&l)), own, "the game's own depth");
        w.set(TABLE + SNOW * KIND_LEN + DEPTH, depth(16.0).to_bits());
        for _ in 0..3 {
            assert_eq!(frame(told(&l)), own.map(|v| v * 3.0), "never twice");
        }
        for (at, v) in [(AT + RVA_KINDS_COUNT, 0), (AT + RVA_KINDS, 0), (TABLE + SNOW * KIND_LEN + DEPTH, f32::NAN.to_bits())] {
            let was = w.get(at);
            w.set(at, v);
            w.set(AT + RVA_KINDS + 4, if at == AT + RVA_KINDS { 0 } else { (TABLE >> 32) as u32 });
            assert_eq!(frame(told(&l)), own, "{at:#x}");
            w.set(at, was);
            w.set(AT + RVA_KINDS + 4, (TABLE >> 32) as u32);
        }
        assert_eq!(frame(told(&l)), own.map(|v| v * 3.0));
        l.stop(0);
        assert_eq!(frame(told(&l)), own);
        // The frame that was just being told so counts only after this: so the first says nothing.
        assert!(!l.stopped(0) && !l.stopped(AT_LAST - 1));
        l.told.frames.fetch_add(1, Ordering::AcqRel);
        assert!(!l.stopped(0));
        l.told.frames.fetch_add(1, Ordering::AcqRel);
        assert!(l.stopped(0));
        // Where no frame comes there is none that could be wrong.
        l.start(43.0);
        l.stop(10);
        assert!(!l.stopped(9 + AT_LAST) && l.stopped(10 + AT_LAST));
    }

    /// Step by step: none is made and the list is emptied, then the shaders get their numbers, then
    /// flakes come; another distance goes the same way, another amount at once; and back.
    #[test]
    fn the_shaders_are_told_while_none_is_in_the_air() {
        let w = World::new();
        let own = (w.now(), w.drawn());
        let mut far = grown(100);
        let look = |far: &mut Far, t: u64, chosen: [u8; 2]| {
            w.run(|m, c| far.step(AT, t, chosen, m, c));
            (w.now().2[2], w.drawn(), made_larger(far), w.emptied())
        };
        let come = |chosen: [u8; 2]| fall(chosen, MOST_ROOM, &RATES).many * 1.75;
        let (mut t, mut was) = (0, own.1);
        for chosen in [USUAL, [5, 1], [2, 0], [1, 1], [4, 3]] {
            let (by, to) = ours(SIZES[usize::from(chosen[0])]);
            assert_eq!(look(&mut far, t, chosen), (0.0, was, None, true), "{chosen:?}");
            assert_eq!(far.pause(), SOONER);
            // Not before the card is done with what was drawn.
            passes(&far, DRAWN - 1);
            assert_eq!(look(&mut far, t + 1, chosen), (0.0, was, None, false));
            passes(&far, 1);
            assert_eq!(look(&mut far, t + 2, chosen), (0.0, to, Some(by), false));
            passes(&far, DRAWN - 1);
            assert_eq!((look(&mut far, t + 3, chosen), far.pause()), ((0.0, to, Some(by), false), SOONER));
            passes(&far, 1);
            assert_eq!((look(&mut far, t + 4, chosen), far.pause()), ((come(chosen), to, Some(by), false), LOOKS));
            assert_eq!(w.now().0, depth(SIZES[usize::from(chosen[0])]));
            // How much it snows is another thing.
            let much = [chosen[0], (chosen[1] + 1) % 4];
            let (more, drawn, large, _) = look(&mut far, t + 7, much);
            assert_eq!((more, drawn, large), (come(much), to, Some(by)));
            look(&mut far, t + 900, chosen);
            w.emptied();
            (was, t) = (to, t + 1000);
        }
        // The farthest three are drawn alike: with them nothing is in the way of the flakes.
        for chosen in [[3, 3], [5, 3], [4, 3]] {
            t += 1000;
            let (more, drawn, large, _) = look(&mut far, t, chosen);
            assert_eq!((more, drawn, large, w.now().0), (come(chosen), was, Some(3.85), depth(SIZES[usize::from(chosen[0])])));
        }
        // 27 m is the game's own in everything.
        for i in 0..3 {
            look(&mut far, t + i, [0, 1]);
            passes(&far, DRAWN);
        }
        assert_eq!((w.now(), w.drawn(), made_larger(&far), w.room(), far.larger.gust), (own.0, own.1, None, OWN_ROOM, None));
        assert!(w.float(AT + RVA_GUSTS) == 7.0);
    }

    /// Snow that stops for a moment goes on, and what is chosen in that moment waits until the list
    /// is empty: the flakes from before are still in the air.
    #[test]
    fn a_choice_in_a_moments_break_waits_for_an_empty_list() {
        let w = World::new();
        let mut far = grown(100);
        for t in 0..5 {
            w.run(|m, c| far.step(AT, t * 120, USUAL, m, c));
            passes(&far, DRAWN);
        }
        w.emptied();
        assert!(!w.run(|m, _| far.leave(AT, 1000, m)) && w.now().2 == [0.0; 3]);
        w.run(|m, c| far.step(AT, 1100, USUAL, m, c));
        assert!(made_larger(&far).is_some() && !w.emptied() && w.now().2 == [0.0; 3], "it goes on, and nothing is lost");
        passes(&far, DRAWN);
        w.run(|m, c| far.step(AT, 1220, [2, 1], m, c));
        assert!(w.emptied() && w.drawn() == ours(4.0).1 && made_larger(&far).is_none(), "first the list");
        for t in 0..3 {
            passes(&far, DRAWN);
            w.run(|m, c| far.step(AT, 1340 + t * 120, [2, 1], m, c));
        }
        assert!(w.drawn() == ours(8.0).1 && made_larger(&far) == Some(ours(8.0).0) && w.now().2[2] > 0.0);
    }

    /// The end of a snowfall: no more are made at once, and only once no frame makes larger ones is
    /// the share of snow the game's again. The last ones come down as they fell; then the shaders'
    /// numbers, and then its own hail.
    #[test]
    fn the_last_flakes_come_down_as_they_fell() {
        for rains in [false, true] {
            let w = World::new();
            let own = (w.now(), w.drawn());
            let mut far = grown(100);
            for t in 0..5 {
                w.run(|m, c| far.step(AT, t * 120, [3, 1], m, c));
                passes(&far, DRAWN);
            }
            let ours = ours(16.0).1;
            assert!(made_larger(&far).is_some() && w.drawn() == ours && w.float(AT + RVA_GUSTS) == NEVER);
            w.falls(1, RVA_FALLS, Some([1.0, 0.5]));
            w.emptied();
            let go = |far: &mut Far, t: u64| w.run(|m, _| far.leave(AT, t, m));
            assert!(!go(&mut far, 1000) && made_larger(&far).is_none() && w.now().2 == [0.0; 3] && w.drawn() == ours && far.pause() == SOONER);
            passes(&far, BEGUN - 1);
            assert!(!go(&mut far, 1120) && w.float(AT + RVA_GUSTS) == NEVER);
            passes(&far, 1);
            assert!(go(&mut far, 1240) && far.pause() == LOOKS && w.float(AT + RVA_GUSTS) == 7.0);
            if rains {
                w.falls(0, RVA_RAINS, Some([1.0, 0.5]));
            }
            let mut t = 1240;
            let mut end = |far: &mut Far| {
                t += far.pause();
                passes(far, DRAWN);
                w.run(|m, c| far.end(AT, t, m, c))
            };
            if !rains {
                for _ in 0..12 {
                    assert!(end(&mut far) && w.drawn() == ours && w.now().0 == depth(16.0) && !w.emptied());
                }
                w.falls(1, RVA_FALLS, None);
            }
            // The list is the game's at once, and empty; what hail does stays ours until it can fall.
            assert!(end(&mut far) && w.emptied() && w.room() == OWN_ROOM && w.drawn() == ours && w.now().2 == [0.0; 3]);
            assert!(end(&mut far) && w.drawn() == own.1 && w.now().2 == [0.0; 3]);
            assert!(!end(&mut far) && (w.now(), w.drawn()) == own && far.own.is_none() && !far.larger.turned());
            for _ in 0..20 {
                w.emptied();
                assert!(!end(&mut far) || !rains);
                assert!((w.now(), w.drawn()) == own && !w.emptied(), "nothing more to do");
            }
        }
    }

    /// No gust begins with the flakes, one that blows ends first, and afterwards they come as ever.
    #[test]
    fn there_are_no_gusts_of_rain_with_larger_flakes() {
        let w = World::new();
        let mut l = grown(9).larger;
        w.set(AT + RVA_GUSTS, 3.0f32.to_bits());
        w.set(AT + RVA_GUST_NOW, 0x101);
        w.set_ptr(AT + RVA_GUST, FALLING[2]);
        assert!(!w.run(|m, _| l.calm(AT, m)) && w.float(AT + RVA_GUSTS) < 0.0 && l.gust.is_none());
        // The game's next frame: it is over, and says when the next one comes.
        (w.set(AT + RVA_GUST_NOW, 0), w.set(AT + RVA_GUSTS, 12.0f32.to_bits()));
        for i in 0..3 {
            assert!(w.run(|m, _| l.calm(AT, m)) == (i > 0) && w.float(AT + RVA_GUSTS) >= NEVER - 1.0 && l.gust == Some(12.0));
            // Counting it down changes nothing.
            w.set(AT + RVA_GUSTS, (NEVER - 0.016).to_bits());
        }
        // Given back, and once more where the game was just counting.
        for gives in [true, true, false] {
            w.set(AT + RVA_GUSTS, if gives { NEVER } else { 11.9 }.to_bits());
            w.run(|m, _| l.blow(AT, m));
            if !gives {
                assert!(l.gust.is_some(), "in the same frame that says nothing");
                l.told.frames.fetch_add(BEGUN, Ordering::AcqRel);
                w.run(|m, _| l.blow(AT, m));
            }
            assert_eq!((w.float(AT + RVA_GUSTS), l.gust.is_some()), if gives { (12.0, true) } else { (11.9, false) });
        }
        // Never in the very next moment, and nobody else's number.
        w.set(AT + RVA_GUSTS, 0.01f32.to_bits());
        assert!(!w.run(|m, _| l.calm(AT, m)));
        w.run(|m, _| l.blow(AT, m));
        assert_eq!(w.float(AT + RVA_GUSTS), SOON);
        assert!(!w.run(|m, _| l.calm(AT, m)));
        w.set(AT + RVA_GUSTS, 5.0f32.to_bits());
        w.run(|m, _| l.blow(AT, m));
        assert_eq!(w.float(AT + RVA_GUSTS), 5.0);
    }

    /// A weather without gusts: there is no record of one, the game does not count, and it is said to
    /// blow since the game was started. The snow does not wait for the end of that.
    #[test]
    fn a_weather_without_gusts_does_not_hold_the_snow_up() {
        let w = World::new();
        w.set(AT + RVA_GUST_NOW, 1);
        w.set(AT + RVA_GUSTS, 0);
        let mut far = grown(100);
        for t in 0..4 {
            w.run(|m, c| far.step(AT, t * 120, USUAL, m, c));
            passes(&far, DRAWN);
        }
        assert!(made_larger(&far).is_some() && w.now().2[2] == 7.0 && !far.larger.never);
        assert_eq!((w.get(AT + RVA_GUST_NOW), w.float(AT + RVA_GUSTS)), (0, NEVER));
        // Afterwards they may come, but not in the next moment.
        for t in 0..3 {
            w.run(|m, _| far.leave(AT, 1000 + t * 120, m));
            passes(&far, BEGUN);
        }
        assert!(w.float(AT + RVA_GUSTS) == SOON && far.larger.gust.is_none());
    }

    /// Where something else would be made larger as well, flakes stay as the game has them, and fall
    /// all the same; another snowfall is another try. Without the hook, or before the game has called
    /// it, nothing is touched.
    #[test]
    fn only_flakes_are_made_larger() {
        let looks = |w: &World, far: &mut Far, n: u64| {
            for t in 0..n {
                w.run(|m, c| far.step(AT, t * 120, [3, 1], m, c));
                assert!(made_larger(far).is_none());
                passes(far, DRAWN);
            }
        };
        let to = fall([3, 1], MOST_ROOM, &RATES);
        for i in 0..8 {
            let w = World::new();
            let own = w.drawn();
            let mut far = grown(if i == 1 { 0 } else { 100 });
            match i {
                0 => far.larger.hooked = false,
                1 => {}
                2 => w.set(COMES_COPY, 7),
                3 => w.falls(0, RVA_RAINS, Some([1.0, 0.4])),
                // Without a list one number counts, however hard it rains.
                4 => {
                    w.falls(0, RVA_RAINS, Some([0.5, 0.0]));
                    w.set(TABLE + RAIN * KIND_LEN + RATE + 8, 0);
                    w.set_ptr(TABLE + RAIN * KIND_LEN + RATE + RATE_ALONE, KEYS + 0x2000);
                    w.set(KEYS + 0x2000, 3.0f32.to_bits());
                }
                // A list that is none.
                5 => {
                    w.falls(0, RVA_RAINS, Some([1.0, 0.0]));
                    w.set(TABLE + RAIN * KIND_LEN + RATE + 8, 400);
                }
                // A gust that does not end.
                6 => {
                    w.set_ptr(AT + RVA_GUST, FALLING[2]);
                    w.set(AT + RVA_GUST_NOW, 1);
                }
                // Snow of another kind, which the shaders draw by numbers of its own.
                _ => {
                    w.falls(1, RVA_FALLS, Some([1.0, 0.5]));
                    w.set(FALLING[1], OTHER as u32);
                }
            }
            if i == 1 {
                w.run(|m, c| far.step(AT, 0, [3, 1], m, c));
                assert!(made_larger(&far).is_none());
            } else {
                looks(&w, &mut far, 45);
                assert_eq!(far.larger.never, i > 1, "{i}");
            }
            assert_eq!((w.drawn(), w.now().0, w.now().2[2], w.room()), (own, depth(16.0), to.many * 1.75, to.room), "{i}");
            if i > 1 {
                w.set(COMES_COPY, u32::MAX);
                w.falls(0, RVA_RAINS, None);
                w.falls(1, RVA_FALLS, None);
                w.set_ptr(AT + RVA_GUST, 0);
                for t in 0..12 {
                    let now = 90_000 + t * 120;
                    if t < 4 {
                        w.run(|m, c| far.end(AT, now, m, c));
                    } else {
                        w.run(|m, c| far.step(AT, now, [3, 1], m, c));
                    }
                    passes(&far, DRAWN);
                }
                assert!(made_larger(&far) == Some(3.85) && w.now().2[2] == to.many * 1.75, "{i}");
            }
        }
        // Rain that is over in time is nothing, nor is one of less than a drop a frame.
        for (part, hard) in [(1.0, 0.0), (0.0, 1.0), (1.0, 0.002)] {
            let w = World::new();
            let mut far = grown(100);
            w.falls(0, RVA_RAINS, Some([1.0, 0.8]));
            looks(&w, &mut far, 5);
            w.falls(0, RVA_RAINS, Some([part, hard]));
            for t in 5..11 {
                w.run(|m, c| far.step(AT, t * 120, [3, 1], m, c));
                passes(&far, DRAWN);
            }
            assert!(made_larger(&far).is_some() && !far.larger.never, "{part} {hard}");
        }
    }

    /// A table and a copy made anew, or numbers that did not stay: no flake is made larger until the
    /// shaders draw them by ours again. Not without an end, though.
    #[test]
    fn what_the_shaders_lose_they_get_again() {
        for i in 0..4 {
            let w = World::new();
            let mut far = grown(100);
            let mut t = 0;
            let mut look = |far: &mut Far| {
                t += 500;
                w.run(|m, c| far.step(AT, t, [3, 1], m, c));
                passes(far, DRAWN);
            };
            (0..5).for_each(|_| look(&mut far));
            let ours = ours(16.0).1;
            assert!(made_larger(&far).is_some() && w.drawn() == ours);
            w.emptied();
            match i {
                0 => w.table(),
                1 => w.set(NEAR_COPY, 1.0f32.to_bits()),
                2 => w.set(RISE_COPY, OWN_RISE.to_bits()),
                _ => {
                    w.set(AT + RVA_KINDS_COUNT, 0);
                    look(&mut far);
                    assert!(made_larger(&far).is_none());
                    w.table();
                    w.set(AT + RVA_KINDS_COUNT, KINDS);
                    w.emptied();
                }
            }
            look(&mut far);
            assert!(made_larger(&far).is_none() && w.now().2 == [0.0; 3] && w.emptied(), "{i}");
            (0..4).for_each(|_| look(&mut far));
            assert!(made_larger(&far).is_some() && w.drawn() == ours && w.now().0 == depth(16.0) && w.now().2[2] > 0.0, "{i}");
            // Where the copy cannot be had for a moment nothing is lost.
            w.emptied();
            w.run(|m, c| far.step(AT, 90_000, [3, 1], m, &|o, v| if v.is_none() && o != COMES_COPY { None } else { c(o, v) }));
            assert!(made_larger(&far).is_some() && w.now().2[2] > 0.0 && !w.emptied());
        }
        // Made anew just after the list was emptied: flakes fell by it since, and have to go first.
        let w = World::new();
        let own = w.drawn();
        let mut far = grown(100);
        for (t, table) in [(0, false), (120, true), (240, false)] {
            if table {
                w.table();
            }
            w.run(|m, c| far.step(AT, t, [3, 1], m, c));
            assert_eq!((w.emptied(), w.drawn() == own, w.now().2), (t < 240, t < 240, vec![0.0; 3]), "{t}");
            passes(&far, DRAWN);
        }
        // Again and again: then they are left as the game has them, and it snows.
        let w = World::new();
        let own = w.drawn();
        let mut far = grown(100);
        for t in 0..400 {
            if made_larger(&far).is_some() && w.now().2[2] > 0.0 {
                w.set(NEAR_COPY, 1.0f32.to_bits());
            }
            w.run(|m, c| far.step(AT, t * 120, [3, 1], m, c));
            passes(&far, DRAWN);
        }
        assert!(far.larger.lost == TRIES && made_larger(&far).is_none() && w.drawn() == own && w.now().2[2] > 1.75 && !far.over);
        // They cannot be put in at all: the game's own flakes, and it is given up.
        let w = World::new();
        let own = (w.now(), w.drawn());
        let mut far = grown(100);
        for t in 0..60 {
            w.run(|m, c| far.step(AT, t * 120, [3, 1], m, &|o, v| if v.is_some() && o != DEPTH_COPY { None } else { c(o, v) }));
            assert!(made_larger(&far).is_none());
            passes(&far, DRAWN);
        }
        assert!(far.over && (w.now(), w.drawn()) == own && w.room() == OWN_ROOM);
    }

    /// While the game stands still for a while, as it does when it builds its shaders at the first snow, it is
    /// not given up.
    #[test]
    fn it_waits_while_the_game_stands_still() {
        let w = World::new();
        let own = w.drawn();
        let mut far = grown(100);
        let mut look = |t: u64, frames: u32| {
            w.run(|m, c| far.step(AT, t * 120, [3, 1], m, c));
            if frames > 0 {
                passes(&far, frames);
            }
            (w.drawn() == own, made_larger(&far).is_none(), far.larger.never)
        };
        // Eight seconds of it, from the second look on.
        look(0, 3);
        (1..67).for_each(|t| assert_eq!(look(t, 0), (true, true, false)));
        let last = (67..110).map(|t| look(t, 3)).last();
        assert_eq!(last, Some((false, false, false)));
    }

    /// Where no more frames are counted, or it is given up in the middle of a change, it still snows.
    #[test]
    fn it_snows_whatever_happens() {
        for frames in [0, 10] {
            let w = World::new();
            let own = w.drawn();
            let mut far = grown(100);
            for t in 0..60 {
                w.run(|m, c| far.step(AT, t * 120, [3, 1], m, c));
                passes(&far, if t < 3 { frames } else { 0 });
            }
            let to = fall([3, 1], MOST_ROOM, &RATES);
            assert_eq!((w.now().0, w.now().2[2], w.room()), (depth(16.0), to.many * 1.75, to.room));
            // With frames enough it was done by then.
            assert_eq!((w.drawn() == own, made_larger(&far).is_none(), far.larger.never), if frames == 0 { (true, true, true) } else { (false, false, false) });
        }
        let w = World::new();
        let mut far = grown(100);
        w.run(|m, c| far.step(AT, 0, [3, 1], m, c));
        assert_eq!(w.now().2, [0.0; 3]);
        w.set(TABLE + SNOW * KIND_LEN + DEPTH, 60.0f32.to_bits());
        w.run(|m, c| far.step(AT, 120, [3, 1], m, c));
        assert!(far.over && w.now().2 == RATES && w.now().0 == 60.0);
    }

    /// How a flake is lit and what it does where it lands is in the same copy ([`super::super::drops`]):
    /// each writes words of its own there, or the same into one, and neither takes what the other put
    /// in for a copy the game made anew.
    #[test]
    fn the_two_that_write_the_copy_do_not_disturb_each_other() {
        use super::super::drops::{Drops, RECORD};
        const LIT: [usize; 5] = [0x98, 0x9C, 0xA0, 0xE4, COMES_COPY];
        let w = World::new();
        for (o, v) in [(0x98, 1.0f32), (0x9C, 1.0), (0xA0, 1.0), (0xFC, 0.15), (0x100, 0.3), (0x104, 0.36)] {
            w.set(o, v.to_bits());
        }
        w.set(0xE4, 0x18);
        let copy = || std::array::from_fn::<u32, { RECORD / 4 }, _>(|i| w.0.borrow().get(&(i * 4)).copied().unwrap_or(0));
        let own = copy();
        let (mut far, mut drops) = (grown(100), Drops::default());
        let mut dice = 5u32;
        let mut roll = |n: u32| {
            dice = dice.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (dice >> 16) % n
        };
        let (mut falls, mut chosen, mut glow, mut looks, mut anew) = (true, USUAL, 1.0, [0; 2], false);
        // At the last look.
        let mut was = (false, glow);
        for t in 0..4000u64 {
            match roll(40) {
                0 => chosen = [roll(6) as u8, roll(4) as u8],
                1 => glow = 1.0 + roll(8) as f32,
                2 => falls = !falls,
                3 => {
                    w.table();
                    [0x98, 0x9C, 0xA0].iter().for_each(|o| w.set(*o, 1.0f32.to_bits()));
                    w.set(0xE4, 0x18);
                    anew = true;
                }
                _ => {}
            }
            let lost = far.larger.lost;
            let before = copy();
            let (depth, last) = if falls {
                w.run(|m, c| far.step(AT, t * 500, chosen, m, c));
                (far.depth(), false)
            } else if w.run(|m, _| far.leave(AT, t * 500, m)) {
                (None, w.run(|m, c| far.end(AT, t * 500, m, c)))
            } else {
                continue;
            };
            let after = copy();
            assert!((0..RECORD / 4).all(|i| before[i] == after[i] || [NEAR_COPY, RISE_COPY, DEPTH_COPY].contains(&(i * 4))), "{t}");
            let puts = Cell::new(0);
            drops.keep(falls, last, depth, (glow, false), &|put| {
                for (at, v) in put {
                    assert!(LIT.contains(at) || *at == DEPTH_COPY && *v == w.float(DEPTH_COPY).to_bits() || anew, "{t}: {at:#x}");
                    w.set(*at, *v);
                    puts.set(puts.get() + 1);
                }
                Some(copy())
            });
            assert!(far.larger.lost == lost || anew, "{t}");
            assert!(puts.get() == 0 || was != (falls, glow) || !falls && !last || anew, "{t}: {puts:?}");
            (anew, was) = (false, (falls, glow));
            looks[usize::from(falls)] += 1;
            if !falls && !last && far.own.is_none() && !far.larger.turned() {
                assert_eq!(copy(), own, "{t}");
            }
            passes(&far, DRAWN);
        }
        assert!(looks.iter().all(|n| *n > 500), "{looks:?}");
    }

    /// The game beside the worker, a step at a time: the thread that moves the world, the one that
    /// draws a frame while the first is at the next one already, and the card, which has the last few
    /// frames still to draw. What the worker writes is there at once, whatever they are at.
    struct Play {
        w: World,
        told: &'static Told,
        s: RefCell<Now>,
        /// How often each came: flakes made larger, the game's own hail, rain, and rain in gusts.
        seen: [Cell<u32>; 4],
    }

    #[derive(Default)]
    struct Now {
        dice: u32,
        time: u64,
        passed: u64,
        /// How much the game gets done while the worker is at a look.
        pace: u32,
        plan: VecDeque<Step>,
        /// How hard it falls, and how much of that is hail: by the weather, and as it is asked for.
        hard: f32,
        hail: f32,
        asked: Option<f32>,
        /// The weather has gusts.
        gusts: bool,
        /// Until when the records of rain and hail are there, and whether the first came just now.
        until: [u64; 2],
        begins: bool,
        /// What the game read of the gusts' time and of the mark that the list is to be emptied.
        left: f32,
        emptied: bool,
        /// How large all is made in the frame that is drawn.
        size: f32,
        /// All in the air: its kind, how large it was made, and until when the last such is there.
        air: Vec<(usize, f32, u64)>,
        /// How large the flakes were made in the frames the card still draws.
        card: VecDeque<Vec<f32>>,
    }

    #[derive(Clone, Copy, Debug)]
    enum Step {
        Numbers,
        Counted,
        Constants,
        Mark,
        Marked,
        Make,
        Draw,
        Weather,
        Gust,
        Gusted,
    }

    /// The weather's own size of all drops.
    const SIZE: f32 = 0.9;

    impl Now {
        fn roll(&mut self, n: u32) -> u32 {
            self.dice = self.dice.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (self.dice >> 16) % n
        }
    }

    impl Play {
        fn new(dice: u32, told: &'static Told) -> Play {
            let w = World::new();
            w.set(COMES_COPY, 7);
            // As at the start of the game: one is said to blow, and to end in the first frame.
            w.set(AT + RVA_GUST_NOW, 1);
            w.set(AT + RVA_GUSTS, 0);
            Play { w, told, s: RefCell::new(Now { dice, size: SIZE, ..Now::default() }), seen: Default::default() }
        }

        /// How many of a kind come, by the table as it is now.
        fn rate(&self, kind: usize, hard: f32) -> f32 {
            let entry = TABLE + kind * KIND_LEN;
            let keys = self.w.get(entry + RATE) as usize | (self.w.get(entry + RATE + 4) as usize) << 32;
            let key = |i: usize| (self.w.float(keys + i * KEY_LEN), self.w.float(keys + i * KEY_LEN + KEY_VALUE));
            let n = self.w.get(entry + RATE + 8) as u16 as usize;
            let i = (1..n - 1).find(|i| key(*i).0 > hard).unwrap_or(n - 1);
            let (a, b) = (key(i - 1), key(i));
            a.1 + (b.1 - a.1) * ((hard - a.0) / (b.0 - a.0)).min(1.0)
        }

        /// Whether the shaders draw one made so large as they should: the game's own by its numbers, one
        /// of ours by those that go with it.
        fn right(&self, size: f32) -> bool {
            let [near, rise] = self.w.drawn();
            let by = NEAR / near;
            if near == OWN_NEAR { size == SIZE && rise == OWN_RISE } else { (size / SIZE / by - 1.0).abs() < 1e-5 && ((by - NEAR) * GROWN * rise - 1.0).abs() < 1e-5 }
        }

        fn go(&self) {
            let mut s = self.s.borrow_mut();
            let s = &mut *s;
            let Some(step) = s.plan.pop_front() else {
                // While nothing is drawn; then the two threads side by side, each in its order.
                let mut both = [VecDeque::from([Step::Constants, Step::Mark, Step::Marked, Step::Make, Step::Draw]), VecDeque::from([Step::Weather, Step::Gust, Step::Gusted])];
                s.plan.extend([Step::Numbers, Step::Counted]);
                while both.iter().any(|b| !b.is_empty()) {
                    let which = s.roll(2) as usize;
                    let next = both[which].pop_front();
                    s.plan.extend(next);
                }
                return;
            };
            let w = &self.w;
            match step {
                Step::Numbers => {
                    for o in [0, 4] {
                        w.set(AT + RVA_SIZES + o, SIZE.to_bits());
                    }
                    w.run(|m, _| make_larger(AT, self.told.larger.load(Ordering::Acquire), [1.0; 2], m));
                }
                Step::Counted => {
                    self.told.frames.fetch_add(1, Ordering::AcqRel);
                    s.passed = u64::from(8 + s.roll(30));
                    s.time += s.passed;
                }
                Step::Constants => s.size = w.float(AT + RVA_SIZES),
                Step::Mark => {
                    s.emptied = std::mem::take(&mut s.begins) || w.0.borrow().get(&(AT + RVA_EMPTY)) == Some(&1);
                    if s.emptied {
                        s.air.clear();
                    }
                }
                Step::Marked => {
                    if s.emptied {
                        w.set(AT + RVA_EMPTY, 0);
                    }
                }
                Step::Make => {
                    for (i, rva) in [RVA_RAINS, RVA_FALLS, RVA_GUST].into_iter().enumerate() {
                        if w.get(AT + rva) == 0 {
                            continue;
                        }
                        let (kind, part, hard) = (w.get(FALLING[i]) as usize, w.float(FALLING[i] + 4), w.float(FALLING[i] + 8));
                        if self.rate(kind, hard) * part * s.passed as f32 >= 1.0 {
                            let until = s.time + 6000;
                            match s.air.iter_mut().find(|a| (a.0, a.1) == (kind, s.size)) {
                                Some(a) => a.2 = until,
                                None => s.air.push((kind, s.size, until)),
                            }
                            let of = [2, usize::from(s.size == SIZE), 3][i];
                            self.seen[of].set(self.seen[of].get() + 1);
                        }
                    }
                }
                Step::Draw => {
                    let time = s.time;
                    s.air.retain(|(_, _, until)| *until > time);
                    assert!(s.air.iter().all(|(kind, size, _)| *kind == SNOW || *size == SIZE), "{time}: rain as large as the flakes: {:?}", s.air);
                    s.card.push_back(s.air.iter().filter(|a| a.0 == SNOW).map(|a| a.1).collect());
                    if s.card.len() > 3 {
                        s.card.pop_front();
                    }
                    assert!(s.card.iter().flatten().all(|size| self.right(*size)), "{time}: {:?} drawn by {:?}", s.card, w.drawn());
                }
                Step::Weather => {
                    let hail = s.asked.unwrap_or(s.hail);
                    let was = s.until.iter().any(|t| *t > s.time);
                    for (i, rva, falls, hard) in [(0, RVA_RAINS, s.hard > 0.0, s.hard * (1.0 - hail)), (1, RVA_FALLS, hail > 0.0, s.hard * hail)] {
                        if falls {
                            s.until[i] = s.time + 5000;
                        }
                        w.falls(i, rva, (s.until[i] > s.time).then_some([f32::from(u8::from(falls)), hard]));
                    }
                    s.begins |= !was && s.until.iter().any(|t| *t > s.time);
                }
                Step::Gust => s.left = w.float(AT + RVA_GUSTS) - s.passed as f32 * 0.001,
                // A weather without them: no record, and nothing is counted.
                Step::Gusted if !s.gusts => w.set_ptr(AT + RVA_GUST, 0),
                Step::Gusted => {
                    let mut blows = w.get(AT + RVA_GUST_NOW) & 0xFF;
                    if s.left < 0.0 {
                        blows ^= 1;
                        s.left = 0.5 + s.roll(30) as f32 * 0.1;
                        w.set(AT + RVA_GUST_NOW, blows | blows << 8);
                    }
                    w.set(AT + RVA_GUSTS, s.left.to_bits());
                    let falls = s.until[0] > s.time;
                    for (o, v) in [(0, RAIN as u32), (4, if falls { 0.5 * blows as f32 } else { 0.0 }.to_bits()), (8, 1.0f32.to_bits())] {
                        w.set(FALLING[2] + o, v);
                    }
                    w.set_ptr(AT + RVA_GUST, if falls { FALLING[2] } else { 0 });
                }
            }
        }

        /// The worker at one of its looks and writes, and what the game gets done until the next.
        fn beside(&self, puts: Option<usize>) {
            let steps = {
                let mut s = self.s.borrow_mut();
                let (some, pace) = (s.roll(3) == 0, s.pace);
                if some && pace > 0 { s.roll(pace) } else { 0 }
            };
            (0..steps).for_each(|_| self.go());
            // It is there at once, or for the card only with a later frame.
            if puts.is_some_and(|o| o == NEAR_COPY || o == RISE_COPY) {
                let s = self.s.borrow();
                assert!(s.card.iter().flatten().count() == 0 && s.air.iter().all(|a| a.0 != SNOW), "{}: changed under {:?} {:?}", s.time, s.air, s.card);
            }
        }

        /// As [`super::super::Worker::tick`] does it.
        fn look(&self, far: &mut Far, falls: bool, chosen: [u8; 2]) {
            let now = {
                let mut s = self.s.borrow_mut();
                s.pace = [0, 0, 2, 12][s.roll(4) as usize];
                s.time
            };
            let beside = |puts: Option<usize>| self.beside(puts);
            if !falls && !self.w.run_beside(&beside, |m, _| far.leave(AT, now, m)) {
                return;
            }
            self.beside(None);
            if falls {
                self.s.borrow_mut().asked = Some(1.0);
                self.w.run_beside(&beside, |m, c| far.step(AT, now, chosen, m, c));
                self.w.set(COMES_COPY, u32::MAX);
            } else {
                if !self.w.run_beside(&beside, |m, c| far.end(AT, now, m, c)) {
                    self.w.set(COMES_COPY, 7);
                }
                self.beside(None);
                self.s.borrow_mut().asked = None;
            }
        }
    }

    /// Through weathers and choices at random, with the game at any point of its frames between two
    /// words the worker reads or writes: every flake is drawn as large as it should be in every frame,
    /// and every drop of rain and hail of the game's own is as large as ever.
    #[test]
    fn none_is_ever_drawn_too_large() {
        for (dice, hooked) in [(1, true), (2, true), (3, true), (4, true), (5, false)] {
            let mut far = grown(0);
            far.larger.hooked = hooked;
            let p = Play::new(dice, far.larger.told);
            let own = (p.w.now(), p.w.drawn());
            let (mut falls, mut chosen, mut since, mut next) = (false, USUAL, 0u64, 0u64);
            let mut lived = [0u32; 3];
            loop {
                let now = p.s.borrow().time;
                if now > 600_000 {
                    break;
                }
                let another = p.s.borrow_mut().roll(6000) == 0;
                if another {
                    let mut s = p.s.borrow_mut();
                    match s.roll(8) {
                        0..=3 => chosen = [s.roll(6) as u8, s.roll(4) as u8],
                        // Dry, rain, rain with hail of the game's own, with gusts or without; our snow
                        // in any of them.
                        _ => {
                            (s.hard, s.hail) = [(0.0, 0.0), (0.7, 0.0), (0.7, 0.4)][s.roll(3) as usize];
                            (s.gusts, falls) = (s.roll(3) != 0, s.roll(2) == 0);
                        }
                    }
                    since = now;
                }
                if now >= next {
                    p.look(&mut far, falls, chosen);
                    next = now + far.pause();
                }
                p.go();
                // All is as chosen soon, whatever it was before.
                if now > since + 3000 && now > 1000 {
                    let to = fall(chosen, MOST_ROOM, &RATES);
                    let large = made_larger(&far);
                    if falls {
                        assert_eq!((p.w.now().0, large), (depth(to.size), (hooked && to.size > 1.0).then(|| ours(to.size).0)), "{now}");
                        assert_eq!((p.w.room(), p.w.now().2[2]), (to.room, 1.75 * to.many), "{now}");
                        lived[0] += 1;
                    } else {
                        assert!(large.is_none() && far.larger.gust.is_none() && p.w.float(AT + RVA_GUSTS) < 100.0, "{now} {since} {dice}: {large:?} {:?} {}", far.larger.gust, p.w.float(AT + RVA_GUSTS));
                        lived[1] += 1;
                        if now > since + 9000 {
                            assert_eq!((p.w.now(), p.w.drawn(), p.w.room()), (own.0.clone(), own.1, OWN_ROOM), "{now}");
                            lived[2] += 1;
                        }
                    }
                }
            }
            let seen: Vec<u32> = p.seen.iter().map(Cell::get).collect();
            assert!(lived.iter().all(|n| *n > 5000) && seen[1..].iter().all(|n| *n > 1000) && (seen[0] > 2000) == hooked, "{lived:?} {seen:?}");
            assert!(!far.over && !far.larger.never && far.larger.lost == 0);
        }
    }
}
