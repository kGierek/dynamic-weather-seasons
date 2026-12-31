//! What feet throw up in the snow. As a foot comes down, goes up again and slides the game shows an effect by the kind of the ground below it, and over some
//! kinds another one flies along with whoever moves on: grass, earth and dust, with the look of that ground. It does not know of the snow on it, so
//! green and brown bits flew up from white ground. But its lists for feet have snow as well: wherever snow of its own lies a foot takes some of that along, and
//! what flies is by the kind of what it takes. The same is done here for this snow: where it lies below a foot the game's function is told that the foot takes snow
//! along ([`my_step`]), and picks and starts the effect by itself. For what flies along with somebody it has the number of the game's snow in place of
//! the ground's ([`my_along`]), as for what hits the snow ([`super::shots`]). What is told is in what the function is called with, which is its caller's own,
//! and is put back. Nothing that others share is changed for it.
//!
//! Where snow lies is asked as for wheels ([`super::spray::lies`]). Where the ground is seen, on what leans more than snow stays on, on vehicles, persons and loose
//! things, indoors and in water all stays the game's.
//!
//! Persons and animals have lists of their own for this, by their models. The worker looks into these once ([`Steps::begin`]). Whoever has nothing for snow in them
//! throws up nothing there: the game would take what is meant for any ground. The effects are made white as those of hits are, and have not the look of the ground.
//!
//! The marks the game lays below feet are made to be seen on bare ground, and it draws them over the snow. So none is laid there: the prints in the snow are
//! others ([`super::tracks`]).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use super::rd;
use super::shots::{self, Hits, INTERIOR, RVA_DEEP, UP, all_of};
use super::skids::{Below, Code, put_in};
use super::spray::{self, RVA_TAKEN, SNOW_TAKEN, SNOWS, listed, rules_of};
use super::tracks::Materials;

/// Does all there is to be seen of one touch of a foot. (what is known of it: [`AT`] and the others)
const RVA_STEP: usize = 0xCF_9E00;
/// Has something fly along with somebody who moves on over the ground. (the person, the number of the ground's material)
const RVA_ALONG: usize = 0x503_7F70;
/// Whether something is in a room of an interior. (the two halves of the first number at [`INTERIOR`])
const RVA_ROOM: usize = 0x4D9_D7A0;

/// How the function of a step is made, how what it is called with is put together (there the game's own snow comes in, and what the foot takes along), how the lists
/// are asked, and how the effect is picked and started.
const STEP: [Code; 16] = [
    (RVA_STEP, 16, 3449, 0x0F4A_1333_399E_563F),
    (0x2E_95A0, 0, 1804, 0x821C_7329_7CCC_E182),
    (0x201_8100, 0, 129, 0x3202_A26F_35E4_E9B3),
    (0x405_8FF0, 0, 110, 0xC0D4_9C97_614A_2666),
    (0x405_8F10, 0, 98, 0xFA4C_03E3_59D4_D06B),
    (0x405_8F80, 0, 98, 0x4DE8_62F1_0B47_548B),
    (0x4E_85C0, 0, 82, 0x041D_2821_8FA3_6CC3),
    (0x11_E320, 0, 98, 0x5B66_04CF_6384_9C4B),
    (0x338_8240, 0, 441, 0x347B_E047_9785_1C95),
    (0x338_8400, 0, 1327, 0x21FC_D0D6_9768_AC61),
    (0x338_8930, 0, 1431, 0x28C7_391B_3285_9670),
    (0xBB_4750, 0, 98, 0x9FBF_72D8_5F24_63DB),
    (0xC_0210, 0, 98, 0xC52B_3BB1_8136_F2A3),
    (RVA_ROOM, 0, 84, 0xEDBF_D157_8103_8A10),
    (0x4D9_D8A0, 0, 39, 0x506D_9551_3721_ABFC),
    (0x4D9_D8D0, 0, 34, 0x7FBB_2726_398F_E3F3),
];
/// The same of what flies along.
const ALONG: [Code; 13] = [
    (RVA_ALONG, 16, 611, 0xA77A_5B60_A423_C3C7),
    (0x503_7EC0, 0, 92, 0xF204_937F_6EAD_1191),
    (0x503_8200, 0, 33, 0x302A_A1B2_265E_8732),
    (0x503_8240, 0, 147, 0x5F2A_52EB_58F3_90F5),
    (0x18_07E0, 0, 98, 0x3130_02EF_7685_C8DB),
    (0x18_0850, 0, 98, 0x5AB8_C186_F9AD_81FB),
    (0x9_2140, 0, 98, 0x8067_FD3C_3DC0_39FF),
    (0xC_0210, 0, 98, 0xC52B_3BB1_8136_F2A3),
    (0x338_8ED0, 0, 892, 0xE5E0_E10E_1F0F_E9AC),
    (RVA_DEEP, 0, 75, 0xAE7B_5A1B_5D7C_40C0),
    (RVA_ROOM, 0, 84, 0xEDBF_D157_8103_8A10),
    (0x4D9_D8A0, 0, 39, 0x506D_9551_3721_ABFC),
    (0x4D9_D8D0, 0, 34, 0x7FBB_2726_398F_E3F3),
];

/// What the game knows of a step: where the foot touches the ground, which way that faces there, the number of its material, whose foot it is, what it stands on
/// (0: nothing the game knows), what it does, the kind of ground that what flies goes by, the name of what the foot takes along, and some bits.
const AT: usize = 0x30;
const FACES: usize = 0x40;
const MATERIAL: usize = 0x60;
const WHOSE: usize = 0x68;
const ON: usize = 0x70;
const DOES: usize = 0x78;
const GOES_BY: usize = 0x80;
const TAKES: usize = 0x94;
const BITS: usize = 0x9C;
/// It only stands there: nothing flies then, all there can be is a mark.
const STANDS: u32 = 4;
/// The bits: no mark is laid, the foot is in water, it takes something along, a script has its marks laid and nothing else.
const NO_MARK: u8 = 0x04;
const IN_WATER: u8 = 0x08;
const TAKES_SOME: u8 = 0x10;
const ONLY_MARKS: u8 = 0x20;

