//! Native snow: the game's own snow on the ground and falling snow from its own
//! weather particles, which build 1.0.2.1 has but never turns on. Three parts:
//!
//! 1. The flakes' light. Their pixel shader lights them only by the sun, so in
//!    shade and at night they are black. When the game makes a pipeline with it,
//!    the shader is swapped for one rebuilt from the game's own ([`super::builder`]):
//!    some light from the sky, a little glow, for the snow only (rain is left as
//!    it is). This is done before the translation layer sees the shader, so it
//!    works on every layer.
//! 2. Snow on vehicles. The pass that lays the snow leaves whole vehicles out; its
//!    shader is swapped in the same way for one that takes their paint in where it looks
//!    up. It does so only while a number of the ground snow's look says it ([`fuller`]).
//! 3. The switches, set every half second from what [`set`] was last told:
//!    the snow renderer's mode and ground texture (snow on the ground), the
//!    weather's snow fraction (the rain falls as snow), the lit draw pass and what
//!    a flake does ([`drops`]: to the game it is hail).
//!
//! An old DWSSnow.asi (the closed plugin this used to be) still installed does
//! it instead, told through its shared value as before.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use super::builder;
use super::patch::{FAR_FIELDS, FAR_FIELDS_BURN, FAR_GRASS, FLAKES, ON_CARS, OUR_PICTURES, Patch, SNOW_PASS};

const RVA_DEVICE: usize = 0x75D_F048; // ID3D12Device* the game keeps
const RVA_IAT_CREATE: usize = 0x679_3C18; // its import of D3D12XboxCreateDevice
const SLOT_GRAPHICS: usize = 10; // ID3D12Device::CreateGraphicsPipelineState
const SLOT_STREAM: usize = 86; // ID3D12Device2::CreatePipelineState (stream)
const RVA_SNOWREND: usize = 0x92E_32C8; // the snow renderer
const RVA_GROUNDTEX: usize = 0x916_5038; // the ground snow's texture
const RVA_WHITETEX: usize = 0x9F3_61D0; // the game's white texture
const RVA_PRECIP: usize = 0x9E6_FFD0; // weather override: rain amount (+0), snow fraction (+8)
const RVA_DRAWPASS: usize = 0x9E6_FEC1; // forces the lit weather-particle pass
const RVA_DROPS: usize = 0x9E6_F0E8; // the drop settings buffer
const RVA_TEXLOCK: usize = 0x512_1690;
const RVA_TEXUNLOCK: usize = 0x4E8_ABE0;
const RVA_CITY_AREA: usize = 0x617_6240; // the city's cover area: its corners, two floats each
const RVA_LOOK: usize = 0x916_50B0; // the game's own numbers of the ground snow's look
const SNOW_RECORD: usize = 4;
const GROUND: i32 = 1;
const FALLING: i32 = 2;

/// The title's base, once installed.
static BASE: AtomicUsize = AtomicUsize::new(0);
/// This module does the snow (no old DWSSnow.asi).
static OURS: AtomicBool = AtomicBool::new(false);
/// What [`set`] was last told.
static FLAGS: AtomicI32 = AtomicI32::new(0);

static ORIG_CREATE: AtomicUsize = AtomicUsize::new(0);
static ORIG_GFX: AtomicUsize = AtomicUsize::new(0);
static ORIG_STREAM: AtomicUsize = AtomicUsize::new(0);
static HOOKED: AtomicUsize = AtomicUsize::new(0); // the device's table
/// There is a log by now ([`start`]).
static LOG: AtomicBool = AtomicBool::new(false);
/// The layer is Darner's native build, which draws only with programs of its pack: see [`pack`].
static DARNER: AtomicBool = AtomicBool::new(false);

fn is_darner(layer: &str) -> bool {
    layer.eq_ignore_ascii_case("darner.exe")
}

fn darner() -> bool {
    DARNER.load(Ordering::Acquire)
}

/// The ground snow is drawn with the game's own shader, as on Darner until ours is in its pack: it lays the snow and the
/// tracks in it, but none on vehicles, and would take what the picture says of those for snow on what stands beside them.
fn plain() -> bool {
    darner() && !matches!(SWAPPED[1].made.get(), Some(Ok(_)))
}

/// A shader of the game's that is swapped, and the one it is swapped for once it was made.
struct Swap {
    name: &'static str,
    patch: &'static Patch,
    made: OnceLock<Result<&'static [u8], &'static str>>,
    /// The pipelines the game has made with it so far, and those of them the layer refused.
    pipelines: AtomicU32,
    refused: AtomicU32,
    /// The log has had one of them.
    said: AtomicBool,
}
static SWAPPED: [Swap; 5] = [
    Swap::of("flake", &FLAKES),
    Swap::of("ground snow", &SNOW_PASS),
    Swap::of("far grass", &FAR_GRASS),
    Swap::of("far fields", &FAR_FIELDS),
    Swap::of("far fields near a fire", &FAR_FIELDS_BURN),
];

impl Swap {
    const fn of(name: &'static str, patch: &'static Patch) -> Swap {
        Swap { name, patch, made: OnceLock::new(), pipelines: AtomicU32::new(0), refused: AtomicU32::new(0), said: AtomicBool::new(false) }
    }

    /// A pipeline was made with ours: counted, and the first of each shader said once there is a log.
    fn put(&self, how: &str, hr: i32) {
        self.pipelines.fetch_add(1, Ordering::Relaxed);
        if hr < 0 {
            if self.refused.fetch_add(1, Ordering::Relaxed) < 3 {
                tracing::warn!("snow: a {how} with our {} shader was refused (hr {hr:#x})", self.name);
            }
        } else if LOG.load(Ordering::Acquire) && !self.said.swap(true, Ordering::Relaxed) {
            tracing::info!("snow: {} shader swapped in a {how} (hr {hr:#x})", self.name);
        }
    }

    /// In how many pipelines it is, for the log.
    fn many(&self) -> String {
        match (self.pipelines.load(Ordering::Relaxed), self.refused.load(Ordering::Relaxed)) {
            (n, 0) => n.to_string(),
            (n, bad) => format!("{n}, refused: {bad}"),
        }
    }
}

/// Which of them the game has made pipelines with, and how many.
fn in_use(of: &[Swap]) -> String {
    let one = |s: &Swap| if s.pipelines.load(Ordering::Relaxed) > 0 { format!("{} yes ({})", s.name, s.many()) } else { format!("{} no", s.name) };
    of.iter().map(one).collect::<Vec<_>>().join(", ")
}

// ------------------------------------------------------------------ memory

#[cfg(not(test))]
mod mem {
    use std::ffi::c_void;
    use windows_sys::Win32::System::Diagnostics::Debug::{FlushInstructionCache, ReadProcessMemory, WriteProcessMemory};
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_PROTECTION_FLAGS, PAGE_READONLY, PAGE_READWRITE, VirtualProtect, VirtualQuery,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    /// Reads `T` at `at`, or None where nothing is mapped.
    pub(super) fn rd<T: Copy>(at: usize) -> Option<T> {
        let mut v = std::mem::MaybeUninit::<T>::uninit();
        let mut got = 0usize;
        // SAFETY: the system checks the source; the target is ours.
        let ok = at != 0
            && unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const c_void, v.as_mut_ptr().cast(), size_of::<T>(), &mut got) } != 0;
        // SAFETY: filled completely when ok.
        (ok && got == size_of::<T>()).then(|| unsafe { v.assume_init() })
    }

    /// Fills `v` from `at`; false where not all of it is mapped.
    pub(super) fn rd_all<T: Copy>(at: usize, v: &mut [T]) -> bool {
        let (mut got, size) = (0usize, size_of_val(v));
        // SAFETY: the system checks the source; the target is ours.
        at != 0 && unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const c_void, v.as_mut_ptr().cast(), size, &mut got) } != 0 && got == size
    }

    /// Writes `v` over a constant of the title (read-only memory).
    pub(super) fn wr_const<T: Copy>(at: usize, v: T) -> bool {
        let mut old: PAGE_PROTECTION_FLAGS = 0;
        // SAFETY: the system checks the range.
        if unsafe { VirtualProtect(at as *const c_void, size_of::<T>(), PAGE_READWRITE, &mut old) } == 0 {
            return false;
        }
        let ok = wr(at, v);
        // SAFETY: as before.
        unsafe { VirtualProtect(at as *const c_void, size_of::<T>(), old, &mut old) };
        ok
    }

    /// Writes `v` at `at` where it is writable.
    pub(super) fn wr<T: Copy>(at: usize, v: T) -> bool {
        let mut put = 0usize;
        // SAFETY: the system checks the target.
        at != 0
            && unsafe { WriteProcessMemory(GetCurrentProcess(), at as *const c_void, (&raw const v).cast(), size_of::<T>(), &mut put) } != 0
            && put == size_of::<T>()
    }

    /// Writes a word of a buffer the graphics card reads; whether it is there then. A layer may
    /// keep such memory read-only until somebody writes there, and takes that write itself: a call
    /// of the system's does not get as far and fails. So then it is written as the game does it.
    pub(super) fn wr_shared(at: usize, v: u32) -> bool {
        if wr(at, v) && rd(at) == Some(v) {
            return true;
        }
        // SAFETY: plain data, filled in by the call.
        let (mut mi, size) = (unsafe { std::mem::zeroed::<MEMORY_BASIC_INFORMATION>() }, size_of::<MEMORY_BASIC_INFORMATION>());
        // SAFETY: the system says what it knows of the place.
        let known = at != 0 && unsafe { VirtualQuery(at as *const c_void, &mut mi, size) } != 0;
        let made_for_it = mi.State == MEM_COMMIT && mi.AllocationProtect & 0xFF == PAGE_READWRITE;
        if !known || !made_for_it || !matches!(mi.Protect & 0xFF, PAGE_READWRITE | PAGE_READONLY) {
            return false;
        }
        // SAFETY: a word of memory that was made to be written, inside the game's own lock for it.
        unsafe { (at as *mut u32).write_volatile(v) };
        rd(at) == Some(v)
    }

    /// Writes a pointer into read-only memory (an import or a method table).
    pub(super) fn put_ptr(slot: usize, value: usize) -> bool {
        let mut old: PAGE_PROTECTION_FLAGS = 0;
        // SAFETY: one pointer-sized slot of the title's, made writable for the write.
        unsafe {
            if VirtualProtect(slot as *const c_void, 8, PAGE_READWRITE, &mut old) == 0 {
                return false;
            }
            std::sync::atomic::AtomicUsize::from_ptr(slot as *mut usize).store(value, std::sync::atomic::Ordering::SeqCst);
            VirtualProtect(slot as *const c_void, 8, old, &mut old);
            FlushInstructionCache(GetCurrentProcess(), slot as *const c_void, 8);
        }
        true
    }
}

