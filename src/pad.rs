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
/// The buttons the menu uses.
pub(crate) const NAV: u32 = UP | DOWN | LEFT | RIGHT | A | B | X;
/// The combination that opens and closes the menu, as one press.
pub(crate) const TOGGLE: u32 = 1 << 31;

/// What is held and what is pressed to open the menu (high and low half).
static COMBO: AtomicU64 = AtomicU64::new(0);
/// The menu is open: its buttons are kept from the game.
static OPEN: AtomicBool = AtomicBool::new(false);
/// Presses seen on a PlayStation pad since the menu last looked.
static PRESSED: AtomicU32 = AtomicU32::new(0);
static HELD: AtomicU32 = AtomicU32::new(0);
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
    fn step(&mut self, now: u32, open: bool, combo: (u32, u32)) -> (u32, u32) {
        let new = now & !self.last;
        let (hold, press) = combo;
        let all = hold | press;
        let full = all != 0 && now & all == all;
        let toggled = full && new & press != 0;
        self.last = now;
        self.hold_back &= now;
        let mut pressed = new;
        if toggled {
            pressed = TOGGLE;
            self.hold_back |= press;
        }
        if open {
            self.hold_back |= now & NAV;
        }
        (pressed, self.hold_back)
    }
}

/// What the menu should know before each of its frames.
pub(crate) fn set(open: bool, (hold, press): (u32, u32)) {
    OPEN.store(open, Relaxed);
    COMBO.store(u64::from(hold) << 32 | u64::from(press), Relaxed);
}

fn combo() -> (u32, u32) {
    let both = COMBO.load(Relaxed);
    ((both >> 32) as u32, both as u32)
}

/// The presses since the last call and the buttons held now, all pads together.
/// Script thread only.
pub(crate) fn poll(api: &crate::vh::Api) -> (u32, u32) {
    // Not thread-local: the script is a fiber and can move between threads.
    static OTHER: std::sync::Mutex<Edges> = std::sync::Mutex::new(Edges { last: 0, hold_back: 0 });
    let pad = api.pad();
    let x = u32::from(pad.buttons);
    const XINPUT: [(u32, u32); 14] = [
        (1, UP), (2, DOWN), (4, LEFT), (8, RIGHT), (0x1000, A), (0x2000, B), (0x4000, X), (0x8000, Y), (0x100, L1), (0x200, R1),
        (0x40, L3), (0x80, R3), (0x20, SHARE), (0x10, OPTIONS),
    ];
    let mut now = XINPUT.iter().filter(|&&(bit, _)| x & bit != 0).fold(0, |all, &(_, to)| all | to);
    for (pulled, bit) in pad.triggers.into_iter().zip([L2, R2]) {
        if pulled > 64 {
            now |= bit;
        }
    }
    let (pressed, hold_back) =
        OTHER.lock().unwrap_or_else(|e| e.into_inner()).step(now, OPEN.load(Relaxed), combo());
    if hold_back != 0 {
        api.block_pad();
    }
    let fresh = unsafe { GetTickCount64() }.wrapping_sub(SEEN.load(Relaxed)) < 500;
    // ViceHook cannot keep X from the game, so on those pads it is not the menu's.
    (pressed & !X | PRESSED.swap(0, Relaxed), now | if fresh { HELD.load(Relaxed) } else { 0 })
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
    let (pressed, keep) = edges.step(now, OPEN.load(Relaxed), combo());
    if pressed != 0 {
        PRESSED.fetch_or(pressed, Relaxed);
    }
    HELD.store(now, Relaxed);
    SEEN.store(unsafe { GetTickCount64() }, Relaxed);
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

/// Points the running program's imports of the functions here. Without
/// them (another layer) PlayStation pads are left to ViceHook.
pub(crate) fn install() -> bool {
    static DONE: OnceLock<bool> = OnceLock::new();
    *DONE.get_or_init(|| {
        let exe = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
        // SAFETY: the running program; each stand-in has its function's signature
        // and this module stays loaded.
        unsafe {
            let Some(read) = import(exe, b"ReadFile") else { return false };
            let (timed, untimed) = (import(exe, b"GetOverlappedResultEx"), import(exe, b"GetOverlappedResult"));
            if timed.is_none() && untimed.is_none() {
                return false;
            }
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

    const C: (u32, u32) = (R1, LEFT);

    #[test]
    fn the_combination_opens_and_its_press_is_kept_back() {
        let mut e = Edges::default();
        assert_eq!(e.step(LEFT, false, C), (LEFT, 0), "left alone is the game's");
        assert_eq!(e.step(LEFT | R1, false, C), (R1, 0), "left first, then R1: not the combination");
        e.step(R1, false, C);
        assert_eq!(e.step(R1 | LEFT, false, C), (TOGGLE, LEFT));
        assert_eq!(e.step(R1 | LEFT, true, C), (0, LEFT), "held: once");
        assert_eq!(e.step(0, true, C), (0, 0));
        assert_eq!(e.step(B, true, C), (B, B));
        assert_eq!(e.step(B, false, C), (0, B), "closed with B still down: B stays back");
        assert_eq!(e.step(0, false, C), (0, 0));
        assert_eq!(e.step(B, false, C), (B, 0), "then it is the game's again");
        assert_eq!(e.step(TOUCH, false, (0, TOUCH)), (TOGGLE, TOUCH), "one button alone");
        assert_eq!(e.step(0, false, (0, TOUCH)), (0, 0));
        assert_eq!(e.step(R1 | LEFT, false, (0, 0)).0 & TOGGLE, 0, "off");
    }

    #[test]
    fn dualsense_reports_are_read_and_cleaned() {
        set(true, C);
        for (id, len, at) in [(0x01u8, 64usize, 8usize), (0x31, 78, 9)] {
            let mut r = vec![0xAAu8; len];
            r[0] = id;
            r[at] = 0x20 | 0x80 | 3; // cross, triangle, right and down
            r[at + 1] = 0x02; // R1
            r[at + 2] = 0;
            let before = r.clone();
            assert_eq!(read_buttons(&r[at..]), A | Y | RIGHT | DOWN | R1);
            on_report(0x0DF2, &mut r, &mut Edges::default());
            assert_eq!((r[at], r[at + 1]), (0x80 | 8, 0x02), "only the menu's buttons go");
            assert!(r.iter().zip(&before).enumerate().all(|(i, (a, b))| i == at || a == b));
        }
        set(false, C);
        let mut r = vec![0u8; 64];
        r[0] = 1;
        r[8] = 0x40 | 6;
        let before = r.clone();
        on_report(0x0CE6, &mut r, &mut Edges::default());
        assert_eq!(r, before, "closed: the report is not touched");
        // A combination of other buttons is kept back too.
        set(false, (L1, TOUCH));
        let mut e = Edges::default();
        (r[8], r[9], r[10]) = (8, 0x01, 0);
        on_report(0x0CE6, &mut r, &mut e);
        (r[9], r[10]) = (0x01, 0x03);
        on_report(0x0CE6, &mut r, &mut e);
        assert_eq!((r[8], r[9], r[10]), (8, 0x01, 0x01));
        assert_eq!(buttons_at(0x0CE6, &[0x02; 64]), None);
        assert_eq!(buttons_at(0x0CE6, &[0x31, 0]), None);
    }
}
