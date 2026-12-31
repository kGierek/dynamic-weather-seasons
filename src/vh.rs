//! ViceHook's exports, looked up by name: those of 0.3.3 (the one Kerosene
//! brings) are required, newer ones are used when there.

use std::ffi::{CString, c_char, c_void};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::System::LibraryLoader::{
    FindResourceW, GetModuleHandleW, GetProcAddress, LoadResource, LockResource, SizeofResource,
};
use windows_sys::Win32::System::ProcessStatus::K32EnumProcessModules;
use windows_sys::Win32::System::Threading::GetCurrentProcess;
use windows_sys::w;

pub(crate) type KeyHandler = unsafe extern "C" fn(u32, u16, u8, i32, i32, i32, i32);
pub(crate) type Script = unsafe extern "C" fn();

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct Pad {
    pub buttons: u16,
    pub triggers: [u8; 2],
    pub sticks: [i16; 4],
}

pub(crate) const BLOCK_KEYBOARD: u32 = 1;
pub(crate) const BLOCK_PAD_NAV: u32 = 2;

pub(crate) struct Api {
    pub module: HMODULE,
    pub script_register: unsafe extern "C" fn(HMODULE, Script),
    pub script_unregister: unsafe extern "C" fn(HMODULE),
    script_wait: unsafe extern "C" fn(u32),
    pub key_register: unsafe extern "C" fn(KeyHandler),
    pub key_unregister: unsafe extern "C" fn(KeyHandler),
    block_input: unsafe extern "C" fn(u32),
    block_key: Option<unsafe extern "C" fn(i32)>,
    pad_state: unsafe extern "C" fn(*mut Pad) -> i32,
    /// The kind of the pad used last, and what keeps single buttons of the pads from the game: newer ones only.
    pad_kind: Option<unsafe extern "C" fn() -> i32>,
    hold_pad: Option<unsafe extern "C" fn(HMODULE, *const c_char, u32) -> i32>,
    draw_rect: unsafe extern "C" fn(f32, f32, f32, f32, u32),
    draw_text: unsafe extern "C" fn(*const c_char, f32, f32, f32, u32, i32),
    notify: unsafe extern "C" fn(*const c_char),
    /// Pictures: a file's number, and one drawn with its corner, size and opacity.
    create_texture: Option<unsafe extern "C" fn(*const c_char) -> i32>,
    draw_image: Option<unsafe extern "C" fn(i32, f32, f32, f32, f32, f32)>,
    /// Whether the game's window is seen, and how wide a text gets (part of the screen's width): newer ones only.
    in_view: Option<unsafe extern "C" fn() -> i32>,
    text_width: Option<unsafe extern "C" fn(*const c_char, f32) -> f32>,
    log_line: unsafe extern "C" fn(*const c_char),
    game_version: unsafe extern "C" fn() -> u32,
    hook_version: unsafe extern "C" fn() -> u32,
    game_base: unsafe extern "C" fn() -> *mut c_void,
    /// nativeInit, nativePush64, nativeCall and nativeExists, if all are there.
    native: Option<Native>,
    /// VISE's version, where this is VISE's own ViceHook (0: older than 0.9.7, which do not say).
    pub vise: Option<u64>,
}

pub(crate) type Native = (unsafe extern "C" fn(u64), unsafe extern "C" fn(u64), unsafe extern "C" fn() -> *const u64, unsafe extern "C" fn(u64) -> i32);

// SAFETY: plain function addresses and a module handle.
unsafe impl Send for Api {}
unsafe impl Sync for Api {}

/// Kept once there is one that runs: it can come long after this library.
static API: OnceLock<Api> = OnceLock::new();
/// How often one was looked for, and at which of these times among all the libraries: that takes a while.
static LOOKS: AtomicU32 = AtomicU32::new(0);
const ALL_EVERY: u32 = 20;

/// The exports of the ViceHook that runs; `None` as long as none has found the game.
pub(crate) fn api() -> Option<&'static Api> {
    API.get().or_else(|| {
        let first = named();
        if first.is_null() {
            return None;
        }
        // Of two, one has switched itself off, and that can be the first.
        let more = || if LOOKS.fetch_add(1, Relaxed) % ALL_EVERY == 0 { every() } else { Vec::new() };
        let found = pick([first].into_iter().chain(std::iter::once_with(more).flatten()).map(exports))?;
        Some(API.get_or_init(|| found))
    })
}

