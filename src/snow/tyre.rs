//! What a tyre of the player's is like on the snow, beyond how much of its hold that takes ([`super::grip`]).
//!
//! The game knows a kind of tyre by two curves, one for roads and one for soft ground. Each says at which slip the tyre holds best, from which on it only slides, and
//! how well it holds at either. On snow all of that is different: a tyre holds best at a far larger slip there, and lets go little by little. Loose snow piles up
//! before one that slides, so that it holds nearly as well as at its best, and it holds a wheel up as sand does. Snow that is pressed does neither, and is
//! smoother. So on snow a wheel of the player's goes by a curve of its own ([`CURVES`]). Where a part of the ground is seen that lies between the one the ground
//! gives it and the one of the snow, so nothing jumps as a wheel gets from one to the other.
//!
//! What lies below the snow counts for little: a snowy lawn holds a tyre as a snowy street does. With one side on either, a car whose tyres held less on the one, and
//! were held up more there, would turn to that side and slide.
//!
//! What kind of tyre it is counts, too. The game says of each how much soft ground does to it: one made for that loses less on snow, as a winter tyre does.
//!
//! All that is worked out here from numbers alone ([`Tyre::on`]). [`put`] reads and writes them, in the game's own thread.

use std::sync::atomic::{AtomicU32, Ordering};

use super::rd;
use super::skids::Code;

/// Of a wheel: its tyre, and what its model says of that (0: nothing).
const TYRE: usize = 0xAE0;
const MODELS: usize = 0x1178;
/// Of a tyre: its kind; the curve it goes by; how well it holds at most and as it slides, as a part of what that curve says; how much the ground holds it up, by four
/// numbers that are added to its own; and the tangents of the angles at which it holds best and from which on it slides.
const KIND: usize = 0x00;
const CURVE: usize = 0x08;
const HOLDS: usize = 0x20;
const HOLDS_UP: usize = 0x30;
const ANGLES: usize = 0xD0;
/// Of a kind of tyre: its curves for roads and for soft ground, one after the other, and what soft ground does to it: to how well it holds, and to how much rolling,
/// sinking in and the surface hold it up.
const SOFT_DOES: usize = 0x58;
/// Of what a model says of its tyres: how well they hold at most and as they slide, on roads and then on soft ground, each in place of the curve's own if it is more than 0.
const MODELS_HOLD: usize = 0x24;
/// Of what is known of a step: by how much less soft ground does to the tyres of this vehicle (of 1; less than 0: by how much more).
const LESS: usize = 0x10;
/// The code that uses these: how a wheel's slip goes with the tangents and the curve, and what force comes of it; the curve's two numbers of how well a tyre holds, or
/// the model's; what a wheel has that touches nothing; and the other places that read a wheel's curve.
pub(super) const CODE: [Code; 10] = [
    (0x4EA_9D00, 16, 282, 0x25B6_B5EF_F44A_5E60),
    (0x4EA_9610, 16, 1196, 0x564F_3684_1701_70EF),
    (0x4EA_9B00, 16, 166, 0xA62C_93F4_C05C_1CB5),
    (0x4EA_9BC0, 16, 171, 0xEEF4_3D25_8D2A_302D),
    (0x4EA_A000, 0, 32, 0xC231_D29B_D385_8393),
    (0x4EA_A020, 0, 32, 0xBF2B_6C62_566F_F2F7),
    (0x61_3320, 16, 138, 0x1A56_8C57_5FC0_9AFD),
    (0x518_E83D, 0, 78, 0x7821_9103_74F8_DB0D),
    (0x24F_9FF7, 0, 64, 0xE1FE_2B8B_3DE4_7985),
    (0x51D_619D, 0, 53, 0xD7C4_A0EF_D21B_DE3B),
];

/// A curve as the game has it: the angle (degrees) and the ratio of its slip where a tyre holds best, the two from which on it only slides, how well it holds at
/// either, and a factor along its way and one to its side.
type Curve = [f32; 8];
const BEST: usize = 0;
const SLIDES: usize = 2;
const MOST: usize = 4;
const SLIDING: usize = 5;

