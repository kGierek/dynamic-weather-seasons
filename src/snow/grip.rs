//! How well tyres hold on the snow. The game goes by the material of the ground below each wheel, and does not know of the snow
//! on it: a street in the snow is as good as a dry one. In each step of the physics one function of the game's gives each wheel
//! what the ground does to its tyre, on several threads. Two of these numbers say how well the tyre holds: at most, and as it
//! slides. What is called here in its place lets the game work them out and takes away what the snow does ([`my_ground`]). All that comes of it is
//! the game's own: how a vehicle pulls away, brakes, turns and drifts, and which wheels spin.
//!
//! How much of the snow is gone at a wheel, and whether its vehicle is in an interior, is asked as for the marks of tyres
//! ([`super::skids::below`]). Where the ground is seen, as in the lanes that traffic wore, it is wet: a tyre holds there nearly as
//! well as ever.
//!
//! Others lose less than the player. That goes for one that takes him along, too. The police loses as much as he does, so that a chase is as slippery for both. Farther
//! off than it is known where the snow is gone they lose nothing: nobody sees them there. Nor does a train.
//!
//! The game's drivers do not know that it is slippery. They are told by numbers the game has for each of them ([`super::careful`]): so they brake earlier and take bends
//! more slowly, as much as it takes. Only one on summer tyres drives as on a dry road ([`super::summer`]).
//!
//! The player's own tyres do more than hold less: they slip in another way, by how loose or how pressed the snow is ([`super::tyre`]). A tyre made for soft ground
//! loses less, whosever it is.
//!
//! With that alone a strong engine would spin its wheels in every gear. So a tyre that pulls holds better along its way the faster the
//! vehicle goes straight ahead ([`along`]); how it pulls away, brakes and turns stays as slippery.
//!
//! All tyres of the player's vehicle hold alike ([`alike`]). Each by itself, a vehicle with one side in the lane that traffic wore and the
//! other in the snow would turn towards the snow as it pulls: the tyres on the side that holds push harder.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use super::rd;
use super::skids::{Below, Code, RVA_INSIDE, VEHICLE, below, is_inside, is_told, known, pressed};
use super::{careful, summer};
use super::tyre::{self, Snow, WHEELS};
use super::tracks::{Materials, RVA_MATERIALS};
use crate::settings::{self, SNOW_GRIP};

/// Gives a wheel what the ground does to its tyre. (the wheel, what is known of this step, a wheel to go by where this one has no
/// ground)
const RVA_GROUND: usize = 0x529_9520;
/// The only place that calls it, in the loop over the wheels of a vehicle.
const RVA_CALL: usize = 0x3D6_FCC9;
/// The set of wheels of a vehicle, by the vehicle's id. It only looks that up.
const RVA_SET: usize = 0x515_D910;
/// How it begins; how the numbers of the ground are worked out and where they are put; how a tyre goes by them; the loop over the
/// wheels of a vehicle; the two functions that are asked here; and where a vehicle gets its kind.
const CODE: [Code; 10] = [
    (RVA_GROUND, 16, 513, 0x15F7_6ED3_90A2_BC9E),
    (0x383_9A70, 16, 877, 0xE258_C4D2_1106_E1AA),
    (0x47_31B0, 16, 266, 0xD6E4_B121_1328_0F17),
    (0x4EA_9E50, 16, 411, 0x11D2_EE12_72B0_A03E),
    (0x3D6_FBF9, 0, 252, 0x8732_97F5_BAD1_925A),
    (RVA_SET, 16, 59, 0x79F4_D851_118F_1DF3),
    (RVA_INSIDE, 16, 49, 0x9210_C75D_6C66_6D3D),
    (0xF3_F590, 16, 19, 0x8DE1_4ED1_48EC_DA80),
    // How fast a wheel goes over the ground, and how much faster its tyre goes round.
    (0x518_E70E, 0, 195, 0xD2EA_0981_6E37_566F),
    (0x518_EE00, 0, 494, 0xE985_7A97_B7C4_6112),
];
/// Whether a vehicle is one of the police (its model, its id): by the tags it has itself, or else by its model. It only looks that up. And all of what it
/// calls.
const RVA_POLICE: usize = 0x506_C670;
const POLICE_CODE: [Code; 6] = [
    (RVA_POLICE, 0, 57, 0x676D_7693_734B_CD28),
    (0x1A_2A90, 0, 67, 0x3080_96C4_D098_9024),
    (0x56A_ABA0, 0, 25, 0xDDAD_4E5D_5EC0_8797),
    (0x4DB_6340, 0, 75, 0x2366_366C_6FD9_9BB0),
    (0x32E_BD00, 0, 54, 0x95E1_73DF_F78B_316D),
    (0x4E9_29D0, 0, 87, 0xDD09_0D0C_3054_BC66),
];
/// Of a wheel: whether it touches anything, where, what that is a part of (0: the ground), the number of the material there, and how
/// well its tyre holds on that at most and as it slides, each from [`LEAST`] to 1.
const TOUCHES: usize = 0xA0;
const AT: usize = 0xB0;
const ON: usize = 0x110;
const MATERIAL: usize = 0x128;
const HOLDS: usize = 0xB00;
pub(super) const LEAST: f32 = 0.01;
/// And as the last step left it: how well its tyre holds along its way, against how it does to its side; by how much faster it goes round
/// than the ground goes by, as a part of that; and how fast it goes over the ground, to its side and ahead (m/s).
const ALONG: usize = 0xB08;
const SPINS: usize = 0xB64;
const GOES: usize = 0xB90;
/// Of a vehicle: its model, its id, and its kind. Motorcycles and bicycles have two wheels, and what comes after them has no tyres: boats and
/// trains.
const MODEL: usize = 0x20;
const ID: usize = 0x9C;
const KIND: usize = 0xFA;
const TWO_WHEELS: std::ops::RangeInclusive<u8> = 7..=8;
/// Of a set of wheels: with one of these bits the game does not work the numbers out anew. Its wheels keep the last ones, from which
/// the snow has taken its part already.
const FLAGS: usize = 0x10;
const KEEPS: u32 = 0x300;
/// And how many wheels it has, with a list of them.
const COUNT: usize = 0x94;
const LIST: usize = 0x98;

/// What is left of how well a tyre holds, on the snow and where the ground is seen in it: for each choice in the menu after "off".
const LEFT: [[f32; 2]; 3] = [[0.75, 0.95], [0.5, 0.85], [0.4, 0.75]];
/// And how well a tyre that slides on pressed snow holds, against one that slides on a road.
const SMOOTH: [f32; 3] = [1.0, 1.0, 0.92];
/// Others lose this part of what the player does, the police this one if its drivers can be told, and one on two wheels this part of what one on four does: it falls
/// over sooner.
const OTHERS: f32 = 0.5;
const POLICE: f32 = 1.0;
const ON_TWO: f32 = 0.7;
/// The same of a summer tyre on snow. (The game's drivers keep far within what a usual one holds.)
const SUMMER: [f32; 3] = [0.28, 0.2, 0.16];
/// The snow is there from one frame to the next. It takes all of its part only so long after that (s), so that nobody slides off at once.
const COMES: f32 = 3.0;

/// A tyre that pulls gets back along its way what the snow took, but no more than this: none of it up to the first of these speeds (m/s), and all
/// from the second on. It is less the more the wheel goes to its side, down to nothing (as parts of how fast it goes ahead): so in a bend it still
/// breaks away.
const BACK: f32 = 0.5;
const CATCHES: [f32; 2] = [5.0, 18.0];
const ASIDE: [f32; 2] = [0.12, 0.35];

/// How long (ms) a vehicle takes to get from loose to pressed snow.
const GOES_OVER: f32 = 250.0;

/// What the player's wheels had is logged for the first time so long (ms) after the first of them, and then at most this often.
const SOON: u64 = 10_000;
const SAYS: u64 = 60_000;
/// The game's table of materials is asked at most this often, once a second.
const ASKS: u32 = 60;

static ORIG: AtomicUsize = AtomicUsize::new(0);
/// Where the function that gives a set of wheels is, and the one that knows the police (0: there is none that is known).
static SET_OF: AtomicUsize = AtomicUsize::new(0);
static POLICE_OF: AtomicUsize = AtomicUsize::new(0);
/// What a tyre of the player's loses now, on the snow and where the ground is seen in it ([`both`]). 0: nothing.
static LOSS: AtomicU64 = AtomicU64::new(0);
/// Which choice that is, from 0 on, and how much of it counts by now ([`both`]).
static CHOICE: AtomicU64 = AtomicU64::new(0);
/// How pressed the snow is below each wheel of his two vehicles, as a number of 32 bits, and what counts for each of the two, with the time (ms) it was worked out
/// ([`pressed_below`]).
static PRESSED: [[AtomicU32; WHEELS]; 2] = [const { [const { AtomicU32::new(0) }; WHEELS] }; 2];
static COUNTS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// How much of the ground is seen in the snow below each wheel of these two, as a number of 32 bits, or one of these: it is off the ground or not known yet, or
/// there is no snow.
static SEEN: [[AtomicU32; WHEELS]; 2] = [const { [const { AtomicU32::new(OFF) }; WHEELS] }; 2];
const OFF: u32 = u32::MAX;
const NO_SNOW: u32 = u32::MAX - 1;
/// Whether the code is known that a tyre's own curve needs.
static SHAPED: AtomicBool = AtomicBool::new(false);
/// A wheel of the player's, for the log; 0: none yet.
static ONE_OF_HIS: AtomicUsize = AtomicUsize::new(0);
/// The vehicle the player drives or drove last, and what it pulls; 0: none.
static HIS: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
/// How many times it was a wheel of the player's, one of the police's, and one of others ([`Drives`]).
static MANY: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
/// What the player's wheels had last ([`Had::packed`]), on as many materials and on each both with and without snow to speak of.
const MATERIALS: usize = 16;
static HAD: [AtomicU64; MATERIALS * 2] = [const { AtomicU64::new(0) }; MATERIALS * 2];

