//! The device the menu is worked with now: the keyboard or a kind of pad.
//!
//! ViceHook tells the kind of its pads since 0.12.0. For an older one it follows from the game pads that Windows lists
//! as raw input devices.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::UI::Input::{
    GetRawInputDeviceInfoW, GetRawInputDeviceList, RAWINPUTDEVICELIST, RID_DEVICE_INFO, RIDI_DEVICEINFO, RIDI_DEVICENAME, RIM_TYPEHID,
};

use crate::vh::Api;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Device {
    Keyboard,
    PlayStation,
    Xbox,
    Nintendo,
}

/// In the order of their numbers.
const ALL: [Device; 4] = [Device::Keyboard, Device::PlayStation, Device::Xbox, Device::Nintendo];

/// The number of the device used last, and what [`more_buttons`] returns for it.
static LAST: AtomicU8 = AtomicU8::new(Device::Keyboard as u8);
static MORE: AtomicBool = AtomicBool::new(false);

/// The one used last; the keyboard until a pad was used.
#[allow(dead_code)]
pub(crate) fn last() -> Device {
    ALL[usize::from(LAST.load(Relaxed))]
}

/// Whether the menu can have X (Square) and L1/R1 on the device used last: only where the game does not get them too.
/// Never on the keyboard.
#[allow(dead_code)]
pub(crate) fn more_buttons() -> bool {
    MORE.load(Relaxed)
}

fn set(device: Device, more: bool) {
    LAST.store(device as u8, Relaxed);
    MORE.store(more, Relaxed);
}

/// A key of the menu went down.
#[allow(dead_code)]
pub(crate) fn key() {
    set(Device::Keyboard, false);
}

/// A button went down. `own`: on a PlayStation pad whose reports the mod sees itself, else on a pad ViceHook tells of.
/// Script thread only.
pub(crate) fn pad(api: &Api, own: bool) {
    let (device, more) = used(api, own);
    set(device, more);
}

/// A button went down on a PlayStation pad whose reports the mod sees but cannot change: the game gets X, L1 and R1 too.
#[allow(dead_code)]
pub(crate) fn pad_shared() {
    set(Device::PlayStation, false);
}

/// The device for [`pad`], and whether the menu can have more of its buttons.
fn used(api: &Api, own: bool) -> (Device, bool) {
    if own { (Device::PlayStation, true) } else { (kind(api.pad_kind(), listed), api.holds_pad()) }
}

/// A game pad as Windows lists it.
#[derive(Clone)]
struct Listed {
    vendor: u32,
    name: String,
}

const SONY: u32 = 0x054C;
const NINTENDO: u32 = 0x057E;

/// The kind of a pad by ViceHook's answer (1 Xbox, 2 PlayStation, 3 another one, 0 none) and, where that is not enough,
/// by the pads `listed`. An XInput pad, which has `IG_` in its name, comes first: ViceHook reads those with every
/// layer, others only with some.
fn kind(told: i32, listed: impl FnOnce() -> Vec<Listed>) -> Device {
    let pads = match told {
        1 => return Device::Xbox,
        2 => return Device::PlayStation,
        _ => listed(),
    };
    let from = |vendor| pads.iter().any(|pad| pad.vendor == vendor);
    match told {
        3 if from(NINTENDO) => Device::Nintendo,
        3 => Device::Xbox,
        _ if pads.iter().any(|pad| pad.name.contains("IG_")) => Device::Xbox,
        _ if from(SONY) => Device::PlayStation,
        _ if from(NINTENDO) => Device::Nintendo,
        _ => Device::Xbox,
    }
}

/// How long a list of the pads is kept (ms).
const KEEP: u64 = 2000;

/// The game pads connected, as they were at most [`KEEP`] ago.
fn listed() -> Vec<Listed> {
    static LISTED: Mutex<Option<(u64, Vec<Listed>)>> = Mutex::new(None);
    // SAFETY: only reads the clock.
    let now = unsafe { GetTickCount64() };
    let mut last = LISTED.lock().unwrap_or_else(|e| e.into_inner());
    if last.as_ref().is_none_or(|(at, _)| now.saturating_sub(*at) >= KEEP) {
        *last = Some((now, look()));
    }
    last.as_ref().map(|(_, pads)| pads.clone()).unwrap_or_default()
}