/// What soft ground does to the hold of a usual road tyre (of 1). One to which it does less loses that much less on snow, down to the first of these parts; and
/// more at most up to the second.
const USUAL: f32 = 0.9;
const PARTS: [f32; 2] = [0.35, 1.1];
/// A tyre that holds better on soft ground than on roads has at most this much of that on snow, too.
const BETTER: f32 = 1.25;
/// How well it holds at most, against what is left by the choice in the menu: on loose snow, and where that is pressed.
const AT_MOST: [f32; 2] = [1.05, 0.92];
/// It holds as on a road with snow on any ground, but never better than this part of what the ground alone would let it.
const OF_GROUND: f32 = 0.92;
/// How well a tyre that slides holds in loose snow, against one at its best: a soft one and a sharp one ([`Snow::sharp`]). What piles up before a sharp one holds it
/// better than it does while it rolls, so a slide catches itself.
const PILES_UP: [f32; 2] = [0.98, 1.1];
/// By how much larger the slip is there than on roads, as an angle and as a ratio: where the tyre holds best, for a soft and for a sharp one, and from where on it only
/// slides. Neither gets larger than the last two by that. And the second of them is at least so many times the first. (On packed snow a tyre is about half as stiff as
/// on asphalt. With half of the hold that is so where it holds best at nearly the same slip: the sharp one.)
const BEST_WIDER: [[f32; 2]; 2] = [[1.4, 1.7], [1.15, 1.25]];
const SLIDES_WIDER: [f32; 2] = [1.4, 1.3];
const WIDEST: [[f32; 2]; 2] = [[20.0, 0.4], [40.0, 1.2]];
const APART: f32 = 1.5;
/// Loose snow holds a wheel up by these parts of what the game's loose sand does: as it rolls, as it sinks in, and by the two numbers of the surface. (The first of these
/// two goes into the force with the speed, both with the power of 2.5: so that is a little more than half of the force, too.)
const AS_SAND: [f32; 4] = [0.6, 0.6, 0.8, 0.6];

fn mix(a: f32, b: f32, by: f32) -> f32 {
    a + (b - a) * by
}

/// What lies below a wheel, and what the menu says that does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Snow {
    /// How much of the ground is seen (of 1), and how pressed the rest is.
    pub by: f32,
    pub pressed: f32,
    /// What is left of how well a usual tyre holds, on snow and where the ground is seen in it.
    pub left: [f32; 2],
    /// How well a tyre that slides on pressed snow holds, against one that slides on a road.
    pub smooth: f32,
    /// How much of all that counts by now (of 1): the snow is not there at once.
    pub much: f32,
    /// The tyre answers at once, as it does on packed snow in the measurements, and not late and softly.
    pub sharp: bool,
}

/// What a tyre goes by.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Has {
    /// The slip at which it holds best, and from which on it slides: the angle's tangent, and the ratio.
    slips: [[f32; 2]; 2],
    /// How well it holds at most and as it slides, as parts of what its curve says.
    holds: [f32; 2],
    holds_up: [f32; 4],
}

impl Has {
    fn mix(self, to: Has, by: f32) -> Has {
        let of = |i: usize| std::array::from_fn(|k| mix(self.slips[i][k], to.slips[i][k], by));
        Has {
            slips: [of(0), of(1)],
            holds: std::array::from_fn(|i| mix(self.holds[i], to.holds[i], by)),
            holds_up: std::array::from_fn(|i| mix(self.holds_up[i], to.holds_up[i], by)),
        }
    }
}

/// A wheel's tyre, and what the ground gave it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Tyre {
    /// Its curves for roads and for soft ground, with how well the model's tyre holds, and which of them the ground takes.
    curves: [Curve; 2],
    soft: bool,
    /// What soft ground does to it.
    does: [f32; 4],
    has: Has,
}

