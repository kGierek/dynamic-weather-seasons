//! The pad for the menu.
//!
//! Xbox pads (and any pad a layer reads through SDL) come from ViceHook. VODKA
//! and others read PlayStation pads themselves, over HID, where ViceHook does not
//! see them: for those, the reports the layer has just read are looked at as they
//! come in (through its own imports of `ReadFile` and `GetOverlappedResultEx` or
//! `GetOverlappedResult`), and
//! while the menu has the pad its buttons are taken out of them.

use std::cell::Cell;
use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::*};

use windows_sys::Win32::Devices::HumanInterfaceDevice::{HIDD_ATTRIBUTES, HidD_GetAttributes};
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::IO::OVERLAPPED;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::w;

use crate::device;
use crate::vh::Pad;

pub(crate) const UP: u32 = 1;
pub(crate) const DOWN: u32 = 2;
pub(crate) const LEFT: u32 = 4;
pub(crate) const RIGHT: u32 = 8;
/// A or cross; B or circle.
pub(crate) const A: u32 = 16;
pub(crate) const B: u32 = 32;
pub(crate) const L1: u32 = 64;
pub(crate) const R1: u32 = 128;
pub(crate) const L3: u32 = 256;
pub(crate) const R3: u32 = 512;
/// X or square; Y or triangle.
pub(crate) const X: u32 = 1 << 10;
pub(crate) const Y: u32 = 1 << 11;
pub(crate) const L2: u32 = 1 << 12;
pub(crate) const R2: u32 = 1 << 13;
pub(crate) const SHARE: u32 = 1 << 14;
pub(crate) const OPTIONS: u32 = 1 << 15;
pub(crate) const TOUCH: u32 = 1 << 16;
/// The buttons the menu uses, and those that would open the game's own menu or its map over it.
pub(crate) const NAV: u32 = UP | DOWN | LEFT | RIGHT | A | B | X | L1 | R1 | OPTIONS | TOUCH;
/// Those of them that ViceHook can keep from the game only since 0.31.0.
const EXTRA: u32 = X | L1 | R1 | OPTIONS;
/// The combination that opens and closes the menu, as one press; and what turns its slow motion off and on.
pub(crate) const TOGGLE: u32 = 1 << 31;
pub(crate) const SLOW: u32 = 1 << 30;

/// What is held and what is pressed for something.
type Combo = (u32, u32);

/// The combinations that are looked for: what opens the menu, and what turns its slow motion off and on while it is open.
#[derive(Clone, Copy, Default)]
pub(crate) struct Combos {
    pub(crate) menu: Combo,
    pub(crate) slow: Combo,
}

impl From<Combo> for Combos {
    fn from(menu: Combo) -> Combos {
        Combos { menu, slow: (0, 0) }
    }
}

/// These two (what is held in the high half of each, what is pressed in the low one).
static COMBOS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// The menu is open: its buttons are kept from the game.
static OPEN: AtomicBool = AtomicBool::new(false);
/// When the script told that last (ms since start).
static TOLD: AtomicU64 = AtomicU64::new(0);
/// No script runs while the game's own menu is up. If nothing was told for so long (ms) nobody looks at what is pressed for the menu: all of it is
/// the game's.
const STILL: u64 = 500;
/// Presses seen on a PlayStation pad since the menu last looked.
static PRESSED: AtomicU32 = AtomicU32::new(0);
static HELD: AtomicU32 = AtomicU32::new(0);
/// What the menu keeps from the game there.
static KEPT: AtomicU32 = AtomicU32::new(0);
/// Every button held there since the menu last looked.
static SHOWN: AtomicU32 = AtomicU32::new(0);
/// When a PlayStation pad last reported (ms since start).
static SEEN: AtomicU64 = AtomicU64::new(0);

/// One pad's buttons turned into presses, the combination included.
#[derive(Clone, Copy, Default)]
struct Edges {
    last: u32,
    /// Kept from the game until let go.
    hold_back: u32,
}

impl Edges {
    /// Takes the buttons held now; returns (presses, what to keep from the game).
    fn step(&mut self, now: u32, open: bool, combos: impl Into<Combos>) -> (u32, u32) {
        let new = now & !self.last;
        let combos = combos.into();
        let whole = |(hold, press): Combo| hold | press != 0 && now & (hold | press) == hold | press && new & press != 0;
        self.last = now;
        self.hold_back &= now;
        let mut pressed = new;
        let of = [(TOGGLE, combos.menu, true), (SLOW, combos.slow, open)];
        if let Some((what, (_, press), _)) = of.into_iter().find(|of| of.2 && whole(of.1)) {
            pressed = what;
            self.hold_back |= press;
        }
        if open {
            self.hold_back |= now & (NAV | combos.slow.1);
        }
        (pressed, self.hold_back)
    }
}

/// What the menu should know before each of its frames.
pub(crate) fn set(open: bool, combos: Combos) {
    // SAFETY: a plain query.
    TOLD.store(unsafe { GetTickCount64() }, Relaxed);
    OPEN.store(open, Relaxed);
    let all = [combos.menu, combos.slow];
    COMBOS.iter().zip(all).for_each(|(to, (hold, press))| to.store(u64::from(hold) << 32 | u64::from(press), Relaxed));
}

fn combos() -> Combos {
    let of = |both: &AtomicU64| ((both.load(Relaxed) >> 32) as u32, both.load(Relaxed) as u32);
    Combos { menu: of(&COMBOS[0]), slow: of(&COMBOS[1]) }
}

