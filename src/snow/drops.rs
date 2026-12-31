//! What the shaders know of a flake: how it looks, and what it does where it lands.
//!
//! The game has no snow of its own that falls. The part of its rain it calls snow is hail (the
//! kind's name is "hail_drop"), so a flake does as hail does: it jumps up again with 0.15 to 0.30
//! of its speed, until it is slower than 0.6 m/s and lies still. The shaders go by a copy of the
//! game's numbers of each kind. While our snow falls the hail's say otherwise there: a flake is
//! gone where it lands, as a drop of rain is, and nothing comes of it. Without any speed left it
//! would lie still for the rest of its life instead, and hang in the air once the car under it
//! drives off. When the last flakes are down the game's own numbers are back, as its own hail is
//! to jump.
//!
//! And a flake glows, or it would be black where neither the sun nor the bright sky around it lights
//! it, as after sunset: the flake shader knows of no other light, while the snow on the ground still
//! has that of the whole sky. How much is said in the hail's colour, which the shaders have no other
//! use for: a drop of hail lets all light through ([`glow`]). And its second number says how red a
//! flake of blood is ([`super::blood`]).
//!
//! The game makes that copy once with each world and then only reads it. But what is there is
//! looked at every half second all the same: if it is not ours it is put in again, and the log
//! says so.

use super::flakes::Mem;

/// One kind's numbers in the copy.
pub(super) const RECORD: usize = 0x110;
pub(super) type Record = [u32; RECORD / 4];

/// Puts words in the flakes' numbers (where, what) and gives all of them as they are then. None:
/// they are not there, or not as known.
pub(super) type Io<'a> = &'a dyn Fn(&[(usize, u32)]) -> Option<Record>;

/// Which kind comes of it where it lands (-1: none).
const COMES: usize = 0x00;
/// How deep the box is they fall in ([`super::flakes`]).
pub(super) const DEPTH: usize = 0x40;
const COLOUR: usize = 0x98;
const RED: usize = COLOUR + 4;
/// What it does, a bit each. This one: it jumps where it lands.
const DOES: usize = 0xE4;
const JUMPS: u32 = 0x10;
/// The rest of what the game's hail does, and how much of its speed a jump leaves it: from, to,
/// and the square of the speed below which it lies still.
const DOES_ELSE: u32 = 8;
const LEAVES: usize = 0xFC;
const HAIL: [f32; 3] = [0.15, 0.3, 0.36];

/// Where the sun is, as the game works it out each frame: a direction, the third number is up. Cars
/// put their lights on by that, the first at 0.045 and all by -0.02.
pub(super) const RVA_SUN: usize = 0x861_7FD0;
/// How much a flake glows by the sun's height: as many times as by day, in between in proportion.
/// It is to be a little less bright than the snow on the ground. That was 0.11 of white at -0.11
/// (6 degrees under the horizon, in rain), and 0.02 in a night without lamps; the glow by day is
/// 0.01. From the one to the other it gets dark as it does in nature: that much is a guess.
const GLOWS: [(f32, f32); 8] =
    [(-0.21, 1.0), (-0.18, 1.6), (-0.157, 2.3), (-0.139, 3.5), (-0.122, 6.0), (-0.11, 8.0), (-0.02, 8.0), (0.045, 1.0)];

fn float(r: &Record, at: usize) -> f32 {
    f32::from_bits(r[at / 4])
}

/// Whether what it does where it lands is the hail's, as the game has it.
fn hail(r: &Record) -> bool {
    r[DOES / 4] == JUMPS | DOES_ELSE && (0..3).all(|i| (float(r, LEAVES + i * 4) - HAIL[i]).abs() < 1.0e-3)
}

/// What is put in at `at` for a flake that glows so much, of blood or not.
fn flake(at: usize, glow: f32, blood: bool) -> u32 {
    match at {
        DOES => DOES_ELSE,
        COMES => u32::MAX,
        RED if blood => super::blood::FLAKES.to_bits(),
        _ => glow.to_bits(),
    }
}