/// Two numbers in one, which is read and written at once.
fn both(v: [f32; 2]) -> u64 {
    u64::from(v[0].to_bits()) | u64::from(v[1].to_bits()) << 32
}

fn each(v: u64) -> [f32; 2] {
    [v as u32, (v >> 32) as u32].map(f32::from_bits)
}

/// Who drives a vehicle, or drove it last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Drives {
    Player,
    Police,
    Others,
}

/// How much is left of how well a tyre holds, of 1. `loss`: what the player's loses on four wheels, on the snow and where the ground
/// is seen in it; `kind`: of what kind its vehicle is; `tyre`: which part of that a tyre of its kind loses.
fn left(loss: [f32; 2], below: Below, who: Drives, kind: u8, tyre: f32) -> f32 {
    let Below::Snow(by) = below else { return 1.0 };
    let part = match who {
        Drives::Player => 1.0,
        Drives::Police => POLICE,
        Drives::Others => OTHERS,
    } * if TWO_WHEELS.contains(&kind) { ON_TWO } else { 1.0 };
    1.0 - (loss[0] * tyre + (loss[1] - loss[0] * tyre) * by) * part
}

/// Whether this vehicle is one of the police.
///
/// # Safety
/// It is there, whole, and [`POLICE_OF`] is 0 or the game's function, as it is known.
unsafe fn is_police(vehicle: usize) -> bool {
    let at = POLICE_OF.load(Ordering::Acquire);
    // SAFETY: as above.
    let model = unsafe { *((vehicle + MODEL) as *const usize) };
    if at == 0 || model == 0 {
        return false;
    }
    // SAFETY: that function takes these two, and only reads.
    unsafe {
        let is: unsafe extern "C" fn(usize, u32) -> u8 = std::mem::transmute(at);
        is(model, *((vehicle + ID) as *const u32)) != 0
    }
}

/// How many times as well a tyre holds along its way, with so much `left` of how it holds. How fast it goes to its side and ahead (m/s), and by how much
/// faster than that it goes round ([`SPINS`]). One that brakes or just rolls gets nothing.
fn along(left: f32, [aside, ahead]: [f32; 2], spins: f32) -> f32 {
    // (What is no number is not more than nothing.)
    if !(spins * ahead > 0.0) {
        return 1.0;
    }
    let soft = |v: f32, [from, to]: [f32; 2]| {
        let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let by = soft(ahead.abs(), CATCHES) * (1.0 - soft(aside.abs() / ahead.abs(), ASIDE));
    1.0 + (1.0 - left).min(BACK) * by / left.max(LEAST)
}

/// How often a wheel of the player's pulled and how often it spun then, that is, went round faster by more than such a part, by how fast it went (in
/// steps of so many km/h).
const SPUN: f32 = 0.25;
const FASTER: f32 = 20.0;
const SPEEDS: usize = 8;
static PULLED: [[AtomicU64; 2]; SPEEDS] = [const { [const { AtomicU64::new(0) }; 2] }; SPEEDS];

/// What a wheel of the player's had: on which material, how well the ground alone lets a tyre hold there (at most, as it slides), what
/// was left of that, and how much of the ground was seen (of 1).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Had {
    material: u64,
    ground: [f32; 2],
    left: f32,
    by: f32,
    pressed: f32,
}

impl Had {
    /// All of it in one number, to a thousandth, how pressed the snow was to a hundredth; never 0.
    fn packed(self) -> u64 {
        let [most, slides, left, by] = [self.ground[0], self.ground[1], self.left, self.by].map(|v| (v * 1000.0).round().clamp(0.0, 1023.0) as u64);
        1 << 63 | ((self.pressed * 100.0) as u64).min(100) << 56 | by << 46 | left << 36 | slides << 26 | most << 16 | self.material & 0xFFFF
    }

    fn unpacked(v: u64) -> Option<Had> {
        let of = |at: u32| (v >> at & 1023) as f32 / 1000.0;
        (v != 0).then(|| Had { material: v & 0xFFFF, ground: [of(16), of(26)], left: of(36), by: of(46), pressed: (v >> 56 & 127) as f32 / 100.0 })
    }

    /// Which place of [`HAD`] it has.
    fn place(self) -> usize {
        self.material as usize % MATERIALS * 2 + usize::from(self.by >= 0.5)
    }
}

/// How pressed the snow counts below a vehicle of the player's, of which this wheel, the `number`th of `many`, is on snow that is pressed so much. It is as loose
/// as below the one of them where it is loosest: the wheels in front press it for those behind, which would slip in another way then, and one that is
/// in a track alone would pull to its side. A vehicle goes from the one to the other within [`GOES_OVER`]. (Its wheels come one after the other, in one thread.)
fn pressed_below(vehicle: usize, number: usize, many: usize, is: f32, now: u64) -> f32 {
    PRESSED[vehicle][number].store(is.to_bits(), Ordering::Relaxed);
    let least = PRESSED[vehicle][..many.clamp(number + 1, WHEELS)].iter().map(|v| f32::from_bits(v.load(Ordering::Relaxed))).fold(1.0, f32::min);
    let had = COUNTS[vehicle].load(Ordering::Relaxed);
    let (was, at) = (f32::from_bits(had as u32), (had >> 32) as u32);
    let by = (now as u32).wrapping_sub(at).min(1000) as f32 / GOES_OVER;
    let counts = was + (least - was).clamp(-by, by);
    COUNTS[vehicle].store(u64::from(counts.to_bits()) | u64::from(now as u32) << 32, Ordering::Relaxed);
    counts
}

/// How much of the ground counts as seen in the snow for all tyres of a vehicle of the player's: the mean of what is seen below each that is on the ground, all of
/// it where there is no snow. The `number`th of `many` has [`SEEN`] there. `None`: none of them is in the snow. (The wheels come one after the other, in one thread.)
fn alike(vehicle: usize, number: usize, many: usize, seen: u32) -> Option<f32> {
    SEEN[vehicle][number].store(seen, Ordering::Relaxed);
    let all = SEEN[vehicle][..many.clamp(number + 1, WHEELS)].iter().map(|v| v.load(Ordering::Relaxed)).filter(|v| *v != OFF);
    let (sum, on, snow) = all.fold((0.0, 0.0, false), |(sum, on, snow), v| match v {
        NO_SNOW => (sum + 1.0, on + 1.0, snow),
        v => (sum + f32::from_bits(v), on + 1.0, true),
    });
    snow.then(|| sum / on)
}