/// Of a person or an animal: its model, with the name of its lists, and where its middle is, which stands so high (m).
const MODEL: usize = 0x20;
const NAME: usize = 0x288;
const PLACE: usize = 0x70;
const HIGH: f32 = 1.0;
/// With all of these bits in the second number at [`INTERIOR`] it is in none.
const IN_NONE: u32 = 0x7FFE;

/// The game's lists for this, each of names in order and where each is (how many: +8). For the name a model has: the name of what is seen of such a one, and that of
/// its list for feet. Of what is seen of it, at +8, the name of its list of what flies along.
const RVA_MODELS: usize = 0x99F_B630;
const RVA_SEEN: usize = 0x99F_B600;
const SEEN_ALONG: usize = 0x08;
/// A list for feet has kinds of ground, each with the name of a row (how many: +8). A row has the names of a mark, of an effect and of dirt.
const RVA_FEET: usize = 0x99A_3F10;
const RVA_ROWS: usize = 0x99A_3EF8;
const RVA_EFFECTS: usize = 0x99A_3EC8;
const KINDS: usize = 0x08;
const ROW_EFFECT: usize = 1;
/// An effect of feet has names for coming down, going up and sliding, the same for wet ground and for what takes something along, two for water, and from how wet on
/// the second ones are taken (1: as wet as can be).
type Throws = [u32; 9];
const DRY: std::ops::Range<usize> = 0..3;
const WET: std::ops::Range<usize> = 3..6;
const HOW_WET: usize = 8;
/// A list of what flies along has kinds of ground, each with where the name of that is (+8). That has whether it is in use, and at +4 the name of its effect.
const RVA_ALONG_KINDS: usize = 0x99F_B540;
const RVA_ALONG_EFFECTS: usize = 0x99F_B4A0;
/// In both the ground of any kind that has no entry.
const ANY: u32 = 0;
/// Long grass and dry earth: what feet have there is logged to compare.
const GRASS: u32 = 55;
const EARTH: u32 = 38;

/// The worker looks this often (ms); what the game does not have yet is looked for after so long again. How many steps there were is logged at most so often (ms).
const LOOKS: u64 = 250;
const LATER: u64 = 2000;
const SAYS: u64 = 60_000;

static ORIG: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
static HOOKED: AtomicBool = AtomicBool::new(false);
/// Where the function that is asked is in the running program.
static ROOM: AtomicUsize = AtomicUsize::new(0);
/// From when the worker has all of what follows ready.
static READY: AtomicBool = AtomicBool::new(false);
/// What each model has in the snow ([`Has::packed`]), one behind the other.
static MODELS: [AtomicU64; 512] = [const { AtomicU64::new(0) }; 512];
/// A bit for each of the game's materials over which something flies along with somebody, and which bits of a number say which one it is.
static OVER: [AtomicU64; 64] = [const { AtomicU64::new(0) }; 64];
static ITS_BITS: AtomicU64 = AtomicU64::new(0);

/// How many times a foot touched the snow, a place where the ground is seen, and the snow with nothing for that; and how many times something would have flown along.
static MANY: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
const IN_SNOW: usize = 0;
const BARE: usize = 1;
const WITHOUT: usize = 2;
const FLEW: usize = 3;

fn count(what: usize) {
    MANY[what].fetch_add(1, Ordering::Relaxed);
}

/// What somebody of a model has in the snow.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Has {
    /// The kind of ground its feet are told to be on, and whether they are told that they take snow along; none: nothing flies.
    feet: Option<(u32, bool)>,
    /// Whether something flies along over the game's snow.
    along: bool,
}

impl Has {
    const FEET: u64 = 1 << 48;
    const TAKES: u64 = 1 << 49;
    const ALONG: u64 = 1 << 50;
    const THERE: u64 = 1 << 63;

    fn packed(self, name: u32) -> u64 {
        let bit = |is: bool, bit: u64| if is { bit } else { 0 };
        let feet = self.feet.map_or(0, |(kind, takes)| Self::FEET | bit(takes, Self::TAKES) | u64::from(kind as u16) << 32);
        Self::THERE | feet | bit(self.along, Self::ALONG) | u64::from(name)
    }

    /// Of the model with this name. Nothing, if it is not known.
    fn of(name: u32) -> Has {
        let all = MODELS.iter().map(|m| m.load(Ordering::Relaxed)).take_while(|m| *m != 0);
        let is = |m: u64| Has { feet: (m & Self::FEET != 0).then_some((u32::from((m >> 32) as u16), m & Self::TAKES != 0)), along: m & Self::ALONG != 0 };
        all.into_iter().find(|m| *m as u32 == name).map_or(Has::default(), is)
    }
}

/// What a person or an animal has in the snow.
///
/// # Safety
/// It is there, with its model.
unsafe fn has(who: usize) -> Has {
    // SAFETY: the game's functions that are hooked read the same.
    unsafe {
        let model = *((who + MODEL) as *const usize);
        if model == 0 { Has::default() } else { Has::of(*((model + NAME) as *const u32)) }
    }
}

/// Whether a person or an animal is in an interior, as the game asks that for each step.
///
/// # Safety
/// It is there, and [`hook`] found the function that is asked as it is known.
unsafe fn is_indoors(who: usize) -> bool {
    // SAFETY: a function that takes two numbers, and reads nothing else.
    unsafe {
        let [is, other] = *((who + INTERIOR) as *const [u32; 2]);
        let is_a_room: unsafe extern "C" fn(u32, u32) -> u8 = std::mem::transmute(ROOM.load(Ordering::Acquire));
        !other & IN_NONE != 0 && is_a_room(is, is >> 16) != 0
    }
}

