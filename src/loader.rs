//! Hooks and patches in the running title (MinHook, as ViceHook itself uses).

use std::ffi::c_void;

use minhook::MinHook;
use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READWRITE, PAGE_GUARD, PAGE_NOACCESS, VirtualProtect, VirtualQuery,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// Whether `len` bytes at `addr` can be read (they lie in one region).
pub(crate) fn readable(addr: usize, len: usize) -> bool {
    region(addr).is_some_and(|(_, end)| addr.checked_add(len).is_some_and(|to| to <= end))
}

/// From where to where the memory about `addr` is alike, if it can be read.
pub(crate) fn region(addr: usize) -> Option<(usize, usize)> {
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: plain query.
    let got = unsafe { VirtualQuery(addr as *const c_void, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) };
    let from = info.BaseAddress as usize;
    (got != 0 && info.State == MEM_COMMIT && info.Protect & (PAGE_NOACCESS | PAGE_GUARD) == 0).then(|| (from, from + info.RegionSize))
}

/// The size of the mapped image at `base`, from its header (0: none).
pub(crate) fn image_size(base: usize) -> usize {
    // SAFETY: each read is checked first.
    unsafe {
        if !readable(base, 0x40) || *(base as *const u16) != 0x5A4D {
            return 0;
        }
        let nt = base + *((base + 0x3C) as *const u32) as usize;
        if !readable(nt, 0x54) || *(nt as *const u32) != 0x4550 {
            return 0;
        }
        *((nt + 0x50) as *const u32) as usize
    }
}

/// Makes a hook (off) and returns what to call for the original.
///
/// # Safety
/// `target` is the start of a function (or of a copy of one's first
/// instructions); `hook` has its signature and is never unloaded.
pub(crate) unsafe fn create(target: usize, hook: usize) -> Result<usize, String> {
    unsafe { MinHook::create_hook(target as *mut c_void, hook as *mut c_void) }
        .map(|p| p as usize)
        .map_err(|e| format!("{e:?}"))
}

/// Switches all of `targets` on at once, with the other threads stopped.
///
/// # Safety
/// Each was made with [`create`], and the hooks are ready to run.
pub(crate) unsafe fn enable(targets: &[usize]) -> Result<(), String> {
    for &t in targets {
        unsafe { MinHook::queue_enable_hook(t as *mut c_void) }.map_err(|e| format!("{e:?}"))?;
    }
    if let Err(e) = unsafe { MinHook::apply_queued() } {
        for &t in targets {
            let _ = unsafe { MinHook::disable_hook(t as *mut c_void) };
            // One that did not come on would with the next that are switched on. It stays made: a thread that was
            // stopped at its start has been moved into its way back.
            let _ = unsafe { MinHook::queue_disable_hook(t as *mut c_void) };
        }
        return Err(format!("{e:?}"));
    }
    Ok(())
}

/// Takes hooks that were never on away again.
///
/// # Safety
/// As [`enable`].
pub(crate) unsafe fn remove(targets: &[usize]) {
    for &t in targets {
        let _ = unsafe { MinHook::remove_hook(t as *mut c_void) };
    }
}

/// Writes `new` over `old` in one store (a thread may run by it meanwhile).
///
/// # Safety
/// `at` is mapped code and both are the same whole instruction's bytes.
pub(crate) unsafe fn patch(at: usize, old: &[u8], new: &[u8]) -> Result<(), String> {
    // The aligned 8 bytes around it, so the store is one the processor does whole.
    let word = at & !7;
    let shift = at - word;
    if old.is_empty() || old.len() != new.len() || shift + old.len() > 8 {
        return Err("the bytes do not fit one store".to_owned());
    }
    // SAFETY: mapped, by contract; made writable and given its protection back.
    unsafe {
        let mut was = 0;
        if VirtualProtect(word as *const c_void, 8, PAGE_EXECUTE_READWRITE, &mut was) == 0 {
            return Err("the code cannot be made writable".to_owned());
        }
        let cell = std::sync::atomic::AtomicU64::from_ptr(word as *mut u64);
        let mut bytes = cell.load(std::sync::atomic::Ordering::Acquire).to_ne_bytes();
        let same = bytes[shift..shift + old.len()] == *old;
        if same {
            bytes[shift..shift + new.len()].copy_from_slice(new);
            cell.store(u64::from_ne_bytes(bytes), std::sync::atomic::Ordering::Release);
        }
        let mut now = 0;
        VirtualProtect(word as *const c_void, 8, was, &mut now);
        FlushInstructionCache(GetCurrentProcess(), word as *const c_void, 8);
        if same { Ok(()) } else { Err("other code there".to_owned()) }
    }
}

/// Nobody finds the exports of the image at `base` by their names any more.
///
/// # Safety
/// `base` is a loaded library that has some.
pub(crate) unsafe fn hide_exports(base: usize) {
    // SAFETY: the headers of a library are as Windows wants them; the count lies in them.
    unsafe {
        let nt = base + *((base + 0x3C) as *const u32) as usize;
        let names = base + *((nt + 0x88) as *const u32) as usize + 0x18;
        let _ = patch(names, &(*(names as *const u32)).to_le_bytes(), &[0; 4]);
    }
}
