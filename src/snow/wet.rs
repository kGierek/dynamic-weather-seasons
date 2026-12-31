//! What is wet in the snow, and is not to be.
//!
//! Paint: a car the rain made wet, or that the game puts there wet, dries slowly, and its drops
//! are seen on it in the middle of the snow. While snow lies and it does not rain, none is wet.
//!
//! The ground: in a rain weather the picture has water on it, although what falls is snow
//! ([`Ground`]). And it gets wet and dries by the frames, not by the game's clock ([`Shown`]).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use super::super::{rd, rd_all, wr};
use super::{RVA_ROWS, RVA_SLOTS, RVA_SLOTS_PER, RVA_WHEELS, fnv1a};

/// The part of a vehicle with its dirt and how wet it is (0 to 1), and the game's own number for how
/// hard it rains.
const SLOT_DIRT: usize = 0x16;
const WET: usize = 0x24;
const RVA_RAIN: usize = 0xAB4_6204;
/// Not quite 0: a car the game has as dry it does not look at, and it would go on being drawn wet.
const DRY: f32 = 0.001;
const SOME: f32 = 0.01;

/// What that part has from +8 on: whose it is, and how wet that is.
#[derive(Clone, Copy)]
#[repr(C)]
struct Dirt {
    whose: usize,
    _other: [u32; 5],
    wet: f32,
}
const _: () = assert!(8 + std::mem::offset_of!(Dirt, wet) == WET);

/// Where these parts are: how many numbers each vehicle has, where they are, the first part and the size of one.
struct Parts {
    per: usize,
    numbers: usize,
    first: usize,
    size: usize,
}

impl Parts {
    fn of(base: usize) -> Option<Parts> {
        let ptr = |at: usize| rd::<usize>(at).filter(|&p| p > 0x10000);
        let per = rd::<u32>(base + RVA_SLOTS_PER).filter(|per| (SLOT_DIRT as u32 + 1..=4096).contains(per))? as usize;
        let numbers = ptr(base + RVA_SLOTS)? + SLOT_DIRT * 2;
        let [first, size] = rd::<[usize; 2]>(ptr(base + RVA_WHEELS)? + SLOT_DIRT * 0x10)?;
        (first > 0x10000 && (0xD8..0x4000).contains(&size)).then_some(Parts { per, numbers, first, size })
    }

    /// The number of the `n`th vehicle's.
    fn number(&self, n: usize) -> Option<u16> {
        rd(self.numbers + n * self.per * 2)
    }

    /// Where it says how wet the `n`th vehicle is, by that number.
    fn wet_of(&self, n: usize, number: u16) -> Option<(usize, f32)> {
        let part = (number != 0xFFFF).then(|| self.first + usize::from(number) * self.size)?;
        let Dirt { whose, wet, .. } = rd::<Dirt>(part + 8).filter(|d| d.whose > 0x10000)?;
        // Still that vehicle's.
        let id = rd::<u32>((whose & !0xF) + 0x9C)?;
        let its = id & 0x1_FFFF == n as u32 && id >> 17 & 31 == 2;
        (its && (0.0..=1.0).contains(&wet)).then_some((part + WET, wet))
    }

    /// The same of all there are, one after the other. It is asked twice a second on the thread that makes the
    /// pictures of the tracks, and none is made meanwhile: so the numbers are read at once, if they can be.
    fn all_wet(self, base: usize) -> impl Iterator<Item = (usize, f32)> {
        let many = rd::<u32>(base + RVA_ROWS).filter(|&n| n <= 4096).unwrap_or(0) as usize;
        let mut all = vec![0xFFFF; (many * self.per).saturating_sub(self.per - 1)];
        let whole = rd_all(self.numbers, &mut all);
        (0..many).filter_map(move |n| self.wet_of(n, if whole { all[n * self.per] } else { self.number(n)? }))
    }
}

/// No vehicle is wet, unless it rains. How many were.
pub(super) fn dry(base: usize) -> usize {
    if rd::<f32>(base + RVA_RAIN).is_none_or(|r| r.is_nan() || r > 0.0) {
        return 0;
    }
    Parts::of(base).map_or(0, |p| p.all_wet(base).filter(|&(at, wet)| wet > SOME && wr::<f32>(at, DRY)).count())
}

/// To all but the picture: how much water stands in puddles, and on the ground. By that steps and wheels throw it
/// up. The game adds to it while it rains and takes from it while not, as the frames go by; and what comes of it, 0
/// to 1, it writes behind it.
const RVA_WATER: [usize; 2] = [0xAB4_622C, 0xAB4_6220];
const RVA_COMES: [usize; 2] = [0xAB4_6230, 0xAB4_6228];
/// How much of the sky rains on the graphics card's map of the ground (0 to 1), and behind it five numbers for how fast
/// that gets wet and dries.
const RVA_RAINS: usize = 0xAB4_9510;
/// The one who is played, and what makes somebody dry: hair, skin and clothes.
const PLAYER: u64 = 0x6471_F11F_F69D_8A77;
const DRY_HIM: u64 = 0x255B_C181_638D_F889;
/// He is to be dry too: the script does that, at its next turn.
static HIM: AtomicBool = AtomicBool::new(false);

/// The game's function that fills in, for each frame, the numbers all shaders share: where to.
const RVA_FILL: usize = 0x50D_6030;
const FILL: u64 = 0xECA2_23DB_3562_C89F; // what its first 39 bytes come to ([`fnv1a`])
/// The one function that calls it. It does no more than have them filled in, hand them on and do what
/// comes next in a frame; it is taken over as a whole, as the other one begins with instructions the
/// hooks' maker cannot move. What its 78 bytes come to, and the two others it calls.
const RVA_FRAME: usize = 0x50C_C560;
const FRAME: u64 = 0x4B9D_0535_0048_E967;
const RVA_HAND_ON: usize = 0x50D_3FC0;
const RVA_NEXT: usize = 0x20_6EA0;
/// Where in it the weather's four limits are put in, and what these 88 bytes come to.
const RVA_PUTS: usize = 0x50D_6700;
const PUTS: u64 = 0xAE2E_B882_C89F_6155;
/// Where among the numbers they are: the least and the most of the puddles, then the same of how
/// wet the ground is, two bytes each (0 to 1).
const LIMITS: usize = 0xC0;
/// And from how wet on a film of water stands on it (0.15 in every weather seen): below, it is only darker for it.
const FILM: usize = 0x60;
const ONE: u16 = 0x3C00;
/// What fills them in; 0: that stays the game's.
static ORIG_FILL: AtomicUsize = AtomicUsize::new(0);
/// No water is to stand on the ground in the picture.
static NO_FILM: AtomicBool = AtomicBool::new(false);
/// No more of the puddles is to be seen than the one, no more of the rest than the other ([`Shown`]); [`ONE`]: they stay
/// the game's.
static MOST: [AtomicU16; 2] = [const { AtomicU16::new(ONE) }; 2];

