//! Footprints: where people and animals near the camera set their feet down, and where
//! they lie. The snow is pressed down there, not gone. A foot is its bone in the skeleton, all read from the game's memory and never written.

use std::collections::HashMap;

use super::super::{rd, rd_all};
use super::bodies::{self, Body, JOINTS};
use super::hands::{self, Touch};
use super::soles::{RIGHT, SOLE, long, paw_of, shoe};
use super::{HALF_THIN, LAIN, Line, Whose, high, stay};

pub(super) const RVA_ROWS: usize = 0xABB_EEC8; // how many people the slots are for
const RVA_DEAD: usize = 0x7C3_31D8; // a byte for each: 5 and 6 dead
pub(super) const RVA_SLOTS_PER: usize = 0xABB_EECC; // as for vehicles (see the wheels), of people
pub(super) const RVA_SLOTS: usize = 0xABB_EED8;
pub(super) const RVA_POOLS: usize = 0xABB_EEE8;
const RVA_KINDS: usize = 0xABB_F3B0; // a table for each kind of entity
const KIND_SIZE: usize = 0x238;
pub(super) const PERSON: u8 = 3;
/// The slots of a person's body and of its state.
pub(super) const SLOT_BODY: usize = 0x14;
pub(super) const SLOT_STATE: usize = 0x47;
/// The slot only animals have, and that of the falling body, with its state (6: falls).
const SLOT_ANIMAL: usize = 0x5;
const SLOT_FALL: usize = 0x38;
const FALLS: u32 = 6;
/// The state's flag of one in a vehicle.
pub(super) const IN_VEHICLE: u32 = 0x20;
/// `skel_l_foot`, `skel_r_foot`, `skel_l_hand` and `skel_r_hand` (an animal's front feet),
/// `skel_pelvis` and `skel_neck0`.
const BONES: [u32; 6] = [0x3EC3_BB37, 0xAFCE_3373, 0xA49B_BD43, 0xB35A_BA83, 0x8133_DE19, 0x216B_0232];
/// `skel_l_toe0` and `skel_r_toe0`: a foot points from its own bone to these.
const TOES: [u32; 2] = [0x7E92_B994, 0xC5AE_0503];
/// Of who falls, too: `skel_head`, and the left and the right one of `skel_l_upperarm`, `skel_l_forearm`, `skel_l_thigh`
/// and `skel_l_calf`. Each begins at its joint; with BONES before and TOES after them they are his [`JOINTS`].
const LIMBS: [u32; 9] = [0x34C5_3E77, 0x3363_E579, 0x0295_D8F8, 0x052E_A8FA, 0xB409_B89D, 0x3314_F242, 0x364E_7F26, 0xAF6F_89C0, 0xD1BD_2D01];
/// `skel_l_finger00` to `skel_l_finger43` and the same of the right hand: the thumb and the four fingers, each from the wrist on.
const FINGERS: [[u32; hands::BONES - 1]; 2] = [
    [
        0xDCDE_B1D9, 0xCB05_8E27, 0x369B_6551, 0x2778_C70C, 0x089A_8C20, 0x19E2_2EAB, 0x0528_0537, 0x3684_E7F0, 0x9869_AA6C, 0x8EA4_96E2, 0x9643_261B, 0x8A01_0D97, 0x9807_2D43, 0x8663_89FC, 0x4A58_11E6,
        0x6882_4E3A, 0x3AB7_7135, 0x297A_4EBB, 0xD69A_28FC, 0xC454_0470,
    ],
    [
        0xD70D_3104, 0xF3D5_6A94, 0xE197_4618, 0x1065_23B3, 0x74A5_E8AF, 0x664F_4C02, 0x4850_9005, 0x3F3E_7DE1, 0x2010_3C31, 0xF60D_682C, 0xC863_8CD9, 0xD992_2F36, 0xB5A0_6CFF, 0xBFA6_810B, 0xD21B_25F4,
        0xFC3C_7A36, 0xD2B3_2788, 0xBD22_FC68, 0x8B55_18CD, 0x998A_3537,
    ],
];
/// How long the game's last frame was by its own time (s). Where no frame is counted for so long (ms), or that says
/// nothing, its time goes as ever.
const RVA_STEP: usize = 0xABB_EF4C;
const UNCOUNTED: u64 = 300;
const LEAST_GOES: f64 = 0.02 / 1000.0;
/// While the player is dead all goes slower for a while. If the frames then say no less than the first of these (of
/// how fast it goes as ever) it is taken for the second.
const DEAD_GOES: [f64; 2] = [0.6, 0.15];
/// People this near the camera leave prints (m), looked for this often, and their feet
/// looked at this often (ms).
const NEAR: f32 = 40.0;
const LOOK_FOR: u64 = 300;
const LOOK: u64 = 40;
/// A print from behind the ankle to before it (m).
pub(super) const PRINT: [f32; 2] = [-0.03, 0.11];
/// A paw's is about a place so far before its bone, and its line goes so far to each side of that (m).
const PAW_AT: [f32; 2] = [0.015, 0.02];
/// A shoe reaches this part of its length behind the ankle. It is a large one if it is farther than this (m) from
/// there to the toes, and if that is not known, as the feet then point so far outwards (rad).
const HEEL: f32 = 0.217;
const TO_TOES: f32 = 0.147;
const OUTWARDS: f32 = 0.12;
/// Half its width (m): a little less than any wheel's, as what is narrower keeps a steep edge.
pub(super) const PRINT_HALF: f32 = HALF_THIN - 0.001;
/// An animal's hips are this high (m) at least to leave anything, and from the second on all its feet do; smaller
/// ones leave prints of their hind feet only, as these go where the front ones were.
const HIPS: [f32; 2] = [0.1, 0.4];
/// Who fell is still down after that, while he lies, sits or gets up: until his hips are so high over his lower foot
/// and his neck over his hips (m), an animal's hips by the last of these (of how high they are as it stands), or for so
/// long (ms).
const UPRIGHT: [f32; 3] = [0.6, 0.3, 0.7];
const DOWN: u64 = 15_000;
/// What was seen of those who fell is logged no more often than this (ms), but always of the player.
const SAID: u64 = 5000;
/// An animal lies when these are no more apart in height (m), and one who lay down moved on when he came so far.
const FLAT: f32 = 0.35;
const DRAGGED: f32 = 0.15;
const STEP: f32 = 0.3;
const STEP_ANIMAL: f32 = 0.28;
/// Who lies there by himself, without having fallen, leaves his print once his hips, his neck and his feet
/// kept within so many m of a place for so long (ms); and not for so long (ms) after his hands or his legs
/// held him up with his trunk as level: at the lowest of a push-up he looks as if he lay. He is looked at
/// for it this often (ms).
const SWAYS: f32 = 0.05;
const SETTLES: u64 = 400;
const HELD: u64 = 3000;
const LOOK_LYING: u64 = 100;
/// His hands hold him up if both are so far under his trunk (m). A foot or a hand no more than this under
/// his hips or his neck, nor half as much over them, lies where they do. And he looks up if his left foot
/// and hand are so far to that side of the right ones (m).
const PROPS: f32 = 0.15;
const AS_LOW: f32 = 0.2;
const LEFT_OF: f32 = 0.1;
/// Half as wide are his back, a bench and a leg (m). On a bench the line of his back begins and ends so far
/// from his hips and his neck (m), as it goes on for half its width; and so far on from his neck is his head.
const BACK: f32 = 0.2;
const BENCH: f32 = 0.15;
const LEG: f32 = 0.09;
const HIPS_AT: f32 = 0.07;
const BACK_TO: f32 = 0.19;
const HEAD: f32 = 0.18;
/// Of people far too plain to have feet of their own, prints this far apart along their
/// way and to its sides (m), unless they go faster than this (m/s): then they ride.
const STRIDE: f32 = 0.7;
const ASIDE: f32 = 0.1;
/// The same of animals.
const STRIDE_ANIMAL: f32 = 0.2;
const ASIDE_ANIMAL: f32 = 0.06;
const WALKS: f32 = 5.0;

/// Where many walk, the snow takes longer to cover the ground: feet set down in squares of
/// this size (m) count half as much after this time (ms), and from this many on.
const SQUARE: f32 = 0.5;
const HALVES: f32 = 120_000.0;
const MANY: f32 = 3.0;
/// Each more makes a print stay this much longer (times the usual), up to so many times.
const MORE: f32 = 0.25;
const MOST: f32 = 6.0;

/// The ground is this far under an ankle, a body that lies, and the middle of one that stands (m).
const ANKLE: f32 = 0.08;
const LIES: f32 = 0.1;
const MIDDLE: f32 = 1.0;

struct Foot {
    at: [f32; 3],
    /// Its last print.
    print: Option<[f32; 2]>,
}

struct Person {
    /// Those that ride have one; a passer-by may have none.
    state: Option<usize>,
    skeleton: Option<usize>,
    /// Its bones, as in BONES; the last two may be missing. And a person's TOES.
    bones: [Option<usize>; 6],
    toes: [Option<usize>; 2],
    animal: bool,
    /// An animal's hips over its feet (m).
    hips: f32,
    fall: Option<usize>,
    /// Since when it is down, until when it fell, and the state it had then.
    down: Option<(u64, u64, u32)>,
    n: usize,
    /// The rest of its joints ([`LIMBS`]), once they were looked for, and what is known of it as it falls.
    more: Option<[Option<usize>; LIMBS.len()]>,
    body: Body,
    /// What it left on a vehicle, and its hands there; and all of their bones ([`FINGERS`]), once one held on to it.
    touch: Touch,
    fingers: Option<Box<[[Option<usize>; hands::BONES]; 2]>>,
    /// The same of one who lay down by himself.
    rest: Rest,
    /// The way since its last print, for one without feet of its own, and the side.
    way: f32,
    left: bool,
    /// Whether a person's feet are long ones, once they were seen.
    large: Option<bool>,
    feet: [Foot; 4],
    place: [f32; 3],
    when: u64,
    there: bool,
}

#[derive(Default)]
pub(super) struct Feet {
    people: HashMap<usize, Person>,
    next_look_for: u64,
    next_look: u64,
    /// How many bodies left a mark.
    pub(super) bodies: u32,
    /// Where feet stood at the last look.
    pub(super) stood: Vec<[f32; 3]>,
    /// What else of people came down on vehicles in it.
    pub(super) touched: Vec<Line>,
    /// How often feet were set down in a square lately, and when last.
    worn: HashMap<[i32; 2], (f32, u64)>,
    time: Time,
    /// When what was seen of one who fell is logged next.
    next_said: u64,
}

