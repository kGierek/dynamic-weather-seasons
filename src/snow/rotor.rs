//! What the rotor of a low helicopter whirls up. The game has an effect for it by the ground below: over
//! most of that a cloud of brown dust. While snow lies it is snow that flies, so the dust is white then. The
//! game keeps a colour for each effect that runs and leaves it alone for these: that, and how much the dust's
//! own colour goes by it, is all that is written, and both are as they were once the snow is gone. What is no
//! dust stays as it is: leaves, stones, the spray over water.
//!
//! Such an effect stands where the game's own look down from the rotor ended: on the ground, a roof or water,
//! also in a wood or on a field where nothing else tells how high that is. So the wind on the snow
//! ([`super::tracks`]) goes by it, too ([`below`]).

use std::collections::HashMap;
use std::sync::Mutex;

use super::super::builder::fnv1a;
use super::shed::{RULE_NAME, RVA_STARTED, effect_by};
use super::{rd, rd_all, wr};

/// The game's code all of this is read from: where it is, how long, and what it comes to ([`fnv1a`]).
const CODE: [(usize, usize, u64); 19] = [
    // How such an effect is kept, found and put where it is.
    (0xF7_6DD4, 0x1F, 0x103A_194F_833A_652E),
    (0xF7_6FC0, 0x109, 0xBAA5_9F41_0C12_D4EC),
    (0x4E9_11F0, 0x31, 0x8185_D3BF_3946_C6F2),
    (0x523_28AE, 0x67, 0x1EC5_5196_6B32_8A63),
    (0x4E4_0454, 0x62, 0xE279_87F3_5240_CD70),
    // Which it is, by the helicopter and the ground.
    (0xCD_7940, 0x7F, 0x8EF3_90C9_E4F9_4848),
    (0xF7_6EF4, 0xBF, 0x1DF4_2023_6A35_195B),
    // What it is made of.
    (0x7B_919F, 0x7D, 0xE3B0_A5DF_48D9_FB79),
    (0x4AD_3220, 0x201, 0x57DE_E2F0_81B3_1E09),
    (0x4AD_1980, 0x14E, 0x7E04_96E9_1521_064B),
    // How its particles get their colour.
    (0x513_11B0, 0x86, 0x713E_A161_4CD4_F488),
    (0x513_154F, 0xB5, 0x0DF7_1D59_831F_E149),
    (0x513_1835, 0x5B, 0xF866_70DE_3E5B_1905),
    (0x4E3_6E50, 0x0D, 0xB01D_943B_A8DA_B467),
    (0x4E4_BE6A, 0x5D, 0xA150_57A6_24CA_0A2E),
    (0x17_EE90, 0x5F, 0x6E08_37B5_91A9_0B22),
    (0x513_2101, 0x5B, 0x9ECC_AC16_F369_0D7D),
    (0x513_2219, 0x24, 0x7B9F_F5D4_4DE7_A608),
    (0x513_231F, 0x27, 0xA160_61F9_93DB_E45E),
];

/// In the game's list of effects that go on ([`RVA_STARTED`]) one is by what it is of (a vehicle's number)
/// and what it is for: this is the wind of a rotor.
const WHIRLS: u64 = 0xC7;
/// The effect itself: where it is, how far on (0: new, 1: runs, 2: ends, 3: over), and its colour, which is
/// 1, 1, 1 if nobody gave it one, and how strong it is as a whole (1).
pub(super) const PLACE: usize = 0x1C0;
pub(super) const STATE: usize = 0x2C3;
const ENDS: u8 = 2;
const OVER: u8 = 3;
pub(super) const TINT: usize = 0x300;
pub(super) const PLAIN: [f32; 3] = [1.0; 3];
pub(super) const STRENGTH: usize = 0x30C;

/// In its rule: what it is made of (how many of these: +8), and the colour of all of it: two values, and at
/// +0x10 whether it is anything between them.
const EVENTS: usize = 0x38;
const OWN: usize = 0x200;
/// Of each it is made of: whether that is no emitter, what its values are instead as something drives the
/// effect, the rule of its particles, and the two ends of a colour (4
/// bytes each).
const NO_EMITTER: usize = 0x0C;
const DRIVEN: usize = 0x30;
const PARTICLES: usize = 0x58;
const BETWEEN: usize = 0x78;
/// The parts of a particles' rule: a bit for each kind it has, and behind that the list of those.
const PARTS: usize = 0x180;
/// Two kinds of them, by the table of their methods: the colour (what works it out is so far in it), and the
/// size.
const COLOUR: usize = 0x66D_1DF0;
const WORKS_OUT: (usize, usize) = (0x68, 0x513_11B0);
const SIZE: usize = 0x66D_2390;
/// In both the values, 0x40 each. In the colour's how many of them there are to pick from (the first of all
/// is not one of these), whether it does not go by [`OWN`], and how much it goes by [`TINT`]: as a rule not
/// at all.
const VALUES: usize = 0x08;
const VALUE: usize = 0x40;
const MANY: usize = 0x19C;
const ALONE: usize = 0x1D5;
pub(super) const SHARE: usize = 0x1BC;
const ALL: f32 = 1.0;

/// The game's table of what is whirled up, by a helicopter's kind (how many rows: +8; where a row is: +8 of
/// each 0x10), and in a row what it is over water.
const RVA_ROWS: usize = 0x9E2_D9A0;
const WATER: usize = 0x1C;
/// Before that, what it is over any ground, over sand and over earth: each where that is dry, and behind it (+4) where it is wet.
const GROUNDS: [usize; 3] = [0x04, 0x0C, 0x14];

/// Snow as it is to be, and how bright. What the game makes of a number only a picture shows: there the
/// dust's red is two thirds of the snow's. So the dust gets brighter by no less than that takes, and by no
/// more than the second of these.
const WHITE: [f32; 3] = [0.96, 0.98, 1.0];
const BRIGHT: f32 = 0.9;
const BRIGHTER: [f32; 2] = [1.35, 3.0];
/// No colour is made more than so many times as strong.
const MOST: f32 = 14.0;
/// Dust has no more green than red and no more blue than green, but for this. So have dry leaves and stones,
/// but they are far smaller than the largest of what flies.
const NEARLY: f32 = 0.97;
const SMALL: f32 = 0.25;
/// A part of ours with no more red than so many times its blue is white enough as it is.
const NEUTRAL: f32 = 1.05;
/// Earth, sand and dust have about half as much blue as red or more. What has less than this part of it is none of these, but blood, sparks or fire.
const EARTHY: f32 = 0.3;
/// A smaller difference than this is not worth it.
const LITTLE: f32 = 0.05;

/// The effects are looked at this often (ms).
const LOOKS: u64 = 20;
/// So long after the last of them (ms) the rules are the game's again: by then all of the dust is gone.
const GOES: u64 = 15_000;
/// Where a look down ended counts for this long (ms).
const LATELY: u64 = 500;

/// Where that was, of which vehicle, and when.
static BELOW: Mutex<Vec<(u32, [f32; 3], u64)>> = Mutex::new(Vec::new());

/// What is under a vehicle's rotor by the game's own look down: where that met the ground, a roof or water,
/// and how long ago (ms). None if it did not lately, as from too high up.
pub(super) fn below(id: u32, now: u64) -> Option<([f32; 3], u64)> {
    let all = BELOW.lock().unwrap_or_else(|e| e.into_inner());
    all.iter().find(|b| b.0 == id).map(|b| (b.1, now.saturating_sub(b.2))).filter(|b| b.1 <= LATELY)
}

fn ptr(at: usize) -> Option<usize> {
    rd::<usize>(at).filter(|&p| p > 0x10000)
}

/// Whether the game's code is the one all this was read from.
pub(super) fn known(base: usize) -> bool {
    #[cfg(test)]
    if tests::KNOWN.get() {
        return true;
    }
    let same = |&(at, many, is): &(usize, usize, u64)| {
        let mut code = vec![0u8; many];
        rd_all(base + at, &mut code) && fnv1a(&code) == is
    };
    CODE.iter().all(same) && rd::<usize>(base + COLOUR + WORKS_OUT.0) == Some(base + WORKS_OUT.1)
}