/// A flake that glows so much, made of the hail as the game has it: it is gone where it lands. None: that is not as
/// known.
pub(super) fn flake_of(is: &Record, glow: f32) -> Option<Record> {
    let mut to = *is;
    [COLOUR, COLOUR + 4, COLOUR + 8, DOES, COMES].iter().for_each(|at| to[at / 4] = flake(*at, glow, false));
    hail(is).then_some(to)
}

/// Whether only the glow goes by what is there.
pub(super) fn glows_by(at: usize) -> bool {
    (COLOUR..COLOUR + 12).contains(&at)
}

/// How high the sun is, from 1 straight above to -1. None: that is not known yet.
fn sun(base: usize, m: &Mem) -> Option<f32> {
    let [x, y, z] = [0, 4, 8].map(|i| m.float(base + RVA_SUN + i).unwrap_or(0.0));
    ((x * x + y * y + z * z - 1.0).abs() < 0.01).then_some(z)
}

/// How much a flake is to glow now: 1 by day.
pub(super) fn glow(base: usize, m: &Mem) -> f32 {
    sun(base, m).map_or(1.0, glows)
}

fn glows(up: f32) -> f32 {
    let next = GLOWS.iter().position(|g| up < g.0).unwrap_or(GLOWS.len());
    let of = |i: usize| GLOWS[i.min(GLOWS.len() - 1)];
    let ((from, a), (to, b)) = (of(next.saturating_sub(1)), of(next));
    let by = if to > from { ((up - from) / (to - from)).clamp(0.0, 1.0) } else { 0.0 };
    // In steps nobody sees, so that it is not another at every look.
    ((a + (b - a) * by) * 32.0).round() / 32.0
}

/// The numbers that count here, for the log.
fn said(r: &Record) -> String {
    let f = |at: usize| float(r, at);
    format!(
        "colour {:.2} {:.2} {:.2}, {:.1} m deep, where it lands {:#x} {} ({:.2} to {:.2}, {:.2})",
        f(COLOUR), f(COLOUR + 4), f(COLOUR + 8), f(DEPTH), r[DOES / 4], r[COMES / 4] as i32, f(LEAVES), f(LEAVES + 4), f(LEAVES + 8)
    )
}

#[derive(Default)]
pub(super) struct Drops {
    /// The game's own numbers where ours are in, and ours: (where, what).
    own: Vec<(usize, u32)>,
    ours: Vec<(usize, u32)>,
    /// How often ours were not there any more, and how often in a row they did not stay.
    lost: u32,
    failed: u32,
}