/// The time bodies fall by (s): the game's own, which goes several times as slowly as the player dies.
#[derive(Default)]
struct Time {
    is: f64,
    /// When it was looked at last (ms), which frame that was, and for how long there was none.
    at: u64,
    frame: usize,
    none: u64,
}

impl Time {
    /// What it is `now` (ms), at this frame. `dead`: the player is.
    fn look(&mut self, base: usize, now: u64, frame: usize, dead: bool) -> f64 {
        let step = rd::<f32>(base + RVA_STEP).filter(|s| (0.0..0.25).contains(s)).map_or(0.0, f64::from);
        let made = frame.wrapping_sub(std::mem::replace(&mut self.frame, frame)).min(1000) as f64 * step;
        let passed = now.saturating_sub(std::mem::replace(&mut self.at, now)).min(1000);
        // A step far too short for any slow motion says nothing either.
        self.none = if made > passed as f64 * LEAST_GOES { 0 } else { self.none + passed };
        let passed = passed as f64 / 1000.0;
        // Never faster than ever: rather too slow, as whom nothing carries only seems to fall faster then.
        let goes = if self.none > UNCOUNTED { passed } else { made.min(passed) };
        self.is += if dead && goes > passed * DEAD_GOES[0] { passed * DEAD_GOES[1] } else { goes };
        self.is
    }
}

/// A place kept as metres and, in the last number's halves, squares of 32 m.
pub(super) fn place(v: [f32; 4]) -> [f32; 3] {
    let far = v[3].to_bits();
    [v[0] + f32::from(far as u16 as i16) * 32.0, v[1] + f32::from((far >> 16) as u16 as i16) * 32.0, v[2]]
}

fn ptr(at: usize) -> Option<usize> {
    rd::<usize>(at).filter(|&p| p > 0x10000)
}

/// One of a pool's things.
fn thing(pools: usize, slot: usize, i: u16) -> Option<usize> {
    one_of(rd::<[usize; 2]>(pools + slot * 0x10)?, i)
}

/// The same of a pool whose first thing and their size are known.
pub(super) fn one_of([first, size]: [usize; 2], i: u16) -> Option<usize> {
    (i != 0xFFFF && first != 0 && (1..1 << 20).contains(&size)).then(|| first + usize::from(i) * size)
}

fn skeleton_of(base: usize, entity: usize, n: usize) -> Option<usize> {
    let kind = base + RVA_KINDS + usize::from(PERSON) * KIND_SIZE;
    let (per, slot) = (rd::<u32>(kind + 0x14)? as usize, usize::from(rd::<u8>(kind + 0x61)?));
    let found = || {
        let i = rd::<u16>(ptr(kind + 0x20)? + (n * per + slot) * 2)?;
        // Without that part, one kept in the entity itself, if it says so.
        let own = || (rd::<u8>(entity + 0xB0)? & 0x10 != 0).then(|| ptr(entity + 0x38))?;
        let body = thing(ptr(kind + 0x30)?, slot, i).and_then(|t| ptr(t + 0x18)).or_else(own)?;
        let Some(more) = ptr(body + 0x170) else { return ptr(body + 0x1A0) };
        let of = |at: usize| ptr(ptr(at + 0x100)? + 0x1A0);
        of(more).or_else(|| of(ptr(more + 0x468).or_else(|| ptr(more + 0x4A0))?))
    };
    found().or_else(|| ptr(ptr(entity + 0xF0)? + 0x10))
}

/// Where a bone of this name is among a skeleton's.
fn bone(skeleton: usize, name: u32) -> Option<usize> {
    let parts = rd::<u32>(skeleton + 0x14).filter(|c| (1..=16).contains(c))? as usize;
    let mut before = 0;
    for part in 0..parts {
        let data = ptr(skeleton + 0x18 + part * 8)?;
        let [size, count] = rd::<[u32; 2]>(data + 0x18)?;
        if count != 0 && size.is_power_of_two() && size <= 4096 {
            let table = ptr(data + 0x20)?;
            for i in 0..size {
                let [key, bone] = rd::<[u32; 2]>(table + ((name.wrapping_add(i)) & (size - 1)) as usize * 8)?;
                if key == name {
                    return Some(before + bone as usize).filter(|&b| b < 1024);
                }
                if key == u32::MAX {
                    break;
                }
            }
        }
        before += usize::from(rd::<u16>(data + 0x6C)?);
    }
    None
}

/// Where these bones are in the world, and whether it is the bone itself: one not kept has
/// the nearest before it that is. None for one there is not.
fn bones_at(skeleton: usize, bones: &[Option<usize>]) -> Option<Vec<Option<([f32; 3], bool)>>> {
    // Its places at +0 and its numbers at +0x1D4, in one read.
    let head = rd::<[u32; 0x77]>(skeleton)?;
    let [all, frame] = [0, 2].map(|i| head[i] as usize | (head[i + 1] as usize) << 32);
    let [count, n] = [head[0x75], head[0x76]].map(|v| v as usize);
    if !(1..=2048).contains(&n) || !(1..=2048).contains(&count) {
        return None;
    }
    let m = rd::<[[f32; 4]; 4]>(frame)?;
    let from = place(m[3]);
    let index = |i: usize| usize::try_from(rd::<i16>(all + n * 0x60 + 0x30 + i * 2)?).ok();
    let one = |b: usize| {
        let (i, own) = match index(b) {
            Some(i) => (i, true),
            None => (index(index(count + b).filter(|&b| b < count)?)?, false),
        };
        let p = rd::<[f32; 3]>(all + (n + i) * 0x30 + 0x40)?;
        let at: [f32; 3] = std::array::from_fn(|k| from[k] + p[0] * m[0][k] + p[1] * m[1][k] + p[2] * m[2][k]);
        at.iter().all(|v| v.is_finite()).then_some((at, own))
    };
    Some(bones.iter().map(|b| b.and_then(one)).collect())
}

/// An animal on the ground, as lines, if it lies: its trunk, then its legs.
fn lying(bones: &[Option<[f32; 3]>], hips: f32, now: u64, whose: Whose) -> Option<Vec<Line>> {
    let (hip, neck) = ((*bones.get(4)?)?, (*bones.get(5)?)?);
    let level = |a: [f32; 3], b: [f32; 3]| (a[2] - b[2]).abs() < FLAT;
    let feet: Vec<[f32; 3]> = bones[..2].iter().flatten().copied().collect();
    if !level(hip, neck) || !feet.iter().any(|&f| level(hip, f)) {
        return None;
    }
    let flat = |p: [f32; 3]| [p[0], p[1]];
    let to = |a: [f32; 3], b: [f32; 3], half: f32| Line { a: flat(a), b: flat(b), at: now, half, z: [high(a[2] - LIES), high(b[2] - LIES)], whose, pressed: true, pass: 0, tread: [0; 2] };
    let mut out = vec![to(hip, neck, (hips * 0.3).clamp(HALF_THIN, 0.2))];
    if hips < HIPS[1] {
        return Some(out);
    }
    out.extend(feet.iter().filter(|&&f| level(hip, f)).map(|&f| to(hip, f, 0.09)));
    out.extend(bones[2..4].iter().flatten().filter(|&&h| level(neck, h)).map(|&h| to(neck, h, HALF_THIN)));
    Some(out)
}

/// Where one is whose trunk is level: on nothing but his hands or his legs, on something only his trunk
/// lies on, or on what carries all of him.
#[derive(Clone, Copy, Debug, PartialEq)]
enum On {
    Limbs,
    Bench,
    Ground,
}

/// Which of these, by where BONES are; none if his trunk is not level.
///
/// At push-ups, in a plank and as he crawls both his hands are far under him. Else he lies if his feet are
/// where his trunk is. With a foot farther down only his trunk may lie on something, as at a bench press,
/// and then he looks up: who stands, kneels or sits bent over, or gets over a wall, looks down.
fn lies_on([left, right, by_left, by_right, hip, neck]: [[f32; 3]; 6]) -> Option<On> {
    let along = [neck[0] - hip[0], neck[1] - hip[1]];
    let long = along[0].hypot(along[1]);
    // Bones that are nowhere yet are all in one place.
    if (hip[2] - neck[2]).abs() > FLAT || long < 0.3 {
        return None;
    }
    let side = [0, 1].map(|i| left[i] - right[i] + by_left[i] - by_right[i]);
    let looks_up = side[0] * along[1] - side[1] * along[0] > LEFT_OF * long;
    let hangs = [left, right].iter().any(|f| hip[2] - f[2] > AS_LOW);
    let held = [by_left, by_right].iter().all(|h| hip[2].min(neck[2]) - h[2] > PROPS);
    Some(if held || hangs && !looks_up { On::Limbs } else if hangs { On::Bench } else { On::Ground })
}

/// The print of one who lies there by himself, as lines. On a bench it is as wide as that, his back being
/// wider but no snow beside it, and none under his arms: his back with his hips, and his head. Else it is all
/// of him that lies as low as his trunk.
fn at_rest([left, right, by_left, by_right, hip, neck]: [[f32; 3]; 6], bench: bool, now: u64, whose: Whose) -> Vec<Line> {
    let to = |a: [f32; 3], b: [f32; 3], half: f32| Line { a: [a[0], a[1]], b: [b[0], b[1]], at: now, half, z: [high(a[2] - LIES), high(b[2] - LIES)], whose, pressed: true, pass: 0, tread: LAIN };
    let lies = |p: [f32; 3], by: [f32; 3]| (-AS_LOW..AS_LOW * 0.5).contains(&(p[2] - by[2]));
    let mut out = if bench {
        let long = (neck[0] - hip[0]).hypot(neck[1] - hip[1]);
        // So far on from his hips.
        let at = |by: f32| [0, 1, 2].map(|i| hip[i] + (neck[i] - hip[i]) * by / long);
        let head = at(long + HEAD);
        vec![to(at(HIPS_AT), at((long - BACK_TO).max(HIPS_AT)), BENCH), to(head, head, HALF_THIN)]
    } else {
        vec![to(hip, neck, BACK)]
    };
    out.extend([left, right].into_iter().filter(|&f| lies(f, hip)).map(|f| to(hip, f, LEG)));
    out.extend([by_left, by_right].into_iter().filter(|&h| !bench && lies(h, neck)).map(|h| to(neck, h, HALF_THIN)));
    out
}

/// One who may lie there by himself.
struct Rest {
    /// When he is looked at next.
    next: u64,
    /// Where his hips, his neck and his feet were when he last moved, and from when on it is long enough
    /// that he lies there.
    at: [[f32; 3]; 4],
    from: u64,
    /// The print he left last.
    left: Vec<Line>,
}