/// XInput's buttons: its bit and ours.
const XINPUT: [(u32, u32); 14] = [
    (1, UP), (2, DOWN), (4, LEFT), (8, RIGHT), (0x1000, A), (0x2000, B), (0x4000, X), (0x8000, Y), (0x100, L1), (0x200, R1),
    (0x40, L3), (0x80, R3), (0x20, SHARE), (0x10, OPTIONS),
];

/// These buttons in XInput's bits.
fn xinput_of(buttons: u32) -> u32 {
    XINPUT.iter().filter(|&&(_, ours)| buttons & ours != 0).fold(0, |all, &(bit, _)| all | bit)
}

/// The buttons held on ViceHook's pad; a trigger from a quarter of its way on.
fn buttons_of(pad: &Pad) -> u32 {
    let x = u32::from(pad.buttons);
    let now = XINPUT.iter().filter(|&&(bit, _)| x & bit != 0).fold(0, |all, &(_, to)| all | to);
    pad.triggers.into_iter().zip([L2, R2]).filter(|&(pulled, _)| pulled > PULLED).fold(now, |all, (_, bit)| all | bit)
}

/// A trigger of ViceHook's pad pulled further than this (of 255) is held.
const PULLED: u8 = 64;
/// While ViceHook is not asked every frame, it is looked this often (ms)...
const LOOK: u64 = 1000;
/// ...or this often beside a PlayStation pad, where it had none: a look without an answer
/// is several questions...
const LOOK_BESIDE: u64 = 4000;
/// ...for this long, unless it answers sooner (ms). VISE since 0.9.8 tells what it
/// sampled last and samples anew: after a while without a question, or a slow frame, its
/// first answer is "no pad".
const PATIENCE: u64 = 100;
/// So many frames in a row make another pad beside the PlayStation one certain.
const SURE: u8 = 4;
/// That long after it was last played with it is asked about every frame (ms).
const BESIDE: u64 = 60_000;
/// Nothing held on the PlayStation pad for this long (ms): it may lie there on its cable
/// while another one is played with, so ViceHook is asked every frame if it has one.
const IDLE: u64 = 5000;
/// The PlayStation pad's buttons are remembered in steps of this (ms), or of a frame where
/// that is longer. VISE's answer can be 250 ms old: four of them reach further back.
const STEP: u64 = 90;

/// What a PlayStation pad's own reports tell, while they come.
#[derive(Clone, Copy, Default)]
struct Own {
    held: u32,
    /// What the menu keeps from the game.
    kept: u32,
    /// Every button it had held since the frame before.
    shown: u32,
}

/// The pads ViceHook tells of: Xbox pads, and those a layer reads through SDL.
///
/// Up to 0.9.7, VISE's ViceHook takes 0.2 ms to answer (four places for Xbox pads, then
/// SDL's pads), about a hundredth of a frame. So it is asked every frame only while one
/// of those is the pad played with; now and then while there is none, and while a
/// PlayStation pad's own reports tell its buttons. That pad is then left out of what
/// ViceHook tells (it sees it too where the layer reads it through SDL, somewhat
/// later): else each press would count twice, and the menu close as it opens.
struct Others {
    edges: Edges,
    /// The edges are of the frame before: what they have not is newly pressed.
    known: bool,
    /// A look goes on; when it began or, once over, ended (ms).
    looking: bool,
    at: u64,
    /// The last look found no pad.
    none: bool,
    /// What the PlayStation pad had held lately, newest first (None: its reports did not
    /// come), and when the newest step began (ms).
    shown: Option<[u32; 4]>,
    step: u64,
    /// When that pad last had something held (ms).
    used: u64,
    /// Frames in a row with something pressed there that was not on the PlayStation pad.
    strange: u8,
    /// Another pad is played with beside that one: asked every frame until then (ms).
    until: u64,
    /// ViceHook can keep [`EXTRA`] from the game; and those of them that it is to keep in this frame.
    holds: bool,
    keep: u32,
    /// Something was pressed on its pad in this frame, whether the menu gets it or not.
    fresh: bool,
}

impl Others {
    const fn new() -> Self {
        Self {
            edges: Edges { last: 0, hold_back: 0 },
            known: false,
            looking: false,
            at: 0,
            none: true,
            shown: None,
            step: 0,
            used: 0,
            strange: 0,
            until: 0,
            holds: false,
            keep: 0,
            fresh: false,
        }
    }

    /// Notes what the PlayStation pad has held in this frame.
    fn note(&mut self, ms: u64, own: Option<Own>) {
        if own.is_some() != self.shown.is_some() {
            // Its buttons are left out from now on, or are not any more.
            (self.known, self.strange, self.step, self.used) = (false, 0, 0, ms);
        }
        self.shown = own.map(|own| {
            let now = own.held | own.shown;
            let [a, b, c, d] = self.shown.unwrap_or_default();
            if ms.saturating_sub(self.step) >= STEP {
                self.step = ms;
                [now, a, b, c]
            } else {
                [a | now, b, c, d]
            }
        });
        if own.is_some_and(|own| own.held != 0) {
            self.used = ms;
        }
    }

