//! What there is to see in the sky besides the game's own: an aurora, a total eclipse, a rainbow. The pixel shader of
//! the falling drops draws it ([`super::super::patch::FLAKES`]) on a square that covers the whole picture. This module
//! has the square drawn at any time, also on a clear night, and hands the shader the 64 numbers it goes by ([`Sight`]).
//!
//! The game makes, moves and sorts its drops on the graphics card. That leaves three things for the shaders that draw
//! them: how many are seen, a list of these, and a record for each one. Here the game's own function sets all up for its
//! drops once more ([`draws_square`]), and right before it would draw as many as there are, others are put in the place
//! of the list and the records ([`my_draws_by`]): there is one drop then, and it is the square. No drop is ever made for
//! it, so none can be lost, land or come to lie behind the camera.
//!
//! The square is far ahead of the camera and faces it ([`AHEAD`], [`SIDE`]). Only the direction from the camera to each
//! point of it counts, so nobody sees where it is. Whatever is nearer hides it, as it hides a drop; what is still farther
//! off the shader leaves as it is ([`FAR`]).
//!
//! Its record, the list with its number and the numbers for the shader go to the graphics card in the records that the
//! game sends anew for each frame, in those of kinds as which nothing falls ([`HELD`], [`LISTED`], [`SKY_BLOCKS`]). So
//! each frame has its own, whole.
//!
//! The game draws nothing of it as long as nothing falls. So a record of ours is put into the list of what falls in each
//! frame ([`frame`]), and nothing comes of it. Nothing else goes by that list: not how wet the ground is, no sound, no
//! person.
//!
//! With nothing else in the air only the square is drawn, before glass and water. While rain or snow falls, too, all of
//! that is drawn as ever and the square comes after it.
//!
//! What the shaders know of the square's kind is made by the worker once something is to be shown, and put back after
//! ([`Kinds`]). What is not there as it is known to be is said in the log, and then nothing is shown.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use super::super::builder::fnv1a;
use super::super::patch::{SKY_BLOCKS, SKY_KINDS, SKY_NOW};
use super::drops::{RECORD, Record};
use super::flakes::{DEPTH_COPY, GAME, HERE, KIND_LEN, KINDS, LONGEST, MOST_ALL, Mem, NEAR_COPY, RISE_COPY, RVA_KINDS, RVA_KINDS_COUNT, SNOW, SNOW_NAME, Words};
use super::meteors::Meteors;
use super::showers::{BOX, FRAME_LEN, HARD, LIVES, LONGER, MIDDLE, PART, RVA_AXES, RVA_FRAME, RVA_LIST, RVA_LIST_COUNT};
use super::{BASE, RVA_DROPS, kind_words, rd, rd_all, ticks};

/// The kind of the game's table the square is of, by its place: no weather asks for it, nothing comes of a drop as this one, and no part of the mod
/// takes it. And those in whose records of a frame the record of the square is and the list with its number: the same goes for them.
const KIND: usize = 7;
const HELD: usize = 16;
const LISTED: usize = 12;
const OURS: [usize; 3] = [KIND, HELD, LISTED];
const _: () = {
    assert!(KIND != 0 && SKY_KINDS >> KIND & 1 == 1, "the shader has to know it");
    assert!(HELD != LISTED && KIND != HELD && KIND != LISTED && DROP_LEN <= FRAME_LEN);
};

/// The one of the 64 numbers that says what counts as sky: where the scene is farther off than that (m), or has no end.
const FAR: usize = 15;
/// Of the 64 numbers these are worked out here in each frame: the time (s), the directions to the sun and to the moon,
/// and the aurora's own time, which goes on as fast as [`Sight::fast`] says. Both times begin again after so long; the
/// shader has no jump there. These others are taken as they are: which sky it is, and what counts as sky.
const TIME: usize = 5;
const METEORS: usize = 4;
const SEED: usize = 7;
const RADIANT: usize = 42;
/// The meteors have a time and a sky of their own: they are led from one place of it to another, and nothing else is to jump with them.
const METEORS_TIME: usize = 45;
const METEORS_SEED: usize = 46;
const LARGE_ONES: usize = 47;
const SUN: usize = 8;
const MOON: usize = 12;
const OWN_TIME: usize = 20;
const AS_THEY_ARE: [usize; 2] = [SEED, FAR];
/// The stars that turn about the North Star: how strong they are, and how far the sky has turned (turns). That is any number here and less than one turn for the shader, so it
/// does not go back where one turn ends.
const POLARIS: usize = 60;
const TURNED: usize = 62;
/// The picture has a full moon in the place of the game's own. Where that stands lower than the first of these (a sine), or below the horizon, it is nothing to look at: then the
/// full one stands where the camera looks as it comes, as high as the second one says, and stays there.
const FULL_MOON: usize = 23;
const LOWEST: f32 = 0.12;
const STANDS: f32 = 0.3;
const AGAIN: f64 = 4096.0;
/// All the rest goes to what was asked for in about this long (s), so that nobody sees how often the weather's thread
/// has its turn.
const EASES: f64 = 0.15;

/// The aurora hangs in the world, or it would fall and rise with whoever falls and climbs, as the stars do ([`hangs`]). How strong it is, which way it lies
/// from here (east, north) and how far off; and what is worked out here: how high the camera is over the ground of the aurora's own world, and how far along the band.
const AURORA: usize = 0;
const WAY: usize = 16;
const AWAY: usize = 18;
const OVER: usize = 30;
const ALONG: usize = 31;
/// In its own world its light begins 88 km over the ground, and lengths there are parts of 100 km. A metre here is so much of that along the ground, and so much upwards: that
/// is less, as the higher camera has all of the sky lower as well ([`rises`]).
const OF_A_METRE: f32 = 0.5 / 1000.0;
const OF_A_METRE_UP: f32 = 0.3 / 1000.0;
/// The camera never gets higher there than this, so it stays below the light; and neither nearer to the band nor farther off from it by more than so much.
const HIGHEST: f32 = 0.62;
const NEARER: f32 = 1.2;
/// Along the band the shader counts in lengths of this.
const LENGTH: f32 = 0.75;

/// All that is in the sky by itself stands on a dome over the land, or it would rise and fall with the camera while the land does not. How far that is over the dome's ground,
/// as a part of its radius: the shader looks each direction up as if it began there. Whoever is not high sees land up to some 6 km off (m), from higher up it is farther; and
/// it is never more than the second of these. The game's own sun, moon and stars are without an end away. So the picture says how much of this counts: nothing as long as a
/// sun or a moon of ours takes the place of the game's.
const DOME: usize = 63;
const LAND: f32 = 6000.0;
const MOST_UP: f32 = 0.35;
/// The height is eased as the numbers are. A camera that is so far off from where it was in the last frame (m) did not go there: that is a cut.
const CUT: f32 = 40.0;

/// What is to be seen: the numbers the shader goes by, and how many times as fast as the game the aurora's own time goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Sight {
    pub(crate) numbers: [f32; 64],
    pub(crate) fast: f32,
}

/// What was asked for is good for so long (ms).
const FRESH: u64 = 1500;

/// The square is so far ahead of the camera and so wide (m): it covers all of the picture, however wide that is, and lies behind nearly all there is. Its
/// record says it is as small as a drop (m), and the numbers of its kind have it drawn so many times as large.
const AHEAD: f32 = 5000.0;
const SIDE: f32 = 12.0 * AHEAD;
const DROP: f32 = 0.01;
/// The shaders draw what is up to this far off (m).
const REACHES: f32 = 2.0 * AHEAD;
/// How far off the camera's view of what is near ends (m): the square is within so much of it, and as much smaller. (Land and buildings are seen from far beyond that,
/// and the shader leaves them as they are.)
const RVA_SEES: usize = 0xA02_CF98;
const WITHIN: f32 = 0.9;
/// How long a drop's record is for the shaders, and what they read of it: where it is, the way it goes, how much longer it is there and how long in all
/// (s), how large it is (m, across and along), and its kind, with a number of its own above that.
const DROP_LEN: usize = 0x44;
const GOES: usize = 0x1C;
const STAYS: usize = 0x28;
const LARGE: usize = 0x30;
const WHAT: usize = 0x3C;
const OF_ITS_OWN: u32 = 12345 << 8;
const SINKS: f32 = 0.01;
const THERE: [f32; 2] = [1.0, 1.25];

/// In a record of what falls: how strong the rain is, the kind it comes with, how far its splashes come, how long the
/// record stays (s), and as what it begins: nothing comes of it.
const THIRD: usize = 0x0C;
const COMES_WITH: usize = 0x10;
const REACH: usize = 0x24;
const LEFT: usize = 0x28;
const RECORD_LEN: usize = 0x38;
const BEGINS_AS: [(usize, u32); 7] = [
    (0, KIND as u32),
    (PART, 0),
    (HARD, 0x3F80_0000),
    (THIRD, 0x3F00_0000),
    (COMES_WITH, u32::MAX),
    (REACH, 0xBF80_0000),
    (LEFT, 0x40A0_0000),
];
/// In a frame's record of a kind: which part of a square each of its picture's first 16 frames fills (from and to across, from and to down, of 255).
/// The shaders cut the square to that. For a kind that does not fall by itself the game has 0 there: nothing is left of its squares.
const PARTS: std::ops::Range<usize> = 0x58..0x98;
const WHOLE: u32 = 0xFF00_FF00;

/// A byte for a frame: whether the first pass draws.
const RVA_FIRST: usize = 0x9E6_FE5A;
/// How deep the camera is under water (m), for two frames in turn.
const RVA_DIVES: [usize; 2] = [0x76A_F210, 0x76A_F214];
/// The directions to the sun and to the moon: of the sky as it is drawn, and as the rest of the game has them.
const RVA_SUNS: [usize; 2] = [0x861_7E50, 0x861_7FD0];
const RVA_MOONS: [usize; 2] = [0x861_7F70, 0x861_7FF0];
/// The log has how it goes after so many frames, too.
const SAYS_AT: u32 = 600;

