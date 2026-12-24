//! Dynamic Weather & Seasons for GTA VI (Xbox Series build 1.0.2.1), as a
//! ViceHook plugin: the weather and season code of the VODKA pull request
//! #1652, with a menu of its own.
#![allow(non_snake_case)]
#![cfg_attr(test, allow(dead_code))]

mod hooks;
mod inputs;
mod lang;
mod loader;
mod menu;
mod names;
mod pad;
mod rain;
mod settings;
mod sky;
mod snow;
mod update;
mod vh;
mod weather;

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::*};

use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN, GetModuleFileNameW, GetModuleHandleExW,
};
use windows_sys::Win32::System::SystemServices::{DLL_PROCESS_ATTACH, DLL_PROCESS_DETACH};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;

const NAME: &str = "DynamicWeatherSeasons";
/// The title's PE timestamp in build 1.0.2.1.
const BUILD: u32 = 1_794_606_036;
/// Set by the copy that runs: "pid script key", for a copy loaded later
/// (ViceHook's reload). The hooks in the title cannot go, so the first copy
/// stays and a later one only hands its place to it.
const SHARED: &str = "DYNAMIC_WEATHER_SEASONS";

static SCRIPT: AtomicUsize = AtomicUsize::new(0);
static KEY: AtomicUsize = AtomicUsize::new(0);
/// Which start of the script is the live one.
static TURN: AtomicU32 = AtomicU32::new(0);

unsafe extern "C" fn on_key(key: u32, _: u16, _: u8, _: i32, _: i32, was_down: i32, is_up: i32) {
    menu::key(key, was_down != 0, is_up != 0);
}

/// ViceHook's own folder: ViceHook loads plugins from copies elsewhere.
fn folder(module: HMODULE) -> Option<PathBuf> {
    let mut buf = [0u16; 2048];
    let n = unsafe { GetModuleFileNameW(module, buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n >= buf.len() {
        return None;
    }
    use std::os::windows::ffi::OsStringExt;
    Some(PathBuf::from(std::ffi::OsString::from_wide(&buf[..n])).parent()?.to_path_buf())
}

fn start(api: &vh::Api) {
    if let Some(dir) = folder(api.module) {
        if let Ok(file) = std::fs::File::create(dir.join(format!("{NAME}.log"))) {
            let _ = tracing_subscriber::fmt().with_writer(Mutex::new(file)).with_ansi(false).with_target(false).try_init();
            // Only this library's own: else a thread of it would end without a word.
            std::panic::set_hook(Box::new(|e| tracing::error!("{e}")));
        }
        settings::load(dir.join(format!("{NAME}.ini")));
        weather::keep_season_in(dir.join(format!("{NAME}.season")));
    }
    let v = api.hook_version();
    tracing::info!("{NAME} {} on ViceHook {}.{}.{}", env!("CARGO_PKG_VERSION"), v >> 16 & 255, v >> 8 & 255, v & 255);
    // The layer, for bug reports: its program's name only.
    let layer = std::env::current_exe().ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()));
    tracing::info!("layer: {}", layer.as_deref().unwrap_or("unknown"));
    let base = api.game_base();
    let problem = if api.game_version() != BUILD || loader::image_size(base) < 0x0ABB_EF50 {
        Some(weather::Problem::OtherBuild)
    } else {
        // SAFETY: the mapped title of the build the table is for, on one of its
        // threads; `install` checks every site first. This module is pinned.
        unsafe { weather::install(&hooks::WEATHER, base) }.err()
    };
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
        lang::fill("Menu: {} or {}", &[&inputs::key().0, &inputs::pad().0]),
    ));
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
            snow::native::flakes::frame();
            update::frame(api);
        }
        api.wait();
    }
}

fn attach(module: HMODULE) -> bool {
    let Some(api) = vh::api() else { return false };
    let pid = unsafe { GetCurrentProcessId() };
    let shared = std::env::var(SHARED).ok().and_then(|v| {
        let mut n = v.split(' ').map(|p| p.parse::<usize>().ok());
        (n.next()?? == pid as usize).then_some((n.next()??, n.next()??))
    });
    let (run, key) = shared.unwrap_or_else(|| {
        let mine = (script as *const () as usize, on_key as *const () as usize);
        // SAFETY: the process's own environment, as any program sets it.
        unsafe { std::env::set_var(SHARED, format!("{pid} {} {}", mine.0, mine.1)) };
        let mut pinned = std::ptr::null_mut();
        // SAFETY: keeps this module loaded: the title's code will lead into it.
        unsafe {
            GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_PIN | GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, mine.0 as *const u16, &mut pinned);
        }
        // The snow's shader hook: before the game makes its device and pipelines.
        if api.game_version() == BUILD && loader::image_size(api.game_base()) >= 0x0ABB_EF50 {
            snow::native::early(api.game_base());
        }
        mine
    });
    SCRIPT.store(run, Release);
    KEY.store(key, Release);
    // SAFETY: functions of the first copy, which is pinned.
    unsafe {
        let key: vh::KeyHandler = std::mem::transmute(key);
        (api.key_unregister)(key); // never twice
        (api.script_register)(module, std::mem::transmute::<usize, vh::Script>(run));
        (api.key_register)(key);
    }
    true
}

#[unsafe(no_mangle)]
unsafe extern "system" fn DllMain(module: HMODULE, reason: u32, reserved: *mut c_void) -> i32 {
    match reason {
        DLL_PROCESS_ATTACH => i32::from(attach(module)),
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
