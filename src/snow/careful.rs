//! How carefully the game's drivers drive on the snow. They do not know of it: they brake and take bends by what the game says of their model on dry or wet ground,
//! however little their tyres hold ([`super::grip`]).
//!
//! The game has three numbers for that in each vehicle, from one of its styles of driving. Scripts can set them, too, and so do some of the drivers' tasks:
//! - Braking. The way that is left to brake counts only so much. At 0.5 a driver begins twice as far before a bend, a stop or a vehicle ahead.
//! - The throttle, which he opens no farther than this.
//! - Bends. The speed he plans for each of them is multiplied by this. Where the road is straight he goes as fast as ever.
//!
//! The way to brake grows as grip gets less, and the speed a bend allows goes with the root of the grip. So with these numbers a driver uses the same part of the grip as on
//! a dry road ([`factors`]).
//!
//! [`put`] gives a vehicle such numbers, and its own ones back once nothing is lost any more. Nothing is kept for that: the game has the numbers of each style, and what was made of them
//! here is known by its value ([`own`]). Numbers that are neither stay as they are.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

use super::skids::{Code, known};

/// The numbers of a style of driving, by which one it is (0: there is none), and the part of a vehicle that has its driver's plans, by the vehicle's id (0: there is
/// none). Both only look that up.
const RVA_STYLE: usize = 0x8A_3DE0;
const RVA_PLANS: usize = 0x4E2_4670;
/// These two; how a style gets into that part, and what the game takes off with something attached to the vehicle; and where the numbers are used for the way ahead: in a
/// bend, before one, and how fast a vehicle may be so far before a slower place.
const CODE: [Code; 7] = [
    (RVA_STYLE, 16, 236, 0x0B83_CA59_06E8_30FF),
    (RVA_PLANS, 16, 59, 0xEC16_C031_620F_80C0),
    (0x8A_3EE0, 0, 494, 0x8FA5_E698_1E73_7909),
    (0x8A_43B0, 0, 45, 0x8C31_40ED_2B5E_CCC3),
    (0x2F_5B16, 0, 54, 0x05C0_BE31_8EA1_5DCB),
    (0x2F_5EFB, 0, 41, 0xDE2F_A834_82D9_D116),
    (0x51A_FD90, 16, 316, 0xEE40_D07F_3BAA_B688),
];
/// Of a vehicle: its id.
const ID: usize = 0x9C;
/// Of that part: the three numbers, which style they are of, and whether something was ever taken off for what is attached ([`ATTACHED`]).
const NUMBERS: usize = 0xCD0;
const STYLE: usize = 0xE78;
const CUT: usize = 0xE84;

/// How much of the way to brake, of the throttle and of the speed in bends counts for a driver.
type Numbers = [f32; 3];
/// The styles that count here: that of ordinary drivers, and those of a pursuit.
const STYLES: [u32; 4] = [0, 2, 3, 10];
/// What a vehicle has before it gets any style, and what a script sets to undo its own.
const PLAIN: Numbers = [1.0; 3];
/// With something attached to the vehicle the game takes this off the first and the last of them, once, whatever they are.
const ATTACHED: f32 = 0.15;

/// On slippery ground a driver uses less of the grip than on a dry road, by this part of what is lost: he does not steer as exactly there.
const WARY: f32 = 0.1;
/// He counts on this much of it at least.
const LEAST: f32 = 0.15;
/// What is left counts in so many steps. So a vehicle's numbers do not change all the time, and there are only so many that can be from here.
const STEPS: u8 = 40;

/// Where the two functions are; 0: they are not known.
static STYLE_OF: AtomicUsize = AtomicUsize::new(0);
static PLANS_OF: AtomicUsize = AtomicUsize::new(0);
/// Whether any vehicle has had other numbers than its own from here.
static ANY: AtomicBool = AtomicBool::new(false);

/// By what the numbers of a vehicle are multiplied that has so much of its grip `left` (of 1). The throttle stays: the drivers ease it themselves as wheels spin, and with less of it a
/// vehicle would be slower where the road is straight, too.
pub(super) fn factors(left: f32) -> Numbers {
    // (What is no number is not less than all of it.)
    let left = if left < 1.0 { left.max(LEAST) } else { 1.0 };
    let wary = 1.0 - WARY * (1.0 - left);
    [left * wary, 1.0, left.sqrt() * wary]
}

