//! Dynamic Weather & Seasons for GTA VI (Xbox Series build 1.0.2.1), as a
//! ViceHook plugin: the weather and season code of the VODKA pull request
//! #1652, with a menu of its own.
#![allow(non_snake_case)]
#![cfg_attr(test, allow(dead_code))]

mod art;
mod bolts;
mod clock;
mod colours;
mod device;
mod hooks;
mod inputs;
mod lang;
mod loader;
mod menu;
mod names;
mod pad;
mod panel;
mod place;
mod rain;
mod settings;
mod sky;
mod slow;
mod snow;
mod update;
mod vh;
mod weather;
mod wonders;

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::*};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW,
    GetModuleHandleExW, GetModuleHandleW,
};
use windows_sys::Win32::System::SystemServices::{DLL_PROCESS_ATTACH, DLL_PROCESS_DETACH};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::w;

const NAME: &str = "DynamicWeatherSeasons";
/// The title's PE timestamp in build 1.0.2.1, and how large its image is at the least.
const BUILD: u32 = 1_794_606_036;
const IMAGE: usize = 0x0ABB_EF50;
/// Some of the title's functions, from all over its code: where each is, how long, and its [`snow::fnv1a`]. A layer that runs the title as a finished program of its
/// own may have given that another timestamp: then these say which build it is. One of them may be hooked.
const CODE: [(usize, usize, u64); 6] = [
    (0x20A_C060, 60, 0x8127_8C18_E01B_7566),
    (0x335_BCB0, 619, 0x2804_BDA4_D808_EC60),
    (0x405_B650, 108, 0x2080_D9CC_5734_9CDF),
    (0x540_CFB0, 576, 0x6A57_DC75_BAEB_788A),
    (0x8C_16F0, 1500, 0xF841_58C7_DBC4_F387),
    (0x155_42E0, 109, 0x45B1_613F_C2E1_30DD),
];

/// Whether the program is the title in the one build this mod knows.
fn is_known(api: &vh::Api) -> bool {
    let base = api.game_base();
    loader::image_size(base) >= IMAGE && (api.game_version() == BUILD || has_code(base))
}

fn has_code(base: usize) -> bool {
    let same = |&&(at, many, sum): &&(usize, usize, u64)| {
        // SAFETY: that much can be read.
        loader::readable(base + at, many) && snow::fnv1a(unsafe { std::slice::from_raw_parts((base + at) as *const u8, many) }) == sum
    };
    CODE.iter().filter(same).count() + 1 >= CODE.len()
}

/// How much farther on than where this mod looks for it the title's code lies in a program that is another one, if it is in there. For the log.
fn moved(base: usize) -> Option<isize> {
    let (sought, end) = (hooks::WEATHER.get_prev_day_pattern, base + loader::image_size(base));
    let mut at = base;
    while at < end {
        let Some((_, to)) = loader::region(at) else {
            at += 0x1000;
            continue;
        };
        // SAFETY: that much can be read, and is a part of a loaded program.
        let part = unsafe { std::slice::from_raw_parts(at as *const u8, to.min(end) - at) };
        if let Some(i) = part.windows(sought.entry.len()).position(|w| w == sought.entry) {
            return Some((at + i) as isize - (base + sought.rva) as isize);
        }
        at = to;
    }
    None
}
/// Set by the copy that runs: "pid script key", for a copy loaded later
/// (ViceHook's reload). The hooks in the title cannot go, so the first copy
/// stays and a later one only hands its place to it.
const SHARED: &str = "DYNAMIC_WEATHER_SEASONS";
/// Stands after these as long as that copy is still at it.
const BUSY: &str = " busy";
/// How often to look for a ViceHook that is not there yet: the snow wants to be in before the game sets up its picture.
const LOOK: Duration = Duration::from_millis(50);
/// And once there is one, for the game's imports.
const SOON: Duration = Duration::from_millis(5);
/// After so long without a start the log says what is missing.
const PATIENCE: Duration = Duration::from_secs(60);

/// This library itself.
static MODULE: AtomicUsize = AtomicUsize::new(0);
static SCRIPT: AtomicUsize = AtomicUsize::new(0);
static KEY: AtomicUsize = AtomicUsize::new(0);
/// Whether `DllMain` has just registered the mod.
static FRESH: AtomicBool = AtomicBool::new(false);
/// Where the settings were copied from, if they were.
static BROUGHT: OnceLock<PathBuf> = OnceLock::new();
/// Which start of the script is the live one.
static TURN: AtomicU32 = AtomicU32::new(0);