/// The game's function that has a frame's drops made: how long since the last frame (s). And the one that draws them:
/// in which of the passes (the depth, before glass, the light that goes through, after glass).
const RVA_MAKES: usize = 0x33A_1470;
const RVA_DRAWS: usize = 0x33A_2990;
const BEFORE_GLASS: u8 = 1;
/// The one that draws as often as a buffer of the graphics card says; the one that draws so many corners, so many times, from this one on; the one that has
/// shaders read so many bytes from an address, in records so long; and the one that has to follow it. All of them take the list of commands.
const RVA_DRAWS_BY: usize = 0x248_D000;
const RVA_DRAW: usize = 0xB_FA70;
const RVA_BINDS: usize = 0x4D9_DCC0;
const RVA_BOUND: usize = 0x4D9_DCB0;
/// Where the shaders read which drops are seen, and where they read the drops: the place in a list of commands, four times its number and more. There
/// are so many places; and in that list are two bytes for each, 0 where something was put there in this way.
const RVA_PLACES: [usize; 2] = [0x9E6_F104, 0x9E6_F0F4];
const PLACES: usize = 1840;
const PUT: usize = 0x6200;
/// A drop is drawn with so many corners.
const CORNERS: u32 = 6;
/// What tells that the program is the one known ([`fnv1a`] of so many bytes): how far the camera sees; the functions above; that the drops are drawn with them and by those places;
/// what a frame begins with; where the list of what falls is put for a frame; that a frame's records are sent for each pass; and the camera under water.
const CODE: [(usize, usize, u64); 15] = [
    (0x6C_DFC0, 9, 0xFF04_1600_851C_86DB),
    // (Up to where these two look for their thread's own storage: some layers have other code there.)
    (RVA_MAKES, 32, 0x169C_CCDB_1C18_20EC),
    (RVA_DRAWS, 71, 0x25D6_0009_9DD7_BE06),
    // The next four without their first bytes, where a layer that draws in its own way has a jump, and the first two only up to where some count with
    // another instruction.
    (0x248_D010, 127, 0x1D9F_0D84_05AE_06D8),
    (0xB_FA80, 192, 0xDAA9_6D52_F201_27E2),
    (0x4D9_DCF0, 447, 0x2C16_6362_E506_D5DA),
    (0x4440, 129, 0x2BFA_2DE1_5930_BB6C),
    (0x33A_2AAE, 7, 0x324D_F17E_DFF0_02B9),
    (0x33A_2B2B, 7, 0xC9E2_726F_727A_27E5),
    (0x33A_2D2A, 74, 0x16A4_96E3_25EB_EDB5),
    (0x33A_2E96, 21, 0x35BF_AAA6_E21A_1278),
    (0x22_F0C1, 160, 0xD358_51D5_B1AE_1D85),
    (0x22_F9DC, 55, 0x4ADF_5B7D_F67C_B7FB),
    (0x15E_AADE, 128, 0xE59B_803E_0EB6_9DBD),
    (0x540_8670, 32, 0xECB3_1F81_F89A_4666),
];
/// These two are only a few instructions long, and may be nothing but such a jump.
const SHORT: [(usize, usize, u64); 2] = [(RVA_BINDS, 12, 0x8526_52A8_B92F_A198), (RVA_BOUND, 14, 0xC35E_3F36_B24F_28DE)];
const JUMP: u8 = 0xE9;

/// How it is drawn in a frame: not at all; beside other drops; alone.
const NOT: u8 = 0;
const BESIDE: u8 = 1;
const ALONE: u8 = 2;

/// Our record in the list. The game reads it as one of its own.
#[repr(align(8))]
#[allow(dead_code)]
struct Ours([AtomicU32; RECORD_LEN / 4]);

impl Ours {
    const fn new() -> Ours {
        let mut words = [const { AtomicU32::new(0) }; RECORD_LEN / 4];
        let mut i = 0;
        while i < BEGINS_AS.len() {
            words[BEGINS_AS[i].0 / 4] = AtomicU32::new(BEGINS_AS[i].1);
            i += 1;
        }
        Ours(words)
    }
}

/// What the weather's thread, the worker, the game's thread and those that draw tell each other.
struct Told {
    /// The functions are hooked, and the program is the one known.
    known: AtomicBool,
    /// It was ended for good.
    over: AtomicBool,
    /// What is to be seen, and when that was said (ms).
    asked: Mutex<Option<(u64, Sight)>>,
    /// Something is to be seen.
    on: AtomicBool,
    /// The worker has made the kind ready, and where the table and the shaders' copy are it is in.
    ready: AtomicBool,
    world: [AtomicUsize; 2],
    /// How all is drawn in this frame, and our record in the list.
    shows: AtomicU8,
    record: Ours,
    /// The time of what falls (s, the bits): it stands still with the game.
    time: AtomicU64,
    /// Which thread draws the square now (0: none), how often it was drawn, and what was missing for it the last time (0: nothing).
    draws_it: AtomicU32,
    drawn: AtomicU32,
    missing: AtomicU32,
    news: Mutex<Vec<String>>,
    air: Mutex<Air>,
}

impl Told {
    const fn new() -> Told {
        Told {
            known: AtomicBool::new(false),
            over: AtomicBool::new(false),
            asked: Mutex::new(None),
            on: AtomicBool::new(false),
            ready: AtomicBool::new(false),
            world: [const { AtomicUsize::new(0) }; 2],
            shows: AtomicU8::new(NOT),
            record: Ours::new(),
            time: AtomicU64::new(0),
            draws_it: AtomicU32::new(0),
            drawn: AtomicU32::new(0),
            missing: AtomicU32::new(0),
            news: Mutex::new(Vec::new()),
            air: Mutex::new(Air::new()),
        }
    }

    fn show(&self, what: Option<Sight>, now: u64) {
        let can = self.known.load(Ordering::Acquire) && !self.over.load(Ordering::Acquire);
        *self.asked.lock().unwrap_or_else(|e| e.into_inner()) = what.filter(|_| can).map(|s| (now, s));
        if can && what.is_some() {
            self.on.store(true, Ordering::Release);
        }
    }

    /// Whether something is to be seen now.
    fn wants(&self, now: u64) -> bool {
        let asked = self.asked.lock().unwrap_or_else(|e| e.into_inner());
        asked.is_some_and(|(at, _)| now.saturating_sub(at) < FRESH)
    }

    /// From the game's threads, where nothing is to be waited for.
    fn says(&self, what: String) {
        if let Ok(mut news) = self.news.try_lock()
            && news.len() < 16
        {
            news.push(what);
        }
    }

    /// So long (s) after the last a frame's drops were made. Where the menu slows the game it is seen as rain is: as ever where a weather is picked to be seen
    /// ([`crate::slow::Falls`]).
    fn goes_on(&self, passed: f32) {
        if passed > 0.0 && passed < 1.0e4 {
            self.time.store((self.now() + f64::from(passed * crate::slow::falls().times)).to_bits(), Ordering::Release);
        }
    }

    fn now(&self) -> f64 {
        f64::from_bits(self.time.load(Ordering::Acquire))
    }

    /// What is drawn in that pass: the game's own drops, and the square after them.
    fn draws(&self, pass: u8) -> (bool, bool) {
        let how = self.shows.load(Ordering::Acquire);
        (how != ALONE, how != NOT && pass == BEFORE_GLASS)
    }
}

static TOLD: Told = Told::new();

// ------------------------------------------------------------------ for the weather code

/// What there is to see in the sky from now on; None: nothing. It has to be said again at least once a second, and ends
/// by itself else. What fades in or out does so by the numbers.
pub(crate) fn show(what: Option<Sight>) {
    TOLD.show(what.filter(|_| can()), ticks());
}

/// Whether anything can be shown at all: the program is the one known, and it draws drops with our shader.
pub(crate) fn can() -> bool {
    is_known() && !TOLD.over.load(Ordering::Acquire) && super::flakes_are_ours()
}

/// Whether the program is the one known. The shader may still have to come with the next start.
pub(crate) fn is_known() -> bool {
    TOLD.known.load(Ordering::Acquire)
}

// ------------------------------------------------------------------ the hooks

type Makes = unsafe extern "C" fn(f32);
type Draws = unsafe extern "C" fn(u8);
type DrawsBy = unsafe extern "C" fn(usize, usize, u32);
type Draw = unsafe extern "C" fn(usize, u32, u32, u32);
type Binds = unsafe extern "C" fn(usize, u32, usize, usize, usize, u8);
type Bound = unsafe extern "C" fn(usize, u32, usize);
static ORIG_MAKES: AtomicUsize = AtomicUsize::new(0);
static ORIG_DRAWS: AtomicUsize = AtomicUsize::new(0);
static ORIG_DRAWS_BY: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn my_makes(passed: f32) {
    // SAFETY: the original, saved before the hook went on.
    unsafe { std::mem::transmute::<usize, Makes>(ORIG_MAKES.load(Ordering::Acquire))(passed) };
    TOLD.goes_on(passed);
}

unsafe extern "C" fn my_draws(pass: u8) {
    let (drops, square) = TOLD.draws(pass);
    // SAFETY: the original, saved before the hook went on.
    unsafe {
        let orig: Draws = std::mem::transmute(ORIG_DRAWS.load(Ordering::Acquire));
        if drops {
            orig(pass);
        }
        if square {
            draws_square(orig, pass);
        }
    }
}

fn thread() -> u32 {
    // SAFETY: no conditions.
    unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }
}

/// Has the game set all up for its drops, and the square drawn in their place. The passes are recorded side by side by several threads, so nothing they share is written
/// here but what only this pass reads: whether it draws. The mist that is drawn right after has the game's own there again.
///
/// # Safety
/// From the game's own call of that function, `orig`.
unsafe fn draws_square(orig: Draws, pass: u8) {
    // SAFETY: a byte of the title's own; and see above.
    unsafe {
        let first = (BASE.load(Ordering::Acquire) + RVA_FIRST) as *mut u8;
        let was = first.read_volatile();
        first.write_volatile(1);
        TOLD.missing.store(1, Ordering::Relaxed);
        TOLD.draws_it.store(thread(), Ordering::Release);
        orig(pass);
        TOLD.draws_it.store(0, Ordering::Release);
        first.write_volatile(was);
    }
}

/// All is set up for something to be drawn, as often as a buffer says. Where that is for the square it is drawn once, whatever is there, with its own record and list.
unsafe extern "C" fn my_draws_by(commands: usize, by: usize, from: u32) {
    let draws_it = TOLD.draws_it.load(Ordering::Acquire);
    if draws_it == 0 || draws_it != thread() {
        // SAFETY: the original, saved before the hook went on.
        return unsafe { std::mem::transmute::<usize, DrawsBy>(ORIG_DRAWS_BY.load(Ordering::Acquire))(commands, by, from) };
    }
    let base = BASE.load(Ordering::Acquire);
    let places = RVA_PLACES.map(|at| rd::<u16>(base + at).unwrap_or(0));
    let Some(frame) = rd::<usize>(base + RVA_FRAME).filter(|f| *f != 0) else { return TOLD.missing.store(2, Ordering::Relaxed) };
    if places.iter().any(|p| *p == 0 || usize::from(p >> 2) >= PLACES) {
        return TOLD.missing.store(3, Ordering::Relaxed);
    }
    // SAFETY: the game's own functions, called as it calls them for the frame's records; and two bytes of the list of commands for each place.
    unsafe {
        let binds: Binds = std::mem::transmute(base + RVA_BINDS);
        let bound: Bound = std::mem::transmute(base + RVA_BOUND);
        let draw: Draw = std::mem::transmute(base + RVA_DRAW);
        for (place, (at, long)) in places.into_iter().zip([(frame + LISTED * FRAME_LEN, 4), (frame + HELD * FRAME_LEN, DROP_LEN)]) {
            binds(commands, place.into(), at, long, long, 0);
            bound(commands, place.into(), 0);
            ((commands + PUT + usize::from(place >> 2) * 2) as *mut u16).write_volatile(0);
        }
        draw(commands, CORNERS, 1, 0);
    }
    TOLD.missing.store(0, Ordering::Relaxed);
    TOLD.drawn.fetch_add(1, Ordering::Relaxed);
}