fn pick(mut hooks: impl Iterator<Item = Option<Api>>) -> Option<Api> {
    hooks.find_map(|api| api.filter(Api::runs))
}

/// The ViceHook.dll that Windows gives for this name: the first of them.
fn named() -> HMODULE {
    // SAFETY: a plain lookup.
    unsafe { GetModuleHandleW(w!("ViceHook.dll")) }
}

/// Every ViceHook.dll in the process, whoever loaded it.
pub(crate) fn every() -> Vec<HMODULE> {
    let first = named();
    let mut all = [std::ptr::null_mut(); 2048];
    let mut bytes = 0;
    // SAFETY: as many as fit are written.
    unsafe { K32EnumProcessModules(GetCurrentProcess(), all.as_mut_ptr(), size_of_val(&all) as u32, &mut bytes) };
    let one = |m: HMODULE| crate::path(m).is_some_and(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("ViceHook.dll")));
    let others = all.into_iter().take(bytes as usize / size_of::<HMODULE>()).filter(|&m| m != first && one(m));
    [first].into_iter().filter(|m| !m.is_null()).chain(others).collect()
}

/// What keeps a ViceHook.dll from running the mod, for the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Wrong {
    /// It lacks what the mod calls: too old, or another program's.
    Lacks,
    /// It has not found the game, or has switched itself off.
    Off,
    /// It runs, but has not called the mod.
    Silent,
}

pub(crate) fn wrong(module: HMODULE) -> Wrong {
    exports(module).map_or(Wrong::Lacks, |api| if api.runs() { Wrong::Silent } else { Wrong::Off })
}

/// The exports of one; `None` if it is too old.
fn exports(module: HMODULE) -> Option<Api> {
    // SAFETY: plain lookups; every type below is the one in ViceHook's main.h.
    unsafe {
        macro_rules! get {
            ($name:literal) => {
                std::mem::transmute(GetProcAddress(module, concat!($name, "\0").as_ptr())?)
            };
        }
        Some(Api {
            module,
            script_register: get!("scriptRegister"),
            script_unregister: get!("scriptUnregister"),
            script_wait: get!("scriptWait"),
            key_register: get!("keyboardHandlerRegister"),
            key_unregister: get!("keyboardHandlerUnregister"),
            block_input: get!("blockGameInput"),
            block_key: GetProcAddress(module, c"blockGameKey".as_ptr().cast())
                .map(|f| std::mem::transmute::<_, unsafe extern "C" fn(i32)>(f)),
            pad_state: get!("getPadState"),
            pad_kind: GetProcAddress(module, c"getPadKind".as_ptr().cast())
                .map(|f| std::mem::transmute::<_, unsafe extern "C" fn() -> i32>(f)),
            hold_pad: GetProcAddress(module, c"holdGamePad".as_ptr().cast())
                .map(|f| std::mem::transmute::<_, unsafe extern "C" fn(HMODULE, *const c_char, u32) -> i32>(f)),
            draw_rect: get!("drawRect"),
            draw_text: get!("drawText"),
            notify: get!("showNotification"),
            create_texture: GetProcAddress(module, c"createTexture".as_ptr().cast())
                .map(|f| std::mem::transmute::<_, unsafe extern "C" fn(*const c_char) -> i32>(f)),
            draw_image: GetProcAddress(module, c"drawImage".as_ptr().cast())
                .map(|f| std::mem::transmute::<_, unsafe extern "C" fn(i32, f32, f32, f32, f32, f32)>(f)),
            in_view: GetProcAddress(module, c"gameInView".as_ptr().cast())
                .map(|f| std::mem::transmute::<_, unsafe extern "C" fn() -> i32>(f)),
            text_width: GetProcAddress(module, c"getTextWidth".as_ptr().cast())
                .map(|f| std::mem::transmute::<_, unsafe extern "C" fn(*const c_char, f32) -> f32>(f)),
            log_line: get!("logLine"),
            game_version: get!("getGameVersion"),
            hook_version: get!("getHookVersion"),
            game_base: get!("getGameBase"),
            native: (|| Some((get!("nativeInit"), get!("nativePush64"), get!("nativeCall"), get!("nativeExists"))))(),
            vise: GetProcAddress(module, c"vise_compat_vicehook_init".as_ptr().cast()).map(|_| file_version(module)),
        })
    }
}