/// Which step that is, from none of the grip to all of it.
fn step(left: f32) -> u8 {
    if left < 1.0 { (left.max(0.0) * f32::from(STEPS)).round() as u8 } else { STEPS }
}

fn times(numbers: Numbers, step: u8) -> Numbers {
    let by = factors(f32::from(step) / f32::from(STEPS));
    std::array::from_fn(|i| numbers[i] * by[i])
}

fn attached([brakes, throttle, bends]: Numbers) -> Numbers {
    [brakes - ATTACHED, throttle, bends - ATTACHED]
}

/// The vehicle's own numbers, if those it has `now` are its own or were made of them here. `style`: the numbers of its style, if it has one; `cut`: something may have been taken
/// off for what is attached. None: a script or one of the driver's tasks has set them.
fn own(now: Numbers, style: Option<Numbers>, cut: bool) -> Option<Numbers> {
    let is = |numbers: Numbers| now.map(f32::to_bits) == numbers.map(f32::to_bits);
    style.into_iter().chain([PLAIN]).find_map(|whole| {
        let less = attached(whole);
        (0..=STEPS).rev().find_map(|step| {
            let ours = times(whole, step);
            if is(ours) {
                Some(whole)
            } else {
                // (It was attached before that, or since.)
                (cut && (is(times(less, step)) || is(attached(ours)))).then_some(less)
            }
        })
    })
}

/// Looks for what [`put`] needs, at the start. Without it that does nothing.
pub(super) fn find(base: usize) {
    if known(base, &CODE) {
        STYLE_OF.store(base + RVA_STYLE, Ordering::Release);
        PLANS_OF.store(base + RVA_PLANS, Ordering::Release);
    } else {
        tracing::warn!("snow: it is not known by which numbers the game's drivers drive: they brake and take bends on the snow as on a dry road");
    }
}

/// Whether any vehicle may have other numbers than its own from here.
pub(super) fn any() -> bool {
    ANY.load(Ordering::Relaxed)
}

/// The numbers of the styles that ordinary drivers and the police have, for the log.
pub(super) fn told() -> String {
    let at = STYLE_OF.load(Ordering::Acquire);
    let of = |style: u32| {
        // SAFETY: a function that takes a number, and only looks up what the game loaded at its start.
        let numbers = unsafe {
            let style_of: unsafe extern "C" fn(u32) -> usize = std::mem::transmute(at);
            style_of(style)
        };
        super::rd::<Numbers>(numbers).filter(|_| numbers != 0).map(|n| format!("{style}: {:.2}, {:.2}, {:.2}", n[0], n[1], n[2]))
    };
    if at == 0 { String::new() } else { STYLES.into_iter().filter_map(of).collect::<Vec<_>>().join("; ") }
}

/// Lets the driver of a vehicle go by how much of its grip is `left` (of 1; from all of it on the vehicle has its own numbers). It takes no lock and allocates nothing.
/// Until the first vehicle got other numbers than its own, calls with all of the grip return at once.
///
/// # Safety
/// The vehicle is there and whole, in the game's step over its wheels: the game looks up the same part of it there.
pub(super) unsafe fn put(vehicle: usize, left: f32) {
    let (plans_of, style_of) = (PLANS_OF.load(Ordering::Acquire), STYLE_OF.load(Ordering::Acquire));
    let step = step(left);
    if plans_of == 0 || step == STEPS && !ANY.load(Ordering::Relaxed) {
        return;
    }
    // SAFETY: as above.
    let Some((at, now, own)) = (unsafe { numbers_of(vehicle, plans_of, style_of) }) else { return };
    if step < STEPS {
        ANY.store(true, Ordering::Relaxed);
    }
    let to = times(own, step);
    (0..3).filter(|&i| to[i].to_bits() != now[i].to_bits()).for_each(|i| at[i].store(to[i].to_bits(), Ordering::Relaxed));
}