/// Where the program has other code than is known. `bytes`: so many of its bytes from a place on, if they can be read.
fn others(bytes: &dyn Fn(usize, usize) -> Option<Vec<u8>>) -> Vec<String> {
    let is_known = |(at, long, sum): &(usize, usize, u64)| bytes(*at, *long).is_some_and(|is| fnv1a(&is) == *sum);
    let jumps = |(at, ..): &(usize, usize, u64)| bytes(*at, 1).is_some_and(|is| is == [JUMP]);
    let short = SHORT.iter().filter(|c| !is_known(c) && !jumps(c));
    CODE.iter().filter(|c| !is_known(c)).chain(short).map(|c| format!("{:#x}", c.0)).collect()
}

/// Once, while the game loads.
pub(super) fn hook(base: usize) {
    let others = others(&|at, long| {
        let mut is = vec![0u8; long];
        rd_all(base + at, &mut is).then_some(is)
    });
    let done = if !super::flakes::has_frames() {
        Err("the frames are not known".to_owned())
    } else if !others.is_empty() {
        Err(format!("other code at {}", others.join(", ")))
    } else {
        // SAFETY: whole functions, known by their code, whose first instructions the jumps replace, be they the game's or already a jump.
        unsafe {
            [(RVA_MAKES, my_makes as *const () as usize, &ORIG_MAKES), (RVA_DRAWS, my_draws as *const () as usize, &ORIG_DRAWS), (RVA_DRAWS_BY, my_draws_by as *const () as usize, &ORIG_DRAWS_BY)]
                .into_iter()
                .try_for_each(|(rva, hook, orig)| crate::loader::create(base + rva, hook).map(|was| orig.store(was, Ordering::Release)))
                .and_then(|()| crate::loader::enable(&[base + RVA_MAKES, base + RVA_DRAWS, base + RVA_DRAWS_BY]))
        }
    };
    TOLD.known.store(done.is_ok(), Ordering::Release);
    match done {
        Ok(()) => tracing::info!("sky: pictures can be shown in it"),
        Err(e) => tracing::warn!("sky: nothing of ours can be shown in it: {e}"),
    }
}

// ------------------------------------------------------------------ the game's thread

/// In each frame, right after the game put its numbers where the thread that draws takes them, and while that one still
/// waits.
pub(super) fn frame(base: usize) {
    if TOLD.on.load(Ordering::Acquire)
        && let Ok(mut air) = TOLD.air.try_lock()
    {
        air.goes_on(base, &TOLD, ticks(), &HERE);
    }
}

/// All there is of it now.
struct Air {
    sight: Option<(u64, Sight)>,
    /// What the shader had last, and the aurora's own time (s).
    numbers: [f32; 64],
    own: f64,
    /// Which meteors are seen now, while there are to be some.
    meteors: Option<Meteors>,
    /// How high the camera is (m), eased.
    height: Option<f32>,
    /// Where the camera was as the aurora came (m), while there is one.
    from: Option<[f32; 2]>,
    /// Where the full moon stands while there is one, if that is not the game's own place (none in it).
    moon: Option<Option<[f32; 3]>>,
    /// The time in the last frame ([`Told::time`]).
    time: f64,
    shown: bool,
    /// For the log: how many frames it was shown for, and in how many of them something else fell, too; and why it was not shown the last time.
    frames: [u32; 2],
    why: &'static str,
}

impl Air {
    const fn new() -> Air {
        Air { sight: None, numbers: [0.0; 64], own: 0.0, meteors: None, height: None, from: None, moon: None, time: 0.0, shown: false, frames: [0; 2], why: "" }
    }

    /// `now`: the time (ms).
    fn goes_on(&mut self, base: usize, told: &Told, now: u64, m: &Mem) {
        if let Ok(asked) = told.asked.try_lock() {
            self.sight = *asked;
        }
        let time = told.now();
        let passed = (time - std::mem::replace(&mut self.time, time)).max(0.0);
        // (In a pause the time stands still, and so does whoever says it.)
        let sight = self.sight.filter(|(at, _)| passed == 0.0 || now.saturating_sub(*at) < FRESH).map(|s| s.1);
        let done = match &sight {
            Some(sight) => self.puts(base, told, sight, passed, m),
            None => Err(""),
        };
        let Err(why) = done else { return };
        if std::mem::replace(&mut self.why, why) != why && !why.is_empty() {
            told.says(format!("nothing is shown now: {why}"));
        }
        told.shows.store(NOT, Ordering::Release);
        if std::mem::take(&mut self.shown) {
            told.says(format!("no longer shown {}", self.said(told)));
        }
        if sight.is_none() {
            told.on.store(false, Ordering::Release);
        }
    }

    /// All there is to do for a frame that has it.
    fn puts(&mut self, base: usize, told: &Told, sight: &Sight, passed: f64, m: &Mem) -> Result<(), &'static str> {
        let table = m.ptr(base + RVA_KINDS).filter(|_| m.word(base + RVA_KINDS_COUNT) == Some(KINDS)).ok_or("there is no table of drops")?;
        let world = told.world.each_ref().map(|w| w.load(Ordering::Acquire));
        if !told.ready.load(Ordering::Acquire) || world != [table, m.ptr(base + RVA_DROPS).unwrap_or(0)] {
            return Err("the kind of drops for it is not ready");
        }
        let frame = m.ptr(base + RVA_FRAME).ok_or("a frame has no numbers for drops")?;
        let many = m.word(base + RVA_LIST_COUNT).filter(|n| *n < MOST_ALL).ok_or("the list of what falls is full")? as usize;
        if RVA_DIVES.iter().any(|at| m.float(base + at).is_none_or(|deep| deep > 0.0)) {
            return Err("the camera is under water");
        }
        let sees = m.float(base + RVA_SEES).filter(|v| v.is_finite() && *v > 100.0).unwrap_or(f32::INFINITY);
        let part = (sees * WITHIN / AHEAD).min(1.0);
        let [eye, middle] = [ahead(base, frame, 0.0, m), ahead(base, frame, AHEAD * part, m)].map(|at| at.ok_or("where the camera is and looks is not known"));
        let (eye, middle) = (eye?, middle?);
        let mut list = [0; MOST_ALL as usize];
        for (i, at) in list[..many].iter_mut().enumerate() {
            *at = m.ptr(base + RVA_LIST + i * 8).ok_or("the list of what falls is not as known")?;
            if m.word(*at).is_some_and(|kind| OURS.iter().chain(&SKY_BLOCKS).any(|k| *k == kind as usize)) {
                return Err("something else falls as one of its kinds");
            }
        }
        // And now all of it goes in.
        self.reckons(base, sight, passed, m);
        self.from = self.from.or(Some([eye[0], eye[1]])).filter(|_| self.numbers[AURORA] > 0.0);
        let height = eased(self.height.filter(|_| self.shown), eye[2], passed);
        self.height = Some(height);
        let mut numbers = hangs(self.numbers, [eye[0], eye[1], height], self.from.unwrap_or([eye[0], eye[1]]));
        numbers[TURNED] = numbers[TURNED].rem_euclid(1.0);
        numbers[DOME] *= rises(height);
        PARTS.step_by(4).for_each(|o| _ = (m.write)(frame + KIND * FRAME_LEN + o, WHOLE));
        square(middle, DROP * part).iter().enumerate().for_each(|(i, v)| _ = (m.write)(frame + HELD * FRAME_LEN + i * 4, *v));
        (m.write)(frame + LISTED * FRAME_LEN, 0);
        send(frame, &numbers, m);
        let ours = &raw const told.record as usize;
        for (i, at) in std::iter::once(ours).chain(list[..many].iter().copied()).enumerate() {
            (m.write)(base + RVA_LIST + i * 8, at as u32);
            (m.write)(base + RVA_LIST + i * 8 + 4, (at as u64 >> 32) as u32);
        }
        (m.write)(base + RVA_LIST_COUNT, many as u32 + 1);
        told.shows.store(if many == 0 { ALONE } else { BESIDE }, Ordering::Release);
        if !std::mem::replace(&mut self.shown, true) {
            (self.why, self.frames) = ("", [0; 2]);
            told.drawn.store(0, Ordering::Relaxed);
            let how = if many == 0 { "alone" } else { "beside other drops" };
            told.says(format!("shown now, {how}, at {:.0} {:.0} {:.0}, {:.0} m ahead; the camera sees {sees:.0} m", middle[0], middle[1], middle[2], AHEAD * part));
        }
        self.frames = [self.frames[0] + 1, self.frames[1] + u32::from(many != 0)];
        if self.frames[0] == SAYS_AT {
            told.says(format!("still shown {}", self.said(told)));
        }
        Ok(())
    }

    /// The numbers for the shader, `passed` s after the last. They go to what was asked for by the clock on the wall, as all else that belongs to it does: by that of a game that the
    /// menu slows some of a picture would still be there as it is taken away.
    fn reckons(&mut self, base: usize, sight: &Sight, passed: f64, m: &Mem) {
        let goes = f64::from(crate::slow::speed() * crate::slow::falls().times);
        let by = if self.shown { (1.0 - (-passed / goes / EASES).exp()) as f32 } else { 1.0 };
        if self.numbers[POLARIS] <= 0.0 {
            // Another sky, which nobody has seen turn yet.
            self.numbers[TURNED] = sight.numbers[TURNED];
        }
        for (i, to) in sight.numbers.iter().enumerate() {
            let to = if to.is_finite() { *to } else { 0.0 };
            let is = &mut self.numbers[i];
            *is = if AS_THEY_ARE.contains(&i) || !self.shown { to } else { *is + (to - *is) * by };
        }
        if !self.shown {
            self.own = f64::from(sight.numbers[OWN_TIME]).clamp(0.0, AGAIN);
        }
        let fast = if sight.fast.is_finite() { f64::from(sight.fast) } else { 0.0 };
        self.own = (self.own + passed * fast).rem_euclid(AGAIN);
        self.numbers[TIME] = self.time.rem_euclid(AGAIN) as f32;
        self.numbers[OWN_TIME] = self.own as f32;
        // The shader's time is led to those meteors that the camera sees.
        if sight.numbers[METEORS] > 0.0 {
            let [x, y, z] = three(base + RVA_AXES[1], m).unwrap_or([0.0, 1.0, 0.0]);
            let ahead = [x, y, z + self.numbers[DOME] * rises(self.height.unwrap_or(0.0))];
            let seed = self.time.to_bits();
            let t = self.meteors.get_or_insert_with(|| Meteors::new(seed)).next(passed.min(0.1) as f32, sight.numbers[METEORS], ahead);
            [(METEORS, t.many), (METEORS_TIME, t.time), (METEORS_SEED, t.seed), (LARGE_ONES, t.large)].into_iter().for_each(|(i, v)| self.numbers[i] = v);
            self.numbers[RADIANT..RADIANT + 3].copy_from_slice(&t.radiant);
        } else if self.meteors.take().is_some() {
            self.numbers[METEORS] = 0.0;
        }
        for (at, from) in [(SUN, RVA_SUNS), (MOON, RVA_MOONS)] {
            if let Some(to) = from.iter().find_map(|rva| three(base + rva, m).filter(|v| (dot(*v, *v) - 1.0).abs() < 0.02)) {
                self.numbers[at..at + 3].copy_from_slice(&to);
            }
        }
        if self.numbers[FULL_MOON] > 0.0 {
            let own = [0, 1, 2].map(|i| self.numbers[MOON + i]);
            let place = *self.moon.get_or_insert_with(|| (own[2] < LOWEST).then(|| before(three(base + RVA_AXES[1], m).unwrap_or([0.0, 1.0, 0.0]))));
            self.numbers[MOON..MOON + 3].copy_from_slice(&place.unwrap_or_else(|| no_lower(own)));
        } else {
            self.moon = None;
        }
    }

    fn said(&self, told: &Told) -> String {
        let (drawn, missing) = (told.drawn.load(Ordering::Relaxed), told.missing.load(Ordering::Relaxed));
        format!("after {} frames ({} beside other drops): drawn {drawn} times, missing the last time: {missing}", self.frames[0], self.frames[1])
    }
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|i| a[i] * b[i]).sum()
}