impl Rest {
    /// Nobody knows what he did before.
    fn new(now: u64) -> Rest {
        Rest { next: now, at: [[0.0; 3]; 4], from: now + HELD, left: Vec::new() }
    }

    /// What he leaves now. `bones`: where BONES are, if all are known.
    fn look(&mut self, bones: Option<[[f32; 3]; 6]>, now: u64, whose: Whose) -> Vec<Line> {
        self.next = now + LOOK_LYING;
        let Some(bones @ [left, right, .., hip, neck]) = bones else { return Vec::new() };
        // How he swings his legs in the air is no matter.
        let foot = |f: [f32; 3]| if f[2] > hip[2] + AS_LOW { hip } else { f };
        let at = [hip, neck, foot(left), foot(right)];
        if self.at.iter().zip(&at).any(|(a, b)| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>() > SWAYS * SWAYS) {
            (self.at, self.from) = (at, self.from.max(now + SETTLES));
        }
        let bench = match lies_on(bones) {
            Some(On::Limbs) => {
                self.from = now + HELD;
                return Vec::new();
            }
            Some(on) if now >= self.from => on == On::Bench,
            _ => return Vec::new(),
        };
        let new = at_rest(bones, bench, now, whose);
        // While he is about where he left the last one it is the same print, however he moves on it.
        let near = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) <= DRAGGED;
        match self.left.first().map(|l| (near(l.a, new[0].a) && near(l.b, new[0].b), now.saturating_sub(l.at))) {
            Some((true, old)) if old <= stay(whose) / 4 => return Vec::new(),
            Some((true, old)) if old < stay(whose) => self.left.iter_mut().for_each(|l| (l.at, l.whose) = (now, whose)),
            _ => self.left = new,
        }
        self.left.clone()
    }
}

/// A print at `foot` along `d`; `longer`: how much longer it stays (times the usual of whose it is).
pub(super) fn print_at(foot: [f32; 3], d: [f32; 2], print: [f32; 2], longer: f32, now: u64, whose: Whose) -> Line {
    let end = |by: f32| [foot[0] + d[0] * by, foot[1] + d[1] * by];
    Line { a: end(print[0]), b: end(print[1]), at: now + (stay(whose) as f32 * longer) as u64, half: PRINT_HALF + longer * 0.01, z: [high(foot[2]); 2], whose, pressed: true, pass: 0, tread: [0; 2] }
}

/// The print of a shoe ([`shoe`]) that points along `d`: about its middle, which lies ahead of the ankle.
pub(super) fn sole_at(ankle: [f32; 3], d: [f32; 2], right: bool, shoe: u16, longer: f32, now: u64, whose: Whose) -> Line {
    let (mid, half) = (long(shoe) * (0.5 - HEEL), (PRINT[1] - PRINT[0]) * 0.5);
    Line { tread: [SOLE | if right { RIGHT } else { 0 }, shoe], ..print_at(ankle, d, [mid - half, mid + half], longer, now, whose) }
}

/// Which shoes somebody (`who`: where he is kept, 0 for the player) has on, with feet as long as that: always the same. The kinds
/// of soles are those of men's shoes, and of women's.
fn wears(who: usize, large: bool) -> u16 {
    const SOLES: [[u16; 5]; 2] = [[2, 0, 1, 3, 2], [3, 1, 2, 3, 2]];
    let by = (who as u64 >> 4).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 32;
    let kind = SOLES[usize::from(large)][(by % 5) as usize];
    shoe(kind, if large { 5 } else { 1 } + (by / 5 % 3) as u16)
}

/// Which way a foot points and whether it is a long one, by where its bone and its toes are, or else by which way he
/// faces: then nothing says how long it is.
fn points(foot: [f32; 3], toes: Option<[f32; 3]>, faces: [f32; 2], right: bool) -> ([f32; 2], Option<bool>) {
    if let Some(d) = toes.map(|t| [t[0] - foot[0], t[1] - foot[1], t[2] - foot[2]]) {
        let (flat, long) = (d[0].hypot(d[1]), d[0].hypot(d[1]).hypot(d[2]));
        if flat > 0.06 && (0.1..0.25).contains(&long) {
            return ([d[0] / flat, d[1] / flat], Some(long > TO_TOES));
        }
    }
    let (sin, cos) = if right { -OUTWARDS } else { OUTWARDS }.sin_cos();
    ([faces[0] * cos - faces[1] * sin, faces[0] * sin + faces[1] * cos], None)
}

/// The print of a paw or a hoof, by how high the animal's hips are (m).
pub(super) fn paw_at(foot: [f32; 3], d: [f32; 2], hips: f32, longer: f32, now: u64, whose: Whose) -> Line {
    Line { tread: [paw_of(hips), 0], ..print_at(foot, d, [PAW_AT[0] - PAW_AT[1], PAW_AT[0] + PAW_AT[1]], longer, now, whose) }
}

/// Whether one who fell stands again, by where BONES are.
fn upright(bones: &[Option<[f32; 3]>], animal: bool, hips: f32) -> bool {
    let [left, right, .., hip, neck] = bones else { return true };
    let (Some(hip), Some(foot)) = (hip, [left, right].into_iter().flatten().map(|f| f[2]).reduce(f32::min)) else { return true };
    let over = hip[2] - foot;
    if animal { over > hips * UPRIGHT[2] } else { over > UPRIGHT[0] && neck.is_none_or(|n| n[2] - hip[2] > UPRIGHT[1]) }
}

/// A dent as small as the pictures' points can show it, in the middle of the nearest.
#[cfg(test)]
pub(super) fn dot_at(foot: [f32; 3], longer: f32, now: u64, whose: Whose) -> Line {
    let p = [foot[0], foot[1]].map(|v| ((v / super::STEP).floor() + 0.5) * super::STEP);
    Line { a: p, b: p, at: now + (stay(whose) as f32 * longer) as u64, half: 0.035, z: [high(foot[2]); 2], whose, pressed: true, pass: 0, tread: [0; 2] }
}

/// Notes a foot set down; how much longer its print stays (times the usual).
fn wear(worn: &mut HashMap<[i32; 2], (f32, u64)>, p: [f32; 2], now: u64) -> f32 {
    let w = worn.entry(p.map(|v| (v / SQUARE).floor() as i32)).or_insert((0.0, now));
    w.0 = w.0 * 0.5f32.powf(now.saturating_sub(w.1) as f32 / HALVES) + 1.0;
    w.1 = now;
    ((w.0 - MANY) * MORE).clamp(0.0, MOST)
}

/// Whether a foot stands: slower than the person by far, and not the one in the air.
fn stands(foot_speed: f32, speed: f32, height: f32, other: f32) -> bool {
    foot_speed < 0.35 + speed * 0.45 && height < other + 0.12
}

impl Feet {
    pub(super) fn clear(&mut self) {
        self.people.clear();
    }

    fn look_for(&mut self, base: usize, cam: [f32; 3], now: u64) {
        let (Some(per), Some(slots), Some(pools)) =
            (rd::<u32>(base + RVA_SLOTS_PER), rd::<usize>(base + RVA_SLOTS), rd::<usize>(base + RVA_POOLS))
        else {
            return;
        };
        if slots == 0 || pools == 0 || !(SLOT_STATE as u32 + 1..=4096).contains(&per) {
            return;
        }
        let per = per as usize;
        let Some(there) = rd::<u32>(base + RVA_ROWS).filter(|n| (1..=4096).contains(n)) else { return };
        let there = there as usize;
        let mut table = vec![0xFFFFu16; there * per];
        // Where the pools of the slots are, at once.
        let mut pool = [[0usize; 2]; SLOT_STATE + 1];
        if !rd_all(slots, &mut table) || !rd_all(pools, &mut pool) {
            return;
        }
        self.people.values_mut().for_each(|p| p.there = false);
        for n in 0..there {
            let mut one = || {
                let of = |slot: usize| one_of(pool[slot], table[n * per + slot]);
                if table[n * per + SLOT_BODY] == 0xFFFF {
                    return None;
                }
                let entity = ptr(of(SLOT_BODY)? + 8)? & !0xF;
                let at = place(rd::<[f32; 4]>(entity + 0x70)?);
                if !at.iter().all(|v| v.is_finite()) || (at[0] - cam[0]).hypot(at[1] - cam[1]) > NEAR || (at[2] - cam[2]).abs() > 15.0 {
                    return None;
                }
                // Really this person.
                if rd::<u8>(entity + 0x30)? != PERSON || rd::<u32>(entity + 0x9C)? as usize & 0x1FFFF != n {
                    return None;
                }
                let (state, skeleton) = (of(SLOT_STATE), skeleton_of(base, entity, n));
                // It may have this part only since it falls.
                let fall = of(SLOT_FALL).filter(|f| ptr(f + 8).is_some_and(|e| e & !0xF == entity));
                if let Some(p) = self.people.get_mut(&entity) {
                    if p.skeleton == skeleton {
                        (p.state, p.fall, p.there) = (state, fall, true);
                        return None;
                    }
                }
                let bones = BONES.map(|name| skeleton.and_then(|s| bone(s, name)));
                let animal = table[n * per + SLOT_ANIMAL] != 0xFFFF;
                // An animal without feet (a bird, a fish) leaves nothing.
                if animal && bones[..2].iter().any(Option::is_none) {
                    return None;
                }
                let hips = || {
                    let at = bones_at(skeleton?, &[bones[4], bones[0], bones[1]])?;
                    Some(at[0]?.0[2] - at[1]?.0[2].min(at[2]?.0[2]))
                };
                let hips = if animal { hips().unwrap_or(HIPS[1]) } else { 1.0 };
                if hips < HIPS[0] {
                    return None;
                }
                let feet = std::array::from_fn(|_| Foot { at: [f32::NAN; 3], print: None });
                let toes = TOES.map(|name| skeleton.filter(|_| !animal).and_then(|s| bone(s, name)));
                self.people.insert(entity, Person { state, skeleton, bones, toes, animal, hips, fall, down: None, n, more: None, body: Body::default(), touch: Touch::default(), fingers: None, rest: Rest::new(now), way: 0.0, left: false, large: None, feet, place: at, when: now, there: true });
                Some(())
            };
            one();
        }
        self.people.retain(|_, p| p.there);
    }

