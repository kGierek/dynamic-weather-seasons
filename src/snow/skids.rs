//! The game's own marks of tyres, of those that slide and of those that roll over soft ground, are drawn over the snow,
//! however much of it lies there. Each wheel lays them piece by piece, and every piece goes through one function of the
//! game's, on several of its threads. The hook here asks how much snow lies at the place: all of it, and no piece is laid;
//! some, and it is laid that much fainter; none, as in the hollow of a wheel that spun, and it is the game's.
//!
//! What is gone of the snow the worker says for each point of the small picture ([`Told::tell`]). Beyond that, and where
//! nothing is said, all of it lies. That is so below a canopy and a bridge, too: the pass that draws the snow leaves out
//! only what belongs to an interior, by a bit of the stencil (0x40), as a tunnel, a garage and a shop. So all that is asked
//! of a wheel is whether its vehicle is in one, by the function the game itself asks for each wheel just before, to keep
//! the ground in there dry. What wheels throw up goes by the same question ([`below`], [`super::spray`]).
//!
//! Where a piece was laid on ground without snow is told to the worker ([`Told::laid`]): once new snow lies there the mark
//! is under it ([`super::rubber`]).

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};

use super::builder::fnv1a;
use super::{BASE, rd};

/// Goes on with a trail on the ground by one piece. (the piece)
const RVA_PIECE: usize = 0x105_FDB0;
/// Whether a vehicle is in an interior. (the vehicle)
pub(super) const RVA_INSIDE: usize = 0x515_D960;
/// Code of the game's as it is known: (where, from which byte on, how many, their hash). The first bytes of a function are left
/// out, as whoever hooked it before has a jump there.
pub(super) type Code = (usize, usize, usize, u64);
/// How each of them begins, and the place where a piece of a tyre's mark is put together.
const CODE: [Code; 3] =
    [(RVA_PIECE, 16, 48, 0x2138_589B_86D0_BDC9), (RVA_INSIDE, 16, 49, 0x9210_C75D_6C66_6D3D), (0x105_F8DF, 0, 24, 0x9B70_32DB_6896_DD3F)];
/// What a piece has: where it is, which wheel's (one more for the second of two tyres side by side), which kind of trail,
/// and its colour, with how strong it is in the highest byte. The first two kinds are those of tyres, and no other
/// caller asks for them.
const WHEEL: usize = 0xB8;
const KIND: usize = 0xC0;
const COLOUR: usize = 0xFC;
const TYRES: u32 = 2;
/// The vehicle of a wheel.
pub(super) const VEHICLE: usize = 0x1160;

/// The small picture's points on its side, and how far they are apart (m).
const SIDE: usize = super::tracks::NEAR_SIDE;
const STEP: f32 = super::tracks::STEP;
/// From this part of the snow gone on a mark is seen, and from this much on it is as strong as the game has it.
const SHOWS: [f32; 2] = [0.25, 0.55];
/// Fainter than this (of 255) nothing is laid.
const FAINTEST: u32 = 6;
/// What the snow is like is said this often (ms), and what became of the pieces at most so often.
const TELLS: u64 = 100;
const SAYS: u64 = 60_000;

static ORIG: AtomicUsize = AtomicUsize::new(0);
static HOOKED: AtomicBool = AtomicBool::new(false);

/// What is known of the snow: none lies, all of it does, or as much as the points say.
const NONE: u8 = 0;
const ALL: u8 = 1;
const SAID: u8 = 2;
static LIES: AtomicU8 = AtomicU8::new(NONE);
/// How much of it is gone at each point (of 255): a point of the ground has its place by where it is, over and over again,
/// so nothing moves as the picture does. And the point at the picture's south-west corner.
static GONE: [AtomicU8; SIDE * SIDE] = [const { AtomicU8::new(0) }; SIDE * SIDE];
/// And how much less of it lies loose there than where it fell and nobody drove (of 255); and how pressed what is left of it is.
static LESS: [AtomicU8; SIDE * SIDE] = [const { AtomicU8::new(0) }; SIDE * SIDE];
static PRESSED: [AtomicU8; SIDE * SIDE] = [const { AtomicU8::new(0) }; SIDE * SIDE];
static FROM: AtomicU64 = AtomicU64::new(0);