fn three(at: usize, m: &Mem) -> Option<[f32; 3]> {
    Some([m.float(at)?, m.float(at + 4)?, m.float(at + 8)?]).filter(|v| v.iter().all(|v| v.is_finite()))
}

/// A place in the sky ahead of a camera that looks this way, as high as [`STANDS`].
fn before(ahead: [f32; 3]) -> [f32; 3] {
    let long = ahead[0].hypot(ahead[1]);
    let [x, y] = if long > 0.01 { [ahead[0] / long, ahead[1] / long] } else { [0.0, 1.0] };
    let level = (1.0 - STANDS * STANDS).sqrt();
    [x * level, y * level, STANDS]
}

/// The same way, but no lower than [`LOWEST`].
fn no_lower(to: [f32; 3]) -> [f32; 3] {
    let long = to[0].hypot(to[1]);
    if to[2] >= LOWEST || long < 1.0e-3 {
        return to;
    }
    let level = (1.0 - LOWEST * LOWEST).sqrt() / long;
    [to[0] * level, to[1] * level, LOWEST]
}

/// How high the camera is counted now that was so high in the last frame, `passed` s ago, and is there now (m). While the game stands still a camera may be moved, too.
fn eased(was: Option<f32>, is: f32, passed: f64) -> f32 {
    match was {
        Some(was) if passed > 0.0 && (is - was).abs() < CUT => was + (is - was) * (1.0 - (-passed / EASES).exp()) as f32,
        _ => is,
    }
}

/// How far that is over the ground of the sky's dome, as a part of its radius.
fn rises(height: f32) -> f32 {
    MOST_UP * (1.0 - (-height.max(0.0) / (LAND * MOST_UP)).exp())
}

/// The numbers with the aurora where it hangs in the world. `eye`: where the camera is; `from`: where it was as the aurora came (m).
fn hangs(mut numbers: [f32; 64], eye: [f32; 3], from: [f32; 2]) -> [f32; 64] {
    let [x, y] = [WAY, WAY + 1].map(|i| numbers[i]);
    let [east, north] = [0, 1].map(|i| (eye[i] - from[i]) * OF_A_METRE);
    numbers[OVER] = HIGHEST * (1.0 - (-eye[2].max(0.0) * OF_A_METRE_UP / HIGHEST).exp());
    numbers[ALONG] = (east * y - north * x) / LENGTH;
    numbers[AWAY] -= NEARER * ((east * x + north * y) / NEARER).tanh();
    numbers
}

/// Puts the numbers into a frame's records, with the kind that is to be drawn. (The word after that, 0, says it is not drawn a second time.)
fn send(frame: usize, numbers: &[f32; 64], m: &Mem) {
    for (kind, half) in SKY_BLOCKS.iter().zip(numbers.chunks(32)) {
        let at = frame + kind * FRAME_LEN;
        half.iter().enumerate().for_each(|(i, v)| _ = (m.write)(at + i * 4, v.to_bits()));
        (SKY_NOW..FRAME_LEN).step_by(4).for_each(|o| _ = (m.write)(at + o, 0));
    }
    (m.write)(frame + SKY_BLOCKS[0] * FRAME_LEN + SKY_NOW, KIND as u32);
}

/// Where the middle of the square is: so `far` ahead of the camera (m), to where that looks. The box of our snow's kind begins at the camera.
fn ahead(base: usize, frame: usize, far: f32, m: &Mem) -> Option<[f32; 3]> {
    let to = three(base + RVA_AXES[1], m).filter(|v| (dot(*v, *v) - 1.0).abs() < 0.02)?;
    let at = frame + SNOW * FRAME_LEN;
    let (middle, deep) = (three(at + MIDDLE, m)?, m.float(at + BOX + 4).filter(|d| (1.0..500.0).contains(d))?);
    Some(std::array::from_fn(|i| middle[i] + to[i] * (far - deep * 0.5)))
}

/// The record of the square as that of a drop so large (m).
fn square(middle: [f32; 3], large: f32) -> [u32; DROP_LEN / 4] {
    let mut drop = [0; DROP_LEN / 4];
    let mut put = |at: usize, all: &[f32]| all.iter().enumerate().for_each(|(i, v)| drop[at / 4 + i] = v.to_bits());
    // It goes some way: not at all would leave it without a direction.
    [(0, &middle[..]), (GOES, &[0.0, SINKS, -SINKS]), (STAYS, &THERE), (LARGE, &[large; 2])].into_iter().for_each(|(at, all)| put(at, all));
    drop[WHAT / 4] = KIND as u32 | OF_ITS_OWN;
    drop
}

// ------------------------------------------------------------------ the worker's side

/// In the shaders' copy: which kinds come of a drop (-1: none), how long one is there (from, to), its light, what it does
/// (this: nothing of its own), and how many times as wide and as long it is while the game stands still.
const COMES: [usize; 4] = [0x00, 0x04, 0x08, 0x0C];
const SHORTEST: usize = 0x20;
const LIGHT: [usize; 3] = [0x98, 0x9C, 0xA0];
const DOES: usize = 0xE4;
const DOES_NOTHING: u32 = 8;
/// How much light goes through it, and whether it is drawn into the depth of drops all the same.
const THROUGH: usize = 0xD4;
const DEEP: usize = 0xDC;
const STILL: [usize; 2] = [0x108, 0x10C];
/// In the table: the names of the kinds that come of a drop.
const COME_OF_IT: std::ops::Range<usize> = 0x28..0x38;

/// A drop as the hail's are, of which nothing comes, drawn so many times as large as it is at every distance.
fn carrier(hail: &Record) -> Record {
    let mut to = *hail;
    COMES.iter().for_each(|o| to[o / 4] = u32::MAX);
    (to[DOES / 4], to[DEEP / 4]) = (DOES_NOTHING, 0);
    let ones = LIGHT.into_iter().chain(STILL).chain([LONGER[0], THROUGH]).map(|o| (o, 1.0));
    for (o, v) in [(NEAR_COPY, SIDE / DROP), (RISE_COPY, 0.0), (SHORTEST, THERE[1]), (LONGEST.0, THERE[1]), (DEPTH_COPY, REACHES)].into_iter().chain(ones) {
        to[o / 4] = v.to_bits();
    }
    to
}

/// Makes [`KIND`] into what the square is of, and puts the game's own numbers back.
#[derive(Default)]
struct Kinds {
    /// While it is ours: what the shaders had of it, and what they are to have.
    taken: Option<[Record; 2]>,
    /// Where the table and the shaders' copy are: others with each world.
    world: [usize; 2],
    said: &'static str,
}

/// Puts one record where another `is`, only the words that differ; whether it is there then.
fn put_record(is: &Record, to: &Record, words: Words) -> bool {
    let put: Vec<(usize, u32)> = (0..RECORD / 4).filter(|i| is[*i] != to[*i]).map(|i| (i * 4, to[i])).collect();
    put.is_empty() || words(KIND, &put).is_some_and(|now| now == *to)
}

impl Kinds {
    /// At each look while something is to be shown.
    fn take(&mut self, base: usize, told: &Told, copy: usize, m: &Mem, words: Words) {
        let why = self.make(base, told, copy, m, words).err().unwrap_or_default();
        if !why.is_empty() {
            told.ready.store(false, Ordering::Release);
        }
        if std::mem::replace(&mut self.said, why) != why && !why.is_empty() {
            tracing::warn!("sky: nothing of ours can be shown in it while {why} is not as known");
        }
    }

