//! Weathers of our own, which the game does not have: rare ones, each a short story in acts.
//!
//! None of them is a new record in the game's tables. An act has one of the game's own weathers on, held as the preview holds one ([`crate::weather`]), and says what
//! is to be another over it: the light, the air, the moon and the stars ([`crate::colours`]), how often lightning comes, of which kind and how it sounds
//! ([`crate::bolts`]), how rough the sea is ([`frame`]), and what is seen in the sky: an aurora, the moon before the sun, a rainbow
//! ([`Picture`]). So nothing of them is in a save, and all of it is gone once they end.
//!
//! They are to be remembered, so one thing at a time is loud: between the bolts it is quiet, and before the worst there is a pause.
//!
//! One is put on from the menu ([`toggle`]) or, once that is turned on, comes by itself ([`Chance`]), at an hour it is made for, and none twice before all others came. A
//! mission ends it.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use crate::bolts::{self, Thunder};
use crate::colours::{self, Change, rgb};
use crate::snow::native::kinds::{BLIZZARD, BLIZZARD_2};
use crate::snow::native::sights::{self, Sight};
use crate::settings;
use crate::vh::Api;

/// No end by itself.
const ON: f32 = f32::INFINITY;
/// After the last act the game's own weather comes back in so many seconds; where it is ended before that; and where a mission ends it, which has light of its own.
const LEAVES: f32 = 40.0;
const ENDS: f32 = 6.0;
const GIVES_WAY: f32 = 3.0;
/// One that comes by itself takes at least so long for that, if its first act leaves room for it (s): nobody asked for it, so it comes as weather does.
const SLOWLY: f32 = 40.0;
/// A frame counts for no longer than this (s): behind the game's menu nothing goes on.
const FRAME: f32 = 0.1;
/// One that has no end by itself is there for so long if it came by itself (from, to, in s).
const LASTS: [f32; 2] = [240.0, 420.0];
/// So long he plays until the next one may come (s), by [`settings::RARE`], give or take this part of it. It does about half an hour later, once its hour and its weather are
/// there: on the whole every 3 hours, 75 minutes or half an hour.
const WAITS: [f32; 4] = [f32::INFINITY, 2.5 * 3600.0, 50.0 * 60.0, 10.0 * 60.0];
const GIVE: f32 = 0.3;
/// One that has not come yet in this round is waited for so long, as a part of that: then one that has can come again. Each has its hours, its season and its weather, and
/// where they are to come often there would be none for most of the day.
const HOLDS_UP: f32 = 0.5;
/// How often what is known of that is written down (s).
const KEEPS: f32 = 300.0;

/// One of them.
pub(crate) struct Wonder {
    pub(crate) name: &'static str,
    pub(crate) help: &'static str,
    /// The hours of the clock it is made for, from and to, maybe past midnight. None: any.
    pub(crate) hours: Option<[f32; 2]>,
    /// How high the sun is to be as it begins (degrees), where that counts: a rainbow stands only as high as the sun leaves it room. All of these are of the afternoon.
    sun: Option<[f32; 2]>,
    /// It is one of falling snow, of this kind.
    pub(crate) snow: Option<u8>,
    /// By itself it comes only then, and in these seasons unless the menu says otherwise (a bit for each, by its rank): this is what the menu says of that.
    when: When,
    seasons: u8,
    pub(crate) comes: &'static str,
    /// The weathers it comes out of by itself, or the change to it is seen (a bit for each, [`CLEAR`] and so on): one of the first is on then, and nothing else than the second.
    pub(crate) out_of: [u16; 2],
    /// After it the weather is fair, instead of that it came out of.
    clears: bool,
    /// It is nothing without what is seen in the sky.
    pub(crate) picture: bool,
    acts: &'static [Act],
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum When {
    Ever,
    /// No snow lies.
    Warm,
    /// Also in other seasons as long as snow lies.
    Cold,
}

const WINTER: u8 = 0b0000_0011;
const SPRING: u8 = 0b0000_1100;
const SUMMER: u8 = 0b0011_0000;
const AUTUMN: u8 = 0b1100_0000;
const ANY: u8 = 0xFF;

/// The weathers of the flow (`weather::flow::Family`), a bit for each in its order.
const CLEAR: u16 = 1;
const FEW: u16 = 1 << 1;
const MANY: u16 = 1 << 2;
const OVERCAST: u16 = 1 << 3;
const SHOWER: u16 = 1 << 4;
const RAIN: u16 = 1 << 5;
const STORM: u16 = 1 << 6;
const FOG: u16 = 1 << 7;
const WIND: u16 = 1 << 8;
const HURRICANE: u16 = 1 << 9;
/// An open sky, and all that rains.
const OPEN: u16 = CLEAR | FEW;
const WET: u16 = SHOWER | RAIN | STORM;

/// A part of one.
struct Act {
    /// How long it is, and how long it takes to come in (s).
    secs: f32,
    fade: f32,
    /// Which of the game's weathers is on, by its name in the game's files: the first of these that there is.
    on: &'static [&'static str],
    /// What of the colour cycle is another.
    sky: fn() -> Vec<(u16, Change)>,
    thunder: Thunder,
    /// Bolts at places of our own, besides those of the weather.
    bolts: Option<Bolts>,
    /// How rough the sea is, by the scale of Beaufort (0 to 12); none: as the game has it.
    sea: Option<i32>,
    /// What is seen in the sky: the numbers that are others than in [`USUAL`].
    seen: &'static [(usize, f32)],
    /// How far the moon gets over the sun in this act, or the shadow of the earth over the moon, from and to: -1 as they touch, 0 in the middle, 1 as they part.
    over: Option<[f32; 2]>,
    leads: Leads,
}

/// Whether an act only leads to the next, and what becomes of it for whoever begins it all from the menu: he is to see soon what it is about.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Leads {
    No,
    /// It is over within so many seconds.
    Within(f32),
    /// It is left out: it has less of the same, and the two after one another would come in two steps.
    Out,
}

/// So often one strikes (from, to, in s), so far off (from, to, in m) and at most so far to the side of where the camera looks (as a part of a full turn).
struct Bolts {
    every: [f32; 2],
    far: [f32; 2],
    aside: f32,
}

const PLAIN: Act =
    Act { secs: ON, fade: 8.0, on: &[], sky: Vec::new, thunder: Thunder::Own, bolts: None, sea: None, seen: &[], over: None, leads: Leads::No };

// What of the 64 numbers of a picture is what (all of them: the shader's side, `FLAKES` in `patch.rs`). These say how strong each part is.
const AURORA: usize = 0;
const ECLIPSE: usize = 1;
const RAINBOW: usize = 2;
const HALO: usize = 3;
const METEORS: usize = 4;
const POLARIS: usize = 60;
const MOON: usize = 23;
const PARTS: [usize; 7] = [AURORA, ECLIPSE, RAINBOW, HALO, METEORS, POLARIS, MOON];
/// How long each of them takes to come (s): begun from the menu, and by itself.
const COMES: [[f32; 2]; PARTS.len()] = [[8.0, 25.0], [6.0, 8.0], [7.0, 20.0], [7.0, 20.0], [6.0, 12.0], [8.5, 36.0], [6.0, 8.0]];
/// On this part of its way each of them gets as strong as it is: the first as it comes, the last as it goes. The stars come out then; and a sun and a moon of ours take the
/// place of the game's.
const FADES: [f32; PARTS.len()] = [0.35, IN_PLACE, 0.12, 0.2, 1.0, OUT, IN_PLACE];
const OUT: f32 = 0.13;
const IN_PLACE: f32 = 0.25;
/// All of the picture is drawn so much brighter.
const BRIGHT: usize = 6;
const SEED: usize = 7;
const COVERED: usize = 11;
/// Where the scene is farther off than this (m), or has no end, is the sky.
const SKY_FROM: usize = 15;
const AURORA_WAY: usize = 16;
const AURORA_FAR: usize = 18;
const AURORA_ACTIVE: usize = 19;
/// How far the aurora is there along its band, from the middle on, and how high its rays have risen (0 to 1 each).
const AURORA_LONG: usize = 21;
const AURORA_HIGH: usize = 22;
/// How much of the rainbow is drawn: from its one foot over the top to the other (0 to 1).
const DRAWN: usize = 38;
/// The ring around the sun: how far it has closed from the mock suns upwards and downwards, how bright all of it is, and how much there is of the mock suns, of the pillar and
/// of the arc. Its light is told as it comes out at the display, and by day the camera takes 3.5 stops of it away.
const CLOSED: usize = 32;
const RING_LIGHT: usize = 33;
const MOCK_SUNS: usize = 39;
const PILLAR: usize = 40;
const ARC: usize = 41;
/// So many times as bright is all of the eclipse: it goes through the camera's exposure as the game's own light does, and that takes 3.5 stops away from it by day. How bright
/// the moon's face is.
const SHINES: usize = 50;
const MOONS_FACE: usize = 56;
/// How many times as large as the sun the moon is.
const LARGER: usize = 49;
/// How bright the sun is that the moon goes over: the picture has its own, in place of the game's.
const OWN_SUN: usize = 59;
/// How strong the dusk around the whole horizon is while the sun is covered.
const DUSK: usize = 55;
/// How far the shadow of the earth is over the full moon ([`Act::over`]), and how large that is (its radius on the sky, rad): some 2.2 times as large as the game's own, which
/// has a radius of 1.4 degrees.
const SHADOW: usize = 24;
const MOON_WIDE: usize = 25;
/// How far the sky has turned about the North Star since the stars came out (turns). It does so slowly (turns a second): a turn takes 30 minutes, and with the clock of the game it
/// would take 48.
const TURNED: usize = 62;
const TURNS: f32 = 1.0 / 1800.0;
/// How much the picture stands on a dome over the land (0 to 1), so that it does not rise and fall with the camera: the game's own sun and moon do not.
const DOME: usize = 63;

/// The part of the picture a number says something of, if it is one alone.
fn part_of(number: usize) -> Option<usize> {
    match number {
        AURORA_WAY..=AURORA_HIGH | 26..=28 => Some(AURORA),
        SHADOW | MOON_WIDE => Some(MOON),
        COVERED | 48..=OWN_SUN => Some(ECLIPSE),
        CLOSED | RING_LIGHT | MOCK_SUNS..=ARC => Some(HALO),
        35 | DRAWN => Some(RAINBOW),
        42..=47 => Some(METEORS),
        TURNED => Some(POLARIS),
        _ => None,
    }
}

/// What the numbers are where no act says otherwise; the others are 0.
const USUAL: [(usize, f32); 34] = [
    (BRIGHT, 1.0),
    // The aurora: it lies to the north where nothing else is said, low over the horizon but higher than roofs; the colour of its main light.
    (AURORA_WAY + 1, 1.0), (AURORA_FAR, 4.0), (AURORA_ACTIVE, 0.25), (AURORA_LONG, 1.0), (AURORA_HIGH, 1.0), (26, 0.06), (27, 1.0), (28, 0.24),
    // The full moon, with the shadow still beside it.
    (SHADOW, -1.3), (MOON_WIDE, 0.0535),
    // The rainbow, whole.
    (35, 0.06), (DRAWN, 1.0),
    // The ring around the sun, with mock suns, a pillar and an arc.
    (CLOSED, 1.0), (RING_LIGHT, 11.4), (MOCK_SUNS, 1.0), (PILLAR, 1.0), (ARC, 1.0),
    // Where the meteors come from, and how many of them are green.
    (42, 0.35), (43, 0.62), (44, 0.7), (47, 0.05),
    // The eclipse: how large the sun and the moon are, the corona, the way of the moon, the last of the sun, the dusk all around, the moon's edge, two planets. The sun is as
    // large as the game's own. How bright it all is goes by how much of the sun is free ([`Picture::next`]).
    (48, 0.0235), (LARGER, 1.05), (51, 1.0), (52, 0.04), (53, 0.08), (54, 1.0), (DUSK, 0.7), (57, 0.005), (58, 1.0),
    (COVERED, -1.0), (SEED, 0.5), (SKY_FROM, 30_000.0),
];