/// In place of the game's. No lock is taken here and nothing is allocated: its threads come here for each wheel.
unsafe extern "C" fn my_ground(wheel: usize, step: usize, other: usize) {
    // SAFETY: the original has the same signature, and is called with what came. The wheel is the game's, whole and writable, and its
    // vehicle and that one's set of wheels are there, as the original reads them. What is changed is read only later in the step.
    unsafe {
        let orig: unsafe extern "C" fn(usize, usize, usize) = std::mem::transmute(ORIG.load(Ordering::Acquire));
        orig(wheel, step, other);
        let loss = LOSS.load(Ordering::Acquire);
        if loss == 0 && !careful::any() {
            return;
        }
        let (at, vehicle) = (*((wheel + AT) as *const [f32; 3]), *((wheel + VEHICLE) as *const usize));
        let (kind, which) = (*((vehicle + KIND) as *const u8), HIS.iter().position(|v| v.load(Ordering::Relaxed) == vehicle));
        let his = which.is_some();
        if *((wheel + TOUCHES) as *const u32) == 0 || *((wheel + ON) as *const usize) != 0 {
            // One of the player's that is off the ground, or off the vehicle, does not say how loose the snow is below the others.
            if let Some(which) = which.filter(|_| loss != 0) {
                let set_of: unsafe extern "C" fn(u32) -> usize = std::mem::transmute(SET_OF.load(Ordering::Acquire));
                let set = set_of(*((vehicle + ID) as *const u32));
                let number = if set == 0 { None } else { number_of(set, wheel) };
                if let Some([n, _]) = number {
                    PRESSED[which][n].store(1.0f32.to_bits(), Ordering::Relaxed);
                    SEEN[which][n].store(OFF, Ordering::Relaxed);
                }
            }
            return;
        }
        if kind > *TWO_WHEELS.end() || loss == 0 && his {
            return;
        }
        let set_of: unsafe extern "C" fn(u32) -> usize = std::mem::transmute(SET_OF.load(Ordering::Acquire));
        let set = set_of(*((vehicle + ID) as *const u32));
        if set == 0 {
            return;
        }
        let (shaped, number) = (SHAPED.load(Ordering::Acquire), number_of(set, wheel));
        let is = if loss == 0 || !his && !is_told(at) { Below::Bare } else { below(at, || is_inside(vehicle)) };
        let who = if his {
            Drives::Player
        } else if loss != 0 && is_police(vehicle) && careful::goes_by_it(vehicle) {
            Drives::Police
        } else {
            Drives::Others
        };
        let part = if shaped { tyre::part(wheel) } else { 1.0 };
        // Once for each vehicle and step. (He goes by the snow that lies all over, not by each place where some is gone.)
        if !his && number.is_some_and(|[n, _]| n == 0) {
            let all = if matches!(is, Below::Snow(_)) && !summer::is_one(vehicle) { Below::Snow(0.0) } else { Below::Bare };
            careful::put(vehicle, left(each(loss), all, who, kind, part));
        }
        let by = match (which, number) {
            (Some(which), Some([n, many])) => alike(which, n, many, if let Below::Snow(by) = is { by.to_bits() } else { NO_SNOW }),
            _ => if let Below::Snow(by) = is { Some(by) } else { None },
        };
        let Some(by) = by else { return };
        let (is, snow) = (Below::Snow(by), matches!(is, Below::Snow(_)));
        if *((set + FLAGS) as *const u32) & KEEPS != 0 {
            return;
        }
        let holds = (wheel + HOLDS) as *mut [f32; 2];
        let ground = *holds;
        let place = which.filter(|_| shaped).and_then(|vehicle| Some((vehicle, number?)));
        let pressed = place.map_or(0.0, |(vehicle, [number, many])| pressed_below(vehicle, number, many, if snow { pressed(at) } else { 1.0 }, super::ticks()));
        // (One on two wheels keeps the curve of the ground: on another it would fall over as it leans.)
        let place = place.filter(|_| !TWO_WHEELS.contains(&kind)).map(|(vehicle, [number, _])| [vehicle, number]);
        let [choice, much] = each(CHOICE.load(Ordering::Relaxed));
        let choice = (choice as usize).min(LEFT.len() - 1);
        let own = place.and_then(|place| tyre::put(wheel, step, place, Snow { by, pressed, left: LEFT[choice], smooth: SMOOTH[choice], much, sharp: settings::value(settings::TIRE_FEEL) != 0 }));
        let (goes, spins) = (*((wheel + GOES) as *const [f32; 2]), *((wheel + SPINS) as *const f32));
        let left = own.unwrap_or_else(|| {
            let left = if who == Drives::Others && summer::is_one(vehicle) {
                summer::slides(goes, spins);
                1.0 - (1.0 - (SUMMER[choice] + (LEFT[choice][1] - SUMMER[choice]) * by)) * much
            } else {
                left(each(loss), is, who, kind, part)
            };
            *holds = ground.map(|v| (v * left).max(LEAST));
            left
        });
        let way = (wheel + ALONG) as *mut f32;
        *way *= along(left, goes, spins);
        MANY[who as usize].fetch_add(1, Ordering::Relaxed);
        if his {
            if spins * goes[1] > 0.0 {
                let at = &PULLED[((goes[1].abs() * 3.6 / FASTER) as usize).min(SPEEDS - 1)];
                at[0].fetch_add(1, Ordering::Relaxed);
                at[1].fetch_add(u64::from(spins.abs() > SPUN), Ordering::Relaxed);
            }
            let had = Had { material: *((wheel + MATERIAL) as *const u64), ground, left, by, pressed };
            HAD[had.place()].store(had.packed(), Ordering::Relaxed);
            ONE_OF_HIS.store(wheel, Ordering::Relaxed);
        }
    }
}

/// Which wheel of a set of wheels this one is, and how many there are; none beyond [`WHEELS`].
///
/// # Safety
/// Both are there and whole.
unsafe fn number_of(set: usize, wheel: usize) -> Option<[usize; 2]> {
    // SAFETY: as the game's own loop reads it, from which the hook is called.
    unsafe {
        let (count, list) = (*((set + COUNT) as *const i32), *((set + LIST) as *const *const usize));
        let many = usize::try_from(count).ok().filter(|_| !list.is_null())?.min(WHEELS);
        (0..many).find(|&i| *list.add(i) == wheel).map(|i| [i, many])
    }
}

/// Puts the hook in, at the start: it holds the game up for a moment.
pub(super) fn hook(base: usize) {
    SET_OF.store(base + RVA_SET, Ordering::Release);
    ORIG.store(base + RVA_GROUND, Ordering::Release);
    if known(base, &POLICE_CODE) {
        POLICE_OF.store(base + RVA_POLICE, Ordering::Release);
    } else {
        tracing::warn!("snow: it is not known which vehicles are the police's: their tyres hold on the snow as those of all others");
    }
    SHAPED.store(known(base, &tyre::CODE), Ordering::Release);
    if !SHAPED.load(Ordering::Acquire) {
        tracing::warn!("snow: the curves of tyres are not known: all of them slip on the snow as on the ground below it, and hold less");
    }
    // SAFETY: the code there is as it is known; ours is of the same signature, and a part of this library, which stays.
    let done = if known(base, &CODE) { unsafe { crate::loader::divert(base + RVA_CALL, base + RVA_GROUND, my_ground as *const () as usize) } } else { Err("other code".to_owned()) };
    match done {
        Ok(()) => tracing::info!("snow: tyres hold less on the snow"),
        Err(e) => tracing::warn!("snow: tyres hold on the snow as on the ground below it: {e}"),
    }
}

// ------------------------------------------------------------------ the worker's side

/// The kinds of ground the game has for tyres: their names' hashes.
const CLASSES: [(u32, &str); 6] = [
    (0x33CC_3801, "OnRoadHighGrip"),
    (0xA70E_3A03, "OnRoadLowGrip"),
    (0x6466_2362, "OffRoadHighGrip"),
    (0xC684_3454, "OffRoadMediumGrip"),
    (0x4FF0_9A83, "OffRoadLowGrip"),
    (0x535F_18DA, "OffRoadVeryLowGrip"),
];
/// Where the list of them is in the game's table of materials, with how many there are before it, and how large each is.
const CLASS_LIST: usize = 0x3C0;
const CLASS_MANY: usize = 0x3BC;
const CLASS_SIZE: usize = 0x5C;
/// Of one: its name; how well tyres hold there at most and as they slide, for those the ground does least to and for those it does most
/// to; and what they lose of that where it is wet. And which one a material is of.
const CLASS_HOLDS: [usize; 2] = [0x04, 0x24];
const CLASS_WET: usize = 0x44;
/// And how much it holds a wheel up, by four numbers, in the same two ways. Loose snow does as the second class of soft ground, which is loose sand.
const CLASS_HOLDS_UP: [usize; 2] = [0x14, 0x34];
const SAND: u32 = 0xC684_3454;
const MATERIAL_CLASS: usize = 0x60;
/// The kinds of ground that are snow to the game's effects ([`super::tracks::MATERIAL_KIND`]), and ice.
const SNOWS: [(u32, &str); 4] = [(23, "ice"), (24, "loose snow"), (25, "pressed snow"), (26, "slush")];

/// The name of the class with this number.
fn class(base: usize, n: u32) -> Option<String> {
    let table = rd::<usize>(base + RVA_MATERIALS)?;
    let at = rd::<usize>(table + CLASS_LIST)? + n as usize * CLASS_SIZE;
    let hash = rd::<u32>(at).filter(|_| rd::<u32>(table + CLASS_MANY).is_some_and(|many| n < many))?;
    Some(CLASSES.iter().find(|c| c.0 == hash).map_or_else(|| format!("{hash:08x}"), |c| c.1.to_owned()))
}

/// How much one of them, which is there, holds a wheel up: for the tyre it does least to, and for the one it does most to.
fn holds_up(at: usize) -> Option<[[f32; 4]; 2]> {
    let [least, most] = CLASS_HOLDS_UP.map(|of| rd::<[f32; 4]>(at + of));
    Some([least?, most?])
}

/// The same of loose sand.
fn sand(base: usize) -> Option<[[f32; 4]; 2]> {
    let table = rd::<usize>(base + RVA_MATERIALS)?;
    let (first, many) = (rd::<usize>(table + CLASS_LIST)?, rd::<u32>(table + CLASS_MANY)?.min(32) as usize);
    let at = (0..many).map(|n| first + n * CLASS_SIZE).find(|at| rd::<u32>(*at) == Some(SAND))?;
    holds_up(at).filter(|v| v.as_flattened().iter().all(|v| (0.0..10.0).contains(v)))
}

