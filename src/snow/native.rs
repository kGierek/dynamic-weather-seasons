//! Native snow: the game's own snow on the ground and falling snow from its own
//! weather particles, which build 1.0.2.1 has but never turns on. Two parts:
//!
//! 1. The flakes' light. Their pixel shader lights them only by the sun, so in
//!    shade and at night they are black. When the game makes a pipeline with it,
//!    the shader is swapped for one rebuilt from the game's own ([`super::builder`]):
//!    some light from the sky, a little glow, for the snow only (rain is left as
//!    it is). This is done before the translation layer sees the shader, so it
//!    works on every layer.
//! 2. The switches, set every half second from what [`set`] was last told:
//!    the snow renderer's mode and ground texture (snow on the ground), the
//!    weather's snow fraction (the rain falls as snow), the lit draw pass and the
//!    snow drops' colour.
//!
//! An old DWSSnow.asi (the closed plugin this used to be) still installed does
//! it instead, told through its shared value as before.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicUsize, Ordering};
use std::time::Duration;

use super::builder;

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
static PATCHED: OnceLock<Result<&'static [u8], &'static str>> = OnceLock::new();
static SWAPS: AtomicU32 = AtomicU32::new(0);

// ------------------------------------------------------------------ memory

#[cfg(not(test))]
mod mem {
    use std::ffi::c_void;
    use windows_sys::Win32::System::Diagnostics::Debug::{FlushInstructionCache, ReadProcessMemory, WriteProcessMemory};
    use windows_sys::Win32::System::Memory::{PAGE_PROTECTION_FLAGS, PAGE_READWRITE, VirtualProtect};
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
    pub(super) fn rd<T: Copy>(_: usize) -> Option<T> {
        None
    }
    pub(super) fn wr<T: Copy>(_: usize, _: T) -> bool {
        false
    }
    pub(super) fn put_ptr(_: usize, _: usize) -> bool {
        false
    }
    pub(super) fn wr_const<T: Copy>(_: usize, _: T) -> bool {
        false
    }
}

use mem::{put_ptr, rd, wr, wr_const};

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

/// The rebuilt shader when `code` is the flakes' one, built once and kept for
/// the process' life (a layer may keep the pointer).
fn patched_for(code: *const u8, size: usize) -> Option<&'static [u8]> {
    if code.is_null() || size != 11552 {
        return None;
    }
    // SAFETY: the driver call this came with hands over `size` readable bytes.
    let src = unsafe { std::slice::from_raw_parts(code, size) };
    if !builder::is_target(src) {
        return None;
    }
    // Usually before the log is open: [`start`] says how it went. A panic here
    // would end the game (this runs inside the driver call), so none gets out.
    PATCHED
        .get_or_init(|| match std::panic::catch_unwind(|| builder::build(src)) {
            Ok(Ok(b)) => Ok(Box::leak(b.into_boxed_slice())),
            Ok(Err(e)) => Err(e),
            Err(_) => Err("a panic while rebuilding"),
        })
        .ok()
}

fn said_swap(how: &str, hr: i32) {
    if SWAPS.fetch_add(1, Ordering::Relaxed) < 8 {
        tracing::info!("snow: flake shader swapped in a {how} (hr {hr:#x})");
    }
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
                        if let Some(new) = patched_for(ps.code, ps.size) {
                            let mut copy = std::slice::from_raw_parts(stream, size).to_vec();
                            copy[at + 8..at + 24].copy_from_slice(&[(new.as_ptr() as usize).to_le_bytes(), new.len().to_le_bytes()].concat());
                            let mut nd = [size, copy.as_mut_ptr() as usize];
                            let hr = orig(dev, nd.as_mut_ptr().cast(), iid, out);
                            said_swap("pipeline stream", hr);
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
            if let Some(new) = patched_for(old.code, old.size)
                && VirtualQuery(ps.cast(), &mut mi, size_of::<MEMORY_BASIC_INFORMATION>()) != 0
                && mi.Protect & (PAGE_READWRITE | PAGE_EXECUTE_READWRITE) != 0
            {
                ps.write_unaligned(Bytecode { code: new.as_ptr(), size: new.len() });
                let hr = orig(dev, desc, iid, out);
                ps.write_unaligned(old);
                said_swap("graphics description", hr);
                return hr;
            }
        }
        orig(dev, desc, iid, out)
    }
}