/// One that runs or ends: of which vehicle, and the effect.
#[derive(Clone, Copy, Debug)]
struct Whirl {
    id: u32,
    effect: usize,
    state: u8,
}

/// The game's list of effects that go on: what each is of and what for, three numbers, and where that stands with the number
/// of the effect. `list` is only kept for its room.
pub(super) fn that_go_on(base: usize, list: &mut Vec<[u64; 4]>) -> &[[u64; 4]] {
    let mut read = || {
        let [many, taken] = rd::<[u32; 2]>(base + RVA_STARTED[0])?;
        if many > 4096 || taken == 0 {
            return None;
        }
        list.resize(many as usize, [0; 4]);
        rd_all(ptr(base + RVA_STARTED[1])?, list).then_some(())
    };
    if read().is_some() { list } else { &[] }
}

/// The number of the effect at a place of that list, if the same still stands there.
pub(super) fn number_of(of: &[u64; 4]) -> Option<u32> {
    rd::<[u64; 4]>(of[3] as usize).filter(|is| is[..3] == of[..3]).map(|is| is[3] as u32)
}

/// Whether a place of it is of a vehicle, as the first of its numbers says.
pub(super) fn of_vehicle(of: &[u64; 4]) -> bool {
    of[0] >> 32 == 0 && of[0] >> 17 & 31 == 2
}

/// All of them; `list` is only kept for its room.
fn whirls(base: usize, list: &mut Vec<[u64; 4]>) -> Vec<Whirl> {
    let one = |of: &[u64; 4]| {
        let effect = effect_by(base, number_of(of)?)?;
        Some(Whirl { id: of[0] as u32, effect, state: rd::<u8>(effect + STATE).filter(|s| *s < OVER)? })
    };
    that_go_on(base, list).iter().filter(|of| of[1..3] == [0, WHIRLS] && of_vehicle(of)).filter_map(one).collect()
}

/// A value over the life of a particle: when it is what.
type Keys = Vec<(f32, [f32; 4])>;

/// `at`: where its keys are, how many (+8), and what it always is if there are none (+0x18).
fn keys(at: usize) -> Option<Keys> {
    match usize::from(rd::<u16>(at + 8)?) {
        0 => Some(vec![(0.0, rd(ptr(at + 0x18)?)?)]),
        many @ 1..=64 => {
            let from = ptr(at)?;
            let one = |i: usize| rd::<[f32; 8]>(from + i * 0x20).map(|k| (k[0], [k[4], k[5], k[6], k[7]]));
            (0..many).map(one).collect()
        }
        _ => None,
    }
}

fn value(keys: &[(f32, [f32; 4])], t: f32) -> [f32; 4] {
    let next = keys.iter().position(|k| k.0 > t).unwrap_or(keys.len());
    let (Some(a), Some(b)) = (keys.get(next.saturating_sub(1)), keys.get(next).or(keys.last())) else { return [0.0; 4] };
    let by = if b.0 > a.0 { ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0) } else { 0.0 };
    std::array::from_fn(|i| a.1[i] + (b.1[i] - a.1[i]) * by)
}

/// What a value of an emitter's is instead as something drives the effect: how low the helicopter is, how
/// fast it goes. `name`: that of the value.
fn driven(event: usize, name: u32) -> Vec<Keys> {
    driven_at(event, name).into_iter().filter_map(keys).collect()
}

/// Where those are.
fn driven_at(event: usize, name: u32) -> Vec<usize> {
    let all = || {
        let list = ptr(event + DRIVEN)?;
        let many = rd::<u32>(list + 0x28).filter(|n| (1..=4096).contains(n))?;
        let mut at = ptr(ptr(list + 0x20)? + (name % many) as usize * 8)?;
        for _ in 0..16 {
            if rd::<u32>(at)? == name {
                let of = ptr(at + 8)?;
                let (first, many) = (ptr(of)?, usize::from(rd::<u16>(of + 8)?).min(8));
                return Some((0..many).map(|i| first + i * 0x30).collect());
            }
            at = ptr(at + 0x10)?;
        }
        None
    };
    all().unwrap_or_default()
}

/// A colour on the whole, and how thick: of each moment as much as is to be seen of it.
fn on_the_whole(all: &[Keys]) -> ([f32; 3], f32) {
    let moments = all.iter().flat_map(|k| (0..=16).map(|i| value(k, i as f32 / 16.0))).filter(|c| c.iter().all(|v| v.is_finite()));
    let (mut sum, mut seen, mut many) = ([0.0; 3], 0.0, 0.0f32);
    for c in moments {
        let thick = c[3].clamp(0.0, 1.0);
        sum = std::array::from_fn(|i| sum[i] + c[i] * thick);
        (seen, many) = (seen + thick, many + 1.0);
    }
    (sum.map(|v| v / seen.max(1e-6)), seen / many.max(1.0))
}

fn times(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| a[i] * b[i])
}

/// How far a colour is from that of snow: which one it is counts more than how bright.
fn off(c: [f32; 3]) -> f32 {
    let by: [f32; 3] = std::array::from_fn(|i| (c[i].max(1e-4) / (WHITE[i] * BRIGHT)).ln());
    let (least, most) = (by.iter().copied().fold(f32::MAX, f32::min), by.iter().copied().fold(f32::MIN, f32::max));
    most - least + 0.5 * most.abs()
}

/// The colour that makes snow of dust with this one.
fn makes_snow(of: [f32; 3]) -> [f32; 3] {
    let most = of.iter().copied().fold(1e-4, f32::max);
    let bright = BRIGHT.clamp(most * BRIGHTER[0], most * BRIGHTER[1]);
    std::array::from_fn(|i| (bright * WHITE[i] / of[i].max(1e-4)).min(MOST))
}

/// One of an effect's emitters: the part its particles have their colour from, how much that goes by the
/// effect's, and what they look like on the whole: how large (m, 0: not known), what colour, how thick.
#[derive(Clone, Copy, Debug)]
struct Emitter {
    part: usize,
    share: f32,
    size: f32,
    colour: [f32; 3],
    thick: f32,
}

/// The part of this kind of an emitter's particles.
fn part(base: usize, event: usize, kind: usize) -> Option<usize> {
    let rule = ptr(event + PARTICLES)?;
    let (bits, list) = (rd::<u32>(rule + PARTS)?, ptr(rule + PARTS + 8)?);
    (0..bits.count_ones() as usize).filter_map(|i| ptr(list + i * 8)).find(|p| rd::<usize>(*p) == Some(base + kind))
}

/// All the colours a part picks from, and what they are as something drives the effect.
fn colours(event: usize, part: usize) -> Option<Vec<Keys>> {
    let mut all = Vec::new();
    for v in (1..=rd::<i32>(part + MANY)?.clamp(1, 5) as usize).map(|i| part + VALUES + i * VALUE) {
        all.extend(keys(v + 8));
        all.extend(rd::<u32>(v + NAMED).map_or(Vec::new(), |name| driven(event, name)));
    }
    Some(all)
}

impl Emitter {
    /// `own`: the colour of all of the effect.
    fn of(base: usize, event: usize, own: [f32; 3]) -> Option<Emitter> {
        if rd::<u32>(event + NO_EMITTER)? != 0 {
            return None;
        }
        let by = |kind: usize| part(base, event, kind);
        let part = by(COLOUR)?;
        let all = colours(event, part)?;
        let (colour, thick) = on_the_whole(&all);
        let ends = rd::<[[u8; 4]; 2]>(event + BETWEEN)?;
        let between = std::array::from_fn(|i| (f32::from(ends[0][i]) + f32::from(ends[1][i])) / 510.0);
        let own = if rd::<u8>(part + ALONE)? == 0 { own } else { PLAIN };
        // The first two of its values are the least and the most of it, to the sides and up.
        let wide = |v: usize| keys(v + 8).map(|k| (0..=8).map(|i| value(&k, i as f32 / 8.0)).map(|s| s[0].max(s[1])).sum::<f32>() / 9.0);
        let size = by(SIZE).and_then(|p| Some((wide(p + VALUES)? + wide(p + VALUES + VALUE)?) * 0.5));
        Some(Emitter {
            part,
            share: rd::<f32>(part + SHARE).filter(|v| v.is_finite())?,
            size: size.filter(|v| v.is_finite() && *v > 0.0).unwrap_or(0.0),
            colour: times(times(colour, own), between),
            thick,
        })
    }