/// In place of the game's: a foot in the snow takes snow along, and leaves no mark of the game's. No lock is taken in these two and nothing is allocated: its threads
/// come here.
unsafe extern "C" fn my_step(step: usize) -> usize {
    // SAFETY: the original has the same signature, and is called with what came. That is the caller's own, whole and writable, and has its values again once the
    // original is done. Who it is of is there, and so is what it stands on.
    unsafe {
        let orig: unsafe extern "C" fn(usize) -> usize = std::mem::transmute(ORIG[0].load(Ordering::Acquire));
        let bits = (step + BITS) as *mut u8;
        let faces = *((step + FACES) as *const [f32; 3]);
        let can_be = READY.load(Ordering::Acquire) && *bits & IN_WATER == 0 && faces[2] >= UP;
        if !can_be {
            return orig(step);
        }
        let (who, on) = (*((step + WHOSE) as *const usize), *((step + ON) as *const usize));
        let is = spray::lies(*((step + AT) as *const [f32; 3]), *((step + MATERIAL) as *const u64), || !shots::stays(on) || is_indoors(who));
        if !is.is_white() {
            if matches!(is, Below::Snow(_)) {
                count(BARE);
            }
            return orig(step);
        }
        if *bits & ONLY_MARKS != 0 || *((step + DOES) as *const u32) == STANDS {
            return 0;
        }
        count(IN_SNOW);
        let Some((kind, takes_snow)) = has(who).feet else {
            count(WITHOUT);
            return 0;
        };
        let (goes_by, takes) = ((step + GOES_BY) as *mut u32, (step + TAKES) as *mut u32);
        let was = (*goes_by, *takes, *bits);
        *goes_by = kind;
        if takes_snow {
            (*takes, *bits) = (SNOW_TAKEN, *bits | TAKES_SOME);
        }
        *bits |= NO_MARK;
        let mine = shots::begins(shots::STEPS);
        let out = orig(step);
        shots::is_done(mine);
        (*goes_by, *takes, *bits) = was;
        out
    }
}

/// In place of the game's: what flies along with somebody in the snow is what the game has for snow, or nothing.
unsafe extern "C" fn my_along(who: usize, material: u64) -> usize {
    #[repr(align(16))]
    struct Place([f32; 4]);
    // SAFETY: as in [`my_step`].
    unsafe {
        let orig: unsafe extern "C" fn(usize, u64) -> usize = std::mem::transmute(ORIG[1].load(Ordering::Acquire));
        if !READY.load(Ordering::Acquire) || !flies_over(material) {
            return orig(who, material);
        }
        let [x, y, z, w] = *((who + PLACE) as *const [f32; 4]);
        let below = Place([x, y, z - HIGH, w]);
        let is = spray::lies([x, y, z - HIGH], material, || is_indoors(who) || shots::in_water(below.0.as_ptr() as usize));
        if !is.is_white() {
            return orig(who, material);
        }
        count(FLEW);
        let Some(snow) = shots::as_snow(material).filter(|_| has(who).along) else { return 0 };
        let mine = shots::begins(shots::STEPS);
        let out = orig(who, snow);
        shots::is_done(mine);
        out
    }
}

/// Whether anything flies along with anybody over this material.
fn flies_over(material: u64) -> bool {
    let n = material & ITS_BITS.load(Ordering::Relaxed);
    OVER.get((n / 64) as usize).is_some_and(|bits| bits.load(Ordering::Relaxed) >> (n % 64) & 1 != 0)
}

/// Puts the hooks in, at the start, after those of hits: it holds the game up for a moment.
pub(super) fn hook(base: usize) {
    if !shots::makes_white() {
        return tracing::warn!("snow: feet in the snow throw up what is below it: nothing would make white what flies there");
    }
    ROOM.store(base + RVA_ROOM, Ordering::Release);
    // SAFETY: each of the same signature, and a part of this library, which stays.
    let done = unsafe { [put_in(base, &STEP, my_step as *const () as usize, &ORIG[0]), put_in(base, &ALONG, my_along as *const () as usize, &ORIG[1])] };
    HOOKED.store(done.iter().any(Result::is_ok), Ordering::Release);
    let [step, along] = done;
    match step {
        Ok(()) => tracing::info!("snow: feet in the snow throw up snow"),
        Err(e) => tracing::warn!("snow: feet in the snow throw up what is below it: {e}"),
    }
    if let Err(e) = along {
        tracing::warn!("snow: what is below the snow flies along with whoever moves on in it: {e}");
    }
}

// ------------------------------------------------------------------ the worker's side

/// The game's lists for feet and for what flies along.
#[derive(Default)]
struct Lists {
    /// Each model's name, and those of its two lists.
    models: Vec<(u32, [u32; 2])>,
    /// By the name of a list, and by the kind of ground: what feet throw up, and the effect that flies along, if any does.
    feet: HashMap<u32, BTreeMap<u32, Throws>>,
    along: HashMap<u32, BTreeMap<u32, Option<u32>>>,
    /// The kind of the snow that feet take along.
    taken: Option<u32>,
}

/// The names among these.
fn names(of: &[u32]) -> Vec<u32> {
    of.iter().copied().filter(|n| *n != 0).collect()
}

impl Lists {
    fn of(base: usize) -> Lists {
        let all = |list: usize| listed(base, list).into_iter().collect::<HashMap<u32, usize>>();
        let (seen, rows, effects, along) = (all(RVA_SEEN), all(RVA_ROWS), all(RVA_EFFECTS), all(RVA_ALONG_EFFECTS));
        let model = |(name, at): (u32, usize)| {
            let [is, feet] = rd::<[u32; 2]>(at)?;
            Some((name, [feet, seen.get(&is).and_then(|at| rd(at + SEEN_ALONG)).unwrap_or(0)]))
        };
        let throws = |[kind, row]: [u32; 2]| {
            let names: [u32; 3] = rd(*rows.get(&row)?)?;
            Some((kind, rd::<Throws>(*effects.get(&names[ROW_EFFECT])?)?))
        };
        let flies = |[kind, at]: [u64; 2]| {
            let its = *along.get(&rd::<u32>(at as usize + 8)?)?;
            let name = rd::<u32>(its + 4).filter(|name| *name != 0 && rd::<u8>(its).is_some_and(|used| used == 1));
            Some((kind as u32, name))
        };
        Lists {
            models: listed(base, RVA_MODELS).into_iter().filter_map(model).collect(),
            feet: listed(base, RVA_FEET).into_iter().map(|(name, at)| (name, all_of(at + KINDS, [0; 2]).into_iter().filter_map(throws).collect())).collect(),
            along: listed(base, RVA_ALONG_KINDS).into_iter().map(|(name, at)| (name, all_of(at + KINDS, [0; 2]).into_iter().filter_map(flies).collect())).collect(),
            taken: all(RVA_TAKEN).get(&SNOW_TAKEN).and_then(|at| rd(*at)),
        }
    }