/// Where pieces were laid on ground without snow, the last so many of them, each in one number ([`packed`]).
const KEPT: usize = 512;
static LAID: [AtomicU64; KEPT] = [const { AtomicU64::new(0) }; KEPT];
static NEXT: AtomicUsize = AtomicUsize::new(0);
/// How many pieces were kept off, laid where there is no snow, and laid indoors.
static MANY: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// A place as a number: to an eighth of a metre.
fn packed(p: [f32; 3]) -> u64 {
    let [x, y, z] = [(p[0], 65_536.0), (p[1], 65_536.0), (p[2], 4096.0)].map(|(v, by)| ((v + by) * 8.0).max(0.0) as u64);
    1 << 63 | z.min(0xFFFF) << 40 | y.min(0xF_FFFF) << 20 | x.min(0xF_FFFF)
}

fn unpacked(v: u64) -> Option<[f32; 3]> {
    let of = |v: u64, by: f32| (v as f32 + 0.5) / 8.0 - by;
    (v != 0).then(|| [of(v & 0xF_FFFF, 65_536.0), of(v >> 20 & 0xF_FFFF, 65_536.0), of(v >> 40 & 0xFFFF, 4096.0)])
}

/// Which place of [`GONE`] a point of the ground has, by its number east and north.
fn place(x: i64, y: i64) -> usize {
    y.rem_euclid(SIDE as i64) as usize * SIDE + x.rem_euclid(SIDE as i64) as usize
}

/// The first of the points about a place that count there, and how far it is past that one; none where the picture does not say anything.
fn points(p: [f32; 2]) -> Option<([i64; 2], [f32; 2])> {
    if LIES.load(Ordering::Acquire) != SAID || !p.iter().all(|v| v.abs() < 1.0e5) {
        return None;
    }
    let from = FROM.load(Ordering::Acquire);
    let from = [from as u32 as i32, (from >> 32) as u32 as i32].map(i64::from);
    let at = p.map(|v| v / STEP - 1.5);
    let first = at.map(|v| v.floor() as i64);
    (0..2).all(|i| (0..SIDE as i64 - 3).contains(&(first[i] - from[i]))).then(|| (first, at.map(|v| v - v.floor())))
}

/// Whether anything says how much of the snow is gone at a place: farther off than the small picture goes all of it is taken to lie.
pub(super) fn is_told(at: [f32; 3]) -> bool {
    points([at[0], at[1]]).is_some()
}

/// What one of these says about a place (of 1): over three points each way, about as wide as a tyre, and with a part of the
/// outermost ones, so that it changes evenly from place to place.
fn about(says: &[AtomicU8; SIDE * SIDE], p: [f32; 2]) -> f32 {
    let Some((first, part)) = points(p) else { return 0.0 };
    let by = part.map(|f| [1.0 - f, 1.0, 1.0, f]);
    let all = (0..16).map(|i| f32::from(says[place(first[0] + i % 4, first[1] + i / 4)].load(Ordering::Relaxed)) * by[0][i as usize % 4] * by[1][i as usize / 4]);
    all.sum::<f32>() / (9.0 * 255.0)
}

/// How much of the snow lies loose about a place, of what lies where nobody drove (1): farther off than the small picture goes all of it.
pub(super) fn loose(at: [f32; 3]) -> f32 {
    1.0 - about(&LESS, [at[0], at[1]])
}

/// How pressed the snow is about a place (of 1), where some is left: farther off than the small picture goes it is not.
pub(super) fn pressed(at: [f32; 3]) -> f32 {
    about(&PRESSED, [at[0], at[1]]).min(1.0)
}

/// What a wheel stands on, as far as the snow goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Below {
    /// No snow lies anywhere.
    Bare,
    /// The vehicle is in an interior, where none lies whatever there is outside.
    Indoors,
    /// Snow, and so much of the ground is seen as it is gone there: from 0, all of it lies, to 1, none is left.
    Snow(f32),
}

impl Below {
    /// Whether snow lies there and nothing is seen of the ground.
    pub(super) fn is_white(self) -> bool {
        matches!(self, Below::Snow(by) if by <= 0.0)
    }
}