unsafe extern "C" fn on_key(key: u32, _: u16, _: u8, _: i32, _: i32, was_down: i32, is_up: i32) {
    menu::key(key, was_down != 0, is_up != 0);
}

/// Where a loaded module's file is.
fn path(module: HMODULE) -> Option<PathBuf> {
    let mut buf = [0u16; 2048];
    let n = unsafe { GetModuleFileNameW(module, buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n >= buf.len() {
        return None;
    }
    use std::os::windows::ffi::OsStringExt;
    Some(PathBuf::from(std::ffi::OsString::from_wide(&buf[..n])))
}

/// ViceHook's own folder: ViceHook loads plugins from copies elsewhere.
fn folder(module: HMODULE) -> Option<PathBuf> {
    Some(path(module)?.parent()?.to_path_buf())
}

/// The file name of the module the code at `at` is in, if it is in one.
fn file_of(at: usize) -> Option<String> {
    let mut module = std::ptr::null_mut();
    let how = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    // SAFETY: a plain lookup, of any address; the module is not held.
    if unsafe { GetModuleHandleExW(how, at as *const u16, &mut module) } == 0 {
        return None;
    }
    Some(path(module)?.file_name()?.to_string_lossy().into_owned())
}

fn start(api: &vh::Api) {
    if let Some(dir) = folder(api.module) {
        keep_logs(&dir);
        if let Ok(file) = std::fs::File::create(dir.join(format!("{NAME}.log"))) {
            let _ = tracing_subscriber::fmt().with_writer(Mutex::new(file)).with_ansi(false).with_target(false).try_init();
            // Only this library's own: else a thread of it would end without a word.
            std::panic::set_hook(Box::new(|e| tracing::error!("{e}")));
        }
        settings::load(dir.join(format!("{NAME}.ini")));
        weather::keep_season_in(dir.join(format!("{NAME}.season")));
        wonders::keep_in(dir.join(format!("{NAME}.rare")));
        snow::native::keep_beds_in(dir.join(format!("{NAME}.beds")));
    }
    let v = api.hook_version();
    let vise = match api.vise {
        None => String::new(),
        Some(0) => " (VISE before 0.9.7)".to_owned(),
        Some(v) => format!(" (VISE {}.{}.{})", v >> 48, v >> 32 & 0xFFFF, v >> 16 & 0xFFFF),
    };
    tracing::info!("{NAME} {} on ViceHook {}.{}.{}{vise}", env!("CARGO_PKG_VERSION"), v >> 16 & 255, v >> 8 & 255, v & 255);
    if let Some(from) = BROUGHT.get() {
        tracing::info!("settings: copied from {}", place::short(from));
    }
    // The layer, for bug reports: its program's name only.
    let layer = std::env::current_exe().ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()));
    tracing::info!("layer: {}", layer.as_deref().unwrap_or("unknown"));
    let base = api.game_base();
    let known = is_known(api);
    if !known || api.game_version() != BUILD {
        let code = if known { "the one known".to_owned() } else { format!("another one (moved by {:x?})", moved(base)) };
        tracing::info!("install: the program has the timestamp {:#x} and an image of {:#x}, its code is {code}", api.game_version(), loader::image_size(base));
    }
    let problem = if !known {
        Some(weather::Problem::OtherBuild)
    } else {
        // SAFETY: the mapped title of the build the table is for, on one of its
        // threads; `install` checks every site first. This module is pinned.
        unsafe { weather::install(&hooks::WEATHER, base, layer.as_deref(), &file_of) }.err()
    };
    if problem.is_none() {
        // SAFETY: as above; each looks at the code it goes by first.
        unsafe {
            colours::hook(base);
            bolts::hook(base);
        }
    }
    menu::set_problem(problem);
    snow::native::start();
    update::start();
    let pads = pad::install();
    tracing::info!("pad: PlayStation pads {}", if pads { "read beside the game" } else { "only as ViceHook sees them" });
    let state = problem.map_or("running".to_owned(), |p| format!("not running ({p:?})"));
    tracing::info!("{state}");
    api.log(&format!("{NAME} {}: {state}", env!("CARGO_PKG_VERSION")));
    api.notify(&format!(
        "Dynamic Weather & Seasons{}   {}",
        if problem.is_some() { format!(": {}", lang::tr("NOT running")) } else { String::new() },
        lang::fill("Menu: {} or {}", &[&inputs::key(inputs::For::Menu).0, &inputs::pad(inputs::For::Menu).0]),
    ));
}