    /// `largest`: how large the largest of what flies is.
    fn is_dust(&self, largest: f32) -> bool {
        let [r, g, b] = self.colour;
        self.thick > 0.0 && (1e-3..1e3).contains(&r) && r >= g * NEARLY && g >= b * NEARLY && (self.size == 0.0 || self.size >= largest * SMALL)
    }
}

/// The emitters of an effect; none if it is not made as it is known here.
fn emitters(base: usize, rule: usize) -> Option<Vec<Emitter>> {
    let two = ptr(rule + OWN)?;
    let ends = 1 + usize::from(rd::<u8>(rule + OWN + 0x10)? != 0);
    let own: Vec<[f32; 4]> = (0..ends).filter_map(|i| keys(ptr(two + i * 8)? + 8)).flat_map(|k| [0.0, 0.5, 1.0].map(|t| value(&k, t))).collect();
    let own = std::array::from_fn(|i| own.iter().map(|c| c[i]).sum::<f32>() / own.len().max(1) as f32);
    let (events, many) = (ptr(rule + EVENTS)?, usize::from(rd::<u16>(rule + EVENTS + 8)?).min(64));
    Some((0..many).filter_map(|i| Emitter::of(base, ptr(events + i * 8)?, own)).collect())
}

/// Of an effect's emitters those of dust that can be made snow, and the colour that is done for. An effect
/// has one for all of it: so of those that each make one of them white it is the one that leaves the least
/// brown on the whole, and what it does no good keeps its own.
fn dust(all: &[Emitter]) -> Option<([f32; 3], Vec<Emitter>)> {
    let largest = all.iter().map(|e| e.size).fold(0.0, f32::max);
    let some: Vec<&Emitter> = all.iter().filter(|e| e.is_dust(largest)).collect();
    let sized = some.iter().all(|e| e.size > 0.0);
    let left = |of: [f32; 3]| {
        let by = makes_snow(of);
        let much = |e: &Emitter| e.thick * if sized { e.size * e.size } else { 1.0 };
        some.iter().map(|e| much(e) * off(e.colour).min(off(times(e.colour, by)))).sum::<f32>()
    };
    let of = some.iter().map(|e| e.colour).min_by(|a, b| left(*a).total_cmp(&left(*b)))?;
    let by = makes_snow(of);
    let white: Vec<Emitter> = some.into_iter().filter(|e| off(times(e.colour, by)) < off(e.colour) - LITTLE).copied().collect();
    (!white.is_empty()).then_some((of, white))
}

/// Whether an effect is what any helicopter whirls up over water.
fn over_water(base: usize, name: u32) -> bool {
    let all = || {
        let (rows, many) = (ptr(base + RVA_ROWS)?, usize::from(rd::<u16>(base + RVA_ROWS + 8)?).min(256));
        Some((0..many).filter_map(|i| rd::<u32>(ptr(rows + i * 0x10 + 8)? + WATER)).any(|n| n == name))
    };
    all() == Some(true)
}

/// What the first of the helicopters whirls up over such a ground while it is dry: 0 any, 1 sand, 2 earth.
pub(super) fn whirled(base: usize, ground: usize) -> Option<u32> {
    let row = ptr(ptr(base + RVA_ROWS)? + 8).filter(|_| rd::<u16>(base + RVA_ROWS + 8).is_some_and(|n| n > 0))?;
    rd::<u32>(row + GROUNDS.get(ground)?).filter(|name| *name != 0)
}

/// An effect's rule: the colour that makes snow of its dust, and the parts that are to go by it, each with
/// how much it does in the game. No parts: nothing to do.
#[derive(Default)]
pub(super) struct Rule {
    tint: [f32; 3],
    parts: Vec<(usize, f32)>,
}

impl Rule {
    fn of(base: usize, rule: usize, name: u32) -> Rule {
        let (all, water) = (emitters(base, rule), over_water(base, name));
        let dust = all.as_deref().filter(|_| !water).and_then(dust);
        dust.map_or_else(Rule::default, |(of, parts)| Rule { tint: makes_snow(of), parts: parts.iter().map(|e| (e.part, e.share)).collect() })
    }
}

/// The same for an effect of ours ([`super::shed`]). None of it is leaves or stones, so all that is brown goes by the
/// colour, the small parts too. One effect has one colour for all its parts: it is the one the brownest needs, and the
/// others go by it only as much as makes them neutral. For each part: where it is, how much it did, how much it does.
#[derive(Default)]
pub(super) struct Ours {
    tint: [f32; 3],
    parts: Vec<(usize, f32, f32)>,
}

impl Ours {
    /// Before anything of the effect is put in.
    pub(super) fn of(base: usize, effect: usize) -> Ours {
        rule_of(effect).map_or_else(Ours::default, |(rule, _)| Ours::by(base, rule))
    }

    /// The same by where its rule is.
    pub(super) fn by(base: usize, rule: usize) -> Ours {
        let all = known(base).then(|| emitters(base, rule)).flatten();
        all.map_or_else(Ours::default, |all| Ours::made(&all))
    }

    /// The same, but only of what is earth: blood, sparks and fire keep their colour, and none of it goes by theirs.
    pub(super) fn of_earth(base: usize, rule: usize) -> Ours {
        let mut all = known(base).then(|| emitters(base, rule)).flatten().unwrap_or_default();
        all.retain(|e| e.colour[2] > e.colour[0] * EARTHY);
        Ours::made(&all)
    }

    fn made(all: &[Emitter]) -> Ours {
        let brown = |e: &&Emitter| {
            let [r, g, b] = e.colour;
            e.thick > 0.0 && (1e-3..1e3).contains(&r) && r >= g * NEARLY && g >= b * NEARLY && r > b * NEUTRAL
        };
        let Some(of) = all.iter().filter(brown).map(|e| e.colour).max_by(|a, b| (a[0] / a[2]).total_cmp(&(b[0] / b[2]))) else { return Ours::default() };
        let tint = makes_snow(of);
        let parts = all.iter().filter(brown).map(|e| {
            let shares = (0..=20).map(|i| i as f32 / 20.0);
            let best = shares.min_by(|a, b| off(shared(e.colour, tint, *a)).total_cmp(&off(shared(e.colour, tint, *b))));
            (e.part, e.share, best.unwrap_or(ALL))
        });
        Ours { tint, parts: parts.collect() }
    }

    /// Makes such a one as white as snow. How many parts of it go by that.
    pub(super) fn whiten(&self, base: usize, effect: usize) -> usize {
        if let Some(tint) = self.tint().filter(|t| rd::<[f32; 3]>(effect + TINT) != Some(*t)) {
            wr(effect + TINT, tint);
        }
        self.prepare(base)
    }

    /// The colour each such effect is to have, if any of it is brown.
    pub(super) fn tint(&self) -> Option<[f32; 3]> {
        (!self.parts.is_empty()).then_some(self.tint)
    }

    /// Has the parts of all such effects go by the effect's colour. It is as ever for those that have none. How many parts.
    pub(super) fn prepare(&self, base: usize) -> usize {
        let other = |part: usize, to: f32| rd::<usize>(part) == Some(base + COLOUR) && rd::<f32>(part + SHARE).is_some_and(|v| v != to);
        self.parts.iter().filter(|p| other(p.0, p.2)).for_each(|p| _ = wr(p.0 + SHARE, p.2));
        self.parts.len()
    }

    /// The parts are as the game has them again, where they still are as we put them.
    pub(super) fn back(&self, base: usize) {
        let ours = |part: usize, to: f32| rd::<usize>(part) == Some(base + COLOUR) && rd::<f32>(part + SHARE) == Some(to);
        self.parts.iter().filter(|p| p.1 != p.2 && ours(p.0, p.2)).for_each(|p| _ = wr(p.0 + SHARE, p.1));
    }
}