/// What is below a wheel at a place. `inside`: whether its vehicle is in an interior, asked only where that matters. No lock
/// is taken and nothing is allocated: the game's threads ask for each wheel.
pub(super) fn below(at: [f32; 3], inside: impl FnOnce() -> bool) -> Below {
    if LIES.load(Ordering::Acquire) == NONE {
        return Below::Bare;
    }
    let by = ((about(&GONE, [at[0], at[1]]) - SHOWS[0]) / (SHOWS[1] - SHOWS[0])).clamp(0.0, 1.0);
    if by < 1.0 && inside() { Below::Indoors } else { Below::Snow(by) }
}

/// Whether a vehicle is in an interior, by the game's own function. It only looks that up.
///
/// # Safety
/// [`known`] found that function ([`RVA_INSIDE`]) as it is known, and `vehicle` is one that is there, or 0.
pub(super) unsafe fn is_inside(vehicle: usize) -> bool {
    // SAFETY: a function that takes a vehicle, and only reads.
    let inside: unsafe extern "C" fn(usize) -> u8 = unsafe { std::mem::transmute(BASE.load(Ordering::Acquire) + RVA_INSIDE) };
    vehicle != 0 && unsafe { inside(vehicle) } != 0
}

/// How strong a piece there is to be, of 1. `inside`: whether its vehicle is in an interior.
fn strength(at: [f32; 3], inside: impl FnOnce() -> bool) -> f32 {
    let by = match below(at, inside) {
        Below::Bare => return 1.0,
        Below::Indoors => {
            MANY[2].fetch_add(1, Ordering::Relaxed);
            return 1.0;
        }
        Below::Snow(by) => by,
    };
    MANY[usize::from(by > 0.0)].fetch_add(1, Ordering::Relaxed);
    if by > 0.0 {
        LAID[NEXT.fetch_add(1, Ordering::Relaxed) % KEPT].store(packed(at), Ordering::Release);
    }
    by
}

/// A colour that much fainter; none where nothing would be seen of it.
fn fainter(colour: u32, by: f32) -> Option<u32> {
    let strong = ((colour >> 24) as f32 * by) as u32;
    (strong >= FAINTEST.min(colour >> 24)).then_some(colour & 0xFF_FFFF | strong << 24)
}

/// In place of the game's. No lock is taken here and nothing is allocated: its threads come here for each wheel.
unsafe extern "C" fn my_piece(piece: usize) -> usize {
    // SAFETY: the original has the same signature, and is called with what came. The piece is the game's, whole and
    // writable, and its wheel one that is being looked at.
    unsafe {
        let orig: unsafe extern "C" fn(usize) -> usize = std::mem::transmute(ORIG.load(Ordering::Acquire));
        if *((piece + KIND) as *const u32) >= TYRES {
            return orig(piece);
        }
        let inside = || is_inside(*(((*((piece + WHEEL) as *const usize) & !0xF) + VEHICLE) as *const usize));
        let by = strength(*(piece as *const [f32; 3]), inside);
        if by >= 1.0 {
            return orig(piece);
        }
        let colour = (piece + COLOUR) as *mut u32;
        let was = *colour;
        let Some(to) = fainter(was, by).filter(|_| by > 0.0) else { return 0 };
        // The same one is used again for the second of two tyres.
        *colour = to;
        let out = orig(piece);
        *colour = was;
        out
    }
}

/// How a function that is to be hooked may begin: with a register it saves (r12 to r15, or rsi), or with the jump of whoever hooked it
/// before.
const BEGINS: [u8; 3] = [0x41, 0x56, 0xE9];

/// Whether all of `code` is there as it is known. The first is the function that is to be hooked.
pub(super) fn known(base: usize, code: &[Code]) -> bool {
    let same = |&(at, from, many, hash): &Code| {
        let mut is = vec![0u8; many];
        super::rd_all(base + at + from, &mut is) && fnv1a(&is) == hash
    };
    code.iter().all(same) && code.first().and_then(|c| rd::<u8>(base + c.0)).is_some_and(|b| BEGINS.contains(&b))
}

/// Hooks the first function of `code`, if all of that is as it is known. `orig` has what is to be called for the original
/// before the hook is on.
///
/// # Safety
/// `hook` has the function's signature and is never unloaded.
pub(super) unsafe fn put_in(base: usize, code: &[Code], hook: usize, orig: &AtomicUsize) -> Result<(), String> {
    if !known(base, code) {
        return Err("other code".to_owned());
    }
    let at = base + code[0].0;
    // SAFETY: a whole function with the hook's signature, whose first instructions the jump replaces.
    unsafe {
        orig.store(crate::loader::create(at, hook)?, Ordering::Release);
        crate::loader::enable(&[at])
    }
}