    /// What feet with this list are told to be on in the snow, and what they can throw up there then: as on the game's own snow what they take along of it, else a kind
    /// of snow. The first of these of which any effect is there (`is_there`), or the first that has one at all.
    fn in_snow(&self, list: u32, is_there: impl Fn(u32) -> bool) -> Option<((u32, bool), Vec<u32>)> {
        let kinds = self.feet.get(&list)?;
        let all = self.taken.map(|kind| (kind, true)).into_iter().chain(SNOWS.map(|kind| (kind, false)));
        let mut all = all.filter_map(|on| {
            let its = kinds.get(&on.0)?;
            let of = if !on.1 { DRY.start..WET.end } else if f32::from_bits(its[HOW_WET]) <= 1.0 { WET } else { DRY };
            Some((on, names(&its[of]))).filter(|(_, names)| !names.is_empty())
        });
        let first = all.next()?;
        if first.1.iter().any(|n| is_there(*n)) {
            return Some(first);
        }
        Some(all.find(|(_, names)| names.iter().any(|n| is_there(*n))).unwrap_or(first))
    }

    /// The effect that flies along over ground of this kind for a list of that.
    fn flies(&self, list: u32, kind: u32) -> Option<u32> {
        let kinds = self.along.get(&list)?;
        kinds.get(&kind).or_else(|| kinds.get(&ANY)).copied().flatten()
    }

    /// The same over a kind of snow, if the list has that.
    fn flies_over_snow(&self, list: u32, kind: u32) -> Option<u32> {
        self.along.get(&list)?.get(&kind).copied().flatten()
    }

    /// All the effects that could be taken in the snow, with this kind as the game's.
    fn could_be(&self, snow: u32) -> BTreeSet<u32> {
        let kinds = || self.taken.into_iter().chain(SNOWS);
        let feet = self.feet.values().flat_map(|its| kinds().filter_map(|kind| its.get(&kind))).flat_map(|its| names(&its[DRY.start..WET.end]));
        feet.chain(self.along.keys().filter_map(|list| self.flies_over_snow(*list, snow))).collect()
    }

    /// All that feet throw up on dry ground of this kind, whoever's they are.
    fn on(&self, kind: u32) -> BTreeSet<u32> {
        self.feet.values().filter_map(|kinds| kinds.get(&kind)).flat_map(|its| names(&its[DRY])).collect()
    }
}

/// What the worker keeps of feet in the snow.
#[derive(Default)]
pub(super) struct Steps {
    next: u64,
    ready: bool,
    later: u64,
    /// When the steps were logged last, and how many there were by then, and effects of these.
    said: u64,
    were: [u64; 5],
}

impl Steps {
    /// Often, while snow lies on the ground, after the same of `hits`: these make white what flies.
    pub(super) fn look(&mut self, base: usize, now: u64, hits: &mut Hits) {
        if now < self.next || !HOOKED.load(Ordering::Acquire) {
            return;
        }
        self.next = now + LOOKS;
        if !self.ready && now >= self.later && hits.is_ready() {
            self.later = now + LATER;
            self.begin(base, hits);
        }
        self.says(now);
    }

    /// Finds what the game has for feet in the snow. From then on these are told of it.
    fn begin(&mut self, base: usize, hits: &mut Hits) {
        let lists = Lists::of(base);
        let (Some(all), Some(snow)) = (Materials::of(base), shots::as_snow(0)) else { return };
        if lists.models.is_empty() || lists.feet.is_empty() {
            return; // not there yet
        }
        let snow = all.kind(snow).unwrap_or(ANY);
        let there = rules_of(base, lists.could_be(snow).iter().copied());
        let (mut has, mut effects) = (Vec::new(), BTreeSet::new());
        for (name, [feet, along]) in &lists.models {
            let on = lists.in_snow(*feet, |n| there.contains_key(&n));
            let flies = lists.flies_over_snow(*along, snow);
            has.push((*name, Has { feet: on.as_ref().map(|o| o.0), along: flies.is_some() }));
            effects.extend(on.into_iter().flat_map(|o| o.1).chain(flies));
        }
        for (to, (name, has)) in MODELS.iter().zip(&has) {
            to.store(has.packed(*name), Ordering::Relaxed);
        }
        let along: BTreeSet<u32> = lists.models.iter().map(|m| m.1[1]).collect();
        let is_over = |n: u64| n < u64::from(all.many) && all.kind(n).is_some_and(|kind| along.iter().any(|list| lists.flies(*list, kind).is_some()));
        ITS_BITS.store(all.bits(), Ordering::Relaxed);
        for (i, to) in OVER.iter().enumerate() {
            to.store((0..64).filter(|b| is_over(i as u64 * 64 + b)).fold(0u64, |all, b| all | 1 << b), Ordering::Relaxed);
        }
        let effects: Vec<u32> = effects.into_iter().collect();
        let like = hits.takes_in(base, &effects, &there);
        self.ready = true;
        READY.store(true, Ordering::Release);
        Self::found(&lists, &has, &like);
    }