fn ease(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Where a part of the picture is on its way from not being there (0) to being whole (1), and back.
#[derive(Clone, Copy, Debug)]
struct There {
    far: f32,
    /// How much of the way it goes in a second now.
    pace: f32,
    /// It comes or is whole; else it goes or is gone.
    stays: bool,
    /// How long all of the way takes (s).
    takes: f32,
    /// It is to come anew once it is gone, and takes so long then (s): what is over it now cannot go on to where that begins.
    anew: Option<f32>,
}

impl There {
    const GONE: There = There { far: 0.0, pace: 0.0, stays: false, takes: 1.0, anew: None };
    /// Nothing starts, stops or turns round at once: its pace is another within about so long (s).
    const EASES: f32 = 0.25;
    /// However short its way is, it takes no less than this to be seen or not to be seen any more (s).
    const LEAST: f32 = 0.75;

    /// `fades`: on this part of its way it gets as strong as it is; `open`: how much of the sky is without clouds (0 to 1). It comes only once most of it is, and goes sooner
    /// where clouds come, as it is seen before them.
    fn goes_on(&mut self, took: f32, fades: f32, open: f32) {
        let soon = self.takes.min(GOES);
        let (takes, on) = if self.stays { (self.takes, ease((open - 0.45) / 0.35)) } else { (soon + (self.takes - soon) * ease((open - 0.6) / 0.4), -1.0) };
        // What that part takes longer than its share the rest is faster. (A pace needs its time to be another, so it begins to be the slower one before.)
        let fade = (fades * takes).max(There::LEAST);
        let fading = self.far <= fades + 2.0 * There::EASES * self.pace.abs();
        let wanted = on * if fading { fades / fade } else { (1.0 - fades) / (takes - fade).max(There::LEAST) };
        self.pace += (wanted - self.pace) * (1.0 - (-took / There::EASES).exp());
        let far = self.far + self.pace * took;
        self.far = far.clamp(0.0, 1.0);
        if far != self.far {
            self.pace = 0.0;
        }
        if self.far <= 0.0
            && let Some(takes) = self.anew.take()
        {
            (self.stays, self.takes) = (true, takes);
        }
    }
}

/// What goes over a part of the picture by a number: the acts lead it as long as the part is there ([`Act::over`]). As the part goes, it goes on to the other side first, or back
/// where it came from if it has not covered all yet: from so far on all is covered.
struct Over {
    number: usize,
    part: usize,
    covers: f32,
    away: f32,
}

const OVER: [Over; 2] = [Over { number: COVERED, part: ECLIPSE, covers: 0.03, away: 1.0 }, Over { number: SHADOW, part: MOON, covers: 0.45, away: 1.3 }];

/// What the numbers of a part are that is so far on its way. It does not only get stronger, but comes as it would in nature.
fn grown(numbers: &mut [f32; 64], part: usize, far: f32) {
    let by = |from: f32, to: f32| ease((far - from) / (to - from));
    numbers[part] *= by(0.0, fades(part));
    match part {
        // It rises from the horizon as a faint low arc, gets longer to both sides, and at last its rays rise and it gets lively.
        AURORA => {
            numbers[AURORA_FAR] += 1.8 * (1.0 - by(0.0, 0.7));
            numbers[AURORA_LONG] *= 0.3 + 0.7 * by(0.1, 0.85);
            numbers[AURORA_HIGH] *= by(0.25, 1.0);
            numbers[AURORA_ACTIVE] *= 0.3 + 0.7 * by(0.3, 1.0);
        }
        RAINBOW => numbers[DRAWN] *= by(0.0, 1.0),
        // The mock suns light up, the ring closes from them, and the arc on top of it comes last.
        HALO => {
            numbers[MOCK_SUNS] *= by(0.0, 0.45);
            numbers[PILLAR] *= by(0.1, 0.5);
            numbers[CLOSED] *= by(0.3, 0.85);
            numbers[ARC] *= by(0.75, 1.0);
        }
        _ => {}
    }
}

fn fades(part: usize) -> f32 {
    PARTS.iter().zip(FADES).find(|(p, _)| **p == part).map_or(1.0, |(_, fades)| fades)
}

/// What is seen in the sky now. An act says what each part is like when it is whole, and these numbers go over from one act to the next; how much of a part there is goes by its
/// own way ([`There`], [`grown`]).
struct Picture {
    is: [f32; 64],
    from: [f32; 64],
    to: [f32; 64],
    /// How far they are, and how long that takes (s).
    far: f32,
    takes: f32,
    /// The parts, in the order of [`PARTS`].
    there: [There; PARTS.len()],
    /// How long the aurora has been seen (s).
    since: f32,
    /// How far each of [`OVER`] was as its part began to go, and how much of that part there was.
    went: [[f32; 2]; OVER.len()],
    /// How far the sky has turned since the stars came out (turns).
    turned: f32,
    sun: Sun,
    /// How high the sun is (degrees), where that is known ([`due`]).
    height: Option<f32>,
}

impl Picture {
    const NONE: Picture =
        Picture { is: [0.0; 64], from: [0.0; 64], to: [0.0; 64], far: 1.0, takes: 1.0, there: [There::GONE; PARTS.len()], since: 0.0, went: [[0.0, 1.0]; OVER.len()], turned: 0.0, sun: Sun::WHOLE, height: None };

    fn is_seen(&self) -> bool {
        self.there.iter().any(|t| t.far > 0.0 || t.stays)
    }

    fn of(&self, part: usize) -> There {
        PARTS.iter().zip(self.there).find(|(p, _)| **p == part).map_or(There::GONE, |(_, there)| there)
    }

    /// Goes over to these numbers within so many seconds. A part that is to be seen and is not there comes, as fast as it does from the menu (`by_hand`) or by itself; one that is
    /// no longer to be seen goes within `goes` seconds. `seed`: which sky it is, if there was none.
    fn go(&mut self, to: &[(usize, f32)], takes: f32, by_hand: bool, goes: f32, seed: f32) {
        let mut all = [0.0; 64];
        USUAL.iter().chain(to).for_each(|&(i, v)| all[i] = v);
        if self.is_seen() {
            all[SEED] = self.is[SEED];
        } else {
            // Nothing is there yet that could be seen to change.
            all[SEED] = seed;
            (self.is, self.turned) = (all, 0.0);
        }
        for (k, part) in PARTS.into_iter().enumerate() {
            let (there, comes) = (&mut self.there[k], all[part] > 0.0);
            let gone = there.far <= 0.0 && !there.stays;
            let takes = COMES[k][usize::from(!by_hand)];
            let over = OVER.iter().position(|o| o.part == part).filter(|_| !gone);
            there.anew = over.filter(|_| comes && !there.stays).map(|_| takes);
            if let Some(i) = over.filter(|_| there.stays && !comes) {
                self.went[i] = [self.is[OVER[i].number], there.far.max(0.01)];
            }
            let comes = comes && there.anew.is_none();
            if comes != there.stays {
                (there.stays, there.takes) = (comes, if comes { takes } else { goes.max(0.01) });
            }
            for i in (0..64).filter(|i| *i == part || part_of(*i) == Some(part)) {
                match (comes, gone) {
                    // What goes does so as it is, and what comes is at once what it is to be like.
                    (false, _) => all[i] = self.is[i],
                    (true, true) => self.is[i] = all[i],
                    (true, false) => (),
                }
            }
            if part == AURORA && comes {
                if gone {
                    self.since = 0.0;
                } else {
                    // It stays where it is.
                    all[AURORA_WAY..AURORA_WAY + 2].copy_from_slice(&self.is[AURORA_WAY..AURORA_WAY + 2]);
                }
            }
        }
        (self.from, self.to, self.far, self.takes) = (self.is, all, 0.0, takes.max(0.01));
    }

    /// Has an aurora that is not seen yet lie this way from here (east, north), instead of to the north.
    fn lies(&mut self, way: [f32; 2]) {
        let long = way[0].hypot(way[1]);
        if self.of(AURORA).far > 0.0 || !(0.05..2.0).contains(&long) {
            return;
        }
        for numbers in [&mut self.is, &mut self.from, &mut self.to] {
            (numbers[AURORA_WAY], numbers[AURORA_WAY + 1]) = (way[0] / long, way[1] / long);
        }
    }

    /// A part has to go before it can come anew, and one that something goes over is not there yet as long as clouds are: till then nothing of what comes is to be seen.
    fn waits(&self) -> bool {
        self.there.iter().any(|t| t.anew.is_some()) || OVER.iter().map(|o| self.of(o.part)).any(|t| t.stays && t.far <= 0.0)
    }

    /// The next moment of it; nothing if there is nothing to be seen. `over`: how far the moon is over the sun now, or the shadow over the moon. `open`: how much of the sky is
    /// without clouds (0 to 1): nothing comes before thick ones but a rainbow, which belongs to a shower. Nor does anything come before the hour that it needs.
    fn next(&mut self, took: f32, over: Option<f32>, open: f32) -> Option<Sight> {
        let moon = self.of(ECLIPSE);
        self.sun.goes_on(took, (moon.far > 0.0).then(|| free(self.is[COVERED], self.is[LARGER])), !moon.stays && moon.takes <= GIVES_WAY);
        self.sun.sets(self.height.map_or(0.0, |sun| ease((-1.0 - sun) / 6.0)));
        if !self.is_seen() {
            return None;
        }
        self.far = (self.far + took / self.takes).min(1.0);
        self.since += took;
        let by = ease(self.far);
        self.is = std::array::from_fn(|i| self.from[i] + (self.to[i] - self.from[i]) * by);
        let due = |part: usize| self.height.map_or(1.0, |sun| due(part, sun));
        self.there.iter_mut().zip(PARTS).for_each(|(there, part)| there.goes_on(took, fades(part), if part == RAINBOW { 1.0 } else { open.min(due(part)) }));
        for (o, [from, whole]) in OVER.iter().zip(self.went) {
            let there = self.of(o.part);
            let is = match over {
                Some(over) if there.stays => over,
                _ if there.stays || there.far <= 0.0 => continue,
                _ => {
                    // It is off before the game's own comes back.
                    let to = if from < -o.covers { -o.away } else { o.away };
                    from + (to - from) * ease((whole - there.far) / (whole - IN_PLACE).max(0.05))
                }
            };
            (self.is[o.number], self.to[o.number], self.from[o.number]) = (is, is, is);
        }
        let mut numbers = self.is;
        if self.of(ECLIPSE).far > 0.0 {
            self.sun.shows(&mut numbers);
        }
        PARTS.into_iter().zip(self.there).for_each(|(part, there)| grown(&mut numbers, part, there.far));
        // An ordinary night first: the sky begins to turn only once all the stars are out.
        self.turned += TURNS * ease((self.of(POLARIS).far - OUT) / 0.2) * took;
        numbers[TURNED] = self.turned;
        numbers[DOME] = self.on_the_dome();
        let active = numbers[AURORA_ACTIVE] + (WILDEST - numbers[AURORA_ACTIVE]).max(0.0) * outburst(self.since) * ease(self.of(AURORA).far);
        numbers[AURORA_ACTIVE] = active;
        Some(Sight { numbers, fast: 1.0 + 5.0 * active * active })
    }

    /// How much all of it stands on the dome. A sun and a moon of ours begin where the game's own are and go back there before they give way to them. While one part goes and
    /// another comes, it is as they say by how much there is of each.
    fn on_the_dome(&self) -> f32 {
        let of = |part: usize, far: f32| if OVER.iter().any(|o| o.part == part) { ease((far - IN_PLACE) / 0.5) } else { 1.0 };
        let there = || PARTS.into_iter().zip(self.there).filter(|(part, t)| ![RAINBOW, HALO].contains(part) && t.far > 0.0).map(|(part, t)| (t.far, of(part, t.far)));
        let all: f32 = there().map(|(far, _)| far).sum();
        if all > 0.0 { there().map(|(far, by)| far * by).sum::<f32>() / all } else { 1.0 }
    }

    /// Which parts have something in place of the game's own sun, moon and stars, and how much of that is there (0 to 1 each); and what is left of the sun's light.
    fn hides(&self) -> ([(usize, f32); 3], Sun) {
        ([ECLIPSE, MOON, POLARIS].map(|part| (part, ease(self.of(part).far / fades(part)))), self.sun)
    }
}

/// How much of the sun's disc is free with a moon so far over it ([`COVERED`]) that is so many times as large: 1 as they touch, 0 where it is total.
fn free(covered: f32, larger: f32) -> f32 {
    let apart = covered.abs() * (larger + 1.0);
    if apart >= larger + 1.0 {
        return 1.0;
    }
    if apart <= larger - 1.0 {
        return 0.0;
    }
    // Both discs are cut by the line through the two points where their edges cross: this is half the angle that each is cut off by.
    let angle = |c: f32| c.clamp(-1.0, 1.0).acos();
    let [sun, moon] = [angle((apart * apart + 1.0 - larger * larger) / (2.0 * apart)), angle((apart * apart + larger * larger - 1.0) / (2.0 * apart * larger))];
    let cut = |half: f32| half - half.sin() * half.cos();
    (1.0 - (cut(sun) + larger * larger * cut(moon)) / std::f32::consts::PI).clamp(0.0, 1.0)
}

/// How much light the sun gives while the moon goes over it, for the world as well as for the picture: it follows what is free of its disc, whichever way the moon goes, a
/// little later and never faster than eyes can follow.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Sun {
    light: f32,
    /// How far the camera is kept from making up for what is missing (0 to 1).
    held: f32,
}

impl Sun {
    const WHOLE: Sun = Sun { light: 1.0, held: 0.0 };
    /// What is left of it where all of the sun is covered.
    const LEAST: f32 = 0.002;
    /// It comes after within about so long (s), changes by at most so much of all of it a second, and gets brighter by at most so many stops. All of that goes so many times
    /// as fast where another weather waits for the moon to go.
    const LATER: f32 = 0.7;
    const RATE: f32 = 0.3;
    const STOPS: f32 = 4.0;
    const SOON: f32 = 1.7;
    /// The camera is kept so soon (s).
    const HOLDS: f32 = 4.0;

    /// `free`: how much of the sun's disc is ([`free`]); none: no moon is before it. `soon`: another weather waits for it ([`Sun::SOON`]).
    fn goes_on(&mut self, took: f32, free: Option<f32>, soon: bool) {
        let fast = if soon { took * Sun::SOON } else { took };
        let (is, most) = (self.light, Sun::RATE * fast);
        let to = is + (free.unwrap_or(1.0) - is) * (1.0 - (-fast / Sun::LATER).exp());
        self.light = to.clamp(is - most, (is + most).min(is.max(Sun::LEAST) * (Sun::STOPS * fast).exp2()));
        if free.is_none() && self.light > 0.999 {
            self.light = 1.0;
        }
        let keeps = if free.is_some() || self.light < 0.98 { 1.0 } else { -1.0 };
        self.held = (self.held + keeps * took / Sun::HOLDS).clamp(0.0, 1.0);
    }

    /// `down`: how far the sun is under the horizon (0 to 1). There it does not matter what is before it, and at night the camera has to see again.
    fn sets(&mut self, down: f32) {
        (self.light, self.held) = (self.light.max(down), self.held.min(1.0 - down));
    }

    /// The numbers of the picture that go by it. What of the sun is free dazzles by day, and at the middle its crown is seen. All that is seen of the moon is what it covers of the
    /// sun: that is black, and as the moon goes off it gets less and less.
    fn shows(self, numbers: &mut [f32; 64]) {
        let by = |all: f32| ease(self.light / all);
        numbers[SHINES] = 4.2 + 4.8 * by(0.3);
        numbers[MOONS_FACE] = 0.004 + 0.041 * by(0.25);
        numbers[OWN_SUN] = 14.0 * (0.22 + 0.78 * self.light.powi(5));
    }
}

/// How active an aurora is at the most (of 1).
const WILDEST: f32 = 0.75;

/// How near an aurora is to its wildest (0 to 1), so many seconds after it came: it is quiet for a while, breaks out within some seconds and calms down slowly.
fn outburst(t: f32) -> f32 {
    /// The first comes soon.
    const ROUNDS: [f32; 2] = [24.0, 96.0];
    let at = (t - ROUNDS[0]).rem_euclid(ROUNDS[1]);
    if t < ROUNDS[0] { 0.0 } else { ease(at / 9.0) * (1.0 - ease((at - 20.0) / 34.0)) }
}

/// The stars of the picture are not to fade before a bright moon.
fn starry() -> Vec<(u16, Change)> {
    vec![(colours::MOON_BRIGHT, Change::Times(0.3)), (colours::EXPOSURE_MOST, Change::Most(1.4))]
}

/// How often it flashes (a second), how much of that stays in the clouds (of 1), and how hot its light is (K).
fn flashes(many: f32, in_clouds: f32, hot: [f32; 2]) -> Vec<(u16, Change)> {
    vec![
        (colours::FLASHES, Change::Rate(many)),
        (colours::IN_CLOUDS, Change::To(in_clouds)),
        (colours::FLASH_OR_BOLT, Change::To(0.0)),
        (colours::ONLY_BOLTS, Change::To(0.0)),
        (colours::FLASH_HOT, Change::To(hot[0])),
        (colours::FLASH_HOT + 1, Change::To(hot[1])),
    ]
}

/// The sun's light so many times as strong, by colour.
fn sun(by: [f32; 3]) -> [(u16, Change); 3] {
    rgb(colours::SUN, by, Change::Times)
}

/// By so many stops darker or brighter than the camera has it.
fn stops(by: f32) -> (u16, Change) {
    (colours::EXPOSURE, Change::To(by))
}

/// Dust in the air, up to some km: it scatters all light alike and takes the blue away, so the sky is milky and the low sun golden.
fn dust() -> Vec<(u16, Change)> {
    let mut all = vec![
        (colours::AIR, Change::Times(0.3)),
        (colours::HAZE, Change::Least(18.0)),
        (colours::HAZE_HIGH, Change::To(2.2)),
        (colours::HAZE_AROUND, Change::To(0.65)),
        (colours::HAZE_TAKES, Change::Least(140.0)),
        (colours::OZONE, Change::To(0.1)),
    ];
    all.extend(rgb(colours::HAZE_COLOUR, [0.595, 0.577, 0.56], Change::To));
    all.extend(rgb(colours::HAZE_TAKES_COLOUR, [0.1, 0.42, 0.9], Change::To));
    all.extend(sun([1.0, 0.8, 0.56]));
    all
}

/// Smoke of large fires: it takes twice as much of the light as dust does, most of the blue and much of the green.
fn smoke() -> Vec<(u16, Change)> {
    let mut all = vec![
        (colours::AIR, Change::Times(0.3)),
        (colours::HAZE, Change::Least(14.0)),
        (colours::HAZE_HIGH, Change::To(2.4)),
        (colours::HAZE_AROUND, Change::To(0.72)),
        (colours::HAZE_TAKES, Change::Least(280.0)),
        (colours::OZONE, Change::To(0.0)),
        stops(-0.6),
    ];
    all.extend(rgb(colours::HAZE_COLOUR, [0.59, 0.577, 0.565], Change::To));
    all.extend(rgb(colours::HAZE_TAKES_COLOUR, [0.13, 0.48, 0.87], Change::To));
    all.extend(sun([1.0, 0.66, 0.38]));
    all
}

/// Cold and clear air: less of a white glow about the sun, and a picture that is a little darker, so that a ring and mock suns stand out from the sky.
fn cold() -> Vec<(u16, Change)> {
    vec![(colours::HAZE, Change::Times(0.6)), stops(-0.5)]
}

/// The green of a sky full of hail: the light that gets through so much ice and water has lost its red.
fn green(sunny: f32) -> Vec<(u16, Change)> {
    let mut all = vec![(colours::OZONE, Change::To(0.0)), (colours::HAZE, Change::Least(4.0)), (colours::HAZE_HIGH, Change::To(2.0))];
    all.extend(rgb(colours::AIR_COLOUR, [0.14, 0.62, 0.77], Change::To));
    all.extend(rgb(colours::HAZE_COLOUR, [0.45, 0.75, 0.5], Change::To));
    all.extend(sun([0.5 * sunny, 0.95 * sunny, 0.58 * sunny]));
    all
}

fn both(mut a: Vec<(u16, Change)>, b: impl IntoIterator<Item = (u16, Change)>) -> Vec<(u16, Change)> {
    a.extend(b);
    a
}

/// The light, the air and the camera under a sun that is partly covered: as ever with all of it free, and as at night with none.
fn covered(sun: Sun) -> Vec<(u16, Change)> {
    /// So much of its light the sky has at the least: five stops less than by day.
    const DARKEST: f32 = 0.018;
    let (light, stops) = (sun.light.max(Sun::LEAST), -sun.light.max(Sun::LEAST).log2());
    // What is left comes from the sun's edge, which is redder than its middle.
    let mut all = self::sun([light, light * (0.96 + 0.04 * light), light * (0.9 + 0.1 * light)]).to_vec();
    // The sky is not made with that light. With so much less air to scatter it the sky is as much darker, and less so low over the horizon. The glow about the sun and what
    // shines around it in the picture are gone while all of the sun is covered, or they would lie over the moon. The land keeps enough light to be seen.
    all.extend([(colours::LIGHT, Change::Times(light.max(0.05))), (colours::AIR, Change::Times(light.max(DARKEST))), (colours::HAZE, Change::Times(light.powi(3).max(0.002)))]);
    all.push((colours::BLOOM, Change::Times(0.15 + 0.85 * ((light - 0.08) / 0.92).max(0.0))));
    // By day the camera has -3.5 stops, and makes up for one and a half of what is missing at the most.
    let (any, most) = (3.0, -3.4 + 1.4 * (1.0 - (-(stops / 3.1).powf(1.2)).exp()));
    all.push((colours::EXPOSURE_MOST, Change::Most(any + (most - any) * ease(sun.held))));
    // Stars come out, and are out in the end as they are at night.
    all.push((colours::STARS, Change::Least(30.0 * ease((stops - 4.5) / 4.5))));
    all
}

/// The light of a moon that goes through the shadow of the earth, with so much of its white left (0 to 1). Without any the land is lit by what red the air of the earth lets
/// through, and more stars come out.
fn moonlight(white: f32) -> Vec<(u16, Change)> {
    let by = |full: f32, total: f32| total + (full - total) * white;
    let mut all = vec![(colours::EXPOSURE_MOST, Change::Most(1.5)), (colours::STARS, Change::Times(by(1.0, 2.2))), (colours::GLOW_BLUE + 3, Change::Times(by(1.0, 2.0)))];
    all.extend(rgb(colours::MOON_LIGHT, [by(1.1, 1.2), by(1.05, 0.24), by(1.0, 0.12)], Change::Times));
    if white < 0.5 {
        all.extend(rgb(colours::GLOW_BLUE, [by(0.5, 0.9), by(0.4, 0.07), by(0.8, 0.05)], Change::To));
    }
    all
}