/// Puts the hook in, at the start: it holds the game up for a moment.
pub(super) fn hook(base: usize) {
    // SAFETY: of the same signature, and a part of this library, which stays.
    let done = unsafe { put_in(base, &CODE, my_piece as *const () as usize, &ORIG) };
    HOOKED.store(done.is_ok(), Ordering::Release);
    match done {
        Ok(()) => tracing::info!("snow: the game's marks of tyres are kept off the snow"),
        Err(e) => tracing::warn!("snow: the game's marks of tyres are laid on the snow, and only removed later where the player's wheels slid: {e}"),
    }
}

/// Whether the hook is in.
pub(super) fn hooked() -> bool {
    HOOKED.load(Ordering::Acquire)
}

/// What the worker keeps of what it told.
#[derive(Default)]
pub(super) struct Told {
    next: u64,
    /// The point at the corner of the picture told last, and in which blocks of 4 x 4 points something is gone.
    from: Option<[i64; 2]>,
    any: Vec<bool>,
    /// Up to where the places of [`LAID`] were read.
    read: usize,
    /// When what became of the pieces was said last, and how many there were by then.
    said: u64,
    were: [u64; 3],
}

impl Told {
    /// No snow lies.
    pub(super) fn none(&mut self) {
        LIES.store(NONE, Ordering::Release);
        self.next = 0;
    }

    /// Snow lies on all there is, as nothing says where it does not.
    pub(super) fn all(&mut self) {
        LIES.store(ALL, Ordering::Release);
    }

    /// Snow lies but where the picture says. `from`: its south-west corner, in points; `marked`: in which of its blocks
    /// anything was drawn, from the north-west on, and `others`: which of them may have other points than when this was told last, or lie elsewhere: only
    /// these are looked at, and are not among them after that; `gone`: how much is gone at one of its points, how much less lies loose there, and how pressed what is
    /// left is (of 255).
    pub(super) fn tell(&mut self, now: u64, from: [i64; 2], marked: &[bool], others: &mut [bool], gone: impl Fn(usize) -> [u8; 3]) {
        const ROW: usize = SIDE / 4;
        if marked.len() != ROW * ROW || others.len() != ROW * ROW {
            return self.all();
        }
        if now < self.next && self.from == Some(from) {
            return;
        }
        self.next = now + TELLS;
        // Its blocks lie elsewhere among the points as a new picture is begun.
        if self.from.is_none_or(|was| (0..2).any(|i| (was[i] - from[i]).rem_euclid(4) != 0)) {
            GONE.iter().chain(&LESS).chain(&PRESSED).for_each(|g| g.store(0, Ordering::Relaxed));
            self.any = vec![false; ROW * ROW];
            others.fill(true);
        }
        self.from = Some(from);
        for (i, &marked) in marked.iter().enumerate() {
            if !std::mem::take(&mut others[i]) {
                continue;
            }
            let (x, y) = (from[0] + (i % ROW * 4) as i64, from[1] + (SIDE - 4 - i / ROW * 4) as i64);
            let had = &mut self.any[y.div_euclid(4).rem_euclid(ROW as i64) as usize * ROW + x.div_euclid(4).rem_euclid(ROW as i64) as usize];
            if !marked && !*had {
                continue;
            }
            *had = false;
            for k in 0..16 {
                let of = (i / ROW * 4 + k / 4) * SIDE + i % ROW * 4 + k % 4;
                let its = if marked { gone(of) } else { [0; 3] };
                *had |= its != [0; 3];
                let to = place(x + (k % 4) as i64, y + 3 - (k / 4) as i64);
                [&GONE, &LESS, &PRESSED].into_iter().zip(its).for_each(|(all, v)| all[to].store(v, Ordering::Relaxed));
            }
        }
        FROM.store(u64::from(from[0] as i32 as u32) | u64::from(from[1] as i32 as u32) << 32, Ordering::Release);
        LIES.store(SAID, Ordering::Release);
    }

