//! Hooks and patches in the running title (MinHook, as ViceHook itself uses).

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

use minhook::MinHook;
use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_RESERVE, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_GUARD, PAGE_NOACCESS, PAGE_READWRITE,
    VirtualAlloc, VirtualProtect, VirtualQuery,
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

/// While this is set hooks that are to be on wait for [`all_at_once`].
static WAITS: AtomicBool = AtomicBool::new(false);

/// Has all hooks that these make come on together at the end: the program's other threads are stopped for each time some do, and to find them
/// all takes about a tenth of a second.
pub(crate) fn all_at_once(make: impl FnOnce()) -> Result<(), String> {
    WAITS.store(true, Ordering::Release);
    make();
    WAITS.store(false, Ordering::Release);
    // SAFETY: only what [`enable`] was called for is waiting.
    unsafe { MinHook::apply_queued() }.map_err(|e| format!("{e:?}"))
}

/// Switches all of `targets` on at once, with the other threads stopped.
///
/// # Safety
/// Each was made with [`create`], and the hooks are ready to run.
pub(crate) unsafe fn enable(targets: &[usize]) -> Result<(), String> {
    for &t in targets {
        unsafe { MinHook::queue_enable_hook(t as *mut c_void) }.map_err(|e| format!("{e:?}"))?;
    }
    if WAITS.load(Ordering::Acquire) {
        return Ok(());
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

/// Memory is given out from places that are so much apart, and a call reaches no farther than this.
const GIVEN: usize = 0x1_0000;
const REACHES: usize = 0x7000_0000;

/// A jump to `to` in memory of its own, which a call at `at` can reach. It stays there.
///
/// # Safety
/// `at` lies in a program that is loaded; `to` is code that is never unloaded.
unsafe fn near(at: usize, to: usize) -> Result<usize, String> {
    // SAFETY: a plain query, and only memory that is given out here is written.
    unsafe {
        let mut info: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
        if VirtualQuery(at as *const c_void, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) == 0 {
            return Err("nothing is there".to_owned());
        }
        // Down from where all of the program lies, and then up. (Places are tried: to ask what each is takes long where one is large.)
        let from = info.AllocationBase as usize & !(GIVEN - 1);
        let give = |place: usize| {
            let got = VirtualAlloc(place as *const c_void, 0x1000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) as usize;
            (got != 0).then_some(got)
        };
        let down = (1..REACHES / GIVEN).filter_map(|k| from.checked_sub(k * GIVEN)).take_while(|place| at - place < REACHES);
        let up = (1..REACHES / GIVEN).map(|k| (at & !(GIVEN - 1)) + k * GIVEN).take_while(|place| place - at < REACHES);
        let place = down.chain(up).find_map(give).ok_or("no memory near it")?;
        // jmp [the next 8 bytes]
        std::ptr::copy_nonoverlapping([0xFFu8, 0x25, 0, 0, 0, 0].as_ptr(), place as *mut u8, 6);
        std::ptr::write_unaligned((place + 6) as *mut usize, to);
        let mut was = 0;
        if VirtualProtect(place as *const c_void, 0x1000, PAGE_EXECUTE_READ, &mut was) == 0 {
            return Err("it cannot be made code".to_owned());
        }
        FlushInstructionCache(GetCurrentProcess(), place as *const c_void, 14);
        Ok(place)
    }
}

/// Has the call of `from` at `at` call `to` instead. For a function that cannot be hooked itself, as MinHook does not know the instructions after its first
/// ones, and that has no other callers that matter.
///
/// # Safety
/// `at` is mapped code; `to` has the function's signature and is never unloaded.
pub(crate) unsafe fn divert(at: usize, from: usize, to: usize) -> Result<(), String> {
    let by = |to: usize| i32::try_from(to as i64 - (at as i64 + 5)).map_err(|_| "too far for a call".to_owned());
    let was = by(from)?.to_le_bytes();
    // SAFETY: read only if it can be; the call's own number is changed in one store.
    unsafe {
        if !readable(at, 5) || *(at as *const u8) != 0xE8 || std::ptr::read_unaligned((at + 1) as *const [u8; 4]) != was {
            return Err("another call there".to_owned());
        }
        patch(at + 1, &was, &by(near(at, to)?)?.to_le_bytes())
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

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "C" fn other(n: usize) -> usize {
        n + 1000
    }

    /// Hooks that are made together are off until all of them are made.
    #[test]
    #[cfg_attr(not(windows), ignore = "makes code run")]
    fn hooks_come_on_together() {
        // SAFETY: memory of its own, with two small functions in it that add 1 to what comes.
        unsafe {
            let at = VirtualAlloc(std::ptr::null(), 0x1000, MEM_RESERVE | MEM_COMMIT, PAGE_EXECUTE_READWRITE) as usize;
            let both = [at, at + 0x40];
            // mov rax, rcx; add rax, 1; ret
            both.iter().for_each(|f| std::ptr::copy_nonoverlapping([0x48u8, 0x89, 0xC8, 0x48, 0x83, 0xC0, 0x01, 0xC3].as_ptr(), *f as *mut u8, 8));
            let says = || both.map(|f| std::mem::transmute::<usize, unsafe extern "C" fn(usize) -> usize>(f)(5));
            let done = all_at_once(|| {
                for f in both {
                    create(f, other as *const () as usize).and_then(|_| enable(&[f])).unwrap();
                    assert_eq!(says(), [6, 6]);
                }
            });
            assert_eq!((done, says()), (Ok(()), [1005, 1005]));
        }
    }

    /// A hook also goes on where a function begins with somebody else's jump, near or far, and then what they put there still runs.
    #[test]
    #[cfg_attr(not(windows), ignore = "makes code run")]
    fn a_hook_goes_over_a_jump() {
        // SAFETY: memory of its own, with small functions in it: a third one adds 1, and the first two begin with a jump to it.
        unsafe {
            let at = VirtualAlloc(std::ptr::null(), 0x1000, MEM_RESERVE | MEM_COMMIT, PAGE_EXECUTE_READWRITE) as usize;
            let third = at + 0x80;
            // The rest of a function whose first bytes were these: push r15; push r14; push r13; push r12; ...
            [at, at + 0x40].iter().for_each(|f| std::ptr::copy_nonoverlapping([0x41u8, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x40, 0xC3].as_ptr(), *f as *mut u8, 16));
            // jmp by so far; mov rax, there; jmp rax
            let near = [&[0xE9u8][..], &(0x80i32 - 5).to_le_bytes()].concat();
            let far = [&[0x48u8, 0xB8][..], &third.to_le_bytes(), &[0xFF, 0xE0]].concat();
            std::ptr::copy_nonoverlapping(near.as_ptr(), at as *mut u8, near.len());
            std::ptr::copy_nonoverlapping(far.as_ptr(), (at + 0x40) as *mut u8, far.len());
            std::ptr::copy_nonoverlapping([0x48u8, 0x8D, 0x41, 0x01, 0xC3].as_ptr(), third as *mut u8, 5);
            for f in [at, at + 0x40] {
                let call = |f: usize| std::mem::transmute::<usize, unsafe extern "C" fn(usize) -> usize>(f)(5);
                assert_eq!(call(f), 6);
                let was = create(f, other as *const () as usize).and_then(|was| enable(&[f]).map(|()| was)).unwrap();
                assert_eq!((call(f), call(was)), (1005, 6));
            }
        }
    }

    /// A call is led to another function, however far off that is, and the one it called before is still there.
    #[test]
    #[cfg_attr(not(windows), ignore = "makes code run")]
    fn a_call_can_be_diverted() {
        // SAFETY: memory of its own, with two small functions in it: the first calls the second one, which adds 1.
        unsafe {
            let at = VirtualAlloc(std::ptr::null(), 0x1000, MEM_RESERVE | MEM_COMMIT, PAGE_EXECUTE_READWRITE) as usize;
            // sub rsp, 28h; call the second one; add rsp, 28h; ret. The call's number lies within 8 bytes that are written at once.
            let code = [0x48u8, 0x83, 0xEC, 0x28, 0xE8, 0x13, 0, 0, 0, 0x48, 0x83, 0xC4, 0x28, 0xC3];
            let (start, call) = (at + 4, at + 8);
            std::ptr::copy_nonoverlapping(code.as_ptr(), start as *mut u8, code.len());
            // lea rax, [rcx + 1]; ret
            std::ptr::copy_nonoverlapping([0x48u8, 0x8D, 0x41, 0x01, 0xC3].as_ptr(), (at + 0x20) as *mut u8, 5);
            let [first, second] = [start, at + 0x20].map(|f| std::mem::transmute::<usize, unsafe extern "C" fn(usize) -> usize>(f));
            assert_eq!(first(5), 6);
            assert!(divert(call, at + 0x40, other as *const () as usize).is_err() && divert(call + 1, at + 0x20, other as *const () as usize).is_err());
            assert_eq!(first(5), 6);
            assert_eq!(divert(call, at + 0x20, other as *const () as usize), Ok(()));
            assert_eq!((first(5), second(5)), (1005, 6));
            assert!(divert(call, at + 0x20, other as *const () as usize).is_err());
        }
    }
}