/// The version a loaded file gives itself, four numbers of 16 bits; 0 if it gives none.
fn file_version(module: HMODULE) -> u64 {
    // SAFETY: the resource (of the kind RT_VERSION) is part of the loaded file.
    let resource = unsafe {
        // Its number is 1, but a file made without the number's definition has the word itself for a name.
        let find = |name| FindResourceW(module, name, 16 as *const u16);
        let found = Some(find(1 as *const u16)).filter(|f| !f.is_null()).unwrap_or_else(|| find(w!("VS_VERSION_INFO")));
        let data = if found.is_null() { std::ptr::null_mut() } else { LoadResource(module, found) };
        if data.is_null() {
            return 0;
        }
        std::slice::from_raw_parts(LockResource(data).cast::<u8>(), SizeofResource(module, found) as usize)
    };
    version_in(resource).unwrap_or(0)
}

/// What the fixed part of such a resource begins with. The file's version is its third and fourth word.
const VERSION_MARK: u32 = 0xFEEF_04BD;

fn version_in(resource: &[u8]) -> Option<u64> {
    let at = resource.windows(4).position(|w| w == VERSION_MARK.to_le_bytes())?;
    let word = |i: usize| Some(u32::from_le_bytes(resource.get(at + 4 * i..at + 4 * i + 4)?.try_into().ok()?) as u64);
    Some(word(2)? << 32 | word(3)?)
}