/// All of them, in the order of the menu.
pub(crate) const ALL: [Wonder; 16] = [
    Wonder {
        name: "Solar eclipse",
        help: "The moon covers the sun. For a minute it is night at noon.",
        hours: Some([13.5, 17.5]),
        sun: Some([20.0, 42.0]),
        snow: None,
        when: When::Ever,
        seasons: ANY,
        comes: "On clear afternoons, in every season.",
        out_of: [OPEN, OPEN],
        clears: false,
        picture: true,
        acts: &[
            Act {
                secs: 45.0,
                fade: 45.0,
                on: &["am_clear_su", "am_clear"],
                sea: Some(2),
                seen: &[(ECLIPSE, 1.0)],
                over: Some([-1.12, -0.22]),
                leads: Leads::Within(SOONER),
                ..PLAIN
            },
            Act {
                secs: 20.0,
                fade: 20.0,
                on: &["am_clear_su", "am_clear"],
                sea: Some(1),
                seen: &[(ECLIPSE, 1.0)],
                over: Some([-0.22, -0.025]),
                leads: Leads::Within(SOONER),
                ..PLAIN
            },
            // The wind stops, and the crickets take it for the night.
            Act {
                secs: 60.0,
                fade: 3.0,
                on: &["am_clear_su", "am_clear"],
                sea: Some(0),
                seen: &[(ECLIPSE, 1.0)],
                over: Some([-0.025, 0.025]),
                ..PLAIN
            },
            Act {
                secs: 18.0,
                fade: 2.0,
                on: &["am_clear_su", "am_clear"],
                sea: Some(1),
                seen: &[(ECLIPSE, 1.0)],
                over: Some([0.025, 0.22]),
                ..PLAIN
            },
            Act {
                secs: 45.0,
                fade: 45.0,
                on: &["am_clear_su", "am_clear"],
                seen: &[(ECLIPSE, 1.0)],
                over: Some([0.22, 1.0]),
                ..PLAIN
            },
        ],
    },
    Wonder {
        name: "Northern lights",
        help: "Curtains of green light over the city, on a clear and cold night.",
        hours: Some([21.5, 4.0]),
        sun: None,
        snow: None,
        when: When::Ever,
        seasons: WINTER,
        comes: "On clear nights in winter.",
        out_of: [OPEN, OPEN],
        clears: false,
        picture: true,
        acts: &[Act {
            fade: 15.0,
            on: &["am_clear_cooln_w", "am_clear_w", "am_clear"],
            sky: || {
                both(
                    rgb(colours::GLOW_GREEN, [0.12, 1.0, 0.45], Change::To).to_vec(),
                    [(colours::GLOW_GREEN + 3, Change::Least(0.8)), (colours::STARS, Change::Times(1.6)), (colours::MOON_BRIGHT, Change::Times(0.6)), (colours::EXPOSURE_MOST, Change::Most(1.6))],
                )
            },
            sea: Some(1),
            // More than this shines through the leaves of trees and makes the land look black.
            seen: &[(AURORA, 0.17)],
            ..PLAIN
        }],
    },
    Wonder {
        name: "Meteor shower",
        help: "Shooting stars all over the sky, and now and then a green fireball.",
        hours: Some([22.0, 4.5]),
        sun: None,
        snow: None,
        when: When::Ever,
        seasons: ANY,
        comes: "On clear nights, in every season.",
        out_of: [OPEN, OPEN],
        clears: false,
        picture: true,
        acts: &[Act {
            fade: 12.0,
            on: &["am_clear_cool_su", "am_clear_su", "am_clear"],
            sky: || vec![(colours::STARS, Change::Times(2.0)), (colours::MOON_BRIGHT, Change::Times(0.3))],
            sea: Some(0),
            seen: &[(METEORS, 1.0)],
            ..PLAIN
        }],
    },
    Wonder {
        name: "Polaris",
        help: "Look north: all the stars slowly circle around the North Star.",
        hours: Some([22.0, 4.0]),
        sun: None,
        snow: None,
        when: When::Ever,
        seasons: ANY,
        comes: "On clear nights, in every season.",
        out_of: [OPEN, OPEN],
        clears: false,
        picture: true,
        acts: &[Act {
            fade: 12.0,
            on: &["am_clear_cool_su", "am_clear_su", "am_clear"],
            sky: starry,
            sea: Some(0),
            seen: &[(POLARIS, 0.8)],
            ..PLAIN
        }],
    },
    Wonder {
        name: "Silent lightning",
        help: "A hot, still night. Far out over the sea the clouds light up, but no thunder comes.",
        hours: Some([21.0, 4.5]),
        sun: None,
        snow: None,
        when: When::Warm,
        seasons: SUMMER,
        comes: "On dry nights in summer.",
        out_of: [OPEN | MANY, OPEN | MANY],
        clears: false,
        picture: false,
        acts: &[Act {
            fade: 12.0,
            on: &["am_convection_su", "am_convection_au", "am_convection"],
            sky: || {
                both(
                    flashes(0.45, 0.94, [4500.0, 9000.0]),
                    [(colours::FLASH_FAR, Change::To(5000.0)), (colours::FLASH_FAR + 1, Change::To(15_000.0)), (colours::STARS, Change::Times(1.5))],
                )
            },
            thunder: Thunder::Silent,
            sea: Some(0),
            ..PLAIN
        }],
    },
    Wonder {
        name: "Lightning storm",
        help: "Bolt after bolt, and some of them strike close to you.",
        hours: None,
        sun: None,
        snow: None,
        when: When::Warm,
        seasons: SUMMER | AUTUMN,
        comes: "In summer and autumn, out of a storm or dark clouds.",
        out_of: [OVERCAST | STORM, MANY | OVERCAST | WET],
        clears: false,
        picture: false,
        acts: &[
            // The storm is still out at sea.
            Act {
                secs: 35.0,
                fade: 15.0,
                on: &["am_thunder_thick_au", "am_thunder_thick_su", "am_thunder"],
                sky: || flashes(0.35, 0.5, [15_000.0, 30_000.0]),
                thunder: Thunder::Real(0.8),
                sea: Some(5),
                leads: Leads::Out,
                ..PLAIN
            },
            Act {
                fade: 15.0,
                on: &["am_thunder_storm_au", "am_thunder_storm_su", "am_thunder_storm"],
                sky: || both(flashes(0.7, 0.35, [15_000.0, 35_000.0]), [stops(-0.3)]),
                thunder: Thunder::Real(1.3),
                bolts: Some(Bolts { every: [7.0, 18.0], far: [120.0, 900.0], aside: 0.12 }),
                sea: Some(9),
                ..PLAIN
            },
        ],
    },
    Wonder {
        name: "Green sky",
        help: "The wind dies and the sky turns green. Then the hail comes.",
        // Late enough for a low sun after it, and so for a rainbow.
        hours: Some([14.5, 18.5]),
        sun: Some([22.0, 38.0]),
        snow: None,
        when: When::Warm,
        seasons: SPRING,
        comes: "On spring afternoons, out of dark clouds.",
        out_of: [OVERCAST | STORM, MANY | OVERCAST | WET],
        clears: true,
        picture: false,
        acts: &[
            Act {
                secs: 45.0,
                fade: 25.0,
                on: &["am_thunder_thick_su", "am_thunder_thick_au", "am_overcast"],
                sky: || both(green(1.0), flashes(0.25, 0.9, [9000.0, 14_000.0])),
                thunder: Thunder::Real(0.6),
                sea: Some(1),
                ..PLAIN
            },
            Act {
                secs: 80.0,
                fade: 6.0,
                on: &["hail", "am_thunder_storm_su"],
                sky: || both(green(0.7), flashes(0.9, 0.3, [10_000.0, 20_000.0])),
                thunder: Thunder::Real(1.2),
                bolts: Some(Bolts { every: [9.0, 20.0], far: [200.0, 1200.0], aside: 0.14 }),
                sea: Some(8),
                ..PLAIN
            },
            Act {
                secs: 50.0,
                fade: 18.0,
                on: &["am_shower_clear_su", "am_shower_clear_au"],
                thunder: Thunder::Real(0.5),
                sea: Some(4),
                seen: &[(RAINBOW, 1.0)],
                ..PLAIN
            },
        ],
    },
    Wonder {
        name: "Eye of the hurricane",
        help: "In the middle of a hurricane it is calm. Then the other wall comes.",
        hours: None,
        sun: None,
        snow: None,
        when: When::Warm,
        seasons: SUMMER | AUTUMN,
        comes: "In summer and autumn, out of a storm.",
        out_of: [STORM | HURRICANE, OVERCAST | WET | HURRICANE],
        clears: false,
        picture: false,
        acts: &[
            Act {
                secs: 60.0,
                fade: 15.0,
                on: &["am_hurricane_au", "am_hurricane"],
                sky: || flashes(0.3, 0.7, [15_000.0, 30_000.0]),
                thunder: Thunder::Real(1.0),
                sea: Some(12),
                leads: Leads::Within(SOONER),
                ..PLAIN
            },
            // Clouds stand all around, and above there is the open sky.
            Act {
                secs: 50.0,
                fade: 14.0,
                on: EYE,
                sky: || flashes(0.0, 1.0, [15_000.0, 30_000.0]),
                thunder: Thunder::Silent,
                sea: Some(6),
                ..PLAIN
            },
            // The sea rises before the other wall is there.
            Act {
                secs: 25.0,
                fade: 14.0,
                on: EYE,
                sky: || flashes(0.0, 1.0, [15_000.0, 30_000.0]),
                thunder: Thunder::Silent,
                sea: Some(8),
                ..PLAIN
            },
            Act {
                secs: 90.0,
                fade: 7.0,
                on: &["am_hurricane_au", "am_hurricane"],
                sky: || both(flashes(0.6, 0.4, [15_000.0, 30_000.0]), [stops(-0.3)]),
                thunder: Thunder::Real(1.3),
                bolts: Some(Bolts { every: [12.0, 25.0], far: [150.0, 900.0], aside: 0.14 }),
                sea: Some(12),
                ..PLAIN
            },
        ],
    },
    Wonder {
        name: "Blood moon",
        help: "The moon goes through the shadow of the earth, large and red.",
        hours: Some([21.0, 4.5]),
        sun: None,
        snow: None,
        when: When::Ever,
        seasons: ANY,
        comes: "On clear nights, in every season.",
        out_of: [OPEN, OPEN],
        clears: false,
        picture: true,
        acts: &[
            // The moon alone, full and white.
            Act {
                secs: 8.0,
                fade: 8.0,
                on: &["am_clear_cool_su", "am_clear_su", "am_clear"],
                sky: || moonlight(1.0),
                sea: Some(1),
                seen: &[(MOON, 1.0)],
                over: Some([-1.3, -1.02]),
                leads: Leads::Within(2.0),
                ..PLAIN
            },
            // The shadow creeps over it, and the land loses its light with it.
            Act {
                secs: 62.0,
                fade: 62.0,
                on: &["am_clear_cool_su", "am_clear_su", "am_clear"],
                sky: || moonlight(0.2),
                sea: Some(1),
                seen: &[(MOON, 1.0)],
                over: Some([-1.02, -0.425]),
                leads: Leads::Within(7.0),
                ..PLAIN
            },
            Act {
                fade: 5.0,
                on: &["am_clear_cool_su", "am_clear_su", "am_clear"],
                sky: || moonlight(0.0),
                sea: Some(1),
                seen: &[(MOON, 1.0)],
                over: Some([-0.425, 0.2]),
                ..PLAIN
            },
        ],
    },
    Wonder {
        name: "Ghost fog",
        help: "Thick fog from the sea swallows the city and its lights.",
        hours: Some([20.0, 8.0]),
        sun: None,
        snow: None,
        when: When::Ever,
        // The fog of the sea, from November to March.
        seasons: WINTER | 1 << 7 | 1 << 2,
        comes: "On nights and mornings from late autumn to early spring.",
        out_of: [OPEN | FOG, OPEN | MANY | OVERCAST | FOG],
        clears: false,
        picture: false,
        acts: &[
            Act {
                secs: 25.0,
                fade: 20.0,
                on: &["am_seafog_au", "am_seafog_w", "am_seafog"],
                sea: Some(1),
                leads: Leads::Out,
                ..PLAIN
            },
            Act {
                fade: 30.0,
                on: &["am_veryfoggy_au", "am_veryfoggy_w", "am_veryfoggy"],
                sea: Some(0),
                ..PLAIN
            },
        ],
    },
    Wonder {
        name: "Sahara dust",
        help: "Dust from Africa: a milky sky, a pale sun and a golden sunset.",
        hours: Some([7.0, 20.0]),
        sun: None,
        snow: None,
        when: When::Warm,
        seasons: SUMMER,
        comes: "On fair days in summer.",
        out_of: [OPEN, OPEN | MANY | WIND],
        clears: false,
        picture: false,
        acts: &[Act { fade: 20.0, on: &["am_haze_su", "am_haze", "am_clear_su"], sky: dust, sea: Some(2), ..PLAIN }],
    },
    Wonder {
        name: "Wildfire smoke",
        help: "The Grassrivers burn. The day is dark and orange.",
        hours: Some([8.0, 19.5]),
        sun: None,
        snow: None,
        when: When::Warm,
        seasons: SPRING,
        comes: "On dry days in spring.",
        out_of: [OPEN | WIND, OPEN | MANY | WIND],
        clears: false,
        picture: false,
        acts: &[Act {
            fade: 20.0,
            on: &["am_veryhaze_su", "am_veryhaze", "am_haze"],
            sky: smoke,
            sea: Some(3),
            ..PLAIN
        }],
    },
    Wonder {
        name: "Sun shower",
        help: "It rains while the low sun shines. Turn away from the sun: a double rainbow.",
        hours: Some([15.5, 19.5]),
        sun: Some([10.0, 24.0]),
        snow: None,
        when: When::Warm,
        seasons: SUMMER | AUTUMN,
        comes: "Late in the day in summer and autumn, as a shower goes.",
        out_of: [SHOWER | RAIN, OPEN | MANY | OVERCAST | SHOWER | RAIN],
        clears: true,
        picture: true,
        acts: &[Act {
            fade: 12.0,
            on: &["am_shower_clear_su", "am_shower_clear_au", "am_shower_thin_su"],
            sky: || sun([1.25, 1.12, 0.92]).to_vec(),
            sea: Some(2),
            seen: &[(RAINBOW, 1.0)],
            ..PLAIN
        }],
    },
    Wonder {
        name: "Three suns",
        help: "Ice crystals in the cold air: a ring around the sun, and two more suns beside it.",
        hours: Some([13.5, 17.0]),
        sun: Some([10.0, 28.0]),
        snow: None,
        when: When::Cold,
        seasons: WINTER,
        comes: "On clear days in winter, or while snow lies.",
        out_of: [OPEN, OPEN],
        clears: false,
        picture: true,
        acts: &[Act {
            fade: 15.0,
            on: &["am_clear_w", "am_sunny_w", "am_clear"],
            sky: cold,
            sea: Some(1),
            seen: &[(HALO, 1.0)],
            ..PLAIN
        }],
    },
    Wonder {
        name: "Thundersnow",
        help: "A snowstorm with lightning. The whole white city lights up.",
        hours: None,
        sun: None,
        snow: Some(BLIZZARD),
        when: When::Ever,
        seasons: WINTER,
        comes: "While snow falls.",
        out_of: [WET, MANY | OVERCAST | WET],
        clears: false,
        picture: false,
        acts: &[Act {
            fade: 12.0,
            on: &["am_thunder_storm_au", "am_thunder_storm_su", "am_thunder_storm"],
            sky: || both(flashes(0.3, 0.55, [9000.0, 16_000.0]), [(colours::BOLT_LIGHT, Change::Times(1.6))]),
            // Snow swallows sound.
            thunder: Thunder::Real(0.7),
            bolts: Some(Bolts { every: [20.0, 45.0], far: [200.0, 1200.0], aside: 0.12 }),
            sea: Some(7),
            ..PLAIN
        }],
    },
    Wonder {
        name: "Whiteout",
        help: "Snow and wind until you see nothing. Then the sun comes out over fresh snow.",
        hours: Some([8.0, 17.0]),
        sun: None,
        snow: Some(BLIZZARD_2),
        when: When::Ever,
        seasons: WINTER,
        comes: "While snow falls.",
        out_of: [OVERCAST | WET, MANY | OVERCAST | WET | FOG | WIND],
        clears: true,
        picture: false,
        acts: &[
            Act {
                secs: 100.0,
                fade: 15.0,
                on: &["am_veryfoggy_w", "am_veryfoggy", "am_heavyrain"],
                sea: Some(8),
                ..PLAIN
            },
            Act {
                secs: 60.0,
                fade: 20.0,
                on: &["am_clear_w", "am_sunny_w", "am_clear"],
                sky: cold,
                sea: Some(3),
                // What the storm left in the air.
                seen: &[(HALO, 0.8)],
                ..PLAIN
            },
        ],
    },
];

/// The sky over the eye of a hurricane.
const EYE: &[&str] = &["am_convection_su", "am_convection_au", "am_clear"];

/// Which act snows, of those that are of falling snow: all but the clear ones.
fn snows(act: &Act) -> bool {
    !act.on.iter().any(|on| on.contains("clear") || on.contains("sunny"))
}

/// One that is on.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Run {
    which: usize,
    act: usize,
    /// How long this act has gone on (s).
    at: f32,
    /// When the next bolt of our own is to strike, by that.
    next: f32,
    dice: u64,
    /// The type of the game's weather that is on for it (-1: none is known).
    ty: i32,
    /// An act without an end ends after so long (s).
    lasts: f32,
    /// It was begun from the menu.
    by_hand: bool,
    /// How long it has waited for the sky or for the clock (s): no longer than this in all.
    waited: f32,
}

const WAITS_FOR: f32 = 90.0;

/// From the menu one comes in no more slowly than this (s), light and clouds together, and what was seen in the sky of another goes within the second: whoever looks through
/// them is to see each as it is.
const AT_ONCE: f32 = 6.0;
const GOES: f32 = 2.5;
/// Most of the acts that only lead to the next ([`Leads::Within`]) take no longer than this then (s), and the next comes in no more slowly.
const SOONER: f32 = 8.0;

/// What a step of one comes to.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Same,
    /// Another act has begun.
    Next,
    Over,
}

impl Run {
    /// `by_itself`: it came so, and goes so.
    fn new(which: usize, seed: u64, by_itself: bool) -> Run {
        let mut r = Run { which, act: 0, at: 0.0, next: 0.0, dice: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1, ty: -1, lasts: ON, by_hand: !by_itself, waited: 0.0 };
        if by_itself {
            r.lasts = r.draw(LASTS);
        } else {
            r.act = ALL[which].acts.iter().position(|a| a.leads != Leads::Out).unwrap_or(0);
        }
        r.plan();
        r
    }