/// The game's own numbers for all of them, and of which ones its own snow and ice are.
fn classes(base: usize) -> Option<String> {
    let table = rd::<usize>(base + RVA_MATERIALS)?;
    let (first, many) = (rd::<usize>(table + CLASS_LIST)?, rd::<u32>(table + CLASS_MANY)?.min(32));
    let one = |n: u32| {
        let at = first + n as usize * CLASS_SIZE;
        let [a, b, wet] = [CLASS_HOLDS[0], CLASS_HOLDS[1], CLASS_WET].map(|of| rd::<[f32; 2]>(at + of));
        let ([a, b], wet) = ([a?, b?], wet?);
        let [least, most] = holds_up(at)?;
        Some(format!("{} {:.2}/{:.2} to {:.2}/{:.2}, wet -{:.2}/{:.2}, holds up {least:.3?} to {most:.3?}", class(base, n)?, a[0], a[1], b[0], b[1], wet[0], wet[1]))
    };
    let all = Materials::of(base)?;
    let of = |kind: u32| (0..u64::from(all.many.min(4096))).find(|n| all.kind(*n) == Some(kind)).and_then(|n| class(base, rd(all.at(n)? + MATERIAL_CLASS)?));
    let snows: Vec<String> = SNOWS.iter().filter_map(|(kind, name)| Some(format!("{name}: {}", of(*kind)?))).collect();
    Some(format!("{}; its own {}", (0..many).filter_map(one).collect::<Vec<_>>().join("; "), snows.join(", ")))
}

/// What the player's wheels had since that was last asked, each material with the class it is of.
fn had(base: usize) -> String {
    let all = Materials::of(base);
    let of = |material: u64| class(base, rd(all.as_ref()?.at(material)? + MATERIAL_CLASS)?);
    let one = |h: Had| {
        let is = of(h.material).unwrap_or_else(|| "of no known class".to_owned());
        let (by, pressed) = (h.by * 100.0, h.pressed * 100.0);
        format!("material {} ({is}) {:.3}/{:.3} times {:.3} with {by:.0}% of the ground seen and the rest {pressed:.0}% pressed", h.material, h.ground[0], h.ground[1], h.left)
    };
    HAD.iter().filter_map(|h| Had::unpacked(h.swap(0, Ordering::Relaxed))).map(one).collect::<Vec<_>>().join("; ")
}

/// How often each of the player's wheels pulled since that was last asked, and in how many of 100 times it spun, by how fast it went.
fn pulled() -> String {
    let one = |(i, at): (usize, &[AtomicU64; 2])| {
        let [all, spun] = at.each_ref().map(|n| n.swap(0, Ordering::Relaxed));
        (all > 0).then(|| format!("{:.0}+ km/h: {}% of {all}", i as f32 * FASTER, spun * 100 / all))
    };
    PULLED.iter().enumerate().filter_map(one).collect::<Vec<_>>().join(", ")
}

/// What the worker keeps of it.
#[derive(Default)]
pub(super) struct Grip {
    /// How much the snow takes by now, of all it is to take, and when that was worked out.
    much: f32,
    at: u64,
    /// When to log what the player's wheels had, how many there were by the last time, and whether the game's own numbers were logged.
    next: u64,
    were: [u64; 3],
    listed: bool,
    /// How many times the game's table of materials was asked how much loose sand holds a wheel up, and when it may be again (ms).
    asks: u32,
    asked: u64,
    /// The kind of tyre that was logged last.
    tyre: String,
}

impl Grip {
    /// Often, whether snow lies or not. `shown`: it is seen on the ground; `his`: what the player drives and what that pulls (0: none).
    pub(super) fn look(&mut self, now: u64, shown: bool, his: [usize; 2]) {
        let passed = now.saturating_sub(std::mem::replace(&mut self.at, now)).min(1000) as f32 / 1000.0;
        // As it goes the hook finds none from the same frame on.
        self.much = if shown { (self.much + passed / COMES).min(1.0) } else { 0.0 };
        for ((h, v), seen) in HIS.iter().zip(his).zip(&SEEN) {
            if h.swap(v, Ordering::Relaxed) != v {
                seen.iter().for_each(|s| s.store(OFF, Ordering::Relaxed));
            }
        }
        let chosen = usize::from(settings::value(SNOW_GRIP)).checked_sub(1).and_then(|i| LEFT.get(i));
        CHOICE.store(both([f32::from(settings::value(SNOW_GRIP).saturating_sub(1)), self.much]), Ordering::Relaxed);
        LOSS.store(both(chosen.map_or([0.0; 2], |left| left.map(|l| (1.0 - l) * self.much))), Ordering::Release);
    }