#[cfg(test)]
mod mem {
    use std::cell::RefCell;
    use std::collections::HashMap;

    thread_local! {
        /// The game's memory as a test wants it, byte by byte. There is nothing else.
        static THERE: RefCell<HashMap<usize, u8>> = RefCell::default();
    }

    /// Puts something there, for the test that runs now.
    pub(super) fn there<T: Copy>(at: usize, v: T) {
        // SAFETY: as many bytes as it has.
        let bytes = unsafe { std::slice::from_raw_parts((&raw const v).cast::<u8>(), size_of::<T>()) };
        THERE.with_borrow_mut(|m| m.extend(bytes.iter().enumerate().map(|(i, b)| (at + i, *b))));
    }

    pub(super) fn rd<T: Copy>(at: usize) -> Option<T> {
        let mut v = std::mem::MaybeUninit::<T>::uninit();
        let bytes: Vec<u8> = THERE.with_borrow(|m| (at..at.checked_add(size_of::<T>())?).map(|i| m.get(&i).copied()).collect::<Option<_>>())?;
        // SAFETY: filled completely, with what a `T` was made of.
        Some(unsafe {
            v.as_mut_ptr().cast::<u8>().copy_from(bytes.as_ptr(), bytes.len());
            v.assume_init()
        })
    }
    pub(super) fn rd_all<T: Copy>(at: usize, v: &mut [T]) -> bool {
        (0..v.len()).all(|i| rd(at + i * size_of::<T>()).map(|n| v[i] = n).is_some())
    }
    thread_local! {
        /// What is there can be written over, too, if this test wants that.
        pub(super) static WRITES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    pub(super) fn wr<T: Copy>(at: usize, v: T) -> bool {
        let can = WRITES.get() && rd::<T>(at).is_some();
        if can {
            there(at, v);
        }
        can
    }
    pub(super) fn wr_shared(_: usize, _: u32) -> bool {
        false
    }
    pub(super) fn put_ptr(_: usize, _: usize) -> bool {
        false
    }
    pub(super) fn wr_const<T: Copy>(_: usize, _: T) -> bool {
        false
    }
}

use mem::{put_ptr, rd, rd_all, wr, wr_const, wr_shared};
#[cfg(test)]
use mem::{WRITES, there};

#[path = "tracks.rs"]
mod tracks;
/// The snow seen to fly off cars.
#[path = "shed.rs"]
pub(crate) mod shed;
/// What the rotor of a low helicopter whirls up.
#[path = "rotor.rs"]
mod rotor;
/// How far from the camera the flakes fall.
#[path = "flakes.rs"]
pub(crate) mod flakes;
/// More rain farther off.
#[path = "showers.rs"]
mod showers;
/// What they do where they land.
#[path = "drops.rs"]
mod drops;
#[path = "kinds.rs"]
pub(crate) mod kinds;
/// How well rain is seen.
#[path = "seen.rs"]
mod seen;
/// Our shaders in Darner's pack.
#[path = "pack.rs"]
pub(crate) mod pack;
/// All of it red, for whoever wants that.
#[path = "blood.rs"]
mod blood;

/// Changes a value only when it differs (most ticks write nothing).
fn put<T: Copy + PartialEq>(at: usize, v: T) {
    if rd::<T>(at).is_some_and(|c| c != v) {
        wr(at, v);
    }
}

// ------------------------------------------------------------------ the shader swap

type CreateDevice = unsafe extern "system" fn(*mut u8, *mut u8, *const u8, *mut *mut u8) -> i32;
type Create = unsafe extern "system" fn(*mut u8, *mut u8, *const u8, *mut *mut u8) -> i32;

/// D3D12_SHADER_BYTECODE.
#[repr(C)]
#[derive(Clone, Copy)]
struct Bytecode {
    code: *const u8,
    size: usize,
}

/// The rebuilt shader, and which it is, when `code` is one of those swapped: built once
/// and kept for the process' life (a layer may keep the pointer).
fn patched_for(code: *const u8, size: usize) -> Option<(&'static [u8], &'static Swap)> {
    if code.is_null() {
        return None;
    }
    let swap = SWAPPED.iter().find(|s| s.patch.size == size)?;
    // SAFETY: the driver call this came with hands over `size` readable bytes.
    let src = unsafe { std::slice::from_raw_parts(code, size) };
    if !builder::is_target(swap.patch, src) {
        return None;
    }
    // Usually before the log is open: [`start`] says how it went. A panic here
    // would end the game (this runs inside the driver call), so none gets out.
    swap.made
        .get_or_init(|| {
            let e = match std::panic::catch_unwind(|| builder::build(swap.patch, src)) {
                Ok(Ok(b)) => {
                    let ours: &'static [u8] = Box::leak(b.into_boxed_slice());
                    if !DARNER.load(Ordering::Acquire) || pack::ready(swap.name, src, ours) {
                        return Ok(ours);
                    }
                    "it is not in Darner's pack yet"
                }
                Ok(Err(e)) => e,
                Err(_) => "a panic while rebuilding",
            };
            tracing::warn!("snow: {} shader NOT rebuilt: {e} (the game's own is used)", swap.name);
            Err(e)
        })
        .ok()
        .map(|b| (b, swap))
}

/// Bytes of a pipeline stream subobject (type included), console ABI; the
/// bool: it is a shader.
fn subobject(kind: u32) -> Option<(usize, bool)> {
    Some(match kind {
        1..=6 | 23 | 24 => (24, true),
        0 | 17 => (16, false),
        12 | 19 => (24, false),
        7 | 15 => (40, false),
        8 => (336, false),
        10 => (48, false),
        11 => (56, false),
        21 => (64, false),
        22 => (32, false),
        9 | 13 | 14 | 16 | 18 | 20 => (8, false),
        _ => return None,
    })
}

unsafe extern "system" fn my_stream(dev: *mut u8, desc: *mut u8, iid: *const u8, out: *mut *mut u8) -> i32 {
    // SAFETY: the original, saved before the hook went in.
    let orig: Create = unsafe { std::mem::transmute(ORIG_STREAM.load(Ordering::Acquire)) };
    // SAFETY: a D3D12_PIPELINE_STATE_STREAM_DESC { size, stream } from the game.
    unsafe {
        if !desc.is_null() {
            let size = desc.cast::<usize>().read_unaligned();
            let stream = desc.add(8).cast::<*mut u8>().read_unaligned();
            if !stream.is_null() && (8..1 << 20).contains(&size) {
                let mut at = 0usize;
                while at + 8 <= size {
                    let kind = stream.add(at).cast::<u32>().read_unaligned();
                    let Some((len, _)) = subobject(kind) else { break };
                    if kind == 2 && at + 24 <= size {
                        let ps = stream.add(at + 8).cast::<Bytecode>().read_unaligned();
                        if let Some((new, swap)) = patched_for(ps.code, ps.size) {
                            let mut copy = std::slice::from_raw_parts(stream, size).to_vec();
                            copy[at + 8..at + 24].copy_from_slice(&[(new.as_ptr() as usize).to_le_bytes(), new.len().to_le_bytes()].concat());
                            let mut nd = [size, copy.as_mut_ptr() as usize];
                            let hr = orig(dev, nd.as_mut_ptr().cast(), iid, out);
                            swap.put("pipeline stream", hr);
                            return hr;
                        }
                        break;
                    }
                    at += len;
                }
            }
        }
        orig(dev, desc, iid, out)
    }
}

unsafe extern "system" fn my_gfx(dev: *mut u8, desc: *mut u8, iid: *const u8, out: *mut *mut u8) -> i32 {
    use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READWRITE, PAGE_READWRITE, VirtualQuery};
    // SAFETY: the original, saved before the hook went in.
    let orig: Create = unsafe { std::mem::transmute(ORIG_GFX.load(Ordering::Acquire)) };
    // SAFETY: a D3D12_GRAPHICS_PIPELINE_STATE_DESC: root signature, VS, PS.
    unsafe {
        if !desc.is_null() {
            let ps = desc.add(8 + size_of::<Bytecode>()).cast::<Bytecode>();
            let old = ps.read_unaligned();
            let mut mi: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
            if let Some((new, swap)) = patched_for(old.code, old.size)
                && VirtualQuery(ps.cast(), &mut mi, size_of::<MEMORY_BASIC_INFORMATION>()) != 0
                && mi.Protect & (PAGE_READWRITE | PAGE_EXECUTE_READWRITE) != 0
            {
                ps.write_unaligned(Bytecode { code: new.as_ptr(), size: new.len() });
                let hr = orig(dev, desc, iid, out);
                ps.write_unaligned(old);
                swap.put("graphics description", hr);
                return hr;
            }
        }
        orig(dev, desc, iid, out)
    }
}