    fn act(&self) -> &'static Act {
        &ALL[self.which].acts[self.act]
    }

    /// How long this act is, and how long it takes to come in (s).
    fn times(&self) -> [f32; 2] {
        let act = self.act();
        if !self.by_hand {
            return [act.secs, if self.act == 0 { act.fade.max(SLOWLY.min(act.secs * 0.8)) } else { act.fade }];
        }
        let before = &ALL[self.which].acts[..self.act];
        let secs = if let Leads::Within(secs) = act.leads { act.secs.min(secs) } else { act.secs };
        // Where something goes over the sun or the moon the light goes with that.
        let with_it = act.over.is_some() && secs.is_finite();
        let most = match before.last() {
            None | Some(Act { leads: Leads::Out, .. }) => AT_ONCE.max(if with_it { secs } else { 0.0 }),
            _ if with_it => secs,
            Some(Act { leads: Leads::Within(_), .. }) => SOONER,
            _ => secs,
        };
        [secs, act.fade.min(most)]
    }

    /// How long what is no longer to be seen in the sky takes to go (s).
    fn goes(&self) -> f32 {
        let fade = self.times()[1];
        if self.by_hand { fade.min(GOES) } else { fade }
    }

    /// A number from the first to the second.
    fn draw(&mut self, [from, to]: [f32; 2]) -> f32 {
        self.dice ^= self.dice << 13;
        self.dice ^= self.dice >> 7;
        self.dice ^= self.dice << 17;
        from + (to - from) * ((self.dice >> 40) as f32 / (1u32 << 24) as f32)
    }

    /// When the next bolt strikes; the first of an act only once that is there.
    fn plan(&mut self) {
        let act = self.act();
        let fade = self.times()[1];
        self.next = act.bolts.as_ref().map_or(f32::INFINITY, |b| self.at.max(fade) + self.draw(b.every));
    }

    /// It goes on by so many seconds.
    fn goes_on(&mut self, took: f32) -> Step {
        self.at += took;
        if self.at < self.times()[0].min(self.lasts) {
            return Step::Same;
        }
        if self.act + 1 >= ALL[self.which].acts.len() {
            return Step::Over;
        }
        (self.act, self.at, self.ty) = (self.act + 1, 0.0, -1);
        self.plan();
        Step::Next
    }

    /// How far the moon is over the sun, or the shadow over the moon. It gets slower towards the middle and faster away from it, so that the last and the first of the light are
    /// seen for some seconds. In an act without an end it goes on for so long (s) and stays there.
    fn over(&self) -> Option<f32> {
        const GOES_ON: f32 = 300.0;
        let act = self.act();
        let [from, to] = act.over?;
        let at = (self.at / self.times()[0].min(GOES_ON)).clamp(0.0, 1.0);
        let by = match to.abs() - from.abs() {
            d if d < -0.01 => 1.0 - (1.0 - at) * (1.0 - at),
            d if d > 0.01 => at * at,
            _ => at,
        };
        Some(from + (to - from) * by)
    }

    /// Whether a bolt is to strike now: how far off, and how far to a side.
    fn strikes(&mut self) -> Option<[f32; 2]> {
        let b = self.act().bolts.as_ref().filter(|_| self.at >= self.next)?;
        let (far, aside) = (self.draw(b.far), self.draw([-b.aside, b.aside]));
        self.plan();
        Some([far, aside])
    }
}

struct State {
    on: Option<Run>,
    /// Which one is asked for: begin it, or (none) end the one that is on.
    asked: Option<Option<usize>>,
    /// So long the game's weather takes to come back once none is on (s), and whether it is to be fair then.
    leaves: f32,
    fair: bool,
    chance: Chance,
    picture: Picture,
}

/// When the next one comes by itself, and which.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Chance {
    /// How long he has played since one was on (s), and how much more or less than usual that is to be (0 to 1).
    played: f32,
    luck: f32,
    /// Those that came since all had come, a bit each; and which one was the last (none of them: there was none).
    came: u32,
    last: u32,
}

/// What decides whether one can come now.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Now {
    /// A mission has the weather.
    pub(crate) mission: bool,
    /// Nothing else has it: no mission, no script, and none is picked in the menu.
    pub(crate) quiet: bool,
    /// It is a time of falling snow.
    pub(crate) snow: bool,
    /// Snow lies.
    pub(crate) white: bool,
    /// Something can be shown in the sky.
    pub(crate) picture: bool,
    /// How much of the sky is without thick clouds, rain or fog (0 to 1).
    pub(crate) open: f32,
    /// The hour of the clock (of 24).
    pub(crate) hour: f32,
    /// How high the sun is (degrees), if that is known.
    pub(crate) sun: Option<f32>,
    /// The season's rank (0: Winter 1, to 7: Autumn 2).
    pub(crate) season: u8,
    /// What weathers are on screen, one or in a change two (a bit for each, [`CLEAR`] and so on).
    pub(crate) on: u16,
}

impl Wonder {
    /// Whether it can come at this time of the year.
    fn in_season(&self, now: Now) -> bool {
        // (Those of falling snow have their time from that.)
        let is = settings::rare_in_any_season() || self.snow.is_some() || self.seasons >> (now.season & 7) & 1 != 0;
        match self.when {
            When::Ever => is,
            When::Warm => is && !now.white,
            When::Cold => is || now.white,
        }
    }

    /// Whether it is the time of day for it. What the sun makes in the sky comes in the morning, too: with the sun as high as it is to be.
    fn has_its_hour(&self, now: Now) -> bool {
        let sun = self.sun.zip(now.sun).map(|([from, to], is)| (from..=to).contains(&is));
        if self.picture && let Some(sun) = sun { sun } else { sun != Some(false) && self.hours.is_none_or(|h| within(h, now.hour)) }
    }

    /// Whether what is on screen goes over into it as weather does.
    fn follows(&self, on: u16) -> bool {
        on & self.out_of[0] != 0 && on & !self.out_of[1] == 0
    }
}

impl Chance {
    const NONE: Chance = Chance { played: 0.0, luck: 0.5, came: 0, last: ALL.len() as u32 };

    /// One is on now: the next is to come only after another wait.
    fn begins(&mut self, which: usize, seed: u64) {
        (self.came, self.last) = (self.came | 1 << which, which as u32);
        (self.played, self.luck) = (0.0, (seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) as f32 / (1u32 << 24) as f32);
    }

    /// He plays on by so many seconds. Which one comes now, if one does. `often`: by [`settings::RARE`].
    fn goes_on(&mut self, took: f32, often: u8, now: Now, seed: u64) -> Option<usize> {
        let wait = WAITS[usize::from(often).min(WAITS.len() - 1)] * (1.0 - GIVE + 2.0 * GIVE * self.luck);
        self.played += took;
        if self.played < wait || !now.quiet {
            return None;
        }
        // Those that are to come and can at this time of the year, at whatever hour. Once all of them came each can come again.
        let can = |w: &Wonder| (w.snow.is_none() || now.snow) && (!w.picture || now.picture) && w.in_season(now);
        let all = ALL.iter().enumerate().filter(|(i, w)| can(w) && comes(*i)).fold(0u32, |all, (i, _)| all | 1 << i);
        // Once all of them came each can come again.
        if all & !self.came == 0 {
            self.came &= !all;
        }
        let fits = |w: &Wonder| w.follows(now.on) && w.has_its_hour(now);
        // (Not the last one again, unless there is no other.)
        let others = Some(all & !(1 << self.last)).filter(|others| *others != 0).unwrap_or(all);
        let here = |of: u32| -> Vec<usize> { (0..ALL.len()).filter(|i| of >> i & 1 != 0 && fits(&ALL[*i])).collect() };
        let mut some = here(others & !self.came);
        if some.is_empty() && self.played > wait * (1.0 + HOLDS_UP) {
            some = here(others);
        }
        (!some.is_empty()).then(|| some[(seed.wrapping_mul(0xD6E8_FEB8_6659_FD93) >> 33) as usize % some.len()])
    }

    fn text(self) -> String {
        format!("played = {:.0}\r\nluck = {:.3}\r\ncame = {}\r\nlast = {}\r\n", self.played, self.luck, self.came, self.last)
    }

    fn read(text: &str) -> Chance {
        let of = |key: &str| text.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == key).map(|(_, v)| v.trim());
        let number = |key: &str| of(key).and_then(|v| v.parse::<f32>().ok()).filter(|v| v.is_finite() && *v >= 0.0);
        Chance {
            played: number("played").unwrap_or(0.0),
            luck: number("luck").unwrap_or(0.5).min(1.0),
            came: of("came").and_then(|v| v.parse().ok()).filter(|c| *c < 1u32 << ALL.len()).unwrap_or(0),
            last: of("last").and_then(|v| v.parse().ok()).filter(|c| *c <= ALL.len() as u32).unwrap_or(ALL.len() as u32),
        }
    }
}

static STATE: Mutex<State> = Mutex::new(State { on: None, asked: None, leaves: ENDS, fair: false, chance: Chance::NONE, picture: Picture::NONE });
/// Where [`Chance`] is kept from one start to the next.
static FILE: OnceLock<PathBuf> = OnceLock::new();

/// By what the settings know one, and whether it may come by itself.
pub(crate) fn key(which: usize) -> u32 {
    crate::sky::joaat(ALL[which].name)
}

pub(crate) fn comes(which: usize) -> bool {
    settings::ticked(settings::Ticks::Rare, key(which))
}

/// At the start: what was played since the last one, and which came already.
pub(crate) fn keep_in(file: PathBuf) {
    if let Some(text) = crate::place::kept(&file) {
        state().chance = Chance::read(&text);
    }
    _ = FILE.set(file);
}

fn keep(chance: Chance) {
    static LAST: AtomicU32 = AtomicU32::new(0);
    if let Some(file) = FILE.get() {
        crate::place::keep(file, &LAST, "when a rare weather came last", move |_| chance.text());
    }
}

/// How rough the sea is to be (-1: as the game has it), for the script; and whether it was told.
static SEA: AtomicI32 = AtomicI32::new(-1);
static SEA_TOLD: AtomicI32 = AtomicI32::new(-1);
/// The clock is to be brought to the hours of the one that was begun from the menu.
static SETS_CLOCK: AtomicBool = AtomicBool::new(false);
/// It waits for that as long as less than so much of the sun's light is there and the moon goes: that is off the sun first, or both would set together.
const SHINES_AGAIN: f32 = 0.5;
static COVERED_STILL: AtomicBool = AtomicBool::new(false);

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Which one is on, or will be in a moment.
pub(crate) fn on() -> Option<usize> {
    let s = state();
    s.asked.unwrap_or(s.on.map(|r| r.which))
}

/// From the menu: begins this one, or ends it if it is on.
pub(crate) fn toggle(which: usize) {
    let begin = (on() != Some(which) && which < ALL.len()).then_some(which);
    state().asked = Some(begin);
}

/// Ends the one that is on.
pub(crate) fn stop() {
    let mut s = state();
    if s.on.is_some() || s.asked.is_some() {
        s.asked = Some(None);
    }
}

/// The type of the game's weather that is to be held now, and how long it takes to come in (s): clouds need their time, also where the light is another sooner.
pub(crate) fn holds() -> Option<(i32, f32)> {
    let s = state();
    s.on.filter(|r| r.ty >= 0 && s.asked != Some(None)).map(|r| (r.ty, r.times()[1].max(AT_ONCE)))
}

/// So long the game's own weather takes to come back.
pub(crate) fn leaves() -> f32 {
    state().leaves
}

/// Whether the last one leaves a fair weather behind ([`Wonder::clears`]).
pub(crate) fn leaves_fair() -> bool {
    state().fair
}

/// One is on that came by itself: the weather it came out of waits for its end.
pub(crate) fn came_by_itself() -> bool {
    state().on.is_some_and(|r| !r.by_hand)
}

/// What kind of snow falls in this type of the game's weather because one of ours has it on, if any does: in one that is not of falling snow it rains, whatever the menu
/// has rain turn to. `None`: none of ours has it on, and that goes as ever.
pub(crate) fn snow_in(ty: i32) -> Option<Option<u8>> {
    let r = state().on.filter(|r| r.ty == ty)?;
    Some(ALL[r.which].snow.filter(|_| snows(r.act())))
}

/// Whether an hour of the clock is within these, which may go past midnight.
fn within([from, to]: [f32; 2], hour: f32) -> bool {
    if from <= to { (from..=to).contains(&hour) } else { hour >= from || hour <= to }
}

/// The middle of them.
fn middle([from, to]: [f32; 2]) -> f32 {
    let to = if to < from { to + 24.0 } else { to };
    ((from + to) * 0.5).rem_euclid(24.0)
}

/// With each update of the game's weather. `took`: how long ago the last one was (s); `find`: the type with this name in the game's files; `seed`: another number
/// each time.
pub(crate) fn tick(took: f32, now: Now, seed: u64, find: impl Fn(&str) -> Option<i32>) {
    let took = took.clamp(0.0, FRAME);
    let mut s = state();
    if now.mission && (s.on.is_some() || s.asked.is_some()) {
        s.asked = Some(None);
    }
    s.picture.height = now.sun;
    let asked = s.asked.take();
    let by_itself = if s.on.is_none() && asked.is_none() { s.chance.goes_on(took, settings::value(settings::RARE), now, seed) } else { None };
    let mut begins = false;
    match asked.or(by_itself.map(Some)) {
        Some(Some(which)) if !now.mission => {
            tracing::info!("rare weather: {} begins{}", ALL[which].name, if by_itself.is_some() { " by itself" } else { "" });
            (s.on, s.fair, begins) = (Some(Run::new(which, seed, by_itself.is_some())), false, true);
            SETS_CLOCK.store(by_itself.is_none() && ALL[which].hours.is_some(), Ordering::Release);
            s.chance.begins(which, seed);
            keep(s.chance);
        }
        Some(_) if s.on.is_some() => {
            tracing::info!("rare weather: {} is ended{}", ALL[s.on.map_or(0, |r| r.which)].name, if now.mission { " by a mission" } else { "" });
            let within = if now.mission { GIVES_WAY } else { ENDS };
            (s.on, s.leaves, s.fair) = (None, within, false);
            s.picture.go(&[], within, true, within, 0.0);
            nothing(within);
        }
        _ => {}
    }
    let Some(mut r) = s.on else {
        if s.chance.played % KEEPS < took {
            keep(s.chance);
        }
        // What is still to be seen of the last one.
        let left = s.picture.next(took, None, now.open);
        show(left, &s.picture);
        return;
    };
    let step = match begins {
        true => Step::Next,
        // The same picture as before is still going, clouds are, or the clock is on its way or waits for the last one's moon.
        _ if r.waited < WAITS_FOR && (s.picture.waits() || crate::clock::lapses().is_some() || SETS_CLOCK.load(Ordering::Acquire) && COVERED_STILL.load(Ordering::Acquire)) => {
            r.waited += took;
            Step::Same
        }
        _ => r.goes_on(took),
    };
    match step {
        Step::Over => {
            tracing::info!("rare weather: {} is over", ALL[r.which].name);
            (s.on, s.leaves, s.fair) = (None, LEAVES, !r.by_hand && ALL[r.which].clears);
            s.picture.go(&[], LEAVES, false, LEAVES, 0.0);
            nothing(LEAVES);
            let sight = s.picture.next(took, None, now.open);
            show(sight, &s.picture);
            return;
        }
        Step::Next => {
            let (act, [_, fade]) = (r.act(), r.times());
            r.ty = act.on.iter().find_map(|name| find(name)).unwrap_or(-1);
            if r.ty < 0 {
                tracing::warn!("rare weather: the game has none of {:?}", act.on);
            }
            colours::set(&(act.sky)(), fade);
            bolts::set_thunder(act.thunder);
            SEA.store(act.sea.unwrap_or(-1), Ordering::Release);
            s.picture.go(act.seen, fade, r.by_hand, r.goes(), (seed >> 20 & 0xFFFF) as f32 / 65_536.0);
            // Nobody is to miss it because the camera looks another way.
            if let Some((_, way)) = crate::snow::native::eye_and_way() {
                s.picture.lies([way[0], way[1]]);
            }
            tracing::info!("rare weather: {}, act {} of {}: over type #{}, comes in {fade:.0} s", ALL[r.which].name, r.act + 1, ALL[r.which].acts.len(), r.ty);
        }
        Step::Same => {}
    }
    if let Some([far, aside]) = r.strikes()
        && let Some((eye, way)) = crate::snow::native::eye_and_way()
    {
        bolts::strike(bolts::before(eye, [way[0], way[1]], aside, far));
    }
    let sight = s.picture.next(took, r.over(), now.open);
    show(sight, &s.picture);
    s.on = Some(r);
}

/// How much of a part of the picture is seen with the sun so high (degrees): a rainbow and a halo are its light, and the camera shows more of that as the sun goes
/// down; an aurora, meteors and stars need the dark.
fn lit(part: usize, sun: f32) -> f32 {
    let up = |from: f32, to: f32| ((sun - from) / (to - from)).clamp(0.0, 1.0);
    match part {
        RAINBOW | HALO => up(0.0, 8.0),
        AURORA | METEORS | POLARIS => 1.0 - up(-12.0, -4.0),
        MOON => 1.0 - up(-9.0, -3.0),
        ECLIPSE => up(-6.0, -1.0),
        _ => 1.0,
    }
}

/// Whether it is light or dark enough for a part to come with the sun so high (0 to 1): the stars begin as points once it is night, however soon that is.
fn due(part: usize, sun: f32) -> f32 {
    match part {
        ECLIPSE => ((sun - 4.0) / 8.0).clamp(0.0, 1.0),
        _ => (lit(part, sun) * 2.5).min(1.0),
    }
}

/// Has this be seen, and the light and what the game has in the sky be as it needs them.
fn show(sight: Option<Sight>, picture: &Picture) {
    let ((hides, left), sun) = (picture.hides(), picture.height);
    COVERED_STILL.store(left.light < SHINES_AGAIN && !picture.of(ECLIPSE).stays, Ordering::Release);
    colours::on_top(if left == Sun::WHOLE { Vec::new() } else { covered(left) });
    colours::hide(hides.map(|(part, much)| much * sun.map_or(1.0, |sun| lit(part, sun))));
    let sight = sight.map(|mut s| {
        PARTS.iter().for_each(|i| s.numbers[*i] *= sun.map_or(1.0, |sun| lit(*i, sun)));
        s
    });
    #[cfg(test)]
    tests::SHOWN.set(sight);
    sights::show(sight);
}