/// A colour that goes by the effect's so much.
fn shared(c: [f32; 3], tint: [f32; 3], share: f32) -> [f32; 3] {
    std::array::from_fn(|i| c[i] * (1.0 + (tint[i] - 1.0) * share))
}

/// What an effect's emitters are like, for the log: how large their particles are (m), what colour, how thick.
pub(super) fn like(base: usize, rule: usize) -> String {
    let of = |e: &Emitter| format!("{:.2} m {:.2} {:.2} {:.2} x{:.2}", e.size, e.colour[0], e.colour[1], e.colour[2], e.thick);
    let all = known(base).then(|| emitters(base, rule)).flatten().unwrap_or_default();
    format!(" ({})", all.iter().map(of).collect::<Vec<_>>().join(", "))
}

/// The emitters among what a rule is made of.
fn events(rule: usize) -> Vec<usize> {
    let all = || {
        let (events, many) = (ptr(rule + EVENTS)?, usize::from(rd::<u16>(rule + EVENTS + 8)?).min(64));
        Some((0..many).filter_map(|i| ptr(events + i * 8)).filter(|e| rd::<u32>(e + NO_EMITTER) == Some(0)).collect())
    };
    all().unwrap_or_default()
}

/// How many times as quick as it is made all goes on with an emitter, from its first particle to the end of its last:
/// something between two numbers. In the maker's games before this one they stand here, right after the rule of its
/// particles. So they are only changed where they can be that.
const PACE: usize = 0x60;
const PACES: std::ops::RangeInclusive<f32> = 0.05..=20.0;

/// Where those of an emitter of ours are, what the game has there, and what is there now.
#[derive(Debug, PartialEq)]
pub(super) struct Pace(usize, [f32; 2], [f32; 2]);

/// Makes an effect so many times as quick, for all that start from then on: so what it is made of is gone the sooner, and
/// more of it comes.
fn paces(rule: usize, name: u32, quick: f32) -> Vec<Pace> {
    if quick == 1.0 || rd::<u32>(rule + RULE_NAME) != Some(name) {
        return Vec::new();
    }
    let of = |e: usize| rd::<[f32; 2]>(e + PACE).filter(|[a, b]| PACES.contains(a) && PACES.contains(b) && a <= b).map(|is| Pace(e + PACE, is, is.map(|v| v * quick)));
    events(rule).into_iter().filter_map(of).filter(|p| wr(p.0, p.2)).collect()
}

impl Pace {
    /// As the game has it, where it still is as we put it.
    pub(super) fn back(&self) {
        if rd::<[f32; 2]>(self.0) == Some(self.2) {
            wr(self.0, self.1);
        }
    }
}

/// The rule of an emitter, right before that of its particles. Its values follow one another ([`VALUE`]), each with its name:
/// joaat of "ptxEmitterRule:m_spawnRateOverTimeKFP" and so on. By those they are found, so far in at most: the first two are
/// how many particles come in a second and on a metre, and then how long they live (s); each something between two numbers.
const EMITTER: usize = 0x50;
const NAMED: usize = 0x28;
const FAR_IN: usize = 0x400;
const EMITS: [u32; 10] =
    [0x61C5_0318, 0xE00E_5025, 0x9FC4_652B, 0x6085_5078, 0xC9FE_6ABB, 0x4AF0_FFA1, 0xA83B_53F0, 0xDD18_B4F2, 0xE511_BC23, 0xD2DF_1FA0];
const CALLED: [&str; 10] =
    ["a second", "a metre", "life", "playback", "speed", "size", "acceleration", "dampening", "matrix weight", "inherited velocity"];
const PER_SECOND: usize = 0;
const PER_METRE: usize = 1;
const LIFE: usize = 2;

/// What an emitter's own values are now (none of them if it is not made as it is known here), where the keys of each are, and
/// what the thickness of its particles is over their life.
struct Emits {
    values: [Vec<Keys>; 10],
    at: [Vec<usize>; 10],
    thick: Vec<f32>,
}

/// Something between the first two numbers; with no second one it is the first.
fn middle(v: [f32; 4]) -> f32 {
    if v[1] > 0.0 { (v[0] + v[1]) * 0.5 } else { v[0] }
}

impl Emits {
    fn of(base: usize, event: usize) -> Option<Emits> {
        let rule = ptr(event + EMITTER)?;
        let first = (0..FAR_IN).step_by(8).map(|i| rule + i).find(|at| rd::<u32>(at + NAMED) == Some(EMITS[0]))?;
        if (0..EMITS.len()).any(|i| rd::<u32>(first + i * VALUE + NAMED) != Some(EMITS[i])) {
            return None;
        }
        let at: [Vec<usize>; 10] = std::array::from_fn(|i| std::iter::once(first + i * VALUE + 8).chain(driven_at(event, EMITS[i])).collect());
        let seen = part(base, event, COLOUR).and_then(|p| colours(event, p)).unwrap_or_default();
        let thick = (0..=32).map(|i| seen.iter().map(|k| value(k, i as f32 / 32.0)[3]).filter(|v| v.is_finite()).sum::<f32>()).collect();
        Some(Emits { values: at.each_ref().map(|all| all.iter().filter_map(|a| keys(*a)).collect()), at, thick })
    }

    /// The most of a value that it ever is, on the whole.
    fn most(&self, i: usize) -> f32 {
        self.values[i].iter().flatten().map(|k| middle(k.1)).filter(|v| v.is_finite()).fold(0.0, f32::max)
    }

    /// Makes a value so many times as large, where the rule has keys of its own for it: the one number without keys is the same
    /// for all rules that have none. What was changed.
    fn times(&self, i: usize, by: f32) -> Vec<Pace> {
        let of = |at: usize| Some((ptr(at)?, usize::from(rd::<u16>(at + 8)?))).filter(|k| (1..=64).contains(&k.1));
        let keys = self.at[i].iter().filter_map(|a| of(*a)).flat_map(|(from, many)| (0..many).map(move |k| from + k * 0x20 + 0x10));
        let is = |at: usize| rd::<[f32; 2]>(at).filter(|v| v.iter().all(|v| (0.0..1.0e4).contains(v)) && v[0] > 0.0).map(|v| Pace(at, v, v.map(|v| v * by)));
        if (by - 1.0).abs() < 0.02 { Vec::new() } else { keys.filter_map(is).filter(|p| wr(p.0, p.2)).collect() }
    }
}

/// How the particles of an effect come and go: how long they live (s), how many come in a second from one that goes straight on
/// at [`USUAL_SPEED`], how many of those come for each metre of its way, after what part of their life a third of their
/// thickness is there, and whether the first is so for sure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Flow {
    pub life: f32,
    pub rate: f32,
    pub metre: f32,
    pub seen: f32,
    pub sure: bool,
}
pub(super) const USUAL_SPEED: f32 = 15.0;
/// Estimates for the dust the band is of, for a rule that cannot be read.
pub(super) const MEASURED: Flow = Flow { life: 1.0, rate: 45.0, metre: 3.0, seen: 0.17, sure: false };