    /// Logs now and then what the player's wheels had, if there were any.
    pub(super) fn says(&mut self, base: usize, now: u64) {
        if self.asks < ASKS && now >= self.asked && rd::<usize>(base + RVA_MATERIALS).is_some_and(|table| table != 0) {
            (self.asked, self.asks) = (now + 1000, self.asks + 1);
            if let Some(sand) = sand(base) {
                tyre::sand_is(sand);
                self.asks = ASKS;
            } else if self.asks == ASKS {
                tracing::warn!("snow: it is not known how much loose sand holds a wheel up: loose snow does not");
            }
        }
        let many = MANY.each_ref().map(|m| m.load(Ordering::Relaxed));
        if many[0] == self.were[0] {
            return;
        }
        if self.next == 0 {
            self.next = now + SOON;
        }
        if now < self.next {
            return;
        }
        if !self.listed && let Some(all) = classes(base) {
            self.listed = true;
            tracing::info!("snow: how well the game lets tyres hold, at most/sliding: {all}");
            tracing::info!("snow: how far its drivers brake, open the throttle and take bends, by their style: {}", careful::told());
        }
        let [his, police, others] = [Drives::Player, Drives::Police, Drives::Others].map(|who| many[who as usize] - self.were[who as usize]);
        tracing::info!("snow: the player's wheels held on the snow, at most/sliding: {}; {his} wheels, {police} of the police and {others} of others; they spun as they pulled, from {}", had(base), pulled());
        if let Some(is) = tyre::told(ONE_OF_HIS.load(Ordering::Relaxed)).filter(|is| *is != self.tyre) {
            tracing::info!("snow: the player's tyres: {is}");
            self.tyre = is;
        }
        (self.next, self.were) = (now + SAYS, many);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::sync::Mutex;
    use std::sync::atomic::AtomicBool;

    use super::super::skids::tests::{alone, told};
    use super::super::skids::{Told, known};
    use super::super::tracks::MATERIAL_KIND;
    use super::super::{BASE, there};
    use super::*;

    const CAR: u8 = 0;
    const MOTORCYCLE: u8 = 7;
    const BICYCLE: u8 = 8;
    const BOAT: u8 = 9;
    const TRAIN: u8 = 12;

    /// What a tyre loses with each choice after "off".
    fn loss(chosen: usize) -> [f32; 2] {
        LEFT[chosen].map(|l| 1.0 - l)
    }

    fn rounded(v: f32) -> f32 {
        (v * 10_000.0).round() / 10_000.0
    }

    #[test]
    fn the_more_snow_lies_the_less_a_tyre_holds() {
        use Drives::{Others, Player, Police};
        let of = |chosen: usize, by: f32, who: Drives, kind: u8| rounded(left(loss(chosen), Below::Snow(by), who, kind, 1.0));
        // All of it lies, half of the ground is seen, all of it is.
        let car = |chosen: usize, who: Drives| [0.0, 0.5, 1.0].map(|by| of(chosen, by, who, CAR));
        assert_eq!([0, 1, 2].map(|c| car(c, Player)), [[0.75, 0.85, 0.95], [0.5, 0.675, 0.85], [0.4, 0.575, 0.75]]);
        // Others lose half as much, the police all of it.
        assert_eq!([0, 1, 2].map(|c| car(c, Others)), [[0.875, 0.925, 0.975], [0.75, 0.8375, 0.925], [0.7, 0.7875, 0.875]]);
        assert_eq!([0, 1, 2].map(|c| car(c, Police)), [0, 1, 2].map(|c| car(c, Player)));
        // One on two wheels keeps more than a car, whatever is chosen.
        assert_eq!([MOTORCYCLE, BICYCLE].map(|kind| [0, 1, 2].map(|c| of(c, 0.0, Player, kind))), [[0.825, 0.65, 0.58]; 2]);
        assert_eq!([Others, Police].map(|who| of(1, 0.0, who, MOTORCYCLE)), [0.825, 0.65]);
        // A tyre made for soft ground loses less on snow, and as much as any where the ground is seen.
        assert_eq!([0.0, 1.0].map(|by| rounded(left(loss(1), Below::Snow(by), Others, CAR, 0.5))), [0.875, 0.925]);
        // Without snow, indoors and with the option off nothing is lost.
        assert!([Below::Bare, Below::Indoors].iter().all(|is| left(loss(2), *is, Player, CAR, 1.0) == 1.0));
        assert_eq!((both([0.0; 2]), left(each(0), Below::Snow(0.0), Player, CAR, 1.0), each(both([0.5, 0.15]))), (0, 1.0, [0.5, 0.15]));
    }

    /// A tyre that pulls catches with the speed on a straight way; as the wheel spins on the spot, brakes, rolls or goes to its side it does not.
    #[test]
    fn a_tyre_catches_with_the_speed() {
        let km_h = |v: f32| v / 3.6;
        // How well it holds along its way against a road without snow.
        let holds = |left: f32, aside: f32, ahead: f32, spins: f32| rounded(left * along(left, [aside * ahead, ahead], spins));
        assert_eq!([0.0, 10.0, 18.0].map(|v| holds(0.5, 0.0, km_h(v), 10.0)), [0.5; 3]);
        let by_speed: Vec<f32> = (0..15).map(|i| holds(0.5, 0.05, km_h(i as f32 * 10.0), 0.4)).collect();
        assert!(by_speed.is_sorted() && by_speed[4] > 0.65 && by_speed[4] < 0.8 && by_speed[7..].iter().all(|v| *v == 1.0), "{by_speed:?}");
        // On ice it stays slippery, and with little to lose it is a road again.
        assert_eq!([0.75, 0.5, 0.3, 0.85, 1.0].map(|left| holds(left, 0.0, km_h(100.0), 0.4)), [1.0, 1.0, 0.8, 1.0, 1.0]);
        // The more it goes to its side the less, to both of them, and the same the other way round.
        let aside: Vec<f32> = (0..8).map(|i| holds(0.5, i as f32 * 0.06, km_h(100.0), 0.4)).collect();
        assert!(aside[..3].iter().all(|v| *v == 1.0) && aside.is_sorted_by(|a, b| a >= b) && aside[4] < 0.8 && aside[6..].iter().all(|v| *v == 0.5), "{aside:?}");
        assert_eq!(holds(0.5, -0.2, km_h(100.0), 0.4), holds(0.5, 0.2, km_h(100.0), 0.4));
        assert_eq!(holds(0.5, 0.0, -km_h(100.0), -0.4), 1.0);
        // It brakes, it rolls, it rolls back as it pulls, and what is no number.
        let none = [(100.0, -0.4), (100.0, 0.0), (-100.0, 0.4), (0.0, 0.4), (f32::NAN, 0.4), (100.0, f32::NAN)];
        assert_eq!(none.map(|(v, spins)| along(0.5, [0.0, km_h(v)], spins)), [1.0; 6]);
        assert!(along(0.0, [0.0, 40.0], 0.4).is_finite());
    }

    /// How well the ground lets a tyre hold, as the game's function writes it down unless the set of wheels says to leave it.
    const GROUND: [f32; 2] = [0.96, 0.8];
    static CALLED: Mutex<Vec<[usize; 2]>> = Mutex::new(Vec::new());
    static KEPT: AtomicBool = AtomicBool::new(false);
    unsafe extern "C" fn games(wheel: usize, step: usize, other: usize) {
        CALLED.lock().unwrap().push([step, other]);
        if !KEPT.load(Ordering::Relaxed) {
            // SAFETY: the wheel of the test below.
            unsafe { *((wheel + HOLDS) as *mut [f32; 3]) = [GROUND[0], GROUND[1], 1.5] };
        }
    }
    static INDOORS: AtomicBool = AtomicBool::new(false);
    unsafe extern "C" fn inside(_: usize) -> u8 {
        u8::from(INDOORS.load(Ordering::Relaxed))
    }
    static SET: AtomicUsize = AtomicUsize::new(0);
    unsafe extern "C" fn set_of(id: u32) -> usize {
        assert_eq!(id, 0x4_0007);
        SET.load(Ordering::Relaxed)
    }

    static POLICE_CAR: AtomicBool = AtomicBool::new(false);
    unsafe extern "C" fn police(model: usize, id: u32) -> u8 {
        assert_eq!((model, id), (0x7770, 0x4_0007));
        u8::from(POLICE_CAR.load(Ordering::Relaxed))
    }

    #[repr(align(16))]
    struct Bytes([u8; 0x1200]);
    impl Bytes {
        fn put<const N: usize>(&mut self, at: usize, v: [u8; N]) {
            self.0[at..at + N].copy_from_slice(&v);
        }
        fn at(&self) -> usize {
            self.0.as_ptr() as usize
        }
    }

    /// The hook itself, with a wheel as the game has it.
    #[test]
    fn a_wheel_on_the_snow_holds_less() {
        let _one = alone();
        let was = BASE.swap(inside as *const () as usize - RVA_INSIDE, Ordering::AcqRel);
        ORIG.store(games as *const () as usize, Ordering::Release);
        SET_OF.store(set_of as *const () as usize, Ordering::Release);
        let [mut wheel, mut vehicle, mut set] = [(); 3].map(|_| Box::new(Bytes([0; 0x1200])));
        SET.store(set.at(), Ordering::Relaxed);
        wheel.put(VEHICLE, vehicle.at().to_ne_bytes());
        wheel.put(MATERIAL, 17u64.to_ne_bytes());
        vehicle.put(ID, 0x4_0007u32.to_ne_bytes());
        vehicle.put(MODEL, 0x7770usize.to_ne_bytes());
        HAD.iter().for_each(|h| h.store(0, Ordering::Relaxed));
        LOSS.store(both(loss(1)), Ordering::Release);
        CHOICE.store(both([1.0, 1.0]), Ordering::Relaxed);
        let mut t = Told::default();
        // The ground is seen to the west of 0, and from there on over 1 m less and less.
        told(&mut t, 1000, [0.0, 0.0], |x, _| (1.0 - x).clamp(0.0, 1.0));
        // How fast it goes to its side and ahead and by how much faster it goes round, and how well it held along its way then.
        let (speeds, way) = (Cell::new([0.0f32; 3]), Cell::new(0.0));
        let (is_at, list) = (vehicle.at(), [wheel.at()]);
        set.put(COUNT, 1i32.to_ne_bytes());
        set.put(LIST, (list.as_ptr() as usize).to_ne_bytes());
        let mut goes = |x: f32, his: bool, kind: u8, touches: u32, on: usize, flags: u32| {
            [GOES, GOES + 4, SPINS].iter().zip(speeds.get()).for_each(|(at, v)| wheel.put(*at, v.to_ne_bytes()));
            HIS[0].store(if his { vehicle.at() } else { 0 }, Ordering::Relaxed);
            wheel.put(TOUCHES, touches.to_ne_bytes());
            wheel.put(ON, on.to_ne_bytes());
            [x, 0.0, 5.0].iter().enumerate().for_each(|(i, v)| wheel.put(AT + i * 4, v.to_ne_bytes()));
            vehicle.put(KIND, [kind]);
            set.put(FLAGS, flags.to_ne_bytes());
            KEPT.store(flags & KEEPS != 0, Ordering::Relaxed);
            // SAFETY: as the game calls it: a wheel that is whole, of a vehicle that is there.
            unsafe { my_ground(wheel.0.as_mut_ptr() as usize, 0x11, 0x22) };
            assert_eq!(std::mem::take(&mut *CALLED.lock().unwrap()), [[0x11, 0x22]], "the game's own is done once, with what came");
            way.set(rounded(f32::from_ne_bytes(wheel.0[ALONG..ALONG + 4].try_into().unwrap())));
            [0, 4].map(|i| rounded(f32::from_ne_bytes(wheel.0[HOLDS + i..HOLDS + i + 4].try_into().unwrap())))
        };
        let less = |by: f32| GROUND.map(|v| rounded(v * by));
        // On the snow, as often as it is called, as the game writes its own each time; and where the ground is seen.
        assert_eq!([goes(20.0, true, CAR, 1, 0, 0), goes(20.0, true, CAR, 1, 0, 0), goes(-20.0, true, CAR, 1, 0, 0)], [less(0.5), less(0.5), less(0.85)]);
        assert_eq!([goes(20.0, false, CAR, 1, 0, 0), goes(-20.0, false, CAR, 1, 0, 0), goes(20.0, true, BICYCLE, 1, 0, 0)], [less(0.75), less(0.925), less(0.65)]);
        // One of the police's holds as well as those of others, as long as its driver cannot be told how slippery it is.
        assert_eq!([(0, true), (police as *const () as usize, false), (police as *const () as usize, true)].map(|(at, is)| {
            POLICE_OF.store(at, Ordering::Release);
            POLICE_CAR.store(is, Ordering::Relaxed);
            [goes(20.0, false, CAR, 1, 0, 0), goes(20.0, true, CAR, 1, 0, 0)]
        }), [[less(0.75), less(0.5)]; 3]);
        // If he can it holds as badly as the player's. All drivers but his go by the snow that lies all over, also where the ground is seen. The police's is told apart
        // if it is known which are.
        {
            let mut drives = careful::tests::Drives::new();
            let own = drives.style(0);
            let told = |left: f32| -> [f32; 3] { std::array::from_fn(|i| own[i] * careful::factors(left)[i]) };
            assert_eq!([goes(20.0, true, CAR, 1, 0, 0), goes(20.0, false, CAR, 1, 0, 0)], [less(0.5); 2]);
            assert_eq!((drives.numbers(), goes(-20.0, false, CAR, 1, 0, 0), drives.numbers()), (told(0.5), less(0.85), told(0.5)));
            POLICE_CAR.store(false, Ordering::Relaxed);
            assert_eq!((goes(20.0, false, CAR, 1, 0, 0), drives.numbers()), (less(0.75), told(0.75)));
            // One on summer tyres drives as on a dry road, and so does one that is far off or in the player's hands.
            summer::tests::named(is_at);
            assert_eq!((goes(20.0, false, CAR, 1, 0, 0), drives.numbers()), (less(0.2), own));
            summer::tests::named(0);
            assert_eq!((goes(20.0, false, CAR, 1, 0, 0), goes(300.0, false, CAR, 1, 0, 0), drives.numbers()), (less(0.75), GROUND, own));
            // Once nothing is slippery any more they have their own numbers again.
            assert_eq!((goes(20.0, false, CAR, 1, 0, 0), drives.numbers()), (less(0.75), told(0.75)));
            LOSS.store(0, Ordering::Release);
            assert_eq!((goes(20.0, false, CAR, 1, 0, 0), drives.numbers()), (GROUND, own));
            LOSS.store(both(loss(1)), Ordering::Release);
            // One of the police's whose driver goes by numbers of a script holds as well as those of others.
            POLICE_CAR.store(true, Ordering::Relaxed);
            drives.has([1.2, 1.0, 1.1]);
            assert_eq!((goes(20.0, false, CAR, 1, 0, 0), drives.numbers()), (less(0.75), [1.2, 1.0, 1.1]));
            POLICE_CAR.store(false, Ordering::Relaxed);
        }
        POLICE_OF.store(0, Ordering::Release);
        // One on summer tyres holds hardly at all, but where the ground is seen as well as any. The player's is none of these, whatever it was before.
        summer::tests::named(is_at);
        summer::tests::slid();
        assert_eq!([goes(20.0, false, CAR, 1, 0, 0), goes(-20.0, false, CAR, 1, 0, 0), goes(20.0, true, CAR, 1, 0, 0)], [less(0.2), less(0.85), less(0.5)]);
        assert_eq!(summer::tests::slid(), 0);
        speeds.set([4.0, 9.0, 0.0]);
        assert_eq!((goes(20.0, false, CAR, 1, 0, 0), summer::tests::slid()), (less(0.2), 1), "it slides to its side");
        speeds.set([0.0; 3]);
        summer::tests::named(0);
        // Farther off than it is known where the snow is gone only the player's loses anything.
        assert_eq!([goes(300.0, false, CAR, 1, 0, 0), goes(300.0, true, CAR, 1, 0, 0)], [GROUND, less(0.5)]);
        // In the air, on something else than the ground, and of what has no tyres.
        assert_eq!([goes(20.0, true, CAR, 0, 0, 0), goes(20.0, true, CAR, 1, 0x9_0000, 0), goes(20.0, true, TRAIN, 1, 0, 0), goes(20.0, true, BOAT, 1, 0, 0)], [GROUND; 4]);
        INDOORS.store(true, Ordering::Relaxed);
        assert_eq!([goes(20.0, true, CAR, 1, 0, 0), goes(20.0, false, CAR, 1, 0, 0)], [GROUND; 2]);
        INDOORS.store(false, Ordering::Relaxed);
        // What the game does not work out anew is not lessened again and again.
        assert_eq!(goes(20.0, true, CAR, 1, 0, 0), less(0.5));
        assert_eq!([0x100, 0x200, 0x300].map(|f| goes(20.0, true, CAR, 1, 0, f)), [less(0.5); 3]);
        // The last one of each is there for the log.
        let had: Vec<Had> = HAD.iter().filter_map(|h| Had::unpacked(h.load(Ordering::Relaxed))).collect();
        assert_eq!(had, [Had { material: 17, ground: GROUND, left: 0.5, by: 0.0, pressed: 0.0 }, Had { material: 17, ground: GROUND, left: 0.85, by: 1.0, pressed: 0.0 }]);
        // Straight ahead a tyre that pulls holds better along its way, and what the game does not work out anew is left as it is.
        let mut pulls = |ahead: f32, spins: f32, flags: u32| {
            speeds.set([0.5, ahead, spins]);
            (goes(20.0, true, CAR, 1, 0, flags), way.get())
        };
        PULLED.iter().flatten().for_each(|n| n.store(0, Ordering::Relaxed));
        assert_eq!([(0.0, 0.0, 0), (30.0, 0.4, 0), (30.0, 0.4, 0x100), (30.0, -0.4, 0), (2.0, 9.0, 0), (30.0, 0.1, 0)].map(|(v, s, f)| pulls(v, s, f)), [(less(0.5), 1.5), (less(0.5), 3.0), (less(0.5), 3.0), (less(0.5), 1.5), (less(0.5), 1.5), (less(0.5), 3.0)]);
        assert_eq!((pulled(), pulled()), ("0+ km/h: 100% of 1, 100+ km/h: 50% of 2".to_owned(), String::new()));
        speeds.set([0.0; 3]);
        // Without tracks all of the snow lies wherever one is, and only the player's vehicle loses anything.
        t.all();
        assert_eq!([goes(-20.0, true, CAR, 1, 0, 0), goes(-20.0, false, CAR, 1, 0, 0)], [less(0.5), GROUND]);
        // None lies, or the option is off.
        t.none();
        assert_eq!(goes(20.0, true, CAR, 1, 0, 0), GROUND);
        t.all();
        LOSS.store(0, Ordering::Release);
        assert_eq!(goes(20.0, true, CAR, 1, 0, 0), GROUND);
        t.none();
        HIS[0].store(0, Ordering::Relaxed);
        HAD.iter().for_each(|h| h.store(0, Ordering::Relaxed));
        BASE.store(was, Ordering::Release);
    }

    /// A wheel of the player's gets a curve of its own on the snow, one for each of his wheels, and the ground's back as the game gives it that. A motorcycle keeps the
    /// ground's curve, and so does a vehicle of others: both only hold less.
    #[test]
    fn the_players_wheels_have_curves_of_their_own() {
        let (_one, _settings) = (alone(), settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner()));
        let was = BASE.swap(inside as *const () as usize - RVA_INSIDE, Ordering::AcqRel);
        ORIG.store(games as *const () as usize, Ordering::Release);
        SET_OF.store(set_of as *const () as usize, Ordering::Release);
        SHAPED.store(true, Ordering::Release);
        let (road, soft) = ([8.0f32, 0.1, 22.0, 0.45, 1.6, 1.35, 1.0, 1.0], [12.0f32, 0.18, 30.0, 0.6, 1.4, 1.25, 1.0, 1.0]);
        let bytes = |v: &[f32]| v.iter().flat_map(|v| v.to_ne_bytes()).collect::<Vec<_>>();
        let [mut first, mut second, mut vehicle, mut set, mut kind, step] = [(); 6].map(|_| Box::new(Bytes([0; 0x1200])));
        let list = [first.at(), second.at()];
        kind.0[..64].copy_from_slice(&bytes(&[road, soft].concat()));
        kind.0[0x58..0x68].copy_from_slice(&bytes(&[0.9; 4]));
        set.put(COUNT, 2i32.to_ne_bytes());
        set.put(LIST, (list.as_ptr() as usize).to_ne_bytes());
        SET.store(set.at(), Ordering::Relaxed);
        vehicle.put(ID, 0x4_0007u32.to_ne_bytes());
        for wheel in [&mut first, &mut second] {
            [(VEHICLE, vehicle.at()), (0xAE0, kind.at()), (0xAE8, kind.at())].iter().for_each(|(at, v)| wheel.put(*at, v.to_ne_bytes()));
            wheel.put(TOUCHES, 1u32.to_ne_bytes());
            wheel.put(AT, 20.0f32.to_ne_bytes());
            wheel.0[0xBB0..0xBB8].copy_from_slice(&bytes(&[0.14, 0.4]));
        }
        LOSS.store(both(loss(1)), Ordering::Release);
        CHOICE.store(both([1.0, 1.0]), Ordering::Relaxed);
        let mut t = Told::default();
        t.all();
        let of = |wheel: &Bytes, at: usize| f32::from_ne_bytes(wheel.0[at..at + 4].try_into().unwrap());
        let curve = |wheel: &Bytes| usize::from_ne_bytes(wheel.0[0xAE8..0xAF0].try_into().unwrap());
        let mut goes = |wheel: &mut Bytes, his: bool, is: u8| {
            HIS[0].store(if his { vehicle.at() } else { 0 }, Ordering::Relaxed);
            vehicle.put(KIND, [is]);
            // As the game does before each step.
            wheel.put(0xAE8, kind.at().to_ne_bytes());
            wheel.0[0xBB0..0xBB8].copy_from_slice(&bytes(&[0.14, 0.4]));
            // SAFETY: as the game calls it: a wheel that is whole, of a vehicle that is there.
            unsafe { my_ground(wheel.at(), step.at(), 0) };
            CALLED.lock().unwrap().clear();
            [of(wheel, HOLDS), of(wheel, HOLDS + 4), of(wheel, 0xBB0)].map(rounded)
        };
        let loose = goes(&mut first, true, CAR);
        assert!((loose[0] - 0.5 * 1.05).abs() < 0.001 && loose[1] > loose[0] && loose[2] > 0.2, "{loose:?}");
        assert_eq!(goes(&mut second, true, CAR), loose);
        let own = [&first, &second].map(|w| curve(w));
        assert!(own[0] != own[1] && !own.contains(&kind.at()) && own.iter().all(|c| c % 32 == 0));
        // SAFETY: a curve of ours.
        let is = unsafe { *(own[0] as *const [f32; 8]) };
        assert!(is[1] > 0.17 && is[3] > 0.58 && [0, 2, 4, 5, 6, 7].iter().all(|&i| is[i] == road[i]), "{is:?}");
        // One that is off the ground says nothing of the snow below the others.
        first.put(TOUCHES, 0u32.to_ne_bytes());
        PRESSED[0][0].store(0, Ordering::Relaxed);
        goes(&mut first, true, CAR);
        assert_eq!(f32::from_bits(PRESSED[0][0].load(Ordering::Relaxed)), 1.0);
        first.put(TOUCHES, 1u32.to_ne_bytes());
        // Others, and two wheels.
        assert_eq!(goes(&mut first, false, CAR), [0.96 , 0.8, 0.14]);
        assert_eq!((goes(&mut first, true, MOTORCYCLE), curve(&first)), ([0.96 * 0.65, 0.8 * 0.65, 0.14].map(rounded), kind.at()));
        // A tyre of no known kind only holds less.
        first.put(0xAE0, 0usize.to_ne_bytes());
        assert_eq!(goes(&mut first, true, CAR), [0.96 * 0.5, 0.8 * 0.5, 0.14].map(rounded));
        t.none();
        SHAPED.store(false, Ordering::Release);
        LOSS.store(0, Ordering::Release);
        HIS[0].store(0, Ordering::Relaxed);
        HAD.iter().for_each(|h| h.store(0, Ordering::Relaxed));
        BASE.store(was, Ordering::Release);
    }

