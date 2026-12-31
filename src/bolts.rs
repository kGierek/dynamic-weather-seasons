//! Lightning and thunder as the weathers of our own have them ([`crate::wonders`]).
//!
//! How often it flashes, and whether that is a bolt or only lights up a cloud, are values of the game's colour cycle ([`crate::colours`]). A bolt at a place of our
//! choice is one call of the game's own ([`strike`]).
//!
//! For each flash the game puts thunder into a list, with how loud it is and when it is to be heard: some moments after the flash, however far off that was. In nature
//! sound takes three seconds for each kilometre: a storm far off flashes in silence, and rumbles long after. So here thunder can be told to take as long as that, to be
//! softer, or not to come at all ([`Thunder`]).

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use crate::snow::fnv1a;

/// The game's function that has a bolt strike at a place; the one that puts the thunder of a flash into the list (how loud, where); what that one calls: when it is to
/// be heard is drawn there, and there it gets into the list. With each how long it is and what its bytes come to ([`fnv1a`]).
const RVA_STRIKE: usize = 0x338_7990;
const RVA_THUNDER: usize = 0x486_06C0;
const STRIKE_CODE: [(usize, usize, u64); 1] = [(RVA_STRIKE, 53, 0x9A98_9388_4EC0_360C)];
const THUNDER_CODE: [(usize, usize, u64); 3] =
    [(RVA_THUNDER, 38, 0x05EF_A76D_74E2_14BA), (0x486_06F0, 141, 0x8B37_9E0D_E8DA_1504), (0x486_07D0, 603, 0xCF12_2948_23BB_2007)];
/// The list: so many, each of so many bytes: its kind, how loud it is (0: there is none), when it is to be heard by the game's clock (ms), and where it was.
const RVA_LIST: usize = 0xAA4_8960;
const MOST: usize = 20;
const LONG: usize = 0x20;
const LOUD: usize = 0x04;
const WHEN: usize = 0x08;
const RVA_CLOCK: usize = 0x9F1_3F40;

/// How fast sound is (m/s). Nobody hears thunder from farther off than the second (m).
const SOUND: f32 = 343.0;
const HEARD: f32 = 20_000.0;

/// What becomes of the thunder of a flash.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Thunder {
    /// As the game has it.
    Own,
    Silent,
    /// It takes as long as sound does from there, and is so many times as loud.
    Real(f32),
}

impl Thunder {
    /// In one number, and back.
    fn packed(self) -> u32 {
        match self {
            Thunder::Own => f32::NAN.to_bits(),
            Thunder::Silent => 0,
            Thunder::Real(loud) => loud.max(0.0).to_bits(),
        }
    }

    fn unpacked(v: u32) -> Thunder {
        match f32::from_bits(v) {
            loud if loud.is_nan() => Thunder::Own,
            loud if loud <= 0.0 => Thunder::Silent,
            loud => Thunder::Real(loud),
        }
    }
}

static BASE: AtomicUsize = AtomicUsize::new(0);
/// What to call for the game's thunder; 0: that is not looked at.
static ORIG: AtomicUsize = AtomicUsize::new(0);
static HOW: AtomicU32 = AtomicU32::new(0x7FC0_0000);

pub(crate) fn set_thunder(how: Thunder) {
    HOW.store(how.packed(), Ordering::Release);
}

#[cfg(test)]
pub(crate) fn thunder() -> Thunder {
    Thunder::unpacked(HOW.load(Ordering::Acquire))
}

/// A place as the game takes one.
#[repr(C, align(16))]
struct Place([f32; 4]);

/// Whether bolts can be asked for.
pub(crate) fn present() -> bool {
    BASE.load(Ordering::Acquire) != 0
}

/// Has a bolt strike there (east, north, up; m), as soon as the last flash is over.
pub(crate) fn strike([x, y, z]: [f32; 3]) {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 || ![x, y, z].iter().all(|v| v.is_finite()) {
        return;
    }
    // SAFETY: the game's own function, known by its code: it notes the place and that a bolt is asked for.
    unsafe {
        let strike: unsafe extern "C" fn(*const Place) = std::mem::transmute(base + RVA_STRIKE);
        strike(&Place([x, y, z, 0.0]));
    }
}

/// Where a bolt is to strike for one who stands at `eye` and looks along `ahead` (east, north): so far to a side of that (as a part of a full turn), and so far off (m).
pub(crate) fn before(eye: [f32; 3], ahead: [f32; 2], turn: f32, far: f32) -> [f32; 3] {
    let long = ahead[0].hypot(ahead[1]);
    let [x, y] = if long > 0.01 { ahead.map(|v| v / long) } else { [0.0, 1.0] };
    let (s, c) = (turn * std::f32::consts::TAU).sin_cos();
    [eye[0] + (x * c - y * s) * far, eye[1] + (x * s + y * c) * far, eye[2]]
}

