//! How well rain is seen, by the choice in the menu.
//!
//! A drop of the game's is 3 mm wide and lets most of the light through. Of the rest it swallows five times as
//! much as it throws back. So all there is to see of it is a thin line, a little darker than what is behind it,
//! and before something dark there is nothing. Here the drops near the camera are drawn larger, throw more light
//! back and swallow less of it. All of these are numbers of their kind in the shaders' copy ([`Rain`]). The rain
//! farther off is made of the same kind with the same light, and is wider and longer in the picture for it
//! ([`super::showers`]). How much of each a choice gives stands in one place: [`STEPS`].
//!
//! Rain that is blood is so by the same numbers of the same kinds ([`super::blood`]). So one looks after both:
//! what the game had there is kept here, and what is to be there is worked out from that alone, whatever was
//! chosen before. Nothing of ours is ever taken for the game's. While it is blood the colour is the blood's, and
//! only the size goes by the choice.
//!
//! And rain that falls as ever in a game that is slowed ([`Falls`]) is to look like that, too: so its drops are as long
//! as they were before they fell so many times as fast, and are not drawn for slow motion. Splashes are over as soon as ever.

use super::blood::{RAINS, SWALLOWS, THIN, THROWS, float, red, thick};
use super::drops::Record;
use super::flakes::{KIND_LEN, Mem, NEAR_COPY, RISE_COPY, RVA_KINDS};
use super::showers::LONGER;
use crate::settings::{CHOICES, RAIN_SEEN};
use crate::slow::Falls;

/// What a choice makes of the rain.
pub(super) struct Step {
    /// Drops near the camera are drawn so many times as large as they are made, at every distance. (The game's
    /// rainstorm: 0.67 right at the camera, 1 from 3 m on.)
    near: f32,
    /// Those farther off are so many times as wide and as long in the picture as with "low", as far as their
    /// kind is made large enough for it.
    pub(super) wide: f32,
    pub(super) long: f32,
    /// How much light a drop throws back and how much it swallows, by the metre. (The game's rainstorm: 1 and 5.)
    throws: f32,
    swallows: f32,
}

/// The choices after "low", which leaves all as the game has it. A farther drop is a third of a pixel wide then, of
/// a picture 1440 high, and 19 long at the most: of most of them the picture has a dot or nothing. A line needs a pixel
/// of the picture as the game draws it, which is often a smaller one made larger. So these are 1.5 to 1.9 wide, and 42,
/// 62 and 90 long. The light is the same for all: more of it, and drops are lost before a bright sky.
const STEPS: [Step; 3] = [
    Step { near: 1.3, wide: 4.6, long: 2.2, throws: 20.0, swallows: 1.0 },
    Step { near: 1.5, wide: 5.2, long: 3.3, throws: 20.0, swallows: 1.0 },
    Step { near: 1.8, wide: 5.8, long: 4.7, throws: 20.0, swallows: 1.0 },
];

/// The numbers for the light are those of a rainstorm, for whose drops it goes through so much (m). A drop of the
/// drizzle is a hundredth of that and has some hundred times the numbers: with these it would not be seen at
/// all. So each kind gets as many times these as its drops are thinner, and all look the same.
const STORM: f32 = 0.03 + 0.5 * 0.5 * 0.1;

/// What a kind is to have where nothing is to be another than the game has it: water, and "low".
const OWN: (bool, u8) = (false, 0);

/// How many times as wide and as long as all that a drop is drawn while the game stands still: in slow motion that
/// counts in part, at full speed not at all. In the game's rainstorm it is 4 and 0.1, so a streak becomes a round
/// drop. Ours are larger already, and would be pale blobs with that on top.
const STILL: [usize; 2] = [0x108, 0x10C];
const LEAST: f32 = 0.01;

/// What stands there for drops that are so many times as wide and as long as the game's `own`: (where, what). So they
/// are no larger than those in a picture that stands still. `ever`: so much of all that is taken back ([`Falls::ever`]).
pub(super) fn still(own: &Record, by: [f32; 2], ever: f32) -> [(usize, f32); 2] {
    std::array::from_fn(|i| {
        let is = float(own, STILL[i]);
        let still = (is / by[i]).max(LEAST);
        (STILL[i], if is >= LEAST { still + (1.0 - still) * ever } else { is })
    })
}

