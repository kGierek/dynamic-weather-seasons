//! Whether a newer version is out: GitHub is asked once at each start, where the releases are. Only
//! the latest one's number is read from the answer. Nothing is downloaded, nothing is said of the
//! player or the game, and the menu can turn it off.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

use crate::inputs::{self, For};
use crate::vh::Api;
use crate::{lang, settings};

const OWN: &str = env!("CARGO_PKG_VERSION");
const NEWS: &str = "{} is out, yours is {}";
/// Told so long after the player is there, for so long, and gone bit by bit in the last part of that. The
/// other mods of the same author have the same times, each on a line of its own.
const AFTER: Duration = Duration::from_secs(8);
const FOR: Duration = Duration::from_millis(6500);
const GOES: Duration = Duration::from_millis(400);
/// The message of the first start, what opens the menu: the same for it. It has the same line, so the other one
/// waits until it is gone.
const HELLO: &str = "Dynamic Weather & Seasons: press {} to open the menu";
const HELLO_OR: &str = "Dynamic Weather & Seasons: press {} or {} to open the menu";
#[cfg(test)]
pub(crate) const HELLOS: [&str; 2] = [HELLO, HELLO_OR];
const HELLO_AFTER: Duration = Duration::from_secs(4);
const HELLO_FOR: Duration = Duration::from_secs(9);
const PLAYER: u64 = 0x6471_F11F_F69D_8A77;
/// Its line, from the lowest up: 0 is Fire Rate Fix, 1 is Enhanced Triggers.
const LINE: f32 = 2.0;
/// It looks as ViceHook's own messages do: where it begins, how wide and high it is, and the text in it (parts of
/// the screen). A text too long for it makes it wider.
const LEFT: f32 = 0.015;
const TOP: f32 = 0.86 - 0.046 * LINE;
const WIDE: f32 = 0.30;
const HIGH: f32 = 0.040;
const TEXT: [f32; 3] = [0.026, 0.009, 0.019];
const ROOM: f32 = 0.008;

static NEWER: OnceLock<String> = OnceLock::new();
static PLAYS: OnceLock<Instant> = OnceLock::new();
static TOLD: AtomicBool = AtomicBool::new(false);
/// Since when it is told, and how wide it is.
static SINCE: OnceLock<(Instant, f32)> = OnceLock::new();
static HELLO_SINCE: OnceLock<(Instant, f32)> = OnceLock::new();

/// The newer version there is, once that is known, in words.
pub(crate) fn news() -> Option<String> {
    NEWER.get().map(|to| lang::fill(NEWS, &[to, OWN]))
}

/// At the start, once the settings are read.
pub(crate) fn start() {
    if settings::value(settings::CHECK_UPDATES) == 0 {
        return;
    }
    let ask = || match ask::latest() {
        Ok(tag) if is_newer(&tag, OWN) => {
            tracing::info!("update: {tag} is out");
            let _ = NEWER.set(tag);
        }
        Ok(tag) => tracing::info!("update: none (the latest is {tag})"),
        Err(e) => tracing::info!("update: GitHub gave no answer: {e}"),
    };
    let _ = std::thread::Builder::new().name("dws-update".into()).spawn(ask);
}

/// From the script, each frame: says it once, where it can be seen. Not by ViceHook's own message, whose time
/// cannot be chosen.
pub(crate) fn frame(api: &Api) {
    if TOLD.load(Relaxed) && (HELLO_OVER.load(Relaxed) || !settings::first_start()) {
        return;
    }
    if PLAYS.get().is_none() && (!api.has_native(PLAYER) || api.find(PLAYER).is_some()) {
        let _ = PLAYS.set(Instant::now());
    }
    if hello(api) {
        return;
    }
    let Some(to) = NEWER.get().filter(|_| !TOLD.load(Relaxed)) else { return };
    let text = format!("Dynamic Weather & Seasons {to} is out. You have {OWN}.");
    if SINCE.get().is_none() {
        if PLAYS.get().is_none_or(|t| t.elapsed() < AFTER) || !api.in_view() {
            return;
        }
        let _ = SINCE.set((Instant::now(), wide_for(api, &text)));
        tracing::info!("update: told");
    }
    let Some(&(since, wide)) = SINCE.get() else { return };
    if !draw(api, &text, wide, since.elapsed(), FOR) {
        TOLD.store(true, Relaxed);
    }
}