/// Whether [`put`] counts for the driver of a vehicle: not where a script or one of his tasks has set his numbers.
///
/// # Safety
/// As for [`put`].
pub(super) unsafe fn goes_by_it(vehicle: usize) -> bool {
    let (plans_of, style_of) = (PLANS_OF.load(Ordering::Acquire), STYLE_OF.load(Ordering::Acquire));
    // SAFETY: as above.
    plans_of != 0 && unsafe { numbers_of(vehicle, plans_of, style_of) }.is_some()
}

/// Where the numbers of a vehicle's driver are, what they are now, and its own ones ([`own`]).
///
/// # Safety
/// As for [`put`], and the two functions are those that are known.
unsafe fn numbers_of(vehicle: usize, plans_of: usize, style_of: usize) -> Option<([&'static AtomicU32; 3], Numbers, Numbers)> {
    // SAFETY: both functions are as they are known, take a number and only look something up. What they give is there, and whole. The three numbers are aligned, and the game
    // reads and writes each of them at once, as is done here.
    unsafe {
        let plans_of: unsafe extern "C" fn(u32) -> usize = std::mem::transmute(plans_of);
        let style_of: unsafe extern "C" fn(u32) -> usize = std::mem::transmute(style_of);
        let part = Some(plans_of(*((vehicle + ID) as *const u32))).filter(|part| *part != 0)?;
        let at: [&AtomicU32; 3] = std::array::from_fn(|i| AtomicU32::from_ptr((part + NUMBERS + i * 4) as *mut u32));
        let now = at.map(|n| f32::from_bits(n.load(Ordering::Relaxed)));
        let style = style_of(*((part + STYLE) as *const u32));
        let own = own(now, (style != 0).then(|| *(style as *const Numbers)), *((part + CUT) as *const u8) != 0)?;
        Some((at, now, own))
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::sync::{Mutex, MutexGuard};

    use super::super::there;
    use super::*;

    fn rounded(numbers: Numbers) -> Numbers {
        numbers.map(|v| (v * 1000.0).round() / 1000.0)
    }

    /// What a driver asks of the tyres is never more than they hold, against a dry road, and the less there is the less he asks.
    #[test]
    fn the_less_grip_the_earlier_a_driver_brakes_and_the_slower_he_takes_bends() {
        assert_eq!([0.75, 0.6, 0.5, 0.4].map(|left| rounded(factors(left))), [[0.731, 1.0, 0.844], [0.576, 1.0, 0.744], [0.475, 1.0, 0.672], [0.376, 1.0, 0.595]]);
        let all: Vec<[f32; 2]> = (15..=100).map(|i| i as f32 / 100.0).map(|left| {
            let [brakes, throttle, bends] = factors(left);
            assert!(brakes <= left && bends * bends <= left && brakes > 0.9 * left && throttle == 1.0, "{left}");
            [brakes, bends]
        }).collect();
        assert!(all.windows(2).all(|w| w[0][0] < w[1][0] && w[0][1] < w[1][1]));
        // All of it, more than that, and what is no number: nothing changes. With hardly any he still gets on.
        assert_eq!([1.0, 1.3, f32::INFINITY, f32::NAN].map(factors), [PLAIN; 4]);
        assert_eq!([0.0, -1.0, f32::NEG_INFINITY].map(factors), [factors(LEAST); 3]);
        assert!(factors(LEAST)[0] > 0.1 && factors(LEAST)[2] > 0.3);
        // The parts that the menu leaves are steps of their own.
        assert_eq!([0.75, 0.6, 0.5, 0.4].map(|left| f32::from(step(left)) / f32::from(STEPS)), [0.75, 0.6, 0.5, 0.4]);
        assert_eq!([0.0, -1.0, 0.99, 1.0, 2.0, f32::NAN].map(step), [0, 0, STEPS, STEPS, STEPS, STEPS]);
    }

    /// Two styles as the game could have them, by their numbers, and a third number that has none.
    static THEIRS: [(u32, Numbers); 2] = [(0, [0.85, 0.9, 0.95]), (10, [1.1, 1.0, 1.05])];
    const NO_STYLE: u32 = 0x21;
    unsafe extern "C" fn style_of(number: u32) -> usize {
        THEIRS.iter().find(|s| s.0 == number).map_or(0, |s| s.1.as_ptr() as usize)
    }
    /// The part of the vehicle, and how often it was asked for.
    static PART: AtomicUsize = AtomicUsize::new(0);
    static ASKED: AtomicUsize = AtomicUsize::new(0);
    unsafe extern "C" fn plans_of(id: u32) -> usize {
        assert_eq!(id, 0x4_0007);
        ASKED.fetch_add(1, Ordering::Relaxed);
        PART.load(Ordering::Relaxed)
    }

    #[repr(align(16))]
    struct Bytes([u8; 0x1000]);

    /// A vehicle with that part, and nobody else who uses what is static here.
    pub(in super::super) struct Drives {
        vehicle: Box<Bytes>,
        part: Box<Bytes>,
        _one: MutexGuard<'static, ()>,
    }

    impl Drives {
        pub(in super::super) fn new() -> Drives {
            static ONE: Mutex<()> = Mutex::new(());
            let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
            let mut d = Drives { vehicle: Box::new(Bytes([0; 0x1000])), part: Box::new(Bytes([0; 0x1000])), _one: one };
            d.vehicle.0[ID..ID + 4].copy_from_slice(&0x4_0007u32.to_ne_bytes());
            PART.store(d.part.0.as_ptr() as usize, Ordering::Relaxed);
            PLANS_OF.store(plans_of as *const () as usize, Ordering::Release);
            STYLE_OF.store(style_of as *const () as usize, Ordering::Release);
            ANY.store(false, Ordering::Relaxed);
            ASKED.store(0, Ordering::Relaxed);
            d
        }

        /// As the game or a script writes them.
        pub(in super::super) fn has(&mut self, numbers: Numbers) {
            (0..3).for_each(|i| self.part.0[NUMBERS + i * 4..][..4].copy_from_slice(&numbers[i].to_ne_bytes()));
        }

        /// As the game does it: the style's number and its numbers.
        pub(in super::super) fn style(&mut self, number: u32) -> Numbers {
            let numbers = THEIRS.iter().find(|s| s.0 == number).map_or(PLAIN, |s| s.1);
            self.part.0[STYLE..STYLE + 4].copy_from_slice(&number.to_ne_bytes());
            self.has(numbers);
            numbers
        }

        pub(in super::super) fn numbers(&self) -> Numbers {
            std::array::from_fn(|i| f32::from_ne_bytes(self.part.0[NUMBERS + i * 4..][..4].try_into().unwrap()))
        }

        /// What it has after that, and that nothing else of the part has changed.
        fn put(&mut self, left: f32) -> Numbers {
            let was = self.part.0;
            // SAFETY: a vehicle that is there, with functions that have the same signatures as the game's.
            unsafe { put(self.vehicle.0.as_ptr() as usize, left) };
            let theirs = NUMBERS..NUMBERS + 12;
            assert!((0..was.len()).all(|i| theirs.contains(&i) || self.part.0[i] == was[i]));
            self.numbers()
        }
    }

    impl Drop for Drives {
        fn drop(&mut self) {
            [&PLANS_OF, &STYLE_OF, &PART].iter().for_each(|a| a.store(0, Ordering::Release));
            ANY.store(false, Ordering::Relaxed);
        }
    }

    fn by(numbers: Numbers, left: f32) -> Numbers {
        let by = factors(left);
        [0, 1, 2].map(|i| numbers[i] * by[i])
    }

    /// However often and in whichever order that comes, a vehicle's numbers go by its own ones, and those are the very same at the end.
    #[test]
    fn a_vehicle_gets_its_own_numbers_back() {
        let mut d = Drives::new();
        for number in [0, 10, NO_STYLE] {
            let own = d.style(number);
            for left in [0.5, 0.5, 0.75, 0.4, 0.4, 0.6, 1.0, 1.0, 0.5, 0.0, 1.0] {
                assert_eq!(d.put(left), by(own, left), "style {number}, {left}");
            }
            // Less than half a step changes nothing.
            assert_eq!([0.5, 0.51, 0.49, 0.99, f32::NAN].map(|left| d.put(left)), [by(own, 0.5), by(own, 0.5), by(own, 0.5), own, own]);
        }
    }

    /// What a script or a task of the driver's has set stays, on snow and after it, until the vehicle has the numbers of a style again.
    #[test]
    fn numbers_of_others_stay() {
        let mut d = Drives::new();
        let own = d.style(10);
        // (As the game's own code sets some, and as a script might; the last ones are nearly those from here.)
        let near = by(own, 0.5).map(|v| v * 1.0001);
        for theirs in [[0.8, 1.0, 0.8], [0.75, 1.0, 1.05], [0.5, 0.5, 0.5], [1.2, 1.0, 1.1], [0.0; 3], [f32::NAN, 1.0, 1.0], attached(PLAIN), attached(own), near] {
            assert_ne!(d.put(0.5), d.style(10));
            d.has(theirs);
            for left in [0.5, 0.4, 1.0] {
                assert_eq!(d.put(left).map(f32::to_bits), theirs.map(f32::to_bits), "{left}");
            }
            // The driver's next task gives it its style back.
            assert_eq!((d.style(10), d.put(0.5), d.put(1.0)), (own, by(own, 0.5), own));
        }
        // A script that undoes its own leaves no style's numbers, but 1 for each: these are lessened, and come back.
        assert_eq!(d.put(0.5), by(own, 0.5));
        d.has(PLAIN);
        assert_eq!([0.5, 0.4, 1.0].map(|left| d.put(left)), [by(PLAIN, 0.5), by(PLAIN, 0.4), PLAIN]);
    }

    /// In a pursuit the game changes the style again and again, over what is from here.
    #[test]
    fn another_style_counts_from_then_on() {
        let mut d = Drives::new();
        let first = d.style(0);
        assert_eq!(d.put(0.6), by(first, 0.6));
        let second = d.style(10);
        assert_eq!([0.6, 0.6, 1.0].map(|left| d.put(left)), [by(second, 0.6), by(second, 0.6), second]);
    }

    /// The game takes something off for what is attached, from the vehicle's own numbers or from those from here. It never gives that back, so neither does this.
    #[test]
    fn what_is_attached_still_counts() {
        let mut d = Drives::new();
        let own = d.style(0);
        let less = attached(own);
        assert_eq!(rounded(less), [0.7, 0.9, 0.8]);
        d.has(less);
        d.part.0[CUT] = 1;
        assert_eq!([0.5, 0.75, 1.0].map(|left| d.put(left)), [by(less, 0.5), by(less, 0.75), less]);
        d.style(0);
        let ours = d.put(0.5);
        d.has(attached(ours));
        assert_eq!([0.5, 0.5, 1.0].map(|left| d.put(left)), [by(less, 0.5), by(less, 0.5), less]);
    }

    /// Without snow so far no vehicle is looked at, and one without a driver's plans is left alone.
    #[test]
    fn it_does_nothing_without_need() {
        let mut d = Drives::new();
        let own = d.style(10);
        assert_eq!((d.put(1.0), d.put(f32::NAN), ASKED.load(Ordering::Relaxed)), (own, own, 0));
        assert_eq!((d.put(0.5), d.put(1.0), ASKED.load(Ordering::Relaxed)), (by(own, 0.5), own, 2));
        let part = PART.swap(0, Ordering::Relaxed);
        assert_eq!((d.put(0.5), d.put(1.0)), (own, own));
        PART.store(part, Ordering::Relaxed);
        PLANS_OF.store(0, Ordering::Release);
        assert_eq!(d.put(0.5), own, "the code is not known");
    }

    /// Only the known program is asked.
    #[test]
    fn it_knows_the_functions() {
        let _d = Drives::new();
        const AT: usize = 0x7300_0000_0000;
        PLANS_OF.store(0, Ordering::Release);
        find(AT);
        for (at, from, many, _) in CODE {
            (0..from + many).for_each(|i| there(AT + at + i, 0x56u8));
        }
        find(AT);
        assert_eq!(PLANS_OF.load(Ordering::Acquire), 0);
    }
}