/// The last frame's least and most of how wet the ground is and from how wet on a film stands on it, two bytes each, as the
/// picture has them; and how wet the map may be ([`Shown::map`]).
static GROUND: AtomicU64 = AtomicU64::new(0);
static ON_MAP: AtomicU32 = AtomicU32::new(0);
/// How bright the asphalt is when all wet, against a dry one.
const WET_IS: f32 = 1.0 / 2.3;
/// The steps of [`bared`]: how much darker it gets, and how smooth it is (of 15).
const DARKER: f32 = 1.0 / 80.0;
const SMOOTH: u32 = 7;

/// The game's `limits`, for a ground with no puddles and never wetter than where the `film` begins:
/// it is nearly as dark then as when all wet. If that is no number from 0 to 1, it is not what it is
/// taken for: a dry ground.
fn no_film(limits: u64, film: u16) -> u64 {
    let film = u64::from(if film <= ONE { film } else { 0 });
    // Such numbers are in the order of their bits.
    let wet = |by: u32| (limits >> by & 0xFFFF).min(film) << by;
    wet(32) | wet(48)
}

/// The game's `limits` with no more than `most` to be seen (of the puddles, of the others), but never less than the
/// weather's least; and where snow of ours `lies` with [`no_film`] on them.
fn limited(limits: u64, film: u16, most: [u16; 2], lies: bool) -> u64 {
    let of = |by: u32, most: u16| {
        let (least, all) = (limits >> by & 0xFFFF, limits >> (by + 16) & 0xFFFF);
        (if most < ONE { all.min(u64::from(most).max(least)) } else { all }) << (by + 16) | least << by
    };
    let limits = of(0, most[0]) | of(32, most[1]);
    if lies { no_film(limits, film) } else { limits }
}

/// A number from 0 to 1 in two bytes. (The very smallest come out a little smaller still.)
fn half(v: f32) -> u16 {
    (v.clamp(0.0, 1.0).to_bits() >> 13).saturating_sub(112 << 10) as u16
}

/// Such a number as one of four bytes.
fn whole(v: u16) -> f32 {
    if v == 0 { 0.0 } else { f32::from_bits((u32::from(v) + (112 << 10)) << 13) }
}

/// What the snow's pass is told of the ground that tracks bared: it is wet from the snow that melted there. How much darker than
/// it is drawn, in 6 bits, and then how smooth what is wet of it is, in 4: as long as that is not 0 the snow beside it is dirty where it says so.
/// 0: all of it stays as it is.
///
/// The game's own water comes on after the snow, and only from a weather with rain, or snow, till that has dried
/// ([`Ground`]). With it the asphalt is as dark as a wet one already. So as much is missing as it is less wet than that.
pub(super) fn bared() -> u32 {
    if !shows() {
        return 0;
    }
    let ground = GROUND.load(Ordering::Acquire);
    let [least, most, film] = [0, 16, 32].map(|by| whole((ground >> by) as u16));
    let wet = f32::from_bits(ON_MAP.load(Ordering::Acquire)).min(most).max(least);
    missing(if film > 0.0 { wet / film } else { 1.0 })
}

/// Whether that is to be seen.
pub(super) fn shows() -> bool {
    ORIG_FILL.load(Ordering::Acquire) != 0 && crate::settings::value(crate::settings::WET_ASPHALT) != 0
}

/// The same for a ground that is `wet`: at 1 a film would stand on it, and it is as dark as it gets.
fn missing(wet: f32) -> u32 {
    let is = 1.0 - (1.0 - WET_IS) * wet.clamp(0.0, 1.0);
    let steps = ((1.0 - WET_IS / is) / DARKER).round() as u32;
    steps | SMOOTH << 6
}

/// How much the ground on the graphics card's map dries in a second, at the least: so what is taken for it is never less
/// than it has. Its puddles stay for hours.
const MAP_DRIES: f32 = 0.001;
/// The puddles take so many times as long as the road, to fill and to dry.
const SLOWER: [f32; 2] = [2.5, 1.0];
/// Where it has not rained for so long on the clock (its seconds), what still falls is only seen to go: the clock left
/// out the rest of it.
const GOES: f32 = 900.0;

/// How wet the ground is by the game's clock, as the menu has it ([`crate::settings::roads`]): no more is seen.
///
/// The graphics card's map gets wet and dries as the frames go by, whatever the clock does. After five seconds of rain the
/// road on it is all wet, as if somebody had switched it on. Its puddles stay for hours. And when the clock leaves out some
/// time, as in a sleep, it knows nothing of that: it rained in the evening, and in the morning the streets are full
/// of puddles under a clear sky. The map cannot be changed, but the limits of what is seen of it can. The
/// game's own water for all else ([`RVA_WATER`]) goes with it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shown {
    /// The puddles, the road (0 to 1).
    wet: [f32; 2],
    /// How much of both there may be on the map, not less than there is.
    map: [f32; 2],
}

/// What went by from one of the game's weather updates to the next.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Passed {
    /// The frames' time (seconds), and the clock's (its own seconds).
    pub sec: f32,
    pub clock: f32,
    /// The clock did not go through that, but left it out.
    pub left_out: bool,
    /// How much rain is on (0 to 1), and for how long there was none by the clock, if that is known: in what it left out
    /// too.
    pub rain: f32,
    pub dry_for: Option<f32>,
    /// How hard it rains, against an ordinary rain, and how fast the ground dries, against a clear sky by day.
    pub hard: f32,
    pub dries: f32,
    /// Nobody saw what was before: a save was loaded, another season or day was chosen, or a mission has a new scene.
    pub anew: bool,
    pub mission: bool,
}

impl Default for Passed {
    fn default() -> Self {
        Self { sec: 0.0, clock: 0.0, left_out: false, rain: 0.0, dry_for: None, hard: 1.0, dries: 1.0, anew: false, mission: false }
    }
}

/// At first all is dry.
static SHOWN: Mutex<Shown> = Mutex::new(Shown::DRY);

impl Shown {
    const DRY: Self = Self { wet: [0.0; 2], map: [0.0; 2] };