/// The logs of the last two starts stay beside the new one: what somebody reports is often from one of those.
fn keep_logs(dir: &std::path::Path) {
    for [to, from] in [["previous2.log", "previous.log"], ["previous.log", "log"]] {
        let _ = std::fs::rename(dir.join(format!("{NAME}.{from}")), dir.join(format!("{NAME}.{to}")));
    }
}

unsafe extern "C" fn script() {
    let turn = TURN.fetch_add(1, AcqRel) + 1;
    let Some(api) = vh::api() else { return };
    if turn == 1 {
        start(api);
    }
    loop {
        // After a reload the script runs again; an older one left over idles.
        if TURN.load(Acquire) == turn {
            menu::frame(api);
            snow::native::shed::frame(api);
            snow::native::rubber::frame(api);
            snow::native::roof::frame(api);
            snow::native::flakes::frame();
            snow::native::dry_him(api);
            if snow::native::pack::news() {
                api.notify(&format!("Dynamic Weather & Seasons: the snow's shaders are ready. Restart the game once and {} draws all of the snow", snow::native::layer_name()));
            }
            wonders::frame(api);
            update::frame(api);
        }
        api.wait();
    }
}

/// The copy of the mod that runs in this process, if one does: its script and its key handler.
fn running() -> Option<(usize, usize)> {
    let pid = unsafe { GetCurrentProcessId() };
    let shared = std::env::var(SHARED).ok().filter(|v| !v.ends_with(BUSY))?;
    let mut n = shared.split(' ').map(|p| p.parse::<usize>().ok());
    (n.next()?? == pid as usize).then_some((n.next()??, n.next()??))
}

/// Registers the mod with the ViceHook that runs. `false` while there is none, or while another copy of the
/// mod is just at it.
fn attach() -> bool {
    let Some(api) = vh::api() else { return false };
    if let Some((run, key)) = running() {
        SCRIPT.store(run, Release);
        KEY.store(key, Release);
        register(api);
        return true;
    }
    if !snow::native::claim(NAME) {
        return false;
    }
    let mine = (script as *const () as usize, on_key as *const () as usize);
    // SAFETY: the process's own environment, as any program sets it.
    let share = |busy: &str| unsafe { std::env::set_var(SHARED, format!("{} {} {}{busy}", GetCurrentProcessId(), mine.0, mine.1)) };
    share(BUSY);
    pin();
    // Before the snow, which looks into them at once.
    bring_settings(api);
    // The snow's shader hook: before the game makes its device and pipelines.
    if is_known(api) {
        snow::native::early(api.game_base());
    }
    SCRIPT.store(mine.0, Release);
    KEY.store(mine.1, Release);
    register(api);
    share("");
    true
}

/// Keeps this library loaded: the title's code will lead into it, and a thread of its own runs in it.
fn pin() {
    let mut pinned = std::ptr::null_mut();
    let how = GET_MODULE_HANDLE_EX_FLAG_PIN | GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS;
    // SAFETY: a lookup by an address in this library.
    unsafe { GetModuleHandleExW(how, pin as *const () as *const u16, &mut pinned) };
}

fn register(api: &vh::Api) {
    // SAFETY: functions of the first copy, which is pinned.
    unsafe {
        let key: vh::KeyHandler = std::mem::transmute(KEY.load(Acquire));
        (api.key_unregister)(key); // never twice
        (api.script_register)(MODULE.load(Acquire) as HMODULE, std::mem::transmute::<usize, vh::Script>(SCRIPT.load(Acquire)));
        (api.key_register)(key);
    }
}

/// The settings lie beside ViceHook.dll. Another program brings its own ViceHook, elsewhere: see [`place::bring`].
fn bring_settings(api: &vh::Api) {
    let layer = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.to_path_buf()));
    let own = folder(MODULE.load(Acquire) as HMODULE);
    let Some(to) = folder(api.module) else { return };
    // The program can lie in a folder below the one with VISE.
    let beside = [to.join("mods"), to.join("plugins")];
    let places = own.into_iter().chain(layer.into_iter().flat_map(|l| [l.join("mods"), l.join("plugins"), l])).chain(beside);
    if let Some(from) = place::bring(&to, places, NAME) {
        let _ = BROUGHT.set(from);
    }
}