impl Drops {
    /// At each look. `falls`: our snow does. `last`: no more of it comes, but its last flakes are
    /// still in the air. `depth`: how deep the box has to be, where that is ours. `glow`: [`glow`], and
    /// whether they are blood.
    pub(super) fn keep(&mut self, falls: bool, last: bool, depth: Option<f32>, (glow, blood): (f32, bool), io: Io) {
        if self.own.is_empty() && !falls {
            return;
        }
        let Some(is) = io(&[]) else { return self.fails("not there, or not as known") };
        if !falls && !last {
            // The game's own again, only where ours still are.
            let back: Vec<(usize, u32)> = self.own.iter().copied().filter(|(at, _)| self.ours.contains(&(*at, is[at / 4]))).collect();
            match stays(io, &back) {
                Some(now) => {
                    self.own.clear();
                    self.ours.clear();
                    self.failed = 0;
                    tracing::info!("snow: the shaders have the game's own hail again: {}", said(&now));
                }
                None => self.fails("written to"),
            }
            return;
        }
        let first = self.own.is_empty();
        if first {
            let mut ours = vec![COLOUR, COLOUR + 4, COLOUR + 8];
            if hail(&is) {
                ours.extend([DOES, COMES]);
            } else {
                tracing::warn!("snow: what hail does where it lands is not as known, and is left: {}", said(&is));
            }
            self.own = ours.into_iter().map(|at| (at, is[at / 4])).collect();
        }
        let depth = depth.map(|d| (DEPTH, d.to_bits()));
        let other = |(at, v): &(usize, u32)| is[at / 4] != *v;
        let lost = self.failed == 0 && self.ours.iter().chain(depth.iter().filter(|_| !first)).any(other);
        self.ours = self.own.iter().map(|(at, _)| (*at, flake(*at, glow, blood))).collect();
        let put: Vec<(usize, u32)> = self.ours.iter().copied().chain(depth).filter(other).collect();
        if first {
            tracing::info!("snow: the shaders had the game's hail: {}", said(&is));
        } else if lost {
            self.lost += 1;
            if self.lost <= 20 || self.lost.is_multiple_of(100) {
                tracing::warn!("snow: the shaders have not our flakes any more (time {}), put in again: {}", self.lost, said(&is));
            }
        }
        match if put.is_empty() { Some(is) } else { stays(io, &put) } {
            // Not for each step of the glow.
            Some(now) if first || lost || self.failed != 0 => {
                self.failed = 0;
                tracing::info!("snow: the shaders have our flakes: {}", said(&now));
            }
            Some(_) => {}
            None => self.fails("written to"),
        }
    }

    /// Whether nothing of ours is there.
    pub(super) fn rests(&self) -> bool {
        self.own.is_empty()
    }

    /// Tried again at every look, said once a minute.
    fn fails(&mut self, how: &str) {
        if self.failed.is_multiple_of(120) {
            tracing::warn!("snow: the shaders' numbers of the flakes cannot be {how}");
        }
        self.failed += 1;
    }

}