/// How much longer a drop gets with its speed, for one that falls so many times as fast and is to be as long.
pub(super) fn faster([most, from, by]: [f32; 3], times: f32) -> [f32; 3] {
    [most, from * times, by / times]
}

/// How much longer a drop gets with its speed, where rain is to be seen better: as much as the game's at the most and
/// from the same speed on, but beginning at none. The game's begin at 3 m/s, so in light rain, which falls hardly
/// faster, all are dots. None: this kind has one length.
pub(super) fn soon(own: &Record) -> Option<[f32; 3]> {
    let [most, from, by] = LONGER.map(|at| float(own, at));
    (most > 1.0 && by > 0.0 && from >= 0.0).then(|| [most, 0.0, 1.0 / (from + 1.0 / by)])
}

/// None: all as the game has it.
pub(super) fn step(choice: u8) -> Option<&'static Step> {
    usize::from(choice).checked_sub(1).map(|i| &STEPS[i.min(STEPS.len() - 1)])
}

/// What the menu calls it, for the log.
pub(super) fn word(choice: u8) -> &'static str {
    CHOICES[RAIN_SEEN].choices.get(usize::from(choice)).unwrap_or(&"?")
}

/// What the shaders know of a kind: which others come of it where it lands (-1: none), and how long one is there (from,
/// to, in s).
const COMES: [usize; 4] = [0x00, 0x04, 0x08, 0x0C];
const LIVES: [usize; 2] = [0x20, 0x24];

/// One kind that is looked after: its place in the table, and all the game had there.
struct Kind {
    at: usize,
    /// It falls, and does not only come of what does.
    falls: bool,
    own: Record,
    /// What it has from us (where, what); and whether all of that is there, and nothing else of ours.
    ours: Vec<(usize, u32)>,
    done: bool,
}

/// All kinds of rain, and what comes of them. What the shaders know of each is a copy the game makes once with
/// each world.
#[derive(Default)]
pub(super) struct Rain {
    kinds: Vec<Kind>,
    /// The copy they are in, and what they are made into there: blood or not, and which choice.
    copy: usize,
    is: (bool, u8),
    /// How it falls now, set before each look; and what they were made for.
    pub(super) falls: Falls,
    fell: Falls,
    /// Which of them is looked at next.
    next: usize,
}

impl Rain {
    /// At each look. `to`: whether it is to be blood, and the choice. `copy`: what the shaders' numbers are kept by,
    /// another one with each world. `io`: puts words in those of a kind (where, what), and gives all of them as
    /// they are then.
    pub(super) fn look(&mut self, base: usize, to: (bool, u8), copy: usize, m: &Mem, io: impl Fn(usize, &[(usize, u32)]) -> Option<Record>) {
        if copy != self.copy {
            // Made anew: all is the game's own there.
            *self = Rain { copy, falls: self.falls, ..Rain::default() };
        }
        let falls = self.falls;
        if self.kinds.is_empty() {
            if to != OWN || falls != Falls::PLAIN {
                self.kinds = rains(base, m, &io).unwrap_or_default();
            }
            if self.kinds.is_empty() {
                return;
            }
        }
        let (was, fell) = (std::mem::replace(&mut self.is, to), std::mem::replace(&mut self.fell, falls));
        // Nobody else writes there, as far as is known. But the copy of another world can lie where the last one's did.
        // So those that fall are looked at each time, and of the others one, or all where ours is gone from those.
        let mut all = was != to || fell != falls;
        for kind in self.kinds.iter_mut().filter(|k| k.falls) {
            all |= kind.make(to, falls, &io);
        }
        self.next = (self.next + 1) % self.kinds.len();
        for (_, kind) in self.kinds.iter_mut().enumerate().filter(|(i, k)| !k.falls && (all || !k.done || *i == self.next)) {
            kind.make(to, falls, &io);
        }
        if was != to {
            self.say(was);
        }
        if to == OWN && falls == Falls::PLAIN && self.kinds.iter().all(|k| k.done) {
            self.kinds.clear();
        }
    }

    /// All the game has for that kind; `is`: what is there now.
    pub(super) fn own(&self, kind: usize, is: &Record) -> Record {
        self.kinds.iter().find(|k| k.at == kind).map_or(*is, |k| k.own)
    }