static UNHOOKABLE: AtomicBool = AtomicBool::new(false);

/// How far snow is to fall and how much, which kind of it, and whether rain is to fall farther off than the
/// game has it, by the settings' file: this early they are not read yet.
fn falls() -> ([u8; 2], u8, bool) {
    use crate::settings as s;
    let file = crate::vh::api().and_then(|a| Some(crate::folder(a.module)?.join(format!("{}.ini", crate::NAME))));
    let of = |i: usize| file.as_ref().map_or(s::CHOICES[i].default, |f| s::peek(f, i));
    ([s::SNOW_FAR, s::SNOW_AMOUNT].map(of), of(s::SNOW_TYPE), of(s::RAIN_FAR) != 0)
}

fn hook_device(dev: usize) {
    // Two threads may find it: hooked twice it would call itself.
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if dev != 0 {
        let (chosen, kind, rain) = falls();
        flakes::room(BASE.load(Ordering::Acquire), chosen, kinds::most(kind), rain);
    }
    if dev == 0 || UNHOOKABLE.load(Ordering::Acquire) || HOOKED.load(Ordering::Acquire) != 0 {
        return;
    }
    let Some(vt) = rd::<usize>(dev) else { return };
    let (Some(gfx), Some(stream)) = (rd::<usize>(vt + 8 * SLOT_GRAPHICS), rd::<usize>(vt + 8 * SLOT_STREAM)) else {
        tracing::warn!("snow: device table unreadable");
        return;
    };
    if gfx == 0 || stream == 0 {
        tracing::warn!("snow: device table incomplete");
        return;
    }
    ORIG_GFX.store(gfx, Ordering::Release);
    ORIG_STREAM.store(stream, Ordering::Release);
    if put_ptr(vt + 8 * SLOT_STREAM, my_stream as *const () as usize) && put_ptr(vt + 8 * SLOT_GRAPHICS, my_gfx as *const () as usize) {
        HOOKED.store(vt, Ordering::Release);
        tracing::info!("snow: device {dev:#x} hooked (table {vt:#x})");
    } else {
        // As it was, and not tried again: ours would be taken for the device's own.
        put_ptr(vt + 8 * SLOT_STREAM, stream);
        UNHOOKABLE.store(true, Ordering::Release);
        tracing::warn!("snow: could not hook the device table");
    }
}

unsafe extern "system" fn my_create_device(a: *mut u8, b: *mut u8, iid: *const u8, out: *mut *mut u8) -> i32 {
    // SAFETY: the import's own function, saved before the hook went in.
    let orig: CreateDevice = unsafe { std::mem::transmute(ORIG_CREATE.load(Ordering::Acquire)) };
    // SAFETY: the game's own call, passed on unchanged.
    let hr = unsafe { orig(a, b, iid, out) };
    // SAFETY: the device just made, when it was.
    if hr >= 0 && !out.is_null() && !unsafe { *out }.is_null() {
        hook_device(unsafe { *out } as usize);
    }
    hr
}

// ------------------------------------------------------------------ install

/// Whether the imports of the title at `base` are filled in. Until then the place for one holds where its name is in the
/// image: a small number, no address. A device that is there tells of it, too.
pub(crate) fn bound(base: usize) -> bool {
    let at = |rva: usize| rd::<usize>(base + rva).unwrap_or(0);
    at(RVA_DEVICE) != 0 || (crate::loader::image_size(base)..1 << 47).contains(&at(RVA_IAT_CREATE))
}