/// Said for as long as it is to be, at this start.
static HELLO_OVER: AtomicBool = AtomicBool::new(false);

/// What the first start says: nothing where neither a key nor a pad opens the menu.
fn hello_text() -> Option<String> {
    let ((key, code), (pad, combo)) = (inputs::key(For::Menu), inputs::pad(For::Menu));
    match (code != 0, combo != (0, 0)) {
        (true, true) => Some(lang::fill(HELLO_OR, &[&key, &pad])),
        (true, false) => Some(lang::fill(HELLO, &[&key])),
        (false, true) => Some(lang::fill(HELLO, &[&pad])),
        (false, false) => None,
    }
}

/// Once at each start until the menu was opened: tells what opens it. Whether that is still to come or
/// there now.
fn hello(api: &Api) -> bool {
    if HELLO_OVER.load(Relaxed) || !settings::first_start() {
        return false;
    }
    let Some(text) = hello_text() else {
        HELLO_OVER.store(true, Relaxed);
        return false;
    };
    if HELLO_SINCE.get().is_none() {
        if PLAYS.get().is_none_or(|t| t.elapsed() < HELLO_AFTER) || !api.in_view() {
            return true;
        }
        let _ = HELLO_SINCE.set((Instant::now(), wide_for(api, &text)));
        tracing::info!("first start: told what opens the menu");
    }
    let there = HELLO_SINCE.get().is_some_and(|&(since, wide)| draw(api, &text, wide, since.elapsed(), HELLO_FOR));
    if !there {
        HELLO_OVER.store(true, Relaxed);
    }
    there
}

/// How wide the message with this text is.
fn wide_for(api: &Api, text: &str) -> f32 {
    let long = api.text_width(text, TEXT[2]).unwrap_or_else(|| lang::width(text) * TEXT[2] * 9.0 / 16.0);
    WIDE.max(TEXT[0] - LEFT + long + ROOM)
}

/// The message as it is so long after it came, there for `whole`; false once it is gone.
fn draw(api: &Api, text: &str, wide: f32, since: Duration, whole: Duration) -> bool {
    let left = whole.saturating_sub(since);
    if left.is_zero() {
        return false;
    }
    let there = (left.as_secs_f32() / GOES.as_secs_f32()).min(1.0);
    let seen = |rgba: u32| rgba & !0xFF | ((rgba & 0xFF) as f32 * there) as u32;
    api.rect(LEFT, TOP, wide, HIGH, seen(0x0E11_18E8));
    api.rect(LEFT, TOP, 0.004, HIGH, seen(0xFF3E_9AFF));
    api.text(text, TEXT[0], TOP + TEXT[1], TEXT[2], seen(0xF2F2_F7FF), 0);
    true
}

fn is_newer(tag: &str, own: &str) -> bool {
    settings::version(tag).zip(settings::version(own)).is_some_and(|(to, own)| to > own)
}

/// The number of the release in GitHub's answer.
fn tag(answer: &str) -> Option<&str> {
    let (_, rest) = answer.split_once("\"tag_name\"")?;
    let tag = rest.trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?.split('"').next()?;
    (tag.len() <= 32 && settings::version(tag).is_some()).then_some(tag)
}