/// All as the game has it again, within so many seconds.
fn nothing(takes: f32) {
    colours::set(&[], takes);
    bolts::set_thunder(Thunder::Own);
    SEA.store(-1, Ordering::Release);
}

/// The native that says how rough the sea is by the scale of Beaufort (-1: as the game has it), and whether at once.
const BEAUFORT: u64 = 0x077E_C096_03F2_1411;

/// The sun of the afternoon sinks by at most about so many degrees in an hour.
const SINKS: f32 = 13.0;

/// How far the clock is to go (s of its own) for a sun of the afternoon that is this high now to be in the middle of these heights (degrees).
fn sinks([from, to]: [f32; 2], is: f32) -> i64 {
    if is.is_finite() { ((is - (from + to) * 0.5) / SINKS * 3600.0) as i64 } else { 0 }
}

/// How far the clock is to go (s of its own) from this hour, with the sun so high, for one that is made for these hours and heights of the sun: on to the middle of its hours. Of
/// an afternoon the sun tells, also a little later than those hours: it goes on to where that is right. Only a sun that is too low already in those hours has it go back a
/// little, as it would take a day to get there otherwise.
fn way(hours: [f32; 2], wanted: Option<[f32; 2]>, hour: f32, sun: Option<f32>) -> i64 {
    let sun = wanted.zip(sun);
    if let Some((wanted, is)) = sun.filter(|(wanted, is)| hour >= hours[0] && *is >= wanted[0]) {
        return if is <= wanted[1] { 0 } else { sinks(wanted, is) };
    }
    if !within(hours, hour) {
        return ((middle(hours) - hour).rem_euclid(24.0) * 3600.0) as i64;
    }
    sun.map_or(0, |(wanted, is)| sinks(wanted, is))
}

/// The same on the way there, with so far to go as it seemed till now: the sun tells it better, once it is that of the right afternoon.
fn still(hours: [f32; 2], wanted: [f32; 2], hour: f32, left: i64, sun: f32) -> Option<i64> {
    let by = sinks(wanted, sun);
    match left {
        left if left > 0 => (hour >= 12.0 && left < 8 * 3600).then(|| by.max(((hours[0] - hour) * 3600.0) as i64)),
        _ => Some(by),
    }
}

/// How high the sun is now (degrees).
fn sun_height() -> Option<f32> {
    #[cfg(test)]
    if let Some(height) = tests::SUN.get() {
        return Some(height);
    }
    crate::snow::native::sun_height()
}