impl Tyre {
    /// What it goes by on the snow. `sand`: how much loose sand holds a wheel up, for the tyre that does least to and for the one it does most to.
    fn on(&self, snow: Snow, sand: [[f32; 4]; 2]) -> Has {
        let [road, soft] = self.curves;
        let ground = self.curves[usize::from(self.soft)];
        let (loose, part) = (1.0 - snow.pressed, part_of(self.does[0]));
        let of = |a: f32, b: f32| if a > 0.0 && b > 0.0 { a / b } else { 1.0 };
        // The snow decides, not what lies below: with one side on a street and the other on a lawn, both sides hold alike.
        let better = of(soft[MOST], road[MOST]).clamp(1.0, BETTER) * of(road[MOST], ground[MOST]);
        let most = (1.0 - (1.0 - snow.left[0]) * part) * mix(AT_MOST[0], AT_MOST[1], snow.pressed) * better;
        let most = most.min(self.has.holds[0].max(0.0) * OF_GROUND);
        // How well it holds as it slides, against how it does at its best, on this ground and on snow.
        let as_ever = |c: Curve| of(c[SLIDING], c[MOST]).clamp(0.3, 1.0);
        let slides = mix(as_ever(ground).max(PILES_UP[usize::from(snow.sharp)]), as_ever(road) * snow.smooth, snow.pressed);
        let slip = |i: usize, k: usize| {
            let (at, wider) = ([BEST, SLIDES][i] + k, [BEST_WIDER[usize::from(snow.sharp)], SLIDES_WIDER][i][k]);
            (road[at] * wider).min(WIDEST[i][k]).max(if snow.sharp && i == 0 { road[at] } else { road[at].max(soft[at]) })
        };
        let best = [slip(0, 0), slip(0, 1)];
        let slides_from = [0, 1].map(|k| slip(1, k).max(best[k] * APART));
        let tangent = |degrees: f32| degrees.clamp(0.0, 80.0).to_radians().tan();
        let on_snow = Has {
            slips: [[tangent(best[0]), best[1]], [tangent(slides_from[0]), slides_from[1]]],
            holds: [most, most * slides / as_ever(ground)],
            // (One of the two, not both: a wheel in the snow does not sink into the lawn as well.)
            holds_up: std::array::from_fn(|i| self.has.holds_up[i].max(mix(sand[0][i], sand[1][i], self.does[(i + 1).min(3)]) * AS_SAND[i] * loose)),
        };
        let worn = Has { holds: self.has.holds.map(|h| h * snow.left[1]), ..self.has };
        self.has.mix(on_snow.mix(worn, snow.by), snow.much)
    }
}

/// How much loose sand holds a wheel up, as the game's table of materials says it ([`Tyre::on`]). None as long as that is not known.
static SAND: [AtomicU32; 8] = [const { AtomicU32::new(0) }; 8];

pub(super) fn sand_is(v: [[f32; 4]; 2]) {
    SAND.iter().zip(v.as_flattened()).for_each(|(to, v)| to.store(v.to_bits(), Ordering::Relaxed));
}

fn sand() -> [[f32; 4]; 2] {
    [0, 4].map(|from| std::array::from_fn(|i| f32::from_bits(SAND[from + i].load(Ordering::Relaxed))))
}

/// The curves of the player's wheels, one for each. The game reads them as its own, from the next step on, and until it gives the wheel another one.
pub(super) const WHEELS: usize = 32;
const VEHICLES: usize = 2;
#[repr(C, align(32))]
struct Own([AtomicU32; 8]);
static CURVES: [Own; WHEELS * VEHICLES] = [const { Own([const { AtomicU32::new(0) }; 8]) }; WHEELS * VEHICLES];

/// What a wheel has that was just given what the ground does to it; none if it has no kind of tyre or a number is none.
///
/// # Safety
/// The wheel is there and whole, and so is what is known of the step.
unsafe fn read(wheel: usize, step: usize) -> Option<Tyre> {
    let tyre = wheel + TYRE;
    // SAFETY: a tyre has its kind and one of its curves from when the wheel is made, and what the model says stays as long as that.
    unsafe {
        let (kind, curve) = (*((tyre + KIND) as *const usize), *((tyre + CURVE) as *const usize));
        let size = size_of::<Curve>();
        if kind == 0 || curve != kind && curve != kind + size {
            return None;
        }
        let [mut road, mut soft] = *(kind as *const [Curve; 2]);
        let models = *((wheel + MODELS) as *const usize);
        if models != 0 {
            let holds = *((models + MODELS_HOLD) as *const [[f32; 2]; 2]);
            for (c, holds) in [&mut road, &mut soft].into_iter().zip(holds) {
                (0..2).filter(|&i| holds[i] > 0.0).for_each(|i| c[MOST + i] = holds[i]);
            }
        }
        let less = *((step + LESS) as *const f32);
        let does = (*((kind + SOFT_DOES) as *const [f32; 4])).map(|v| if less > 0.0 { (v - less * v).max(0.0) } else { (v + less * (v - 1.0)).min(1.0) });
        let (angles, curves) = (*((tyre + ANGLES) as *const [f32; 2]), [road, soft]);
        let ground = curves[usize::from(curve != kind)];
        let has = Has {
            slips: [[angles[0], ground[BEST + 1]], [angles[1], ground[SLIDES + 1]]],
            holds: *((tyre + HOLDS) as *const [f32; 2]),
            holds_up: *((tyre + HOLDS_UP) as *const [f32; 4]),
        };
        let all = curves.as_flattened().iter().chain(&does).chain(has.slips.as_flattened()).chain(&has.holds).chain(&has.holds_up);
        all.copied().all(f32::is_finite).then_some(Tyre { curves, soft: curve != kind, does, has })
    }
}