fn hook_device(dev: usize) {
    if dev == 0 || HOOKED.load(Ordering::Acquire) != 0 {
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

/// From DllMain: hook the device's making as early as can be, before the game
/// makes its pipelines. `base`: the title of build 1.0.2.1 (checked by the caller).
pub(crate) fn early(base: usize) {
    if base == 0 || BASE.load(Ordering::Acquire) != 0 {
        return;
    }
    if !claim() {
        return; // an old DWSSnow.asi does it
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
}

/// One snow per process: the same lock the old DWSSnow.asi takes, so whichever
/// comes first does it and the other stays idle.
#[cfg(not(test))]
fn claim() -> bool {
    use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentProcessId};
    // SAFETY: plain calls; the handle is kept for the process' life.
    unsafe {
        let name: Vec<u16> = format!("Local\\DWSSnow-run-{}", GetCurrentProcessId()).encode_utf16().chain([0]).collect();
        let h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        !h.is_null() && GetLastError() != ERROR_ALREADY_EXISTS
    }
}

#[cfg(test)]
fn claim() -> bool {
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
    match PATCHED.get() {
        Some(Ok(b)) => tracing::info!("snow: flake shader rebuilt (11552 -> {} bytes)", b.len()),
        Some(Err(e)) => tracing::warn!("snow: flake shader NOT rebuilt: {e} (flakes stay unlit in shade)"),
        None => {}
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
    colour: Option<[f32; 3]>,
    colour_now: bool,
}

/// The game's lock for writing a GPU buffer (here the drop settings).
#[repr(C, align(16))]
struct Lock([u8; 64]);

/// Reads or writes the snow drops' colour inside the game's own buffer lock.
fn drop_colour(base: usize, write: Option<[f32; 3]>) -> Option<[f32; 3]> {
    let obj = rd::<usize>(base + RVA_DROPS).filter(|&o| o != 0)?;
    let (cnt, stride) = (rd::<u32>(obj + 0x08)?, rd::<u32>(obj + 0x0C)? & 0xFFFF);
    if cnt != 0x1A || stride != 0x110 {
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
            let at = p + SNOW_RECORD * 0x110 + 0x98;
            got = rd::<[f32; 3]>(at);
            if let Some(v) = write {
                wr(at, v);
            }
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
const LOOK_SET: [(usize, f32); 4] = [(6, 1.0), (10, 4.0), (13 + 6, 0.9), (13 + 10, 4.0)];

static LOOK_SAID: AtomicBool = AtomicBool::new(false);

/// The look the snow is to have, from the game's own.
fn fuller(own: &Look) -> Look {
    let mut to = *own;
    for (at, v) in LOOK_SET {
        to[at] = to[at].max(v);
    }
    to
}

/// Puts the look in the game's buffer: `on` ours, else the game's own again. Only
/// where the buffer holds the one or the other.
fn full_cover(base: usize, r: usize, on: bool) {
    let Some(own) = rd::<Look>(base + RVA_LOOK).filter(|l| l.iter().all(|f| f.is_finite() && f.abs() < 1.0e6)) else { return };
    let ours = fuller(&own);
    let (was, to) = if on { (own, ours) } else { (ours, own) };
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
        if now == Some(was) {
            wr(p, to);
        }
        unlock(lk.0.as_mut_ptr());
        now
    };
    if now == Some(was) {
        tracing::info!("snow: {}", if on { "fuller cover on grass, slopes, trees and roofs" } else { "the game's own cover again" });
    } else if now != Some(to) && !LOOK_SAID.swap(true, Ordering::Relaxed) {
        // Tried again at every look, said once.
        tracing::warn!("snow: the ground snow's look is not the one known: {now:?}");
    }
}

struct Worker {
    saved: Option<Saved>,
    ground_was: Option<bool>,
    built_was: Option<bool>,
    rechecks: u32,
    next_recheck: u64,
    said: i32,
}

impl Worker {
    fn restore(&mut self, base: usize) {
        let Some(s) = self.saved.take() else { return };
        if rd::<usize>(base + RVA_SNOWREND) == Some(s.rend) {
            wr(s.rend + 0x220, s.r220);
            wr(s.rend + 0x810, s.r810);
            full_cover(base, s.rend, false);
        }
        whole_map(base, false);
        wr(base + RVA_GROUNDTEX, s.tex);
        wr(base + RVA_PRECIP + 8, s.frac);
        wr(base + RVA_DRAWPASS, s.pass);
        if let Some(c) = s.colour {
            drop_colour(base, Some(c));
        }
        tracing::info!("snow: off, the game's own values back");
    }

    fn tick(&mut self, base: usize, flags: i32, now: u64) {
        let r = rd::<usize>(base + RVA_SNOWREND).unwrap_or(0);
        let white = rd::<u64>(base + RVA_WHITETEX).unwrap_or(0);
        if r == 0 || white == 0 || rd::<usize>(base + RVA_DROPS).unwrap_or(0) == 0 {
            return; // not in the world yet
        }
        if flags == 0 {
            self.restore(base);
            if self.ground_was == Some(true) {
                recheck(r);
            }
            self.ground_was = Some(false);
            return;
        }
        if self.saved.as_ref().is_some_and(|s| s.rend != r) {
            self.saved = None; // a new world
        }
        let s = self.saved.get_or_insert_with(|| Saved {
            rend: r,
            r220: rd(r + 0x220).unwrap_or(0),
            r810: rd(r + 0x810).unwrap_or(0),
            tex: rd(base + RVA_GROUNDTEX).unwrap_or(0),
            frac: rd(base + RVA_PRECIP + 8).unwrap_or(-1.0),
            pass: rd(base + RVA_DRAWPASS).unwrap_or(0),
            ..Saved::default()
        });
        let ground = flags & GROUND != 0;
        if ground {
            put(r + 0x220, 2u32);
            put(r + 0x810, 1u8);
            put(base + RVA_GROUNDTEX, white);
            whole_map(base, true);
            full_cover(base, r, true);
            if self.ground_was != Some(true) {
                recheck(r);
            }
            // Until the cover is built (R+0x218), the re-check again each second.
            let built = rd::<u32>(r + 0x218).unwrap_or(0) != 0;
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
            put(r + 0x220, s.r220);
            put(r + 0x810, s.r810);
            put(base + RVA_GROUNDTEX, s.tex);
            whole_map(base, false);
            full_cover(base, r, false);
            if self.ground_was == Some(true) {
                recheck(r);
            }
        }
        self.ground_was = Some(ground);
        if flags & FALLING != 0 {
            put(base + RVA_PRECIP + 8, 1.0f32);
            put(base + RVA_DRAWPASS, 1u8);
            // The snow drops' colour: 5, the look the flake shader is tuned for.
            if !s.colour_now {
                if s.colour.is_none() {
                    s.colour = drop_colour(base, None);
                }
                if s.colour.is_some() && drop_colour(base, Some([5.0; 3])).is_some() {
                    s.colour_now = true;
                }
            }
        } else {
            put(base + RVA_PRECIP + 8, s.frac);
            put(base + RVA_DRAWPASS, s.pass);
        }
        if self.said != flags {
            self.said = flags;
            tracing::info!("snow: ground {}, falling {}", flags & GROUND != 0, flags & FALLING != 0);
        }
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

fn worker() {
    let base = BASE.load(Ordering::Acquire);
    let mut w = Worker { saved: None, ground_was: None, built_was: None, rechecks: 0, next_recheck: 0, said: -1 };
    loop {
        // A device made without the import (some layers make it another way): hook it now.
        if HOOKED.load(Ordering::Acquire) == 0
            && let Some(dev) = rd::<usize>(base + RVA_DEVICE).filter(|&d| d != 0)
        {
            tracing::info!("snow: device found without the import hook");
            hook_device(dev);
        }
        w.tick(base, FLAGS.load(Ordering::Acquire), ticks());
        std::thread::sleep(Duration::from_millis(if HOOKED.load(Ordering::Acquire) == 0 { 5 } else { 500 }));
    }
}

// ------------------------------------------------------------------ for the weather code

/// Whether native snow runs (here, or by an old DWSSnow.asi).
pub(crate) fn present() -> bool {
    OURS.load(Ordering::Acquire) || legacy::present()
}

/// Snow on the ground, and the weather's rain and snow falling as snow; false
/// without native snow.
pub(crate) fn set(ground: bool, falling: bool) -> bool {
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