    /// What is another now than it `was`, for the log.
    fn say(&self, was: (bool, u8)) {
        let of = |falls: bool| {
            let all: Vec<&Kind> = self.kinds.iter().filter(|k| k.falls || !falls).collect();
            format!("{} of {} kinds {:?}", all.iter().filter(|k| k.done).count(), all.len(), all.iter().map(|k| k.at).collect::<Vec<_>>())
        };
        match (was.0, self.is.0) {
            (false, true) => tracing::info!("snow: rain is blood: {}", of(false)),
            (true, false) => tracing::info!("snow: rain is water again"),
            _ => {}
        }
        if was.1 != self.is.1 {
            match step(self.is.1) {
                Some(s) => tracing::info!("snow: rain near the camera is seen {}: {}, {} times as large, throws {} back and swallows {}", word(self.is.1), of(true), s.near, s.throws, s.swallows),
                None => tracing::info!("snow: rain near the camera is seen as the game has it again"),
            }
        }
    }
}

impl Kind {
    /// What it is to have that is not the game's own: (where, what).
    fn wanted(&self, (blood, choice): (bool, u8), falls: Falls) -> Vec<(usize, u32)> {
        let mut to = if blood { red(&self.own) } else { Vec::new() };
        let step = step(choice).filter(|_| self.falls);
        if self.falls && (step.is_some() || falls != Falls::PLAIN) {
            let still = still(&self.own, [step.map_or(1.0, |s| s.near); 2], falls.ever);
            let own = || (falls != Falls::PLAIN).then(|| LONGER.map(|at| float(&self.own, at)));
            let long = step.and_then(|_| soon(&self.own)).or_else(own).map(|long| faster(long, falls.times));
            to.extend(still.into_iter().chain(long.into_iter().flat_map(|to| LONGER.into_iter().zip(to))).map(|(at, v)| (at, v.to_bits())));
        } else if falls != Falls::PLAIN {
            to.extend(LIVES.map(|at| (at, (float(&self.own, at) / falls.times).to_bits())));
        }
        if let Some(step) = step {
            to.extend([(NEAR_COPY, step.near), (RISE_COPY, 0.0)].map(|(at, v)| (at, v.to_bits())));
            if !blood {
                let thick = thick(&self.own);
                let by = if thick >= THIN { STORM / thick } else { 1.0 };
                let light = |(at, much): (usize, f32)| [0, 4, 8].map(|i| (at + i, (much * by).to_bits()));
                to.extend([(THROWS, step.throws), (SWALLOWS, step.swallows)].into_iter().flat_map(light));
            }
        }
        to
    }

    /// Puts that in where it is not, and the game's own where ours still is and is not to be any more. What
    /// somebody else put there stays. Whether there was anything to put.
    fn make(&mut self, to: (bool, u8), falls: Falls, io: &impl Fn(usize, &[(usize, u32)]) -> Option<Record>) -> bool {
        let to = self.wanted(to, falls);
        let put: Option<Vec<(usize, u32)>> = io(self.at, &[]).map(|is| {
            let gone = self.ours.iter().filter(|(at, v)| is[at / 4] == *v && to.iter().all(|t| t.0 != *at));
            gone.map(|(at, _)| (*at, self.own[at / 4])).chain(to.iter().copied()).filter(|(at, v)| is[at / 4] != *v).collect()
        });
        let there = |put: &Vec<(usize, u32)>| put.is_empty() || io(self.at, put).is_some_and(|is| put.iter().all(|(at, v)| is[at / 4] == *v));
        self.done = put.as_ref().is_some_and(there);
        if self.done {
            self.ours = to;
        } else {
            // Some of it may be there, beside what was before.
            let more: Vec<_> = to.into_iter().filter(|t| !self.ours.contains(t)).collect();
            self.ours.extend(more);
        }
        put.is_none_or(|put| !put.is_empty())
    }
}