/// Which part of what snow takes from a usual tyre's hold it takes from this wheel's.
///
/// # Safety
/// The wheel is there and whole.
pub(super) unsafe fn part(wheel: usize) -> f32 {
    // SAFETY: a tyre has its kind from when the wheel is made.
    let does = unsafe {
        let kind = *((wheel + TYRE + KIND) as *const usize);
        if kind == 0 { USUAL } else { *((kind + SOFT_DOES) as *const f32) }
    };
    if does.is_finite() { part_of(does) } else { 1.0 }
}

fn part_of(does: f32) -> f32 {
    (does / USUAL).clamp(PARTS[0], PARTS[1])
}

/// Gives a wheel of the player's what the snow makes of its tyre, in place of what the ground just gave it. `vehicle` and `number`: which of his vehicles it is on and
/// which of that one's wheels it is. How much is left of how well it held at most (of 1); none, and nothing is changed, if it has no tyre that is known or has no
/// place among [`CURVES`].
///
/// # Safety
/// The wheel is there and whole, no other thread uses it now, and so is what is known of the step.
pub(super) unsafe fn put(wheel: usize, step: usize, [vehicle, number]: [usize; 2], snow: Snow) -> Option<f32> {
    let own = CURVES.get(vehicle * WHEELS + number).filter(|_| number < WHEELS)?;
    // SAFETY: as above.
    let tyre = unsafe { read(wheel, step) }?;
    let to = tyre.on(snow, sand());
    let least = super::grip::LEAST;
    // SAFETY: the same numbers of the same wheel. The curve is a part of this library, which stays.
    unsafe {
        let tyre = wheel + TYRE;
        let mut curve = *(*((tyre + CURVE) as *const usize) as *const Curve);
        [BEST, SLIDES].into_iter().zip(to.slips).for_each(|(at, s)| curve[at + 1] = s[1]);
        own.0.iter().zip(curve).for_each(|(to, v)| to.store(v.to_bits(), Ordering::Release));
        *((tyre + CURVE) as *mut usize) = own.0.as_ptr() as usize;
        *((tyre + ANGLES) as *mut [f32; 2]) = to.slips.map(|s| s[0]);
        *((tyre + HOLDS) as *mut [f32; 2]) = to.holds.map(|h| h.max(least));
        *((tyre + HOLDS_UP) as *mut [f32; 4]) = to.holds_up;
    }
    Some((to.holds[0] / tyre.has.holds[0].max(least)).clamp(0.0, 1.0))
}