/// Puts them in; all as it is then, where they stay.
fn stays(io: Io, put: &[(usize, u32)]) -> Option<Record> {
    io(put).filter(|now| put.iter().all(|(at, v)| now[at / 4] == *v))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// The shaders' copy, as the game makes it; whether it can be written, and how often it was.
    struct Copy {
        is: RefCell<Record>,
        takes: Cell<bool>,
        puts: Cell<u32>,
    }

    fn own() -> Record {
        let mut r = [0; RECORD / 4];
        for (at, v) in [(COLOUR, 1.0), (COLOUR + 4, 1.0), (COLOUR + 8, 1.0), (DEPTH, 27.0), (LEAVES, 0.15), (LEAVES + 4, 0.3), (LEAVES + 8, 0.6 * 0.6f32)] {
            r[at / 4] = v.to_bits();
        }
        r[DOES / 4] = 0x18;
        r[COMES / 4] = 7;
        r
    }

    impl Copy {
        fn new() -> Copy {
            Copy { is: RefCell::new(own()), takes: Cell::new(true), puts: Cell::new(0) }
        }
        fn look(&self, d: &mut Drops, falls: bool, last: bool, depth: Option<f32>) -> Record {
            self.look_at(d, falls, last, depth, 2.0)
        }
        fn look_at(&self, d: &mut Drops, falls: bool, last: bool, depth: Option<f32>, glow: f32) -> Record {
            self.look_as(d, falls, last, depth, (glow, false))
        }
        fn look_as(&self, d: &mut Drops, falls: bool, last: bool, depth: Option<f32>, looks: (f32, bool)) -> Record {
            d.keep(falls, last, depth, looks, &|put| {
                let mut is = self.is.borrow_mut();
                if self.takes.get() {
                    put.iter().for_each(|(at, v)| is[at / 4] = *v);
                }
                self.puts.set(self.puts.get() + u32::from(!put.is_empty()));
                Some(*is)
            });
            *self.is.borrow()
        }
    }

    fn is_flake(r: &Record) -> bool {
        (0..3).all(|i| float(r, COLOUR + i * 4) == 2.0) && r[DOES / 4] == 8 && r[COMES / 4] == u32::MAX
    }

    /// While our snow and its last flakes fall they are gone where they land. After that, and
    /// before any fell, the game's hail is its own, to the last bit.
    #[test]
    fn flakes_do_not_jump_and_the_games_hail_does() {
        let (copy, mut d) = (Copy::new(), Drops::default());
        assert_eq!(copy.look(&mut d, false, true, None), own(), "the game's own hail");
        for _ in 0..3 {
            let is = copy.look(&mut d, true, false, None);
            assert!(is_flake(&is) && copy.puts.get() == 1, "{}", said(&is));
            assert_eq!(is.iter().zip(own()).filter(|(a, b)| **a != *b).count(), 5);
        }
        assert!(is_flake(&copy.look(&mut d, false, true, None)));
        for _ in 0..2 {
            assert_eq!((copy.look(&mut d, false, false, None), copy.puts.get()), (own(), 2));
        }
        // And on again.
        assert!(is_flake(&copy.look(&mut d, true, false, None)));
        assert_eq!(copy.look(&mut d, false, false, None), own());
    }

    /// Whatever else is there at a look, a copy made anew or one number of it, is ours again.
    #[test]
    fn what_is_not_ours_is_put_in_again() {
        let (copy, mut d) = (Copy::new(), Drops::default());
        let deep = Some(42.9);
        copy.is.borrow_mut()[DEPTH / 4] = 42.9f32.to_bits();
        let ours = copy.look(&mut d, true, false, deep);
        let anew = own();
        for at in [COLOUR, COLOUR + 8, DOES, COMES, DEPTH] {
            copy.is.borrow_mut()[at / 4] = anew[at / 4];
            assert_eq!(copy.look(&mut d, true, false, deep), ours, "{at:#x}");
        }
        *copy.is.borrow_mut() = anew;
        assert_eq!((copy.look(&mut d, true, false, deep), d.lost), (ours, 6));
        assert_eq!((copy.look(&mut d, true, false, deep), d.lost, copy.puts.get()), (ours, 6, 7));
        // What somebody else put in is left when ours goes.
        copy.is.borrow_mut()[COLOUR / 4] = 9.0f32.to_bits();
        let is = copy.look(&mut d, false, false, None);
        assert!(float(&is, COLOUR) == 9.0 && is[DOES / 4] == 0x18 && is[COMES / 4] == 7 && float(&is, COLOUR + 4) == 1.0);
    }

    /// Where it cannot be written it is tried at each look, and goes in as soon as it can.
    #[test]
    fn it_is_tried_until_it_stays() {
        let (copy, mut d) = (Copy::new(), Drops::default());
        copy.takes.set(false);
        for i in 1..=5 {
            assert_eq!((copy.look(&mut d, true, false, None), copy.puts.get(), d.failed), (own(), i, i));
        }
        copy.takes.set(true);
        assert!(is_flake(&copy.look(&mut d, true, false, None)) && d.failed == 0 && d.lost == 0);
        copy.takes.set(false);
        assert!(is_flake(&copy.look(&mut d, false, false, None)) && d.failed == 1);
        copy.takes.set(true);
        assert_eq!((copy.look(&mut d, false, false, None), d.failed), (own(), 0));
        // Not there at all: nothing is lost by it.
        let mut d = Drops::default();
        d.keep(true, false, None, (1.0, false), &|_| None);
        assert!(d.own.is_empty() && d.failed == 1);
    }

    /// Hail that is not the one known keeps what it does; only the colour is ours.
    #[test]
    fn another_hail_is_left_to_jump() {
        for (at, v) in [(DOES, 0x10), (DOES, 0x08), (LEAVES, 0.2f32.to_bits()), (LEAVES + 8, f32::NAN.to_bits())] {
            let (copy, mut d) = (Copy::new(), Drops::default());
            copy.is.borrow_mut()[at / 4] = v;
            let before = *copy.is.borrow();
            let is = copy.look(&mut d, true, false, None);
            assert!(float(&is, COLOUR) == 2.0 && [DOES, COMES, LEAVES, LEAVES + 8].iter().all(|at| is[at / 4] == before[at / 4]), "{at:#x}");
            assert_eq!(copy.look(&mut d, false, false, None), before);
        }
    }

    /// With each other glow it is put in, which is nothing lost; by day the colour is the game's own.
    #[test]
    fn the_glow_goes_with_the_light() {
        let (copy, mut d) = (Copy::new(), Drops::default());
        for (i, glow) in [1.0, 1.0, 1.5, 8.0, 8.0, 1.0].into_iter().enumerate() {
            let is = copy.look_at(&mut d, true, false, None, glow);
            assert!((0..3).all(|i| float(&is, COLOUR + i * 4) == glow) && is[DOES / 4] == 8 && d.lost == 0, "{i}");
        }
        assert_eq!(copy.puts.get(), 4, "without a change nothing is put in");
        copy.look_at(&mut d, true, false, None, 4.0);
        // Another's number is lost, whatever the glow is to be next.
        copy.is.borrow_mut()[COLOUR / 4] = 1.0f32.to_bits();
        assert!(float(&copy.look_at(&mut d, true, false, None, 3.0), COLOUR) == 3.0 && d.lost == 1);
        assert_eq!(copy.look_at(&mut d, false, false, None, 1.0), own());
    }

    /// Red is one number of theirs, below 0, and gone with the next look where it is not chosen.
    #[test]
    fn a_flake_of_blood_is_another_only_in_one_number() {
        let (copy, mut d) = (Copy::new(), Drops::default());
        let white = copy.look_as(&mut d, true, false, None, (2.0, false));
        let red = copy.look_as(&mut d, true, false, None, (2.0, true));
        assert!(is_flake(&white) && (-1.0..-0.5).contains(&float(&red, RED)) && d.lost == 0);
        assert_eq!(white.iter().zip(red).filter(|(a, b)| **a != *b).count(), 1);
        assert_eq!((copy.look_as(&mut d, true, false, None, (2.0, false)), d.lost), (white, 0));
        copy.look_as(&mut d, true, false, None, (2.0, true));
        assert_eq!(copy.look(&mut d, false, false, None), own());
    }

    /// 1 by day to the bit, most while the sun is just under the horizon, 1 again at night, and
    /// never a jump.
    #[test]
    fn it_glows_at_dusk_and_dawn() {
        for up in [1.0, 0.5, 0.1, 0.045, -0.21, -0.3, -0.9, f32::NAN] {
            assert_eq!(glows(up).to_bits(), 1.0f32.to_bits(), "{up}");
        }
        assert!([-0.02, -0.05, -0.0955, -0.11].iter().all(|up| glows(*up) == 8.0));
        let all: Vec<f32> = (-1000..=1000).map(|i| glows(i as f32 * 0.001)).collect();
        assert!(all.windows(2).all(|w| (w[0] - w[1]).abs() < 0.25) && all.iter().all(|g| (1.0..=8.0).contains(g)), "{all:?}");
        assert!((glows(-0.148) - 2.9).abs() < 0.05 && (glows(0.0125) - 4.5).abs() < 0.05);
        // The sun's place is a direction, or not known.
        let at = |v: [f32; 3]| {
            let read = |at: usize| v.get(at.wrapping_sub(RVA_SUN) / 4).map(|x| x.to_bits());
            glow(0, &Mem { read: &read, write: &|_, _| false, byte: &|_, _| false })
        };
        assert_eq!([[0.6, 0.0, 0.8], [0.995, 0.0, -0.1], [0.0; 3], [f32::NAN; 3]].map(at), [1.0, 8.0, 1.0, 1.0]);
    }
}