/// Makes the particles of an effect live so long, and so many of them come, for all that come from then on. How they come
/// and go now, what was changed, and for the log what the rule says. Of a rule with no such keys it is all made quicker
/// ([`paces`]), if that can be.
pub(super) fn flows(base: usize, rule: usize, name: u32, (life, rate): (f32, f32)) -> (Flow, Vec<Pace>, String) {
    let quicker = |said: String| {
        let by = MEASURED.life / life;
        let done = if known(base) { paces(rule, name, by) } else { Vec::new() };
        let flow = if done.is_empty() { MEASURED } else { Flow { life, rate: MEASURED.rate * by, metre: MEASURED.metre * by, ..MEASURED } };
        (flow, done, said)
    };
    let is = known(base) && rd::<u32>(rule + RULE_NAME) == Some(name);
    let all: Vec<Emits> = if is { events(rule).into_iter().filter_map(|e| Emits::of(base, e)).collect() } else { Vec::new() };
    if all.is_empty() {
        return quicker("its rule cannot be read".to_owned());
    }
    let said = all.iter().map(Emits::says).collect::<Vec<_>>().join("; ");
    // Of several emitters the one with most particles counts.
    let comes = |e: &Emits| e.most(PER_SECOND) + e.most(PER_METRE) * USUAL_SPEED;
    let Some(e) = all.iter().max_by(|a, b| comes(a).total_cmp(&comes(b))) else { return quicker(said) };
    let (had, came) = (e.most(LIFE), comes(e));
    if !(0.02..60.0).contains(&had) || !(0.1..1.0e4).contains(&came) {
        return quicker(said);
    }
    let shorter: Vec<Pace> = all.iter().flat_map(|e| e.times(LIFE, (life / had).min(1.0))).collect();
    if shorter.is_empty() && had > life * 1.5 {
        return quicker(said);
    }
    let by = (rate / came).clamp(0.2, 3.0);
    let more: Vec<Pace> = [PER_SECOND, PER_METRE].iter().flat_map(|i| e.times(*i, by)).collect();
    let most = e.thick.iter().copied().fold(0.0, f32::max);
    let seen = e.thick.iter().position(|v| most > 0.0 && *v >= most / 3.0).map_or(MEASURED.seen, |i| i as f32 / 32.0);
    let by = if more.is_empty() { 1.0 } else { by };
    let flow = Flow { life: if shorter.is_empty() { had } else { had.min(life) }, rate: came * by, metre: e.most(PER_METRE) * by, seen: seen.min(0.5), sure: true };
    (flow, shorter.into_iter().chain(more).collect(), said)
}

impl Emits {
    /// For the log: the first two numbers of each value at each of its keys, and what it is instead if something drives it.
    fn says(&self) -> String {
        let one = |k: &Keys| k.iter().map(|(t, v)| format!("{t:.2}: {:.2} {:.2}", v[0], v[1])).collect::<Vec<_>>().join(", ");
        let all = self.values.iter().zip(CALLED).map(|(v, name)| format!("{name} ({})", v.iter().map(one).collect::<Vec<_>>().join(" | ")));
        let thick: Vec<String> = self.thick.iter().step_by(4).map(|v| format!("{v:.2}")).collect();
        format!("{}, thick over its life {}", all.collect::<Vec<_>>().join(", "), thick.join(" "))
    }
}

/// What is to be written: colours of effects, and how much parts go by them.
#[derive(Debug, Default, PartialEq)]
struct Puts {
    tints: Vec<(usize, [f32; 3])>,
    shares: Vec<(usize, f32)>,
}

impl Puts {
    fn write(&self) {
        for &(at, v) in &self.shares {
            wr(at, v);
        }
        for &(at, v) in &self.tints {
            wr(at, v);
        }
    }
}

/// Where an effect's rule is, and what it is called.
fn rule_of(effect: usize) -> Option<(usize, u32)> {
    let rule = ptr(effect)?;
    Some((rule, rd::<u32>(rule + RULE_NAME)?))
}

#[derive(Default)]
pub(super) struct Rotor {
    checked: bool,
    over: bool,
    next: u64,
    /// When one of them ran last.
    ran: u64,
    list: Vec<[u64; 4]>,
    /// By where a rule is, and its name.
    rules: HashMap<(usize, u32), Rule>,
}

impl Rotor {
    /// Often, while snow lies on the ground.
    pub(super) fn look(&mut self, base: usize, now: u64) {
        if self.over || now < self.next {
            return;
        }
        self.next = now + LOOKS;
        if !self.checked {
            self.checked = true;
            self.over = !known(base);
            if self.over {
                tracing::warn!("helicopter dust: the game's code is not the one known: it stays brown, and where the game looks down is not known");
                return;
            }
        }
        let all = whirls(base, &mut self.list);
        see(&all, now);
        if all.is_empty() {
            if now.saturating_sub(self.ran) > GOES {
                self.let_go(base);
            }
            return;
        }
        self.ran = now;
        let puts = self.wants(base, &all);
        puts.write();
    }

    /// No snow lies, or nothing was whirled up for long: all is as in the game again.
    pub(super) fn let_go(&mut self, base: usize) {
        if !self.rules.is_empty() {
            let all = whirls(base, &mut self.list);
            self.back(base, &all).write();
            self.rules.clear();
        }
    }

    /// What those there are now lack to be white.
    fn wants(&mut self, base: usize, all: &[Whirl]) -> Puts {
        let mut puts = Puts::default();
        for w in all {
            let Some((at, name)) = rule_of(w.effect) else { continue };
            let rule = self.rules.entry((at, name)).or_insert_with(|| Rule::of(base, at, name));
            // One that has neither the game's colour nor ours has somebody else's.
            if !rule.parts.is_empty() && rd::<[f32; 3]>(w.effect + TINT) == Some(PLAIN) {
                puts.tints.push((w.effect + TINT, rule.tint));
            }
            let less = |part: usize| rd::<usize>(part) == Some(base + COLOUR) && rd::<f32>(part + SHARE).is_some_and(|v| v != ALL);
            puts.shares.extend(rule.parts.iter().filter(|p| less(p.0)).map(|p| (p.0 + SHARE, ALL)));
        }
        // Two helicopters over the same ground have the same rule.
        puts.shares.sort_by_key(|s| s.0);
        puts.shares.dedup();
        puts
    }

    /// What it takes for all to be as in the game, of what still is as we put it.
    fn back(&self, base: usize, all: &[Whirl]) -> Puts {
        let mut puts = Puts::default();
        for w in all {
            let rule = rule_of(w.effect).and_then(|of| self.rules.get(&of));
            if rule.is_some_and(|r| !r.parts.is_empty() && rd::<[f32; 3]>(w.effect + TINT) == Some(r.tint)) {
                puts.tints.push((w.effect + TINT, PLAIN));
            }
        }
        for (&(at, name), rule) in self.rules.iter().filter(|(_, r)| !r.parts.is_empty()) {
            // The game may have let go of it by now, and have something else there.
            let there = (rd::<u32>(at + RULE_NAME) == Some(name)).then(|| emitters(base, at)).flatten().unwrap_or_default();
            let ours = |part: usize| there.iter().any(|e| e.part == part && e.share == ALL);
            puts.shares.extend(rule.parts.iter().filter(|p| p.1 != ALL && ours(p.0)).map(|p| (p.0 + SHARE, p.1)));
        }
        puts
    }
}

/// Keeps where the looks down ended. One that ends stands where the last look did.
fn see(all: &[Whirl], now: u64) {
    let place = |w: &Whirl| rd::<[f32; 3]>(w.effect + PLACE).filter(|p| p.iter().all(|v| v.is_finite() && v.abs() < 1.0e5) && *p != [0.0; 3]);
    let new: Vec<_> = all.iter().filter(|w| w.state < ENDS).filter_map(|w| Some((w.id, place(w)?, now))).collect();
    let mut kept = BELOW.lock().unwrap_or_else(|e| e.into_inner());
    kept.retain(|b| now.saturating_sub(b.2) <= LATELY && !new.iter().any(|n| n.0 == b.0));
    kept.extend(new);
}

#[cfg(test)]
pub(super) mod tests {
    use std::cell::Cell;
    use std::collections::HashSet;

    use super::super::shed::{EFFECT_SIZE, RVA_NUMBERS, RVA_POOL};
    use super::super::there;
    use super::*;

    thread_local! {
        /// A test's thread has the game's code as the one known.
        pub(in super::super) static KNOWN: Cell<bool> = const { Cell::new(false) };
    }
    pub(in super::super) const BASE: usize = 0x1_4000_0000;
    const PLACES: usize = 16;
    /// The game's names for a colour, one of a script's effects, and the word its key has.
    const NAME: u32 = 0xE785_1995;
    const BY_SCRIPT: u64 = 0x1000_0000;

    /// The game's memory with made-up things in it, one behind the other.
    pub(in super::super) struct Game {
        next: Cell<usize>,
        effects: Cell<usize>,
        list: usize,
    }