/// From DllMain: hook the device's making as early as can be, before the game
/// makes its pipelines. `base`: the title of build 1.0.2.1 (checked by the caller).
pub(crate) fn early(base: usize) {
    if base == 0 || BASE.load(Ordering::Acquire) != 0 {
        return;
    }
    if !claim("DWSSnow-run") {
        return; // an old DWSSnow.asi does it
    }
    // Before the first pipeline can come by.
    let exe = std::env::current_exe().ok();
    if exe.as_ref().and_then(|p| p.file_name()).is_some_and(|n| is_darner(&n.to_string_lossy())) {
        DARNER.store(true, Ordering::Release);
        pack::begin(exe);
    }
    BASE.store(base, Ordering::Release);
    OURS.store(true, Ordering::Release);
    if let Some(dev) = rd::<usize>(base + RVA_DEVICE).filter(|&d| d != 0) {
        hook_device(dev);
        return;
    }
    let slot = base + RVA_IAT_CREATE;
    match rd::<usize>(slot) {
        Some(orig) if orig != 0 => {
            ORIG_CREATE.store(orig, Ordering::Release);
            if !put_ptr(slot, my_create_device as *const () as usize) {
                ORIG_CREATE.store(0, Ordering::Release);
            }
        }
        _ => {}
    }
    // Darner makes the device another way, and the game makes most of its pipelines right after: looked for until it is there.
    if DARNER.load(Ordering::Acquire) {
        let look = move || {
            for _ in 0..120_000 {
                if HOOKED.load(Ordering::Acquire) != 0 {
                    return;
                }
                if let Some(dev) = rd::<usize>(base + RVA_DEVICE).filter(|&d| d != 0) {
                    return hook_device(dev);
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        let _ = std::thread::Builder::new().name("dws-device".into()).spawn(look);
    }
}

/// Whether this is the first in the process to take the lock `name`. One snow per process: the same
/// lock the old DWSSnow.asi takes, so whichever comes first does it and the other stays idle.
#[cfg(not(test))]
pub(crate) fn claim(name: &str) -> bool {
    use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentProcessId};
    // SAFETY: plain calls; the handle is kept for the process' life.
    unsafe {
        let name: Vec<u16> = format!("Local\\{name}-{}", GetCurrentProcessId()).encode_utf16().chain([0]).collect();
        let h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        !h.is_null() && GetLastError() != ERROR_ALREADY_EXISTS
    }
}

#[cfg(test)]
pub(crate) fn claim(_: &str) -> bool {
    false
}

/// From the script's start: the log of what [`early`] did, and the half-second
/// switches on a thread of their own.
pub(crate) fn start() {
    if !OURS.load(Ordering::Acquire) {
        if legacy::present() {
            tracing::info!("snow: an old DWSSnow.asi does the snow (it can be deleted: this mod has it now)");
        }
        return;
    }
    // The game makes nearly all of its pipelines while it loads, whatever is to be seen later, and
    // that is before there is a log: those with the plants far off are among them at every start. The
    // others come when something is first drawn with them.
    LOG.store(true, Ordering::Release);
    if DARNER.load(Ordering::Acquire) {
        tracing::info!("snow: Darner's pack: {}", pack::state());
    }
    for s in &SWAPPED {
        match s.made.get() {
            Some(Ok(b)) => tracing::info!("snow: {} shader rebuilt ({} -> {} bytes), swapped while the game loaded (pipelines: {})", s.name, s.patch.size, b.len(), s.many()),
            Some(Err(e)) => tracing::warn!("snow: {} shader NOT rebuilt: {e} (the game's own is used)", s.name),
            None => tracing::info!("snow: {} shader: no pipeline with it yet", s.name),
        }
    }
    match HOOKED.load(Ordering::Acquire) {
        0 if ORIG_CREATE.load(Ordering::Acquire) != 0 => tracing::info!("snow: waiting for the device"),
        0 => tracing::info!("snow: no device hook yet"),
        vt => tracing::info!("snow: device hooked (table {vt:#x})"),
    }
    let _ = std::thread::Builder::new().name("dws-snow".into()).spawn(worker);
}

// ------------------------------------------------------------------ the switches

#[derive(Default)]
struct Saved {
    rend: usize,
    r220: u32,
    r810: u8,
    pass: u8,
    tex: u64,
    frac: f32,
}

/// The game's lock for writing a GPU buffer (here the drop settings).
#[repr(C, align(16))]
struct Lock([u8; 64]);

/// Puts one number in the flakes' settings for the shaders, where one that is `known` is; whether
/// it is there then.
fn drop_number(base: usize, at: usize, v: f32, known: impl Fn(f32) -> bool) -> bool {
    let is = |r: drops::Record| f32::from_bits(r[at / 4]);
    drop_words(base, &[]).map(is).is_some_and(|w| w == v || known(w) && drop_words(base, &[(at, v.to_bits())]).map(is) == Some(v))
}

/// Puts words in the flakes' settings for the shaders (where, what), and gives all of them as they
/// are then.
fn drop_words(base: usize, put: &[(usize, u32)]) -> Option<drops::Record> {
    kind_words(base, SNOW_RECORD, put)
}

/// The same for any of what can fall, by its place in the game's table, inside the game's own
/// buffer lock.
fn kind_words(base: usize, kind: usize, put: &[(usize, u32)]) -> Option<drops::Record> {
    let obj = rd::<usize>(base + RVA_DROPS).filter(|&o| o != 0)?;
    let (cnt, stride) = (rd::<u32>(obj + 0x08)?, rd::<u32>(obj + 0x0C)? & 0xFFFF);
    if cnt != 0x1A || stride as usize != drops::RECORD || kind >= cnt as usize {
        return None;
    }
    let mut lk = Lock([0; 64]);
    lk.0[0x30..0x38].copy_from_slice(&(obj as u64).to_le_bytes());
    lk.0[0x3C] = 3;
    // SAFETY: the game's own lock and unlock for this buffer, in its way.
    unsafe {
        let lock: unsafe extern "C" fn(*mut u8) -> u8 = std::mem::transmute(base + RVA_TEXLOCK);
        let unlock: unsafe extern "C" fn(*mut u8) = std::mem::transmute(base + RVA_TEXUNLOCK);
        let ok = lock(lk.0.as_mut_ptr());
        let p = usize::from_le_bytes(lk.0[..8].try_into().unwrap());
        let mut got = None;
        if ok != 0 && p != 0 {
            let of = p + kind * drops::RECORD;
            for (at, v) in put {
                wr_shared(of + at, *v);
            }
            got = rd(of);
        }
        unlock(lk.0.as_mut_ptr());
        got
    }
}

/// The game re-reads the snow mode into its height limit (R+0x3E8: 512 m
/// without snow, 0 with it) only once the camera is more than 1 m from the spot
/// kept at R+0x3F0. Moving that spot away has it re-check on the next frame
/// instead of waiting for the player to walk.
fn recheck(r: usize) {
    if let Some(x) = rd::<f32>(r + 0x3F0).filter(|x| !x.is_nan()) {
        wr(r + 0x3F0, x + 100.0);
    }
}

/// The area (x, y from its south-west corner, in m) around Vice City where the
/// snow near the camera comes from the game's cover tiles instead of the ground
/// texture. The game has no tiles, so there the ground near the camera is bare.
const AREA_FROM: [f32; 2] = [-3584.0, -4096.0];
/// With its south-west corner here nothing is inside, and the ground texture is
/// used everywhere, as outside the city.
const NOWHERE: [f32; 2] = [1.0e9, 1.0e9];

static AREA_REFUSED: AtomicBool = AtomicBool::new(false);

/// Where the terrain's shaders begin to turn the ground's normal towards the camera where grass
/// grows, and where they do it most (m): no blades are drawn there, and the ground is to look like
/// them. Snow on it would be lit as if it leaned to whoever looks, so it is another white than the
/// snow nearer by, and than the road's. Read by the game each frame.
const RVA_FAR_BLADES: usize = 0x68B_A328;
/// Plants lower than this (m) are white with snow where the game draws them as mere pictures, some
/// hundred metres off and more: the fields. Higher ones, the woods, are left as they are. 0: none.
const FIELDS_TO: f32 = 4.5;
/// What [`super::patch::FAR_FIELDS`] knows our two numbers by: never near it with the game's own.
const FIELDS_MARK: f32 = 100.0;
/// Beyond all there is to see: the ground is lit as what it is. The game hands its shaders the
/// first of the two over the way between them, so that way says [`FIELDS_TO`] to the plants' one.
const NO_BLADES: [f32; 2] = [1.0e6, 1.0e6 + 1.0e6 / (FIELDS_MARK + FIELDS_TO)];

/// What is to be written over the two numbers that are there `is`, if anything, and the game's own
/// ones, kept while ours are in.
fn blades(is: [f32; 2], on: bool, kept: Option<[f32; 2]>) -> (Option<[f32; 2]>, Option<[f32; 2]>) {
    let known = (0.0..=5000.0).contains(&is[0]) && (is[0]..=10000.0).contains(&is[1]);
    match (on, is == NO_BLADES) {
        (true, false) if known => (Some(NO_BLADES), Some(is)),
        (true, _) => (None, kept),
        (false, true) => (kept, None),
        (false, false) => (None, None),
    }
}

/// While snow lies: no such grass, else the game's.
fn far_blades(base: usize, on: bool, kept: &mut Option<[f32; 2]>) {
    let at = base + RVA_FAR_BLADES;
    let Some(is) = rd::<[f32; 2]>(at) else { return };
    let (to, own) = blades(is, on, *kept);
    if to.is_some_and(|to| !wr(at, to)) {
        return;
    }
    if own != *kept
        && let Some([from, all]) = own
    {
        tracing::info!("snow: the ground looks like grass from {from:.0} m on, all of it from {all:.0} m; not while snow lies");
    }
    *kept = own;
}

/// Whether the ground texture is to be used in the city too.
fn whole_map(base: usize, on: bool) {
    let (was, to) = if on { (AREA_FROM, NOWHERE) } else { (NOWHERE, AREA_FROM) };
    let at = base + RVA_CITY_AREA;
    if rd::<[f32; 2]>(at) != Some(was) {
        return; // done already, or not the area we know
    }
    if wr_const(at, to) && rd::<[f32; 2]>(at) == Some(to) {
        tracing::info!("snow: near the camera in the city: {}", if on { "the ground texture too" } else { "the game's own again" });
    } else if !AREA_REFUSED.swap(true, Ordering::Relaxed) {
        // Tried again at every look, said once.
        tracing::warn!("snow: the city's area cannot be changed");
    }
}

/// The ground snow's look (R+0x2B0): 13 numbers for the terrain, then the same 13 for
/// all else (trees, roofs, objects).
type Look = [f32; 26];
const LOOK_BUF: usize = 0x2B0;
/// How far a surface may lean before no snow stays on it (0.2 and 0.3 in the game:
/// snow only where it is almost level), and how strongly the snow covers. The game's
/// numbers leave the lawns' and fields' rough texture bare: white near the player,
/// where blades of grass are drawn over it, and green farther off.
/// +0x04 and +0x08: how near the camera the game's cover tiles take the ground texture's
/// place. They are empty, so nowhere, or as far as the tracks' own picture goes.
const LOOK_SET: [(usize, f32); 2] = [(13 + 6, 0.9), (13 + 10, 4.0)];
const NO_TILES: [f32; 2] = [0.0, 1.0];
/// One of the two numbers (+0x1C, +0x20) no shader of the snow reads, of all but the terrain:
/// [`ON_CARS`] in it lets the snow lie on vehicles (see [`SNOW_PASS`]).
const CARS_AT: usize = 13 + 8;
/// The terrain's: less cover (+0x14, a full one is 0.75 then) with more strength and lean for
/// it, so that all of it looks as with 0, 1 and 4 here, up to a lean of 60 degrees whatever
/// the pass' grain. And snow is drawn from a strength of 0.075 on (+0x30, 0.7 in the game: a
/// hard edge), so a cover of 0.3 to 0.5 is thinner snow. The tracks' EDGE goes with these.
const LEVEL: [(usize, f32); 4] = [(5, -0.25), (6, 1.0 / 0.75), (10, 4.0 / 0.75), (12, 0.075)];
/// From the whole strength on the terrain may lean twice as much, and more with more of it: under
/// a full cover all that does not face down is white. Its texture is so rough that much of it is
/// steeper than those 60 degrees: dark spots between the blades near the player, and farther off,
/// where no blades are drawn, whole fields that turned white only as one came near.
const ROUGH: f32 = 2.0;
/// All else gets snow from less cover on, too: tracks on it are to have a soft edge, and a tree
/// above a vehicle is not to lose its own, as the cover there says how much is on that.
const LEVEL_ELSE: (usize, f32) = (13 + 12, 0.075);
/// For each choice of the snow's strength: how far the look is ours in how much may lean and how
/// soon the snow covers it (0: the game's own numbers, where only what is almost level is white),
/// and how much of the ground's colour the snow hides. The one without a change is [`WHOLE`].
const STRENGTHS: [[f32; 2]; 8] = [[0.0, 0.7], [0.35, 0.8], [0.7, 0.9], [1.0, 1.0], [1.2, 1.0], [1.5, 1.0], [2.0, 1.0], [3.0, 1.0]];
const WHOLE: usize = 3;
/// Snow gathers on vehicles while it falls, in about this long (s), and stays on those that stand
/// as long as it stays on the ground: only without that it melts, in the other.
const GATHERS: f32 = 240.0;
const MELTS: f32 = 300.0;
/// Those parked before have theirs as the ground does, but not from one frame to the next (s).
const COMES: f32 = 3.0;
/// The tracks have their own picture in place of the tiles.
static NEAR_TILE: AtomicBool = AtomicBool::new(false);

static LOOK_SAID: AtomicBool = AtomicBool::new(false);

/// The look the snow is to have, from the game's own, with this strength.
fn fuller(own: &Look, tiles: [f32; 2], [ours, hides]: [f32; 2]) -> Look {
    let mut to = *own;
    // To the bit the one or the other at 0 and 1; only the lean goes beyond.
    let between = |a: f32, b: f32, by: f32| a * (1.0 - by) + b * by;
    for (at, v) in LOOK_SET {
        to[at] = between(own[at], own[at].max(v), if at == 13 + 6 { ours } else { ours.min(1.0) });
    }
    for (at, v) in LEVEL.into_iter().chain([LEVEL_ELSE]) {
        to[at] = v;
    }
    if ours < 1.0 {
        // The terrain's lean and strength count for a cover of 0.75.
        for at in [6, 10] {
            to[at] = between(own[at] / 0.75, to[at], ours);
        }
    } else {
        to[6] *= ROUGH * ours;
    }
    for at in [0, 13] {
        to[at] *= hides;
    }
    for at in [1, 13 + 1] {
        to[at..at + 2].copy_from_slice(&tiles);
    }
    to
}

/// Puts the look in the game's buffer: `on` ours, with this much snow on `cars` (0 to 1), else the
/// game's own again. Only where the buffer holds the one or the other.
fn full_cover(base: usize, r: usize, on: bool, cars: f32, strength: usize) {
    let Some(own) = rd::<Look>(base + RVA_LOOK).filter(|l| l.iter().all(|f| f.is_finite() && f.abs() < 1.0e6)) else { return };
    let ours = STRENGTHS.map(|s| [NO_TILES, tracks::NEAR_LOOK].map(|t| fuller(&own, t, s)));
    let mut to = if on { ours[strength.min(ours.len() - 1)][usize::from(NEAR_TILE.load(Ordering::Acquire))] } else { own };
    if on && cars > 0.0 {
        to[CARS_AT] = ON_CARS[1] + (ON_CARS[0] - ON_CARS[1]) * cars;
    }
    // Whatever is said there of the vehicles.
    let known = |n: &Look| {
        let mut n = *n;
        n[CARS_AT] = own[CARS_AT];
        n == own || ours.as_flattened().contains(&n)
    };
    let Some(obj) = rd::<usize>(r + LOOK_BUF).filter(|&o| o != 0) else { return };
    if (rd::<u32>(obj + 0x08), rd::<u32>(obj + 0x0C).map(|s| s & 0xFFF)) != (Some(2), Some(0x34)) {
        return;
    }
    let mut lk = Lock([0; 64]);
    lk.0[0x30..0x38].copy_from_slice(&(obj as u64).to_le_bytes());
    lk.0[0x3C] = 3;
    // SAFETY: the game's own lock and unlock for this buffer, in its way.
    let now = unsafe {
        let lock: unsafe extern "C" fn(*mut u8) -> u8 = std::mem::transmute(base + RVA_TEXLOCK);
        let unlock: unsafe extern "C" fn(*mut u8) = std::mem::transmute(base + RVA_TEXUNLOCK);
        let ok = lock(lk.0.as_mut_ptr());
        let p = usize::from_le_bytes(lk.0[..8].try_into().unwrap());
        let now = if ok != 0 && p != 0 { rd::<Look>(p) } else { None };
        if now.is_some_and(|n| n != to && known(&n)) {
            wr(p, to);
        }
        unlock(lk.0.as_mut_ptr());
        now
    };
    if now.is_some_and(|n| n != to && known(&n)) {
        if !on || now == Some(own) {
            tracing::info!("snow: {}", if on { "fuller cover on grass, slopes, trees and roofs" } else { "the game's own cover again" });
        }
        if now.is_some_and(|n| (n[CARS_AT] < 0.0) != (to[CARS_AT] < 0.0)) {
            tracing::info!("snow: on vehicles: {}", to[CARS_AT] < 0.0);
        }
    } else if now != Some(to) && !LOOK_SAID.swap(true, Ordering::Relaxed) {
        // Tried again at every look, said once.
        tracing::warn!("snow: the ground snow's look is not the one known: {now:?}");
    }
}

/// What is to be blood: the falling snow, the rain.
fn red() -> [bool; 2] {
    blood::wanted(crate::settings::value(crate::settings::BLOOD))
}

/// The snow on vehicles `passed` seconds later; `flags` as [`set`] has them, 0 or less for none.
fn gathered(now: f32, passed: f32, flags: i32) -> f32 {
    let more = match flags.max(0) {
        f if f & FALLING != 0 => passed / GATHERS,
        f if f & GROUND != 0 => 0.0,
        _ => -passed / MELTS,
    };
    (now + more).clamp(0.0, 1.0)
}

struct Worker {
    saved: Option<Saved>,
    ground_was: Option<bool>,
    built_was: Option<bool>,
    rechecks: u32,
    next_recheck: u64,
    said: i32,
    far: flakes::Far,
    showers: showers::Showers,
    drops: drops::Drops,
    tracks: tracks::Tracks,
    /// How much snow lies on vehicles that were out since it began to fall (0 to 1), and when that
    /// was worked out; and on those that were parked before, as all are shown that [`tracks`] does
    /// not show otherwise.
    on_cars: f32,
    parked: f32,
    on_cars_at: u64,
    /// The game's own two numbers of [`RVA_FAR_BLADES`], while ours are in.
    blades: Option<[f32; 2]>,
    rain: seen::Rain,
    puddles: blood::Puddles,
    rotor: rotor::Rotor,
}

impl Worker {
    fn restore(&mut self, base: usize) {
        self.no_more(base, ticks());
        self.rotor.let_go(base);
        tracks::Ground::look(false);
        let Some(s) = self.saved.take() else { return };
        self.tracks.stop(base, time());
        if rd::<usize>(base + RVA_SNOWREND) == Some(s.rend) {
            wr(s.rend + 0x220, s.r220);
            wr(s.rend + 0x810, s.r810);
            full_cover(base, s.rend, false, 0.0, WHOLE);
        }
        whole_map(base, false);
        far_blades(base, false, &mut self.blades);
        wr(base + RVA_GROUNDTEX, s.tex);
        wr(base + RVA_PRECIP + 8, s.frac);
        wr(base + RVA_DRAWPASS, s.pass);
        tracing::info!("snow: off, the game's own values back");
    }

    /// At each look while no snow of ours falls: once the last flakes are down all is the game's.
    fn no_more(&mut self, base: usize, now: u64) {
        let last = self.far.back(base, now);
        let words = |put: &[(usize, u32)]| drop_words(base, put);
        self.drops.keep(false, last, None, (drops::glow(base, &flakes::GAME), red()[0]), &words);
    }

    fn tick(&mut self, base: usize, flags: i32, now: u64) {
        let r = rd::<usize>(base + RVA_SNOWREND).unwrap_or(0);
        let white = rd::<u64>(base + RVA_WHITETEX).unwrap_or(0);
        if r == 0 || white == 0 || rd::<usize>(base + RVA_DROPS).unwrap_or(0) == 0 {
            return; // not in the world yet
        }
        let [snow_red, rain_red] = red();
        let copy = rd::<usize>(base + RVA_DROPS).unwrap_or(0);
        let [far, seen, quick] = [crate::settings::RAIN_FAR, crate::settings::RAIN_SEEN, crate::settings::RAIN_QUICK].map(crate::settings::value);
        self.showers.quick(quick);
        self.rain.look(base, (rain_red, seen), copy, &flakes::GAME, |kind, put| kind_words(base, kind, put));
        self.puddles.look(base, rain_red, rd::<[f32; 3]>, wr::<[f32; 3]>);
        let falling = flags.max(0) & FALLING != 0;
        // No rain and no hail of the game's while flakes are still made larger: it would be, too.
        if !falling && !self.far.lets_go(base, now) {
            return;
        }
        self.showers.snow(falling.then(|| crate::settings::value(crate::settings::SNOW_QUICK)));
        // After the rain has its light: what falls farther off is made into the same.
        if falling {
            self.showers.none();
        } else {
            let on = self.showers.look(base, [far, seen], &self.rain, self.far.more(), &flakes::GAME, &|kind, put| kind_words(base, kind, put));
            self.far.rains(on);
        }
        let passed = time().saturating_sub(self.on_cars_at).min(1000) as f32 / 1000.0;
        (self.on_cars, self.on_cars_at) = (gathered(self.on_cars, passed, flags), time());
        self.parked = match flags.max(0) & GROUND != 0 {
            true if self.tracks.lies() => (self.parked + passed / COMES).min(1.0),
            true => self.on_cars, // all have the same without the tracks
            false => 0.0,
        };
        shed::lies(self.parked);
        if flags == 0 {
            self.restore(base);
            if self.ground_was == Some(true) {
                recheck(r);
            }
            self.ground_was = Some(false);
            return;
        }
        // In a new world the tracks begin again, and what is ours by now is not the game's.
        let mut kept = None;
        if self.saved.as_ref().is_some_and(|s| s.rend != r) {
            self.tracks.stop(base, time());
            kept = self.saved.take().map(|s| (s.frac, s.pass));
        }
        let s = self.saved.get_or_insert_with(|| Saved {
            rend: r,
            r220: rd(r + 0x220).unwrap_or(0),
            r810: rd(r + 0x810).unwrap_or(0),
            tex: rd(base + RVA_GROUNDTEX).unwrap_or(0),
            frac: kept.map_or_else(|| rd(base + RVA_PRECIP + 8).unwrap_or(-1.0), |k| k.0),
            pass: kept.map_or_else(|| rd(base + RVA_DRAWPASS).unwrap_or(0), |k| k.1),
            ..Saved::default()
        });
        let ground = flags & GROUND != 0;
        if ground {
            put(r + 0x220, 2u32);
            put(r + 0x810, 1u8);
            // With tracks the texture and the area are theirs.
            if !self.tracks.lies() {
                put(base + RVA_GROUNDTEX, white);
                whole_map(base, true);
            }
            far_blades(base, true, &mut self.blades);
            let built = rd::<u32>(r + 0x218).unwrap_or(0) != 0;
            if !built {
                self.tracks.pause();
            }
            let cars = crate::settings::value(crate::settings::SNOW_CARS) != 0 && !plain();
            let strength = usize::from(crate::settings::value(crate::settings::SNOW_STRENGTH));
            tracks::Ground::look(built);
            full_cover(base, r, true, if cars { (self.parked * 32.0).round() / 32.0 } else { 0.0 }, strength);
            if self.ground_was != Some(true) {
                recheck(r);
            }
            // Until the cover is built (R+0x218), the re-check again each second.
            if built {
                if self.built_was != Some(true) {
                    tracing::info!("snow: ground cover built ({} re-checks)", self.rechecks);
                }
                self.rechecks = 0;
            } else {
                if self.built_was != Some(false) {
                    self.rechecks = 0;
                    self.next_recheck = 0;
                }
                if self.rechecks < 120 && now >= self.next_recheck {
                    recheck(r);
                    self.rechecks += 1;
                    self.next_recheck = now + 1000;
                }
            }
            self.built_was = Some(built);
        } else {
            self.tracks.stop(base, time());
            put(r + 0x220, s.r220);
            put(r + 0x810, s.r810);
            put(base + RVA_GROUNDTEX, s.tex);
            whole_map(base, false);
            far_blades(base, false, &mut self.blades);
            tracks::Ground::look(false);
            full_cover(base, r, false, 0.0, WHOLE);
            if self.ground_was == Some(true) {
                recheck(r);
            }
        }
        self.ground_was = Some(ground);
        if flags & FALLING != 0 {
            put(base + RVA_PRECIP + 8, 1.0f32);
            put(base + RVA_DRAWPASS, 1u8);
            use crate::settings as s;
            let of = s::value(s::SNOW_TYPE);
            let kind = kinds::of(of, BY_WEATHER.load(Ordering::Relaxed));
            self.far.tick(base, now, [s::SNOW_FAR, s::SNOW_AMOUNT].map(s::value), kind, kinds::most(of));
            let words = |put: &[(usize, u32)]| drop_words(base, put);
            self.drops.keep(true, false, self.far.depth(), (drops::glow(base, &flakes::GAME), snow_red), &words);
            self.far.beyond(base, &|kind, put| kind_words(base, kind, put));
        } else {
            let (frac, pass) = (s.frac, s.pass);
            self.no_more(base, now);
            put(base + RVA_PRECIP + 8, frac);
            put(base + RVA_DRAWPASS, pass);
        }
        if self.said != flags {
            self.said = flags;
            tracing::info!("snow: ground {}, falling {}", flags & GROUND != 0, flags & FALLING != 0);
        }
    }
}

#[cfg(test)]
mod swap_tests {
    use super::*;

    #[test]
    fn darner_is_known_by_its_name() {
        assert!(is_darner("darner.exe") && is_darner("Darner.exe"));
        assert!(!["larp.exe", "larp-more-better.exe", "victory.exe", ""].iter().any(|l| is_darner(l)));
    }

    /// Each shader is counted by itself, whether there is a log or not, and those the layer refuses too.
    #[test]
    fn the_log_knows_which_shaders_are_in_use() {
        let all = [Swap::of("flake", &FLAKES), Swap::of("far fields", &FAR_FIELDS), Swap::of("far grass", &FAR_GRASS)];
        assert_eq!(in_use(&all), "flake no, far fields no, far grass no");
        (0..2).for_each(|_| all[0].put("pipeline stream", 0));
        [0, 0x8007_0057_u32 as i32].iter().for_each(|hr| all[1].put("pipeline stream", *hr));
        assert_eq!(in_use(&all), "flake yes (2), far fields yes (2, refused: 1), far grass no");
        assert!(all.iter().all(|s| !s.said.load(Ordering::Relaxed)), "no log yet");
    }

    /// No two of them can be taken for one another: they are looked for by their size first.
    #[test]
    fn each_shader_has_a_size_of_its_own() {
        for (i, a) in SWAPPED.iter().enumerate() {
            assert!(SWAPPED[i + 1..].iter().all(|b| a.patch.size != b.patch.size && a.name != b.name), "{}", a.name);
        }
    }
}

#[cfg(test)]
mod look_tests {
    use super::*;

    /// The snow pass' rule for how much snow a place gets, from its shader: the cover, its
    /// own grain (0 to 2) and how level it is (1: all).
    fn shown(l: &Look, cover: f32, grain: f32, level: f32) -> f32 {
        let by = (cover + l[5]).clamp(0.0, 1.0);
        let v = (grain + (cover - grain) * by) * by;
        let lean = (v * l[6]).max(0.1);
        if cover <= 0.0 || v < l[12] { 0.0 } else { (v * l[10] * (level - 1.0 + lean) / lean).clamp(0.0, 1.0) * l[0] }
    }

    /// The game's own numbers, read from it once.
    const OWN: [f32; 13] = [1.0, 1.0 / 30.0, -4.3264, 160.0, 12.0, 0.0, 0.2, 1.0, 1.0, 1.246, 1.168, 0.521, 0.7];

    #[test]
    fn the_full_cover_looks_as_before_and_less_is_thinner() {
        let own: Look = std::array::from_fn(|i| if i == 13 + 6 { 0.3 } else { OWN[i % 13] });
        let to = fuller(&own, NO_TILES, STRENGTHS[WHOLE]);
        let mut before = own;
        (before[6], before[10]) = (1.0, 4.0);
        for grain in (0..=20).map(|i| i as f32 * 0.1) {
            for level in (50..=100).map(|i| i as f32 * 0.01) {
                assert!((shown(&to, 1.0, grain, level) - shown(&before, 1.0, grain, level)).abs() < 1e-3, "{grain} {level}");
            }
            assert_eq!(shown(&to, 0.26, grain, 1.0), 0.0);
        }
        let thin: Vec<f32> = (0..=20).map(|i| shown(&to, 0.3 + i as f32 * 0.01, 1.0, 1.0)).collect();
        assert!(thin.windows(2).all(|w| w[1] >= w[0]) && thin.iter().filter(|v| (0.3..0.95).contains(*v)).count() > 8, "{thin:?}");
    }

    /// Rough ground is as white as level ground under a full cover, whatever the pass' grain, and
    /// where a track is thin snow on level ground it is as before.
    #[test]
    fn no_rough_ground_stays_bare_under_a_full_cover() {
        let own: Look = std::array::from_fn(|i| if i == 13 + 6 { 0.3 } else { OWN[i % 13] });
        for (n, s) in STRENGTHS.iter().enumerate().skip(WHOLE) {
            let to = fuller(&own, NO_TILES, *s);
            let mut before = to;
            before[6] = 1.0 / 0.75;
            for grain in (0..=20).map(|i| i as f32 * 0.1) {
                assert!((0..=20).all(|i| shown(&to, 1.0, grain, i as f32 * 0.05) > 0.999), "{n} {grain}");
                assert!(shown(&to, 1.0, grain, -0.2) > 0.55, "{n} {grain}");
                for cover in (0..=20).map(|i| i as f32 * 0.05) {
                    assert!((shown(&to, cover, grain, 1.0) - shown(&before, cover, grain, 1.0)).abs() < 1e-5);
                }
            }
        }
        // Less snow than the whole: as before, too.
        assert!((fuller(&own, NO_TILES, STRENGTHS[2])[6] - (OWN[6] / 0.75 * 0.3 + 0.7 / 0.75)).abs() < 1e-5);
    }

    /// The game's own two distances are kept, and come back as they were.
    #[test]
    fn the_grounds_own_grass_comes_back() {
        let own = [125.0, 225.0];
        assert_eq!(blades(own, true, None), (Some(NO_BLADES), Some(own)));
        assert_eq!(blades(NO_BLADES, true, Some(own)), (None, Some(own)));
        assert_eq!(blades(NO_BLADES, false, Some(own)), (Some(own), None));
        assert_eq!(blades(own, false, None), (None, None));
        // Written anew by the game: ours again, and the newer ones are kept.
        assert_eq!(blades([80.0, 90.0], true, Some(own)), (Some(NO_BLADES), Some([80.0, 90.0])));
        // Not numbers of that kind: left alone.
        assert_eq!(blades([-1.0, 5.0], true, None), (None, None));
        assert_eq!(blades([f32::NAN, 5.0], true, None), (None, None));
    }

    /// The fields far off are white while snow lies, the woods and all without snow as ever: worked
    /// out as the game does from the two distances, and as the plants' shader does from that.
    #[test]
    fn only_low_plants_far_off_are_white() {
        let made = |[from, all]: [f32; 2]| -from * (1.0 / (all - from).max(1.0));
        let white = |n: [f32; 2], middle: f32, half: f32| -FIELDS_MARK > made(n) + (2.0 * middle).max(half);
        for (middle, half) in [(0.2, 0.3), (1.0, 1.4), (1.5, 1.9), (2.2, 2.6)] {
            assert!(white(NO_BLADES, middle, half), "{middle} {half}");
        }
        for (middle, half) in [(2.26, 2.6), (1.0, 4.51), (4.0, 5.0), (12.0, 14.0)] {
            assert!(!white(NO_BLADES, middle, half), "{middle} {half}");
        }
        for own in [[0.0, 50.0], [125.0, 225.0], [80.0, 90.0], [0.0, 0.0]] {
            assert!(!white(own, 0.0, 0.0) && !white(own, 1.5, 1.9), "{own:?}");
        }
        // And the ground is nowhere lit as grass, as far as one can see.
        let [from, all] = NO_BLADES;
        assert!(20_000.0 / (all - from).max(1.0) + made(NO_BLADES) < 0.0);
    }

    /// Trees, grass and roofs: under a full cover their snow is what it was before there were
    /// tracks, to the last bit.
    #[test]
    fn under_a_full_cover_trees_look_as_ever() {
        let own: Look = std::array::from_fn(|i| if i == 13 + 6 { 0.3 } else { OWN[i % 13] });
        let mut before = own;
        (before[13 + 6], before[13 + 10]) = (0.9, 4.0);
        let part = |l: &Look| -> Look { std::array::from_fn(|i| l[13 + i % 13]) };
        for tiles in [NO_TILES, tracks::NEAR_LOOK] {
            let (to, before) = (part(&fuller(&own, tiles, STRENGTHS[WHOLE])), part(&before));
            for (grain, level) in (0..=20).flat_map(|g| (-20..=20).map(move |l| (g as f32 * 0.1, l as f32 * 0.05))) {
                assert_eq!(shown(&to, 1.0, grain, level), shown(&before, 1.0, grain, level), "{grain} {level}");
            }
            assert!((0..13).filter(|i| ![1, 2, 12].contains(i)).all(|i| to[i] == before[i]));
        }
    }

    /// With each step of the strength there is more snow, on the ground and on all else: from the
    /// game's own, only on what is almost level, to some on what stands upright.
    #[test]
    fn each_step_of_the_strength_is_more_snow() {
        let own: Look = std::array::from_fn(|i| if i == 13 + 6 { 0.3 } else { OWN[i % 13] });
        let looks = STRENGTHS.map(|s| fuller(&own, NO_TILES, s));
        let all = looks.map(|l| -> Look { std::array::from_fn(|i| l[13 + i % 13]) });
        for to in [&looks, &all] {
            for (grain, level) in (0..=8).flat_map(|g| (-20..=20).map(move |l| (g as f32 * 0.25, l as f32 * 0.05))) {
                let amounts = to.map(|l| shown(&l, 1.0, grain, level));
                assert!(amounts.windows(2).all(|w| w[0] <= w[1] + 1e-6), "{grain} {level}: {amounts:?}");
            }
            let level = to.map(|l| shown(&l, 1.0, 1.0, 1.0));
            assert!(level.iter().zip(STRENGTHS).all(|(v, s)| (v - s[1]).abs() < 1e-6), "{level:?}");
        }
        assert!(shown(&all[0], 1.0, 1.0, 0.65) == 0.0 && shown(&all[WHOLE], 1.0, 1.0, 0.65) == 1.0);
        assert!(shown(&all[WHOLE], 1.0, 1.0, 0.0) == 0.0 && (0.05..0.25).contains(&shown(&all[4], 1.0, 1.0, 0.0)));
        assert_eq!((STRENGTHS[WHOLE], usize::from(crate::settings::CHOICES[crate::settings::SNOW_STRENGTH].default)), ([1.0, 1.0], WHOLE));
        assert_eq!(crate::settings::CHOICES[crate::settings::SNOW_STRENGTH].choices.len(), STRENGTHS.len());
    }

    /// The look for vehicles is told from the others, and the rest of it is the same.
    #[test]
    fn vehicles_have_a_look_of_their_own() {
        let own: Look = std::array::from_fn(|i| i as f32 * 0.1);
        assert!([NO_TILES, tracks::NEAR_LOOK].iter().all(|t| STRENGTHS.iter().all(|s| fuller(&own, *t, *s)[CARS_AT] == own[CARS_AT])));
        assert!(OWN[8] > 0.0 && ON_CARS.iter().all(|v| *v < 0.0));
    }

    /// It gathers slowly and only while it falls, and does not go from a car that stands while
    /// the ground stays white, however long the sun shines.
    #[test]
    fn snow_stays_on_vehicles_as_long_as_on_the_ground() {
        let after = |from: f32, s: f32, flags: i32| (0..(s * 2.0) as usize).fold(from, |c, _| gathered(c, 0.5, flags));
        let time = |from: f32, to: f32, flags: i32| (0..1000).find(|i| after(from, *i as f32 * 0.5, flags) == to).unwrap() as f32 * 0.5;
        for ground in [0, GROUND] {
            assert!((time(0.0, 1.0, ground | FALLING) - GATHERS).abs() < 2.0);
        }
        for much in [0.0, 0.3, 1.0] {
            assert_eq!(after(much, 7200.0, GROUND), much);
        }
        // With no snow on the ground, or none at all (-1: nobody has said yet).
        assert!([0, -1].iter().all(|f| (time(1.0, 0.0, *f) - MELTS).abs() < 2.0));
        // Snow, a dry spell and snow again go on from what there was.
        let first = after(0.0, 120.0, GROUND | FALLING);
        let (dry, again) = (after(first, 600.0, GROUND), after(first, 60.0, GROUND | FALLING));
        assert!((first - 0.5).abs() < 0.01 && dry == first && (again - 0.75).abs() < 0.01);
    }
}

#[cfg(test)]
mod clock_tests {
    use super::*;

    /// Behind a menu the snow's time stands, and goes on from there; at few frames a second, without the
    /// count of them and without snow it does not.
    #[test]
    fn the_snows_time_stands_while_nothing_is_drawn() {
        let run = |frame: &dyn Fn(u64) -> usize, lies: bool| {
            let mut c = Clock::default();
            c.passed(5_000, frame(5_000), lies);
            (1..=2000).map(|i| 5_000 + i * 10).map(|now| c.passed(now, frame(now), lies)).sum::<u64>()
        };
        assert_eq!(run(&|now| (now / 16) as usize, true), 20_000);
        assert_eq!(run(&|now| (now / 250) as usize, true), 20_000);
        assert_eq!(run(&|_| 0, true), 20_000);
        assert_eq!(run(&|_| 7, false), 20_000);
        // Ten seconds of it in the menu.
        let menu = run(&|now| if (10_000..20_000).contains(&now) { 600 } else { (now / 16) as usize }, true);
        assert!((10_000..=10_000 + 2 * GOES_ON).contains(&menu), "{menu}");
        // A PC that slept.
        let mut c = Clock::default();
        assert_eq!([c.passed(1_000, 1, true), c.passed(9_000_000, 2, true)], [1000, AT_ONCE]);
    }
}

#[cfg(not(test))]
fn ticks() -> u64 {
    // SAFETY: a plain call.
    unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() }
}

#[cfg(test)]
fn ticks() -> u64 {
    0
}

/// The snow's own time (ms): it stands while the world is not drawn, behind the game's menu or its
/// map, so that no track fills up and nothing gathers on cars meanwhile.
static TIME: AtomicU64 = AtomicU64::new(0);

fn time() -> u64 {
    TIME.load(Ordering::Acquire)
}

/// So long (ms) after the last frame that was drawn it still goes on, and by this much at most at a look.
const GOES_ON: u64 = 300;
const AT_ONCE: u64 = 1000;

#[derive(Default)]
struct Clock {
    at: u64,
    frames: usize,
    drawn: u64,
}

impl Clock {
    /// It is `now` (ms), and the ground's snow was drawn `frames` times (0: nobody counts them): how much
    /// later it is for the snow than at the last look. Where none `lies`, nothing says when all stands.
    fn passed(&mut self, now: u64, frames: usize, lies: bool) -> u64 {
        if frames != self.frames || frames == 0 || !lies {
            (self.frames, self.drawn) = (frames, now);
        }
        let by = now.saturating_sub(std::mem::replace(&mut self.at, now)).min(AT_ONCE);
        if now.saturating_sub(self.drawn) <= GOES_ON { by } else { 0 }
    }
}

fn worker() {
    let base = BASE.load(Ordering::Acquire);
    let mut w = Worker { saved: None, ground_was: None, built_was: None, rechecks: 0, next_recheck: 0, said: -1, far: flakes::Far::default(), showers: showers::Showers::default(), drops: drops::Drops::default(), tracks: tracks::Tracks::new(), on_cars: 0.0, parked: 0.0, on_cars_at: 0, rain: seen::Rain::default(), puddles: blood::Puddles::default(), blades: None, rotor: rotor::Rotor::default() };
    TIME.store(ticks(), Ordering::Release);
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&mut w, base))).is_err() {
        tracing::error!("snow: ended by an error of its own");
        w.showers.none();
        w.showers.snow(None);
        w.far.rains(false);
        w.restore(base);
    }
}