    fn make(&mut self, base: usize, told: &Told, copy: usize, m: &Mem, words: Words) -> Result<(), &'static str> {
        let table = m.ptr(base + RVA_KINDS).filter(|_| m.word(base + RVA_KINDS_COUNT) == Some(KINDS)).ok_or("the table of drops")?;
        if self.world != [table, copy] {
            // Made anew: all is the game's own there.
            told.ready.store(false, Ordering::Release);
            (self.taken, self.world) = (None, [table, copy]);
        }
        if self.taken.is_none() {
            self.taken = Some(self.choose(table, m, words)?);
        }
        let is = words(KIND, &[]).ok_or("what the shaders have of a kind")?;
        if self.taken.is_some_and(|[_, ours]| !put_record(&is, &ours, words)) {
            return Err("what the shaders have of a kind");
        }
        told.world.iter().zip(self.world).for_each(|(w, at)| w.store(at, Ordering::Release));
        told.ready.store(true, Ordering::Release);
        Ok(())
    }

    /// What the shaders have of the kind, and what they are to have. Those of [`OURS`] have to be there and come of no other drop.
    fn choose(&self, table: usize, m: &Mem, words: Words) -> Result<[Record; 2], &'static str> {
        let entry = |kind: usize| table + kind * KIND_LEN;
        let hail = words(SNOW, &[]).filter(|_| m.word(entry(SNOW)) == Some(SNOW_NAME)).ok_or("the hail")?;
        if [0, 4].map(|o| m.word(entry(SNOW) + LIVES + o)) != [SHORTEST, LONGEST.0].map(|o| Some(hail[o / 4])) {
            return Err("how long hail is there");
        }
        let others = (0..KINDS as usize).filter(|kind| !OURS.contains(kind)).map(entry);
        let comes: Vec<u32> = others.flat_map(|at| COME_OF_IT.step_by(4).map(move |o| at + o)).filter_map(|at| m.word(at)).collect();
        if OURS.iter().any(|kind| m.word(entry(*kind)).is_none_or(|name| name == 0 || comes.contains(&name))) {
            return Err("that nothing falls as one of its kinds");
        }
        Ok([words(KIND, &[]).ok_or("what the shaders have of a kind")?, carrier(&hail)])
    }

    /// The game's own again where ours still are.
    fn back(&mut self, base: usize, told: &Told, copy: usize, m: &Mem, words: Words) {
        told.ready.store(false, Ordering::Release);
        self.said = "";
        let Some([own, ours]) = self.taken.take() else { return };
        if self.world != [m.ptr(base + RVA_KINDS).unwrap_or(0), copy] {
            return; // it is gone, and ours with it
        }
        if words(KIND, &[]).is_none_or(|is| is != ours || put_record(&is, &own, words)) {
            tracing::info!("sky: the shaders have the game's own drops of this kind again");
        } else {
            tracing::warn!("sky: a kind of drops could not be put back");
        }
    }
}

/// The worker's part. To write what the shaders have may hold a thread up for most of a second with some layers, so that is
/// done on one of its own, once for each time and world.
#[derive(Default)]
pub(super) struct Sights {
    kinds: Kinds,
    made: Option<std::thread::JoinHandle<Kinds>>,
    /// What was done last: in which world, and whether it was to be ours.
    done: Option<(usize, bool)>,
}

impl Sights {
    /// At each look.
    pub(super) fn look(&mut self, base: usize) {
        for news in std::mem::take(&mut *TOLD.news.lock().unwrap_or_else(|e| e.into_inner())) {
            tracing::info!("sky: {news}");
        }
        if self.made.as_ref().is_some_and(|made| !made.is_finished()) {
            return;
        }
        if let Some(made) = self.made.take() {
            self.kinds = made.join().unwrap_or_default();
        }
        let wants = TOLD.wants(ticks());
        if !wants && (TOLD.on.load(Ordering::Acquire) || self.done.is_none_or(|d| !d.1)) {
            return; // it is still shown, or nothing of ours is there
        }
        let copy = rd::<usize>(base + RVA_DROPS).unwrap_or(0);
        let does = move |kinds: &mut Kinds| {
            let words: Words = &|kind, put| kind_words(base, kind, put);
            if wants { kinds.take(base, &TOLD, copy, &GAME, words) } else { kinds.back(base, &TOLD, copy, &GAME, words) }
        };
        if self.done.replace((copy, wants)) == Some((copy, wants)) {
            return does(&mut self.kinds);
        }
        let mut kinds = std::mem::take(&mut self.kinds);
        self.made = std::thread::Builder::new().name("dws-sky".into()).spawn(move || (does(&mut kinds), kinds).1).ok();
    }