    /// The prints made since the last look. `player`: who of them he is; `beside` and `on`: whether a
    /// vehicle is within reach of somebody there, and whether a place is on one; `ground`: how high the ground is about
    /// a place, near this height, if that is known.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn follow(&mut self, base: usize, cam: [f32; 3], now: u64, player: usize, beside: impl Fn([f32; 3]) -> bool, on: impl Fn([f32; 3]) -> bool, ground: impl Fn([f32; 2], f32) -> Option<f32>) -> Vec<Line> {
        let mut out = Vec::new();
        self.touched.clear();
        if now >= self.next_look_for {
            self.next_look_for = now + LOOK_FOR;
            self.look_for(base, cam, now);
        }
        if now < self.next_look {
            return out;
        }
        self.next_look = now + LOOK;
        // The byte of each, at once.
        let mut dead = vec![0u8; self.people.values().map(|p| p.n + 1).max().unwrap_or(0)];
        let known = ptr(base + RVA_DEAD).is_some_and(|d| rd_all(d, &mut dead));
        let is_dead = |n: usize| known && matches!(dead[n], 5 | 6);
        let time = self.time.look(base, now, super::frames(), self.people.get(&player).is_some_and(|p| is_dead(p.n)));
        let mut bodies = 0;
        self.stood.clear();
        if self.worn.len() > 60_000 {
            self.worn.retain(|_, w| now.saturating_sub(w.1) < HALVES as u64);
        }
        let (stood, worn, touched, next_said) = (&mut self.stood, &mut self.worn, &mut self.touched, &mut self.next_said);
        for (&entity, p) in &mut self.people {
            let (whose, who) = if entity == player { (Whose::Player, 0) } else { (Whose::Others, entity) };
            let mut one = || {
                if p.state.and_then(|s| rd::<u32>(s + 0x10)).is_some_and(|v| v & IN_VEHICLE != 0) {
                    (p.down, p.body) = (None, Body::default());
                    return None;
                }
                // Its forward, up and place.
                let [ahead, up, at] = rd::<[[f32; 4]; 3]>(entity + 0x50)?;
                let at = place(at);
                let state = p.fall.and_then(|f| rd::<u32>(f + 0x4AC)).unwrap_or(0);
                let falls = state & 0xF == FALLS || is_dead(p.n);
                // The state of one who falls may be over as he comes down, or soon after: he is watched till he stands.
                match &mut p.down {
                    _ if falls => p.down = Some((p.down.map_or(now, |d| d.0), now, state)),
                    Some((_, until, was)) if now.saturating_sub(*until) < DOWN => *was = state,
                    _ => {}
                }
                let down = p.down.is_some_and(|d| now.saturating_sub(d.1) < DOWN);
                if down && p.body.sleeps(now) {
                    return None;
                }
                let small = p.animal && p.hips < HIPS[1];
                let legs = if p.animal && !small { 4 } else { 2 };
                let by_car = !p.animal && beside(at);
                let rests = !p.animal && now >= p.rest.next;
                let mut all = p.bones.to_vec();
                if down {
                    let animal = p.animal;
                    let more = p.more.get_or_insert_with(|| LIMBS.map(|name| p.skeleton.filter(|_| !animal).and_then(|s| bone(s, name))));
                    all.extend(more.iter().chain(&p.toes));
                }
                let which = if down || by_car || rests { &all[..] } else { &all[..legs] };
                let mut bones = p.skeleton.and_then(|s| bones_at(s, which)).unwrap_or_else(|| vec![None; which.len()]);
                let near = |f: &[f32; 3]| (f[0] - at[0]).hypot(f[1] - at[1]) < 2.0 && (f[2] - at[2]).abs() < 2.5;
                for b in &mut bones {
                    if b.is_some_and(|(p, _)| !near(&p)) {
                        *b = None;
                    }
                }
                let took = now.saturating_sub(p.when) as f32 / 1000.0;
                // All of a hand that may hold on, in one read.
                let (skeleton, wrists, fingers) = (p.skeleton, [p.bones[2], p.bones[3]], &mut p.fingers);
                let hand = |i: usize| -> Option<hands::Bones> {
                    let skeleton = skeleton?;
                    let named = |i: usize| std::array::from_fn(|k| if k == 0 { wrists[i] } else { bone(skeleton, FINGERS[i][k - 1]) });
                    let all = fingers.get_or_insert_with(|| Box::new([named(0), named(1)]));
                    let there = bones_at(skeleton, &all[i])?;
                    Some(std::array::from_fn(|k| there[k].filter(|b| b.1 && near(&b.0)).map(|b| b.0)))
                };
                let places: Vec<Option<[f32; 3]>> = bones.iter().map(|b| b.map(|b| b.0)).collect();
                let stands_again = !falls && upright(&places[..places.len().min(BONES.len())], p.animal, p.hips);
                if down && !stands_again {
                    // Of the rest only those that are kept: another's place would not do.
                    let mut known: [Option<[f32; 3]>; JOINTS] = std::array::from_fn(|i| places[i].filter(|_| i < BONES.len() || bones[i].is_some_and(|b| b.1)));
                    if p.animal {
                        known[BONES.len()..].fill(None);
                    }
                    if known[bodies::PELVIS].is_none() {
                        // Without bones, along itself.
                        let end = |by: f32| Some([at[0] + up[0] * by, at[1] + up[1] * by, at[2] + up[2] * by]);
                        (known[bodies::PELVIS], known[bodies::NECK], known[0], known[1]) = (end(0.0), end(0.55), end(-0.85), end(-0.85));
                    }
                    let own = p.animal.then(|| {
                        let end = |by: f32| [at[0] + up[0] * by, at[1] + up[1] * by];
                        let along = || (places[4].is_none() && up[2].abs() < 0.5).then(|| vec![Line { a: end(-0.6), b: end(0.6), at: now, half: 0.2, z: [high(at[2] - LIES); 2], whose, pressed: true, pass: 0, tread: [0; 2] }]);
                        ((p.hips * 0.3).clamp(HALF_THIN, 0.2), lying(&places, p.hips, now, whose).or_else(along).unwrap_or_default())
                    });
                    let lines = p.body.look(bodies::whole(&known)?, time, now, whose, &ground, &on, own);
                    // Who only flies over a vehicle leaves nothing on it either.
                    if by_car && p.body.is_carried() {
                        touched.extend(p.touch.look(&places[..BONES.len()], hand, &on, true, took, now, whose));
                    }
                    if p.body.says(now) && (whose == Whose::Player || now >= *next_said) {
                        *next_said = now + SAID;
                        tracing::info!("snow tracks: {} is down (state {state:x}, dead {}): {}", if p.animal { "an animal" } else if whose == Whose::Player { "the player" } else { "somebody" }, is_dead(p.n), p.body.seen);
                    }
                    bodies += u32::from(!lines.is_empty());
                    out.extend(lines);
                    return None;
                }
                if let Some((since, until, state)) = p.down.take() {
                    let last = p.body.leaves(now, whose);
                    bodies += u32::from(!last.is_empty());
                    out.extend(last);
                    if whose == Whose::Player || now >= *next_said {
                        *next_said = now + SAID;
                        tracing::info!("snow tracks: {} fell for {:.1} s and was down for {:.1} s more (state {state:x} at last): {}", if p.animal { "an animal" } else if whose == Whose::Player { "the player" } else { "somebody" }, (until - since) as f32 / 1000.0, now.saturating_sub(until) as f32 / 1000.0, p.body.seen);
                    }
                }
                p.body = Body::default();
                if by_car {
                    touched.extend(p.touch.look(&places, hand, &on, false, took, now, whose));
                    if let Some(says) = p.touch.says().filter(|_| whose == Whose::Player) {
                        tracing::info!("snow tracks: the player got on a vehicle: {says}");
                    }
                }
                // On a vehicle he left it above.
                if rests && !(by_car && places[4].is_some_and(&on)) {
                    let own: Option<Vec<[f32; 3]>> = bones.iter().map(|b| b.filter(|b| b.1).map(|b| b.0)).collect();
                    let body = p.rest.look(own.and_then(|b| b.try_into().ok()), now, whose);
                    bodies += u32::from(!body.is_empty());
                    out.extend(body);
                }
                let by = [at[0] - p.place[0], at[1] - p.place[1]];
                let far = by[0].hypot(by[1]);
                let speed = far / took.max(0.001);
                (p.place, p.when) = (at, now);
                if bones[..2].iter().any(|b| b.is_none_or(|b| !b.1)) {
                    if !(0.02..0.3).contains(&took) || speed > WALKS || far < 0.005 {
                        return None;
                    }
                    p.way += far;
                    let (stride, aside) = if p.animal { (STRIDE_ANIMAL, ASIDE_ANIMAL) } else { (STRIDE, ASIDE) };
                    if p.way < stride {
                        return None;
                    }
                    (p.way, p.left) = (0.0, !p.left);
                    let (d, side) = ([by[0] / far, by[1] / far], if p.left { aside } else { -aside });
                    let foot = [at[0] - d[1] * side, at[1] + d[0] * side, at[2] - if p.animal { p.hips } else { MIDDLE }];
                    let longer = wear(worn, [foot[0], foot[1]], now);
                    out.push(if p.animal {
                        paw_at(foot, d, p.hips, longer, now, whose)
                    } else {
                        let (d, _) = points(foot, None, d, !p.left);
                        sole_at(foot, d, !p.left, wears(who, p.large.unwrap_or(true)), longer, now, whose)
                    });
                    return None;
                }
                let long = ahead[0].hypot(ahead[1]);
                for i in 0..legs {
                    // Each with the other of its pair.
                    let (Some((new, true)), Some((other, _))) = (bones[i], bones[i ^ 1]) else { continue };
                    let foot = &mut p.feet[i];
                    let was = std::mem::replace(&mut foot.at, new);
                    let own = (new[0] - was[0]).hypot(new[1] - was[1]) / took.max(0.001);
                    let come = foot.print.is_none_or(|l| (new[0] - l[0]).hypot(new[1] - l[1]) > if p.animal { STEP_ANIMAL } else { STEP });
                    // Not a number the first time: then it does not stand.
                    if !(0.02..0.3).contains(&took) || !come || !stands(own, speed, new[2], other[2]) || long < 0.1 {
                        continue;
                    }
                    foot.print = Some([new[0], new[1]]);
                    stood.push(new);
                    let longer = wear(worn, [new[0], new[1]], now);
                    let faces = [ahead[0] / long, ahead[1] / long];
                    out.push(if p.animal {
                        paw_at(new, faces, p.hips, longer, now, whose)
                    } else {
                        let toes = p.skeleton.and_then(|s| bones_at(s, &p.toes[i..=i])).and_then(|t| t[0]).filter(|t| t.1).map(|t| t.0);
                        let (d, large) = points(new, toes, faces, i == 1);
                        p.large = p.large.or(large);
                        sole_at([new[0], new[1], new[2] - ANKLE], d, i == 1, wears(who, p.large.unwrap_or(true)), longer, now, whose)
                    });
                }
                Some(())
            };
            one();
        }
        self.bodies += bodies;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::{NEAR_SIDE, SEEN, Sheet};
    use super::super::soles::is_large;
    use super::*;