/// Asks Windows for them.
fn look() -> Vec<Listed> {
    let size = size_of::<RAWINPUTDEVICELIST>() as u32;
    let mut count = 0;
    // SAFETY: without a buffer it only counts them.
    unsafe { GetRawInputDeviceList(std::ptr::null_mut(), &mut count, size) };
    // Some room more, as others can be connected meanwhile.
    let mut all = vec![RAWINPUTDEVICELIST::default(); count as usize + 8];
    count = all.len() as u32;
    // SAFETY: at most `count` are written; with more of them than that the call fails.
    let got = unsafe { GetRawInputDeviceList(all.as_mut_ptr(), &mut count, size) };
    all.truncate(if got == u32::MAX { 0 } else { got as usize });
    all.iter().filter(|device| device.dwType == RIM_TYPEHID).filter_map(|device| game_pad(device.hDevice)).collect()
}

/// The HID device, if it is a joystick or a game pad (usage 4 or 5 of the usage page 1).
fn game_pad(device: HANDLE) -> Option<Listed> {
    let mut info = RID_DEVICE_INFO { cbSize: size_of::<RID_DEVICE_INFO>() as u32, ..Default::default() };
    let mut size = info.cbSize;
    // SAFETY: a buffer of `size` bytes; of a device that has gone nothing is written.
    let got = unsafe { GetRawInputDeviceInfoW(device, RIDI_DEVICEINFO, (&raw mut info).cast(), &mut size) };
    if matches!(got, 0 | u32::MAX) {
        return None;
    }
    // SAFETY: plain numbers, valid for any content; those of a HID device were asked for.
    let hid = unsafe { info.Anonymous.hid };
    if hid.usUsagePage != 1 || !matches!(hid.usUsage, 4 | 5) {
        return None;
    }
    let mut name = [0u16; 512];
    let mut size = name.len() as u32;
    // SAFETY: a buffer of `size` characters, which is the unit for a name.
    let got = unsafe { GetRawInputDeviceInfoW(device, RIDI_DEVICENAME, name.as_mut_ptr().cast(), &mut size) };
    let got = if got == u32::MAX { 0 } else { name.len().min(got as usize) };
    Some(Listed { vendor: hid.dwVendorId, name: String::from_utf16_lossy(&name[..got]) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vh::fake;

    const XBOX: (u32, &str) = (0x045E, r"\\?\HID#VID_045E&PID_02FF&IG_00#8&1f2e3d4c&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}");
    const DUALSENSE: (u32, &str) = (0x054C, r"\\?\HID#VID_054C&PID_0CE6&MI_03#9&2a3b4c5d&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}");
    const SWITCH: (u32, &str) = (0x057E, r"\\?\HID#VID_057E&PID_2009#7&3b4c5d6e&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}");
    const OTHER: (u32, &str) = (0x0079, r"\\?\HID#VID_0079&PID_0006#7&4c5d6e7f&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}");

    #[test]
    fn a_pads_kind_is_told_or_follows_from_those_connected() {
        let of = |told, pads: &[(u32, &str)]| kind(told, || pads.iter().map(|&(vendor, name)| Listed { vendor, name: name.to_owned() }).collect());
        assert_eq!([1, 2].map(|told| kind(told, || unreachable!())), [Device::Xbox, Device::PlayStation], "told: nothing is listed");
        for (pads, is) in [
            (&[SWITCH][..], Device::Nintendo),
            (&[DUALSENSE, XBOX, SWITCH], Device::Nintendo),
            (&[DUALSENSE, OTHER], Device::Xbox),
            (&[], Device::Xbox),
        ] {
            assert_eq!(of(3, pads), is, "another one, beside {pads:?}");
        }
        for (pads, is) in [
            (&[XBOX][..], Device::Xbox),
            (&[DUALSENSE], Device::PlayStation),
            (&[SWITCH], Device::Nintendo),
            (&[OTHER], Device::Xbox),
            (&[], Device::Xbox),
            (&[SWITCH, DUALSENSE, XBOX], Device::Xbox),
            (&[SWITCH, OTHER, DUALSENSE], Device::PlayStation),
            (&[OTHER, SWITCH], Device::Nintendo),
        ] {
            assert_eq!(of(0, pads), is, "not told, {pads:?}");
        }
    }

    #[test]
    fn more_buttons_are_the_menus_where_the_game_does_not_get_them() {
        for holds in [false, true] {
            assert_eq!(used(&fake::newer::<1>(fake::api(), holds), true), (Device::PlayStation, true), "its reports are changed");
            assert_eq!(used(&fake::newer::<1>(fake::api(), holds), false), (Device::Xbox, holds));
            assert_eq!(used(&fake::newer::<2>(fake::api(), holds), false), (Device::PlayStation, holds));
        }
    }

    /// The questions to Windows themselves: whatever is connected here, they are answered.
    #[test]
    fn windows_lists_the_pads() {
        assert!(look().iter().all(|pad| !pad.name.is_empty()));
        assert_eq!(listed().len(), listed().len());
        assert!(ALL.iter().enumerate().all(|(i, &device)| device as usize == i));
    }
}