/// The question itself, by Windows' own HTTP. Its library is loaded only for that.
#[cfg(not(test))]
mod ask {
    use std::ffi::c_void;
    use std::mem::transmute;
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Foundation::HMODULE;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};

    const HOST: &str = "api.github.com";
    const PATH: &str = "/repos/kGierek/dynamic-weather-seasons/releases/latest";
    /// So much of the answer is read at most (bytes): the number stands near its beginning.
    const MOST: usize = 128 * 1024;
    const PATIENCE: i32 = 8000; // ms, for each step
    const AUTOMATIC_PROXY: u32 = 4;
    const SECURE: u32 = 0x0080_0000;
    const STATUS_AS_NUMBER: u32 = 19 | 0x2000_0000;

    type Handle = *mut c_void;
    type Open = unsafe extern "system" fn(*const u16, u32, *const u16, *const u16, u32) -> Handle;
    type Timeouts = unsafe extern "system" fn(Handle, i32, i32, i32, i32) -> i32;
    type Connect = unsafe extern "system" fn(Handle, *const u16, u16, u32) -> Handle;
    type Request = unsafe extern "system" fn(Handle, *const u16, *const u16, *const u16, *const u16, *const *const u16, u32) -> Handle;
    type Send = unsafe extern "system" fn(Handle, *const u16, u32, *const c_void, u32, u32, usize) -> i32;
    type Receive = unsafe extern "system" fn(Handle, *mut c_void) -> i32;
    type Headers = unsafe extern "system" fn(Handle, u32, *const u16, *mut c_void, *mut u32, *mut u32) -> i32;
    type Read = unsafe extern "system" fn(Handle, *mut c_void, u32, *mut u32) -> i32;
    type Close = unsafe extern "system" fn(Handle) -> i32;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    /// What was opened, closed again with it.
    struct Opened(Handle, Close);
    impl Drop for Opened {
        fn drop(&mut self) {
            // SAFETY: a handle this library gave, closed once.
            unsafe { (self.1)(self.0) };
        }
    }

    pub(super) fn latest() -> Result<String, &'static str> {
        // SAFETY: the system's own library, its functions as they are documented, with buffers
        // that outlive each call.
        unsafe {
            let lib: HMODULE = LoadLibraryExW(wide("winhttp.dll").as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if lib.is_null() {
                return Err("no winhttp.dll");
            }
            let find = |name: &'static [u8]| GetProcAddress(lib, name.as_ptr()).ok_or("a function is missing");
            let open: Open = transmute(find(b"WinHttpOpen\0")?);
            let timeouts: Timeouts = transmute(find(b"WinHttpSetTimeouts\0")?);
            let connect: Connect = transmute(find(b"WinHttpConnect\0")?);
            let request: Request = transmute(find(b"WinHttpOpenRequest\0")?);
            let send: Send = transmute(find(b"WinHttpSendRequest\0")?);
            let receive: Receive = transmute(find(b"WinHttpReceiveResponse\0")?);
            let headers: Headers = transmute(find(b"WinHttpQueryHeaders\0")?);
            let read: Read = transmute(find(b"WinHttpReadData\0")?);
            let close: Close = transmute(find(b"WinHttpCloseHandle\0")?);
            let opened = |h: Handle, what| if h.is_null() { Err(what) } else { Ok(Opened(h, close)) };

            let agent = wide(concat!("DynamicWeatherSeasons/", env!("CARGO_PKG_VERSION")));
            let session = opened(open(agent.as_ptr(), AUTOMATIC_PROXY, null(), null(), 0), "no session")?;
            timeouts(session.0, PATIENCE, PATIENCE, PATIENCE, PATIENCE);
            let host = opened(connect(session.0, wide(HOST).as_ptr(), 443, 0), "no connection")?;
            let asked = opened(request(host.0, wide("GET").as_ptr(), wide(PATH).as_ptr(), null(), null(), null(), SECURE), "no request")?;
            let accept = wide("Accept: application/vnd.github+json");
            if send(asked.0, accept.as_ptr(), accept.len() as u32 - 1, null(), 0, 0, 0) == 0 || receive(asked.0, null_mut()) == 0 {
                return Err("offline, or not reached");
            }
            let (mut status, mut size) = (0u32, 4u32);
            if headers(asked.0, STATUS_AS_NUMBER, null(), (&raw mut status).cast(), &mut size, null_mut()) == 0 || status != 200 {
                return Err(if status == 404 { "no release" } else { "refused" });
            }
            let (mut all, mut part) = (Vec::new(), [0u8; 4096]);
            while all.len() < MOST {
                let mut n = 0u32;
                if read(asked.0, part.as_mut_ptr().cast(), part.len() as u32, &mut n) == 0 || n == 0 {
                    break;
                }
                all.extend_from_slice(&part[..n as usize]);
                if let Some(tag) = super::tag(&String::from_utf8_lossy(&all)) {
                    return Ok(tag.to_owned());
                }
            }
            Err("no number in the answer")
        }
    }
}

