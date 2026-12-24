//! Blood: falling snow and rain that look like it, for whoever wants that in the menu. The snow that
//! lies is white all the same.
//!
//! Only colours change, and all of them are numbers that can be others at any moment of the game:
//! - flakes: their shader takes as much of their green and blue away as the second number of their
//!   colour is below 0 ([`FLAKES`], [`super::drops`]);
//! - rain, and what splashes up where it lands: a drop lets some light through, throws some back and
//!   swallows some, red, green and blue each by a number of its kind ([`red`], put in by [`super::seen`]);
//! - puddles: the same for the water that stands in them, by two numbers of the game's ([`Puddles`]).
//!
//! Where the ground is only wet it is darker, as ever, by one number for all three: no red in that.
//! Nor do drops on cars, windows and the camera have a colour: they only bend the light.

use super::drops::{RECORD, Record};

/// What is to be blood, by the choice in the menu: the falling snow, the rain.
pub(super) fn wanted(choice: u8) -> [bool; 2] {
    [choice & 1 != 0, choice & 2 != 0]
}

/// So much of a flake's green and blue is gone, below 0; of its red two fifths of that.
pub(super) const FLAKES: f32 = -0.96;

/// The kinds of rain by name ("drizzle_drop", "rainstorm_drop", "shower_drop", "thunder_drop").
pub(super) const RAINS: [u32; 4] = [0x349F_6E21, 0xE947_723D, 0x2495_C7B4, 0xF469_8119];
/// What the shaders know of a kind: how much light a drop throws back by the metre, and how much it swallows
/// (red, green, blue), ...
pub(super) const THROWS: usize = 0x78;
pub(super) const SWALLOWS: usize = 0x98;
/// ... how thick it is (m): this, and by its picture (0 to 1) so many times as much more, ...
const THICK: usize = 0xB8;
const THICKER: [usize; 2] = [0x6C, 0xC0];
/// ... and from how solid on a point of it is a grain, lit as one, and no water (1: none is).
const SOLID: usize = 0xD0;
/// How often light is lost over the way through a drop of blood, and how often thrown back: of red
/// some gets through, of the others next to nothing.
const LOST: [f32; 3] = [0.6, 2.6, 2.7];
const BACK: [f32; 3] = [0.55, 0.05, 0.045];
/// A kind that has no thickness (less than the one) gets the other (m), as thin as the others' drops.
pub(super) const THIN: f32 = 1.0e-4;
const SOME: f32 = 0.01;

/// The same for the water in puddles, in the game's settings: how much light it throws back (5 of
/// each), and how much it swallows (none). The graphics card's program for wet ground gets the one,
/// and both together as what is lost: so less than nothing is swallowed where more is to come back.
const RVA_PUDDLES: [usize; 2] = [0x6B4_E0F0, 0x876_F7F0];
const PUDDLES: [[f32; 3]; 2] = [[100.0, 40.0, 32.0], [-55.0, 460.0, 488.0]];

pub(super) fn float(r: &Record, at: usize) -> f32 {
    f32::from_bits(r[at / 4])
}

/// How thick a drop of that kind is for the light, at a middle point of its picture (m).
pub(super) fn thick(own: &Record) -> f32 {
    float(own, THICK) + 0.5 * float(own, THICKER[0]) * float(own, THICKER[1])
}

/// What makes a drop of that kind one of blood: (where, what).
pub(super) fn red(own: &Record) -> Vec<(usize, u32)> {
    let mut to = Vec::new();
    let mut thick = thick(own);
    if thick.is_nan() || thick < THIN {
        thick = SOME;
        to.push((THICK, SOME));
    }
    if float(own, SOLID) < 1.0 {
        to.push((SOLID, 1.0));
    }
    for i in 0..3 {
        to.push((THROWS + i * 4, BACK[i] / thick));
        to.push((SWALLOWS + i * 4, (LOST[i] - BACK[i]) / thick));
    }
    to.into_iter().map(|(at, v)| (at, v.to_bits())).collect()
}

/// Puddles of blood.
#[derive(Default)]
pub(super) struct Puddles {
    /// The game's own, while ours are in.
    own: Option<[[f32; 3]; 2]>,
    refused: bool,
}

impl Puddles {
    /// At each look: `read` and `write` three numbers, where they are.
    pub(super) fn look(&mut self, base: usize, on: bool, read: impl Fn(usize) -> Option<[f32; 3]>, write: impl Fn(usize, [f32; 3]) -> bool) {
        if !on && self.own.is_none() {
            return;
        }
        let [Some(back), Some(gone)] = RVA_PUDDLES.map(|at| read(base + at)) else { return };
        let is = [back, gone];
        // The game's: what is there, but for ours. So another's numbers are left as they are, too.
        let own: [[f32; 3]; 2] = std::array::from_fn(|i| self.own.filter(|_| is[i] == PUDDLES[i]).map_or(is[i], |own| own[i]));
        let to = if on { PUDDLES } else { own };
        let known = own.as_flattened().iter().all(|v| (0.0..=1000.0).contains(v));
        if on && is != to && known {
            self.own = Some(own);
        }
        let done = is == to || (known || !on) && (0..2).all(|i| is[i] == to[i] || write(base + RVA_PUDDLES[i], to[i]));
        if !done {
            if !std::mem::replace(&mut self.refused, true) {
                tracing::warn!("snow: the numbers of the puddles stay as they are: {is:?}");
            }
        } else if !on {
            self.own = None;
            tracing::info!("snow: puddles are water again");
        } else if is != to {
            tracing::info!("snow: puddles are blood; the game's throw {:?} back and swallow {:?}", own[0], own[1]);
        }
    }
}