/// The kinds of rain and what comes of them where they land, with nothing of ours in them. None: not all of that
/// can be read now.
fn rains(base: usize, m: &Mem, io: &impl Fn(usize, &[(usize, u32)]) -> Option<Record>) -> Option<Vec<Kind>> {
    let table = m.ptr(base + RVA_KINDS)?;
    let many = m.word(base + RVA_KINDS - 4)?.min(64) as usize;
    let falls = |i: usize| m.word(table + i * KIND_LEN).is_some_and(|name| RAINS.contains(&name));
    let mut all: Vec<Kind> = Vec::new();
    for at in (0..many).filter(|i| falls(*i)) {
        let own = io(at, &[])?;
        let comes = COMES.iter().map(|o| own[o / 4] as usize).filter(|&i| i < many);
        for at in std::iter::once(at).chain(comes) {
            if all.iter().all(|k| k.at != at) {
                all.push(Kind { at, falls: falls(at), own: io(at, &[])?, ours: Vec::new(), done: false });
            }
        }
    }
    Some(all)
}

#[cfg(test)]
mod tests {
    use super::super::blood::tests::drop;
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;

    const BASE: usize = 0x1_4000_0000;
    const TABLE: usize = 0x2000_0000;
    /// What rains, a drizzle and a storm, and hail, and what comes of them: the second has one of the first one's, too.
    const DRIZZLE: usize = 2;
    const RAINSTORM: usize = 5;
    const DROPS: [(usize, u32, [i32; 4]); 3] = [(DRIZZLE, RAINS[0], [7, -1, -1, -1]), (RAINSTORM, RAINS[1], [8, 9, -1, 7]), (4, 0x62F8_544C, [6, -1, -1, -1])];
    const FALLS: [usize; 2] = [DRIZZLE, RAINSTORM];

    /// The shaders' copy with the game's own numbers.
    fn games() -> Vec<Record> {
        let mut is = vec![drop(0.03, [0.5, 0.1], 1.0); 10];
        is[DRIZZLE] = drop(0.001, [0.7, -0.001], 1.0);
        is[8] = drop(0.0, [0.0; 2], 0.0);
        for (at, near, still) in [(DRIZZLE, 1.0f32, [1.0f32, 1.0]), (RAINSTORM, 0.666, [4.0, 0.1])] {
            for (o, v) in [(NEAR_COPY, near), (RISE_COPY, 1.0 / 3.0), (0x108, still[0]), (0x10C, still[1])] {
                is[at][o / 4] = v.to_bits();
            }
        }
        // Only the storm's get longer with their speed.
        LONGER.into_iter().zip([90.0f32, 3.0, 1.0 / 6.3]).for_each(|(o, v)| is[RAINSTORM][o / 4] = v.to_bits());
        for (at, _, comes) in DROPS {
            (0..4).for_each(|i| is[at][COMES[i] / 4] = comes[i] as u32);
        }
        is
    }
    /// One over the speed from which a storm's drops are the longest (m/s).
    fn fast() -> f32 {
        1.0 / (3.0 + 1.0 / (1.0 / 6.3))
    }

    /// The same as it is to be for that.
    fn right((blood, choice): (bool, u8)) -> Vec<Record> {
        let mut is = games();
        for (kind, r) in is.iter_mut().enumerate().filter(|(kind, _)| blood && [2, 5, 7, 8, 9].contains(kind)) {
            red(&games()[kind]).iter().for_each(|(at, v)| r[at / 4] = *v);
        }
        for (kind, step) in FALLS.into_iter().filter_map(|kind| Some((kind, step(choice)?))) {
            let as_thin = if kind == DRIZZLE { STORM / (0.001 - 0.5 * 0.7 * 0.001) } else { 1.0 };
            let light = [0, 4, 8].into_iter().filter(|_| !blood).flat_map(|i| [(THROWS + i, step.throws * as_thin), (SWALLOWS + i, step.swallows * as_thin)]);
            let [wide, long] = if kind == DRIZZLE { [1.0, 1.0] } else { [4.0, 0.1] };
            for (at, v) in light.chain([(NEAR_COPY, step.near), (RISE_COPY, 0.0), (0x108, wide / step.near), (0x10C, long / step.near)]) {
                is[kind][at / 4] = v.to_bits();
            }
            if kind == RAINSTORM {
                [(LONGER[1], 0.0), (LONGER[2], fast())].iter().for_each(|(at, v): &(usize, f32)| is[kind][at / 4] = v.to_bits());
            }
        }
        is
    }

    struct Copy {
        is: RefCell<Vec<Record>>,
        /// How often something was asked, and how often put in.
        asked: Cell<u32>,
        puts: Cell<u32>,
        /// What does not go now: 0 all does, 1 nothing, 2 nothing with one kind, 3 nothing is put in, 4 only the first word is.
        fails: Cell<u32>,
    }