fn run(w: &mut Worker, base: usize) {
    let (mut next, mut tracks_hook, mut clock) = (0, false, Clock::default());
    // By then all that is drawn as a rule has been.
    let mut sum_up = Some(ticks() + 300_000);
    loop {
        // A device made without the import (some layers make it another way): hook it now.
        if HOOKED.load(Ordering::Acquire) == 0
            && !UNHOOKABLE.load(Ordering::Acquire)
            && let Some(dev) = rd::<usize>(base + RVA_DEVICE).filter(|&d| d != 0)
        {
            tracing::info!("snow: device found without the import hook");
            hook_device(dev);
        }
        // While the game still loads, as it holds all its threads up for a moment.
        if !tracks_hook && (HOOKED.load(Ordering::Acquire) != 0 || UNHOOKABLE.load(Ordering::Acquire)) {
            tracks_hook = true;
            w.tracks.hook(base);
            tracks::Ground::hook(base);
            w.far.hook(base);
            w.showers.hook(base);
        }
        let now = ticks();
        if now >= next {
            w.tick(base, FLAGS.load(Ordering::Acquire), now);
            next = now + w.far.pause();
        }
        if sum_up.take_if(|t| now >= *t).is_some() {
            tracing::info!("snow: shaders in use (pipelines with them): {}", in_use(&SWAPPED));
        }
        let ground = w.ground_was == Some(true) && w.built_was == Some(true);
        let now = time() + clock.passed(now, tracks::frames(), ground);
        TIME.store(now, Ordering::Release);
        if ground {
            use crate::settings as s;
            let to = tracks::Choices {
                length: s::value(s::TRACKS),
                stay: s::value(s::TRACKS_STAY),
                stay_snowing: s::value(s::TRACKS_SNOWING),
                yours: s::value(s::YOUR_TRACKS_STAY),
                yours_snowing: s::value(s::YOUR_TRACKS_SNOWING),
                bare: s::value(s::BARE_STAYS),
                around: (s::value(s::BUBBLE) != 0).then(|| [[s::BUBBLE_RADIUS, s::BUBBLE_STAY], [s::BUBBLE_RADIUS_SNOWING, s::BUBBLE_STAY_SNOWING]].map(|c| c.map(s::value))),
                bubble: s::value(s::TRACKS_CARS),
                feet: s::value(s::FOOTPRINTS) != 0,
                marks: s::value(s::MARKS) != 0,
                wind: if s::value(s::HELI) != 0 { s::HELI_HIGHS[usize::from(s::value(s::HELI_HIGH)).min(s::HELI_HIGHS.len() - 1)] } else { 0.0 },
                // The game's own shader would take what the picture says of them for snow on what stands beside them.
                cars: s::value(s::SNOW_CARS) != 0 && !plain(),
                lies: w.parked,
                fell: w.on_cars,
                snowing: FLAGS.load(Ordering::Acquire).max(0) & FALLING != 0,
                water: s::value(s::DRY_SEA) != 0,
                never_bare: s::value(s::NEVER_BARE) != 0,
            };
            // Before the tracks, whose wind goes by what it finds.
            w.rotor.look(base, now);
            w.tracks.tick(base, to, now);
        } else {
            w.rotor.let_go(base);
            w.tracks.let_go(base, now);
        }
        std::thread::sleep(Duration::from_millis(if HOOKED.load(Ordering::Acquire) == 0 && !UNHOOKABLE.load(Ordering::Acquire) { 5 } else if ground { w.tracks.rest() } else { 250 }));
    }
}