#[cfg(test)]
mod ask {
    pub(super) fn latest() -> Result<String, &'static str> {
        Err("not in tests")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_number_is_read_from_the_answer() {
        let answer = r#"{"url":"https://api.github.com/x","author":{"login":"kGierek"},"tag_name": "0.9.1","name":"0.9.1","body":"\"tag_name\":\"9\""}"#;
        assert_eq!(tag(answer), Some("0.9.1"));
        assert_eq!(tag(r#"{"tag_name":"v1.2"}"#), Some("v1.2"));
        // Cut off in the middle it says nothing wrong, and neither does anything else.
        assert_eq!(tag(r#"{"tag_name":"beta"}"#), None);
        assert_eq!(tag(r#"{"message":"Not Found"}"#), None);
        assert_eq!(tag(r#"{"tag_name"#), None);
    }

    /// On the third line for 6.5 s, and less and less of it in the last 0.4 s.
    #[test]
    fn it_is_drawn_as_long_as_it_should() {
        let at = |ms: u64| {
            crate::vh::fake::DRAWN.lock().unwrap().clear();
            let there = draw(&crate::vh::fake::api(), "0.9.1 is out", WIDE, Duration::from_millis(ms), FOR);
            let drawn = std::mem::take(&mut *crate::vh::fake::DRAWN.lock().unwrap());
            assert_eq!(drawn.len(), if there { 3 } else { 0 });
            drawn
        };
        // The menu's tests look at what is drawn, too.
        let _one = settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        assert!((TOP - 0.768).abs() < 1e-6);
        let all = at(0);
        assert!(all[0].starts_with("R 0 0.015 0.768") && all[0].ends_with("0.3 0.04 0e1118e8") && all[1].ends_with("0.004 0.04 ff3e9aff"), "{all:?}");
        assert!(all[2].starts_with("T 0 0.026 0.777") && all[2].ends_with("0.019 f2f2f7ff 0 0.9.1 is out"), "{all:?}");
        assert_eq!(at(6099), all);
        let half = at(6300);
        assert!(half[0].ends_with("0e111874") && half[2].contains("f2f2f77f"), "{half:?}");
        assert!(at(6500).is_empty() && at(60_000).is_empty());
    }

    /// Only on the first start, and gone as soon as the menu was opened.
    #[test]
    fn the_first_start_tells_what_opens_the_menu() {
        let _one = settings::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        settings::reset();
        let api = crate::vh::fake::api();
        settings::not_first();
        assert!(!hello(&api));
        settings::tests::first();
        assert!(hello(&api) && settings::first_start(), "waits for the player");
        settings::not_first();
        assert!(!hello(&api));
        assert_eq!(hello_text().unwrap(), "Dynamic Weather & Seasons: press F12 or R1 + Right to open the menu");
        inputs::set_pad(For::Menu, "off");
        assert_eq!(hello_text().unwrap(), "Dynamic Weather & Seasons: press F12 to open the menu");
        inputs::set_key(For::Menu, "off");
        assert_eq!(hello_text(), None);
        settings::reset();
    }

    #[test]
    fn only_a_higher_number_is_newer() {
        assert!(is_newer("0.9.1", "0.9.0") && is_newer("0.10.0", "0.9.9") && is_newer("v1", "0.9.0"));
        assert!(!is_newer("0.9.0", "0.9.0") && !is_newer("0.8.3", "0.9.0") && !is_newer("1.0.0-rc1", "0.9.0"));
    }
}