    /// An emitter as a test wants it: what its particles look like over their life, and from which size to which.
    #[derive(Clone)]
    pub(in super::super) struct Its {
        colour: Vec<(f32, [f32; 4])>,
        driven: Vec<(f32, [f32; 4])>,
        size: [f32; 2],
        share: f32,
        between: [[u8; 4]; 2],
    }

    pub(in super::super) fn its(colour: [f32; 3], size: f32) -> Its {
        let [r, g, b] = colour;
        Its { colour: vec![(0.0, [r, g, b, 0.0]), (0.25, [r, g, b, 0.8]), (1.0, [r, g, b, 0.0])], driven: Vec::new(), size: [size * 0.8, size * 1.2], share: 0.0, between: [[255; 4]; 2] }
    }

    impl Game {
        pub(in super::super) fn new() -> Game {
            let g = Game { next: Cell::new(0x3000_0000), effects: Cell::new(0), list: 0x2000_0000 };
            there(BASE + RVA_STARTED[0], [PLACES as u32, 0]);
            there(BASE + RVA_STARTED[1], g.list);
            (0..PLACES).for_each(|i| there(g.list + i * 0x20, [0x1_FFFFu64, 0, 0, 0]));
            there(BASE + RVA_NUMBERS, 0x2100_0000usize);
            there(BASE + RVA_POOL, 0x2200_0000usize);
            g
        }

        pub(in super::super) fn room(&self) -> usize {
            self.next.replace(self.next.get() + 0x1000)
        }

        /// One that goes on: what it is of and for, its rule, how far on, where. Its place in the list, and the effect.
        pub(in super::super) fn effect(&self, of: [u64; 3], rule: usize, state: u8, place: [f32; 3]) -> (usize, usize) {
            let i = self.effects.replace(self.effects.get() + 1);
            let (effect, number) = (0x2200_0000 + (i + 3) * EFFECT_SIZE, 7 + i as u16);
            there(0x2100_0000 + (i + 3) * 2, number);
            there(effect, rule);
            there(effect + STATE, state);
            // Its fourth number is what the ground is made of.
            there(effect + PLACE, [place[0], place[1], place[2], f32::from_bits(0x0123_4567)]);
            there(effect + TINT, PLAIN);
            let (at, stands) = (self.list + (i * 5 % PLACES) * 0x20, self.room());
            there(at, [of[0], of[1], of[2], stands as u64]);
            there(stands, [of[0], of[1], of[2], 1 << 32 | u64::from(number) << 16 | (i + 3) as u64]);
            there(BASE + RVA_STARTED[0] + 4, i as u32 + 1);
            (at, effect)
        }

        /// Keys where `at` says so, or the one value there is.
        fn keys(&self, at: usize, keys: &[(f32, [f32; 4])]) {
            let to = self.room();
            if let [(_, only)] = keys {
                there(at + 8, 0u16);
                there(at + 0x18, to);
                return there(to, *only);
            }
            there(at, to);
            there(at + 8, keys.len() as u16);
            for (i, (t, [r, g, b, a])) in keys.iter().enumerate() {
                there(to + i * 0x20, [*t, 0.0, 0.0, 0.0, *r, *g, *b, *a]);
            }
        }

        /// A rule with these emitters, and where the part with each one's colour is.
        pub(in super::super) fn rule(&self, name: u32, own: [f32; 4], all: &[Its]) -> (usize, Vec<usize>) {
            let (rule, events, two, value) = (self.room(), self.room(), self.room(), self.room());
            there(rule + RULE_NAME, name);
            there(rule + OWN, two);
            there(rule + OWN + 0x10, 0u8);
            there(two, value);
            self.keys(value + 8, &[(0.0, own)]);
            there(rule + EVENTS, events);
            there(rule + EVENTS + 8, all.len() as u16 + 1);
            // The first is no emitter.
            let other = self.room();
            there(events, other);
            there(other + NO_EMITTER, 1u32);
            let parts = all.iter().enumerate().map(|(i, e)| {
                let [event, particles, list, colour, size, no] = [(); 6].map(|_| self.room());
                there(events + (i + 1) * 8, event);
                there(event + NO_EMITTER, 0u32);
                there(event + DRIVEN, 0usize);
                there(event + PARTICLES, particles);
                there(event + BETWEEN, e.between);
                there(particles + PARTS, 0b1_0100_0010u32);
                there(particles + PARTS + 8, list);
                there(list, [no, size, colour]);
                there(no, BASE + 0x66D_2000);
                there(size, BASE + SIZE);
                there(colour, BASE + COLOUR);
                for (v, s) in e.size.into_iter().enumerate() {
                    self.keys(size + VALUES + v * VALUE + 8, &[(0.0, [s * 0.5, s, 0.0, 0.0]), (1.0, [s, s * 1.5, 0.0, 0.0])]);
                }
                there(colour + MANY, 1i32);
                there(colour + ALONE, 0u8);
                there(colour + SHARE, e.share);
                self.keys(colour + VALUES + VALUE + 8, &e.colour);
                there(colour + VALUES + VALUE + 0x28, NAME);
                if !e.driven.is_empty() {
                    let [lists, places, node, first, items] = [(); 5].map(|_| self.room());
                    there(event + DRIVEN, lists);
                    there(lists + 0x20, places);
                    there(lists + 0x28, 7u32);
                    (0..7).for_each(|i| there(places + i * 8, 0usize));
                    there(places + (NAME % 7) as usize * 8, first);
                    // Another value's is before it.
                    there(first, [u64::from(NAME) + 7, 0, node as u64]);
                    let of = self.room();
                    there(node, [u64::from(NAME), of as u64, 0]);
                    there(of, items);
                    there(of + 8, 1u16);
                    self.keys(items, &e.driven);
                }
                colour
            });
            (rule, parts.collect())
        }
    }

    pub(in super::super) fn vehicle(n: u64) -> u64 {
        5 << 22 | 2 << 17 | n
    }

    fn put(p: &Puts) {
        p.tints.iter().for_each(|&(at, v)| there(at, v));
        p.shares.iter().for_each(|&(at, v)| there(at, v));
    }

    pub(in super::super) const BROWN: [f32; 3] = [0.6, 0.45, 0.3];