    /// Where pieces were laid on ground without snow since this was last asked.
    pub(super) fn laid(&mut self) -> impl Iterator<Item = [f32; 3]> + use<> {
        let to = NEXT.load(Ordering::Acquire);
        let from = std::mem::replace(&mut self.read, to).max(to.saturating_sub(KEPT));
        (from..to).filter_map(|i| unpacked(LAID[i % KEPT].load(Ordering::Acquire)))
    }

    /// Says now and then what became of the pieces, if there were any.
    pub(super) fn says(&mut self, now: u64) {
        let many = MANY.each_ref().map(|m| m.load(Ordering::Relaxed));
        if many == self.were || self.said != 0 && now < self.said + SAYS {
            return;
        }
        let [off, laid, inside] = [0, 1, 2].map(|i| many[i] - self.were[i]);
        tracing::info!("snow: the game's marks of tyres: {off} pieces kept off the snow, {laid} laid where it is gone, {inside} indoors");
        (self.said, self.were) = (now.max(1), many);
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::sync::{Mutex, MutexGuard};

    use super::*;

    /// All here is one for the whole program.
    static ONE: Mutex<()> = Mutex::new(());
    pub(in super::super) fn alone() -> MutexGuard<'static, ()> {
        ONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// How strong a piece would be laid there, outdoors.
    pub(in super::super) fn laid_at(p: [f32; 2]) -> f32 {
        strength([p[0], p[1], 3.0], || false)
    }

    /// All that is known by now of each point: how much of the snow is gone, how much less lies loose, and how pressed the rest is.
    pub(in super::super) fn map() -> Vec<[u8; 3]> {
        (0..SIDE * SIDE).map(|i| [&GONE, &LESS, &PRESSED].map(|v| v[i].load(Ordering::Relaxed))).collect()
    }

    const ROW: usize = SIDE / 4;
    /// A picture with its middle about there, in which the snow is gone as `f` says (east and north, m).
    pub(in super::super) fn told(t: &mut Told, now: u64, mid: [f32; 2], f: impl Fn(f32, f32) -> f32) {
        told_loose(t, now, mid, |x, y| [f(x, y), 0.0, 0.0]);
    }

    /// The same, and how much less lies loose there and how pressed the rest is.
    pub(in super::super) fn told_loose(t: &mut Told, now: u64, mid: [f32; 2], f: impl Fn(f32, f32) -> [f32; 3]) {
        let from = mid.map(|v| (v / STEP).round() as i64 - SIDE as i64 / 2);
        let of = |i: usize| f((from[0] as f32 + (i % SIDE) as f32 + 0.5) * STEP, (from[1] as f32 + (SIDE - 1 - i / SIDE) as f32 + 0.5) * STEP);
        let any = |b: usize| (0..16).any(|k| of((b / ROW * 4 + k / 4) * SIDE + b % ROW * 4 + k % 4) != [0.0; 3]);
        let marked: Vec<bool> = (0..ROW * ROW).map(any).collect();
        t.tell(now, from, &marked, &mut vec![true; ROW * ROW], |i| of(i).map(|v| (v * 255.0) as u8));
    }

    #[test]
    fn a_mark_is_laid_only_where_the_snow_is_gone() {
        let _one = alone();
        let mut t = Told::default();
        t.none();
        assert_eq!(strength([5.0, 5.0, 0.0], || unreachable!()), 1.0); // none lies: nobody is asked
        t.all();
        assert_eq!(laid_at([5.0, 5.0]), 0.0);
        // The hollow of a wheel along x, 0.3 m wide, with three quarters of the snow gone and sides of 0.12 m.
        let hollow = |x: f32, y: f32| if (90.0..110.0).contains(&x) { 0.75 * (1.0 - (y.abs() - 0.15) / 0.12).clamp(0.0, 1.0) } else { 0.0 };
        told(&mut t, 1000, [100.0, 0.0], hollow);
        assert_eq!([100.0, 95.3, 108.7].map(|x| laid_at([x, 0.0])), [1.0; 3]);
        assert_eq!([[100.0, 1.0], [80.0, 0.0], [100.0, -0.6]].map(laid_at), [0.0; 3]);
        // From the one to the other it gets fainter bit by bit.
        let beside: Vec<f32> = (0..=40).map(|i| laid_at([100.0, i as f32 * 0.0125])).collect();
        assert!(beside.windows(2).all(|w| w[1] <= w[0] + 1.0e-4 && w[0] - w[1] < 0.15) && beside.iter().any(|b| (0.1..0.9).contains(b)), "{beside:?}");
        // Beyond the picture all of it lies.
        assert_eq!([[100.0 + 59.95, 0.0], [300.0, 0.0], [f32::NAN, 0.0], [1.0e30, 0.0]].map(laid_at), [0.0; 4]);
    }

    /// The picture goes along with the camera, and what new snow covered is snow again.
    #[test]
    fn it_follows_the_picture() {
        let _one = alone();
        let mut t = Told::default();
        let bare = |x: f32, y: f32| f32::from((x - 20.0).hypot(y + 30.0) < 2.0);
        for (n, mid) in [[0.0, 0.0], [23.4375, 0.0], [23.4375, -46.875], [23.5546875, -46.875], [-20.0, -30.0]].into_iter().enumerate() {
            told(&mut t, 1000 + n as u64 * 1000, mid, bare);
            assert_eq!([[20.0, -30.0], [21.2, -30.9], [24.0, -30.0], [20.0, -26.0]].map(laid_at), [1.0, 1.0, 0.0, 0.0], "{mid:?}");
            // As far off as the picture is wide a point has the same place.
            assert_eq!(laid_at([20.0 - SIDE as f32 * STEP, -30.0]), 0.0);
        }
        told(&mut t, 9000, [-20.0, -30.0], |_, _| 0.0);
        assert_eq!(laid_at([20.0, -30.0]), 0.0);
        assert!(GONE.iter().all(|g| g.load(Ordering::Relaxed) == 0));
    }

    /// Indoors no snow lies, whatever lies outside.
    #[test]
    fn indoors_the_marks_are_the_games() {
        let _one = alone();
        let mut t = Told::default();
        t.all();
        t.laid().for_each(drop);
        let were = MANY.each_ref().map(|m| m.load(Ordering::Relaxed));
        assert_eq!([strength([5.0, 5.0, 0.0], || true), strength([5.0, 5.0, 0.0], || false)], [1.0, 0.0]);
        assert_eq!([0, 1, 2].map(|i| MANY[i].load(Ordering::Relaxed) - were[i]), [1, 0, 1]);
        assert_eq!(t.laid().count(), 0, "no snow ever covers it there");
    }

    #[test]
    fn where_one_was_laid_is_known() {
        let _one = alone();
        let mut t = Told::default();
        told(&mut t, 1000, [0.0, 0.0], |_, _| 1.0);
        t.laid().for_each(drop);
        let at = [[-50.3, 20.7, 3.4], [0.0, 0.0, -20.0], [31.9, -44.1, 512.0]];
        at.iter().for_each(|p| assert_eq!(strength(*p, || false), 1.0));
        let laid: Vec<_> = t.laid().collect();
        assert!(laid.len() == 3 && laid.iter().flatten().zip(at.iter().flatten()).all(|(a, b)| (a - b).abs() < 0.1), "{laid:?}");
        assert_eq!(t.laid().count(), 0);
        // Of too many only the last are kept.
        (0..KEPT * 3).for_each(|_| _ = strength([1.0; 3], || false));
        assert_eq!(t.laid().count(), KEPT);
        assert!([[-7000.0, 9000.0, -150.0], [16_000.0, -16_000.0, 1900.0]].iter().all(|p| unpacked(packed(*p)).unwrap().iter().zip(p).all(|(a, b)| (a - b).abs() < 0.1)));
    }

    #[test]
    fn a_fainter_colour_keeps_its_hue() {
        assert_eq!([1.0, 0.5, 0.01].map(|by| fainter(0xC812_3456, by)), [Some(0xC812_3456), Some(0x6412_3456), None]);
        assert_eq!(fainter(0x0412_3456, 1.0), Some(0x0412_3456)); // as faint as the game has it
    }

    /// What the game's function was called with: the kind of the trail, and the colour it saw.
    static CALLED: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());
    static INDOORS: AtomicBool = AtomicBool::new(false);
    unsafe extern "C" fn games(piece: usize) -> usize {
        // SAFETY: the pieces of the test below.
        CALLED.lock().unwrap().push(unsafe { (*((piece + KIND) as *const u32), *((piece + COLOUR) as *const u32)) });
        7
    }
    unsafe extern "C" fn inside(vehicle: usize) -> u8 {
        assert_eq!(vehicle, 0x1234_5670);
        u8::from(INDOORS.load(Ordering::Relaxed))
    }