/// At the start.
///
/// # Safety
/// `base` is where the title of the known build is mapped.
pub(crate) unsafe fn hook(base: usize) {
    // SAFETY: all of them lie inside the title's program.
    let known = |code: &[(usize, usize, u64)]| code.iter().all(|&(at, long, sum)| fnv1a(unsafe { std::slice::from_raw_parts((base + at) as *const u8, long) }) == sum);
    if known(&STRIKE_CODE) {
        BASE.store(base, Ordering::Release);
    }
    let done = if known(&THUNDER_CODE) {
        let at = base + RVA_THUNDER;
        // SAFETY: the start of the function in this build, with the hook's signature.
        unsafe {
            crate::loader::create(at, my_thunder as *const () as usize).and_then(|orig| {
                ORIG.store(orig, Ordering::Release);
                crate::loader::enable(&[at])
            })
        }
    } else {
        Err("other code".to_owned())
    };
    tracing::info!("lightning: bolts {}, thunder {}", if present() { "can be asked for" } else { "are left to the game: other code" }, match done {
        Ok(()) => "can be told how to sound".to_owned(),
        Err(why) => format!("is left as it is: {why}"),
    });
}

/// How long thunder takes from there (ms), and how loud it is still.
fn from_afar(eye: [f32; 3], at: [f32; 3]) -> (i32, f32) {
    let far = (0..3).map(|i| (eye[i] - at[i]).powi(2)).sum::<f32>().sqrt().min(HEARD);
    ((far / SOUND * 1000.0) as i32, (1.0 - far / HEARD).clamp(0.0, 1.0))
}

unsafe extern "C" fn my_thunder(loud: f32, at: *const [f32; 4]) {
    // SAFETY: the game's own function, called as it was; the list is where that puts it.
    unsafe {
        let orig: unsafe extern "C" fn(f32, *const [f32; 4]) = std::mem::transmute(ORIG.load(Ordering::Acquire));
        let times = match Thunder::unpacked(HOW.load(Ordering::Acquire)) {
            Thunder::Own => return orig(loud, at),
            Thunder::Silent => return,
            Thunder::Real(times) => times,
        };
        let base = BASE.load(Ordering::Acquire);
        let Some((eye, there)) = crate::snow::native::eye().zip(crate::snow::native::in_metres(*at)).filter(|_| base != 0) else { return orig(loud, at) };
        // (What the game says is where it leaves the clouds. It reaches down to the ground.)
        let (takes, left) = from_afar(eye, [there[0], there[1], eye[2]]);
        let one = |i: usize| base + RVA_LIST + i * LONG;
        let is = |i: usize| ((one(i) + LOUD) as *const f32).read_volatile() > 0.0;
        let before: [bool; MOST] = std::array::from_fn(is);
        orig((loud * times * left).max(0.01), at);
        let now = ((base + RVA_CLOCK) as *const i32).read_volatile();
        (0..MOST).filter(|&i| !before[i] && is(i)).for_each(|i| ((one(i) + WHEN) as *mut i32).write_volatile(now.wrapping_add(takes)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thunder_fits_in_a_number() {
        for t in [Thunder::Own, Thunder::Silent, Thunder::Real(0.5), Thunder::Real(2.0)] {
            assert_eq!(Thunder::unpacked(t.packed()), t);
        }
        assert_eq!(Thunder::unpacked(HOW.load(Ordering::Relaxed)), Thunder::Own);
    }

    /// Three seconds for a kilometre, softer the farther off it is, and never longer than from where one can hear it.
    #[test]
    fn sound_takes_its_time() {
        let (ms, left) = from_afar([0.0, 0.0, 10.0], [600.0, 800.0, 10.0]);
        assert!((ms - 2915).abs() < 3 && (left - 0.95).abs() < 0.001, "{ms} {left}");
        let (ms, left) = from_afar([0.0; 3], [90_000.0, 0.0, 0.0]);
        assert!(ms < 60_000 && left == 0.0);
    }

    /// Ahead of him, to his side by so much of a turn, and as far off as asked.
    #[test]
    fn a_bolt_strikes_where_he_looks() {
        let at = before([10.0, 20.0, 5.0], [0.0, 2.0], 0.0, 100.0);
        assert!((at[0] - 10.0).abs() < 1.0e-3 && (at[1] - 120.0).abs() < 1.0e-3 && at[2] == 5.0);
        let left = before([0.0; 3], [0.0, 1.0], 0.25, 100.0);
        assert!((left[0] + 100.0).abs() < 1.0e-3 && left[1].abs() < 1.0e-3);
        let none = before([0.0; 3], [0.0; 2], 0.0, 50.0);
        assert!((none[1] - 50.0).abs() < 1.0e-3);
    }
}