/// Each frame, from the script: what only a native can do.
pub(crate) fn frame(api: &Api) {
    let sea = SEA.load(Ordering::Acquire);
    let told = SEA_TOLD.load(Ordering::Acquire);
    if told != sea && api.has_native(BEAUFORT) {
        // Not taken back from somebody who has it another way by now.
        let anothers = sea < 0 && crate::snow::native::sea_told().is_some_and(|is| is != told as f32);
        if !anothers {
            api.native(BEAUFORT, &[u64::from(sea as u32), 0]);
        }
        SEA_TOLD.store(sea, Ordering::Release);
    }
    // The clock runs to the hours of the one that was begun from the menu, as long as that is on.
    let wanted = on().and_then(|which| Some((ALL[which].hours?, ALL[which].sun)));
    let (Some((hours, height)), Some(hour)) = (wanted, crate::clock::hour()) else { return crate::clock::rest() };
    if SETS_CLOCK.load(Ordering::Acquire) {
        crate::clock::rest();
        if !COVERED_STILL.load(Ordering::Acquire) {
            SETS_CLOCK.store(false, Ordering::Release);
            crate::clock::lapse(way(hours, height, hour, sun_height()));
        }
    } else if let (Some(left), Some(height), Some(sun)) = (crate::clock::lapses(), height, sun_height())
        && let Some(by) = still(hours, height, hour, left, sun)
    {
        crate::clock::lapses_on(by);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Free play at noon in winter, under a clear sky.
    const NOW: Now = Now { mission: false, quiet: true, snow: false, white: false, picture: true, open: 1.0, hour: 12.0, sun: None, season: 0, on: CLEAR };

    /// None is on, and none is asked for.
    pub(crate) fn none() {
        *state() = State { on: None, asked: None, leaves: ENDS, fair: false, chance: Chance::NONE, picture: Picture::NONE };
        SEA.store(-1, Ordering::Release);
        SETS_CLOCK.store(false, Ordering::Release);
    }

    /// None is on, and only this one is to come, as soon as it can (where they come often).
    pub(crate) fn comes_next(name: &str) {
        none();
        for (i, w) in ALL.iter().enumerate() {
            if comes(i) != (w.name == name) {
                settings::toggle(settings::Ticks::Rare, key(i));
            }
        }
        state().chance = Chance { played: WAITS[3], luck: 0.0, ..Chance::NONE };
    }

    fn known(name: &str) -> Option<i32> {
        let hash = crate::sky::joaat(name);
        crate::names::TYPE_NAMES.iter().position(|n| n.0 == hash).map(|i| i as i32 + 17).or_else(|| (name == "hail").then_some(3))
    }

    pub(crate) static ONE: Mutex<()> = Mutex::new(());

    thread_local! {
        /// What was said last that there is to be seen in the sky.
        pub(crate) static SHOWN: std::cell::Cell<Option<Sight>> = const { std::cell::Cell::new(None) };
        /// How high the sun is, where the game says nothing of it.
        pub(crate) static SUN: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
    }

    /// One of those that come by themselves does so as soon as its hour and its weather are there.
    pub(crate) fn come_soon() {
        state().chance.played = 1.0e5;
    }

    /// For how long the one that is on has waited (s).
    pub(crate) fn waited() -> f32 {
        state().on.map_or(0.0, |r| r.waited)
    }

    /// What there still is of them, or of what they changed.
    pub(crate) fn left() -> Vec<&'static str> {
        let s = state();
        let all = [
            ("one is on, or asked for", s.on.is_some() || s.asked.is_some()),
            ("something is to be seen", s.picture.is_seen() || SHOWN.get().is_some()),
            ("the sun is covered", s.picture.sun != Sun::WHOLE || COVERED_STILL.load(Ordering::Acquire)),
            ("the sea is another", SEA.load(Ordering::Acquire) != -1 || SEA_TOLD.load(Ordering::Acquire) != -1),
            ("thunder is another", bolts::thunder() != Thunder::Own),
        ];
        all.into_iter().filter_map(|(what, is)| is.then_some(what)).collect()
    }

    /// Each has acts with a weather that the game has, and only the last of them may go on without an end. Names and helps are short enough for the menu.
    #[test]
    fn each_is_whole() {
        for w in &ALL {
            assert!(!w.acts.is_empty() && w.name.len() <= 24 && w.help.len() <= 100, "{}", w.name);
            for (i, act) in w.acts.iter().enumerate() {
                assert!(act.on.iter().any(|on| known(on).is_some()), "{} {i}", w.name);
                assert!(act.on.iter().all(|on| *on == "hail" || known(on).is_some()), "{} {i}: {:?}", w.name, act.on);
                assert!(act.secs.is_finite() || i + 1 == w.acts.len(), "{} {i}", w.name);
                assert!(act.fade <= act.secs && act.fade >= 1.0 && act.sea.is_none_or(|s| (0..=12).contains(&s)));
                assert!(act.seen.iter().all(|s| s.0 < 64) && act.over.is_none_or(|m| m[0] < m[1]), "{} {i}", w.name);
                for (which, change) in (act.sky)() {
                    let v = match change { Change::To(v) | Change::Times(v) | Change::Least(v) | Change::Most(v) | Change::Rate(v) => v };
                    assert!(usize::from(which) < colours::VALUES && v.is_finite(), "{} {i} {which}", w.name);
                }
                let mut ids: Vec<u16> = (act.sky)().iter().map(|c| c.0).collect();
                ids.sort_unstable();
                assert!(ids.windows(2).all(|w| w[0] != w[1]), "{} {i}: one is said twice", w.name);
                if let Some(b) = &act.bolts {
                    assert!(b.every[0] >= 5.0 && b.every[0] < b.every[1] && b.far[0] >= 100.0 && b.far[0] < b.far[1] && b.aside <= 0.2);
                }
            }
            assert_eq!(w.snow.is_some(), matches!(w.name, "Thundersnow" | "Whiteout"));
        }
        let mut names: Vec<_> = ALL.iter().map(|w| w.name).collect();
        names.sort_unstable();
        assert!(names.windows(2).all(|w| w[0] != w[1]));
    }

    /// Act after act, each as long as it is to be, and then it is over; one without an end goes on.
    #[test]
    fn act_after_act() {
        for (which, w) in ALL.iter().enumerate() {
            let mut r = Run::new(which, 77, false);
            let first = r.act;
            let (mut gone, mut acts) = (0.0f32, first + 1);
            let ends = w.acts.iter().all(|a| a.secs.is_finite());
            loop {
                gone += 0.05;
                match r.goes_on(0.05) {
                    Step::Same => {}
                    Step::Next => acts += 1,
                    Step::Over => break,
                }
                if gone > 900.0 {
                    break;
                }
            }
            assert_eq!(acts, w.acts.len(), "{}", w.name);
            let all: f32 = (first..w.acts.len()).map(|act| Run { act, ..r }.times()[0]).sum();
            assert_eq!(ends, gone < 900.0, "{}", w.name);
            assert!(!ends || (gone - all).abs() < 1.0, "{}: {gone} of {all}", w.name);
        }
    }

    /// The moon goes over the sun without a jump. By itself that takes its time; whoever begins it from the menu sees the sun covered within 20 seconds, for as long.
    #[test]
    fn the_sun_is_covered_soon_from_the_menu() {
        let covered = |by_itself: bool| {
            let mut r = Run::new(0, 77, by_itself);
            let (mut gone, mut was, mut dark) = (0.0f32, r.over().unwrap(), Vec::new());
            while !matches!(r.goes_on(0.05), Step::Over) {
                gone += 0.05;
                let is = r.over().unwrap();
                assert!(is >= was - 1e-4 && is - was < 0.02, "{gone}: {was} {is}");
                was = is;
                if is.abs() < 0.024 {
                    dark.push(gone);
                }
            }
            (dark[0], dark[dark.len() - 1] - dark[0], was)
        };
        let (itself, hand) = (covered(true), covered(false));
        assert!((60.0..75.0).contains(&itself.0) && (12.0..20.0).contains(&hand.0), "{itself:?} {hand:?}");
        assert!((itself.1 - hand.1).abs() < 1.0 && hand.1 > 50.0 && itself.2 > 0.95 && hand.2 > 0.95, "{itself:?} {hand:?}");
    }

    /// Our own bolts never come close after one another, and none before the act is there.
    #[test]
    fn bolts_have_pauses() {
        for (which, w) in ALL.iter().enumerate() {
            for seed in 1..20u64 {
                let mut r = Run::new(which, seed, false);
                let (mut gone, mut last) = (0.0f32, -100.0f32);
                while gone < 600.0 {
                    gone += 0.05;
                    match r.goes_on(0.05) {
                        Step::Over => break,
                        Step::Next => last = gone + r.times()[1] - 5.0,
                        Step::Same => {}
                    }
                    if let Some([far, aside]) = r.strikes() {
                        let b = r.act().bolts.as_ref().unwrap();
                        assert!(gone - last >= 4.9, "{}: {gone} after {last}", w.name);
                        assert!((b.far[0]..=b.far[1]).contains(&far) && aside.abs() <= b.aside);
                        last = gone;
                    }
                }
            }
        }
    }

    /// It is begun and ended from the menu, a mission ends it, and what it had on is the game's own again.
    #[test]
    fn it_is_put_on_and_ended() {
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        none();
        let find = |name: &str| known(name);
        let (free, mission) = (Now { snow: true, ..NOW }, Now { mission: true, quiet: false, snow: true, ..NOW });
        assert_eq!((on(), holds()), (None, None));
        let which = ALL.iter().position(|w| w.name == "Thundersnow").unwrap();
        toggle(which);
        assert_eq!((on(), holds()), (Some(which), None));
        tick(0.016, free, 5, find);
        let (ty, fade) = holds().unwrap();
        assert_eq!((Some(ty), fade), (known("am_thunder_storm_au"), AT_ONCE));
        assert_eq!((snow_in(ty), snow_in(ty + 1), SEA.load(Ordering::Relaxed)), (Some(Some(BLIZZARD)), None, 7));
        toggle(which);
        assert_eq!(on(), None);
        tick(0.016, free, 5, find);
        assert_eq!((on(), holds(), leaves(), SEA.load(Ordering::Relaxed)), (None, None, ENDS, -1));
        // Another one in place of it, and a mission.
        toggle(0);
        tick(0.016, free, 5, find);
        toggle(1);
        tick(0.016, free, 5, find);
        assert_eq!(on(), Some(1));
        tick(0.016, mission, 5, find);
        assert_eq!((on(), holds()), (None, None));
        toggle(1);
        tick(0.016, mission, 5, find);
        assert_eq!((on(), holds()), (None, None), "none begins in a mission");
        none();
    }

    /// With all settings as on the first start none is on that was begun from the menu, as no other weather is that was picked there.
    #[test]
    fn a_reset_ends_it() {
        let _settings = settings::tests::ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        none();
        for ticks in [0, 1] {
            toggle(1);
            (0..ticks).for_each(|_| tick(0.016, NOW, 5, known));
            assert_eq!(on(), Some(1));
            settings::set_preview_type(Some(3));
            settings::reset();
            assert_eq!((on(), settings::preview_type()), (None, None));
            tick(0.016, NOW, 5, known);
            assert_eq!((on(), holds(), SEA.load(Ordering::Relaxed)), (None, None, -1));
        }
        none();
    }

    /// The weather of some days: what is on screen after so long (s), and the hour then. About as the weather flow has it, with a change of 8 minutes between two.
    fn days(at: f32) -> (u16, f32) {
        const EACH: [u16; 20] = [CLEAR, SHOWER, CLEAR, FOG, CLEAR, MANY, RAIN, FEW, WIND, CLEAR, OVERCAST, STORM, FOG, CLEAR, FEW, SHOWER, CLEAR, WIND, OVERCAST, STORM];
        let (n, part) = ((at / 1200.0) as usize, at % 1200.0);
        let (is, next) = (EACH[n % EACH.len()], EACH[(n + 1) % EACH.len()]);
        (if part < 720.0 { is } else { is | next }, at / 342.0 % 24.0)
    }

    /// As long as he plays without one they come about as often as chosen, each in its seasons, at its own hours and out of weather it goes with, and none again before most
    /// others that can had come. In any season all of them do, but for what needs snow.
    #[test]
    fn they_come_by_themselves() {
        let _one = settings::tests::ONE.lock().unwrap_or_else(PoisonError::into_inner);
        settings::reset();
        let mut off = Vec::new();
        for any in [false, true] {
            settings::choose(settings::RARE_SEASONS, u8::from(any));
            for (often, about) in [0.0f32, 180.0 * 60.0, 75.0 * 60.0, 30.0 * 60.0].into_iter().enumerate().skip(1) {
                for season in 0..8u8 {
                    let (mut c, mut seed, mut gone, mut came) = (Chance::NONE, 1 + u64::from(season), 0.0f32, Vec::new());
                    let can = |w: &Wonder| w.snow.is_none() && if any { true } else { w.when == When::Cold && season < 2 || w.when != When::Cold && w.seasons >> season & 1 != 0 };
                    while came.len() < 60 && gone < about * 200.0 {
                        (gone, seed) = (gone + 5.0, seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1));
                        let (on, hour) = days(gone);
                        let sun = 60.0 * ((hour - 6.5) / 13.0 * std::f32::consts::PI).sin();
                        let now = Now { hour, on, season, sun: Some(sun), ..NOW };
                        if let Some(which) = c.goes_on(5.0, often as u8, now, seed) {
                            let w = &ALL[which];
                            assert!(can(w) && w.follows(on) && w.has_its_hour(now), "{} in {season} at {hour}, {on:b}", w.name);
                            // By day what needs the day, at night what needs the night.
                            assert!(w.hours.is_none_or(|h| w.name == "Ghost fog" || sun.abs() < 8.0 || (sun > 0.0) == within([6.5, 19.5], middle(h))), "{} at {hour}", w.name);
                            came.push(which);
                            c.begins(which, seed);
                        }
                    }
                    let mean = gone / came.len() as f32;
                    let many = ALL.iter().filter(|w| can(w)).count();
                    let each: Vec<usize> = (0..ALL.len()).map(|i| came.iter().filter(|c| **c == i).count()).collect();
                    println!("any {any}, {often}, {season}: every {:.0} min, not {:.0}; {many} can: {each:?}", mean / 60.0, about / 60.0);
                    if came.len() != 60 || !(0.55..1.6).contains(&(mean / about)) {
                        off.push(format!("any {any}, {often}, {season}: every {:.0} min, not {:.0}", mean / 60.0, about / 60.0));
                    }
                    let fair = 60 / many;
                    assert!(ALL.iter().zip(&each).all(|(w, n)| if can(w) { (fair / 6..=fair * 3 + 2).contains(n) } else { *n == 0 }), "{each:?}");
                }
            }
        }
        assert!(off.is_empty(), "{off:#?}");
        settings::reset();
        let mut c = Chance { played: 1.0e6, ..Chance::NONE };
        assert!(c.goes_on(1.0, 0, NOW, 3).is_none(), "off");
        assert!(c.goes_on(1.0, 3, Now { quiet: false, ..NOW }, 3).is_none());
        for (seed, season) in (0..4000).map(|seed| (seed, (seed % 8) as u8)) {
            let day = Now { hour: 14.0, season, ..NOW };
            assert!(ALL[c.goes_on(0.0, 3, day, seed * 7919).unwrap()].snow.is_none(), "no snow without a time for it");
            let white = c.goes_on(0.0, 3, Now { snow: true, white: true, on: OVERCAST | SHOWER, ..day }, seed * 7919);
            assert!(white.is_none_or(|i| ALL[i].when != When::Warm), "nothing of the warm half of the year over snow");
            assert!(white.is_some_and(|i| ALL[i].snow.is_some()), "one of falling snow out of rain that falls as snow");
            assert!(c.goes_on(0.0, 3, Now { picture: false, ..day }, seed * 7919).is_none_or(|i| !ALL[i].picture));
            assert!(c.goes_on(0.0, 3, Now { on: 0, ..day }, seed * 7919).is_none(), "nobody knows what is on");
        }
    }

    /// The menu says when each comes, and nothing begins out of a weather that it does not go with.
    #[test]
    fn each_has_its_season_and_its_weather() {
        for w in &ALL {
            assert!(w.seasons != 0 && w.out_of[0] != 0 && w.out_of[0] & !w.out_of[1] == 0 && w.out_of[1] >> 10 == 0, "{}", w.name);
            assert!((10..=72).contains(&w.comes.len()) && w.comes.ends_with('.'), "{}", w.comes);
            assert!(!w.follows(0) && (0..10).all(|i| !w.follows(1 << i) || w.out_of[1] >> i & 1 != 0));
            // What is seen in the sky needs an open one, but for the rainbow.
            assert!(!w.picture || w.name == "Sun shower" || w.out_of[1] & !OPEN == 0, "{}", w.name);
            let named = |season: &str| w.comes.contains(season);
            for (bits, name) in [(WINTER, "winter"), (SPRING, "spring"), (SUMMER, "summer"), (AUTUMN, "autumn")] {
                assert!(w.snow.is_some() || w.seasons == ANY || (w.seasons & bits != 0) == named(name) || w.name == "Ghost fog", "{}: {name}", w.name);
            }
            assert_eq!(w.seasons == ANY, named("every season"), "{}", w.name);
        }
    }

    /// What is written down is read again, and anything else counts as nothing.
    #[test]
    fn what_was_played_is_kept() {
        let c = Chance { played: 1234.0, luck: 0.25, came: 0b1011, last: 3 };
        assert_eq!(Chance::read(&c.text()), c);
        assert_eq!(Chance::read("played = -5\nluck = many\ncame = 99999999999\nlast = 40"), Chance::NONE);
        assert_eq!(Chance::read(""), Chance::NONE);
        // Whatever became of the file it goes on from there.
        const WORDS: [&str; 14] = ["0", "3", "16", "17", "65535", "65536", "4294967295", "-1", "3.4e38", "1e39", "NaN", "inf", "0.999", "\u{FFFD}"];
        for round in 0..6000u32 {
            let word = |k: u32| WORDS[(round.wrapping_mul(0x9E37_79B1).rotate_left(k * 7 + 3) >> 4) as usize % WORDS.len()];
            let mut text = format!("played = {}\r\nluck = {}\r\ncame = {}\r\nlast = {}\r\n", word(0), word(1), word(2), word(3));
            if round % 3 == 0 {
                text = text.chars().take(round as usize / 3 % 60).collect();
            }
            let mut c = Chance::read(&text);
            assert!(c.played.is_finite() && (0.0..=1.0).contains(&c.luck) && c.came < 1 << ALL.len() && c.last as usize <= ALL.len(), "{text:?}: {c:?}");
            for often in 0..4 {
                if let Some(which) = c.goes_on(3600.0, often, NOW, u64::from(round) * 7919) {
                    c.begins(which, u64::from(round));
                }
            }
            let again = Chance::read(&c.text());
            assert!((again.came, again.last) == (c.came, c.last) && (again.luck - c.luck).abs() < 0.001, "{text:?}: {c:?} {again:?}");
        }
    }

    /// One that has no end by itself ends when it came by itself.
    #[test]
    fn what_came_by_itself_goes_by_itself() {
        for (which, w) in ALL.iter().enumerate() {
            let mut r = Run::new(which, 9, true);
            let mut gone = 0.0f32;
            while r.goes_on(0.1) != Step::Over {
                gone += 0.1;
                assert!(gone < 900.0, "{}", w.name);
            }
        }
    }

    /// A picture comes within the time its parts take and goes within the time it is given, and what it is like is there before it is seen. The last one goes as it was.
    #[test]
    fn a_picture_comes_and_goes() {
        let mut p = Picture::NONE;
        assert!(p.next(0.1, None, 1.0).is_none());
        for (by_hand, takes) in [(true, COMES[4][0]), (false, COMES[4][1])] {
            p.go(&[(METEORS, 1.0), (44, 0.5)], 10.0, by_hand, 1.0, 0.25);
            let first = p.next(0.1, None, 1.0).unwrap();
            assert!(first.numbers[METEORS] < 0.01 && first.numbers[44] == 0.5 && first.numbers[SEED] == 0.25, "{:?}", first.numbers);
            let mut last = 0.0;
            for i in 0..(takes * 10.0) as i32 + 5 {
                let is = p.next(0.1, None, 1.0).unwrap().numbers[METEORS];
                assert!(is >= last && is - last < 0.05 && (is < 1.0 || i as f32 * 0.1 > takes - 1.0), "{i}: {last} {is}");
                last = is;
            }
            assert_eq!(last, 1.0);
            p.go(&[], 5.0, true, 5.0, 0.9);
            let left: Vec<_> = (0..70).map_while(|_| p.next(0.1, None, 1.0)).collect();
            assert!((49..=54).contains(&left.len()), "{}", left.len());
            assert!(left.iter().all(|s| s.numbers[44] == 0.5 && s.numbers[SEED] == 0.25) && left[left.len() - 2].numbers[METEORS] < 0.01);
            assert!(p.next(0.1, None, 1.0).is_none());
        }
        // Every number that is not 0 by itself is said once.
        let mut ids: Vec<usize> = USUAL.iter().map(|u| u.0).collect();
        ids.sort_unstable();
        assert!(ids.windows(2).all(|w| w[0] < w[1]) && !ids.iter().any(|i| PARTS.contains(i)) && ids.iter().all(|i| *i < 64 && ![5, 8, 9, 10, 12, 13, 14, 20].contains(i)));
    }

    /// An aurora lies where the camera looks as it comes, however long that direction is said to be, and stays there. With no direction it lies to the north.
    #[test]
    fn an_aurora_lies_where_the_camera_looks() {
        let way = |p: &Picture| [p.is[AURORA_WAY], p.is[AURORA_WAY + 1]];
        let mut p = Picture::NONE;
        p.go(&[(AURORA, 1.0)], 10.0, true, 1.0, 0.5);
        [[0.0, 0.0], [0.01, -0.02], [f32::NAN, 1.0]].into_iter().for_each(|none| p.lies(none));
        assert_eq!(way(&p), [0.0, 1.0]);
        p.lies([0.3, -0.4]);
        let is = |p: &Picture| (way(p)[0] - 0.6).abs() < 1.0e-6 && (way(p)[1] + 0.8).abs() < 1.0e-6;
        assert!(is(&p), "{:?}", way(&p));
        // Once some of it is seen it does not turn: neither with the camera, nor as another act comes, nor as it goes.
        assert!((0..120).all(|_| (p.next(0.1, None, 1.0).is_some(), p.lies([1.0, 0.0]), is(&p)) == (true, (), true)));
        p.go(&[(AURORA, 0.5), (AURORA_FAR, 3.0)], 5.0, true, 5.0, 0.1);
        assert!((0..60).all(|_| p.next(0.1, None, 1.0).is_some() && is(&p)));
        p.go(&[], 5.0, true, 5.0, 0.1);
        assert!((0..40).all(|_| p.next(0.1, None, 1.0).is_some() && is(&p)));
    }

    /// The moon goes over the sun without a jump, and it is slow where the last and the first of the sun are seen: some seconds each. Total it is for most of the third act.
    #[test]
    fn the_moon_goes_over_the_sun() {
        let mut r = Run::new(0, 5, true);
        let (mut last, mut all) = (-1.2f32, Vec::new());
        loop {
            let is = r.over().unwrap();
            assert!(is >= last && (is - last < 0.004 || all.is_empty()), "{last} {is}");
            last = is;
            all.push((r.act, is));
            if r.goes_on(0.05) == Step::Over {
                break;
            }
        }
        assert!(all[0].1 < -1.1 && last > 0.99);
        let secs = |from: f32, to: f32| all.iter().filter(|a| (from..to).contains(&a.1.abs())).count() as f32 * 0.05;
        // With a moon 1.05 times as large it is total below 0.0244, and the last bead stands up to 0.035.
        assert!(secs(0.0, 0.0244) > 55.0, "{}", secs(0.0, 0.0244));
        assert!((4.0..14.0).contains(&secs(0.0244, 0.035)), "{}", secs(0.0244, 0.035));
        assert!(ALL.iter().all(|w| w.acts.iter().all(|a| a.over.is_some() == a.seen.iter().any(|s| OVER.iter().any(|o| o.part == s.0)))));
    }

    /// Whoever begins one from the menu soon sees what it is about, and nothing of what he looked at before: each part of a picture goes within the time it is given, as it was,
    /// while the next one comes as it is to be. None of it gets brighter than either is.
    #[test]
    fn one_after_the_other_from_the_menu() {
        for (which, w) in ALL.iter().enumerate() {
            let r = Run::new(which, 3, false);
            let covers = w.acts[0].over.is_some();
            assert!(r.times()[1] <= if covers { SOONER } else { AT_ONCE } && r.goes() <= GOES, "{}", w.name);
            // The first act that does not only lead to another is there within 20 seconds.
            let main = w.acts.iter().position(|a| a.leads == Leads::No).unwrap();
            let till: f32 = (r.act..main).map(|act| Run { act, ..r }.times()[0]).sum::<f32>() + Run { act: main, ..r }.times()[1];
            assert!(r.act().leads != Leads::Out && w.acts.iter().all(|a| !matches!(a.leads, Leads::Within(secs) if !(1.0..=SOONER).contains(&secs))));
            assert!(till <= 20.0, "{}: {till}", w.name);
            // By itself all goes as slowly as its acts say.
            let slowly = |act: usize, a: &Act| if act == 0 { a.fade.max(SLOWLY.min(a.secs * 0.8)) } else { a.fade };
            assert!(w.acts.iter().enumerate().all(|(act, a)| Run { act, ..Run::new(which, 3, true) }.times() == [a.secs, slowly(act, a)]));
        }
        let seen = |name: &str| Run::new(ALL.iter().position(|w| w.name == name).unwrap(), 3, false);
        let all = ["Northern lights", "Three suns", "Polaris", "Solar eclipse", "Sun shower", "Meteor shower", "Blood moon", "Ghost fog"];
        for (one, other) in all.iter().flat_map(|a| all.iter().map(move |b| (a, b))).filter(|(a, b)| a != b) {
            for after in [0.4f32, 5.0, 12.0] {
                let ([first, second], mut p) = ([seen(one), seen(other)], Picture::NONE);
                let go = |p: &mut Picture, r: &Run, seed: f32| p.go(r.act().seen, r.times()[1], true, r.goes(), seed);
                go(&mut p, &first, 0.25);
                let mut last = [0.0; 64];
                (0..(after * 50.0) as i32).for_each(|_| last = p.next(0.02, None, 1.0).map_or(last, |s| s.numbers));
                let was = p.is;
                go(&mut p, &second, 0.75);
                let of = |part: usize| second.act().seen.iter().find(|t| t.0 == part).map_or(0.0, |t| t.1);
                for i in 1..=500 {
                    let Some(is) = p.next(0.02, None, 1.0).map(|s| s.numbers) else { break };
                    for part in PARTS.into_iter().filter(|part| is[*part] > 0.0) {
                        // (What was still coming does so a moment longer.)
                        assert!(is[part] <= last[part].max(of(part)) * 1.05 + 0.1 * was[part], "{one} to {other}: {part} after {i}: {} of {}", is[part], last[part]);
                        let (before, comes) = (last[part] > 0.0, of(part) > 0.0);
                        assert!(comes || i as f32 * 0.02 <= GOES + There::LEAST, "{one} to {other}: {part} is still seen after {i}");
                        // Its own numbers never go over to those of another while it goes, nor as it comes.
                        for n in (0..64).filter(|n| part_of(*n) == Some(part) && before != comes) {
                            assert_eq!(p.is[n], if before { was[n] } else { p.to[n] }, "{one} to {other}: {n} after {i}");
                        }
                    }
                }
                assert!(PARTS.iter().all(|part| p.of(*part).far == if of(*part) > 0.0 { 1.0 } else { 0.0 } && (of(*part) == 0.0 || p.is[*part] == of(*part))), "{one} to {other}");
            }
        }
    }

    /// The stars about the North Star, moment by moment (s): how strong they are and how far the sky has turned.
    fn turning(p: &mut Picture, secs: f32) -> Vec<[f32; 2]> {
        const STEP: f32 = 1.0 / 60.0;
        (0..(secs / STEP) as i32).map_while(|_| p.next(STEP, None, 1.0).map(|s| [POLARIS, TURNED].map(|i| s.numbers[i]))).collect()
    }

    /// It begins as an ordinary night. Only once all the stars are out does the sky begin to turn, faster and faster up to the pace that it keeps. It never turns back and never
    /// jumps, and as the stars go it stops.
    #[test]
    fn the_sky_turns_about_the_north_star() {
        let seen = ALL.iter().find(|w| w.name == "Polaris").unwrap().acts[0].seen;
        for (by_hand, out, whole, goes) in [(true, 1.6, 3.5f32, ENDS), (true, 1.6, 3.5, GOES), (false, 5.5, 13.0, LEAVES)] {
            let mut p = Picture::NONE;
            p.go(seen, 5.0, by_hand, 1.0, 0.3);
            let all = turning(&mut p, 60.0);
            let at = |secs: f32| all[(secs * 60.0) as usize];
            // Hardly a star has moved by the width of the moon by then.
            assert!(at(out)[0] > 0.799 && at(out)[1] < 0.0015, "{:?}", at(out));
            let pace: Vec<f32> = all.windows(2).map(|w| (w[1][1] - w[0][1]) * 60.0 / TURNS).collect();
            assert!(pace.windows(2).all(|w| (-0.01..0.03).contains(&(w[1] - w[0]))) && pace[(whole * 60.0) as usize..].iter().all(|v| (v - 1.0).abs() < 0.05));
            p.go(&[], 5.0, true, goes, 0.9);
            let left = turning(&mut p, 60.0);
            assert!((left.len() as f32 / 60.0 - goes).abs() < There::LEAST, "{}", left.len());
            for w in all.windows(2).chain(left.windows(2)) {
                assert!((0.0..=TURNS * 1.05 / 60.0).contains(&(w[1][1] - w[0][1])) && (w[1][0] - w[0][0]).abs() < 0.05, "{w:?}");
            }
            assert!(p.next(0.1, None, 1.0).is_none());
        }
        // Ended on their way and begun again they go on from where they are.
        let mut p = Picture::NONE;
        let mut last = [0.0; 2];
        for (on, secs) in [(true, 5.0), (false, 1.5), (true, 3.0), (false, 0.5), (true, 12.0)] {
            p.go(if on { seen } else { &[] }, 5.0, true, ENDS, 0.3);
            for is in turning(&mut p, secs) {
                assert!((is[0] - last[0]).abs() < 0.05 && is[1] >= last[1], "{last:?} {is:?}");
                last = is;
            }
        }
        assert_eq!(last[0], 0.8);
    }

    /// An aurora is a faint low arc first, then it gets longer and nearer, and its rays rise last. A rainbow is drawn while it is as strong as it will be. Before thick clouds
    /// nothing comes but the rainbow, and as the sky opens it comes as ever.
    #[test]
    fn each_comes_in_its_own_way() {
        let film = |part: usize, strength: f32, open: fn(f32) -> f32, of: [usize; 5]| -> Vec<[f32; 5]> {
            let mut p = Picture::NONE;
            p.go(&[(part, strength)], 5.0, true, 1.0, 0.3);
            (0..600).map(|i| p.next(1.0 / 30.0, None, open(i as f32 / 30.0)).map_or([0.0; 5], |s| of.map(|n| s.numbers[n]))).collect()
        };
        let half = |all: &[[f32; 5]], k: usize| {
            let [from, to] = [all[0][k], all[250][k]];
            all.iter().position(|a| (a[k] - from) / (to - from) > 0.5).unwrap()
        };
        let aurora = film(AURORA, 0.17, |_| 1.0, [AURORA, AURORA_FAR, AURORA_LONG, AURORA_HIGH, AURORA_ACTIVE]);
        let order: Vec<usize> = (0..5).map(|k| half(&aurora, k)).collect();
        assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
        assert!(aurora[0][1] > 5.7 && aurora[250][..4] == [0.17, 4.0, 1.0, 1.0] && aurora.windows(2).all(|w| (w[1][0] - w[0][0]).abs() < 0.005 && (w[1][1] - w[0][1]).abs() < 0.03));
        let bow = film(RAINBOW, 1.0, |_| 0.0, [RAINBOW, DRAWN, 0, 0, 0]);
        assert!(half(&bow, 0) + 50 < half(&bow, 1) && bow[250][..2] == [1.0, 1.0] && bow.windows(2).all(|w| w[1][1] >= w[0][1] && w[1][1] - w[0][1] < 0.01));
        for part in PARTS.into_iter().filter(|part| *part != RAINBOW) {
            assert!(film(part, 1.0, |_| 0.4, [part; 5]).iter().all(|a| a[0] == 0.0), "{part}");
            let opens = film(part, 1.0, |t| ((t - 4.0) / 6.0).clamp(0.0, 1.0), [part; 5]);
            let comes = opens.iter().position(|a| a[0] > 0.0).unwrap();
            assert!((200..215).contains(&comes) && opens.last().unwrap()[0] == 1.0, "{part}: {comes}");
            // It goes sooner before clouds that come.
            let goes = |open: fn(f32) -> f32| {
                let mut p = Picture::NONE;
                p.go(&[(part, 1.0)], 5.0, true, 1.0, 0.3);
                (0..400).for_each(|_| _ = p.next(1.0 / 30.0, None, 1.0));
                p.go(&[], 5.0, true, ENDS, 0.3);
                (0..).take_while(|i| p.next(1.0 / 30.0, None, open(*i as f32 / 30.0)).is_some()).count() as f32 / 30.0
            };
            let (clear, clouds) = (goes(|_| 1.0), goes(|t| 1.0 - ease(t / 6.0)));
            assert!((ENDS - 0.2..ENDS + There::LEAST).contains(&clear) && (GOES..ENDS - 1.0).contains(&clouds), "{part}: {clear} {clouds}");
        }
    }

    /// What the game has of the values that are changed.
    pub(crate) fn own() -> Vec<(u16, f32)> {
        let mut all = vec![
            (colours::LIGHT, 14.75), (colours::BLOOM, 2.88), (colours::HAZE_HIGH, 1.2), (colours::HAZE_AROUND, 0.78), (colours::SUN_SIZE, 1.5), (colours::SUN_BRIGHT, 256.0), (colours::MOON_SIZE, 1.5), (colours::MOON_BRIGHT, 1.0),
            (colours::EXPOSURE, 0.0), (colours::EXPOSURE_MOST, 3.0), (colours::FLASHES, 0.0), (colours::FLASH_OR_BOLT, 0.0), (colours::ONLY_BOLTS, 0.0), (colours::IN_CLOUDS, 0.0), (colours::FLASH_FAR, 500.0),
            (colours::FLASH_FAR + 1, 5000.0), (colours::FLASH_HOT, 20_000.0), (colours::FLASH_HOT + 1, 30_000.0),
        ];
        for (which, _) in ALL.iter().flat_map(|w| w.acts).flat_map(|a| (a.sky)()).chain(covered(Sun::WHOLE)).chain([(colours::STARS, Change::To(0.0))]) {
            if !all.iter().any(|v| v.0 == which) {
                all.push((which, 1.0));
            }
        }
        all
    }

    /// Nothing that is seen jumps, neither in the picture nor in the light, the air and the exposure: whichever of them is begun from the menu or by itself, ended early or late, or
    /// taken over by another, also in quick succession and out of a sky full of clouds.
    #[test]
    fn nothing_jumps() {
        const STEP: f32 = 1.0 / 30.0;
        /// How much of its range a number of the picture may change by in a step, and a colour value; and one that hides the game's own sun, moon or stars.
        const MOST: [f32; 3] = [0.08, 0.02, 0.08];
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let own = own();
        // From where to where a value goes in any act.
        let mut ranges: Vec<[f32; 2]> = own.iter().map(|v| [v.1, v.1]).collect();
        let dark = [0.0, 1.0].into_iter().flat_map(|held| covered(Sun { light: 0.0, held }));
        for (which, change) in ALL.iter().flat_map(|w| w.acts).flat_map(|a| (a.sky)()).chain(dark) {
            let i = own.iter().position(|v| v.0 == which).unwrap();
            let is = match change { Change::To(v) => v, Change::Times(v) => own[i].1 * v, Change::Least(v) => own[i].1.max(v), Change::Most(v) => own[i].1.min(v), Change::Rate(v) => v * STEP };
            ranges[i] = [ranges[i][0].min(is), ranges[i][1].max(is)];
        }
        let hidden = [colours::SUN_SIZE, colours::SUN_BRIGHT, colours::MOON_SIZE, colours::MOON_BRIGHT, colours::STARS];
        ranges.iter_mut().zip(&own).filter(|(_, v)| hidden.contains(&v.0)).for_each(|(r, _)| r[0] = 0.0);
        // As much as a number counts: a part's own the less the less of that is seen.
        let range = |n: usize| match n { AURORA => 0.17, AURORA_FAR => 4.0, SHINES => 9.0, COVERED => 2.0, SHADOW => 2.6, MOONS_FACE => 0.6, OWN_SUN => 14.0, MOCK_SUNS..=ARC => 1.0, RING_LIGHT => 11.4, POLARIS => 0.8, TURNED => 0.1, _ => 1.0 };
        let mut last: Option<([f32; 64], Vec<f32>)> = None;
        let mut clock = 0u64;
        let mut run = |what: &str, secs: f32, open: fn(f32) -> f32, last: &mut Option<([f32; 64], Vec<f32>)>| {
            for i in 0..(secs / STEP) as i32 {
                clock += 1;
                let now = Now { quiet: false, snow: true, open: open(i as f32 * STEP), ..NOW };
                tick(STEP, now, clock * 7919, known);
                let mut values = own.clone();
                colours::frame(STEP, &mut values);
                let is = (SHOWN.get().map_or([0.0; 64], |s| s.numbers), values.iter().map(|v| v.1).collect::<Vec<f32>>());
                if let Some(was) = last {
                    let there = |part: usize| (is.0[part].min(was.0[part]) / range(part)).min(1.0);
                    // The light comes back sooner where another waits for the moon to go off the sun.
                    let soon = {
                        let p = &state().picture;
                        let moon = p.of(ECLIPSE);
                        if !moon.stays && moon.takes <= GIVES_WAY && p.sun.light < 1.0 { Sun::SOON } else { 1.0 }
                    };
                    for n in 0..64 {
                        let much = match PARTS.iter().find(|p| **p == n || part_of(n) == Some(**p)) {
                            Some(part) if *part == n => 1.0,
                            Some(part) => there(*part),
                            None if n == DOME => PARTS.iter().filter(|p| ![RAINBOW, HALO].contains(p)).map(|p| there(*p)).fold(0.0, f32::max),
                            None => 0.0,
                        };
                        let by = (is.0[n] - was.0[n]).abs() / range(n) * much;
                        assert!(by <= MOST[0] * if part_of(n) == Some(ECLIPSE) { soon } else { 1.0 }, "{what}, after {:.2} s: number {n} from {} to {}", i as f32 * STEP, was.0[n], is.0[n]);
                    }
                    // (The game's moon gets dark first and small after that.)
                    let k = own.iter().position(|v| v.0 == colours::MOON_BRIGHT).unwrap();
                    let moon = is.1[k].max(was.1[k]) / own[k].1;
                    for (k, (which, _)) in own.iter().enumerate() {
                        let [from, to] = ranges[k];
                        let most = if hidden.contains(which) { MOST[2] } else { MOST[1] * soon };
                        let much = if *which == colours::MOON_SIZE { moon } else { 1.0 };
                        assert!((is.1[k] - was.1[k]).abs() * much <= most * (to - from) + 1.0e-6, "{what}, after {:.2} s: value {which} from {} to {}", i as f32 * STEP, was.1[k], is.1[k]);
                    }
                }
                *last = Some(is);
            }
        };
        let begins = |which: usize| if on() != Some(which) { toggle(which) };
        none();
        colours::set(&[], 0.0);
        let clear: fn(f32) -> f32 = |_| 1.0;
        for (which, w) in ALL.iter().enumerate() {
            // From the menu, ended at some time; begun again while it still goes; and out of clouds.
            for (at, open) in [(0.3f32, clear), (1.2, clear), (4.0, clear), (9.5, clear), (40.0, clear), (30.0, |t: f32| ease(t / 6.0))] {
                begins(which);
                run(w.name, at, open, &mut last);
                stop();
                run(w.name, at.min(3.0), clear, &mut last);
                begins(which);
                run(w.name, 5.0, clear, &mut last);
                stop();
                run(w.name, 12.0, clear, &mut last);
            }
            // By itself, to its end.
            let r = Run { lasts: 120.0, ..Run::new(which, 77, true) };
            colours::set(&(r.act().sky)(), r.times()[1]);
            {
                let mut s = state();
                s.picture.go(r.act().seen, r.times()[1], false, r.goes(), 0.4);
                (s.on, s.asked) = (Some(r), None);
            }
            let long: f32 = w.acts.iter().map(|a| a.secs.min(r.lasts)).sum::<f32>() + LEAVES + 5.0;
            run(w.name, long, clear, &mut last);
            assert!(on().is_none() && last.as_ref().unwrap().0 == [0.0; 64], "{}", w.name);
            // From it to each of the others, soon after it began and later.
            for (other, o) in ALL.iter().enumerate().filter(|(other, _)| *other != which) {
                for secs in [0.7f32, 13.0] {
                    begins(which);
                    run(w.name, secs, clear, &mut last);
                    begins(other);
                    run(&format!("{} to {}", w.name, o.name), secs.max(4.0), clear, &mut last);
                }
            }
            stop();
            run(w.name, 12.0, clear, &mut last);
        }
        none();
        colours::hide([0.0; 3]);
        colours::set(&[], 0.0);
        colours::frame(1.0, &mut own.clone());
    }

    /// All of it stands on the dome over the land, but a sun and a moon of ours are where the game's own are as long as these are not wholly gone. From one picture to the next
    /// that does not jump.
    #[test]
    fn the_picture_stands_on_the_dome() {
        let of = |name: &str| Run::new(ALL.iter().position(|w| w.name == name).unwrap(), 3, false);
        let all = ["Northern lights", "Polaris", "Solar eclipse", "Meteor shower", "Blood moon", "Three suns"];
        for (one, other) in all.iter().flat_map(|a| all.iter().map(move |b| (a, b))).filter(|(a, b)| a != b) {
            let mut p = Picture::NONE;
            let mut last = None;
            for r in [of(one), of(other)] {
                p.go(r.act().seen, r.times()[1], true, r.goes(), 0.3);
                for i in 0..480 {
                    let is = p.next(1.0 / 60.0, r.over(), 1.0).unwrap().numbers;
                    let there = [ECLIPSE, MOON].map(|part| p.of(part).far);
                    let stands = PARTS.into_iter().filter(|part| ![RAINBOW, HALO].contains(part) && p.of(*part).far > 0.0).count();
                    let alone = stands == 1;
                    assert!(!alone || !there.iter().any(|far| *far > 0.0 && *far <= IN_PLACE) || is[DOME] == 0.0, "{one} to {other}, {i}: {}", is[DOME]);
                    assert!(stands == 0 || last.is_none_or(|last: f32| (is[DOME] - last).abs() < 0.04), "{one} to {other}, {i}: {last:?} {}", is[DOME]);
                    last = (stands > 0).then_some(is[DOME]);
                }
                assert!(last.is_none_or(|last| last == 1.0));
            }
        }
    }

    /// The mock suns are the first to be seen, the ring closes from them and the arc comes last; all of it goes the other way round.
    #[test]
    fn the_mock_suns_come_first() {
        let mut p = Picture::NONE;
        p.go(ALL.iter().find(|w| w.name == "Three suns").unwrap().acts[0].seen, 5.0, true, 1.0, 0.3);
        let parts = |p: &mut Picture| -> Vec<[f32; 4]> { std::iter::from_fn(|| p.next(0.02, None, 1.0)).take(500).map(|s| [HALO, MOCK_SUNS, CLOSED, ARC].map(|i| s.numbers[i])).collect() };
        let comes = parts(&mut p);
        p.go(&[], 5.0, true, ENDS, 0.3);
        let goes = parts(&mut p);
        assert_eq!(comes.last().unwrap(), &[1.0; 4]);
        for (all, from) in [(comes, 0), (goes.into_iter().rev().collect(), 1)] {
            let half: Vec<usize> = (0..4).map(|k| all.iter().position(|a| a[k] > 0.5).unwrap()).collect();
            assert!(half.windows(2).all(|w| w[0] + 20 < w[1]), "{from}: {half:?}");
            assert!(all.windows(2).all(|w| (0..4).all(|k| (0.0..0.06).contains(&(w[1][k] - w[0][k])))), "{from}");
        }
    }

    /// The full moon is there at once, and then the shadow goes over it till all of it is red: within 9 seconds from the menu, within 70 by itself. Ended, the shadow goes on to
    /// the other side, or back if it has not covered the moon yet, and only then the game's own moon comes back. Nothing of it jumps, also where it is begun again meanwhile.
    #[test]
    fn the_shadow_goes_over_the_moon() {
        const STEP: f32 = 1.0 / 30.0;
        // With the middle of the shadow 0.38 radii beside the moon's, all of that is in it from here on.
        const TOTAL: f32 = 0.431;
        let which = ALL.iter().position(|w| w.name == "Blood moon").unwrap();
        let run = |r: &mut Run, p: &mut Picture, secs: f32| -> Vec<[f32; 2]> {
            let mut all = Vec::new();
            for _ in 0..(secs / STEP) as i32 {
                if !p.waits() && r.goes_on(STEP) == Step::Next {
                    p.go(r.act().seen, r.times()[1], r.by_hand, r.goes(), 0.3);
                }
                all.push(p.next(STEP, r.over(), 1.0).map_or([0.0; 2], |s| [s.numbers[MOON], s.numbers[SHADOW]]));
            }
            all
        };
        let smooth = |all: &[[f32; 2]]| all.windows(2).all(|w| w.iter().any(|a| a[0] <= 0.0) || (w[1][0] - w[0][0]).abs() < 0.05 && (w[1][1] - w[0][1]).abs() < 0.02);
        for (by_itself, total) in [(false, [7.0f32, 9.0]), (true, [55.0, 70.0])] {
            let begin = || {
                let (mut r, mut p) = (Run::new(which, 5, by_itself), Picture::NONE);
                r.lasts = ON;
                p.go(r.act().seen, r.times()[1], r.by_hand, r.goes(), 0.3);
                (r, p)
            };
            let (mut r, mut p) = begin();
            let all = run(&mut r, &mut p, 500.0);
            let whole = all.iter().position(|a| a[0] == 1.0).unwrap();
            assert!((whole as f32) * STEP < 2.6 && all[whole][1] < -1.0, "{whole} {:?}", all[whole]);
            let is_total = all.iter().position(|a| a[1] > -TOTAL).unwrap();
            assert!((total[0]..total[1]).contains(&(is_total as f32 * STEP)), "{is_total}");
            assert!(smooth(&all) && all[is_total..].iter().all(|a| a[1].abs() < TOTAL) && all.windows(2).all(|w| w[1][1] >= w[0][1]));
            // Ended in the middle of it, and before.
            for (after, to) in [(500.0f32, 1.3f32), (total[0] * 0.5, -1.3)] {
                let (mut r, mut p) = begin();
                run(&mut r, &mut p, after);
                let there = p.of(MOON).far;
                p.go(&[], 5.0, true, ENDS, 0.9);
                let left: Vec<[f32; 2]> = std::iter::from_fn(|| p.next(STEP, None, 1.0)).map(|s| [s.numbers[MOON], s.numbers[SHADOW]]).collect();
                assert!((left.len() as f32 * STEP - ENDS * there).abs() < 0.7 && smooth(&left), "{} of {there}", left.len());
                assert!(left.iter().all(|a| a[0] == 1.0 || (a[1] - to).abs() < 0.01), "it goes before the shadow is off it");
            }
            // Begun again while it goes: first it is gone, and then it comes as ever.
            let (mut r, mut p) = begin();
            run(&mut r, &mut p, after_total(by_itself));
            p.go(&[], 5.0, true, ENDS, 0.9);
            (0..20).for_each(|_| _ = p.next(STEP, None, 1.0));
            let mut r = Run::new(which, 6, by_itself);
            p.go(r.act().seen, r.times()[1], r.by_hand, r.goes(), 0.3);
            assert!(p.waits());
            let all = run(&mut r, &mut p, 90.0);
            let gone = all.iter().position(|a| a[0] <= 0.0).unwrap();
            assert!(!p.waits() && smooth(&all) && gone as f32 * STEP < ENDS && all[gone + 2][1] < -1.25 && all.last().unwrap()[0] == 1.0, "{gone}");
        }
    }

    /// So long after the beginning the blood moon is total (s).
    fn after_total(by_itself: bool) -> f32 {
        if by_itself { 80.0 } else { 12.0 }
    }

    /// So much of the sun is free as is counted point by point, and it is the same whichever way the moon goes.
    #[test]
    fn so_much_of_the_sun_is_free() {
        for (covered, larger) in [(0.0, 1.05), (0.02, 1.05), (0.03, 1.05), (0.1, 1.05), (0.22, 1.05), (0.5, 1.05), (0.8, 1.05), (0.99, 1.05), (1.0, 1.05), (1.3, 1.05), (0.4, 1.0), (0.0, 1.0)] {
            let points = (0..1000).flat_map(|x| (0..1000).map(move |y| [x as f32 / 500.0 - 0.999, y as f32 / 500.0 - 0.999])).filter(|p| p[0] * p[0] + p[1] * p[1] < 1.0);
            let (mut all, mut bare) = (0, 0);
            for [x, y] in points {
                let x = x - covered * (larger + 1.0);
                (all, bare) = (all + 1, bare + u32::from(x * x + y * y > larger * larger));
            }
            assert!((free(covered, larger) - bare as f32 / all as f32).abs() < 0.002, "{covered} {larger}: {} {}", free(covered, larger), bare as f32 / all as f32);
            assert_eq!(free(covered, larger), free(-covered, larger));
        }
        assert!((0..1000).map(|i| free(i as f32 / 1000.0, 1.05)).is_sorted());
        // With all of it free nothing is another.
        for (which, change) in covered(Sun::WHOLE) {
            assert!(matches!(change, Change::Times(1.0) | Change::Most(3.0) | Change::Least(0.0)), "{which}: {change:?}");
        }
    }

    /// Nothing shines through the moon before the sun, whichever way the eclipse goes: by itself, from the menu, or ended at any moment. While all of the sun is covered the glow
    /// about it is gone. The light of the world comes back with what is free of the sun and never before that, and in the end all is as it was.
    #[test]
    fn nothing_shines_through_the_moon() {
        const STEP: f32 = 1.0 / 30.0;
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let own = own();
        let of = |values: &[(u16, f32)], which: u16| values.iter().find(|v| v.0 == which).unwrap().1 / own.iter().find(|v| v.0 == which).unwrap().1;
        // For so many seconds: how much of the sun was free at the least, and the light at the end of it.
        let run = |secs: f32, what: &str| -> [f32; 2] {
            let (mut least, mut air, mut before) = (1.0f32, 1.0, 1.0);
            for i in 0..(secs / STEP) as i32 {
                tick(STEP, Now { quiet: false, snow: true, hour: 15.0, ..NOW }, 77, known);
                let mut values = own.clone();
                colours::frame(STEP, &mut values);
                air = of(&values, colours::AIR);
                let Some(n) = SHOWN.get().map(|s| s.numbers).filter(|n| n[ECLIPSE] > 0.0) else {
                    before = air;
                    continue;
                };
                let bare = free(n[COVERED], n[LARGER]);
                least = least.min(bare);
                let at = format!("{what}, after {:.2} s: {} over it, {bare} is free", i as f32 * STEP, n[COVERED]);
                assert!(n[SHINES] * n[MOONS_FACE] < 0.41, "{at}: the moon has {}", n[SHINES] * n[MOONS_FACE]);
                // It gets brighter only up to what is free, and where the moon turns back it was still getting darker.
                let was = std::mem::replace(&mut before, air);
                assert!(air <= was || air <= bare.max(0.018) + 0.002, "{at}: the light is {air}");
                assert!(air <= bare.max(0.018) + 0.13, "{at}: the light is {air}");
                // The glow comes after the light.
                let [haze, bloom] = [colours::HAZE, colours::BLOOM].map(|which| of(&values, which));
                assert!(haze <= air + 1.0e-3 && bloom <= 0.15 + 0.85 * air + 1.0e-3 && n[OWN_SUN] <= 14.0 * (0.25 + 0.75 * air) + 1.0e-3, "{at}");
                // Neither lies over the whole black disc before the crown of the sun.
                assert!(bare > 0.0 || air > 0.05 || haze < 0.01 && bloom < 0.25, "{at}: {haze} and {bloom} at {air}");
            }
            [least, air]
        };
        none();
        colours::set(&[], 0.0);
        run(6.0, "before");
        for secs in (0..60).map(|i| i as f32 * 0.5 + 0.2).chain([75.0, 90.0, 120.0]) {
            for mission in [false, true] {
                toggle(0);
                run(secs, "from the menu");
                if mission {
                    tick(STEP, Now { mission: true, quiet: false, snow: true, hour: 15.0, ..NOW }, 77, known);
                } else {
                    stop();
                }
                assert_eq!(run(13.0, "ended")[1], 1.0, "{secs}");
            }
        }
        // All of it, from the menu and by itself.
        for by_itself in [false, true] {
            let r = Run::new(0, 77, by_itself);
            begins_now(r);
            let all: f32 = ALL[0].acts.iter().enumerate().map(|(act, _)| Run { act, ..r }.times()[0]).sum();
            assert_eq!(run(all + LEAVES + 8.0, "whole"), [0.0, 1.0], "{by_itself}");
            assert!(on().is_none());
        }
        let mut values = own.clone();
        colours::frame(STEP, &mut values);
        assert_eq!(values, own);
        none();
    }

    /// Has this one begin, as if it had been asked for.
    fn begins_now(r: Run) {
        colours::set(&(r.act().sky)(), r.times()[1]);
        let mut s = state();
        s.picture.go(r.act().seen, r.times()[1], r.by_hand, r.goes(), 0.4);
        (s.on, s.asked) = (Some(r), None);
    }

    /// The game's own sun, moon and stars are gone as far as those of the picture are there, and by day the picture has no stars.
    #[test]
    fn the_games_own_give_way() {
        let mut p = Picture::NONE;
        assert_eq!(p.hides().0.map(|h| h.1), [0.0; 3]);
        for (name, i) in [("Polaris", 2), ("Blood moon", 1), ("Solar eclipse", 0)] {
            p.go(ALL.iter().find(|w| w.name == name).unwrap().acts[0].seen, 5.0, true, 1.0, 0.3);
            for _ in 0..600 {
                let is = p.next(0.02, None, 1.0).unwrap().numbers;
                let (part, gone) = p.hides().0[i];
                assert!((gone - is[part] / p.is[part]).abs() < 1.0e-6, "{name}: {gone} {}", is[part]);
            }
            assert_eq!(p.hides().0[i].1, 1.0);
        }
        assert!(p.hides().0[2].1 == 0.0);
    }

    /// A rainbow, a ring around the sun and what covers it go with the sun, an aurora, meteors, stars and a moon with the night.
    #[test]
    fn the_picture_goes_by_the_light() {
        let all = |sun: f32| PARTS.map(|part| lit(part, sun));
        assert_eq!((all(20.0), all(0.0), all(-20.0)), ([0.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0]));
        assert!((-900..900).all(|i| (lit(AURORA, i as f32 * 0.1) - lit(AURORA, i as f32 * 0.1 + 0.1)).abs() < 0.03));
    }

    /// One that can come but never finds its hour holds up the others only for so long.
    #[test]
    fn no_round_is_endless() {
        let mut c = Chance { came: (1u32 << ALL.len()) - 1, ..Chance::NONE };
        let blood = ALL.iter().position(|w| w.name == "Blood moon").unwrap();
        c.came &= !(1 << blood);
        // By day, always.
        let now = Now { season: 4, hour: 14.0, ..NOW };
        let comes = (0..400u64).find(|i| c.goes_on(WAITS[3] * (1.0 + HOLDS_UP) / 100.0, 3, now, i * 7919 + 1).is_some()).unwrap();
        assert!((98..=102).contains(&comes), "{comes}");
        // And only once in each round.
        let (mut c, mut last, mut long, mut many) = (Chance::NONE, 0u64, 0, 0);
        for i in 0..400_000u64 {
            let (on, hour) = days(i as f32);
            let now = Now { hour, on, ..now };
            if let Some(which) = c.goes_on(1.0, 3, now, i * 7919 + 1) {
                c.begins(which, i);
                (long, many, last) = (long + u32::from(i - last > 6 * WAITS[3] as u64), many + 1, i);
            }
        }
        assert!(many > 100 && long * 4 < many, "{long} of {many}");
    }

    /// An aurora breaks out soon after it came, and again every now and then; between that it is quiet for a while.
    #[test]
    fn an_aurora_breaks_out() {
        let all: Vec<f32> = (0..4000).map(|i| outburst(i as f32 * 0.1)).collect();
        assert!(all.windows(2).all(|w| (w[1] - w[0]).abs() < 0.03) && all[..230].iter().all(|v| *v < 0.01) && all[340] == 1.0);
        let wild = all.iter().filter(|v| **v > 0.8).count() as f32 / all.len() as f32;
        let quiet = all.iter().filter(|v| **v < 0.1).count() as f32 / all.len() as f32;
        assert!((0.1..0.35).contains(&wild) && quiet > 0.35, "{wild} {quiet}");
    }

    /// Where the sun counts, a weather comes by itself only while it is as high as it is to be.
    #[test]
    fn the_sun_is_where_it_counts() {
        let of = |name: &str| ALL.iter().position(|w| w.name == name).unwrap();
        let shower = of("Sun shower");
        let now = Now { hour: 17.0, sun: Some(15.0), season: 4, on: SHOWER, ..NOW };
        let comes = |now: Now| (0..300u64).any(|seed| Chance { played: 1.0e6, ..Chance::NONE }.goes_on(0.0, 3, now, seed * 7919) == Some(shower));
        assert!(comes(now) && comes(Now { sun: None, ..now }) && !comes(Now { sun: Some(50.0), ..now }) && !comes(Now { sun: Some(-3.0), ..now }));
        // Only where it is seen.
        assert!(ALL.iter().all(|w| w.sun.is_none() || w.acts.iter().any(|a| !a.seen.is_empty())));
    }

    /// How high the sun is over Florida at this second of a day (degrees), with so many degrees between it and the equator, by the season.
    pub(crate) fn over_florida(north: f32, at: i64) -> f32 {
        let (turned, north, here) = ((at.rem_euclid(86_400) as f32 / 240.0 - 187.5).to_radians(), north.to_radians(), 26f32.to_radians());
        (here.sin() * north.sin() + here.cos() * north.cos() * turned.cos()).asin().to_degrees()
    }

    /// Where another weather needs the night the moon goes off the sun first, and the clock waits for that: no longer than three seconds. Then the sun sets alone, and once it is
    /// down the camera is free to see at night.
    #[test]
    fn the_sun_sets_alone() {
        let _settings = settings::tests::ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        const DAY: i64 = 86_400;
        const STEP: f32 = 0.016;
        let [eclipse, aurora] = ["Solar eclipse", "Northern lights"].map(|name| ALL.iter().position(|w| w.name == name).unwrap());
        let (from, hour) = (100 * DAY + 15 * 3600, |at: i64| at.rem_euclid(DAY) as f32 / 3600.0);
        let goes = |at: i64| {
            SUN.set(Some(over_florida(0.0, at)));
            tick(STEP, Now { quiet: false, snow: true, hour: hour(at), sun: SUN.get(), ..NOW }, 5, known);
            // (This title knows nothing of the sea.)
            SEA_TOLD.store(SEA.load(Ordering::Acquire), Ordering::Release);
        };
        for secs in [0.5f32, 3.0, 7.0, 12.0, 17.0, 50.0, 80.0, 90.0] {
            none();
            toggle(eclipse);
            (0..(secs / STEP) as i32).for_each(|_| goes(from));
            let covered = state().picture.sun.light < SHINES_AGAIN;
            toggle(aurora);
            let (mut n, mut waited) = (0, None);
            let all = crate::clock::tests::frames_while(from, 16, || SETS_CLOCK.load(Ordering::Acquire), |api, at| {
                n += 1;
                goes(at);
                frame(api);
                let s = state();
                let p = &s.picture;
                if waited.is_none() && crate::clock::lapses().is_some() {
                    waited = Some(n as f32 * STEP);
                    assert!(p.sun.light >= SHINES_AGAIN && (!covered || free(p.is[COVERED], p.is[LARGER]) > 0.7), "{secs}: {:?} {}", p.sun, p.is[COVERED]);
                }
                let sun = SUN.get().unwrap();
                assert!(sun > 10.0 || p.of(ECLIPSE).far <= 0.0 || free(p.is[COVERED], p.is[LARGER]) == 1.0, "{secs}: the sun is at {sun}, the moon at {}", p.is[COVERED]);
                assert!(sun > -7.0 || p.sun == Sun::WHOLE, "{secs}: {:?}", p.sun);
                true
            });
            let waited = waited.unwrap();
            assert!(if covered { (1.0..3.2).contains(&waited) } else { waited < 0.5 }, "{secs}: {waited}");
            assert!(within(ALL[aurora].hours.unwrap(), hour(*all.last().unwrap())) && state().picture.of(AURORA).stays);
        }
        crate::clock::tests::pretend(None);
        SUN.set(None);
        none();
    }

    /// Whichever is begun from the menu, and at whatever hour and in whatever season, the clock runs to where that one needs it as in a time lapse: one way only, never so far at
    /// once that it would be a jump, slowly at first and at last, and with the sun of the afternoon right where it is to be, if that counts. What is to happen waits for that.
    #[test]
    fn the_clock_runs_to_its_hour() {
        let _settings = settings::tests::ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        const DAY: i64 = 86_400;
        let begins = |which: usize, hour: f32, sun: f32| {
            none();
            toggle(which);
            tick(0.016, Now { quiet: false, snow: true, hour, sun: Some(sun), ..NOW }, 5, known);
            SEA_TOLD.store(SEA.load(Ordering::Acquire), Ordering::Release);
        };
        let now = Now { quiet: false, snow: true, ..NOW };
        for (which, w) in ALL.iter().enumerate() {
            for (north, ms) in [(-23.4f32, 16u64), (0.0, 16), (23.4, 16), (23.4, 33)] {
                for half in 0..48 {
                    let from = 100 * DAY + half * 1800 + 77;
                    let hour = |at: i64| at.rem_euclid(DAY) as f32 / 3600.0;
                    let mut last = [from; 3];
                    let all = crate::clock::tests::frames(from, ms, |api, at| {
                        if at == from && last == [from; 3] {
                            begins(which, hour(from), over_florida(north, from));
                        }
                        // The game's sun is as the clock was some frames ago.
                        last = [at, last[0], last[1]];
                        SUN.set(Some(over_florida(north, last[2])));
                        tick(ms as f32 / 1000.0, Now { hour: hour(at), sun: SUN.get(), ..now }, 5, known);
                        frame(api);
                        assert!(crate::clock::lapses().is_none() || state().on.unwrap().at < 0.1);
                        true
                    });
                    let (to, what) = (*all.last().unwrap(), format!("{} from {}, {north}, {ms}: to {}", w.name, hour(from), hour(*all.last().unwrap())));
                    let by: Vec<i64> = all.windows(2).map(|w| w[1] - w[0]).collect();
                    let most = by.iter().map(|b| b.abs()).max().unwrap();
                    assert!(most <= 242 && (by.iter().all(|b| *b >= 0) || by.iter().all(|b| *b <= 1)) && (to - from).abs() <= DAY, "{what}: {most}");
                    let Some(hours) = w.hours else {
                        assert!(to - from < 5, "{what}");
                        continue;
                    };
                    let there = |at: i64| w.sun.map_or(within(hours, hour(at)), |s| hour(at) >= hours[0] && (s[0]..=s[1]).contains(&over_florida(north, at)));
                    if there(from) {
                        assert!(to - from < 5, "{what}");
                        continue;
                    }
                    let (secs, way) = (all.len() as f32 * ms as f32 / 1000.0, (to - from).abs() as f32 / 3600.0);
                    assert!(w.sun.map_or(within(hours, hour(to)), |s| hour(to) >= hours[0] && (s[0] + 2.0..=s[1] - 2.0).contains(&over_florida(north, to))), "{what}: the sun is at {}", over_florida(north, to));
                    // Slower frames take longer, as each goes no farther.
                    assert!(secs < if ms > 20 { way * 0.5 + 2.6 } else { (way * 0.35 + 2.6).min(7.6) }, "{what}: {secs} s for {way} h");
                    // Back it goes only within the same afternoon.
                    assert!(to > from || way < 4.0 && w.sun.is_some() && within(hours, hour(from)), "{what}");
                    if way > 3.0 {
                        // The first and the last twentieth of a second.
                        let n = (50 / ms).max(1) as usize;
                        let near = by.len() - n;
                        assert!(by[1..=n].iter().chain(&by[near..]).all(|b| *b < most / 2), "{what}: {:?} {:?}", &by[..6], &by[near..]);
                    }
                }
            }
        }
        // A mission, or whoever ends it, ends that at once, a load and a sleep as well; and who sets the time in the menu has it.
        let aurora = ALL.iter().position(|w| w.name == "Northern lights").unwrap();
        settings::choose(settings::CLOCK_SPEED, 1);
        for round in 0..4 {
            let (from, mut n, mut at_then) = (100 * DAY + 12 * 3600, 0, 0);
            let all = crate::clock::tests::frames(from, 16, |api, at| {
                n += 1;
                if n == 1 {
                    begins(aurora, 12.0, 60.0);
                }
                SUN.set(Some(over_florida(0.0, at)));
                if n == 120 {
                    at_then = at;
                    match round {
                        0 => tick(0.016, Now { mission: true, ..now }, 5, known),
                        1 => toggle(aurora),
                        2 => crate::clock::tests::anothers(from + 5 * DAY),
                        _ => {
                            crate::clock::pick(2);
                            crate::clock::set();
                        }
                    }
                }
                // (This title knows nothing of the sea.)
                SEA_TOLD.store(SEA.load(Ordering::Acquire), Ordering::Release);
                frame(api);
                true
            });
            let to = *all.last().unwrap();
            assert!(at_then > from + 3600, "{at_then}");
            match round {
                0 | 1 => assert!(to - at_then < 260, "{round}: {}", to - at_then),
                2 => assert!((to - from - 5 * DAY).abs() < 5, "{to}"),
                _ => assert!(to % 1800 == 0 && (1800..=3600).contains(&(to - at_then)), "{to} {at_then}"),
            }
            assert!(crate::clock::lapses().is_none());
        }
        settings::reset();
        crate::clock::tests::pretend(None);
        SUN.set(None);
        none();
    }

    /// Stars come out as points once it is dark, however soon the clock brings the night, and an eclipse waits for the sun.
    #[test]
    fn a_picture_waits_for_its_hour() {
        let comes = |part: usize, sun: fn(f32) -> f32| {
            let mut p = Picture::NONE;
            p.go(&[(part, 1.0)], 5.0, true, 1.0, 0.3);
            (0..600).map(|i| i as f32 / 30.0).find(|t| (p.height = Some(sun(*t)), p.next(1.0 / 30.0, None, 1.0).is_some_and(|s| s.numbers[part] > 0.0)).1).map(sun)
        };
        for part in [AURORA, METEORS, POLARIS, MOON] {
            let at = comes(part, |t| 40.0 - 8.0 * t).unwrap();
            assert!((-12.0..-3.0).contains(&at), "{part}: {at}");
            assert!(comes(part, |_| 10.0).is_none() && comes(part, |_| -30.0).is_some());
        }
        assert!((5.0..12.0).contains(&comes(ECLIPSE, |t| 8.0 * t - 40.0).unwrap()) && comes(ECLIPSE, |_| 30.0).is_some());
        // What is there already stays, and goes in its own time.
        let mut p = Picture::NONE;
        p.go(&[(POLARIS, 1.0)], 5.0, true, 1.0, 0.3);
        (0..400).for_each(|_| _ = p.next(1.0 / 30.0, None, 1.0));
        p.height = Some(20.0);
        assert!((0..400).all(|_| p.next(1.0 / 30.0, None, 1.0).unwrap().numbers[POLARIS] == 1.0));
    }

    #[test]
    fn hours_go_past_midnight() {
        assert!(within([10.0, 16.0], 12.0) && !within([10.0, 16.0], 20.0));
        assert!(within([21.0, 4.0], 23.0) && within([21.0, 4.0], 3.0) && !within([21.0, 4.0], 12.0));
        assert_eq!([middle([10.0, 16.0]), middle([21.0, 4.0]), middle([22.0, 3.0])], [13.0, 0.5, 0.5]);
        for w in &ALL {
            assert!(w.hours.is_none_or(|h| within(h, middle(h))), "{}", w.name);
        }
    }
}