    /// The worker ends: nothing is shown any more.
    pub(super) fn ends(&mut self, base: usize) {
        TOLD.over.store(true, Ordering::Release);
        TOLD.show(None, 0);
        if let Some(made) = self.made.take() {
            self.kinds = made.join().unwrap_or_default();
        }
        let copy = rd::<usize>(base + RVA_DROPS).unwrap_or(0);
        self.kinds.back(base, &TOLD, copy, &GAME, &|kind, put| kind_words(base, kind, put));
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;

    use super::super::super::patch::SKY_LAYER;
    use super::super::flakes::DEPTH;
    use super::*;

    const AT: usize = 0x1_4000_0000;
    const TABLE: usize = 0x2_0000_0000;
    const FRAME: usize = 0x4_0000_0000;
    const RECORDS: usize = 0x5_0000_0000;
    const COPY: usize = 0x6_0000_0000;
    /// The rain's kind, and one that comes of its drops.
    const RAIN: usize = 5;
    const SPLASH: usize = 18;

    /// The camera: where it is, how far it is turned and looks up (rad), and how high and wide what it sees is (half, for each
    /// metre off).
    #[derive(Clone, Copy, Debug)]
    struct Camera {
        eye: [f32; 3],
        turned: f32,
        up: f32,
        sees: [f32; 2],
    }

    impl Camera {
        const USUAL: Camera = Camera { eye: [100.0, -50.0, 4.7], turned: 0.0, up: -0.08, sees: [0.4663, 0.829] };

        /// Its right, ahead and up.
        fn axes(&self) -> [[f32; 3]; 3] {
            let ((sin, cos), (rise, level)) = (self.turned.sin_cos(), self.up.sin_cos());
            [[cos, -sin, 0.0], [sin * level, cos * level, rise], [-sin * rise, -cos * rise, level]]
        }

        /// Whether a square about that place, turned to the camera by any angle about the way between them, covers all of the picture.
        fn covered(&self, at: [f32; 3], side: f32) -> bool {
            let to: [f32; 3] = std::array::from_fn(|i| at[i] - self.eye[i]);
            let (far, [right, ahead, up]) = (dot(to, to).sqrt(), self.axes());
            let across = to.map(|v| v / far);
            [[-1.0, -1.0], [-1.0, 1.0], [1.0, -1.0], [1.0, 1.0], [0.0, 0.0]].iter().all(|[x, y]| {
                let v: [f32; 3] = std::array::from_fn(|i| ahead[i] + right[i] * self.sees[1] * x + up[i] * self.sees[0] * y);
                let by = far / dot(v, across);
                by > 0.0 && (0..3).map(|i| (v[i] * by - to[i]).powi(2)).sum::<f32>().sqrt() < side * 0.5
            })
        }
    }

    /// The game as far as it is read and written here.
    struct World {
        words: RefCell<HashMap<usize, u32>>,
        copies: RefCell<Vec<Record>>,
        told: &'static Told,
        camera: Cell<Camera>,
        /// What of the game's own falls: which kinds.
        falls: RefCell<Vec<usize>>,
        now: Cell<f64>,
        words_put: Cell<u32>,
        /// How wide the square of the last frame was (m).
        side: Cell<f32>,
    }

    impl World {
        fn new() -> World {
            let w = World {
                words: RefCell::default(),
                copies: RefCell::default(),
                told: Box::leak(Box::new(Told::new())),
                camera: Cell::new(Camera::USUAL),
                falls: RefCell::default(),
                now: Cell::new(50_000.0),
                words_put: Cell::new(0),
                side: Cell::new(0.0),
            };
            w.told.known.store(true, Ordering::Release);
            w.set(AT + RVA_LIST_COUNT, 0);
            RVA_DIVES.iter().for_each(|at| w.put(AT + at, 0.0));
            w.set_ptr(AT + RVA_FRAME, FRAME);
            w.set_ptr(AT + RVA_DROPS, COPY);
            for (rva, v) in RVA_SUNS.into_iter().zip([[0.0, 0.6, -0.8], [0.0, 1.0, 0.0]]).chain(RVA_MOONS.into_iter().zip([[0.8, 0.0, 0.6], [1.0, 0.0, 0.0]])) {
                (0..3).for_each(|i| w.put(AT + rva + i * 4, v[i]));
            }
            w.table();
            w
        }

        /// The table and the shaders' copy, as the game makes them with each world.
        fn table(&self) {
            self.set(AT + RVA_KINDS_COUNT, KINDS);
            self.set_ptr(AT + RVA_KINDS, TABLE);
            *self.copies.borrow_mut() = (0..KINDS as usize).map(|k| std::array::from_fn(|i| (k * 0x1000 + i) as u32)).collect();
            for kind in 0..KINDS as usize {
                let at = TABLE + kind * KIND_LEN;
                self.set(at, if kind == SNOW { SNOW_NAME } else { 0x1000 + kind as u32 });
                COME_OF_IT.step_by(4).for_each(|o| self.set(at + o, 0));
                self.put(at + DEPTH, if kind == SNOW { 27.0 } else { 15.0 });
                [(LIVES, 3.0), (LIVES + 4, 6.0)].iter().for_each(|(o, v)| self.put(at + o, *v));
                let copy = &mut self.copies.borrow_mut()[kind];
                [(SHORTEST, 3.0f32), (LONGEST.0, 6.0)].iter().for_each(|(o, v)| copy[o / 4] = v.to_bits());
            }
            self.set(TABLE + RAIN * KIND_LEN + COME_OF_IT.start + 4, 0x1000 + SPLASH as u32);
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

        /// A word of the game's, or of the record we have in its list.
        fn word(&self, at: usize) -> Option<u32> {
            let ours = &raw const self.told.record as usize;
            match self.words.borrow().get(&at) {
                None if (ours..ours + RECORD_LEN).contains(&at) => Some(self.told.record.0[(at - ours) / 4].load(Ordering::Acquire)),
                is => is.copied(),
            }
        }

        fn float(&self, at: usize) -> f32 {
            f32::from_bits(self.word(at).unwrap_or_else(|| panic!("nothing at {at:#x}")))
        }

        fn ptr(&self, at: usize) -> usize {
            self.word(at).unwrap() as usize | (self.word(at + 4).unwrap() as usize) << 32
        }

        fn run<T>(&self, f: impl FnOnce(&Mem, Words) -> T) -> T {
            let write = |at: usize, v: u32| {
                assert!(self.words.borrow().contains_key(&at), "nothing at {at:#x}");
                self.set(at, v);
                true
            };
            f(&Mem { read: &|at| self.word(at), write: &write, byte: &|_, _| unreachable!() }, &|kind, put| {
                assert!(put.is_empty() || kind == KIND, "{kind}");
                self.words_put.set(self.words_put.get() + put.len() as u32);
                let copy = &mut self.copies.borrow_mut()[kind];
                put.iter().for_each(|(at, v)| copy[at / 4] = *v);
                Some(*copy)
            })
        }

        /// The worker's look, and what the weather wants to be seen.
        fn take(&self, k: &mut Kinds) {
            self.run(|m, words| k.take(AT, self.told, self.ptr(AT + RVA_DROPS), m, words));
        }

        fn back(&self, k: &mut Kinds) {
            self.run(|m, words| k.back(AT, self.told, self.ptr(AT + RVA_DROPS), m, words));
        }

        fn show(&self, what: Option<Sight>) {
            self.told.show(what, self.now.get() as u64);
        }

        /// The game's numbers for a frame, as the thread that draws gets them.
        fn numbers(&self) {
            let falls = self.falls.borrow();
            self.set(AT + RVA_LIST_COUNT, falls.len() as u32);
            for (i, kind) in falls.iter().enumerate() {
                let at = RECORDS + i * 0x40;
                (0..RECORD_LEN).step_by(4).for_each(|o| self.set(at + o, 0));
                self.set(at, *kind as u32);
                self.set_ptr(AT + RVA_LIST + i * 8, at);
            }
            // The place after the last is there, too.
            if falls.len() < MOST_ALL as usize {
                self.set_ptr(AT + RVA_LIST + falls.len() * 8, 0);
            }
            let camera = self.camera.get();
            let axes = camera.axes();
            RVA_AXES.iter().zip(axes).for_each(|(at, axis)| (0..3).for_each(|i| self.put(AT + at + i * 4, axis[i])));
            for kind in 0..KINDS as usize {
                let (at, deep) = (FRAME + kind * FRAME_LEN, self.float(TABLE + kind * KIND_LEN + DEPTH));
                (0..FRAME_LEN).step_by(4).for_each(|o| self.set(at + o, 0));
                (0..3).for_each(|i| self.put(at + MIDDLE + i * 4, camera.eye[i] + axes[1][i] * deep * 0.5));
                [camera.sees[1], 0.5, camera.sees[0]].iter().enumerate().for_each(|(i, v)| self.put(at + BOX + i * 4, deep * v * 2.0));
            }
        }

        /// A whole frame, so long after the last (s): where the square is, if it is drawn.
        fn frame(&self, passed: f32) -> Option<[f32; 3]> {
            self.now.set(self.now.get() + f64::from(passed.max(1.0 / 60.0)) * 1000.0);
            self.told.goes_on(passed);
            self.numbers();
            if self.told.on.load(Ordering::Acquire) {
                self.run(|m, _| self.told.air.lock().unwrap().goes_on(AT, self.told, self.now.get() as u64, m));
            }
            let (falls, how) = (self.falls.borrow(), self.told.shows.load(Ordering::Acquire));
            let list: Vec<usize> = (0..self.word(AT + RVA_LIST_COUNT).unwrap() as usize).map(|i| self.ptr(AT + RVA_LIST + i * 8)).collect();
            let theirs: Vec<usize> = (0..falls.len()).map(|i| RECORDS + i * 0x40).collect();
            let passes = [0, 1, 2, 3].map(|pass| self.told.draws(pass));
            if how == NOT {
                assert!(list == theirs && passes == [(true, false); 4]);
                return None;
            }
            // Ours comes first, and nothing comes of it. Theirs are there as ever, and so is what is drawn of them.
            assert!(list.len() == theirs.len() + 1 && list[1..] == theirs);
            let record = |o: usize| self.word(list[0] + o).unwrap();
            assert!(record(0) == KIND as u32 && record(PART) == 0 && f32::from_bits(record(HARD)) == 1.0 && f32::from_bits(record(REACH)) == -1.0);
            assert_eq!((how == ALONE, passes), (theirs.is_empty(), [0, 1, 2, 3].map(|pass| (!theirs.is_empty(), pass == 1))));
            // The square: one drop, the first of the list, of the kind that is to be drawn, there for some time, whole.
            let drop = |o: usize| self.word(FRAME + HELD * FRAME_LEN + o).unwrap();
            assert!(self.word(FRAME + LISTED * FRAME_LEN) == Some(0) && drop(WHAT) & 0xFF == self.word(FRAME + SKY_BLOCKS[0] * FRAME_LEN + SKY_NOW).unwrap());
            assert!(f32::from_bits(drop(STAYS)) > 0.0 && f32::from_bits(drop(STAYS)) < f32::from_bits(drop(STAYS + 4)));
            assert!(PARTS.step_by(4).all(|o| self.word(FRAME + (drop(WHAT) & 0xFF) as usize * FRAME_LEN + o) == Some(WHOLE)));
            let times = f32::from_bits(self.copies.borrow()[KIND][NEAR_COPY / 4]);
            assert!(drop(LARGE) == drop(LARGE + 4));
            self.side.set(f32::from_bits(drop(LARGE)) * times);
            Some([0, 4, 8].map(|o| f32::from_bits(drop(o))))
        }

        fn is_covered(&self, seen: Option<[f32; 3]>) -> bool {
            seen.is_some_and(|at| self.camera.get().covered(at, self.side.get()))
        }

        /// One of the 64 numbers as the shader has it.
        fn number(&self, i: usize) -> f32 {
            self.float(FRAME + SKY_BLOCKS[i / 32] * FRAME_LEN + i % 32 * 4)
        }

        /// All of the game's own there is.
        fn own(&self) -> (Vec<(usize, u32)>, Vec<Record>) {
            let mut all: Vec<(usize, u32)> = self.words.borrow().iter().map(|(at, v)| (*at, *v)).collect();
            all.sort_unstable();
            (all, self.copies.borrow().clone())
        }

        fn turn(&self, by: impl FnOnce(&mut Camera)) {
            let mut c = self.camera.get();
            by(&mut c);
            self.camera.set(c);
        }
    }

    /// With all of the numbers, but no meteors: those have the time their way.
    fn sight() -> Sight {
        Sight { numbers: std::array::from_fn(|i| if i == METEORS { 0.0 } else { 0.25 + i as f32 }), fast: 4.0 }
    }

    /// A world in which it is ready and asked for.
    fn ready() -> (World, Kinds) {
        let (w, mut k) = (World::new(), Kinds::default());
        w.take(&mut k);
        assert!(w.told.ready.load(Ordering::Acquire));
        w.show(Some(sight()));
        (w, k)
    }

    /// Wherever the camera is and looks, and however much it sees, the square covers all of the picture in each frame, also right after a cut.
    #[test]
    fn it_covers_the_picture_in_every_frame() {
        let (w, _k) = ready();
        for sees in [[0.4663, 0.829], [0.5774, 1.0264], [0.4663, 1.6581], [0.7, 1.2444], [0.2, 0.36]] {
            for up in (-15..=15).map(|i| i as f32 * 0.1) {
                for (i, turned) in [0.0f32, 1.0, 2.5, -2.0].into_iter().enumerate() {
                    w.turn(|c| *c = Camera { eye: [i as f32 * 1800.0 - 2000.0, up * 900.0, 30.0 + up.abs() * 700.0], turned, up, sees });
                    w.show(Some(sight()));
                    let seen = w.frame(1.0 / 60.0);
                    assert!(w.is_covered(seen), "{seen:?} of {:?}", w.camera.get());
                    let to: [f32; 3] = std::array::from_fn(|i| seen.unwrap()[i] - w.camera.get().eye[i]);
                    assert!((dot(to, w.camera.get().axes()[1]) - AHEAD).abs() < 0.05 && (dot(to, to).sqrt() - AHEAD).abs() < 0.05, "{to:?}");
                }
            }
        }
    }

    /// A camera that does not see that far has it nearer, and as much smaller. One that says nothing of use changes nothing.
    #[test]
    fn it_is_within_what_the_camera_sees() {
        let ((w, _k), mut with) = (ready(), sight());
        with.numbers[FAR] = 30_000.0;
        for (sees, far) in [(3000.0f32, 2700.0f32), (800.0, 720.0), (20_000.0, AHEAD), (f32::INFINITY, AHEAD), (0.0, AHEAD), (f32::NAN, AHEAD)] {
            w.put(AT + RVA_SEES, sees);
            w.show(Some(with));
            let seen = w.frame(1.0 / 60.0);
            let to: [f32; 3] = std::array::from_fn(|i| seen.unwrap()[i] - w.camera.get().eye[i]);
            assert!(w.is_covered(seen) && (dot(to, to).sqrt() - far).abs() < 0.05 && (w.side.get() / far - SIDE / AHEAD).abs() < 0.001, "{sees}: {to:?}");
            assert!(w.number(FAR) == with.numbers[FAR], "{sees}: {}", w.number(FAR));
        }
    }

    /// Rain and snow come as ever beside it, from one frame to the next, and with the last of theirs gone it is alone again.
    #[test]
    fn rain_and_snow_fall_beside_it_as_ever() {
        let (w, _k) = ready();
        for falls in [vec![], vec![RAIN, SPLASH], vec![SNOW], vec![], vec![RAIN; MOST_ALL as usize - 1], vec![]] {
            w.falls.replace(falls);
            for _ in 0..30 {
                w.show(Some(sight()));
                assert!(w.is_covered(w.frame(1.0 / 60.0)));
            }
        }
        assert_eq!(w.told.air.lock().unwrap().frames, [180, 90]);
    }

    /// While the game stands still nobody says any more what is to be seen, and it stays all the same, wherever the camera goes. Once the game goes on and still nobody says
    /// it, it ends.
    #[test]
    fn a_pause_does_not_take_it_away() {
        let (w, _k) = ready();
        (0..90).for_each(|_| _ = (w.show(Some(sight())), w.frame(1.0 / 60.0)));
        let time = w.told.now();
        for i in 0..600 {
            w.turn(|c| (c.turned, c.eye[0]) = (c.turned + 0.03, c.eye[0] + if i % 200 == 100 { 900.0 } else { 0.0 }));
            assert!(w.is_covered(w.frame(0.0)), "{i}");
        }
        assert_eq!(w.told.now(), time);
        (0..200).for_each(|_| _ = w.frame(1.0 / 60.0));
        assert!(w.frame(1.0 / 60.0).is_none() && !w.told.on.load(Ordering::Acquire));
    }

    /// With nothing to be shown not a word is written, before and after it was.
    #[test]
    fn nothing_is_touched_while_nothing_is_shown() {
        let ((w, mut k), plain) = (ready(), World::new());
        (0..100).for_each(|_| _ = (w.show(Some(sight())), w.frame(1.0 / 60.0), plain.frame(1.0 / 60.0)));
        assert!(w.own().0 != plain.own().0 && w.own().1 != plain.own().1);
        w.show(None);
        [&w, &plain].iter().for_each(|w| _ = w.frame(1.0 / 60.0));
        assert!(!w.told.on.load(Ordering::Acquire) && w.told.shows.load(Ordering::Acquire) == NOT);
        w.back(&mut k);
        for falls in [vec![], vec![RAIN], vec![]] {
            [&w, &plain].iter().for_each(|w| _ = w.falls.replace(falls.clone()));
            for _ in 0..30 {
                assert!((w.frame(1.0 / 60.0), plain.frame(1.0 / 60.0)) == (None, None) && w.own() == plain.own());
            }
        }
        // And again, on another evening.
        w.take(&mut k);
        for _ in 0..90 {
            w.show(Some(sight()));
            assert!(w.is_covered(w.frame(1.0 / 60.0)));
        }
        // Nobody says it any more.
        w.now.set(w.now.get() + FRESH as f64);
        assert!(w.frame(1.0 / 60.0).is_none() && !w.told.on.load(Ordering::Acquire));
    }

    /// Where it cannot be, all is as the game has it, and the log has the reason once.
    #[test]
    fn it_is_left_out_where_it_cannot_be() {
        type Does = fn(&World);
        let cases: [(&str, Does, Does); 5] = [
            ("under water", |w| w.put(AT + RVA_DIVES[1], 2.0), |w| w.put(AT + RVA_DIVES[1], 0.0)),
            ("full", |w| _ = w.falls.replace(vec![SNOW; 32]), |w| w.falls.borrow_mut().clear()),
            ("something else", |w| w.falls.borrow_mut().push(HELD), |w| w.falls.borrow_mut().clear()),
            ("not ready", |w| w.set_ptr(AT + RVA_DROPS, COPY + 0x100), |w| w.set_ptr(AT + RVA_DROPS, COPY)),
            ("where the camera", |w| w.turn(|c| c.turned = f32::NAN), |w| w.turn(|c| c.turned = 1.0)),
        ];
        for (why, breaks, mends) in cases {
            let (w, _k) = ready();
            (0..30).for_each(|_| assert!(w.is_covered(w.frame(1.0 / 60.0))));
            w.told.news.lock().unwrap().clear();
            breaks(&w);
            for _ in 0..30 {
                w.show(Some(sight()));
                assert!(w.frame(1.0 / 60.0).is_none(), "{why}");
            }
            let news = std::mem::take(&mut *w.told.news.lock().unwrap());
            assert!(news.len() == 2 && news[0].contains(why) && news[1].starts_with("no longer shown"), "{news:?}");
            mends(&w);
            (0..30).for_each(|_| assert!(w.is_covered(w.frame(1.0 / 60.0)), "{why}"));
        }
    }

    /// The numbers: as they were asked for, eased where they change, with the times and the directions of the frame.
    #[test]
    fn the_shader_gets_the_numbers() {
        let (w, _k) = ready();
        w.frame(1.0 / 60.0);
        let own = [METEORS, TIME, OWN_TIME, SUN, SUN + 1, SUN + 2, MOON, MOON + 1, MOON + 2, OVER, ALONG, TURNED, DOME];
        assert!((0..64).filter(|i| !own.contains(i)).all(|i| w.number(i) == 0.25 + i as f32), "at once at the first");
        assert_eq!([8, 9, 10, 12, 13, 14].map(|i| w.number(i)), [0.0, 0.6, -0.8, 0.8, 0.0, 0.6]);
        let mut other = sight();
        other.numbers = std::array::from_fn(|i| if i == METEORS { 0.0 } else { other.numbers[i] + 1.0 });
        other.numbers[33] = f32::NAN;
        w.show(Some(other));
        let (from, aurora) = (w.number(TIME), w.number(OWN_TIME));
        w.frame(1.0 / 60.0);
        assert!([0, 6, 11, 21, 40, 61].iter().all(|i| (0.05..0.15).contains(&(w.number(*i) - 0.25 - *i as f32))) && AS_THEY_ARE.iter().all(|i| w.number(*i) == 1.25 + *i as f32));
        (0..119).for_each(|_| _ = (w.show(Some(other)), w.frame(1.0 / 60.0)));
        assert!((w.number(TIME) - from - 2.0).abs() < 0.01 && (w.number(OWN_TIME) - aurora - 8.0).abs() < 0.04, "{} {}", w.number(TIME) - from, w.number(OWN_TIME) - aurora);
        assert!((0..64).filter(|i| !own.contains(i) && *i != 33).all(|i| (w.number(i) - 1.25 - i as f32).abs() < 0.01) && w.number(33).abs() < 0.1);
        // Both times begin again without end, and a sky that is not worked out yet has the game's other direction.
        w.told.time.store(4095.99f64.to_bits(), Ordering::Release);
        (0..2).for_each(|i| w.put(AT + RVA_SUNS[0] + 4 + i * 4, 0.0));
        w.frame(1.0 / 60.0);
        w.frame(1.0 / 60.0);
        assert!(w.number(TIME) < 0.1 && (0.0..AGAIN as f32).contains(&w.number(OWN_TIME)) && w.number(SUN + 1) == 1.0);
        // The rest of both records is empty: nothing else is said there, and it is not to be left out of any pass.
        let rest = |o: &usize| *o != SKY_NOW;
        assert!((SKY_NOW..FRAME_LEN).step_by(4).filter(rest).all(|o| w.word(FRAME + SKY_BLOCKS[0] * FRAME_LEN + o) == Some(0)));
        assert!((SKY_NOW..FRAME_LEN).step_by(4).all(|o| w.word(FRAME + SKY_BLOCKS[1] * FRAME_LEN + o) == Some(0)));
    }

    /// However much the menu slows the game, what is asked for is seen as soon as ever: a picture that goes within two seconds is gone by then. Its own times go on as fast as rain
    /// falls: as ever where a weather is picked to be seen, else as slowly as the game.
    #[test]
    fn a_slowed_game_does_not_hold_it_up() {
        const STEP: f32 = 1.0 / 60.0;
        for (goes, rain) in [(None, 1.0f32), (Some(0.1f32), 1.0), (Some(0.1), 0.1), (Some(0.5), 0.75)] {
            crate::slow::pretend(goes, rain);
            let ((w, _k), mut with) = (ready(), sight());
            let frame = |with: Sight| {
                w.show(Some(with));
                assert!(w.is_covered(w.frame(goes.unwrap_or(1.0) * STEP)));
            };
            (0..60).for_each(|_| frame(with));
            let times = [TIME, OWN_TIME].map(|i| w.number(i));
            let (from, all) = (with.numbers, 120);
            for i in 1..=all {
                with.numbers = from.map(|v| v * (all - i) as f32 / all as f32);
                frame(with);
                // It comes after by hardly more than a tenth of the way.
                assert!((w.number(6) - with.numbers[6]).abs() < from[6] * 0.11, "{goes:?} {rain}, {i}: {} for {}", w.number(6), with.numbers[6]);
            }
            let by = [TIME, OWN_TIME].iter().zip(times).map(|(i, was)| w.number(*i) - was).collect::<Vec<f32>>();
            assert!((by[0] - 2.0 * rain).abs() < 0.02 && (by[1] - 8.0 * rain).abs() < 0.08, "{goes:?} {rain}: {by:?}");
        }
        crate::slow::pretend(None, 1.0);
    }

    /// The sky about the North Star turns on and on, and the shader has less than a turn of it: where one turn ends the next begins, and nothing goes back in between. Stars that
    /// come out anew have a sky that did not turn yet.
    #[test]
    fn the_sky_turns_without_an_end() {
        let (w, _k) = ready();
        let mut with = sight();
        with.numbers[POLARIS] = 0.5;
        let mut last = None;
        for i in 0..1200 {
            with.numbers[TURNED] = i as f32 * 0.004;
            w.show(Some(with));
            w.frame(1.0 / 60.0);
            let is = w.number(TURNED);
            let by = last.map_or(0.0, |last: f32| (is - last).rem_euclid(1.0));
            assert!((0.0..1.0).contains(&is) && by < 0.0045 && (i < 60 || by > 0.0035), "{i}: {last:?} {is}");
            last = Some(is);
        }
        with.numbers[POLARIS] = 0.0;
        (0..600).for_each(|_| _ = (w.show(Some(with)), w.frame(1.0 / 60.0)));
        w.told.air.lock().unwrap().numbers[POLARIS] = 0.0;
        (with.numbers[POLARIS], with.numbers[TURNED]) = (0.1, 0.0);
        (0..3).for_each(|_| _ = (w.show(Some(with)), w.frame(1.0 / 60.0)));
        assert_eq!(w.number(TURNED), 0.0);
    }

    /// The aurora hangs in the world: from higher up it is less high, whoever goes to it comes nearer, but never below it, and the band stays behind whoever goes along
    /// it. Another one begins where the camera is then.
    #[test]
    fn the_aurora_hangs_in_the_world() {
        let (w, _k) = ready();
        let mut with = sight();
        (with.numbers[WAY], with.numbers[WAY + 1], with.numbers[AWAY]) = (0.0, 1.0, 4.0);
        let at = |eye: [f32; 3]| {
            w.turn(|c| c.eye = eye);
            w.show(Some(with));
            assert!(w.is_covered(w.frame(1.0 / 60.0)), "{eye:?}");
            [OVER, ALONG, AWAY].map(|i| w.number(i))
        };
        let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.005);
        let start = [1500.0, -700.0];
        assert_eq!(at([start[0], start[1], -3.0]), [0.0, 0.0, 4.0]);
        // Higher and higher.
        let up: Vec<f32> = (0..40).map(|i| at([start[0], start[1], i as f32 * 100.0])[0]).collect();
        assert!(up.windows(2).all(|w| w[1] > w[0]) && up[39] < HIGHEST && (0.027..0.031).contains(&up[1]) && (0.22..0.25).contains(&up[10]), "{up:?}");
        // To the north, where it lies, and on for ever; to the south; and to the east along it.
        assert!(near(at([start[0], start[1] + 400.0, 0.0]), [0.0, 0.0, 3.802]) && (at([start[0], start[1] + 90_000.0, 0.0])[2] - 2.8).abs() < 0.001);
        assert!(near(at([start[0], start[1] - 400.0, 0.0]), [0.0, 0.0, 4.198]) && near(at([start[0] + 600.0, start[1], 0.0]), [0.0, 0.4, 4.0]));
        // The camera cannot be seen to have gone while there is none.
        with.numbers[AURORA] = 0.0;
        w.show(None);
        w.frame(1.0 / 60.0);
        w.show(Some(with));
        w.turn(|c| c.eye = [4000.0, 9000.0, 0.0]);
        w.frame(1.0 / 60.0);
        assert_eq!([OVER, ALONG, AWAY].map(|i| w.number(i)), [0.0, 0.0, 4.0]);
        with.numbers[AURORA] = 0.2;
        w.show(Some(with));
        w.frame(1.0 / 60.0);
        w.turn(|c| c.eye = [4000.0, 9400.0, 0.0]);
        w.show(Some(with));
        w.frame(1.0 / 60.0);
        assert!((w.number(AWAY) - 3.802).abs() < 0.005, "{}", w.number(AWAY));
    }

    /// From higher up the pictures lie lower, as what is far off on the land does. In a fall nothing of that jumps, and an aurora goes up beside lights some 5 km off; at a cut it
    /// is at once where it belongs. The picture says how much of that counts.
    #[test]
    fn the_sky_keeps_to_the_land() {
        let (w, _k) = ready();
        let mut with = sight();
        (with.numbers[WAY], with.numbers[WAY + 1], with.numbers[AWAY], with.numbers[DOME]) = (0.0, 1.0, 4.0, 1.0);
        let mut frame = |z: f32, much: f32| {
            with.numbers[DOME] = much;
            w.turn(|c| c.eye[2] = z);
            w.show(Some(with));
            w.frame(1.0 / 60.0);
            [DOME, OVER, AWAY].map(|i| w.number(i))
        };
        // How high the lower edge of the light is over the eye's level (degrees), by the way the shader looks it up.
        let edge = |[dome, over, away]: [f32; 3]| {
            let up = ((0.88 - over) / away - away / (2.0 * 63.71)).atan();
            let (s, c) = up.sin_cos();
            let far = s * dome + (1.0 - (c * dome).powi(2)).sqrt();
            (s * far - dome).atan2(c * far).to_degrees()
        };
        assert_eq!(frame(-5.0, 1.0)[0], 0.0);
        let heights = [50.0f32, 500.0, 2000.0, 4000.0, 1.0e5].map(|z| frame(z, 1.0)[0]);
        assert!(heights.windows(2).all(|h| h[1] > h[0]) && (0.007..0.009).contains(&heights[0]) && (0.06..0.08).contains(&heights[1]) && heights[4] <= MOST_UP, "{heights:?}");
        // Over the land in any case: that ends some 12 km off.
        for z in [50.0f32, 500.0, 2000.0] {
            let is = edge(frame(z, 1.0));
            assert!(is > -(z / 12_000.0).atan().to_degrees() + 1.5, "{z}: {is}");
        }
        // 400 m in 4 s.
        let mut last = frame(450.0, 1.0);
        let from = edge(last);
        for i in 1..=240 {
            let is = frame(450.0 - 400.0 * i as f32 / 240.0, 1.0);
            assert!((edge(is) - edge(last)).abs() < 0.035 && is[0] <= last[0], "{i}: {last:?} {is:?}");
            last = is;
        }
        (0..60).for_each(|_| last = frame(50.0, 1.0));
        let lights = |z: f32| (z / 5000.0).atan().to_degrees();
        assert!((edge(last) - from - (lights(450.0) - lights(50.0))).abs() < 1.2, "{} {}", edge(last) - from, lights(450.0) - lights(50.0));
        // Half of it counts, and then nothing.
        (0..120).for_each(|_| last = frame(50.0, 0.5));
        assert!((last[0] - heights[0] * 0.5).abs() < 1.0e-4);
        (0..240).for_each(|_| last = frame(50.0, 0.0));
        assert!(last[0].abs() < 1.0e-6);
    }

    /// The full moon stands where the game's own is and goes with it, but never sinks out of sight. Where that is not up, it stands where the camera looks as it comes, and stays
    /// there wherever the camera looks later.
    #[test]
    fn the_full_moon_is_there_to_be_seen() {
        let (w, _k) = ready();
        let mut with = sight();
        let mut at = |strength: f32, own: [f32; 3], turned: f32| {
            (0..3).for_each(|i| w.put(AT + RVA_MOONS[0] + i * 4, own[i]));
            w.turn(|c| c.turned = turned);
            with.numbers[FULL_MOON] = strength;
            (0..60).for_each(|_| _ = (w.show(Some(with)), w.frame(1.0 / 60.0)));
            w.told.air.lock().unwrap().numbers[FULL_MOON] = strength;
            _ = (w.show(Some(with)), w.frame(1.0 / 60.0));
            [0, 1, 2].map(|i| w.number(MOON + i))
        };
        let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1.0e-3);
        let (high, low, down) = ([0.8, 0.0, 0.6], [0.6, -0.796, 0.08], [0.6, 0.0, -0.8]);
        assert_eq!(at(0.0, down, 0.0), down);
        assert_eq!(at(0.0, high, 0.0), high);
        assert_eq!(at(0.4, high, 1.0), high);
        let is = at(0.4, low, 1.0);
        assert!(is[2] == LOWEST && near([is[0] / 0.6, is[1] / -0.796, 1.0], [is[0] / 0.6, is[0] / 0.6, 1.0]) && (dot(is, is) - 1.0).abs() < 1.0e-5, "{is:?}");
        assert!(at(0.4, down, 2.0)[0] > 0.9);
        // Another one, with the game's own below the horizon.
        at(0.0, down, 0.0);
        let level = (1.0f32 - STANDS * STANDS).sqrt();
        let there = [1.0f32.sin() * level, 1.0f32.cos() * level, STANDS];
        assert!(near(at(0.4, down, 1.0), there));
        assert!(near(at(0.4, down, 2.5), there) && near(at(0.4, high, 0.3), there));
        assert!(near(before([0.0, 0.0, 1.0]), [0.0, level, STANDS]));
    }