    fn near(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.02)
    }

    #[test]
    fn only_what_a_rotor_whirls_up_is_found() {
        let g = Game::new();
        assert!(whirls(BASE, &mut Vec::new()).is_empty());
        let (rule, at) = (g.rule(5, [1.0; 4], &[]).0, [100.5, -200.0, 31.25]);
        let new = |of: [u64; 3], state: u8| g.effect(of, rule, state, at);
        let runs = new([vehicle(9), 0, WHIRLS], 1).1;
        let ends = new([vehicle(10), 0, WHIRLS], 2).1;
        // Over, for something else, a script's, somebody's on foot, and one whose place another effect has by now.
        (new([vehicle(11), 0, WHIRLS], 3), new([vehicle(9), 0, WHIRLS + 1], 1), new([3, BY_SCRIPT, 100], 1), new([3 << 17 | 9, 0, WHIRLS], 1));
        let gone = new([vehicle(12), 0, WHIRLS], 1).1;
        there(0x2100_0000 + (gone - 0x2200_0000) / EFFECT_SIZE * 2, 900u16);
        // The list just changes: what is behind this one is of another.
        there(rd::<usize>(new([vehicle(13), 0, WHIRLS], 1).0 + 0x18).unwrap(), vehicle(14));
        let mut all = whirls(BASE, &mut Vec::new());
        all.sort_by_key(|w| w.id);
        assert_eq!(all.iter().map(|w| (w.id, w.effect, w.state)).collect::<Vec<_>>(), [(vehicle(9) as u32, runs, 1), (vehicle(10) as u32, ends, 2)]);
    }

    /// The effect stands where the game's look down ended: that counts for half a second.
    #[test]
    fn what_is_below_is_where_the_effect_stands() {
        let (g, at, id) = (Game::new(), [100.5, -200.0, 31.25], vehicle(77) as u32);
        let (_, effect) = g.effect([u64::from(id), 0, WHIRLS], g.rule(5, [1.0; 4], &[]).0, 1, at);
        let look = |now: u64| see(&whirls(BASE, &mut Vec::new()), now);
        look(10_000);
        assert_eq!([below(id, 10_000), below(id, 10_300), below(id, 10_501), below(id + 1, 10_000)], [Some((at, 0)), Some((at, 300)), None, None]);
        there(effect + PLACE, [101.0f32, -199.0, 40.0]);
        look(10_020);
        assert_eq!(below(id, 10_030), Some(([101.0, -199.0, 40.0], 10)));
        // As it ends it stays where it was, though the helicopter flies on.
        there(effect + STATE, 2u8);
        look(10_100);
        assert_eq!(below(id, 10_100), Some(([101.0, -199.0, 40.0], 80)));
        // What is no place, as before anybody put it anywhere.
        there(effect + STATE, 1u8);
        for no in [[0.0; 3], [f32::NAN, 1.0, 1.0], [1.0e9, 0.0, 0.0]] {
            there(effect + PLACE, no);
            look(20_000);
            assert_eq!(below(id, 20_000), None);
        }
    }

    /// The brown dust is as white as snow then; leaves, stones and what is no brown stay, nothing is written
    /// twice, and it all is as before when the snow is gone.
    #[test]
    fn the_dust_gets_white_and_all_else_stays() {
        let g = Game::new();
        let dust = Its { driven: vec![(0.0, [0.6, 0.45, 0.3, 1.0]), (1.0, [0.6, 0.45, 0.3, 0.0])], ..its(BROWN, 3.0) };
        let (leaves, dry, stones, mist) = (its([0.3, 0.4, 0.1], 0.15), its([0.5, 0.3, 0.1], 0.15), its([0.4, 0.38, 0.35], 0.1), its([0.86, 0.88, 0.9], 4.0));
        let (rule, parts) = g.rule(0xABCD, [0.9, 1.0, 1.0, 1.0], &[leaves, dust, dry, mist, stones]);
        let effects = [9, 10].map(|n| g.effect([vehicle(n), 0, WHIRLS], rule, 1, [1.0; 3]).1);
        let (mut r, all) = (Rotor::default(), whirls(BASE, &mut Vec::new()));
        let puts = r.wants(BASE, &all);
        assert_eq!(puts.shares, [(parts[1] + SHARE, ALL)]);
        assert_eq!(puts.tints.iter().map(|t| t.0).collect::<HashSet<_>>(), effects.map(|e| e + TINT).into());
        // The game has the product of these for the colour.
        let white = times(times(BROWN, [0.9, 1.0, 1.0]), puts.tints[0].1);
        assert!(near(white, WHITE.map(|v| v * BRIGHT)), "{white:?}");
        put(&puts);
        assert_eq!(r.wants(BASE, &all), Puts::default());
        // A new one of the same kind only lacks its colour.
        let new = g.effect([vehicle(11), 0, WHIRLS], rule, 0, [1.0; 3]).1;
        let puts = r.wants(BASE, &whirls(BASE, &mut Vec::new()));
        assert_eq!((puts.tints.len(), puts.tints[0].0, puts.shares.len()), (1, new + TINT, 0));
        put(&puts);
        // The snow is gone.
        let back = r.back(BASE, &whirls(BASE, &mut Vec::new()));
        assert_eq!((back.shares.clone(), back.tints.len()), (vec![(parts[1] + SHARE, 0.0)], 3));
        assert!(back.tints.iter().all(|t| t.1 == PLAIN));
        put(&back);
        assert_eq!(r.back(BASE, &whirls(BASE, &mut Vec::new())), Puts::default());
        // Somebody else gave it a colour: that stays.
        there(effects[0] + TINT, [0.2f32, 0.3, 0.4]);
        assert_eq!(r.wants(BASE, &whirls(BASE, &mut Vec::new())).tints.len(), 2);
    }

    /// The game may have unloaded an effect, and have something else in its place: that is left alone.
    #[test]
    fn what_is_no_longer_there_is_not_put_back() {
        let g = Game::new();
        let (rule, parts) = g.rule(0xABCD, [1.0; 4], &[its(BROWN, 3.0), its([0.5, 0.4, 0.3], 2.5)]);
        let (at, _) = g.effect([vehicle(9), 0, WHIRLS], rule, 1, [1.0; 3]);
        let mut r = Rotor::default();
        put(&r.wants(BASE, &whirls(BASE, &mut Vec::new())));
        there(at, [0x1_FFFFu64, 0, 0, 0]);
        assert_eq!(r.back(BASE, &[]).shares.len(), 2);
        there(parts[0], BASE + SIZE);
        assert_eq!(r.back(BASE, &[]).shares, [(parts[1] + SHARE, 0.0)]);
        there(rule + RULE_NAME, 0xABCEu32);
        assert_eq!(r.back(BASE, &[]), Puts::default());
        // Nor is it written to while it runs.
        assert_eq!(r.wants(BASE, &whirls(BASE, &mut Vec::new())), Puts::default());
    }

    #[test]
    fn over_water_and_with_no_brown_in_it_nothing_is_done() {
        let g = Game::new();
        let (table, row) = (g.room(), g.room());
        there(BASE + RVA_ROWS, table);
        there(BASE + RVA_ROWS + 8, 1u16);
        there(table + 8, row);
        there(row + WATER, 0x77u32);
        // Spray in the light of the evening, green leaves, snow.
        for (name, colour) in [(0x77, BROWN), (0x78, [0.3, 0.5, 0.2]), (0x79, [0.95, 0.95, 0.96]), (0x7A, [0.0; 3])] {
            let rule = g.rule(name, [1.0; 4], &[its(colour, 3.0)]).0;
            assert!(Rule::of(BASE, rule, name).parts.is_empty(), "{name:x}");
        }
        let rule = g.rule(0x7B, [1.0; 4], &[its(BROWN, 3.0)]).0;
        assert_eq!(Rule::of(BASE, rule, 0x7B).parts.len(), 1);
    }

    #[test]
    fn what_is_whirled_up_goes_by_the_ground() {
        let g = Game::new();
        let (table, row) = (g.room(), g.room());
        there(BASE + RVA_ROWS, table);
        there(BASE + RVA_ROWS + 8, 1u16);
        there(table + 8, row);
        // From the second number on: any ground, dry and wet; sand and earth, the same; and water.
        there(row, [0x01u32, 0x10, 0x11, 0x20, 0x21, 0x30, 0x31, 0x40]);
        assert_eq!([0, 1, 2, 3].map(|ground| whirled(BASE, ground)), [Some(0x10), Some(0x20), Some(0x30), None]);
        there(row + 0x0C, 0u32);
        assert_eq!(whirled(BASE, 1), None);
    }

    /// As bright as snow, be it dark or light, but never so many times as bright that it glows.
    #[test]
    fn dust_of_any_brown_gets_white() {
        for of in [BROWN, [0.68, 0.52, 0.36], [0.42, 0.23, 0.11], [0.35, 0.3, 0.26], [1.4, 1.1, 0.8], [0.1, 0.07, 0.05]] {
            let is = times(of, makes_snow(of));
            let most = of[0] * BRIGHTER[1];
            assert!(near(is.map(|v| v / is[2]), WHITE) && is[2] >= of[0] && is[2] <= most + 1e-3 && (is[2] >= BRIGHT - 1e-3 || is[2] >= most - 1e-3), "{of:?}: {is:?}");
        }
        assert!(off(WHITE.map(|v| v * BRIGHT)) < 1e-3 && off(BROWN) > off([0.6; 3]) && off([0.6; 3]) > off([0.9; 3]));
    }

    /// An effect has one colour for all of it: it is for the brown, not for the grey smoke with it.
    /// What the game has for wheels in snow is mostly as brown as road dust: all of that becomes white.
    #[test]
    fn the_brown_parts_of_what_wheels_throw_up_get_white() {
        let one = |(i, (size, colour, thick)): (usize, (f32, [f32; 3], f32))| Emitter { part: i, share: 0.0, size, colour, thick };
        for all in [
            vec![(0.06, [0.91, 0.98, 1.0], 0.74), (3.45, [0.90, 0.86, 0.80], 0.46), (0.51, [0.77, 0.68, 0.57], 0.56), (2.60, [0.89, 0.85, 0.81], 0.67), (0.95, [0.82, 0.74, 0.64], 0.90), (1.60, [0.83, 0.75, 0.65], 0.71)],
            vec![(1.45, [0.94, 0.92, 0.88], 0.38), (0.95, [0.83, 0.75, 0.64], 0.77), (0.61, [0.86, 0.79, 0.73], 0.23), (0.61, [0.94, 0.90, 0.87], 0.12)],
        ] {
            let all: Vec<Emitter> = all.into_iter().enumerate().map(one).collect();
            let ours = Ours::made(&all);
            for e in &all {
                let is = ours.parts.iter().find(|p| p.0 == e.part).map_or(e.colour, |p| shared(e.colour, ours.tint, p.2));
                println!("{:.2} m {:.2?} -> {:.2?}", e.size, e.colour, is);
                assert!(is[0] <= is[2] * 1.08 && is[2] <= is[0] * 1.15, "{:?} {is:?}", e.colour);
            }
        }
    }

    #[test]
    fn of_several_the_brown_one_is_made_white() {
        let one = |part: usize, colour: [f32; 3], size: f32, thick: f32| Emitter { part, share: 0.0, size, colour, thick };
        let (of, parts) = dust(&[one(1, [0.6; 3], 4.0, 0.3), one(2, BROWN, 3.0, 0.5), one(3, [0.5, 0.38, 0.26], 2.0, 0.5)]).unwrap();
        assert!(of == BROWN && parts.iter().map(|e| e.part).eq([2, 3]), "{of:?} {parts:?}");
        // Nor is it for a darker one that would make the most of it glow.
        let (of, _) = dust(&[one(1, [0.2, 0.15, 0.1], 2.0, 0.5), one(2, BROWN, 3.0, 0.5)]).unwrap();
        assert_eq!(of, BROWN);
        // Grey dust alone, as over a road, gets white, too.
        assert_eq!(dust(&[one(1, [0.5, 0.49, 0.48], 4.0, 0.3)]).unwrap().1.len(), 1);
        assert!(dust(&[one(1, [0.5, 0.49, 0.48], 4.0, 0.0)]).is_none() && dust(&[]).is_none());
    }

    /// An effect of ours is made white by the same means, and given back the same way.
    #[test]
    fn dust_of_ours_is_white_too() {
        let g = Game::new();
        let (rule, parts) = g.rule(0xABCD, [1.0; 4], &[its(BROWN, 3.0), its([0.3, 0.4, 0.1], 0.15)]);
        let effect = g.effect([3, BY_SCRIPT, 100], rule, 1, [1.0; 3]).1;
        super::super::mem::WRITES.set(true);
        let is = Ours::made(&emitters(BASE, rule).unwrap());
        assert_eq!((is.whiten(BASE, effect), rd::<[f32; 3]>(effect + TINT), rd::<f32>(parts[0] + SHARE)), (1, Some(is.tint), Some(ALL)));
        assert!(near(times(BROWN, is.tint), WHITE.map(|v| v * BRIGHT)) && rd::<f32>(parts[1] + SHARE) == Some(0.0));
        is.back(BASE);
        assert_eq!(rd::<f32>(parts[0] + SHARE), Some(0.0));
        // With other code than the one known nothing is made of it.
        assert_eq!(Ours::of(BASE, effect).whiten(BASE, effect), 0);
        assert_eq!(like(BASE, rule), " ()");
        // Quicker, and as before again: only what can be a pace.
        there(rd::<usize>(rd::<usize>(rule + EVENTS).unwrap() + 8).unwrap() + PACE, [1.0f32, 1.5]);
        there(rd::<usize>(rd::<usize>(rule + EVENTS).unwrap() + 16).unwrap() + PACE, [0.0f32, 3.0e9]);
        let paces = |quick: f32| super::paces(rule, 0xABCD, quick);
        assert!(paces(1.0).is_empty() && super::paces(rule, 0xABCE, 3.0).is_empty());
        let is = paces(3.0);
        assert_eq!((is.len(), rd::<[f32; 2]>(is[0].0)), (1, Some([3.0, 4.5])));
        is.iter().for_each(Pace::back);
        assert_eq!(rd::<[f32; 2]>(is[0].0), Some([1.0, 1.5]));
    }

    /// Of an effect of ours the particles live shorter and more of them come, only by keys the rule has for itself, and all is
    /// as before afterwards.
    #[test]
    fn particles_live_as_long_as_they_are_to() {
        let g = Game::new();
        let (rule, _) = g.rule(0xABCD, [1.0; 4], &[its(BROWN, 0.6)]);
        let event = rd::<usize>(rd::<usize>(rule + EVENTS).unwrap() + 8).unwrap();
        let emitter = g.room();
        there(event + EMITTER, emitter);
        there(event + PACE, [1.0f32, 1.0]);
        super::super::mem::WRITES.set(true);
        let flows = |base: usize| super::flows(base, rule, 0xABCD, (0.25, 70.0));
        // With other code, or with none of the names, the estimates count.
        assert_eq!((flows(BASE).0, flows(BASE).1.len()), (MEASURED, 0));
        assert!(Emits::of(BASE, event).is_none());
        let first = emitter + 0x60;
        for (i, name) in EMITS.iter().enumerate() {
            there(first + i * VALUE + NAMED, *name);
            g.keys(first + i * VALUE + 8, &[(0.0, [1.0, 1.0, 0.0, 0.0])]);
        }
        g.keys(first + 8, &[(0.0, [30.0, 40.0, 0.0, 0.0]), (1.0, [10.0, 20.0, 0.0, 0.0])]);
        g.keys(first + VALUE + 8, &[(0.0, [0.0; 4])]);
        let e = Emits::of(BASE, event).unwrap();
        assert_eq!([PER_SECOND, PER_METRE, LIFE].map(|i| e.most(i)), [35.0, 0.0, 1.0]);
        // The one life there is without keys is everybody's.
        assert!(e.times(LIFE, 0.25).is_empty());
        g.keys(first + LIFE * VALUE + 8, &[(0.0, [0.8, 1.2, 0.0, 0.0]), (1.0, [0.8, 1.2, 0.0, 0.0])]);
        let e = Emits::of(BASE, event).unwrap();
        let done: Vec<Pace> = e.times(LIFE, 0.25).into_iter().chain(e.times(PER_SECOND, 2.0)).collect();
        let e = Emits::of(BASE, event).unwrap();
        assert_eq!((done.len(), e.most(LIFE), e.most(PER_SECOND)), (4, 0.25, 70.0));
        done.iter().for_each(Pace::back);
        let e = Emits::of(BASE, event).unwrap();
        assert_eq!((e.most(LIFE), e.most(PER_SECOND)), (1.0, 35.0));
        assert!(e.thick[0] < e.thick[8] && e.says().contains("life (0.00: 0.80 1.20, 1.00: 0.80 1.20)"));
    }

    #[test]
    fn a_value_is_read_between_its_keys() {
        let k = vec![(0.2, [1.0, 2.0, 3.0, 4.0]), (0.6, [3.0, 2.0, 1.0, 0.0]), (1.0, [3.0; 4])];
        assert_eq!([0.0, 0.2, 0.4, 0.6, 1.0, 2.0].map(|t| (value(&k, t)[0] * 100.0).round()), [100.0, 100.0, 200.0, 300.0, 300.0, 300.0]);
        assert_eq!((value(&k[..1], 0.7)[3], value(&[], 0.5)), (4.0, [0.0; 4]));
    }

    /// Another build of the game: nothing is read or written from then on.
    #[test]
    fn with_another_code_all_stays_as_it_is() {
        let g = Game::new();
        g.effect([vehicle(9), 0, WHIRLS], g.rule(1, [1.0; 4], &[its(BROWN, 3.0)]).0, 1, [1.0; 3]);
        let mut r = Rotor::default();
        (0..3).for_each(|i| r.look(BASE, 1000 + i * 100));
        assert!(r.over && r.rules.is_empty() && below(vehicle(9) as u32, 1000).is_none());
        r.let_go(BASE);
    }
}