// ------------------------------------------------------------------ for the weather code

#[cfg(test)]
thread_local! {
    /// A test's thread has it as running, for the menu's Snow page.
    pub(crate) static PRETEND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// What [`set`] was last told there.
    pub(crate) static TOLD: std::cell::Cell<(bool, bool, u8)> = const { std::cell::Cell::new((false, false, 0)) };
}

/// He went to sleep or loads a game: what stands about then was put there anew.
pub(crate) fn stands_anew(slept: bool) {
    tracks::stands_anew(slept);
}

/// Where the player slept is kept in this file.
pub(crate) fn keep_beds_in(file: std::path::PathBuf) {
    tracks::keep_beds_in(file);
}

/// Whether native snow runs (here, or by an old DWSSnow.asi).
pub(crate) fn present() -> bool {
    #[cfg(test)]
    if PRETEND.get() {
        return true;
    }
    OURS.load(Ordering::Acquire) || legacy::present()
}

/// What kind of snow the weather on now brings ([`kinds::by_weather`]).
static BY_WEATHER: AtomicU8 = AtomicU8::new(kinds::HEAVY);

/// Snow on the ground, and the weather's rain and snow falling as snow, of such a kind by the weather;
/// false without native snow.
pub(crate) fn set(ground: bool, falling: bool, kind: u8) -> bool {
    #[cfg(test)]
    TOLD.set((ground, falling, kind));
    BY_WEATHER.store(kind, Ordering::Relaxed);
    let flags = i32::from(ground) | i32::from(falling) << 1;
    let changed = if OURS.load(Ordering::Acquire) {
        FLAGS.swap(flags, Ordering::AcqRel) != flags
    } else if let Some(s) = legacy::shared() {
        s.swap(flags, Ordering::Relaxed) != flags
    } else {
        return false;
    };
    if changed {
        tracing::info!("snow: native snow: ground {ground}, falling {falling}");
    }
    true
}