    /// With every choice, however loose or pressed the snow is and however much of it is gone, a tyre of the player's has only numbers, whatever the game's own are: such as tyres have, with some
    /// of them 0 or far too large. And it holds no better as it does at its best than the ground alone would let it.
    #[test]
    fn with_every_choice_a_tyre_has_only_numbers() {
        let _one = alone();
        let [mut wheel, mut kind, mut models, mut step] = [(); 4].map(|_| Box::new(Bytes([0; 0x1200])));
        let mut n = 0x9E37_79B9u32;
        let mut dice = || {
            n ^= n << 13;
            n ^= n >> 17;
            n ^= n << 5;
            n
        };
        let usual = [8.0f32, 0.1, 22.0, 0.45, 1.6, 1.35, 1.0, 1.0, 12.0, 0.18, 30.0, 0.6, 1.4, 1.25, 1.0, 1.0];
        let numbers = |bytes: &Bytes, at: usize, many: usize| -> Vec<f32> { (0..many).map(|i| f32::from_ne_bytes(bytes.0[at + i * 4..at + i * 4 + 4].try_into().unwrap())).collect() };
        let mut put = 0;
        for round in 0..600u32 {
            let mut one = |v: f32| match dice() % if round % 3 == 0 { u32::MAX } else { 12 } {
                0 => 0.0,
                1 => -v,
                2 => 1.0e6,
                3 => 1.0e-20,
                _ => v * (0.5 + (dice() % 1000) as f32 / 1000.0),
            };
            usual.iter().enumerate().for_each(|(i, v)| kind.put(i * 4, one(*v).to_ne_bytes()));
            (0..4).for_each(|i| kind.put(0x58 + i * 4, one(0.9).to_ne_bytes()));
            [1.7, 1.4, 1.5, 1.3].iter().enumerate().for_each(|(i, v)| models.put(0x24 + i * 4, one(*v).to_ne_bytes()));
            step.put(0x10, (one(0.3) * if round % 2 == 0 { 1.0 } else { 0.0 }).to_ne_bytes());
            let sand: [[f32; 4]; 2] = std::array::from_fn(|_| std::array::from_fn(|_| one(0.05)));
            let ground: Vec<f32> = [0.96, 0.8].iter().map(|v| one(*v)).collect();
            let up: Vec<f32> = (0..4).map(|_| one(0.03)).collect();
            tyre::sand_is(sand);
            let soft = round / 2 % 2 == 1;
            for (choice, snow, sharp) in (0..LEFT.len()).flat_map(|c| (0..27usize).flat_map(move |i| [false, true].map(|sharp| (c, i, sharp)))) {
                let [by, pressed, much] = [1, 3, 9].map(|of| [0.0f32, 0.4, 1.0][snow / of % 3]);
                wheel.put(0xAE0, kind.at().to_ne_bytes());
                wheel.put(0xAE8, (kind.at() + if soft { 32 } else { 0 }).to_ne_bytes());
                wheel.put(0x1178, if round % 5 == 0 { models.at() } else { 0 }.to_ne_bytes());
                ground.iter().enumerate().for_each(|(i, v)| wheel.put(HOLDS + i * 4, v.to_ne_bytes()));
                up.iter().enumerate().for_each(|(i, v)| wheel.put(0xB10 + i * 4, v.to_ne_bytes()));
                [0.14f32, 0.4].iter().enumerate().for_each(|(i, v)| wheel.put(0xBB0 + i * 4, v.to_ne_bytes()));
                // SAFETY: a wheel that is whole, and what is known of its step.
                let left = unsafe { tyre::put(wheel.at(), step.at(), [1, 5], Snow { by, pressed, left: LEFT[choice], smooth: SMOOTH[choice], much, sharp }) };
                let Some(left) = left else { panic!("{round}: all of these are numbers") };
                let curve = usize::from_ne_bytes(wheel.0[0xAE8..0xAF0].try_into().unwrap());
                // SAFETY: a curve of ours.
                let curve = unsafe { *(curve as *const [f32; 8]) };
                let (holds, about) = (numbers(&wheel, HOLDS, 2), [numbers(&wheel, 0xB10, 4), numbers(&wheel, 0xBB0, 2)].concat());
                assert!((0.0..=1.0).contains(&left) && holds.iter().chain(&about).chain(&curve).all(|v| v.is_finite()), "{round} {choice} {snow} {sharp}: {left} {holds:?} {about:?} {curve:?}");
                assert!(holds[0] >= LEAST && holds[1] >= LEAST && holds[0] <= ground[0].max(LEAST) * 1.0001, "{round} {choice} {snow} {sharp}: {holds:?} of {ground:?}");
                put += 1;
            }
        }
        assert_eq!(put, 600 * 3 * 27 * 2);
        tyre::sand_is([[0.0; 4]; 2]);
    }