    /// One frame of the script: the presses, the buttons held, and whether the d-pad, A
    /// and B are to be kept from the game. `own`: the PlayStation pad's reports' part.
    fn frame(&mut self, ms: u64, own: Option<Own>, open: bool, combos: impl Into<Combos>, ask: impl FnOnce() -> Option<Pad>) -> (u32, u32, bool) {
        let combos = combos.into();
        self.note(ms, own);
        let every = if own.is_some() { ms < self.until } else { !self.none };
        // Only asked: what it presses counts once it is certain that it is that pad's.
        let idle = own.is_some() && !self.none && ms.saturating_sub(self.used) >= IDLE;
        let look = if own.is_some() && self.none { LOOK_BESIDE } else { LOOK };
        self.fresh = false;
        // The third: the buttons to be kept from the game.
        let mut told = (0, 0, 0);
        if every || idle || self.looking || self.strange > 0 || ms.saturating_sub(self.at) >= look {
            if !self.looking {
                (self.looking, self.at) = (true, ms);
            }
            match ask() {
                Some(pad) => {
                    (self.looking, self.at, self.none) = (false, ms, false);
                    let now = buttons_of(&pad) & !self.shown.iter().flatten().fold(0, |all, held| all | held);
                    if !self.known {
                        // Not told in the frame before: what is held by now is no new press.
                        self.edges = Edges { last: now, hold_back: 0 };
                        self.known = true;
                    }
                    let (new, hold_back) = self.edges.step(now, open, combos);
                    if every {
                        // On pads where ViceHook cannot keep these from the game, they are not the open menu's; but that is to close as the game's opens.
                        let lost = if self.holds { 0 } else if open { EXTRA & !OPTIONS | combos.slow.1 | SLOW } else { X };
                        told = (new & !lost, now, hold_back);
                        self.fresh = new != 0;
                    }
                    self.strange = if own.is_some() && now != 0 { (self.strange + 1).min(SURE) } else { 0 };
                    // Asked every frame already, quick taps are enough to go on.
                    if self.strange == SURE || (every || idle) && self.strange > 1 {
                        self.until = ms + BESIDE;
                    }
                }
                None if ms.saturating_sub(self.at) < PATIENCE => {
                    if every && self.known {
                        told = (0, self.edges.last, self.edges.hold_back);
                    }
                }
                None => (self.looking, self.at, self.none, self.known, self.strange) = (false, ms, true, false, 0),
            }
        } else {
            self.known = false;
        }
        // Where the layer has that pad through SDL, nothing can be taken out of its reads.
        told.2 |= own.filter(|_| !self.none).map_or(0, |own| own.kept);
        let extra = EXTRA | combos.slow.1;
        self.keep = if open { extra } else { told.2 & extra };
        // L1 and R1, which are part of most combinations, do not keep the d-pad, A and B back as well, nor does the button for slow motion.
        (told.0, told.1, told.2 & !(L1 | R1 | combos.slow.1) != 0)
    }
}

/// The presses since the last call and the buttons held now, all pads together. While the menu is open, X, L1 and
/// R1 are among the presses only where they can be kept from the game. Script thread only.
pub(crate) fn poll(api: &crate::vh::Api) -> (u32, u32) {
    // Not thread-local: the script is a fiber and can move between threads.
    static OTHERS: std::sync::Mutex<Others> = std::sync::Mutex::new(Others::new());
    let ms = unsafe { GetTickCount64() };
    let shown = SHOWN.swap(0, Relaxed);
    let own = (ms.saturating_sub(SEEN.load(Relaxed)) < 500).then(|| {
        // The triggers always: ViceHook calls them held from another point on than the pad does.
        Own { held: HELD.load(Relaxed), kept: KEPT.load(Relaxed), shown: shown | L2 | R2 }
    });
    let mut others = OTHERS.lock().unwrap_or_else(|e| e.into_inner());
    others.holds = api.holds_pad();
    let (told, held, block) = others.frame(ms, own, OPEN.load(Relaxed), combos(), || api.pad());
    // While the menu is open all the time where only ViceHook has the pad: what is kept back once it was seen
    // pressed can have reached the game by then.
    if block || own.is_none() && OPEN.load(Relaxed) {
        api.block_pad();
    }
    if others.keep != 0 {
        api.hold_pad(xinput_of(others.keep));
    }
    let pressed = PRESSED.swap(0, Relaxed);
    if pressed != 0 || others.fresh {
        device::pad(api, pressed != 0);
    }
    (told | pressed, held | own.map_or(0, |own| own.held))
}

// ---- PlayStation pads ------------------------------------------------------

/// Where the three button bytes are in a report of `got` bytes from product `pid`.
fn buttons_at(pid: u16, report: &[u8]) -> Option<usize> {
    let at = match (pid, *report.first()?, report.len()) {
        (0x0CE6 | 0x0DF2, 0x01, 64) => 8,
        (0x0CE6 | 0x0DF2, 0x31, _) => 9,
        (0x0CE6 | 0x0DF2, 0x01, _) => 5,
        (0x05C4 | 0x09CC | 0x0BA0, 0x01, _) => 5,
        (0x05C4 | 0x09CC | 0x0BA0, 0x11, _) => 7,
        _ => return None,
    };
    (at + 3 <= report.len()).then_some(at)
}

/// The d-pad's eight directions, clockwise from up; 8 is centred.
const HAT: [u32; 9] = [UP, UP | RIGHT, RIGHT, RIGHT | DOWN, DOWN, DOWN | LEFT, LEFT, LEFT | UP, 0];

/// The other buttons: the byte, its bit, and ours.
const BITS: [(usize, u8, u32); 13] = [
    (0, 0x10, X), (0, 0x20, A), (0, 0x40, B), (0, 0x80, Y), (1, 0x01, L1), (1, 0x02, R1), (1, 0x04, L2), (1, 0x08, R2),
    (1, 0x10, SHARE), (1, 0x20, OPTIONS), (1, 0x40, L3), (1, 0x80, R3), (2, 0x02, TOUCH),
];

fn read_buttons(b: &[u8]) -> u32 {
    let mut now = HAT[usize::from(b[0] & 15).min(8)];
    for (byte, mask, to) in BITS {
        if b[byte] & mask != 0 {
            now |= to;
        }
    }
    now
}