    #[test]
    fn places_have_their_square() {
        let far = f32::from_bits(u32::from(-3i16 as u16) | u32::from(41i16 as u16) << 16);
        assert_eq!(place([1.5, 2.0, 7.0, far]), [-94.5, 1314.0, 7.0]);
    }

    #[test]
    fn the_foot_on_the_ground_stands() {
        assert!(stands(0.1, 1.4, 0.1, 0.25)); // walking, the other one swings
        assert!(!stands(2.8, 1.4, 0.2, 0.1)); // the one that swings
        assert!(!stands(0.3, 1.4, 0.4, 0.1)); // lifted
        assert!(!stands(3.2, 5.0, 0.12, 0.5)); // not yet
        assert!(!stands(f32::NAN, 0.0, 0.1, 0.1));
        assert!(stands(1.0, 5.0, 0.12, 0.5)); // running
    }

    #[test]
    fn only_one_on_the_ground_lies() {
        let up = [Some([0.1, 0.0, 0.1]), Some([-0.1, 0.0, 0.1]), None, None, Some([0.0, 0.0, 1.0]), Some([0.0, 0.0, 1.5])];
        assert!(lying(&up, 1.0, 1, Whose::Others).is_none());
        let sits = [Some([0.1, 0.6, 0.1]), None, None, None, Some([0.0, 0.0, 0.2]), Some([0.0, 0.0, 0.8])];
        assert!(lying(&sits, 1.0, 1, Whose::Others).is_none());
        let lies = [Some([0.1, 1.0, 0.1]), Some([-0.1, 1.0, 0.1]), Some([0.6, -0.4, 0.1]), None, Some([0.0, 0.0, 0.2]), Some([0.0, -0.6, 0.2])];
        let l = lying(&lies, 1.0, 7, Whose::Player).unwrap();
        assert!(l.len() == 4 && l[0].half == 0.2 && l.iter().all(|l| l.at == 7 && l.whose == Whose::Player));
        assert!(lying(&lies[..4], 1.0, 1, Whose::Others).is_none());
    }

    type Bones = [[f32; 3]; 6];

    /// `b` (east, north and up), turned round and put elsewhere.
    fn turned(b: Bones, turn: f32) -> Bones {
        let (sin, cos) = turn.sin_cos();
        b.map(|[x, y, z]| [40.0 + x * cos - y * sin, -7.0 + x * sin + y * cos, 12.3 + z])
    }

    /// What one leaves within so many s who is so by the time (s), whichever way he is turned.
    fn leaves(long: f32, by: impl Fn(f32) -> Bones) -> Vec<Line> {
        let of = |turn: f32| {
            let mut r = Rest::new(20_000);
            (0..(long * 10.0) as u64).flat_map(|i| r.look(Some(turned(by(i as f32 * 0.1), turn)), 20_000 + i * LOOK_LYING, Whose::Player)).collect::<Vec<_>>()
        };
        let all: Vec<Vec<Line>> = (0..8).map(|i| of(i as f32 * 0.8)).collect();
        assert!(all.iter().all(|l| l.len() == all[0].len() && l.iter().zip(&all[0]).all(|(a, b)| (a.at, a.half, a.z) == (b.at, b.half, b.z))));
        all[0].clone()
    }

    /// On his back on a bench so high, his head to the north and his feet on the ground beside it; the bar
    /// goes up and down over him, and he moves a little with it.
    fn presses(bench: f32) -> impl Fn(f32) -> Bones {
        move |t| {
            let up = (t * 2.5).sin();
            let (low, bar) = (bench + 0.1, bench + 0.42 + up * 0.22);
            [[0.32, -0.2, 0.08], [-0.32, -0.22, 0.08], [0.35, 0.4, bar], [-0.35, 0.4, bar], [0.0, 0.01 * up, low], [0.01 * up, 0.5 + 0.015 * up, low + 0.02 + 0.015 * up]]
        }
    }

    /// He leaves his back and his head on the bench, as wide as that is, at its height: one print as long as he
    /// is there, which only gets younger.
    #[test]
    fn who_lies_on_a_bench_leaves_his_trunk_there() {
        for bench in [0.35, 0.45, 0.6] {
            let l: Vec<[Line; 2]> = leaves(60.0, presses(bench)).chunks(2).map(|l| [l[0], l[1]]).collect();
            let now = |at: u64| l[0].map(|l| Line { at, ..l });
            assert!((12..18).contains(&l.len()) && l.iter().all(|p| *p == now(p[0].at)), "{l:?}");
            assert!((23_000..23_200).contains(&l[0][0].at) && l.windows(2).all(|w| (3_700..4_500).contains(&(w[1][0].at - w[0][0].at))));
            assert!(l[0].map(|l| l.half) == [BENCH, HALF_THIN] && l[0].iter().all(|l| l.pressed && l.z.iter().all(|z| (f32::from(*z) / 16.0 - 12.3 - bench).abs() < 0.07)), "{:?}", l[0]);
        }
        // He sits down, lies down, takes the bar, sits up and gets up: nothing but that.
        let all = |t: f32| {
            let back = |by: f32| {
                let [left, right, .., hip, _] = presses(0.45)(0.0);
                let neck = [0.0, 0.5 * by.sin(), hip[2] + 0.5 * by.cos()];
                [left, right, [0.3, neck[1] - 0.1, neck[2] - 0.2], [-0.3, neck[1] - 0.1, neck[2] - 0.2], hip, neck]
            };
            match t {
                ..2.0 => back(0.0),
                2.0..3.0 => back((t - 2.0) * 1.5),
                3.0..8.0 => presses(0.45)(t),
                8.0..9.0 => back((9.0 - t) * 1.5),
                _ => back(0.0).map(|p| [p[0] + 0.5, p[1], p[2] + if p[2] > 0.1 { 0.45 } else { 0.0 }]),
            }
        };
        let l = leaves(12.0, all);
        assert!(l.len() == 4 && (23_300..23_700).contains(&l[0].at) && l[2].at < 28_100 && l[2] == Line { at: l[2].at, ..l[0] }, "{l:?}");
    }

    /// On the ground, or on what is as long as he is, all of him is there that touches it.
    #[test]
    fn who_lies_down_by_himself_leaves_all_that_lies() {
        let back = [[0.12, -0.85, 0.09], [-0.12, -0.85, 0.09], [0.45, 0.0, 0.05], [-0.45, 0.0, 0.05], [0.0, 0.0, 0.11], [0.0, 0.52, 0.12]];
        // As he breathes.
        let breathes = |b: Bones| move |t: f32| b.map(|p| [p[0], p[1], p[2] + 0.006 * (t * 1.5).sin()]);
        let l = leaves(3.5, breathes(back));
        assert!(l.len() == 5 && l[0].half == BACK && l[1].half == LEG && l[4].half == HALF_THIN && l.iter().all(|p| p.pressed && p.at == l[0].at), "{l:?}");
        // On his belly, with his shins up, which he swings.
        let reads = |t: f32| [[-0.12, -0.45 + 0.1 * (t * 4.0).sin(), 0.42], [0.12, -0.45 - 0.1 * (t * 4.0).sin(), 0.42], [-0.2, 0.75, 0.08], [0.2, 0.75, 0.08], [0.0, 0.0, 0.11], [0.0, 0.5, 0.3]];
        assert_eq!(leaves(3.5, reads).iter().map(|l| l.half).collect::<Vec<_>>(), [BACK]);
        // On his side on a bench, his knees bent, with an arm that hangs down.
        let sleeps = [[0.35, -0.55, 0.52], [0.35, -0.5, 0.62], [0.45, 0.3, 0.1], [0.2, 0.7, 0.5], [0.0, 0.0, 0.63], [0.0, 0.5, 0.62]];
        let l = leaves(3.5, breathes(sleeps));
        assert!(l.len() == 4 && l[0].half == BACK && l.iter().flat_map(|l| l.z).all(|z| (0.3..0.65).contains(&(f32::from(z) / 16.0 - 12.3))), "{l:?}");
        // Once he lies elsewhere, there too.
        assert_eq!(leaves(6.0, |t| back.map(|p| [p[0] + if t < 3.5 { 0.0 } else { 0.3 }, p[1], p[2]])).len(), 10);
    }