    /// The snow counts as loose as below the wheel where it is loosest, and goes over from the one to the other within a quarter of a second.
    #[test]
    fn a_vehicle_is_on_loose_snow_as_long_as_one_wheel_is() {
        let _one = alone();
        COUNTS[1].store(0, Ordering::Relaxed);
        PRESSED[1].iter().for_each(|p| p.store(0, Ordering::Relaxed));
        let now = Cell::new(5000u64);
        let step = |is: [f32; 4]| {
            now.set(now.get() + 10);
            rounded(is.iter().enumerate().map(|(i, is)| pressed_below(1, i, 4, *is, now.get())).last().unwrap())
        };
        // The wheels behind are in the tracks of those in front.
        assert!((0..100).all(|i| step([0.0, 0.0, (i % 3) as f32 / 2.0, 1.0]) == 0.0));
        let all: Vec<f32> = (0..30).map(|_| step([1.0; 4])).collect();
        assert!(all[1] < 0.05 && all.is_sorted() && all[23] < 1.0 && all[26] == 1.0, "{all:?}");
        assert!(step([1.0, 0.2, 1.0, 1.0]) > 0.95 && (0..30).map(|_| step([1.0, 0.2, 1.0, 1.0])).last() == Some(0.2));
    }

    /// One side of the player's car goes where the ground is seen, the other in the snow: all its tyres hold alike, so that it goes straight.
    #[test]
    fn all_tyres_of_his_car_hold_alike() {
        let _one = alone();
        let was = BASE.swap(inside as *const () as usize - RVA_INSIDE, Ordering::AcqRel);
        ORIG.store(games as *const () as usize, Ordering::Release);
        SET_OF.store(set_of as *const () as usize, Ordering::Release);
        SHAPED.store(false, Ordering::Release);
        KEPT.store(false, Ordering::Relaxed);
        let mut wheels: [Box<Bytes>; 4] = std::array::from_fn(|_| Box::new(Bytes([0; 0x1200])));
        let [mut vehicle, mut set] = [(); 2].map(|_| Box::new(Bytes([0; 0x1200])));
        let list = wheels.each_ref().map(|w| w.at());
        SET.store(set.at(), Ordering::Relaxed);
        set.put(COUNT, 4i32.to_ne_bytes());
        set.put(LIST, (list.as_ptr() as usize).to_ne_bytes());
        vehicle.put(ID, 0x4_0007u32.to_ne_bytes());
        vehicle.put(KIND, [CAR]);
        HIS[0].store(vehicle.at(), Ordering::Relaxed);
        LOSS.store(both(loss(1)), Ordering::Release);
        let mut t = Told::default();
        told(&mut t, 1000, [0.0, 0.0], |x, _| (1.0 - x).clamp(0.0, 1.0));
        // A step of the game's: each wheel at its x, on the ground or off it. What is left of how well each holds.
        let mut step = |at: [f32; 4], on: [bool; 4]| {
            std::array::from_fn::<f32, 4, _>(|i| {
                let wheel = &mut wheels[i];
                wheel.put(VEHICLE, vehicle.at().to_ne_bytes());
                wheel.put(TOUCHES, u32::from(on[i]).to_ne_bytes());
                [at[i], 0.0, 5.0].iter().enumerate().for_each(|(i, v)| wheel.put(AT + i * 4, v.to_ne_bytes()));
                // SAFETY: as the game calls it: a wheel that is whole, of a vehicle that is there.
                unsafe { my_ground(wheel.0.as_mut_ptr() as usize, 0x11, 0x22) };
                rounded(f32::from_ne_bytes(wheel.0[HOLDS..HOLDS + 4].try_into().unwrap()) / GROUND[0])
            })
        };
        let (sides, all) = ([-20.0, 20.0, -20.0, 20.0], [true; 4]);
        // From the first step on each has something, and from the second on all have the same: the mean.
        let first = step(sides, all);
        assert!(first[0] == 0.85 && first.iter().all(|v| (0.5..=0.85).contains(v)), "{first:?}");
        assert_eq!([step(sides, all), step(sides, all)], [[0.675; 4]; 2]);
        assert_eq!([step([20.0; 4], all), step([20.0; 4], all)][1], [0.5; 4]);
        // One in the air does not count, and has what the game gave it.
        step(sides, [true, true, true, false]);
        assert_eq!(step(sides, [true, true, true, false]), [0.7333, 0.7333, 0.7333, 1.0]);
        // Ground without snow counts as seen, as long as one wheel is in the snow; and another vehicle begins anew.
        SEEN[1].iter().for_each(|s| s.store(OFF, Ordering::Relaxed));
        let seen = |by: f32| by.to_bits();
        assert_eq!([(0, NO_SNOW), (1, seen(0.0)), (2, OFF), (3, seen(0.5)), (1, NO_SNOW), (3, NO_SNOW)].map(|(n, is)| alike(1, n, 4, is)), [None, Some(0.5), Some(0.5), Some(0.5), Some(2.5 / 3.0), None]);
        SEEN[1][3].store(seen(0.5), Ordering::Relaxed);
        Grip::default().look(1, false, [0, 0x7300_0000]);
        assert!(SEEN[1].iter().all(|s| s.load(Ordering::Relaxed) == OFF));
        t.none();
        CALLED.lock().unwrap().clear();
        LOSS.store(0, Ordering::Release);
        HIS.iter().for_each(|h| h.store(0, Ordering::Relaxed));
        HAD.iter().for_each(|h| h.store(0, Ordering::Relaxed));
        SEEN.iter().flatten().for_each(|s| s.store(OFF, Ordering::Relaxed));
        BASE.store(was, Ordering::Release);
    }

