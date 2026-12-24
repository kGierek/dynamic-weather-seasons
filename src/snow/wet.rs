//! What is wet in the snow, and is not to be.
//!
//! Paint: a car the rain made wet, or that the game puts there wet, dries slowly, and its drops
//! are seen on it in the middle of the snow. While snow lies and it does not rain, none is wet.
//!
//! The ground: in a rain weather the picture has water on it, although what falls is snow
//! ([`Ground`]).

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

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
/// And from how wet on a film of water stands on it (0.5): below, it is only darker for it.
const FILM: usize = 0x60;
const ONE: u16 = 0x3C00;
/// What fills them in; 0: that stays the game's.
static ORIG_FILL: AtomicUsize = AtomicUsize::new(0);
/// No water is to stand on the ground in the picture.
static NO_FILM: AtomicBool = AtomicBool::new(false);
/// The game's `limits`, for a ground with no puddles and never wetter than where the `film` begins:
/// it is nearly as dark then as when all wet. If that is no number from 0 to 1, it is not what it is
/// taken for: a dry ground.
fn no_film(limits: u64, film: u16) -> u64 {
    let film = u64::from(if film <= ONE { film } else { 0 });
    // Such numbers are in the order of their bits.
    let wet = |by: u32| (limits >> by & 0xFFFF).min(film) << by;
    wet(32) | wet(48)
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
        if NO_FILM.load(Ordering::Acquire) {
            limits.write_unaligned(no_film(game, film));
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
}

#[cfg(test)]
mod tests {
    use super::*;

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