pub(crate) use tracks::{Passed, dry_him};

/// How wet the ground is, at each of the game's weather updates, by what went by since the last one. Nothing without
/// native snow.
pub(crate) fn ground(passed: Passed) {
    tracks::Ground::goes_on(passed);
}

/// An old DWSSnow.asi: one value shared with it (`Local\\DWSSnow-<process id>`),
/// -1 while nobody sets it, else 1 for snow on the ground plus 2 for falling.
mod legacy {
    use std::sync::Mutex;
    use std::sync::atomic::AtomicI32;
    use std::time::{Duration, Instant};

    const MAGIC: u32 = 0x574F_4E53; // "SNOW"

    #[repr(C)]
    struct Shared {
        magic: u32,
        level: AtomicI32,
    }

    struct View {
        at: Option<usize>,
        tried: Option<Instant>,
    }

    static VIEW: Mutex<View> = Mutex::new(View { at: None, tried: None });

    #[cfg(not(test))]
    fn open() -> Option<usize> {
        use windows_sys::Win32::System::Memory::{FILE_MAP_WRITE, MapViewOfFile, OpenFileMappingW};
        use windows_sys::Win32::System::Threading::GetCurrentProcessId;
        // SAFETY: plain calls; the view is checked before use and never unmapped.
        unsafe {
            let name: Vec<u16> = format!("Local\\DWSSnow-{}", GetCurrentProcessId()).encode_utf16().chain([0]).collect();
            let map = OpenFileMappingW(FILE_MAP_WRITE, 0, name.as_ptr());
            if map.is_null() {
                return None;
            }
            let view = MapViewOfFile(map, FILE_MAP_WRITE, 0, 0, size_of::<Shared>());
            let at = view.Value as usize;
            (at != 0 && (*(at as *const Shared)).magic == MAGIC).then_some(at)
        }
    }

    #[cfg(test)]
    fn open() -> Option<usize> {
        None
    }

    /// The shared level, if an old DWSSnow.asi runs (looked for again every 2 s).
    pub(super) fn shared() -> Option<&'static AtomicI32> {
        let mut v = VIEW.lock().ok()?;
        if v.at.is_none() && v.tried.is_none_or(|t| t.elapsed() >= Duration::from_secs(2)) {
            v.tried = Some(Instant::now());
            v.at = open();
        }
        // SAFETY: a view of the mapping DWSSnow made, kept for the process' life.
        v.at.map(|at| unsafe { &(*(at as *const Shared)).level })
    }

    pub(super) fn present() -> bool {
        shared().is_some()
    }
}