/// Takes `keep` out of the button bytes.
fn take_out(b: &mut [u8], keep: u32) {
    let left = read_buttons(b) & !keep & (UP | DOWN | LEFT | RIGHT);
    let hat = HAT.iter().position(|&h| h == left).unwrap_or(8) as u8;
    b[0] = (b[0] & 0xF0) | hat;
    for (byte, mask, bit) in BITS {
        if keep & bit != 0 {
            b[byte] &= !mask;
        }
    }
}

fn on_report(pid: u16, report: &mut [u8], edges: &mut Edges) {
    let Some(at) = buttons_at(pid, report) else { return };
    let b = &mut report[at..at + 3];
    let now = read_buttons(b);
    // SAFETY: a plain query.
    let ms = unsafe { GetTickCount64() };
    let told = ms.saturating_sub(TOLD.load(Relaxed)) < STILL;
    let (pressed, keep) = edges.step(now, told && OPEN.load(Relaxed), if told { combos() } else { Combos::default() });
    if pressed != 0 && told {
        PRESSED.fetch_or(pressed, Relaxed);
    }
    HELD.store(now, Relaxed);
    KEPT.store(keep, Relaxed);
    SHOWN.fetch_or(now, Relaxed);
    SEEN.store(ms, Relaxed);
    if keep != 0 {
        take_out(b, keep);
    }
}

/// The read a thread has started last, if it could be a pad's.
#[derive(Clone, Copy)]
struct Read {
    handle: HANDLE,
    buffer: *mut u8,
    len: u32,
    overlapped: *mut OVERLAPPED,
}

const NO_READ: Read = Read { handle: std::ptr::null_mut(), buffer: std::ptr::null_mut(), len: 0, overlapped: std::ptr::null_mut() };

thread_local! {
    static READ: Cell<Read> = const { Cell::new(NO_READ) };
    /// The handle asked about last and its product (0: not a PlayStation pad).
    static DEVICE: Cell<(HANDLE, u16)> = const { Cell::new((std::ptr::null_mut(), 0)) };
    static EDGES: Cell<Edges> = const { Cell::new(Edges { last: 0, hold_back: 0 }) };
}

type ReadFileFn = unsafe extern "system" fn(HANDLE, *mut u8, u32, *mut u32, *mut OVERLAPPED) -> i32;
type ResultFn = unsafe extern "system" fn(HANDLE, *const OVERLAPPED, *mut u32, u32, i32) -> i32;
static READ_FILE: AtomicUsize = AtomicUsize::new(0);
static RESULT: AtomicUsize = AtomicUsize::new(0);
type PlainFn = unsafe extern "system" fn(HANDLE, *const OVERLAPPED, *mut u32, i32) -> i32;
static PLAIN: AtomicUsize = AtomicUsize::new(0);

unsafe extern "system" fn read_file(handle: HANDLE, buffer: *mut u8, len: u32, got: *mut u32, overlapped: *mut OVERLAPPED) -> i32 {
    // Only note it: this is every file the layer reads.
    if !overlapped.is_null() && (64..=1024).contains(&len) {
        READ.set(Read { handle, buffer, len, overlapped });
    }
    unsafe { std::mem::transmute::<usize, ReadFileFn>(READ_FILE.load(Acquire))(handle, buffer, len, got, overlapped) }
}

unsafe extern "system" fn result(handle: HANDLE, overlapped: *const OVERLAPPED, got: *mut u32, ms: u32, alertable: i32) -> i32 {
    let done = unsafe { std::mem::transmute::<usize, ResultFn>(RESULT.load(Acquire))(handle, overlapped, got, ms, alertable) };
    unsafe { ended(done, handle, overlapped, got) }
}

unsafe extern "system" fn plain(handle: HANDLE, overlapped: *const OVERLAPPED, got: *mut u32, wait: i32) -> i32 {
    let done = unsafe { std::mem::transmute::<usize, PlainFn>(PLAIN.load(Acquire))(handle, overlapped, got, wait) };
    unsafe { ended(done, handle, overlapped, got) }
}

/// A read has been asked about; `done` is the answer, and is returned.
///
/// # Safety
/// The arguments and the answer of the real function, on its thread.
unsafe fn ended(done: i32, handle: HANDLE, overlapped: *const OVERLAPPED, got: *mut u32) -> i32 {
    // On a failure nothing is touched: the caller asks for the last error next.
    if done == 0 || got.is_null() {
        return done;
    }
    let read = READ.get();
    if read.handle != handle || !std::ptr::eq(read.overlapped, overlapped) || read.buffer.is_null() {
        return done;
    }
    READ.set(NO_READ);
    let len = unsafe { *got }.min(read.len) as usize;
    // SAFETY: the read into this buffer has just ended, on its own thread.
    let report = unsafe { std::slice::from_raw_parts_mut(read.buffer, len) };
    if !matches!(report.first(), Some(0x01 | 0x11 | 0x31)) {
        return done;
    }
    let (known, mut pid) = DEVICE.get();
    if known != handle {
        let mut a = HIDD_ATTRIBUTES { Size: size_of::<HIDD_ATTRIBUTES>() as u32, ..Default::default() };
        // SAFETY: the caller's open handle and room for the answer.
        let ok = unsafe { HidD_GetAttributes(handle, &mut a) };
        pid = if ok && a.VendorID == 0x054C { a.ProductID } else { 0 };
        DEVICE.set((handle, pid));
        EDGES.set(Edges::default());
    }
    if pid != 0 {
        let mut edges = EDGES.get();
        on_report(pid, report, &mut edges);
        EDGES.set(edges);
    }
    done
}