    /// `wets`, `dries`: how long the road takes for that (the clock's seconds), in an ordinary rain and under a clear sky.
    fn after(self, p: Passed, [wets, dries]: [f32; 2]) -> Self {
        let (wets, dries) = (wets / p.hard.max(0.1), dries / p.dries.max(0.1));
        let map = if p.rain > 0.0 || p.dry_for == Some(0.0) { [1.0; 2] } else { [self.map[0], (self.map[1] - p.sec * MAP_DRIES).max(0.0)] };
        let rain = if p.dry_for.is_some_and(|d| d >= GOES) { 0.0 } else { p.rain };
        let was = if !p.anew { self.wet } else if rain > 0.0 { [1.0; 2] } else { [0.0; 2] };
        // It rained until then in what the clock left out.
        let until = p.dry_for.filter(|d| p.anew || p.left_out && *d < p.clock);
        let wet = std::array::from_fn(|i| {
            // The rain that is on need not have fallen in all that the clock left out: it may only begin.
            let on = if rain > 0.0 && (until.is_none() || p.anew) { p.clock * rain / wets } else { -p.clock / dries } / SLOWER[i];
            let left = until.map_or(0.0, |d| if d == 0.0 && p.rain > 0.0 { p.rain } else { 1.0 - d / dries / SLOWER[i] });
            // What has dried on the map is seen dry, and gets wet from there.
            (was[i] + on).max(left).clamp(0.0, 1.0).min(map[i])
        });
        Self { wet, map }
    }

    /// The most that is to be seen of the map: all, if there is no more on it.
    fn most(self) -> [f32; 2] {
        std::array::from_fn(|i| if self.wet[i] < self.map[i] { self.wet[i] } else { 1.0 })
    }
}

/// Room for the numbers, where the game has it: 8 bytes after a multiple of 16.
#[repr(C, align(16))]
struct Room([u8; 0x100]);

/// The game's own for a frame, on whatever thread draws it, with [`my_fill`] in it.
unsafe extern "C" fn my_frame() -> usize {
    let (base, mut room) = (super::super::BASE.load(Ordering::Acquire), Room([0; 0x100]));
    // SAFETY: the same calls as in the function this stands for, which was read whole.
    unsafe {
        let to = room.0.as_mut_ptr().add(8);
        my_fill(to);
        let hand_on: unsafe extern "C" fn(*mut u8) = std::mem::transmute(base + RVA_HAND_ON);
        hand_on(to);
        let next: unsafe extern "C" fn(usize) -> usize = std::mem::transmute(base + RVA_NEXT);
        next(0)
    }
}

/// Has them filled in.
unsafe fn my_fill(to: *mut u8) {
    // SAFETY: the game's, known before the hook went on; it has just put these numbers there itself,
    // and they are handed on only after this.
    unsafe {
        let orig: unsafe extern "C" fn(*mut u8) = std::mem::transmute(ORIG_FILL.load(Ordering::Acquire));
        orig(to);
        let (limits, film) = (to.add(LIMITS).cast::<u64>(), to.add(FILM).cast::<u16>().read_unaligned());
        let game = limits.read_unaligned();
        let most = [&MOST[0], &MOST[1]].map(|m| m.load(Ordering::Acquire));
        let ours = limited(game, film, most, NO_FILM.load(Ordering::Acquire));
        GROUND.store(ours >> 32 | u64::from(film) << 32, Ordering::Release);
        if ours != game {
            limits.write_unaligned(ours);
        }
    }
}

/// Keeps water from standing on the ground in the picture while snow of ours lies on it.
///
/// How wet it is there the graphics card works out by itself: it keeps a map of where the weather's
/// clouds rain, and by that the ground gets wet and dries. Whether what falls is rain or, as here,
/// snow makes no difference to it, nor do the numbers the game has for all else. And the water comes
/// on last, after the snow: both the snow and the asphalt in the tracks are darker for it, with a
/// film of water on them. Where one looks along it, so far off, it mirrors what stands behind: trees
/// and trucks as black blotches, the bright sky where a track should be. The game itself never comes
/// to that, as it lays no such snow in a weather with rain.
///
/// What the map says counts only between a least and a most of the weather's. With these no higher
/// than where the film begins, and no puddles, there is none; and snow, asphalt, trees and houses stay
/// nearly as dark as they are in such a weather. (At 0 they would be as in a dry one: the snow 1.6
/// times as bright, the asphalt 2.3 times.) Nothing else is changed: grip and sounds go by the game's
/// own numbers. Only the puddles it finds in the picture itself, for splashes, are none then.
///
/// And by the same limits the ground gets wet and dries by the game's clock, with snow or without ([`Shown`]).
pub(in super::super) struct Ground;

impl Ground {
    /// Puts the hook in, at the start: it holds the game up for a moment.
    pub(in super::super) fn hook(base: usize) {
        let known = rd::<[u8; 39]>(base + RVA_FILL).is_some_and(|c| fnv1a(&c) == FILL) && rd::<[u8; 88]>(base + RVA_PUTS).is_some_and(|c| fnv1a(&c) == PUTS)
            && rd::<[u8; 78]>(base + RVA_FRAME).is_some_and(|c| fnv1a(&c) == FRAME);
        let at = base + RVA_FRAME;
        let done = if known {
            ORIG_FILL.store(base + RVA_FILL, Ordering::Release);
            // SAFETY: the start of the function in this build, with the hook's signature.
            unsafe { crate::loader::create(at, my_frame as *const () as usize).and_then(|_| crate::loader::enable(&[at])) }
                .inspect_err(|_| ORIG_FILL.store(0, Ordering::Release))
        } else {
            Err("other code".to_owned())
        };
        match done {
            Ok(()) => tracing::info!("snow: no water stands on the ground in the picture while snow lies on it"),
            Err(e) => tracing::warn!("snow: water stands on the ground in the picture as the weather has it: {e}"),
        }
    }

    /// Every half second. `lies`: snow of ours is seen on the ground.
    pub(in super::super) fn look(lies: bool) {
        NO_FILM.store(lies, Ordering::Release);
    }

    /// At each of the game's weather updates, on its thread, as [`Shown::after`] has it. Without the hook
    /// there is nothing to do.
    pub(in super::super) fn goes_on(passed: Passed) {
        if ORIG_FILL.load(Ordering::Acquire) == 0 {
            return;
        }
        let mut shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
        let was = shown.wet[1];
        *shown = shown.after(passed, crate::settings::roads());
        MOST.iter().zip(shown.most()).for_each(|(m, most)| m.store(half(most), Ordering::Release));
        ON_MAP.store(shown.map[1].to_bits(), Ordering::Release);
        let road = shown.wet[1];
        let unseen = passed.anew || passed.left_out;
        if unseen && (was, road) != (0.0, 0.0) {
            tracing::info!("weather: after time that nobody saw, the road is {:.0}% wet, puddles {:.0}%", road * 100.0, shown.wet[0] * 100.0);
        } else if was < 1.0 && road == 1.0 {
            tracing::info!("weather: the road is all wet");
        } else if was > 0.0 && road == 0.0 {
            tracing::info!("weather: the road is dry");
        }
        let base = super::super::BASE.load(Ordering::Acquire);
        rains_on_it(base, &passed);
        // Steps and wheels throw nothing up from a dry road, though there still are puddles beside it. Nor where a rain is
        // only seen to go: the game's water, the cars and he would be wet again of that.
        let goes = passed.rain > 0.0 && passed.dry_for.is_some_and(|d| d >= GOES);
        let left = if (unseen || goes) && road == 0.0 { 0.0 } else { left(was, road) };
        // In a mission he may be wet for another reason.
        Self::the_games(base, left, unseen && road == 0.0 && !passed.mission, if goes { 0.0 } else { passed.sec });
    }