    impl Copy {
        fn new() -> Copy {
            Copy { is: RefCell::new(games()), asked: Cell::new(0), puts: Cell::new(0), fails: Cell::new(0) }
        }
        fn look(&self, r: &mut Rain, to: (bool, u8), copy: usize) {
            let names: HashMap<usize, u32> = DROPS.iter().map(|(at, name, _)| (TABLE + at * KIND_LEN, *name)).collect();
            let read = |at: usize| match at - BASE.min(at) {
                o if o == RVA_KINDS => Some(TABLE as u32),
                o if o == RVA_KINDS + 4 => Some(0),
                o if o == RVA_KINDS - 4 => Some(10),
                _ => Some(names.get(&at).copied().unwrap_or(1)),
            };
            r.look(BASE, to, copy, &Mem { read: &read, write: &|_, _| false, byte: &|_, _| false }, |kind, put| {
                let mut is = self.is.borrow_mut();
                self.asked.set(self.asked.get() + 1);
                let takes = match self.fails.get() {
                    1 => return None,
                    2 if kind == RAINSTORM => return None,
                    3 => 0,
                    4 => 1,
                    _ => put.len(),
                };
                assert!(put.iter().all(|(at, v)| is[kind][at / 4] != *v), "put in anew");
                put.iter().take(takes).for_each(|(at, v)| is[kind][at / 4] = *v);
                self.puts.set(self.puts.get() + u32::from(!put.is_empty()));
                Some(is[kind])
            });
        }
        fn ours(&self) -> Vec<usize> {
            let own = games();
            (0..10).filter(|i| self.is.borrow()[*i] != own[*i]).collect()
        }
    }

    #[test]
    fn the_choices_are_what_the_menu_says() {
        let menu = &CHOICES[RAIN_SEEN];
        assert_eq!((menu.choices, menu.default, menu.choices.len()), (&["low", "normal", "high", "ultra"][..], 1, STEPS.len() + 1));
        assert_eq!([0, 1, 3, 9].map(word), ["low", "normal", "ultra", "?"]);
        assert!(step(0).is_none() && step(1).unwrap().near == STEPS[0].near && step(9).unwrap().near == STEPS[2].near);
        // None is smaller than the one before, nor than the game's own from 3 m on.
        let sizes = |s: &Step| [s.near, s.wide, s.long];
        assert!(sizes(&STEPS[0]).iter().all(|v| *v >= 1.0) && STEPS.windows(2).all(|s| sizes(&s[0]).iter().zip(sizes(&s[1])).all(|(a, b)| *a <= b)));
        assert!(STEPS.iter().all(|s| [s.near, s.wide, s.long, s.throws, s.swallows].iter().all(|v| (0.0..1000.0).contains(v)) && s.throws > 0.0));
        assert_eq!(STORM, thick(&games()[RAINSTORM]), "and the storm's numbers are those of the table");
    }

    /// With "low" not one word is another than the game's, and nothing is even asked.
    #[test]
    fn low_is_the_games_own() {
        let (copy, mut r) = (Copy::new(), Rain::default());
        (1..20).for_each(|t| copy.look(&mut r, OWN, t / 10));
        assert_eq!((copy.asked.get(), copy.ours(), r.kinds.len()), (0, vec![], 0));
        assert_eq!(r.own(RAINSTORM, &games()[RAINSTORM]), games()[RAINSTORM]);
    }