    /// Logs what the game has for feet in the snow.
    fn found(lists: &Lists, has: &[(u32, Has)], like: &[String]) {
        let mut kinds = BTreeMap::<(u32, bool), usize>::new();
        has.iter().filter_map(|h| h.1.feet).for_each(|on| *kinds.entry(on).or_default() += 1);
        let on = kinds.iter().map(|((kind, takes), many)| format!("{many} by kind {kind}{}", if *takes { " (taken along)" } else { "" })).collect::<Vec<_>>();
        let hex = |of: BTreeSet<u32>| of.iter().take(8).map(|n| format!("{n:08x}")).collect::<Vec<_>>().join(" ");
        let all = |of: &[String]| if of.is_empty() { "none".to_owned() } else { of.join("; ") };
        tracing::info!(
            "snow: feet in the snow: of {} models {} throw up snow ({}), the others nothing; effects: {}; on grass feet have {}, on earth {}; something flies along over {} \
             materials, over snow for {} models{}",
            has.len(),
            kinds.values().sum::<usize>(),
            all(&on),
            all(&like[..like.len().min(24)]),
            hex(lists.on(GRASS)),
            hex(lists.on(EARTH)),
            OVER.iter().map(|o| o.load(Ordering::Relaxed).count_ones()).sum::<u32>(),
            has.iter().filter(|h| h.1.along).count(),
            if has.len() > MODELS.len() { ", and there are more models than there is room for" } else { "" },
        );
    }

    /// No snow lies: all is as the game has it again. Before the same of hits.
    pub(super) fn let_go(&mut self) {
        if !self.ready && self.later == 0 {
            return;
        }
        READY.store(false, Ordering::Release);
        MODELS.iter().chain(&OVER).for_each(|m| m.store(0, Ordering::Relaxed));
        *self = Steps { said: self.said, were: self.were, ..Steps::default() };
    }