    /// Whose trunk is level but touches nothing leaves no print, wherever he looks.
    #[test]
    fn who_only_seems_to_lie_leaves_nothing() {
        // On his hands and feet, his hips and his neck so high; looks down.
        let props = |hip: f32, neck: f32| [[-0.1, -0.85, 0.13], [0.1, -0.85, 0.13], [-0.3, 0.45, 0.07], [0.3, 0.45, 0.07], [0.0, 0.0, hip], [0.0, 0.5, neck]];
        // So long for one push-up (s), and so much of it he waits at the lowest.
        let pushes = |long: f32, waits: f32| {
            move |t: f32| {
                let part = (t % long / long - waits).max(0.0) / (1.0 - waits);
                let up = 0.5 - 0.5 * (part * std::f32::consts::TAU).cos();
                props(0.2 + 0.28 * up, 0.2 + 0.4 * up)
            }
        };
        for (long, waits) in [(0.8, 0.0), (1.5, 0.0), (3.0, 0.0), (5.0, 0.0), (3.0, 0.5), (5.0, 0.4)] {
            assert!(leaves(30.0, pushes(long, waits)).is_empty(), "{long} {waits}");
        }
        let one_arm = |t: f32| {
            let mut b = pushes(2.0, 0.2)(t);
            b[2] = [-0.1, 0.1, b[4][2] + 0.15]; // the other one on his back
            b
        };
        let crawls = |speed: f32| {
            move |t: f32| {
                let step = (t * 4.0).sin();
                let b = [[-0.12, -0.45 + 0.1 * step, 0.07], [0.12, -0.45 - 0.1 * step, 0.07], [-0.2, 0.5 - 0.15 * step, 0.08 + 0.3 * step.max(0.0)], [0.2, 0.5 + 0.15 * step, 0.08], [0.0, 0.0, 0.48], [0.0, 0.5, 0.5]];
                b.map(|p| [p[0], p[1] + t * speed, p[2]])
            }
        };
        // Stands so, kneels at some work, sits on a bench with his head in his hands, squats.
        let stands = |t: f32| [[-0.12, 0.05, 0.08], [0.12, 0.0, 0.08], [-0.2, 0.55, 0.8 + 0.05 * t.sin()], [0.2, 0.6, 0.8], [0.0, 0.0, 0.95], [0.0, 0.5, 1.05]];
        let kneels = |t: f32| [[-0.1, -0.4, 0.06], [0.1, -0.4, 0.06], [-0.15, 0.6, 0.4 + 0.05 * t.sin()], [0.15, 0.6, 0.35], [0.0, 0.0, 0.5], [0.0, 0.45, 0.65]];
        let sits = |_: f32| [[-0.15, 0.4, 0.08], [0.15, 0.4, 0.08], [-0.1, 0.45, 0.6], [0.1, 0.45, 0.6], [0.0, 0.0, 0.55], [0.0, 0.4, 0.85]];
        let squats = |_: f32| [[-0.12, 0.05, 0.08], [0.12, -0.2, 0.12], [-0.1, 0.4, 0.5], [0.1, 0.4, 0.5], [0.0, 0.0, 0.45], [0.0, 0.42, 0.78]];
        // Leans over a wall he gets over, his hands on it.
        let climbs = |_: f32| [[-0.1, -0.6, 0.3], [0.1, -0.5, 0.45], [-0.3, 0.3, 1.1], [0.3, 0.3, 1.1], [0.0, 0.0, 1.2], [0.0, 0.5, 1.3]];
        // On his hands and feet with his belly up, and on one hand with the other one up.
        let bridge = |_: f32| [[0.15, -0.5, 0.08], [-0.15, -0.5, 0.08], [0.25, 0.4, 0.07], [-0.25, 0.4, 0.07], [0.0, 0.0, 0.45], [0.0, 0.5, 0.5]];
        let side = |_: f32| [[0.0, -0.85, 0.05], [0.0, -0.85, 0.15], [0.0, 0.45, 0.07], [0.0, 0.45, 1.0], [0.0, 0.0, 0.32], [0.0, 0.5, 0.5]];
        // Flies ahead or falls, swims, and is in the water on his back where he is, with his legs going.
        let flat = |z: f32| [[-0.1, -0.85, z], [0.1, -0.85, z], [-0.2, 0.9, z], [0.2, 0.9, z], [0.0, 0.0, z], [0.0, 0.5, z]];
        let flies = |t: f32| flat(1.5 - 4.9 * (t % 0.5 - 0.25).powi(2)).map(|p| [p[0], p[1] + 5.0 * t, p[2]]);
        let jumps = |t: f32| flat(1.5 - 4.9 * (t % 1.0 - 0.5).powi(2));
        let swims = |t: f32| flat(0.0).map(|p| [p[0], p[1] + 0.8 * t, p[2]]);
        let floats = |t: f32| {
            let mut b = flat(0.03 * (t * 2.0).sin()).map(|p| [-p[0], p[1], p[2]]);
            (b[0][2], b[1][2]) = (b[0][2] - 0.1 + 0.1 * (t * 9.0).sin(), b[1][2] - 0.1 - 0.1 * (t * 9.0).sin());
            b
        };
        // Turns over and over on the ground.
        let rolls = |t: f32| {
            let (sin, cos) = (t * 5.0).sin_cos();
            flat(0.2).map(|p| [p[0] * cos + t, p[1], p[2] + p[0] * sin])
        };
        let walks = |t: f32| [[-0.1, 1.4 * t + 0.3 * (t * 6.0).sin(), 0.1], [0.1, 1.4 * t - 0.3 * (t * 6.0).sin(), 0.1], [-0.3, 1.4 * t, 0.8], [0.3, 1.4 * t, 0.8], [0.0, 1.4 * t, 0.95], [0.0, 1.4 * t + 0.03, 1.48]];
        let ways: [(&str, &dyn Fn(f32) -> Bones); 20] = [
            ("one arm", &one_arm),
            ("plank", &|_| props(0.45, 0.55)),
            ("on his elbows", &|_| props(0.27, 0.35)),
            ("crawls", &crawls(0.5)),
            ("crawls where he is", &crawls(0.0)),
            ("stands", &stands),
            ("kneels", &kneels),
            ("sits", &sits),
            ("squats", &squats),
            ("climbs", &climbs),
            ("bridge", &bridge),
            ("side", &side),
            ("flies", &flies),
            ("jumps", &jumps),
            ("swims", &swims),
            ("floats", &floats),
            ("rolls", &rolls),
            ("walks", &walks),
            ("nowhere", &|_| [[0.0; 3]; 6]),
            ("falls", &|t| flat(400.0 - 50.0 * t)),
        ];
        for (name, way) in ways {
            let level = (0..100).any(|i| lies_on(way(i as f32 * 0.1)).is_some());
            assert!(leaves(20.0, way).is_empty() && level != ["walks", "nowhere"].contains(&name), "{name}");
        }
    }