    /// What falls gets the numbers of the choice, in one go; what comes of it, and the hail, are left as they are.
    #[test]
    fn each_choice_gives_its_numbers() {
        for (i, s) in STEPS.iter().enumerate() {
            let (copy, mut r) = (Copy::new(), Rain::default());
            copy.look(&mut r, (false, i as u8 + 1), 1);
            assert_eq!((copy.ours(), copy.puts.get()), (FALLS.to_vec(), 2));
            let (is, own) = (copy.is.borrow().clone(), games());
            let to = [
                (NEAR_COPY, s.near), (RISE_COPY, 0.0), (0x78, s.throws), (0x7C, s.throws), (0x80, s.throws), (0x98, s.swallows), (0x9C, s.swallows), (0xA0, s.swallows),
                (0x108, 4.0 / s.near), (0x10C, 0.1 / s.near), (0x54, 0.0), (0x58, fast()),
            ];
            for at in (0..own[0].len()).map(|i| i * 4) {
                let v = to.iter().find(|t| t.0 == at).map_or(own[RAINSTORM][at / 4], |t| t.1.to_bits());
                assert_eq!(is[RAINSTORM][at / 4], v, "{i} {at:#x}");
            }
            // As much light goes through a thinner drop, and as much is thrown back: that is all there is of its look.
            let light = |r: &Record| [THROWS, SWALLOWS].map(|at| float(r, at) * thick(r));
            let [thin, storm] = FALLS.map(|kind| light(&is[kind]));
            assert!(thin.iter().zip(storm).all(|(a, b)| (a / b - 1.0).abs() < 1.0e-4) && is[DRIZZLE][NEAR_COPY / 4] == s.near.to_bits(), "{thin:?} {storm:?}");
            // For the rain farther off the game's own numbers are still known.
            assert_eq!(FALLS.map(|kind| r.own(kind, &is[kind])), FALLS.map(|kind| own[kind]));
            (0..20).for_each(|_| copy.look(&mut r, (false, i as u8 + 1), 1));
            assert_eq!((copy.is.borrow().clone(), copy.puts.get()), (is, 2), "put in once");
            copy.look(&mut r, OWN, 1);
            assert_eq!((copy.is.borrow().clone(), copy.puts.get(), r.kinds.len()), (own, 4, 0), "to the word");
        }
    }

    /// The longest are as long as ever and from the same speed on, and the slower ones longer than the game's, down to
    /// those that lie still. What has one length keeps it.
    #[test]
    fn in_light_rain_drops_are_longer() {
        let own = games()[RAINSTORM];
        let ([most, from, by], [to_most, to_from, to_by]) = (LONGER.map(|at| float(&own, at)), soon(&own).unwrap());
        let times = |most: f32, from: f32, by: f32, speed: f32| 1.0 + ((speed - from) * by).clamp(0.0, 1.0) * (most - 1.0);
        for speed in [9.3f32, 10.0, 15.0] {
            assert!((times(to_most, to_from, to_by, speed) - times(most, from, by, speed)).abs() < 1.0e-2 && times(most, from, by, speed) > 89.9);
        }
        for speed in [2.0f32, 3.0, 3.5, 4.6, 6.0, 8.0] {
            assert!(times(to_most, to_from, to_by, speed) > times(most, from, by, speed) + 5.0, "{speed}");
        }
        assert!(times(to_most, to_from, to_by, 3.5) > 30.0 && times(most, from, by, 3.5) < 9.0 && times(to_most, to_from, to_by, 0.0) == 1.0);
        assert_eq!(soon(&games()[DRIZZLE]), None);
    }

    /// In a picture that stands still a drop is as wide and as long as the game has it with any choice; the faster the
    /// game goes the more of ours there is of it.
    #[test]
    fn still_drops_are_no_larger_than_the_games() {
        for (kind, choice) in FALLS.into_iter().flat_map(|kind| (1..=STEPS.len() as u8).map(move |choice| (kind, choice))) {
            let (is, own, near) = (right((false, choice))[kind], games()[kind], step(choice).unwrap().near);
            let drawn = |r: &Record, size: f32, speed: f32| [0x108, 0x10C].map(|at| size * (float(r, at) + speed * (1.0 - float(r, at))));
            for speed in [0.0f32, 0.1, 0.35, 0.7, 1.0] {
                let ([wide, long], [own_wide, own_long]) = (drawn(&is, near, speed), drawn(&own, 1.0, speed));
                assert!((wide - own_wide - speed * (near - 1.0)).abs() < 1.0e-5 && (long - own_long - speed * (near - 1.0)).abs() < 1.0e-5, "{kind} {choice} {speed}: {wide} {long}");
            }
        }
        // Nothing is made of what is no such number.
        let mut odd = games()[RAINSTORM];
        for v in [0.0f32, -1.0, 0.005, f32::NAN] {
            odd[0x10C / 4] = v.to_bits();
            for ever in [0.0f32, 0.5, 1.0] {
                assert_eq!(still(&odd, [2.0; 2], ever).map(|(at, v)| (at, v.to_bits())), [(0x108, (2.0 - ever).to_bits()), (0x10C, v.to_bits())]);
            }
        }
        assert_eq!(still(&games()[RAINSTORM], [1.0, 1000.0], 0.0), [(0x108, 4.0), (0x10C, LEAST)]);
    }

