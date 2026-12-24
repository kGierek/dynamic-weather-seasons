//! ViceHook's exports, looked up by name: those of 0.3.3 (the one Kerosene
//! brings) are required, newer ones are used when there.

use std::ffi::{CString, c_char, c_void};
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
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
    draw_rect: unsafe extern "C" fn(f32, f32, f32, f32, u32),
    draw_text: unsafe extern "C" fn(*const c_char, f32, f32, f32, u32, i32),
    notify: unsafe extern "C" fn(*const c_char),
    /// Whether the game's window is seen, and how wide a text gets (part of the screen's width): newer ones only.
    in_view: Option<unsafe extern "C" fn() -> i32>,
    text_width: Option<unsafe extern "C" fn(*const c_char, f32) -> f32>,
    log_line: unsafe extern "C" fn(*const c_char),
    game_version: unsafe extern "C" fn() -> u32,
    hook_version: unsafe extern "C" fn() -> u32,
    game_base: unsafe extern "C" fn() -> *mut c_void,
    /// nativeInit, nativePush64, nativeCall and nativeExists, if all are there.
    native: Option<Native>,
}

type Native = (unsafe extern "C" fn(u64), unsafe extern "C" fn(u64), unsafe extern "C" fn() -> *const u64, unsafe extern "C" fn(u64) -> i32);

// SAFETY: plain function addresses and a module handle.
unsafe impl Send for Api {}
unsafe impl Sync for Api {}

static API: OnceLock<Option<Api>> = OnceLock::new();

/// The exports; `None` without ViceHook or with one too old.
pub(crate) fn api() -> Option<&'static Api> {
    API.get_or_init(|| {
        // SAFETY: plain lookups; every type below is the one in ViceHook's main.h.
        unsafe {
            let module = GetModuleHandleW(w!("ViceHook.dll"));
            if module.is_null() {
                return None;
            }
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
                draw_rect: get!("drawRect"),
                draw_text: get!("drawText"),
                notify: get!("showNotification"),
                in_view: GetProcAddress(module, c"gameInView".as_ptr().cast())
                    .map(|f| std::mem::transmute::<_, unsafe extern "C" fn() -> i32>(f)),
                text_width: GetProcAddress(module, c"getTextWidth".as_ptr().cast())
                    .map(|f| std::mem::transmute::<_, unsafe extern "C" fn(*const c_char, f32) -> f32>(f)),
                log_line: get!("logLine"),
                game_version: get!("getGameVersion"),
                hook_version: get!("getHookVersion"),
                game_base: get!("getGameBase"),
                native: (|| Some((get!("nativeInit"), get!("nativePush64"), get!("nativeCall"), get!("nativeExists"))))(),
            })
        }
    })
    .as_ref()
}

fn c(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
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
    /// Whether a native that answers with somebody or something (two numbers) has one.
    pub fn finds(&self, id: u64) -> bool {
        let Some((init, _, call, _)) = self.native else { return false };
        // SAFETY: as above; such an answer has 16 bytes.
        unsafe {
            init(id);
            let ret = call();
            !ret.is_null() && (*ret != 0 || *ret.add(1) != 0)
        }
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

    /// What was drawn: `R x y w h rgba` and `T x y size rgba align text`.
    pub(crate) static DRAWN: Mutex<Vec<String>> = Mutex::new(Vec::new());

    unsafe extern "C" fn rect(x: f32, y: f32, w: f32, h: f32, c: u32) {
        DRAWN.lock().unwrap().push(format!("R 0 {x} {y} {w} {h} {c:08x}"));
    }
    unsafe extern "C" fn text(t: *const c_char, x: f32, y: f32, s: f32, c: u32, a: i32) {
        let t = unsafe { std::ffi::CStr::from_ptr(t) }.to_str().unwrap();
        DRAWN.lock().unwrap().push(format!("T 0 {x} {y} {s} {c:08x} {a} {t}"));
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
            draw_rect: rect,
            draw_text: text,
            notify: t,
            in_view: None,
            text_width: None,
            log_line: t,
            game_version: v,
            hook_version: v,
            game_base: p,
            native: None,
        }
    }
}