    /// The hook goes in only where the program is the known one, whoever has a jump at its start.
    #[test]
    fn it_knows_the_function() {
        const AT: usize = 0x7100_0000_0000;
        assert!(!known(AT, &CODE), "nothing is there");
        for first in [0x56u8, 0xE9, 0xCC] {
            for (at, from, many, _) in CODE {
                (0..from + many).for_each(|i| there(AT + at + i, 0x90u8));
            }
            there(AT + RVA_GROUND, first);
            assert!(!known(AT, &CODE), "other code");
        }
    }

    /// The snow takes its part bit by bit once it is seen, as much as is chosen, and nothing from when it is gone.
    #[test]
    fn it_gets_slippery_bit_by_bit() {
        let (_one, _settings) = (alone(), settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner()));
        settings::reset();
        let (mut g, now) = (Grip::default(), Cell::new(50_000u64));
        let mut looks = |ms: u64, shown: bool| {
            (0..ms / 10).for_each(|_| {
                now.set(now.get() + 10);
                g.look(now.get(), shown, [0x7000_0000, 0x7100_0000]);
            });
            each(LOSS.load(Ordering::Acquire)).map(|v| (v * 1000.0).round() / 1000.0)
        };
        assert_eq!(looks(10_000, false), [0.0; 2]);
        assert_eq!(HIS.each_ref().map(|h| h.load(Ordering::Relaxed)), [0x7000_0000, 0x7100_0000]);
        assert_eq!([looks(1500, true), looks(1500, true), looks(60_000, true)], [[0.125, 0.025], [0.25, 0.05], [0.25, 0.05]]);
        let mut chosen = |v: u8| {
            settings::choose(SNOW_GRIP, v);
            looks(10, true)
        };
        assert_eq!([0, 1, 2, 3].map(&mut chosen), [[0.0; 2], [0.25, 0.05], [0.5, 0.15], [0.6, 0.25]]);
        assert_eq!(looks(10, false), [0.0; 2]);
        assert!(looks(100, true)[0] < 0.05, "it begins anew after that");
        settings::reset();
        LOSS.store(0, Ordering::Release);
        HIS.iter().for_each(|h| h.store(0, Ordering::Relaxed));
    }

    /// What is logged has the game's own numbers, and names for what is known.
    #[test]
    fn the_games_numbers_are_told() {
        let _one = alone();
        const AT: usize = 0x7200_0000_0000;
        let (table, first, list) = (AT + 0x1000_0000, AT + 0x1100_0000, AT + 0x1200_0000);
        assert_eq!((classes(AT), class(AT, 0)), (None, None), "nothing is there");
        there(AT + RVA_MATERIALS, table);
        there(table + 0x10, 0xFFFFu64);
        there(table + 0x18, [3u32, 0x90]);
        there(table + 0x20, first);
        there(table + CLASS_MANY, 2u32);
        there(table + CLASS_LIST, list);
        for (n, (kind, class)) in [(3u32, 0u32), (14, 1), (25, 1)].into_iter().enumerate() {
            there(first + n * 0x90 + MATERIAL_KIND, kind);
            there(first + n * 0x90 + MATERIAL_CLASS, class);
        }
        for (n, (name, by)) in [(0x33CC_3801u32, 1.0f32), (0x1234_5678, 0.5)].into_iter().enumerate() {
            let at = list + n * CLASS_SIZE;
            there(at, name);
            [(CLASS_HOLDS[0], [1.0, 0.9]), (CLASS_HOLDS[1], [0.8, 0.7]), (CLASS_WET, [0.3, 0.2])].iter().for_each(|(of, v)| there(at + of, v.map(|v| v * by)));
            CLASS_HOLDS_UP.iter().zip([0.0, 0.1]).for_each(|(of, v)| there(at + of, [v * by; 4]));
        }
        let up = |v: &str| format!("holds up [0.000, 0.000, 0.000, 0.000] to [{v}, {v}, {v}, {v}]");
        let all = [
            format!("OnRoadHighGrip 1.00/0.90 to 0.80/0.70, wet -0.30/0.20, {}", up("0.100")),
            format!("12345678 0.50/0.45 to 0.40/0.35, wet -0.15/0.10, {}", up("0.050")),
            "its own pressed snow: 12345678".to_owned(),
        ];
        assert_eq!(classes(AT).unwrap(), all.join("; "));
        // Loose sand is asked for by its name.
        assert_eq!(sand(AT), None);
        there(list + CLASS_SIZE, SAND);
        assert_eq!(sand(AT), Some([[0.0; 4], [0.05; 4]]));
        there(list + CLASS_SIZE, 0x1234_5678u32);
        HAD.iter().for_each(|h| h.store(0, Ordering::Relaxed));
        assert_eq!(had(AT), "");
        // The last one counts, apart by whether the ground is seen; a material that is not there has no class.
        for (material, left, by) in [(0u64, 0.4, 0.1), (0, 0.5, 0.0), (0, 0.85, 1.0), (9, 0.5, 0.0)] {
            let h = Had { material, ground: [0.95, 0.82], left, by, pressed: by };
            assert_eq!(Had::unpacked(h.packed()), Some(h));
            HAD[h.place()].store(h.packed(), Ordering::Relaxed);
        }
        let all = [
            "material 0 (OnRoadHighGrip) 0.950/0.820 times 0.500 with 0% of the ground seen and the rest 0% pressed",
            "material 0 (OnRoadHighGrip) 0.950/0.820 times 0.850 with 100% of the ground seen and the rest 100% pressed",
            "material 9 (of no known class) 0.950/0.820 times 0.500 with 0% of the ground seen and the rest 0% pressed",
        ];
        assert_eq!((had(AT), had(AT)), (all.join("; "), String::new()), "each is told once");
        // At first some seconds after the first wheel, then once a minute, and not while there is none.
        let mut g = Grip { were: MANY.each_ref().map(|m| m.load(Ordering::Relaxed)), ..Grip::default() };
        let mut says = |now: u64, his: u64| {
            MANY[0].fetch_add(his, Ordering::Relaxed);
            let was = g.were;
            g.says(AT, now);
            g.were != was
        };
        let looks = [(1000, 0), (2000, 1), (11_000, 1), (12_000, 1), (13_000, 1), (71_000, 1), (72_000, 0), (200_000, 0), (200_010, 1)];
        assert_eq!(looks.map(|(now, his)| says(now, his)), [false, false, false, true, false, false, true, false, true]);
        assert!(g.listed);
    }
}