    /// Logs now and then how many steps there were, if there were any.
    fn says(&mut self, now: u64) {
        let [in_snow, bare, without, flew] = MANY.each_ref().map(|m| m.load(Ordering::Relaxed));
        let many = [in_snow, bare, without, flew, shots::of_steps()];
        if many == self.were || self.said != 0 && now < self.said + SAYS {
            return;
        }
        let [in_snow, bare, without, flew, effects] = std::array::from_fn(|i| many[i] - self.were[i]);
        tracing::info!(
            "snow: {in_snow} times a foot came down, went up or slid in the snow, {without} of these with nothing for snow, and {bare} times where the ground is seen; {flew} \
             times what is below the snow would have flown along; {effects} effects started for these"
        );
        (self.said, self.were) = (now.max(1), many);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::super::mem::WRITES;
    use super::super::rotor::SHARE;
    use super::super::rotor::tests::{BASE, BROWN, Game, KNOWN, its};
    use super::super::shots::tests::{Bytes, colours, ready, snow_is};
    use super::super::skids::known;
    use super::super::skids::Told;
    use super::super::skids::tests::{alone, told};
    use super::super::spray::tests::{list, packs};
    use super::super::there;
    use super::*;

    /// The kind of what feet take along of the snow, and the kinds of snow.
    const TAKEN: u32 = 158;
    const PRESSED: u32 = 25;
    const LOOSE: u32 = 24;

    /// Rooms from 31 on are none, as of an interior below 0.
    unsafe extern "C" fn room(is: u32, other: u32) -> u8 {
        u8::from(is as i16 >= 0 && other >> 2 < 31)
    }
    const OUTDOORS: [u32; 2] = [0xFFFC_FFFF, u32::MAX];
    const INDOORS: [u32; 2] = [3 << 18 | 7, 0];

    /// A person or an animal at x, whose model has this name.
    struct Who {
        its: Box<Bytes<0x100>>,
        _model: Box<Bytes<0x290>>,
    }
    fn who(name: u32, interior: [u32; 2], x: f32) -> Who {
        let (mut its, mut model) = (Bytes::new(), Bytes::new());
        model.put(NAME, name);
        (its.put(MODEL, model.at()), its.put(INTERIOR, interior), its.put(PLACE, [x, 0.0, 6.0, 0.0]), its.put(0x30, 3u8));
        Who { its, _model: model }
    }

    /// The names of models: with something for what is taken along, for a kind of snow, for nothing; and one the worker does not know.
    const MODEL_NAMES: [u32; 4] = [0x77, 0x78, 0x79, 0x7A];
    fn models() {
        let has = [Has { feet: Some((TAKEN, true)), along: true }, Has { feet: Some((PRESSED, false)), along: false }, Has::default()];
        MODELS.iter().zip(MODEL_NAMES).zip(has).for_each(|((to, name), has)| to.store(has.packed(name), Ordering::Release));
        ROOM.store(room as *const () as usize, Ordering::Release);
        READY.store(true, Ordering::Release);
    }
    fn no_models() {
        READY.store(false, Ordering::Release);
        MODELS.iter().chain(&OVER).for_each(|m| m.store(0, Ordering::Release));
        snow_is(None);
    }

    /// What the game's function was called with: the kind of ground, what the foot takes along, the bits; and what the thread was at.
    type Called = (u32, u32, u8, Option<usize>);
    static CALLED: Mutex<Vec<Called>> = Mutex::new(Vec::new());
    unsafe extern "C" fn games_step(step: usize) -> usize {
        // SAFETY: the step of the test below.
        CALLED.lock().unwrap().push(unsafe { (*((step + GOES_BY) as *const u32), *((step + TAKES) as *const u32), *((step + BITS) as *const u8), shots::is_at()) });
        5
    }

    const UPWARDS: [f32; 3] = [0.0, 0.0, 1.0];
    const MUD: u32 = 0x9FD4_AEC8;

    /// Only a foot on ground that is white, outdoors and out of water is told to take snow along, and only while the game's function runs.
    #[test]
    fn a_foot_in_the_snow_takes_snow_along() {
        let _one = alone();
        ORIG[0].store(games_step as *const () as usize, Ordering::Release);
        models();
        let mut step = Bytes::<0xA0>::new();
        let mut goes_on = |x: f32, name: u32, interior: [u32; 2], other: &dyn Fn(&mut Bytes<0xA0>)| {
            let mut who = who(name, interior, x);
            step.0.fill(0);
            (step.put(AT, [x, 1.0, 5.0]), step.put(FACES, UPWARDS), step.put(MATERIAL, 7u64), step.put(WHOSE, who.its.at()));
            (step.put(GOES_BY, GRASS), step.put(TAKES, MUD), step.put(BITS, 1u8));
            other(&mut step);
            let was = step.0;
            // SAFETY: as the game calls it: a step that is whole.
            let out = unsafe { my_step(step.at()) };
            assert!(step.0 == was, "all is as it came afterwards");
            let called = std::mem::take(&mut *CALLED.lock().unwrap());
            assert_eq!(out, called.len() * 5);
            called
        };
        const OWN: [Called; 1] = [(GRASS, MUD, 1, None)];
        const SNOW: [Called; 1] = [(TAKEN, SNOW_TAKEN, 1 | TAKES_SOME | NO_MARK, Some(shots::STEPS))];
        let [first, second, third, unknown] = MODEL_NAMES;
        let mut t = Told::default();
        // No snow lies.
        t.none();
        assert_eq!(goes_on(20.0, first, OUTDOORS, &|_| ()), OWN);
        // Bare to the west of 0.
        told(&mut t, 1000, [0.0, 0.0], |x, _| f32::from(x < 0.0));
        assert_eq!([goes_on(20.0, first, OUTDOORS, &|_| ()), goes_on(-20.0, first, OUTDOORS, &|_| ())], [SNOW, OWN]);
        // What is taken along of snow is by a kind of its own; else the foot takes what it did. Whoever has nothing for snow throws up nothing, nor does one that is not known.
        assert_eq!(goes_on(20.0, second, OUTDOORS, &|_| ()), [(PRESSED, MUD, 1 | NO_MARK, Some(shots::STEPS))]);
        assert_eq!([goes_on(20.0, third, OUTDOORS, &|_| ()), goes_on(20.0, unknown, OUTDOORS, &|_| ())], [[]; 2]);
        assert_eq!([goes_on(-20.0, third, OUTDOORS, &|_| ()), goes_on(-20.0, unknown, OUTDOORS, &|_| ())], [OWN; 2]);
        // On a slope, but not on what is too steep.
        let leans = |faces: [f32; 3]| move |s: &mut Bytes<0xA0>| s.put(FACES, faces);
        assert_eq!(goes_on(20.0, first, OUTDOORS, &leans([0.0, 0.8, 0.6])), SNOW);
        assert_eq!([[0.0, 0.9, 0.4], [0.0, 0.0, -1.0], [0.0, 0.0, f32::NAN]].map(|f| goes_on(20.0, first, OUTDOORS, &leans(f))), [OWN; 3]);
        // Indoors: by the number of its room, unless that is none or the other number says that it is in none.
        assert_eq!(goes_on(20.0, first, INDOORS, &|_| ()), OWN);
        assert_eq!([[31 << 18 | 7, 0], [3 << 18 | 7, 0x7FFE]].map(|i| goes_on(20.0, first, i, &|_| ())), [SNOW; 2]);
        // In water.
        assert_eq!(goes_on(20.0, first, OUTDOORS, &|s| s.put(BITS, 1 | IN_WATER)), [(GRASS, MUD, 1 | IN_WATER, None)]);
        // On something that stands there for good; on a vehicle, a person, a loose thing; on something in an interior.
        for (kind, interior, is) in [(1u8, -1i16, true), (7, -1, true), (2, -1, false), (3, -1, false), (4, -1, false), (1, 5, false)] {
            let mut on = Bytes::<0x100>::new();
            (on.put(0x30, kind), on.put(INTERIOR, interior));
            let at = on.at();
            assert_eq!(goes_on(20.0, first, OUTDOORS, &|s| s.put(ON, at)), if is { SNOW } else { OWN }, "{kind} {interior}");
        }
        // What goes up and slides is the same. What only stands there or has only marks laid leaves none in the snow.
        assert_eq!([1u32, 2, 3].map(|does| goes_on(20.0, first, OUTDOORS, &|s| s.put(DOES, does))), [SNOW; 3]);
        assert!(goes_on(20.0, first, OUTDOORS, &|s| s.put(DOES, STANDS)).is_empty() && goes_on(20.0, first, OUTDOORS, &|s| s.put(BITS, ONLY_MARKS)).is_empty());
        assert_eq!(goes_on(-20.0, first, OUTDOORS, &|s| s.put(DOES, STANDS)), OWN);
        assert_eq!(goes_on(-20.0, first, OUTDOORS, &|s| s.put(BITS, ONLY_MARKS)), [(GRASS, MUD, ONLY_MARKS, None)]);
        // Before the worker has all ready.
        READY.store(false, Ordering::Release);
        assert_eq!(goes_on(20.0, first, OUTDOORS, &|_| ()), OWN);
        (t.none(), no_models());
        assert_eq!(shots::is_at(), None);
    }

    static FLOWN: Mutex<Vec<(u64, Option<usize>)>> = Mutex::new(Vec::new());
    unsafe extern "C" fn games_along(who: usize, material: u64) -> usize {
        assert!(who != 0);
        FLOWN.lock().unwrap().push((material, shots::is_at()));
        3
    }

    /// In the snow what flies along is what the game has for that, and nothing if it has nothing.
    #[test]
    fn what_flies_along_in_the_snow_is_snow() {
        let _one = alone();
        ORIG[1].store(games_along as *const () as usize, Ordering::Release);
        models();
        snow_is(Some(62));
        // Something flies along over materials 1 and 70 only. The number has more in it.
        (ITS_BITS.store(0xFFFF, Ordering::Release), OVER[0].store(2, Ordering::Release), OVER[1].store(1 << 6, Ordering::Release));
        const MORE: u64 = 1 << 50 | 3 << 16;
        let goes = |x: f32, name: u32, interior: [u32; 2], material: u64| {
            // SAFETY: as the game calls it.
            let out = unsafe { my_along(who(name, interior, x).its.at(), material) };
            let flown = std::mem::take(&mut *FLOWN.lock().unwrap());
            assert_eq!(out, flown.len() * 3);
            flown
        };
        let own = |material: u64| vec![(material, None)];
        let [first, second, _, unknown] = MODEL_NAMES;
        let mut t = Told::default();
        t.none();
        assert_eq!(goes(20.0, first, OUTDOORS, 1), own(1));
        told(&mut t, 1000, [0.0, 0.0], |x, _| f32::from(x < 0.0));
        assert_eq!([goes(20.0, first, OUTDOORS, MORE | 1), goes(20.0, first, OUTDOORS, 70)], [MORE | 62, 62].map(|m| vec![(m, Some(shots::STEPS))]));
        assert_eq!([goes(20.0, second, OUTDOORS, 1), goes(20.0, unknown, OUTDOORS, 1)], [vec![], vec![]]);
        // Where the ground is seen, indoors, in water, and over what has nothing.
        assert_eq!([goes(-20.0, first, OUTDOORS, 1), goes(20.0, first, INDOORS, 1), goes(100.0, first, OUTDOORS, 1), goes(20.0, second, OUTDOORS, 2)], [1, 1, 1, 2].map(own));
        snow_is(None);
        assert!(goes(20.0, first, OUTDOORS, 1).is_empty());
        READY.store(false, Ordering::Release);
        assert_eq!(goes(20.0, first, OUTDOORS, 1), own(1));
        (t.none(), no_models());
    }

    /// What somebody has goes into one number, and is found by the name of the model.
    #[test]
    fn what_a_model_has_is_found_by_its_name() {
        let _one = alone();
        let all = [Has { feet: Some((158, true)), along: true }, Has { feet: Some((0xFFFF, false)), along: false }, Has { feet: None, along: true }, Has::default()];
        MODELS.iter().zip(&all).enumerate().for_each(|(i, (to, has))| to.store(has.packed(0xFFFF_FFF0 + i as u32), Ordering::Release));
        assert_eq!([0, 1, 2, 3].map(|i| Has::of(0xFFFF_FFF0 + i)), all);
        assert_eq!([Has::of(0), Has::of(0xFFFF_FFF4)], [Has::default(); 2]);
        no_models();
        assert_eq!(Has::of(0xFFFF_FFF0), Has::default());
    }

    /// Effects: of feet on grass, on snow and with snow taken along, wet and dry, and of what flies along.
    const GREEN: u32 = 0x801;
    const PUFF: u32 = 0x802;
    const FLECKS: u32 = 0x803;
    const CRUMBS: u32 = 0x804;
    const BLADES: u32 = 0x805;
    const SWIRL: u32 = 0x806;

    /// Lists as the game has them. Models: one with all there is for snow, one with loose snow only, one with nothing for it, and one whose lists are not there.
    fn lists(g: &Game) {
        let inside = |to: usize, of: &[[u32; 2]]| {
            let at = g.room();
            (there(to, at), there(to + 8, of.len() as u16));
            of.iter().enumerate().for_each(|(i, v)| there(at + i * 8, *v));
        };
        let made = |v: [u32; 2]| {
            let at = g.room();
            there(at, v);
            at
        };
        list(g, RVA_MODELS, &[(0x11, made([0x21, 0x31])), (0x12, made([0x22, 0x32])), (0x13, made([0x21, 0x33])), (0x14, made([0x98, 0x99]))]);
        let seen = |along: u32| {
            let at = g.room();
            there(at + SEEN_ALONG, along);
            at
        };
        list(g, RVA_SEEN, &[(0x21, seen(0x41)), (0x22, seen(0x42))]);
        let feet = |kinds: &[[u32; 2]]| {
            let at = g.room();
            inside(at + KINDS, kinds);
            at
        };
        list(g, RVA_FEET, &[
            (0x31, feet(&[[ANY, 0x51], [PRESSED, 0x52], [GRASS, 0x53], [TAKEN, 0x54]])),
            (0x32, feet(&[[ANY, 0x51], [LOOSE, 0x52], [GRASS, 0x53]])),
            (0x33, feet(&[[ANY, 0x51], [PRESSED, 0x55], [GRASS, 0x53]])),
        ]);
        let row = |effect: u32| {
            let at = g.room();
            there(at, [0x900u32, effect, 0x901]);
            at
        };
        list(g, RVA_ROWS, &[(0x51, row(0x61)), (0x52, row(0x62)), (0x53, row(0x63)), (0x54, row(0x64)), (0x55, row(0x65))]);
        let throws = |dry: [u32; 3], wet: [u32; 3], from: f32| {
            let at = g.room();
            there(at, [dry[0], dry[1], dry[2], wet[0], wet[1], wet[2], 0x99, 0x99, from.to_bits()]);
            at
        };
        list(g, RVA_EFFECTS, &[
            (0x61, throws([CRUMBS, 0, 0], [CRUMBS, 0, 0], 0.5)),
            (0x62, throws([PUFF, 0, 0], [0, 0, FLECKS], 0.5)),
            (0x63, throws([GREEN, GREEN, 0], [CRUMBS, 0, 0], 0.5)),
            (0x64, throws([GREEN, 0, 0], [FLECKS, 0, FLECKS], 0.5)),
            (0x65, throws([0; 3], [0; 3], 0.5)),
        ]);
        list(g, RVA_TAKEN, &[(SNOW_TAKEN, made([TAKEN, 0]))]);
        let along = |kinds: &[(u32, u32)]| {
            let (at, to) = (g.room(), g.room());
            (there(at + KINDS, to), there(at + KINDS + 8, kinds.len() as u16));
            for (i, (kind, name)) in kinds.iter().enumerate() {
                there(to + i * 16, [u64::from(*kind), made([0, 0]) as u64]);
                there(rd::<u64>(to + i * 16 + 8).unwrap() as usize + 8, *name);
            }
            at
        };
        list(g, RVA_ALONG_KINDS, &[(0x41, along(&[(PRESSED, 0x71), (GRASS, 0x72), (3, 0x73)])), (0x42, along(&[(ANY, 0x72), (GRASS, 0x73)]))]);
        let flies = |used: u8, name: u32| {
            let at = made([u32::from(used), name]);
            there(at + 8, 0x99u32);
            at
        };
        list(g, RVA_ALONG_EFFECTS, &[(0x71, flies(1, SWIRL)), (0x72, flies(1, BLADES)), (0x73, flies(0, BLADES))]);
    }

    #[test]
    fn the_lists_say_what_feet_have_in_the_snow() {
        let g = Game::new();
        let none = Lists::of(BASE);
        assert!(none.models.is_empty() && none.feet.is_empty() && none.taken.is_none() && none.in_snow(0x31, |_| true).is_none(), "nothing is there");
        lists(&g);
        let l = Lists::of(BASE);
        assert_eq!(l.models, [(0x11, [0x31, 0x41]), (0x12, [0x32, 0x42]), (0x13, [0x33, 0x41]), (0x14, [0x99, 0])]);
        // What is taken along comes first, with the names for wet ground. If none of that is there a kind of snow is taken that has one that is; if there is none at all it stays the first.
        let taken = Some(((TAKEN, true), vec![FLECKS, FLECKS]));
        assert_eq!([l.in_snow(0x31, |_| true), l.in_snow(0x31, |_| false), l.in_snow(0x31, |n| n == FLECKS)], [taken.clone(), taken.clone(), taken.clone()]);
        assert_eq!(l.in_snow(0x31, |n| n == PUFF), Some(((PRESSED, false), vec![PUFF, FLECKS])));
        assert_eq!(l.in_snow(0x32, |_| false), Some(((LOOSE, false), vec![PUFF, FLECKS])));
        // An entry without any name is as good as none, and what is for any ground is none for snow.
        assert_eq!([l.in_snow(0x33, |_| true), l.in_snow(0x99, |_| true)], [None, None]);
        // The names for wet ground are not taken where nothing is that wet.
        let mut dry = Lists::of(BASE);
        dry.feet.get_mut(&0x31).unwrap().get_mut(&TAKEN).unwrap()[HOW_WET] = 2.0f32.to_bits();
        assert_eq!(dry.in_snow(0x31, |_| true), Some(((TAKEN, true), vec![GREEN])));
        assert_eq!(l.could_be(PRESSED), [GREEN, PUFF, FLECKS, SWIRL].into());
        assert_eq!(l.on(GRASS), [GREEN].into());
        // What flies along: an entry of its own, one that is not in use, and what is for any ground.
        assert_eq!([l.flies(0x41, GRASS), l.flies(0x41, 3), l.flies(0x41, 38), l.flies(0x42, 38), l.flies(0x42, GRASS), l.flies(0x99, GRASS)], [Some(BLADES), None, None, Some(BLADES), None, None]);
        assert_eq!([l.flies_over_snow(0x41, PRESSED), l.flies_over_snow(0x42, PRESSED)], [Some(SWIRL), None]);
    }

    /// The worker tells of all once the effects of hits are ready, has those of feet white from then on, and gives all back.
    #[test]
    fn what_feet_throw_up_is_white_while_snow_lies() {
        let _one = alone();
        (WRITES.set(true), KNOWN.set(true));
        let g = Game::new();
        let mut hits = Hits::default();
        let mut s = Steps::default();
        s.look(BASE, 1000, &mut hits);
        assert_eq!(s.later, 0, "without a hook nothing is looked for");
        HOOKED.store(true, Ordering::Release);
        s.look(BASE, 1000, &mut hits);
        assert_eq!(s.later, 0, "what makes the effects white is not ready");
        hits = ready(&g);
        s.look(BASE, 2000, &mut hits);
        assert!(!s.ready && !READY.load(Ordering::Acquire), "the lists are not there yet");
        lists(&g);
        let rule = |name: u32, colour: [f32; 3]| (name, g.rule(name, [1.0; 4], &[its(colour, 0.5)]));
        let rules = [rule(GREEN, [0.3, 0.6, 0.2]), rule(PUFF, [0.95, 0.97, 1.0]), rule(FLECKS, BROWN), rule(CRUMBS, BROWN), rule(SWIRL, BROWN)];
        packs(&g, &rules.each_ref().map(|r| (r.0, r.1.0)));
        s.look(BASE, 3000, &mut hits);
        assert!(!s.ready, "not again so soon");
        s.look(BASE, 5000, &mut hits);
        assert!(s.ready && READY.load(Ordering::Acquire));
        let has = [0x11, 0x12, 0x13, 0x14].map(Has::of);
        assert_eq!(has, [
            Has { feet: Some((TAKEN, true)), along: true },
            Has { feet: Some((LOOSE, false)), along: false },
            Has { feet: None, along: true },
            Has::default(),
        ]);
        // What is taken in the snow is white, what is not is the game's.
        assert_eq!(rules.each_ref().map(|r| colours(r.1.0)), [None, Some(false), Some(true), None, Some(true)]);
        let goes_by_it = || rules.each_ref().map(|r| rd::<f32>(r.1.1[0] + SHARE).unwrap() > 0.5);
        assert_eq!(goes_by_it(), [false, false, true, false, true]);
        // Materials 1 is grass, 2 snow, 5 tarmac, of a kind that one list has not in use and the other has with any ground.
        assert_eq!([0, 1, 2, 3, 4, 5, 6, 64, u64::MAX].map(flies_over), [true, true, true, true, true, true, false, false, false]);
        s.let_go();
        hits.let_go(BASE);
        assert!(!READY.load(Ordering::Acquire) && !s.ready && Has::of(0x11) == Has::default() && !flies_over(1) && goes_by_it() == [false; 5]);
        // And once more.
        hits = ready(&g);
        s.look(BASE, 20_000, &mut hits);
        assert!(s.ready && Has::of(0x11) == has[0] && goes_by_it() == [false, false, true, false, true]);
        (s.let_go(), hits.let_go(BASE), HOOKED.store(false, Ordering::Release));
    }

    /// The hooks go in only where the program is the known one, whoever has a jump at its start, and where what starts in the snow is made white.
    #[test]
    fn it_knows_the_functions() {
        let _one = alone();
        for code in [&STEP[..], &ALONG[..]] {
            assert!(!known(BASE, code), "nothing is there");
            for (at, from, many, _) in code {
                (0..from + many).for_each(|i| there(BASE + at + i, 0x90u8));
            }
            for first in [0x41u8, 0x56, 0xE9] {
                there(BASE + code[0].0, first);
                assert!(!known(BASE, code), "other code");
            }
        }
        hook(BASE);
        assert!(!HOOKED.load(Ordering::Acquire) && ORIG.iter().all(|o| o.load(Ordering::Acquire) != BASE + RVA_STEP));
    }
}