fn c(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

impl Api {
    /// Whether it has found the game, which is how one that is off differs from one that runs.
    fn runs(&self) -> bool {
        self.game_version() != 0 && self.game_base() != 0
    }
}

/// Everything below: from the script (or a key handler) only.
impl Api {
    pub fn wait(&self) {
        unsafe { (self.script_wait)(0) }
    }
    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32, rgba: u32) {
        unsafe { (self.draw_rect)(x, y, w, h, rgba) }
    }
    /// `align`: 0 left, 1 centre, 2 right.
    pub fn text(&self, text: &str, x: f32, y: f32, size: f32, rgba: u32, align: i32) {
        unsafe { (self.draw_text)(c(text).as_ptr(), x, y, size, rgba, align) }
    }
    /// Whether it can draw pictures.
    pub fn has_images(&self) -> bool {
        self.create_texture.is_some() && self.draw_image.is_some()
    }
    /// The number of the picture in the file at `path`; below 0 if there is none.
    pub fn texture(&self, path: &str) -> i32 {
        self.create_texture.map_or(-1, |f| unsafe { f(c(path).as_ptr()) })
    }
    /// `opacity`: from 0 to 1.
    pub fn image(&self, texture: i32, x: f32, y: f32, w: f32, h: f32, opacity: f32) {
        if let Some(f) = self.draw_image {
            unsafe { f(texture, x, y, w, h, opacity) }
        }
    }
    pub fn notify(&self, text: &str) {
        unsafe { (self.notify)(c(text).as_ptr()) }
    }
    /// Whether the game is seen, as far as that can be asked.
    pub fn in_view(&self) -> bool {
        self.in_view.is_none_or(|f| unsafe { f() } != 0)
    }
    /// How wide a text of this size gets, as a part of the screen's width. It takes a while.
    pub fn text_width(&self, text: &str, size: f32) -> Option<f32> {
        self.text_width.map(|f| unsafe { f(c(text).as_ptr(), size) }).filter(|w| (0.01..1.0).contains(w))
    }
    pub fn log(&self, text: &str) {
        unsafe { (self.log_line)(c(text).as_ptr()) }
    }
    /// The pads ViceHook reads, as one; `None` when it has none, or no fresh answer.
    pub fn pad(&self) -> Option<Pad> {
        let mut pad = Pad::default();
        (unsafe { (self.pad_state)(&mut pad) } != 0).then_some(pad)
    }
    /// The kind of the pad used last: 1 Xbox, 2 PlayStation, 3 another one. 0: none yet, or ViceHook does not tell it
    /// (before 0.12.0).
    pub fn pad_kind(&self) -> i32 {
        self.pad_kind.map_or(0, |f| unsafe { f() })
    }
    /// Keeps the menu's keys and pad buttons from the game this frame.
    pub fn block(&self, keys: &[i32]) {
        unsafe {
            match self.block_key {
                Some(block_key) => {
                    keys.iter().for_each(|&k| block_key(k));
                    (self.block_input)(BLOCK_PAD_NAV);
                }
                None => (self.block_input)(BLOCK_KEYBOARD | BLOCK_PAD_NAV),
            }
        }
    }
    /// Keeps the pad's d-pad, A and B from the game this frame.
    pub fn block_pad(&self) {
        unsafe { (self.block_input)(BLOCK_PAD_NAV) }
    }
    /// Whether it can keep single buttons of the pads from the game (since 0.31.0).
    pub fn holds_pad(&self) -> bool {
        self.hold_pad.is_some()
    }
    /// Keeps these buttons (XInput's bits) of the pads from the game this frame, where it can.
    pub fn hold_pad(&self, buttons: u32) {
        if let Some(f) = self.hold_pad {
            unsafe { f(crate::MODULE.load(Relaxed) as HMODULE, c"Dynamic Weather & Seasons".as_ptr(), buttons) };
        }
    }
    /// Calls a native of the game's; each value is 8 bytes, as its answer. 0 where that cannot be.
    pub fn native(&self, id: u64, cells: &[u64]) -> u64 {
        let Some((init, push, call, _)) = self.native else { return 0 };
        // SAFETY: ViceHook's own way to call one; it answers 0 off its script's thread.
        unsafe {
            init(id);
            cells.iter().for_each(|&c| push(c));
            let ret = call();
            if ret.is_null() { 0 } else { *ret }
        }
    }
    /// What a native has that answers with somebody or something: two numbers.
    pub fn find(&self, id: u64) -> Option<[u64; 2]> {
        let (init, _, call, _) = self.native?;
        // SAFETY: as above; such an answer has 16 bytes.
        let one = unsafe {
            init(id);
            let ret = call();
            if ret.is_null() { [0; 2] } else { [*ret, *ret.add(1)] }
        };
        (one != [0; 2]).then_some(one)
    }
    pub fn has_native(&self, id: u64) -> bool {
        self.native.is_some_and(|n| unsafe { (n.3)(id) } != 0)
    }
    pub fn game_version(&self) -> u32 {
        unsafe { (self.game_version)() }
    }
    pub fn hook_version(&self) -> u32 {
        unsafe { (self.hook_version)() }
    }
    pub fn game_base(&self) -> usize {
        unsafe { (self.game_base)() as usize }
    }
}

#[cfg(test)]
pub(crate) mod fake {
    use super::*;
    use std::sync::Mutex;

    /// What was drawn: `R x y w h rgba`, `T x y size rgba align text` and `I x y w h opacity file`.
    pub(crate) static DRAWN: Mutex<Vec<String>> = Mutex::new(Vec::new());

    unsafe extern "C" fn rect(x: f32, y: f32, w: f32, h: f32, c: u32) {
        DRAWN.lock().unwrap().push(format!("R 0 {x} {y} {w} {h} {c:08x}"));
    }
    unsafe extern "C" fn text(t: *const c_char, x: f32, y: f32, s: f32, c: u32, a: i32) {
        let t = unsafe { std::ffi::CStr::from_ptr(t) }.to_str().unwrap();
        DRAWN.lock().unwrap().push(format!("T 0 {x} {y} {s} {c:08x} {a} {t}"));
    }
    /// The files given to it, by their number.
    pub(crate) static FILES: Mutex<Vec<String>> = Mutex::new(Vec::new());