    /// Meteors have a time, a sky's number and a radiant their own way, and leave no trace of that once there are to be none.
    #[test]
    fn meteors_lead_the_time() {
        let (w, _k) = ready();
        let mut with = sight();
        with.numbers[METEORS] = 1.0;
        w.show(Some(with));
        w.frame(1.0 / 60.0);
        let (mut some, mut slots, mut time) = (0, std::collections::BTreeSet::new(), w.number(TIME));
        for _ in 0..3600 {
            w.show(Some(with));
            w.frame(1.0 / 60.0);
            some += u32::from(w.number(METEORS) > 0.0);
            slots.insert((w.number(METEORS_TIME) / 12.012) as u32);
            assert!(w.number(METEORS_TIME) < 97.0 && w.number(RADIANT + 2) > 0.3 && w.number(LARGE_ONES).abs() == 30.0);
            assert!((w.number(TIME) - time).rem_euclid(AGAIN as f32) < 0.02 && w.number(SEED) == 7.25, "nothing else goes by that");
            time = w.number(TIME);
        }
        assert!(some > 1200 && slots.len() > 4, "{some} {slots:?}");
        w.show(Some(sight()));
        w.frame(1.0 / 60.0);
        assert_eq!(w.number(METEORS), 0.0);
        (0..120).for_each(|_| _ = (w.show(Some(sight())), w.frame(1.0 / 60.0)));
        assert!((w.number(SEED) - 7.25).abs() < 0.01 && (w.number(RADIANT) - 42.25).abs() < 0.01);
    }