/// Points the layer's imports of the functions here. The layer is the running program, but where the game is one itself it is a
/// library beside that. Without them (another layer) PlayStation pads are left to ViceHook.
pub(crate) fn install() -> bool {
    static DONE: OnceLock<bool> = OnceLock::new();
    *DONE.get_or_init(|| {
        // SAFETY: plain lookups.
        let layers = [std::ptr::null(), w!("larp_runtime.dll"), w!("darner_native.dll"), w!("tequila_native.dll"), w!("suspect_native.dll")].map(|name| unsafe { GetModuleHandleW(name) });
        // SAFETY: modules that stay loaded; each stand-in has its function's signature
        // and this module stays loaded.
        unsafe {
            let found = layers.into_iter().filter(|m| !m.is_null()).find_map(|m| {
                let of = |name| import(m as usize, name);
                let (read, timed, untimed) = (of(b"ReadFile")?, of(b"GetOverlappedResultEx"), of(b"GetOverlappedResult"));
                (timed.is_some() || untimed.is_some()).then_some((read, timed, untimed))
            });
            let Some((read, timed, untimed)) = found else { return false };
            redirect(read, read_file as *const () as usize, &READ_FILE)
                && timed.is_none_or(|at| redirect(at, result as *const () as usize, &RESULT))
                && untimed.is_none_or(|at| redirect(at, plain as *const () as usize, &PLAIN))
        }
    })
}

/// The slot of the image at `base` that holds the import `name`, from any DLL.
///
/// # Safety
/// `base` is a loaded image.
unsafe fn import(base: usize, name: &[u8]) -> Option<usize> {
    let u32_at = |a: usize| unsafe { (a as *const u32).read_unaligned() } as usize;
    if crate::loader::image_size(base) == 0 {
        return None;
    }
    let nt = base + u32_at(base + 0x3C);
    let directory = u32_at(nt + 24 + 120);
    if directory == 0 {
        return None;
    }
    let mut entry = base + directory;
    while u32_at(entry + 12) != 0 {
        let (names, slots) = (u32_at(entry), u32_at(entry + 16));
        let mut i = 0;
        while names != 0 {
            let thunk = unsafe { ((base + names + i * 8) as *const u64).read_unaligned() };
            if thunk == 0 {
                break;
            }
            if thunk >> 63 == 0 {
                let text = base + thunk as usize + 2;
                let same = name.iter().chain(&[0]).enumerate().all(|(k, &c)| unsafe { *((text + k) as *const u8) } == c);
                if same {
                    return Some(base + slots + i * 8);
                }
            }
            i += 1;
        }
        entry += 20;
    }
    None
}