/// What the game says of the tyre of a wheel, for the log.
pub(super) fn told(wheel: usize) -> Option<String> {
    let kind = rd::<usize>(wheel + TYRE + KIND)?;
    let ([road, soft], does) = (rd::<[Curve; 2]>(kind)?, rd::<[f32; 4]>(kind + SOFT_DOES)?);
    let of = |c: Curve| {
        format!("best at {:.1} degrees or {:.3}, slides from {:.1} or {:.3}, holds {:.3}/{:.3}, along {:.2}, across {:.2}", c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7])
    };
    let models = rd::<usize>(wheel + MODELS).filter(|m| *m != 0).and_then(|m| rd::<[f32; 4]>(m + MODELS_HOLD));
    let models = models.map_or_else(String::new, |m| format!("; its model's holds {:.3}/{:.3} and {:.3}/{:.3}", m[0], m[1], m[2], m[3]));
    Some(format!("on roads {}; on soft ground {}; that does {does:.2?} to it{models}", of(road), of(soft)))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    const ROAD: Curve = [8.0, 0.1, 22.0, 0.45, 1.6, 1.35, 1.0, 1.0];
    const SOFT: Curve = [12.0, 0.18, 30.0, 0.6, 1.4, 1.25, 1.0, 1.0];
    const SAND: [[f32; 4]; 2] = [[0.0; 4], [0.05, 0.1, 0.02, 0.02]];
    const WORN: Snow = Snow { by: 1.0, pressed: 0.0, left: [0.5, 0.85], smooth: 1.0, much: 1.0, sharp: false };
    const LOOSE: Snow = Snow { by: 0.0, ..WORN };
    const PRESSED: Snow = Snow { pressed: 1.0, ..LOOSE };

    /// A usual tyre on a dry road, or on a lawn.
    fn tyre(soft: bool) -> Tyre {
        let (c, holds) = if soft { (SOFT, 0.773) } else { (ROAD, 0.99) };
        let tangent = |v: f32| v.to_radians().tan();
        let has = Has { slips: [[tangent(c[0]), c[1]], [tangent(c[2]), c[3]]], holds: [holds; 2], holds_up: [0.0; 4] };
        Tyre { curves: [ROAD, SOFT], soft, does: [0.9; 4], has }
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.002
    }

    /// A tyre holds less and at a larger slip on snow. In loose snow one that slides holds nearly as well as at its best, and is held up; pressed snow is as smooth
    /// as the choice says.
    #[test]
    fn snow_has_a_curve_of_its_own() {
        let t = tyre(false);
        let [loose, pressed] = [LOOSE, PRESSED].map(|s| t.on(s, SAND));
        assert!(near(loose.holds[0], 0.5 * 1.05) && near(pressed.holds[0], 0.5 * 0.92), "{loose:?} {pressed:?}");
        let sliding = |h: Has| h.holds[1] * ROAD[SLIDING] / (h.holds[0] * ROAD[MOST]);
        assert!(near(sliding(loose), 0.98) && near(sliding(pressed), ROAD[SLIDING] / ROAD[MOST]), "{} {}", sliding(loose), sliding(pressed));
        assert!(near(sliding(t.on(Snow { smooth: 0.9, ..PRESSED }, SAND)), 0.9 * ROAD[SLIDING] / ROAD[MOST]));
        // 1.4 times the road's angles, but at least those of soft ground; 1.7 and 1.3 times its ratios.
        let degrees = |v: f32| v.atan().to_degrees();
        assert_eq!(loose.slips, pressed.slips);
        assert!((degrees(loose.slips[0][0]) - 12.0).abs() < 0.01 && (degrees(loose.slips[1][0]) - 30.8).abs() < 0.01, "{:?}", loose.slips);
        assert!(near(loose.slips[0][1], 0.18) && near(loose.slips[1][1], 0.6), "{:?}", loose.slips);
        assert_eq!(pressed.holds_up, [0.0; 4]);
        assert!(loose.holds_up.iter().zip([0.05 * 0.6, 0.1 * 0.6, 0.02 * 0.8, 0.02 * 0.6]).all(|(is, of)| (is - of * 0.9).abs() < 1.0e-5), "{:?}", loose.holds_up);
    }

    /// A sharp one holds best at a slip that is hardly larger than on the road, so it is about half as stiff there, and in loose snow it holds better as it slides.
    #[test]
    fn a_sharp_tyre_answers_at_once() {
        let t = tyre(false);
        let [loose, pressed] = [LOOSE, PRESSED].map(|s| t.on(Snow { sharp: true, ..s }, SAND));
        assert_eq!((loose.slips, loose.holds[0]), (pressed.slips, t.on(LOOSE, SAND).holds[0]));
        assert!((loose.slips[0][0].atan().to_degrees() - 9.2).abs() < 0.01 && near(loose.slips[0][1], 0.125), "{:?}", loose.slips);
        assert_eq!(loose.slips[1], t.on(LOOSE, SAND).slips[1]);
        let stiff = |h: Has| h.holds[0] / h.slips[0][0] / (t.has.holds[0] / t.has.slips[0][0]);
        assert!((0.38..0.5).contains(&stiff(pressed)) && (0.4..0.5).contains(&stiff(loose)), "{} {}", stiff(pressed), stiff(loose));
        let sliding = |h: Has| h.holds[1] * ROAD[SLIDING] / (h.holds[0] * ROAD[MOST]);
        assert!(near(sliding(loose), 1.1) && near(sliding(pressed), ROAD[SLIDING] / ROAD[MOST]), "{} {}", sliding(loose), sliding(pressed));
    }

    /// The snow decides how well a tyre holds, not what lies below: on a lawn it is as on a street, at its best and as it slides, and is held up by the snow or by the
    /// lawn, whichever does more. Only ground that lets it hold hardly at all, as ice does, still counts.
    #[test]
    fn a_snowy_lawn_is_as_a_snowy_street() {
        for snow in [LOOSE, PRESSED, Snow { pressed: 0.5, ..LOOSE }, Snow { sharp: true, ..LOOSE }, Snow { sharp: true, ..PRESSED }] {
            let (street, mut lawn) = (tyre(false), tyre(true));
            lawn.has.holds_up = [0.02, 0.09, 0.03, 0.0];
            let (a, b) = (street.on(snow, SAND), lawn.on(snow, SAND));
            let forces = |h: Has, c: Curve| [h.holds[0] * c[MOST], h.holds[1] * c[SLIDING]];
            assert!(forces(a, ROAD).iter().zip(forces(b, SOFT)).all(|(a, b)| (a / b - 1.0).abs() < 0.03), "{a:?} {b:?}");
            assert_eq!(a.slips, b.slips);
            assert!((0..4).all(|i| b.holds_up[i] == lawn.has.holds_up[i].max(a.holds_up[i])), "{a:?} {b:?}");
        }
        // What is left on it never is more than most of what it had, whatever the choice is.
        let light = tyre(true).on(Snow { left: [0.75, 0.95], ..LOOSE }, SAND);
        assert!(near(light.holds[0], 0.773 * 0.92), "{light:?}");
        let mut ice = tyre(false);
        ice.has.holds = [0.29; 2];
        assert!(near(ice.on(LOOSE, SAND).holds[0], 0.29 * 0.92));
    }

    /// A tyre made for soft ground loses less, and holds better at most by so much where it does so there.
    #[test]
    fn a_tyre_for_soft_ground_loses_less() {
        let of = |does: f32, holds: f32| {
            let mut t = tyre(false);
            (t.does, t.curves[1][MOST]) = ([does; 4], holds);
            t.on(PRESSED, SAND).holds[0] / 0.92
        };
        assert!([(0.9, 0.5), (0.75, 0.5833), (0.45, 0.75), (0.1, 0.825), (1.0, 0.45)].iter().all(|(does, left)| near(of(*does, 1.4), *left)));
        assert!(near(of(0.9, 1.76), 0.55) && near(of(0.9, 4.0), 0.625));
    }

    /// Between snow and ground, loose and pressed snow, and from no snow to all of it, everything goes over evenly.
    #[test]
    fn nothing_jumps() {
        for (soft, sharp) in [(false, false), (true, false), (false, true), (true, true)] {
            let t = tyre(soft);
            let ways: [&dyn Fn(f32) -> Snow; 3] =
                [&|v| Snow { by: v, sharp, ..PRESSED }, &|v| Snow { pressed: v, sharp, ..LOOSE }, &|v| Snow { much: v, sharp, ..LOOSE }];
            for way in ways {
                let all: Vec<Has> = (0..=100).map(|i| t.on(way(i as f32 / 100.0), SAND)).collect();
                let flat = |h: &Has| [h.slips[0][0], h.slips[0][1], h.slips[1][0], h.slips[1][1], h.holds[0], h.holds[1], h.holds_up[0]];
                for w in all.windows(2) {
                    let (a, b) = (flat(&w[0]), flat(&w[1]));
                    assert!((0..7).all(|i| (a[i] - b[i]).abs() < 0.012), "{a:?} {b:?}");
                }
                // It always slides only from a larger slip on than where it holds best.
                assert!(all.iter().all(|h| (0..2).all(|k| h.slips[1][k] > h.slips[0][k] * 1.4)));
            }
            // Where all of the ground is seen it has the ground's own curve, and holds a little less; as the snow begins to count it has all that is the ground's.
            let worn = t.on(WORN, SAND);
            assert_eq!((worn.slips, worn.holds_up), (t.has.slips, t.has.holds_up));
            assert!(near(worn.holds[0], t.has.holds[0] * 0.85));
            assert_eq!(t.on(Snow { much: 0.0, ..LOOSE }, SAND), t.has);
        }
    }

    /// Odd numbers of a kind of tyre give no odd ones: a hold that is not there, or a slip that is larger than any here.
    #[test]
    fn odd_tyres_are_taken_as_they_are() {
        let mut t = tyre(false);
        (t.curves[0][MOST], t.curves[0][SLIDING]) = (0.0, 0.0);
        let h = t.on(PRESSED, SAND);
        assert!(h.holds.iter().all(|v| v.is_finite() && *v > 0.0), "{h:?}");
        let mut t = tyre(false);
        (t.curves[0][BEST], t.curves[0][SLIDES], t.curves[0][SLIDES + 1]) = (35.0, 60.0, 3.0);
        let h = t.on(PRESSED, SAND);
        assert!(near(h.slips[0][0], 35.0f32.to_radians().tan()) && near(h.slips[1][0], 60.0f32.to_radians().tan()) && near(h.slips[1][1], 3.0), "{h:?}");
    }
}