// How much of a kind's numbers these are: all of them are in there.
const _: () = assert!(SOLID + 4 <= RECORD);

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::sky::joaat;
    use std::cell::{Cell, RefCell};

    const BASE: usize = 0x1_4000_0000;

    /// What the shaders know of a kind with drops so thick and solid, of which nothing comes.
    pub(crate) fn drop(thick: f32, more: [f32; 2], solid: f32) -> Record {
        let mut r = [0; RECORD / 4];
        for (at, v) in [(THICK, thick), (THICKER[0], more[0]), (THICKER[1], more[1]), (SOLID, solid), (THROWS, 1.0), (THROWS + 4, 1.0), (THROWS + 8, 1.0), (SWALLOWS, 5.0)] {
            r[at / 4] = v.to_bits();
        }
        r[..4].fill(u32::MAX);
        r
    }

    #[test]
    fn they_have_their_names() {
        assert_eq!(RAINS, ["drizzle_drop", "rainstorm_drop", "shower_drop", "thunder_drop"].map(joaat));
        assert_eq!([0, 1, 2, 3].map(wanted), [[false; 2], [true, false], [false, true], [true; 2]]);
        let c = &crate::settings::CHOICES[crate::settings::BLOOD];
        assert_eq!((c.choices, c.default), (&["off", "snowfall", "rain", "snowfall and rain"][..], 0));
    }

    /// Of the light that goes through a drop the red is left and little else, whatever the kind.
    #[test]
    fn a_drop_is_red_and_lets_only_red_through() {
        for own in [drop(0.03, [0.5, 0.1], 1.0), drop(0.001, [0.7, -0.001], 1.0), drop(0.0, [0.0; 2], 0.0), drop(f32::NAN, [0.0; 2], 1.0)] {
            let mut is = own;
            red(&own).iter().for_each(|(at, v)| is[at / 4] = *v);
            let f = |at: usize| float(&is, at);
            let thick = f(THICK) + 0.5 * f(THICKER[0]) * f(THICKER[1]);
            let [red, green, blue] = [0, 1, 2].map(|i| {
                let (back, gone) = (f(THROWS + i * 4), f(SWALLOWS + i * 4));
                assert!(back > 0.0 && gone > 0.0);
                let through = (-(back + gone) * thick).exp();
                [through, back / (back + gone) * (1.0 - through)]
            });
            assert!((0.5..0.6).contains(&red[0]) && green[0] < 0.08 && blue[0] < 0.08, "{red:?} {green:?} {blue:?}");
            assert!(red[1] > 0.3 && green[1] < 0.03 && blue[1] < 0.03 && f(SOLID) == 1.0);
            // Nothing else of the kind is touched.
            let mine = |i: usize| [THROWS, SWALLOWS].iter().any(|o| (o / 4..o / 4 + 3).contains(&i)) || [THICK / 4, SOLID / 4].contains(&i);
            assert!((0..own.len()).all(|i| mine(i) || is[i] == own[i]));
        }
    }

    /// The game's own numbers are kept while ours are in, and come back. Others are left alone.
    #[test]
    fn puddles_are_blood_and_water_again() {
        const WATER: [[f32; 3]; 2] = [[5.0; 3], [0.0; 3]];
        let is = RefCell::new(WATER);
        let writes = Cell::new(0);
        let place = |at: usize| RVA_PUDDLES.iter().position(|o| BASE + o == at).unwrap();
        let look = |p: &mut Puddles, on: bool| {
            p.look(BASE, on, |at| Some(is.borrow()[place(at)]), |at, v| {
                is.borrow_mut()[place(at)] = v;
                writes.set(writes.get() + 1);
                true
            });
            *is.borrow()
        };
        let mut p = Puddles::default();
        assert_eq!((look(&mut p, false), look(&mut p, true), look(&mut p, true), writes.get()), (WATER, PUDDLES, PUDDLES, 2));
        // The game put its own in again.
        *is.borrow_mut() = [[6.0; 3], [1.0; 3]];
        assert_eq!((look(&mut p, true), look(&mut p, false), look(&mut p, false)), (PUDDLES, [[6.0; 3], [1.0; 3]], [[6.0; 3], [1.0; 3]]));
        // Only the one of them: the other is still ours, and has its own to go back to.
        *is.borrow_mut() = WATER;
        look(&mut p, true);
        is.borrow_mut()[0] = [7.0; 3];
        assert_eq!((look(&mut p, true), look(&mut p, false)), (PUDDLES, [[7.0; 3], [0.0; 3]]));
        *is.borrow_mut() = [[f32::NAN, 5.0, 5.0], [0.0; 3]];
        assert!(look(&mut p, true)[0][1] == 5.0 && p.refused && p.own.is_none());
        // What the program for wet ground gets: more red comes back than is lost, of the others hardly any.
        let [back, gone] = PUDDLES;
        let all = [0, 1, 2].map(|i| back[i] + gone[i]);
        assert!(all.iter().all(|v| *v > 0.0) && back[0] / all[0] > 2.0 && back[1] / all[1] < 0.1 && back[2] / all[2] < 0.1);
        assert!((-all[1] * 0.01f32).exp() < 0.01 && (-all[0] * 0.01f32).exp() > 0.6, "a puddle of a centimetre");
    }
}