/// On a thread of its own. A ViceHook can come after this library: a layer that loads the `mods` folder itself
/// goes by the names, and VISE brings its own only once it has found the game.
fn wait() {
    let since = Instant::now();
    let (mut told, mut found) = (false, None);
    while KEY.load(Acquire) == 0 {
        if running().is_some() {
            return; // another copy of the mod does it
        }
        // ViceHook finds the game as soon as that is mapped. The layer can fill in its imports after that, and would do so
        // over the snow's hook.
        let early = vh::api().is_some_and(|a| is_known(a) && !snow::native::bound(a.game_base()))
            && found.get_or_insert_with(Instant::now).elapsed() < PATIENCE;
        if !early && attach() {
            break;
        }
        if !told && since.elapsed() >= PATIENCE {
            told = true;
            tell();
        }
        std::thread::sleep(if early { SOON } else { LOOK });
    }
    // A ViceHook that then never calls the script is not to go by without a word either.
    std::thread::sleep(PATIENCE);
    if SCRIPT.load(Acquire) == script as *const () as usize && TURN.load(Acquire) == 0 {
        tell();
    }
}

/// Writes into the log why the mod has not started: where the log belongs, or beside this library if that is not known.
fn tell() {
    let own = MODULE.load(Acquire) as HMODULE;
    let Some(dir) = folder(vh::api().map_or(own, |a| a.module)) else { return };
    let hooks: Vec<_> = vh::every().into_iter().filter_map(|m| Some((place::short(&path(m)?), vh::wrong(m)))).collect();
    // SAFETY: a plain lookup.
    let vise = unsafe { GetModuleHandleW(w!("vise_core.dll")) };
    let vise = (!vise.is_null()).then(|| folder(vise).is_some_and(|d| d.join("mods").join("ViceHook.dll").exists()));
    let _ = std::fs::write(dir.join(format!("{NAME}.log")), place::note(&hooks, vise));
}

/// ViceHook (since 0.9.1) and VISE (since 0.6.0) call this once the library is loaded. By it VISE knows a ViceHook
/// plugin: it lets it draw, and with its reload key it drops what the plugin registered and loads it again. This
/// library never leaves, so then only this is called, not `DllMain`.
#[unsafe(no_mangle)]
pub extern "C" fn ViceHookOnLoad() {
    if !FRESH.swap(false, AcqRel)
        && KEY.load(Acquire) != 0
        && let Some(api) = vh::api()
    {
        register(api);
    }
}

/// For a ViceHook plugin it knows of, VISE draws on the game's picture and leaves frame generation off. Beside VISE a
/// ViceHook of its own draws the menu, so VISE is not to find [`ViceHookOnLoad`] then.
fn unseen(module: HMODULE) {
    // SAFETY: a plain lookup.
    let beside = || unsafe { !GetModuleHandleW(w!("vise_core.dll")).is_null() };
    if vh::api().is_some_and(|a| a.vise.is_none() && beside()) {
        // SAFETY: this library, which Windows has just loaded.
        unsafe { loader::hide_exports(module as usize) };
    }
}

#[unsafe(no_mangle)]
unsafe extern "system" fn DllMain(module: HMODULE, reason: u32, reserved: *mut c_void) -> i32 {
    match reason {
        // Never refused: without a ViceHook it waits for one.
        DLL_PROCESS_ATTACH => {
            MODULE.store(module as usize, Release);
            let there = attach();
            FRESH.store(there, Release);
            unseen(module);
            if !there {
                pin();
                let _ = std::thread::Builder::new().name("dws-wait".into()).spawn(wait);
            }
            1
        }
        // Not when the process ends.
        DLL_PROCESS_DETACH if reserved.is_null() && KEY.load(Acquire) != 0 => {
            if let Some(api) = vh::api() {
                unsafe {
                    (api.key_unregister)(std::mem::transmute::<usize, vh::KeyHandler>(KEY.load(Acquire)));
                    (api.script_unregister)(module);
                }
            }
            1
        }
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The program of the tests is not the title, and has the bytes that are looked for in the table that says what to look for.
    #[test]
    fn another_program_is_told_apart() {
        // SAFETY: a plain lookup.
        let base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
        assert!(!has_code(base));
        let sought = hooks::WEATHER.get_prev_day_pattern;
        let at = (base + sought.rva).wrapping_add_signed(moved(base).unwrap());
        // SAFETY: it was found there.
        assert_eq!(unsafe { std::slice::from_raw_parts(at as *const u8, sought.entry.len()) }, sought.entry);
        assert_eq!(moved(base + 2), None, "no program begins there");
    }
}