    unsafe extern "C" fn texture(path: *const c_char) -> i32 {
        let path = unsafe { std::ffi::CStr::from_ptr(path) }.to_str().unwrap().to_owned();
        assert!(std::path::Path::new(&path).exists(), "{path}");
        let mut files = FILES.lock().unwrap();
        files.push(path);
        files.len() as i32 - 1
    }
    unsafe extern "C" fn image(n: i32, x: f32, y: f32, w: f32, h: f32, o: f32) {
        let file = FILES.lock().unwrap()[n as usize].clone();
        DRAWN.lock().unwrap().push(format!("I 0 {x} {y} {w} {h} {o} {file}"));
    }
    unsafe extern "C" fn no_pad(_: *mut Pad) -> i32 {
        0
    }
    unsafe extern "C" fn a(_: HMODULE, _: Script) {}
    unsafe extern "C" fn b(_: HMODULE) {}
    unsafe extern "C" fn u(_: u32) {}
    unsafe extern "C" fn k(_: KeyHandler) {}
    unsafe extern "C" fn t(_: *const c_char) {}
    unsafe extern "C" fn v() -> u32 {
        0
    }
    unsafe extern "C" fn p() -> *mut c_void {
        std::ptr::null_mut()
    }

    pub(crate) fn with_pad(pad_state: unsafe extern "C" fn(*mut Pad) -> i32) -> Api {
        Api { pad_state, ..api() }
    }

    /// The buttons to be kept from the game, call by call.
    pub(crate) static HOLDS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

    unsafe extern "C" fn kind<const K: i32>() -> i32 {
        K
    }
    unsafe extern "C" fn hold(_: HMODULE, _: *const c_char, buttons: u32) -> i32 {
        HOLDS.lock().unwrap().push(buttons);
        1
    }
    /// The same as a newer one: it tells that its pad is of the kind `K`, and it can hold single buttons of it or not.
    pub(crate) fn newer<const K: i32>(api: Api, holds: bool) -> Api {
        Api { pad_kind: Some(kind::<K>), hold_pad: if holds { Some(hold) } else { None }, ..api }
    }

    /// One that calls natives so.
    pub(crate) fn with_natives(native: Native) -> Api {
        Api { native: Some(native), ..api() }
    }

    pub(crate) fn api() -> Api {
        Api {
            module: std::ptr::null_mut(),
            script_register: a,
            script_unregister: b,
            script_wait: u,
            key_register: k,
            key_unregister: k,
            block_input: u,
            block_key: None,
            pad_state: no_pad,
            pad_kind: None,
            hold_pad: None,
            draw_rect: rect,
            draw_text: text,
            notify: t,
            create_texture: Some(texture),
            draw_image: Some(image),
            in_view: None,
            text_width: None,
            log_line: t,
            game_version: v,
            hook_version: v,
            game_base: p,
            native: None,
            vise: None,
        }
    }

    /// An older one, which draws no pictures.
    pub(crate) fn without_pictures() -> Api {
        Api { create_texture: None, draw_image: None, ..api() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn of_two_the_one_that_runs_is_taken() {
        unsafe extern "C" fn found() -> u32 {
            crate::BUILD
        }
        unsafe extern "C" fn there() -> *mut c_void {
            std::ptr::dangling_mut()
        }
        let off = |n: usize| Some(Api { module: n as HMODULE, ..fake::api() });
        let on = |n: usize| Some(Api { module: n as HMODULE, game_version: found, game_base: there, ..fake::api() });
        let taken = |hooks: Vec<Option<Api>>| pick(hooks.into_iter()).map(|api| api.module as usize);
        assert_eq!(taken(vec![on(1), off(2)]), Some(1));
        assert_eq!(taken(vec![off(1), on(2)]), Some(2));
        // One too old, or another program's.
        assert_eq!(taken(vec![None, on(2), on(3)]), Some(2));
        assert_eq!(taken(vec![off(1), None]), None);
    }

    #[test]
    fn a_version_is_read_from_its_resource() {
        let resource = |version: [u16; 4]| {
            let mut bytes = vec![0x5A; 40];
            let [a, b, c, d] = version.map(u32::from);
            [VERSION_MARK, 0x1_0000, a << 16 | b, c << 16 | d, 0].iter().for_each(|w| bytes.extend(w.to_le_bytes()));
            bytes
        };
        let read = |version| version_in(&resource(version));
        assert_eq!(read([1, 2, 3, 4]), Some(0x0001_0002_0003_0004));
        assert_eq!(version_in(&resource([1, 2, 3, 4])[..50]), None);
        assert_eq!(version_in(&[]), None);
    }
}