/// # Safety
/// `slot` is an import slot; `to` has the function's signature and stays loaded.
unsafe fn redirect(slot: usize, to: usize, original: &AtomicUsize) -> bool {
    unsafe {
        let mut was = 0;
        if VirtualProtect(slot as *const c_void, 8, PAGE_READWRITE, &mut was) == 0 {
            return false;
        }
        let cell = AtomicUsize::from_ptr(slot as *mut usize);
        original.store(cell.load(Acquire), Release);
        cell.store(to, Release);
        let mut now = 0;
        VirtualProtect(slot as *const c_void, 8, was, &mut now);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::Device;
    use crate::vh::fake;

    const C: (u32, u32) = (R1, LEFT);

    #[test]
    fn the_combination_opens_and_its_press_is_kept_back() {
        let mut e = Edges::default();
        assert_eq!(e.step(LEFT, false, C), (LEFT, 0), "left alone is the game's");
        assert_eq!(e.step(LEFT | R1, false, C), (R1, 0), "left first, then R1: not the combination");
        e.step(R1, false, C);
        assert_eq!(e.step(R1 | LEFT, false, C), (TOGGLE, LEFT));
        assert_eq!(e.step(R1 | LEFT, true, C), (0, R1 | LEFT), "held: once");
        assert_eq!(e.step(0, true, C), (0, 0));
        assert_eq!(e.step(B, true, C), (B, B));
        assert_eq!(e.step(B, false, C), (0, B), "closed with B still down: B stays back");
        assert_eq!(e.step(0, false, C), (0, 0));
        assert_eq!(e.step(B, false, C), (B, 0), "then it is the game's again");
        assert_eq!(e.step(TOUCH, false, (0, TOUCH)), (TOGGLE, TOUCH), "one button alone");
        assert_eq!(e.step(0, false, (0, TOUCH)), (0, 0));
        assert_eq!(e.step(R1 | LEFT, false, (0, 0)).0 & TOGGLE, 0, "off");
    }

    /// The open menu has it, and the game does not get it until it is let go. While the menu is closed it is the game's.
    #[test]
    fn slow_motion_has_a_button_of_its_own() {
        let c = Combos { menu: C, slow: (0, Y) };
        let mut e = Edges::default();
        assert_eq!((e.step(Y, false, c), e.step(0, false, c)), ((Y, 0), (0, 0)));
        assert_eq!((e.step(Y, true, c), e.step(Y, true, c), e.step(Y | DOWN, true, c)), ((SLOW, Y), (0, Y), (DOWN, Y | DOWN)), "held: once");
        assert_eq!((e.step(Y, false, c), e.step(0, false, c), e.step(Y, false, c)), ((0, Y), (0, 0), (Y, 0)), "the menu was closed meanwhile");
        // Off: it is none of the menu's.
        e.step(0, true, C);
        assert_eq!(e.step(Y, true, C), (Y, 0));
        assert_eq!(Edges::default().step(0, true, Combos::default()), (0, 0), "none of them is off");
        // Another pad: only where ViceHook can keep it from the game.
        for holds in [true, false] {
            let mut o = Others { holds, ..Others::new() };
            let mut ms = 5000;
            let mut frame = |open, buttons| {
                ms += 16;
                (o.frame(ms, None, open, c, || xbox(buttons)), o.keep)
            };
            (frame(true, 0), frame(true, 0)).0;
            assert_eq!(frame(true, 0x8000), ((if holds { SLOW } else { 0 }, Y, false), EXTRA | Y));
            assert_eq!((frame(false, 0x8000), frame(false, 0)), (((0, Y, false), Y), ((0, 0, false), 0)));
        }
        assert_eq!(xinput_of(EXTRA | Y), 0xC310);
    }

    /// With the game's own menu up no script runs: then nothing is kept from the game, and once one runs again the open menu has its buttons back.
    #[test]
    fn without_a_script_all_buttons_are_the_games() {
        let _one = crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        let mut e = Edges::default();
        let mut left = |held: u8| {
            let mut r = vec![0u8; 64];
            (r[0], r[8]) = (1, held | 8);
            on_report(0x0CE6, &mut r, &mut e);
            r[8]
        };
        set(true, C.into());
        assert_eq!((left(0x20), left(0)), (8, 8), "the menu's");
        TOLD.store(TOLD.load(Relaxed).saturating_sub(STILL + 1), Relaxed);
        assert_eq!((left(0x20), left(0)), (0x28, 8), "the game's");
        set(true, C.into());
        assert_eq!(left(0x20), 8);
        set(false, C.into());
    }

    #[test]
    fn the_shoulders_work_the_menu_and_still_close_it() {
        let mut e = Edges::default();
        e.step(R1, false, C);
        assert_eq!(e.step(R1 | LEFT, false, C), (TOGGLE, LEFT));
        assert_eq!(e.step(R1, true, C), (0, R1), "still held from the combination: no press");
        assert_eq!(e.step(0, true, C), (0, 0));
        assert_eq!(e.step(L1, true, C), (L1, L1));
        assert_eq!(e.step(R1, true, C), (R1, R1));
        assert_eq!(e.step(R1 | LEFT, true, C), (TOGGLE, R1 | LEFT));
        assert_eq!(e.step(R1, false, C), (0, R1), "closed with R1 still down: R1 stays back");
        assert_eq!(e.step(0, false, C), (0, 0));
        assert_eq!(e.step(R1, false, C), (R1, 0), "then it is the game's again");
        assert_eq!(e.step(R1 | L1, false, (0, L1)), (TOGGLE, L1), "one alone");
    }

    #[test]
    fn dualsense_reports_are_read_and_cleaned() {
        let _one = crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        set(true, C.into());
        for (id, len, at) in [(0x01u8, 64usize, 8usize), (0x31, 78, 9)] {
            let mut r = vec![0xAAu8; len];
            r[0] = id;
            r[at] = 0x20 | 0x80 | 3; // cross, triangle, right and down
            r[at + 1] = 0x02 | 0x40; // R1, L3
            r[at + 2] = 0;
            let before = r.clone();
            assert_eq!(read_buttons(&r[at..]), A | Y | RIGHT | DOWN | R1 | L3);
            SHOWN.store(L1, Relaxed);
            on_report(0x0DF2, &mut r, &mut Edges::default());
            assert_eq!(KEPT.load(Relaxed), A | RIGHT | DOWN | R1);
            assert_eq!(SHOWN.load(Relaxed), L1 | A | Y | RIGHT | DOWN | R1 | L3, "all since the last look");
            assert_eq!((r[at], r[at + 1]), (0x80 | 8, 0x40), "only the menu's buttons go");
            assert!(r.iter().zip(&before).enumerate().all(|(i, (a, b))| i == at || i == at + 1 || a == b));
        }
        set(false, C.into());
        let mut r = vec![0u8; 64];
        r[0] = 1;
        r[8] = 0x40 | 6;
        let before = r.clone();
        on_report(0x0CE6, &mut r, &mut Edges::default());
        assert_eq!(r, before, "closed: the report is not touched");
        // A combination of other buttons is kept back too.
        set(false, (L1, TOUCH).into());
        let mut e = Edges::default();
        (r[8], r[9], r[10]) = (8, 0x01, 0);
        on_report(0x0CE6, &mut r, &mut e);
        (r[9], r[10]) = (0x01, 0x03);
        on_report(0x0CE6, &mut r, &mut e);
        assert_eq!((r[8], r[9], r[10]), (8, 0x01, 0x01));
        assert_eq!(buttons_at(0x0CE6, &[0x02; 64]), None);
        assert_eq!(buttons_at(0x0CE6, &[0x31, 0]), None);
    }

    /// ViceHook's side: what it is asked at `ms`, and what it answers.
    struct Hook {
        o: Others,
        ms: u64,
        asked: u32,
    }

    impl Hook {
        fn new() -> Self {
            Self { o: Others::new(), ms: 1_000_000, asked: 0 }
        }
        /// A frame `ms` after the last: the PlayStation pad's held buttons, ViceHook's answer.
        fn frame(&mut self, ms: u64, own: Option<u32>, answer: Option<Pad>) -> (u32, u32, bool) {
            self.ms += ms;
            let own = own.map(|held| Own { held, kept: 0, shown: held | L2 | R2 });
            let asked = &mut self.asked;
            self.o.frame(self.ms, own, false, C, || {
                *asked += 1;
                answer
            })
        }
    }

    fn xbox(buttons: u16) -> Option<Pad> {
        Some(Pad { buttons, ..Pad::default() })
    }
    const XR1: u16 = 0x200;
    const XLEFT: u16 = 4;
    const XA: u16 = 0x1000;

    #[test]
    fn an_xbox_pad_opens_the_menu_once() {
        let mut h = Hook::new();
        h.frame(16, None, xbox(0));
        assert_eq!(h.frame(16, None, xbox(XR1)).0, R1);
        assert_eq!(h.frame(16, None, xbox(XR1 | XLEFT)), (TOGGLE, R1 | LEFT, true));
        // A slow frame: VISE 0.9.8 has no fresh sample, that is no letting go.
        assert_eq!(h.frame(400, None, None), (0, R1 | LEFT, true));
        assert_eq!(h.frame(16, None, None), (0, R1 | LEFT, true));
        assert_eq!(h.frame(16, None, xbox(XR1 | XLEFT)), (0, R1 | LEFT, true), "not once more");
        h.frame(16, None, xbox(XR1));
        assert_eq!(h.frame(16, None, xbox(XR1 | XLEFT)).0, TOGGLE, "let go and pressed: closes");
        // Slow frames all along are asked and answered too.
        for _ in 0..5 {
            assert_eq!(h.frame(200, None, xbox(XR1)).0, 0);
            assert_eq!(h.frame(200, None, xbox(XR1 | XLEFT)).0, TOGGLE);
        }
        assert_eq!(h.asked, 18, "every frame");
        // Off for good: let go of, then only looked for.
        for _ in 0..8 {
            h.frame(16, None, None);
        }
        assert_eq!(h.frame(16, None, None), (0, 0, false));
        h.asked = 0;
        for _ in 0..600 {
            h.frame(16, None, None);
        }
        assert!((8..90).contains(&h.asked), "{} in ten seconds", h.asked);
        // Back with something held: no press; the next one is.
        for _ in 0..70 {
            assert_eq!(h.frame(16, None, xbox(XR1 | XLEFT)).0, 0);
        }
        h.frame(16, None, xbox(XR1));
        assert_eq!(h.frame(16, None, xbox(XR1 | XLEFT)).0, TOGGLE);
    }

    #[test]
    fn a_dualsense_seen_twice_counts_once() {
        // Told by ViceHook `late` frames after its own reports, at three frame rates.
        for (ms, late) in [(7, 0), (7, 3), (7, 30), (16, 1), (16, 14), (50, 1), (50, 4), (200, 1)] {
            for until in [false, true] {
                let mut h = Hook::new();
                if until {
                    // Another pad was played with just now: the worst case, all is told.
                    h.o.until = u64::MAX;
                }
                let mut past = std::collections::VecDeque::from(vec![0u16; late]);
                for i in 0..3000u32 {
                    let (own, x) = match i / 5 % 40 {
                        3 => (R1, XR1),
                        4..=5 => (R1 | LEFT, XR1 | XLEFT),
                        9 | 11 | 20 => (A, XA),
                        _ => (0, 0),
                    };
                    past.push_back(x);
                    let told = h.frame(ms, Some(own), xbox(past.pop_front().unwrap()));
                    assert_eq!((told.0, told.1), (0, 0), "{ms} ms, {late} late, frame {i}");
                }
                assert!(until || h.o.until == 0, "{ms} ms, {late} late: no other pad");
            }
        }
    }

    #[test]
    fn looks_are_rare_beside_a_playstation_pad() {
        // Nothing but it, and held all the time: a look every four seconds, some questions each.
        let mut h = Hook::new();
        for _ in 0..6000 {
            h.frame(10, Some(A), None);
        }
        assert!((14 * 10..=16 * 12).contains(&h.asked), "{} in a minute", h.asked);
        // ViceHook sees it too: one question a second.
        let mut h = Hook::new();
        for _ in 0..6000 {
            h.frame(10, Some(A), xbox(XA));
        }
        assert!((55..=62).contains(&h.asked), "{} in a minute", h.asked);
    }

    #[test]
    fn another_pad_beside_a_playstation_one_is_found() {
        // It comes right after a look without a pad, and VISE's first answer is "none".
        let mut h = Hook::new();
        for _ in 0..12 {
            h.frame(10, Some(0), None);
        }
        assert!(h.o.none && !h.o.looking);
        let (before, mut frames) = (h.asked, 0);
        while h.ms >= h.o.until {
            let first = h.asked == before && !h.o.looking;
            h.frame(10, Some(0), if first { None } else { xbox(XR1) });
            frames += 1;
            assert!(frames <= 400 + 2 + u32::from(SURE), "not found in {frames} frames");
        }
        assert_eq!(h.asked - before, 1 + u32::from(SURE));
        assert!(frames > 390, "looked for every four seconds only: {frames}");
        h.frame(10, Some(0), xbox(XR1));
        assert_eq!(h.frame(10, Some(0), xbox(XR1 | XLEFT)).0, TOGGLE);
        // Then it goes on while it is used, and stops a minute after.
        for _ in 0..7000 {
            h.frame(10, Some(A), xbox(0));
        }
        assert!(h.ms > h.o.until);
    }

    #[test]
    fn a_playstation_pad_left_on_its_cable_is_not_in_the_way() {
        let mut h = Hook::new();
        for _ in 0..600 {
            h.frame(10, Some(0), xbox(0));
        }
        // The very first combination on the Xbox pad, between two looks.
        for _ in 0..3 {
            h.frame(10, Some(0), xbox(XR1));
        }
        assert_eq!(h.frame(10, Some(0), xbox(XR1 | XLEFT)), (TOGGLE, R1 | LEFT, true));
        // One frame of something is not told: it may be the PlayStation pad's, a little early.
        let mut h = Hook::new();
        for _ in 0..600 {
            h.frame(10, Some(0), xbox(0));
        }
        assert_eq!(h.frame(10, Some(0), xbox(XA)).0, 0);
        assert_eq!(h.frame(10, Some(A), xbox(XA)).0, 0);
        assert_eq!(h.o.until, 0);
    }

    #[test]
    fn a_playstation_pad_that_comes_or_goes_presses_nothing() {
        let mut h = Hook::new();
        h.frame(16, None, xbox(0));
        h.frame(16, None, xbox(XR1));
        // Its reports begin, and later end, with buttons held that ViceHook sees too.
        assert_eq!(h.frame(16, Some(R1 | LEFT), xbox(XR1 | XLEFT)).0, 0);
        for _ in 0..100 {
            assert_eq!(h.frame(16, Some(R1 | LEFT), xbox(XR1 | XLEFT)).0, 0);
        }
        assert_eq!(h.frame(16, None, xbox(XR1 | XLEFT)).0, 0);
        h.frame(16, None, xbox(XR1));
        assert_eq!(h.frame(16, None, xbox(XR1 | XLEFT)).0, TOGGLE);
        // What the menu keeps from the game on it is kept from ViceHook's reads too.
        let own = Some(Own { held: B, kept: B, shown: B });
        assert!(h.o.frame(h.ms + 16, own, true, C, || xbox(0x2000)).2);
    }

    /// An older ViceHook cannot keep X, L1 and R1 of its pads from the game: there the open menu does not get them.
    #[test]
    fn x_and_the_shoulders_are_the_menus_where_they_can_be_held() {
        const XX: u16 = 0x4000;
        for holds in [false, true] {
            let (mut o, mut ms) = (Others { holds, ..Others::new() }, 1_000_000);
            let mut frame = |open, buttons| {
                ms += 16;
                (o.frame(ms, None, open, C, || xbox(buttons)), o.keep, o.fresh)
            };
            let given = |press| if holds { press } else { 0 };
            frame(false, 0);
            assert_eq!(frame(false, XR1), ((R1, R1, false), 0, true));
            assert_eq!(frame(false, XR1 | XLEFT), ((TOGGLE, R1 | LEFT, true), 0, true), "opens");
            assert_eq!(frame(true, XR1), ((0, R1, false), EXTRA, false), "held on: no press");
            assert_eq!(frame(true, 0), ((0, 0, false), EXTRA, false), "all the time while it is open");
            assert_eq!(frame(true, XX), ((given(X), X, true), EXTRA, true));
            assert_eq!(frame(true, XR1), ((given(R1), R1, false), EXTRA, true));
            assert_eq!(frame(true, XR1), ((0, R1, false), EXTRA, false), "held as long as it is down");
            assert_eq!(frame(true, XR1 | XLEFT), ((TOGGLE, R1 | LEFT, true), EXTRA, true), "closes");
            assert_eq!(frame(false, XR1 | XLEFT), ((0, R1 | LEFT, true), R1, false));
            assert_eq!(frame(false, XR1 | XA), ((A, R1 | A, false), R1, true), "only R1 stays back until it is let go");
            assert_eq!(frame(false, 0), ((0, 0, false), 0, false));
            assert_eq!(frame(false, XR1), ((R1, R1, false), 0, true));
        }
        // What the menu keeps on a PlayStation pad's reports, where ViceHook sees that pad too.
        let mut h = Hook::new();
        h.frame(16, Some(0), xbox(0));
        let own = Some(Own { held: R1, kept: R1, shown: R1 });
        assert_eq!((h.o.frame(h.ms + 16, own, false, C, || xbox(XR1)), h.o.keep), ((0, 0, false), R1));
        assert_eq!((xinput_of(EXTRA), xinput_of(R1)), (0x4310, 0x200));
    }

    /// [`poll`] itself, with a ViceHook that can hold buttons.
    #[test]
    fn poll_holds_the_buttons_and_notes_the_device() {
        static HAS: AtomicU32 = AtomicU32::new(XR1 as u32);
        unsafe extern "C" fn state(pad: *mut Pad) -> i32 {
            unsafe { *pad = xbox(HAS.load(Relaxed) as u16).unwrap() };
            1
        }
        let _one = crate::settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        let api = fake::newer::<1>(fake::with_pad(state), true);
        SEEN.store(0, Relaxed);
        let frame = |open, buttons: u16| {
            set(open, C.into());
            HAS.store(buttons.into(), Relaxed);
            (poll(&api), std::mem::take(&mut *fake::HOLDS.lock().unwrap()))
        };
        // Another test may have found none just before: then it is looked for a second later.
        while poll(&api).1 != R1 {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        device::key();
        assert_eq!((frame(false, XR1), device::last()), (((0, R1), vec![]), Device::Keyboard), "held on: not used now");
        assert_eq!((frame(true, 0), device::last()), (((0, 0), vec![0x4310]), Device::Keyboard));
        assert_eq!((frame(true, 0x4000), device::last(), device::more_buttons()), (((X, X), vec![0x4310]), Device::Xbox, true));
        assert_eq!(frame(false, 0x4000), ((0, X), vec![0x4000]));
        assert_eq!(frame(false, 0), ((0, 0), vec![]));
        let mut r = vec![0u8; 64];
        (r[0], r[8], r[9]) = (1, 8, 0x02);
        on_report(0x0CE6, &mut r, &mut Edges::default());
        assert_eq!((frame(false, 0).0, device::last(), device::more_buttons()), ((R1, R1), Device::PlayStation, true));
        SEEN.store(0, Relaxed);
    }

    #[test]
    fn triggers_are_held_from_a_quarter_on() {
        let pad = |l, r| Pad { triggers: [l, r], ..Pad::default() };
        assert_eq!((buttons_of(&pad(64, 65)), buttons_of(&pad(255, 0))), (R2, L2));
        assert_eq!(buttons_of(&xbox(0xF3FF).unwrap()), UP | DOWN | LEFT | RIGHT | A | B | X | Y | L1 | R1 | L3 | R3 | SHARE | OPTIONS);
    }
}