    /// In a game that is slowed while a weather is picked a drop is drawn as it is at full speed, with any choice, and on the
    /// way there no more is taken back than of the game's slowness. Its splashes are over as soon as ever. Afterwards all
    /// is the game's own again, to the word.
    #[test]
    fn in_a_slowed_game_rain_looks_as_ever() {
        let times = |r: &Record, speed: f32| {
            let [most, from, by] = LONGER.map(|at| float(r, at));
            1.0 + ((speed - from) * by).clamp(0.0, 1.0) * (most - 1.0)
        };
        let look = |r: &Record, goes: f32, speed: f32| {
            let [wide, long] = STILL.map(|at| float(r, NEAR_COPY) * (float(r, at) + goes * (1.0 - float(r, at))));
            [wide, long * times(r, speed)]
        };
        for (choice, blood) in (0..=STEPS.len() as u8).flat_map(|choice| [(choice, false), (choice, true)]) {
            let (copy, mut r) = (Copy::new(), Rain::default());
            copy.look(&mut r, (blood, choice), 1);
            let ever = copy.is.borrow().clone();
            for (goes, rain) in [(0.1f32, 1.0f32), (0.1, 0.4), (0.5, 1.0), (0.75, 0.9), (0.1, 1.0)] {
                r.falls = Falls { times: rain / goes, ever: (rain - goes) / (1.0 - goes) };
                copy.look(&mut r, (blood, choice), 1);
                let (is, puts) = (copy.is.borrow().clone(), copy.puts.get());
                for (kind, speed) in FALLS.into_iter().flat_map(|kind| [2.0f32, 4.0, 6.0, 9.0].map(|speed| (kind, speed))) {
                    let ([wide, long], [as_wide, as_long]) = (look(&is[kind], goes, speed * r.falls.times), look(&ever[kind], rain, speed));
                    assert!((wide / as_wide - 1.0).abs() < 1.0e-3 && (long / as_long - 1.0).abs() < 1.0e-3, "{kind} {choice} {goes} {rain} {speed}: {wide} {long} for {as_wide} {as_long}");
                }
                for (kind, (is, ever)) in is.iter().zip(&ever).enumerate() {
                    let splash = [7, 8, 9].contains(&kind);
                    let by = if splash { r.falls.times } else { 1.0 };
                    assert!(LIVES.iter().all(|at| (float(is, *at) * by - float(ever, *at)).abs() < 1.0e-5), "{kind}");
                    let other: Vec<usize> = (0..is.len()).map(|i| i * 4).filter(|at| is[at / 4] != ever[at / 4]).collect();
                    let may: &[usize] = if splash { &LIVES } else if FALLS.contains(&kind) { &[0x54, 0x58, 0x108, 0x10C] } else { &[] };
                    assert!(other.iter().all(|at| may.contains(at)), "{kind}: {other:x?}");
                }
                (0..20).for_each(|_| copy.look(&mut r, (blood, choice), 1));
                assert_eq!((copy.is.borrow().clone(), copy.puts.get()), (is, puts), "put in once");
            }
            // The world is another one meanwhile, with a copy of its own.
            *copy.is.borrow_mut() = games();
            copy.look(&mut r, (blood, choice), 2);
            assert_ne!(*copy.is.borrow(), ever);
            r.falls = Falls::PLAIN;
            copy.look(&mut r, (blood, choice), 2);
            assert_eq!(*copy.is.borrow(), ever, "{choice} {blood}");
            copy.look(&mut r, OWN, 2);
            assert_eq!((copy.is.borrow().clone(), r.kinds.len()), (games(), 0));
        }
    }