    /// The hook itself, with a piece as the game makes it: only marks of tyres are asked about, and what it fades has its colour
    /// again after that.
    #[test]
    fn the_game_gets_what_is_left_of_a_piece() {
        let _one = alone();
        let was = BASE.swap(inside as *const () as usize - RVA_INSIDE, Ordering::AcqRel);
        ORIG.store(games as *const () as usize, Ordering::Release);
        #[repr(align(16))]
        struct Bytes([u8; 0x1200]);
        let (mut wheel, mut piece) = (Bytes([0; 0x1200]), Bytes([0; 0x1200]));
        wheel.0[VEHICLE..VEHICLE + 8].copy_from_slice(&0x1234_5670usize.to_ne_bytes());
        let mut t = Told::default();
        // Bare to the west of 0, and from there on over 1 m less and less.
        told(&mut t, 1000, [0.0, 0.0], |x, _| (1.0 - x).clamp(0.0, 1.0));
        let mut goes = |x: f32, kind: u32, twin: usize, indoors: bool| {
            INDOORS.store(indoors, Ordering::Relaxed);
            piece.0[..12].copy_from_slice([x, 0.0, 5.0].map(f32::to_ne_bytes).as_flattened());
            piece.0[WHEEL..WHEEL + 8].copy_from_slice(&(wheel.0.as_ptr() as usize + twin).to_ne_bytes());
            piece.0[KIND..KIND + 4].copy_from_slice(&kind.to_ne_bytes());
            piece.0[COLOUR..COLOUR + 4].copy_from_slice(&0x8011_2233u32.to_ne_bytes());
            // SAFETY: as the game calls it: a piece that is whole, of a wheel that has a vehicle.
            unsafe { my_piece(piece.0.as_mut_ptr() as usize) };
            assert_eq!(piece.0[COLOUR..COLOUR + 4], 0x8011_2233u32.to_ne_bytes());
            std::mem::take(&mut *CALLED.lock().unwrap())
        };
        // Other trails are the game's wherever they are; so are marks on bare ground and indoors.
        assert_eq!(goes(20.0, 4, 0, false), [(4, 0x8011_2233)]);
        assert_eq!([goes(-20.0, 0, 0, false), goes(-20.0, 1, 1, false), goes(20.0, 1, 1, true)].concat(), [(0, 0x8011_2233), (1, 0x8011_2233), (1, 0x8011_2233)]);
        // On snow there is none, and between them it is fainter.
        assert!(goes(20.0, 0, 0, false).is_empty() && goes(20.0, 1, 1, false).is_empty());
        let half = goes(0.6, 1, 0, false);
        assert!(half.len() == 1 && half[0].1 & 0xFF_FFFF == 0x11_2233 && (0x20..0x70).contains(&(half[0].1 >> 24)), "{half:x?}");
        BASE.store(was, Ordering::Release);
    }

    /// The hook goes in only where the program is the known one, whoever has a jump at its start.
    #[test]
    fn it_knows_the_function() {
        use super::super::there;
        // `push r15`, and what follows for 64 bytes in the build this is for.
        const BASE_AT: usize = 0x7100_0000_0000;
        assert!(!known(BASE_AT, &CODE), "nothing is there");
        for first in [0x41u8, 0xE9, 0xCC] {
            for (at, from, many, _) in CODE {
                (0..from + many).for_each(|i| there(BASE_AT + at + i, 0x90u8));
            }
            there(BASE_AT + RVA_PIECE, first);
            assert!(!known(BASE_AT, &CODE), "other code");
        }
        // What is known is taken with either beginning, and with no other.
        let is = [(RVA_PIECE, 16, 48, fnv1a(&[0x90; 48]))];
        for (first, takes) in [(0x41u8, true), (0x56, true), (0xE9, true), (0xCC, false)] {
            there(BASE_AT + RVA_PIECE, first);
            assert_eq!(known(BASE_AT, &is), takes);
        }
        there(BASE_AT + RVA_PIECE + 63, 0x91u8);
        assert!(!known(BASE_AT, &is));
    }
}