    /// Of those near, each who lies there by himself leaves it, and is known for it by the picture. On a
    /// vehicle that is not for here, and an animal has its back level at all times.
    #[test]
    fn who_lies_is_found_by_his_bones() {
        use super::super::super::there;
        let [entity, skeleton, all, frame] = [0x1000_0000usize, 0x2000_0000, 0x3000_0000, 0x4000_0000];
        there(skeleton, [0u32; 0x77]);
        there(skeleton, [all, frame]);
        there(skeleton + 0x1D4, [6u32; 2]);
        there(frame, [[1.0f32, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0; 4]]);
        there(entity + 0x50, [[0.0f32, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [40.0, -7.0, 13.3, 0.0]]);
        (0..6).for_each(|i| there(all + 6 * 0x60 + 0x30 + i * 2, i as i16));
        let looks = |animal: bool, beside: bool, on: bool| {
            let mut f = Feet::default();
            let feet = std::array::from_fn(|_| Foot { at: [f32::NAN; 3], print: None });
            let p = Person { state: None, skeleton: Some(skeleton), bones: std::array::from_fn(Some), toes: [None; 2], animal, hips: 1.0, fall: None, down: None, n: 0, more: None, body: Body::default(), touch: Touch::default(), fingers: None, rest: Rest::new(1000), way: 0.0, left: false, large: None, feet, place: [40.0, -7.0, 13.3], when: 1000, there: true };
            f.people.insert(entity, p);
            let mut out = Vec::new();
            for i in 1..200 {
                turned(presses(0.45)(i as f32 * 0.04), 1.0).iter().enumerate().for_each(|(i, p)| there(all + (6 + i) * 0x30 + 0x40, *p));
                out.extend(f.follow(0x5000_0000, [40.0, -7.0, 14.0], 1000 + i * LOOK, entity, |_| beside, |_| on, |_, _| None));
            }
            assert_eq!(f.bodies as usize * 2, out.iter().filter(|l| l.tread == LAIN).count());
            out
        };
        for beside in [false, true] {
            let l = looks(false, beside, false);
            // His feet, once; then his back and his head, twice in 8 s.
            assert!(l.iter().map(|l| l.tread == LAIN).eq([false, false, true, true, true, true]) && l.iter().all(|l| l.whose == Whose::Player) && l[2].half == BENCH, "{l:?}");
        }
        assert!([looks(false, true, true), looks(true, false, false)].iter().all(|l| l.iter().all(|l| l.tread != LAIN)));
    }

    /// The names are those of the bones they say, in the order of his joints.
    #[test]
    fn bones_have_their_names() {
        let both = |name: &str| ["l", "r"].map(|side| crate::sky::joaat(&format!("skel_{side}_{name}")));
        let one = |name: &str| crate::sky::joaat(&format!("skel_{name}"));
        assert_eq!(BONES[..], [&both("foot")[..], &both("hand"), &[one("pelvis"), one("neck0")]].concat());
        for (side, names) in FINGERS.iter().enumerate() {
            assert!(names.iter().enumerate().all(|(i, name)| *name == both(&format!("finger{}{}", i / 4, i % 4))[side]), "{side}");
        }
        assert_eq!(LIMBS[..], [&[one("head")][..], &both("upperarm"), &both("forearm"), &both("thigh"), &both("calf")].concat());
        assert_eq!(TOES, both("toe0"));
    }

    /// What one leaves who falls, with when (s): by his joints then, for so long, as the game has them in its memory.
    fn falls(way: &dyn Fn(f32) -> bodies::Joints, long: f32) -> Vec<(f32, Line)> {
        falls_till(way, long, f32::MAX)
    }

    /// The same where the game says that he falls only so long (s).
    fn falls_till(way: &dyn Fn(f32) -> bodies::Joints, long: f32, till: f32) -> Vec<(f32, Line)> {
        use super::super::super::there;
        let [base, entity, skeleton, all, frame, names, table, fall] = [0x5000_0000usize, 0x1200_0000, 0x2200_0000, 0x3200_0000, 0x4200_0000, 0x4300_0000, 0x4400_0000, 0x4500_0000];
        there(skeleton, [0u32; 0x77]);
        there(skeleton, [all, frame]);
        there(skeleton + 0x14, 1u32);
        there(skeleton + 0x18, names);
        there(skeleton + 0x1D4, [JOINTS as u32; 2]);
        there(names + 0x18, [64u32, JOINTS as u32]);
        there(names + 0x20, table);
        there(names + 0x6C, JOINTS as u16);
        let mut keys = [[u32::MAX, 0u32]; 64];
        for (i, name) in BONES.iter().chain(&LIMBS).chain(&TOES).enumerate() {
            let at = (0..64).map(|k| (*name as usize + k) % 64).find(|&k| keys[k][0] == u32::MAX).unwrap();
            keys[at] = [*name, i as u32];
        }
        there(table, keys);
        there(frame, [[1.0f32, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0; 4]]);
        (0..JOINTS).for_each(|i| there(all + JOINTS * 0x60 + 0x30 + i * 2, i as i16));
        there(fall + 0x4AC, 0xF0 | FALLS);
        let mut f = Feet { next_look_for: u64::MAX, ..Default::default() };
        let named = |names: &[u32]| -> Vec<Option<usize>> { names.iter().map(|&n| bone(skeleton, n)).collect() };
        let feet = std::array::from_fn(|_| Foot { at: [f32::NAN; 3], print: None });
        let p = Person { state: None, skeleton: Some(skeleton), bones: named(&BONES).try_into().unwrap(), toes: named(&TOES).try_into().unwrap(), animal: false, hips: 1.0, fall: Some(fall), down: None, n: 0, more: None, body: Body::default(), touch: Touch::default(), fingers: None, rest: Rest::new(1000), way: 0.0, left: false, large: None, feet, place: [0.0; 3], when: 1000, there: true };
        f.people.insert(entity, p);
        let mut out = Vec::new();
        for i in 1.. {
            // Each look is of the last frame there was.
            let at = (i as f32 * 0.0407 * 60.0).floor() / 60.0;
            if at > long {
                break;
            }
            let j = way(at);
            there(entity + 0x50, [[0.0f32, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [j[4][0], j[4][1], j[4][2], 0.0]]);
            j.iter().enumerate().for_each(|(i, p)| there(all + (JOINTS + i) * 0x30 + 0x40, *p));
            there(fall + 0x4AC, 0xF0 | if at < till { FALLS } else { 2 });
            let l = f.follow(base, [0.0, 0.0, 2.0], 1000 + i * 41, entity, |_| false, |_| false, |_, _| None);
            out.extend(l.into_iter().map(|l| (at, l)));
        }
        out
    }

    /// One who is thrown leaves nothing below him while he is in the air, though he lies as level there as on the
    /// ground, and soon after he is down he does. Where he comes to lie all of him is pressed in.
    #[test]
    fn who_is_thrown_leaves_nothing_in_the_air() {
        use bodies::tests::{Throw, back, on_his_side, turned};
        for (high, up, lies) in [(0.5, 0.0, back(0.8)), (1.0, 2.0, back(1.2)), (1.5, 1.0, on_his_side()), (0.5, 3.0, on_his_side())] {
            let t = Throw { high, speed: [6.0, up], spins: 1.5, slows: 6.0, lies: turned(&lies, 0.6, [0.0; 3]) };
            let ([down, stops], l) = (t.times(), falls(&|s| t.at(s), t.times()[1] + 1.0));
            assert!(l[0].0 > down - 0.02 && l[0].0 < down + 0.25, "down after {down} s, there after {}", l[0].0);
            assert!(l.iter().all(|l| l.1.whose == Whose::Player) && l.iter().filter(|l| l.0 > stops).count() >= 12);
        }
    }

    /// The game says no more that he falls as he comes down, and he gets up at once, by his hands, without ever lying
    /// still: his trunk and his hands are pressed in where they were, and he leaves prints of his shoes again after.
    #[test]
    fn who_gets_up_at_once_leaves_his_mark() {
        use bodies::tests::{back, turned};
        let (lies, stands) = (turned(&back(1.0), 0.4, [3.0, 1.0, 0.0]), |t: f32| {
            let mut j = back(0.2).map(|p| [p[0] + 3.0, 1.0, p[1] + 0.93]);
            for side in 0..2 {
                let x = 3.0 + side as f32 * 0.24 - 0.12;
                (j[side], j[15 + side]) = ([x, 1.0, 0.08], [x, 1.14, 0.03]);
            }
            j.map(|p| [p[0], p[1] + (t - 2.2).max(0.0) * 0.1, p[2]])
        });
        let way = |t: f32| {
            let high = (3.0 - 4.905 * t * t).max(0.0);
            // Down after 0.78 s; never quite still, and from 1.1 s on he rises, his hands last.
            let by = ((t - 1.1) / 1.0).clamp(0.0, 1.0);
            let up = stands(t);
            std::array::from_fn(|i| {
                let by = if i == 2 || i == 3 { ((by - 0.4) / 0.6).max(0.0) } else { by };
                let shakes = 0.02 * (t * 17.0 + i as f32).sin();
                [0, 1, 2].map(|k| lies[i][k] + (up[i][k] - lies[i][k]) * by + if k == 2 { high } else { shakes })
            })
        };
        let down = (6.0f32 / 9.81).sqrt();
        for till in [down, down + 0.1, down + 1.0] {
            let l = falls_till(&way, 4.0, till);
            let deep = |l: &Line| l.pressed && l.tread[0] == bodies::BODY && l.tread[1] >> 8 > 120;
            assert!(l.iter().all(|l| l.0 > down - 0.02), "{till}: {:?}", l[0]);
            let trunk = l.iter().filter(|l| deep(&l.1) && l.1.half > 0.11).count();
            assert!((1..8).contains(&trunk), "{till}: {trunk}");
            for hand in [2, 3] {
                assert!(l.iter().any(|l| deep(&l.1) && (l.1.a[0] - lies[hand][0]).hypot(l.1.a[1] - lies[hand][1]) < 0.2), "{till}: {hand}");
            }
            assert!(l.len() < 150 && l.iter().any(|l| l.0 > 2.0 && l.1.is_sole()), "{till}: {}", l.len());
        }
    }

    /// He dies as he is hit, so all goes slower from some moment on, mostly while he flies: nothing is left of him in
    /// the air then either, though the game may not say how slow that is.
    #[test]
    fn who_dies_in_the_air_leaves_nothing_there() {
        use super::super::super::there;
        use bodies::tests::{Throw, back, on_his_side, turned};
        let base = 0x5200_0000;
        for (n, fps) in (0..108).flat_map(|n| [30.0f64, 60.0, 144.0].map(|fps| (n, fps))) {
            let of = |all: [f32; 3], by: usize| all[n / by % 3];
            let lies = turned(&if n % 2 == 0 { back(1.0) } else { on_his_side() }, n as f32, [0.0; 3]);
            let t = Throw { high: of([0.5, 1.0, 2.0], 1), speed: [of([2.0, 6.0, 11.0], 3), 2.0], spins: n as f32 % 7.0, slows: 6.0, lies };
            let (down, slower, says) = (f64::from(t.times()[0]), f64::from(of([0.1, 0.25, 0.4], 9)), n % 4 != 3);
            // How far the game's time is at the frames there were, and how long the last of them was.
            let mut all = vec![(0.0f64, 1.0 / fps)];
            while all[all.len() - 1].0 < down + 1.0 {
                let is = all[all.len() - 1].0;
                let step = if is < slower { 1.0 } else { 0.25 } / fps;
                all.push((is + step, step));
            }
            let (mut time, mut body) = (Time::default(), Body::default());
            let first = (0u64..).find_map(|i| {
                let ms = i * 41 + n as u64 % 5 * 3;
                let frame = ms as f64 / 1000.0 * fps;
                let (is, step) = all[frame as usize];
                there(base + RVA_STEP, if says { step as f32 } else { (1.0 / fps) as f32 });
                // They are not counted just when he moves.
                let when = time.look(base, 1000 + ms, 50 + (frame + n as f64 % 3.0 * 0.3) as usize, is >= slower);
                let left = body.look(t.at(is as f32), when, 1000 + ms, Whose::Others, |_, _| None, |_| false, None);
                (!left.is_empty()).then_some(is)
            });
            let first = first.unwrap();
            assert!(first > down - 0.02 && first < down + 0.3, "{n}, {fps} fps, {:?}, {slower}: down after {down} s, there after {first}", (t.high, t.speed));
        }
    }

    /// The small picture with these lines, so long after they were left (a part of their time).
    fn drawn(lines: impl Iterator<Item = Line>, used: f32) -> Sheet {
        let lines: Vec<Line> = lines.collect();
        let last = lines.iter().map(|l| l.at).max().unwrap_or(0);
        let mut s = Sheet::new([0.0; 2], NEAR_SIDE, 0.0, 60_000, last + (60_000.0 * used) as u64);
        s.draw_all(lines.into_iter(), &[]);
        s
    }

    /// How deep the snow is pressed at a place, as the pass has it (0 to 1): smooth between nine points.
    fn deep(s: &Sheet, p: [f32; 2]) -> f32 {
        let at = [(p[0] - s.from[0]) / super::super::STEP, (s.from[1] + s.span() - p[1]) / super::super::STEP];
        let part = |v: f32| {
            let d = v.fract() - 0.5;
            [(0.5 - d).powi(2) * 0.5, 0.75 - d * d, (0.5 + d).powi(2) * 0.5]
        };
        let (u, v) = (part(at[0]), part(at[1]));
        (0..9).map(|n| u[n % 3] * v[n / 3] * (1.0 - f32::from(s.fine[(at[1] as usize + n / 3 - 1) * s.side + at[0] as usize + n % 3 - 1] >> 11) / 31.0)).sum()
    }

    /// Where one lay it is to be seen that it was a man: his head and his limbs lie apart from his trunk, and that is
    /// the deepest of him. At the end of its time nothing is left of it.
    #[test]
    fn a_body_has_a_head_and_limbs() {
        use bodies::tests::{back, on_his_side, still, turned};
        for turn in [0.0, 0.4, 1.0, 2.3, 4.0] {
            let to = |x: f32, y: f32| [x * f32::cos(turn) - y * f32::sin(turn) + 3.0, x * f32::sin(turn) + y * f32::cos(turn) - 2.0];
            let look = |j: bodies::Joints, used: f32, at: &[(f32, f32)]| -> Vec<f32> {
                let s = drawn(still(turned(&j, turn, [3.0, -2.0, 0.0])).into_iter(), used);
                at.iter().map(|&(x, y)| deep(&s, to(x, y))).collect()
            };
            // Beside his neck, between his shins, between an arm and his side.
            let apart = look(back(0.9), 0.0, &[(0.2, 0.7), (-0.2, 0.7), (0.015, -0.62), (0.36, 0.08), (-0.36, 0.08), (0.4, -0.4)]);
            assert!(apart.iter().all(|v| *v < SEEN + 0.03), "{turn}: {apart:?}");
            // Chest, belly and hips; head, thighs, calves, arms and hands.
            let trunk = [(0.0, 0.35), (0.0, 0.2), (0.0, -0.04)];
            let more = [(0.0, 0.67), (-0.11, -0.25), (0.12, -0.25), (-0.14, -0.67), (0.17, -0.67), (0.29, 0.38), (-0.29, 0.38), (0.51, 0.24), (-0.51, 0.24), (0.67, 0.17)];
            let (t, m) = (look(back(0.9), 0.0, &trunk), look(back(0.9), 0.0, &more));
            assert!(t.iter().all(|v| *v > 0.75) && m.iter().all(|v| *v > 0.42 && *v < 0.7), "{turn}: {t:?} {m:?}");
            let gone = [look(back(0.9), 0.99, &trunk), look(back(0.9), 0.99, &more)];
            assert!(gone.iter().flatten().all(|v| *v < SEEN + 0.06), "{gone:?}");
            let side = look(on_his_side(), 0.0, &[(0.01, 0.2), (0.06, 0.69), (0.12, -0.22), (0.3, 0.37), (-0.25, 0.2), (0.4, -0.25)]);
            assert!(side[..4].iter().all(|v| *v > 0.42) && side[4..].iter().all(|v| *v < SEEN), "{turn}: {side:?}");
        }
    }

    /// Throws with a known way: how he lies in the end, turned so.
    fn throws() -> [(&'static str, bodies::tests::Throw); 4] {
        use bodies::tests::{Throw, back, on_his_side, turned};
        let to = |j: bodies::Joints, turn: f32| turned(&j, turn, [0.0; 3]);
        [
            ("side", Throw { high: 1.2, speed: [5.0, 1.0], spins: 4.0, slows: 7.0, lies: to(on_his_side(), 1.2) }),
            ("back", Throw { high: 1.0, speed: [3.0, 0.5], spins: 3.0, slows: 7.0, lies: to(back(1.15), -0.5) }),
            ("slides", Throw { high: 0.5, speed: [6.0, 0.0], spins: 2.0, slows: 6.0, lies: to(back(0.8), 1.45) }),
            ("ahead", Throw { high: 0.5, speed: [6.0, 0.0], spins: 0.0, slows: 6.0, lies: to(back(2.4), -1.35) }),
        ]
    }

    /// Where he slid the snow is brushed over, all along his way and not in steps, and where he came to lie he is
    /// pressed in.
    #[test]
    fn he_presses_deeper_where_he_comes_to_lie() {
        for (name, t) in throws() {
            let ([down, stops], all) = (t.times(), falls(&|s| t.at(s), t.times()[1] + 1.0));
            let s = drawn(all.iter().map(|l| l.1), 0.0);
            let trunk = |s: f32| {
                let j = t.at(s);
                [0, 1].map(|k| (j[7][k] + j[8][k] + j[11][k] + j[12][k]) * 0.25)
            };
            let ends = trunk(stops);
            assert!(deep(&s, ends) > if name == "side" { 0.65 } else { 0.75 }, "{name}: {}", deep(&s, ends));
            let way: Vec<f32> = (0..400).map(|i| trunk(down + (stops - down) * i as f32 / 400.0)).filter(|p| p[0] > trunk(down + 0.2)[0] && p[0] < ends[0] - 1.35).map(|p| deep(&s, p)).collect();
            if way.is_empty() {
                continue;
            }
            let mean = way.iter().sum::<f32>() / way.len() as f32;
            assert!((0.33..0.53).contains(&mean) && way.iter().all(|v| (0.2..0.6).contains(v)) && way.windows(2).all(|w| (w[0] - w[1]).abs() < 0.08), "{name}: {mean} {way:?}");
        }
    }

    /// Pictures of what one leaves who is thrown: all of it, and what there was of it while he still was half a metre up
    /// (a quarter, where he began there).
    #[test]
    #[ignore = "writes pictures"]
    fn bodies_in_the_snow_to_look_at() {
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        for (name, t) in throws() {
            let all = falls(&|s| t.at(s), t.times()[1] + 1.0);
            // So far above the ground is the lowest of him then.
            let up = |s: f32| t.high + t.speed[1] * s - 4.905 * s * s;
            let half = (0..1000).map(|i| i as f32 * 0.001).find(|&s| up(s + 0.001) < up(s) && up(s) < if t.high > 0.5 { 0.5 } else { 0.25 }).unwrap();
            for (which, till) in [("", f32::MAX), ("_up", half)] {
                let s = drawn(all.iter().filter(|l| l.0 <= till).map(|l| l.1), 0.0);
                std::fs::write(format!("{dir}/{name}{which}.565"), s.fine.iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
                let (n, first) = (all.iter().filter(|l| l.0 <= till).count(), all.first().map_or(0.0, |l| l.0));
                println!("{name}{which}: {n} lines till {till} s of {}, the first after {first} s; down after {} s, from {:?}", all.len(), t.times()[0], s.from);
            }
        }
    }

    /// The game's own time goes as slowly as its frames say, but never faster than ever, and as ever if they say nothing.
    #[test]
    fn bodies_fall_by_the_games_time() {
        use super::super::super::there;
        let base = 0x5100_0000;
        let goes = |step: Option<f32>, fps: f64, dead: bool| {
            let mut time = Time::default();
            step.into_iter().for_each(|s| there(base + RVA_STEP, s));
            let all: Vec<f64> = (0..100).map(|i| time.look(base, 5000 + i * 40, 700 + (i as f64 * 0.04 * fps) as usize, dead)).collect();
            assert!(all.windows(2).all(|w| w[1] >= w[0] && w[1] - w[0] < 0.0401));
            (all[99] - all[20]) / (79.0 * 0.04)
        };
        assert!((goes(None, 60.0, false) - 1.0).abs() < 1e-6 && (goes(Some(1.0 / 60.0), 0.0, false) - 1.0).abs() < 1e-6);
        assert!([0.0, 3.0, f32::NAN].iter().all(|s| (goes(Some(*s), 60.0, false) - 1.0).abs() < 1e-6));
        assert!([30.0f64, 60.0, 144.0].iter().all(|fps| (0.8..=1.0).contains(&goes(Some((1.0 / fps) as f32), *fps, false))));
        assert!((goes(Some(1.0 / 60.0), 120.0, false) - 1.0).abs() < 1e-6);
        for dead in [false, true] {
            assert!((goes(Some(0.25 / 60.0), 60.0, dead) - 0.25).abs() < 0.01 && (goes(Some(0.1 / 30.0), 30.0, dead) - 0.1).abs() < 0.01);
        }
        assert!((goes(Some(1.0 / 60.0), 60.0, true) - 0.15).abs() < 0.01 && (goes(None, 60.0, true) - 0.15).abs() < 0.01);
    }

    /// A walker's shoes come one after the other, each where its foot stands and as long as that is, and point
    /// where its toes do; without those a little outwards. The middle of each lies ahead of the ankle.
    #[test]
    fn a_shoe_lies_as_its_foot_does() {
        use super::super::super::there;
        let [entity, skeleton, all, frame] = [0x1100_0000usize, 0x2100_0000, 0x3100_0000, 0x4100_0000];
        there(skeleton, [0u32; 0x77]);
        there(skeleton, [all, frame]);
        there(skeleton + 0x1D4, [8u32; 2]);
        there(frame, [[1.0f32, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0; 4]]);
        (0..8).for_each(|i| there(all + 8 * 0x60 + 0x30 + i * 2, i as i16));
        // He goes north, 1.4 m a second, and each foot stands for half a second of each. So far to the left the toes are turned.
        let walks = |toes: Option<[f32; 2]>, long: f32| {
            let mut f = Feet::default();
            let feet = std::array::from_fn(|_| Foot { at: [f32::NAN; 3], print: None });
            f.people.insert(entity, Person { state: None, skeleton: Some(skeleton), bones: [Some(0), Some(1), None, None, None, None], toes: toes.map_or([None; 2], |_| [Some(6), Some(7)]), animal: false, hips: 1.0, fall: None, down: None, n: 0, more: None, body: Body::default(), touch: Touch::default(), fingers: None, rest: Rest::new(1000), way: 0.0, left: false, large: None, feet, place: [40.0, -7.0, 13.3], when: 1000, there: true });
            f.next_look_for = u64::MAX;
            let mut out = Vec::new();
            for i in 1..150 {
                let t = i as f32 * 0.04;
                let y = 1.4 * t - 7.0;
                there(entity + 0x50, [[0.0f32, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [40.0, y, 13.3, 0.0]]);
                for (foot, side) in [(0, -0.1), (1, 0.1)] {
                    let (step, of) = ((t + 0.5 * foot as f32).floor(), (t + 0.5 * foot as f32).fract());
                    let swings = ((of - 0.5) * 2.0).max(0.0);
                    let at = [40.0 + side, 1.4 * (step - 0.5 * foot as f32 + swings) - 6.65, 12.38 + (swings * std::f32::consts::PI).sin() * 0.2];
                    there(all + (8 + foot) * 0x30 + 0x40, at);
                    if let Some(turn) = toes {
                        let (sin, cos) = turn[foot].sin_cos();
                        there(all + (8 + 6 + foot) * 0x30 + 0x40, [at[0] - sin * long, at[1] + cos * long, at[2] - 0.05]);
                    }
                }
                out.extend(f.follow(0x5000_0000, [40.0, -7.0, 14.0], 1000 + i * LOOK, 0, |_| false, |_| false, |_, _| None));
            }
            out
        };
        for (toes, long, turned, large) in [(Some([0.3, 0.05]), 0.15, [0.3, 0.05], true), (Some([0.2, -0.2]), 0.12, [0.2, -0.2], false), (None, 0.0, [OUTWARDS, -OUTWARDS], true), (Some([0.4, 0.4]), 0.02, [OUTWARDS, -OUTWARDS], true)] {
            let l = walks(toes, long);
            assert!(l.len() >= 10 && l.windows(2).all(|w| w[0].tread[0] ^ w[1].tread[0] == RIGHT), "{l:?}");
            for l in &l {
                let (right, d) = (l.tread[0] & RIGHT != 0, [l.b[0] - l.a[0], l.b[1] - l.a[1]]);
                assert!(l.is_sole() && l.tread[0] & !RIGHT == SOLE && is_large(l.tread[1]) == large, "{l:?}");
                assert!((-d[0].atan2(d[1]) - turned[usize::from(right)]).abs() < 0.01, "{l:?}");
                // The ankle is so far behind the middle, to the side of the foot.
                let back = super::super::soles::long(l.tread[1]) * (0.5 - HEEL);
                let ankle = [0, 1].map(|i| (l.a[i] + l.b[i]) * 0.5 - d[i] / 0.14 * back);
                assert!((ankle[0] - 40.0 - if right { 0.1 } else { -0.1 }).abs() < 0.002 && ((ankle[1] + 6.65) / 0.7 - ((ankle[1] + 6.65) / 0.7).round()).abs() < 0.01, "{ankle:?}");
            }
        }
    }

    #[test]
    fn a_path_forms_where_many_walk() {
        let mut worn = HashMap::new();
        assert_eq!((0..3).map(|i| wear(&mut worn, [1.1, 2.1], i * 100)).fold(0.0, f32::max), 0.0);
        let many = (0..40).map(|i| wear(&mut worn, [1.2, 2.2], 1000 + i * 100)).fold(0.0, f32::max);
        assert_eq!(many, MOST);
        assert_eq!(wear(&mut worn, [9.0, 2.2], 5000), 0.0);
        assert_eq!(wear(&mut worn, [1.2, 2.2], 2_000_000), 0.0); // long ago
    }
}