    /// Whatever it is, the colour is the blood's while it is blood and the size goes by the choice, from one look to
    /// the next.
    #[test]
    fn blood_is_blood_however_well_it_is_seen() {
        let (copy, mut r) = (Copy::new(), Rain::default());
        for to in [(false, 1), (true, 1), (true, 3), (false, 3), (true, 0), (true, 2), (false, 2), (false, 0), (true, 2), (false, 0), (false, 3), (true, 0), (false, 1)] {
            copy.look(&mut r, to, 1);
            assert_eq!(*copy.is.borrow(), right(to), "{to:?}");
            let is = copy.is.borrow()[RAINSTORM];
            let lit = |choice: u8| [THROWS, SWALLOWS].map(|at| right((true, choice))[RAINSTORM][at / 4]);
            assert_eq!([THROWS, SWALLOWS].map(|at| is[at / 4]) == lit(0), to.0, "{to:?}");
            assert_eq!(float(&is, NEAR_COPY), step(to.1).map_or(0.666, |s| s.near), "{to:?}");
        }
    }

    /// All kinds of rain and their splashes, but no hail, and all as the game has it when it is over.
    #[test]
    fn rain_is_blood_and_water_again() {
        let (copy, mut r) = (Copy::new(), Rain::default());
        copy.look(&mut r, (false, 0), 1);
        assert_eq!((copy.puts.get(), copy.ours()), (0, vec![]));
        copy.look(&mut r, (true, 0), 1);
        assert_eq!((copy.ours(), copy.puts.get()), (vec![2, 5, 7, 8, 9], 5));
        (0..20).for_each(|_| copy.look(&mut r, (true, 0), 1));
        assert_eq!(copy.puts.get(), 5, "put in once");
        // One that is not there any more is, a few looks later.
        copy.is.borrow_mut()[8] = drop(0.0, [0.0; 2], 0.0);
        (0..5).for_each(|_| copy.look(&mut r, (true, 0), 1));
        assert_eq!((copy.ours(), copy.puts.get()), (vec![2, 5, 7, 8, 9], 6));
        // A new world: the game made them anew.
        *copy.is.borrow_mut() = games();
        copy.look(&mut r, (true, 0), 2);
        assert_eq!(copy.ours().len(), 5);
        // What somebody else put in is left when ours goes.
        copy.is.borrow_mut()[9][THROWS / 4] = 9.0f32.to_bits();
        copy.look(&mut r, (false, 0), 2);
        assert_eq!(copy.ours(), vec![9]);
        assert!(float(&copy.is.borrow()[9], THROWS) == 9.0 && float(&copy.is.borrow()[9], SWALLOWS) == 5.0 && r.kinds.is_empty());
        let puts = copy.puts.get();
        (0..3).for_each(|_| copy.look(&mut r, (false, 0), 2));
        assert_eq!(copy.puts.get(), puts);
    }

    /// A save is loaded, and the new world's copy lies where the last one's did: all is right at the very next look.
    #[test]
    fn another_world_at_the_same_place_is_seen_at_once() {
        for to in [(false, 1), (true, 0), (true, 3)] {
            let (copy, mut r) = (Copy::new(), Rain::default());
            for looks in 1..12 {
                (0..looks).for_each(|_| copy.look(&mut r, to, 1));
                *copy.is.borrow_mut() = games();
                copy.look(&mut r, to, 1);
                assert_eq!(*copy.is.borrow(), right(to), "{to:?} {looks}");
            }
        }
    }

    /// Choices, blood, worlds and what does not go, at random: at the next look that does all is as it is to be, every
    /// word. So nothing of ours is ever taken for the game's.
    #[test]
    fn it_is_right_whatever_was_before() {
        let (copy, mut r) = (Copy::new(), Rain::default());
        let mut dice = 7u32;
        let mut roll = |n: u32| {
            dice = dice.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (dice >> 16) % n
        };
        let (mut to, mut world, mut seen) = (OWN, 1, [0u32; 8]);
        for t in 0..20_000 {
            match roll(10) {
                0..=3 => to = (roll(2) == 1, roll(4) as u8),
                4 => {
                    // Another world, sometimes with its copy where the last one's was.
                    *copy.is.borrow_mut() = games();
                    world += roll(2) as usize;
                }
                5 | 6 => {
                    copy.fails.set(1 + roll(4));
                    copy.look(&mut r, to, world);
                    copy.fails.set(0);
                }
                _ => {}
            }
            copy.look(&mut r, to, world);
            assert_eq!(*copy.is.borrow(), right(to), "{t}: {to:?}");
            seen[usize::from(to.0) * 4 + usize::from(to.1)] += 1;
        }
        assert!(seen.iter().all(|n| *n > 1000), "{seen:?}");
    }
}