    /// The worker makes the kind into what the square is of, and puts back every word.
    #[test]
    fn the_kind_is_taken_and_put_back() {
        let (w, mut k) = (World::new(), Kinds::default());
        let own = w.own();
        w.take(&mut k);
        let ours = w.copies.borrow().clone();
        let float = |o: usize| f32::from_bits(ours[KIND][o / 4]);
        assert!((float(NEAR_COPY) * DROP - SIDE).abs() < 0.1 && float(RISE_COPY) == 0.0 && float(DEPTH_COPY) > AHEAD * 1.5);
        assert!(COMES.iter().all(|o| ours[KIND][o / 4] == u32::MAX) && ours[KIND][DOES / 4] == DOES_NOTHING && ours[KIND][DEEP / 4] == 0);
        assert!((0..KINDS as usize).filter(|kind| *kind != KIND).all(|kind| ours[kind] == own.1[kind]) && w.own().0 == own.0);
        // Another look changes nothing, and what somebody else wrote is ours again.
        let puts = w.words_put.get();
        w.take(&mut k);
        assert_eq!(w.words_put.get(), puts);
        w.copies.borrow_mut()[KIND][NEAR_COPY / 4] = 0;
        w.take(&mut k);
        assert!(*w.copies.borrow() == ours && w.words_put.get() == puts + 1);
        w.back(&mut k);
        assert!(w.own() == own && !w.told.ready.load(Ordering::Acquire));
        // A world made anew has the game's own, and nothing of the old one is put there.
        w.take(&mut k);
        w.table();
        w.set_ptr(AT + RVA_DROPS, COPY + 0x200);
        w.back(&mut k);
        w.set_ptr(AT + RVA_DROPS, COPY);
        assert!(w.own() == own);
        w.take(&mut k);
        w.table();
        w.set_ptr(AT + RVA_DROPS, COPY + 0x200);
        w.take(&mut k);
        assert!(*w.copies.borrow() == ours && w.told.world[1].load(Ordering::Acquire) == COPY + 0x200);
    }

    /// Where one of its kinds comes of another drop or is not there, or the hail is not as known, there is nothing.
    #[test]
    fn a_kind_that_is_needed_is_left_alone() {
        let cases: [fn(&World); 4] = [
            |w| w.set(TABLE + RAIN * KIND_LEN + COME_OF_IT.start, 0x1000 + LISTED as u32),
            |w| w.set(TABLE + KIND * KIND_LEN, 0),
            |w| w.set(TABLE + SNOW * KIND_LEN, 1),
            |w| w.copies.borrow_mut()[SNOW][SHORTEST / 4] = 0,
        ];
        for breaks in cases {
            let (w, mut k) = (World::new(), Kinds::default());
            breaks(&w);
            let own = w.own();
            w.take(&mut k);
            w.show(Some(sight()));
            assert!(!w.told.ready.load(Ordering::Acquire) && w.own() == own && w.frame(1.0 / 60.0).is_none() && !k.said.is_empty());
        }
    }

    /// Only the shortest functions may be nothing but a jump: a launcher's, to its own.
    #[test]
    fn other_code_is_found() {
        assert_eq!(others(&|_, _| None).len(), CODE.len() + SHORT.len());
        assert_eq!(others(&|_, long| Some(vec![0; long])).len(), CODE.len() + SHORT.len());
        assert_eq!(others(&|_, long| Some(vec![JUMP; long])).len(), CODE.len());
        // The first bytes of those that a launcher may replace are left out.
        let starts = [RVA_DRAWS_BY, RVA_DRAW, 0x4D9_DCE0, 0x4430];
        assert!(starts.iter().all(|at| CODE.iter().any(|c| c.0 == at + 16) && !CODE.iter().any(|c| (c.0..c.0 + c.1).contains(at))));
    }

    /// Without the hooks, or once it is ended, nothing is ever on.
    #[test]
    fn without_the_known_program_nothing_is_on() {
        let told = Told::new();
        told.show(Some(sight()), 5);
        assert!(!told.on.load(Ordering::Acquire) && !told.wants(5));
        told.known.store(true, Ordering::Release);
        told.show(Some(sight()), 5);
        assert!(told.on.load(Ordering::Acquire) && told.wants(5) && told.wants(4 + FRESH) && !told.wants(5 + FRESH));
        told.over.store(true, Ordering::Release);
        told.show(Some(sight()), 6);
        assert!(!told.wants(6));
        assert!((0..4).all(|pass| told.draws(pass) == (true, false)));
        assert!(OURS.iter().chain(&SKY_BLOCKS).all(|kind| *kind < KINDS as usize && *kind != SNOW) && SKY_BLOCKS.iter().all(|k| !OURS.contains(k)));
        assert!(SKY_NOW >= 32 * 4 && SKY_LAYER >= SKY_NOW + 4 && SKY_LAYER + 4 <= FRAME_LEN);
    }
}