    /// Of the game's own water stays as much as `left` says (0 to 1). Where the last of it went unseen (`gone`), no vehicle
    /// and not he is to stay wet either, a second later: till then it may still rain to them.
    fn the_games(base: usize, left: f32, gone: bool, passed: f32) {
        /// The time till then, and what there was.
        static WAS: Mutex<Option<(f32, [f32; 2])>> = Mutex::new(None);
        let comes = || RVA_COMES.map(|at| rd::<f32>(base + at).unwrap_or(-1.0));
        let mut was = WAS.lock().unwrap_or_else(|e| e.into_inner());
        if gone {
            *was = Some((1.0, comes()));
        }
        for at in RVA_WATER.into_iter().filter(|_| left < 1.0) {
            if let Some(water) = rd::<f32>(base + at).filter(|w| w.is_finite() && *w > 0.0) {
                wr::<f32>(base + at, water * left);
            }
        }
        if let Some((wait, had)) = was.as_mut() {
            *wait -= passed;
            if *wait <= 0.0 {
                let (now, cars) = (comes(), dry(base));
                HIM.store(true, Ordering::Release);
                tracing::info!(
                    "weather: the game had the ground {:.2} wet, puddles {:.2}: now {:.2} and {:.2}, and {cars} wet cars are dry",
                    had[1], had[0], now[1], now[0]
                );
                *was = None;
            }
        }
    }
}

/// For the log, after ten seconds of a rain and when that changes in it: whether the ground in the picture gets any of
/// it. The numbers come and go while the game makes them, so it is the most of each in ten seconds.
fn rains_on_it(base: usize, passed: &Passed) {
    /// The seconds, the most, and how much was told last.
    static SEEN: Mutex<(f32, [f32; 6], Option<f32>)> = Mutex::new((0.0, [0.0; 6], None));
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if passed.rain < 0.9 {
        *seen = (0.0, [0.0; 6], None);
        return;
    }
    seen.0 += passed.sec;
    if let Some(now) = rd::<[f32; 6]>(base + RVA_RAINS) {
        seen.1.iter_mut().zip(now).for_each(|(most, now)| *most = most.max(now));
    }
    if seen.0 >= 10.0 {
        let [much, speeds @ ..] = seen.1;
        if seen.2.is_none_or(|told| (told - much).abs() > 0.2) {
            tracing::info!("weather: rain for ten seconds: {much:.2} of the sky rains on the ground in the picture ({speeds:.4?})");
        }
        *seen = (0.0, [0.0; 6], Some(much));
    }
}

/// On the script's thread, every frame: he is dry as well, once the ground is.
pub(crate) fn frame(api: &crate::vh::Api) {
    if HIM.swap(false, Ordering::AcqRel)
        && api.has_native(DRY_HIM)
        && let Some(him) = api.find(PLAYER)
    {
        api.native(DRY_HIM, &him);
    }
}

/// How much is left of some water, as what is seen of it goes from `was` to `is`.
fn left(was: f32, is: f32) -> f32 {
    if is < was { is / was } else { 1.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With the game's own water on it after that, the asphalt in the tracks is always as dark as a wet one. The steps are too
    /// small to be seen, and all of them fit into what the pass is told.
    #[test]
    fn bared_ground_is_as_dark_as_a_wet_one_in_any_weather() {
        let game = |wet: f32| 1.0 - (1.0 - WET_IS) * wet;
        let mut was = 64;
        for i in 0..=1000 {
            let wet = i as f32 / 1000.0;
            let told = missing(wet);
            let steps = told & 63;
            assert!(((1.0 - steps as f32 * DARKER) * game(wet) - WET_IS).abs() < DARKER * 0.51, "{wet}: {steps}");
            assert!(steps <= was && was - steps <= 1 || i == 0, "{wet}: {steps} after {was}");
            assert_eq!(told >> 6, SMOOTH, "{wet}"); // else the snow beside it is clean
            was = steps;
        }
        assert_eq!((missing(0.0) & 63, missing(1.0) & 63, missing(7.0) & 63), (45, 0, 0));
        assert_eq!([0x3C00, 0x3800, 0x0000].map(whole), [1.0, 0.5, 0.0]);
        assert!([0.15f32, 0.01, 0.9].iter().all(|v| (whole(half(*v)) - v).abs() < 0.001));
    }

    /// What is told the hook is the same for all: one test at a time.
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// What the game hands on for each frame, with the limits at their place: what a call of the hook
    /// leaves of it.
    unsafe extern "C" fn fills(to: *mut u8) {
        // SAFETY: as large as the game's, by the test.
        unsafe {
            to.write_bytes(0x5A, 0xC8);
            to.add(FILM).cast::<u16>().write_unaligned(0x3800);
            // Puddles 0 to 0.5, wet 0.25 to 1.
            to.add(LIMITS).cast::<[u16; 4]>().write_unaligned([0, 0x3800, 0x3400, ONE]);
        }
    }

    #[test]
    fn no_water_stands_on_the_ground_only_while_our_snow_lies_on_it() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        ORIG_FILL.store(fills as *const () as usize, Ordering::Release);
        let limits = |lies: bool| {
            Ground::look(lies);
            let (mut all, mut game) = ([0u8; 0xC8 + 8], [0u8; 0xC8 + 8]);
            // SAFETY: room for all of it.
            unsafe {
                my_fill(all.as_mut_ptr());
                fills(game.as_mut_ptr());
            }
            // Nothing else is touched, before them or after.
            assert!(all[..LIMITS] == game[..LIMITS] && all[LIMITS + 8..] == game[LIMITS + 8..]);
            u64::from_le_bytes(all[LIMITS..LIMITS + 8].try_into().unwrap())
        };
        let (game, ours) = (0x3C00_3400_3800_0000, 0x3800_3400_0000_0000);
        assert_eq!(limits(false), game);
        assert_eq!(limits(true), ours);
        // The snow gone: the game's at once.
        assert_eq!(limits(false), game);
        ORIG_FILL.store(0, Ordering::Release);
    }

    /// No puddles, and no wetter than where the film begins: also where the weather's least is above
    /// that. What is less wet stays as it is. Without a sense in it, dry.
    #[test]
    fn it_is_no_wetter_than_where_the_film_begins() {
        assert_eq!(no_film(0x3C00_3A00_3C00_3800, 0x3800), 0x3800_3800_0000_0000);
        assert_eq!(no_film(0x3555_0000_3C00_0000, 0x3800), 0x3555_0000_0000_0000);
        for film in [0, ONE + 1, 0x4900, 0x7E00, 0xB800] {
            assert_eq!(no_film(0x3C00_3A00_3C00_3800, film), 0);
        }
        assert_eq!(no_film(0x3C00_3A00_3C00_3800, ONE), 0x3C00_3A00_0000_0000);
    }

    #[test]
    fn the_games_water_goes_with_what_is_seen() {
        assert_eq!([left(1.0, 0.0), left(1.0, 0.5), left(0.5, 0.25), left(0.0, 0.0), left(0.2, 0.7), left(1.0, 1.0)], [0.0, 0.5, 0.5, 1.0, 1.0, 1.0]);
        // Bit by bit it comes to the same.
        let all: f32 = (0..100).map(|i| left(1.0 - i as f32 / 100.0, 1.0 - (i + 1) as f32 / 100.0)).take(75).product();
        assert!((all - 0.25).abs() < 1e-3);
    }

    #[test]
    fn the_limits_go_no_higher_than_told() {
        for (v, bits) in [(0.0, 0), (0.25, 0x3400), (0.5, 0x3800), (0.75, 0x3A00), (1.0, ONE), (-1.0, 0), (9.0, ONE)] {
            assert_eq!(half(v), bits, "{v}");
        }
        let all: Vec<u16> = (0..=100_000).map(|i| half(i as f32 / 100_000.0)).collect();
        assert!(all.windows(2).all(|w| w[0] <= w[1]));
        assert!(all.iter().enumerate().all(|(i, h)| (whole(*h) - i as f32 / 100_000.0).abs() < 1e-3));
        let game = 0x3C00_3400_3800_0000;
        let of = |most: f32, lies| limited(game, 0x3800, [half(most); 2], lies);
        // Never under the weather's least.
        assert_eq!([of(1.0, false), of(0.5, false), of(0.25, false), of(0.0, false)], [game, 0x3800_3400_3800_0000, 0x3400_3400_3400_0000, 0x3400_3400_0000_0000]);
        // With snow of ours on it: whichever is less.
        assert_eq!([of(1.0, true), of(0.75, true), of(0.25, true), of(0.0, true)], [0x3800_3400_0000_0000, 0x3800_3400_0000_0000, 0x3400_3400_0000_0000, 0x3400_3400_0000_0000]);
        // Not told of anything, they are the game's to the last bit, whatever they are.
        assert_eq!(limited(0x7E00_BC00_4000_8000, 0x3800, [ONE; 2], false), 0x7E00_BC00_4000_8000);
        // The puddles by the one, the rest by the other.
        assert_eq!(limited(game, 0x3800, [0, ONE], false), 0x3C00_3400_0000_0000);
        assert_eq!(limited(game, 0x3800, [ONE, 0], false), 0x3400_3400_3800_0000);
    }

    /// The number that two bytes hold (0 to 1).
    fn whole(half: u16) -> f32 {
        let (exp, part) = (i32::from(half >> 10), f32::from(half & 0x3FF) / 1024.0);
        if exp == 0 { part * 2.0f32.powi(-14) } else { (1.0 + part) * 2.0f32.powi(exp - 15) }
    }

    /// The ground as the graphics card shows it, frame by frame: of what is on its map counts what is between
    /// the limits the hook leaves.
    struct Card {
        /// Puddles and the road on the map, and as they were seen in the last frame.
        map: [f32; 2],
        seen: [f32; 2],
        /// The largest step from one frame to the next.
        step: f32,
        /// How many of the clock's seconds go by in a frame's.
        pace: f32,
    }

    const MIN: f32 = 60.0;
    const HOUR: f32 = 3600.0;
    /// How long the road takes to get wet and to dry, as the menu has it at first.
    const WETS: f32 = 5.0 * MIN;
    const DRIES: f32 = 30.0 * MIN;

    impl Card {
        const FRAME: f32 = 1.0 / 30.0;

        /// A game that has just begun, in dry weather.
        fn new() -> Self {
            *SHOWN.lock().unwrap() = Shown::DRY;
            Self { map: [0.0; 2], seen: [0.0; 2], step: 0.0, pace: 12.0 }
        }

        /// One where it has rained for long.
        fn rainy() -> Self {
            let mut card = Self::new();
            card.goes_on(3.0 * HOUR, 1.0);
            assert!(card.is_the_games() && card.seen == [1.0; 2], "{:?}", card.seen);
            card
        }

        fn frame(&mut self, p: Passed) {
            let goes = |v: &mut f32, [wets, dries]: [f32; 2]| *v = (*v + if p.rain > 0.0 { wets * p.rain } else { -dries } * p.sec).clamp(0.0, 1.0);
            goes(&mut self.map[0], [0.05, 0.0001]);
            goes(&mut self.map[1], [0.2, 0.0012]);
            Ground::goes_on(p);
            let limits = limits_now();
            let of = |i: usize| self.map[i].clamp(whole((limits >> (i * 32)) as u16), whole((limits >> (i * 32 + 16)) as u16));
            let seen = [of(0), of(1)];
            self.step = (0..2).map(|i| (seen[i] - self.seen[i]).abs()).fold(self.step, f32::max);
            self.seen = seen;
        }

        /// So many of the clock's seconds, at its pace. The largest step in that time.
        fn goes_on(&mut self, clock: f32, rain: f32) -> f32 {
            self.step = 0.0;
            let sec = Self::FRAME;
            for _ in 0..(clock / self.pace / sec).round() as usize {
                self.frame(Passed { sec, clock: sec * self.pace, rain, ..Passed::default() });
            }
            self.step
        }

        /// So many of them left out by the clock. `rain`: what is on screen then.
        fn skips(&mut self, clock: f32, rain: f32, dry_for: Option<f32>) {
            self.frame(Passed { sec: Self::FRAME, clock, left_out: true, rain, dry_for, ..Passed::default() });
        }

        /// Whether nothing of the map is left out.
        fn is_the_games(&self) -> bool {
            self.seen == self.map && MOST.iter().all(|m| m.load(Ordering::Acquire) == ONE)
        }

        fn is(&self, [puddles, road]: [f32; 2]) -> bool {
            (self.seen[0] - puddles).abs() < 0.02 && (self.seen[1] - road).abs() < 0.02
        }
    }

    fn limits_now() -> u64 {
        let mut all = [0u8; 0xC8 + 8];
        // SAFETY: room for all of it.
        unsafe { my_fill(all.as_mut_ptr()) };
        u64::from_le_bytes(all[LIMITS..LIMITS + 8].try_into().unwrap())
    }

    /// What the game hands on in every weather that was seen: all from 0 to 1.
    unsafe extern "C" fn fills_all(to: *mut u8) {
        // SAFETY: as in `fills`.
        unsafe {
            fills(to);
            to.add(LIMITS).cast::<[u16; 4]>().write_unaligned([0, ONE, 0, ONE]);
        }
    }

    /// A test's turn, with the hook on and the menu as at first; both are given back.
    struct Turn(#[expect(dead_code, reason = "held")] [std::sync::MutexGuard<'static, ()>; 2]);
    impl Turn {
        fn now() -> Self {
            let turn = Self([&TURN, &crate::settings::tests::ONE].map(|m| m.lock().unwrap_or_else(|e| e.into_inner())));
            crate::settings::reset();
            assert_eq!(crate::settings::roads(), [WETS, DRIES]);
            ORIG_FILL.store(fills_all as *const () as usize, Ordering::Release);
            turn
        }
    }
    impl Drop for Turn {
        fn drop(&mut self) {
            crate::settings::reset();
            *SHOWN.lock().unwrap_or_else(|e| e.into_inner()) = Shown::DRY;
            MOST.iter().for_each(|m| m.store(ONE, Ordering::Release));
            ORIG_FILL.store(0, Ordering::Release);
        }
    }

    /// The road takes as long as the menu says, on the clock, and puddles 2.5 times that: whatever the pace of the day, in
    /// the first rain and in every other one. Nothing jumps meanwhile.
    #[test]
    fn it_gets_wet_and_dries_by_the_clock() {
        use crate::settings::{DRY_BY_WEATHER, ROADS_DRY, ROADS_WET, WET_BY_WEATHER, choose, step};
        let _turn = Turn::now();
        for (wet, dry, [wets, dries]) in [(0, 0, [WETS, DRIES]), (1, -2, [10.0 * MIN, 15.0 * MIN]), (6, 4, [HOUR, 2.0 * HOUR])] {
            crate::settings::reset();
            [WET_BY_WEATHER, DRY_BY_WEATHER].iter().for_each(|&i| choose(i, 0));
            step(ROADS_WET, wet);
            step(ROADS_DRY, dry);
            assert_eq!(crate::settings::roads(), [wets, dries]);
            // A day of 50%, 100% and 400%, about.
            for pace in [24.0, 12.0, 3.0] {
                let mut card = Card::new();
                card.pace = pace;
                // The most in a frame; what two bytes leave out; and that the map takes a moment itself.
                let slow = Card::FRAME * pace / wets.min(dries) + 1.0 / 1024.0;
                for rain in 0..3 {
                    let step = card.goes_on(wets / 2.0, 1.0);
                    assert!(step < slow && card.is([0.2, 0.5]), "{pace} {rain}: {step} {:?}", card.seen);
                    assert!(card.goes_on(wets / 2.0, 1.0) < slow && card.is([0.4, 1.0]), "{pace} {rain}: {:?}", card.seen);
                    assert!(card.goes_on(wets * 1.51, 1.0) < slow && card.is_the_games() && card.seen == [1.0; 2], "{pace} {rain}: {:?}", card.seen);
                    // The map itself dries within a quarter of an hour: with a slow clock that is sooner.
                    let map = |clock: f32| (1.0 - clock / pace * 0.0012).max(0.0);
                    assert!(card.goes_on(dries / 2.0, 0.0) < slow && card.is([0.8, map(dries / 2.0).min(0.5)]), "{pace} {rain}: {:?}", card.seen);
                    assert!(card.goes_on(dries / 2.0, 0.0) < slow && card.is([0.6, 0.0]), "{pace} {rain}: {:?}", card.seen);
                    assert!(card.goes_on(dries * 1.51, 0.0) < slow && card.seen == [0.0; 2], "{pace} {rain}: {:?}", card.seen);
                }
            }
        }
    }

    /// A rain that ends early, and one that begins before all is dry: it goes on from what is there. Half a rain wets half
    /// as fast.
    #[test]
    fn it_goes_on_from_what_is_there() {
        let _turn = Turn::now();
        let mut card = Card::new();
        card.goes_on(0.4 * WETS, 1.0);
        assert!(card.is([0.16, 0.4]), "{:?}", card.seen);
        card.goes_on(0.2 * DRIES, 0.0);
        assert!(card.is([0.08, 0.2]), "{:?}", card.seen);
        card.goes_on(0.4 * WETS, 0.5);
        assert!(card.is([0.16, 0.4]), "{:?}", card.seen);
        // With snow of ours on the ground there is no puddle and no film, but it goes on beneath.
        Ground::look(true);
        card.goes_on(0.5 * WETS, 1.0);
        assert_eq!(card.seen, [0.0, 0.5]);
        Ground::look(false);
        card.goes_on(0.0, 0.0);
        card.frame(Passed::default());
        assert!(card.is([0.36, 0.9]), "{:?}", card.seen);
    }

    /// Harder rain wets it sooner, and under another sky it dries later: also in what the clock leaves out.
    #[test]
    fn the_weather_makes_it_faster_and_slower() {
        let _turn = Turn::now();
        let of = |rain: f32, hard: f32, dries: f32| Passed { sec: Card::FRAME, clock: Card::FRAME * 12.0, rain, hard, dries, ..Passed::default() };
        let run = |card: &mut Card, p: Passed, clock: f32| (0..(clock / p.clock).round() as usize).for_each(|_| card.frame(p));
        for hard in [1.0 / 3.0, 1.0, 5.0 / 3.0] {
            let mut card = Card::new();
            run(&mut card, of(1.0, hard, 1.0), 0.5 * WETS / hard);
            assert!(card.is([0.2, 0.5]), "{hard}: {:?}", card.seen);
        }
        for dries in [0.35, 0.65, 1.0, 1.5] {
            let mut card = Card::rainy();
            run(&mut card, of(0.0, 1.0, dries), 0.5 * DRIES / dries);
            assert!(card.is([0.8, 0.5]), "{dries}: {:?}", card.seen);
            for dry_for in [None, Some(0.5 * DRIES / dries)] {
                let mut card = Card::rainy();
                card.frame(Passed { clock: dry_for.map_or(0.5 * DRIES / dries, |_| 8.0 * HOUR), left_out: true, dry_for, ..of(0.0, 1.0, dries) });
                assert!(card.is([0.8, 0.5]), "{dries} {dry_for:?}: {:?}", card.seen);
            }
        }
        // What cannot be is not taken for never.
        let mut card = Card::rainy();
        run(&mut card, of(0.0, 1.0, 0.0), 2.6 * 10.0 * DRIES);
        assert_eq!(card.seen, [0.0; 2]);
    }

    /// He goes to bed in the rain, or somebody turns the clock on: by it the ground dries, or it is wet, at once.
    #[test]
    fn what_the_clock_leaves_out_counts() {
        let _turn = Turn::now();
        // It ended with it, and stays dry, though the map is full of water; the next rain wets it as ever.
        let mut card = Card::rainy();
        card.skips(8.0 * HOUR, 0.0, None);
        assert_eq!(card.seen, [0.0; 2]);
        assert_eq!((card.goes_on(2.0 * HOUR, 0.0), card.seen), (0.0, [0.0; 2]));
        assert!(card.map[0] > 0.9);
        card.goes_on(0.5 * WETS, 1.0);
        assert!(card.is([0.2, 0.5]), "{:?}", card.seen);
        // Half an hour at a time: the road is dry after the first, the puddles after the third.
        let mut card = Card::rainy();
        for seen in [[0.6, 0.0], [0.2, 0.0], [0.0, 0.0]] {
            card.skips(DRIES, 0.0, None);
            assert!(card.is(seen), "{:?} {seen:?}", card.seen);
        }
        // It rains when he wakes: wet at once, as fast as the map is.
        let mut card = Card::new();
        card.skips(8.0 * HOUR, 1.0, None);
        assert!(card.is_the_games());
        card.goes_on(10.0 * MIN, 1.0);
        assert!(card.is_the_games() && card.seen[1] == 1.0);
        // By the weather flow it rained until some minutes ago, or an hour before he went to bed, or it does now, though it
        // is not on the screen yet.
        for (dry_for, before, seen) in [(0.5 * DRIES, 1.0, Some([0.8, 0.5])), (9.0 * HOUR, 0.0, Some([0.0; 2])), (0.0, 0.0, None)] {
            let mut card = Card::rainy();
            card.goes_on(HOUR, before);
            card.skips(8.0 * HOUR, 0.0, Some(dry_for));
            assert!(card.is(seen.unwrap_or(card.map)), "{dry_for}: {:?}", card.seen);
        }
        // It ended in the hours left out, and is still seen to go for six seconds: that wets nothing.
        let mut card = Card::rainy();
        card.skips(8.0 * HOUR, 1.0, Some(3.0 * HOUR));
        for i in 0..180 {
            let (sec, rain) = (Card::FRAME, 1.0 - i as f32 / 180.0);
            card.frame(Passed { sec, clock: sec * card.pace, rain, dry_for: Some(3.0 * HOUR), ..Passed::default() });
            assert_eq!(card.seen, [0.0; 2], "{i}");
        }
    }

    /// Nobody saw what was before: after a load, or with another season chosen, it is as wet as the weather would have it.
    #[test]
    fn it_is_looked_at_anew() {
        let _turn = Turn::now();
        let anew = |rain: f32, dry_for: Option<f32>| Passed { sec: Card::FRAME, rain, dry_for, anew: true, ..Passed::default() };
        for (rain, dry_for, seen) in [(0.0, None, [0.0; 2]), (1.0, None, [1.0; 2]), (0.0, Some(f32::MAX), [0.0; 2]), (1.0, Some(0.0), [1.0; 2]), (0.0, Some(0.5 * DRIES), [0.8, 0.5])] {
            for mut card in [Card::new(), Card::rainy()] {
                card.map = [1.0; 2];
                SHOWN.lock().unwrap().map = [1.0; 2];
                card.frame(anew(rain, dry_for));
                assert!(card.is(seen), "{rain} {dry_for:?}: {:?}", card.seen);
            }
        }
    }

    /// Before the first rain nothing is changed, and the road is the game's again once its map is dry for certain. Without
    /// the hook there is nothing to do.
    #[test]
    fn what_is_no_rain_of_the_weathers_stays() {
        let _turn = Turn::now();
        let mut card = Card::new();
        card.map = [0.3, 0.7];
        card.frame(Passed { sec: Card::FRAME, clock: 1.0, ..Passed::default() });
        assert!(card.is_the_games());
        let mut card = Card::rainy();
        card.goes_on(10.0 * HOUR, 0.0);
        card.map = [0.3, 0.7];
        card.frame(Passed::default());
        assert_eq!(card.seen, [0.0, 0.7]);
        ORIG_FILL.store(0, Ordering::Release);
        let was = *SHOWN.lock().unwrap();
        Ground::goes_on(Passed { sec: 1.0, clock: 900.0, rain: 1.0, ..Passed::default() });
        assert_eq!(*SHOWN.lock().unwrap(), was);
    }

    /// The game's own numbers, as far as [`Ground::the_games`] knows them: they go by the rain on the screen as the graphics
    /// card's map does. With one wet car.
    struct Own(usize);
    impl Own {
        const CAR: usize = 5 << 40;

        fn new() -> Self {
            use super::super::super::{WRITES, there};
            WRITES.set(true);
            let base = super::super::super::BASE.load(Ordering::Acquire);
            for at in RVA_WATER.into_iter().chain(RVA_COMES).chain([RVA_RAIN]) {
                there(base + at, 0.0f32);
            }
            let [numbers, pools, first] = [1, 2, 3].map(|i| i << 40);
            there(base + RVA_ROWS, 1u32);
            there(base + RVA_SLOTS_PER, 0x20u32);
            there(base + RVA_SLOTS, numbers);
            there(base + RVA_WHEELS, pools);
            there(pools + SLOT_DIRT * 0x10, [first, 0x100]);
            there(numbers + SLOT_DIRT * 2, 0u16);
            there(first + 8, Dirt { whose: Self::CAR, _other: [0; 5], wet: 0.0 });
            there(Self::CAR + 0x9C, 2u32 << 17);
            HIM.store(false, Ordering::Release);
            Self(base)
        }

        /// What it does itself in a frame.
        fn frame(&self, rain: f32, sec: f32) {
            for (i, [wets, dries]) in [[0.05, 0.0001], [0.2, 0.0012]].into_iter().enumerate() {
                let at = self.0 + RVA_WATER[i];
                wr(at, (rd::<f32>(at).unwrap() + if rain > 0.0 { wets * rain } else { -dries } * sec).clamp(0.0, 1.0));
                wr(self.0 + RVA_COMES[i], rd::<f32>(at).unwrap());
            }
            wr(self.0 + RVA_RAIN, rain);
            if rain > 0.0 {
                wr((3 << 40) + WET, 1.0f32);
            }
        }

        fn ground(&self) -> f32 {
            rd(self.0 + RVA_WATER[1]).unwrap()
        }

        fn car(&self) -> f32 {
            rd((3 << 40) + WET).unwrap()
        }
    }
    impl Drop for Own {
        fn drop(&mut self) {
            super::super::super::WRITES.set(false);
        }
    }

    impl Card {
        /// [`Self::goes_on`] with the game's own numbers.
        fn with(&mut self, own: &Own, clock: f32, rain: f32, dry_for: Option<f32>) {
            let sec = Self::FRAME;
            for _ in 0..(clock / self.pace / sec).round() as usize {
                own.frame(rain, sec);
                self.frame(Passed { sec, clock: sec * self.pace, rain, dry_for, ..Passed::default() });
            }
        }
    }

    /// He puts the clock on by eight hours out of a rain, by day. The flow has it dry since three, but what fell is seen to
    /// go for six seconds more. Then nothing is wet any more: not the ground for steps and wheels, no car and not he.
    #[test]
    fn nothing_stays_wet_after_a_jump_of_the_clock() {
        let _turn = Turn::now();
        let (mut card, own) = (Card::new(), Own::new());
        card.with(&own, 2.0 * HOUR, 1.0, Some(0.0));
        assert!(own.ground() == 1.0 && own.car() == 1.0);
        let dry_for = Some(3.0 * HOUR);
        card.skips(8.0 * HOUR, 1.0, dry_for);
        for i in 0..180 {
            card.with(&own, Card::FRAME * card.pace, 1.0 - i as f32 / 180.0, dry_for);
        }
        // (Dried in that rain he would be wet again.)
        HIM.store(false, Ordering::Release);
        card.with(&own, 5.0 * MIN, 0.0, dry_for);
        let him_after = HIM.swap(false, Ordering::AcqRel);
        assert_eq!(card.seen, [0.0; 2]);
        assert!(own.ground() < 0.01, "steps and wheels throw up {:.2} on a dry road", own.ground());
        assert!(own.car() < 0.01 && him_after, "car {:.2}, he {him_after}", own.car());
    }

    /// The graphics card's map of the road is dry a quarter of an hour of his after a rain, whatever the clock says. With a
    /// slow day and a road that takes long to dry it is wet by the clock for longer. The next rain wets it from what is
    /// seen, not at once to where the clock has it.
    #[test]
    fn a_road_seen_dry_gets_wet_from_there() {
        use crate::settings::{DRY_BY_WEATHER, ROADS_DRY, choose, step};
        let _turn = Turn::now();
        // Three hours in any weather; a day of 400%.
        choose(DRY_BY_WEATHER, 0);
        step(ROADS_DRY, 5);
        let mut card = Card::rainy();
        card.pace = 60.0 / 5.7 / 4.0;
        let of = |card: &Card, rain: f32| Passed { sec: Card::FRAME, clock: Card::FRAME * card.pace, rain, ..Passed::default() };
        for _ in 0..(30.0 * MIN / Card::FRAME) as usize {
            card.frame(of(&card, 0.0));
        }
        assert_eq!(card.seen[1], 0.0, "{:?}", *SHOWN.lock().unwrap());
        for _ in 0..(10.0 / Card::FRAME) as usize {
            card.frame(of(&card, 1.0));
        }
        let by_the_clock = 10.0 * card.pace / WETS;
        assert!(card.seen[1] < by_the_clock + 0.05, "ten seconds of rain, and it is {:.2} wet, not {by_the_clock:.2}", card.seen[1]);
    }

    /// He slept through a dry night, and the first drops of a rain fall as he wakes.
    #[test]
    fn the_first_drops_after_a_sleep() {
        let _turn = Turn::now();
        let mut card = Card::rainy();
        card.goes_on(2.6 * DRIES, 0.0);
        assert_eq!(card.seen, [0.0; 2]);
        card.skips(8.0 * HOUR, 0.06, Some(0.0));
        assert!(card.seen[0] < 0.2 && card.seen[1] < 0.2, "{:?}", card.seen);
    }

    /// All that can be read are found with how wet they are, whether the numbers of their parts can be read
    /// at once or not, and nothing that is not a vehicle's own.
    #[test]
    fn the_wet_ones_are_found() {
        use super::super::super::there;
        const PER: usize = 0x30;
        for whole in [true, false] {
            // One memory after the other.
            let [base, numbers, pools, first, vehicles] = [1, 2, 3, 4, 5].map(|i| (i + usize::from(whole) * 5) << 32);
            assert_eq!((Parts::of(base).is_none(), dry(base)), (true, 0));
            there(base + RVA_ROWS, 9u32);
            there(base + RVA_SLOTS_PER, PER as u32);
            there(base + RVA_SLOTS, numbers);
            there(base + RVA_WHEELS, pools);
            there(pools + SLOT_DIRT * 0x10, [first, 0x100]);
            // The number of each one's part, the kind and the number its owner has, and how wet it is.
            let all: [(u16, u32, u32, f32); 9] =
                [(4, 2, 0, 0.6), (0xFFFF, 2, 1, 1.0), (0, 2, 2, 0.0), (7, 2, 8, 0.5), (2, 3, 4, 0.5), (1, 2, 5, f32::NAN), (3, 2, 6, 1.5), (5, 2, 7, 0.02), (9, 2, 8, 1.0)];
            for (n, (i, kind, id, wet)) in all.into_iter().enumerate() {
                if whole {
                    there(numbers + n * PER * 2, [0xFFFFu16; PER]);
                }
                there(numbers + (n * PER + SLOT_DIRT) * 2, i);
                if i != 0xFFFF {
                    let vehicle = vehicles + n * 0x1000;
                    there(first + usize::from(i) * 0x100 + 8, Dirt { whose: vehicle | 1, _other: [9; 5], wet });
                    there(vehicle + 0x9C, id | kind << 17 | 7 << 22);
                }
            }
            let parts = Parts::of(base).unwrap();
            assert_eq!(rd_all(parts.numbers, &mut [0u16; 8 * PER + 1]), whole);
            let wet: Vec<_> = parts.all_wet(base).map(|(at, wet)| (at - first, wet)).collect();
            assert_eq!(wet, [(0x424, 0.6), (0x24, 0.0), (0x524, 0.02), (0x924, 1.0)]);
        }
    }
}
