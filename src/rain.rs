//! Restore missing free-roam rain on build 1.0.2.1.
//!
//! Adapted from @kGierek's rebase (#2326, originally #1652) of Enlil's
//! rain fix (GPL-3.0-or-later), based on KetcappDev's Larp Universal Rain Fix
//! (MIT, <https://github.com/KetcappDev/Larp-Universal-Rain-Fix>).
//!
//! Only the records of the weathers on screen can affect this update ([`Blend`]).
//! Re-read them after every dynamic update, including the first one after a save load.
//! This avoids keeping a table of stale pointers or hooking save loading.
//! F10 publishes a choice. Only the weather thread touches title memory.
//!
//! A weather that rains gets the whole preset of a base type that does: its grey sky,
//! its light and its wind. A drizzle, and all that falls as snow, keeps a look of the free
//! roam's own, with only the rain put in ([`Preset`]). And it rains in waves ([`wave`]).

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use crate::hooks::{Weather, WeatherGlobals};

const WEATHER_TYPE_COUNT: usize = 0x0AB4_5E80;
const WEATHER_TYPES_PTR: usize = 0x0AB4_5EB8;
const PREV_TYPE_IDX: usize = 0x0AB4_6190;
const NEXT_TYPE_IDX: usize = 0x0AB4_6194;
const INTERP: usize = 0x0AB4_6198;
/// Negative values let the game sample the weather at the camera.
const RAIN_FX_OVERRIDE: usize = 0x09E6_FFD0;
/// From there: how much of that is to fall as snow.
const SNOW: usize = 8;

/// A weather type's record.
const TYPE_STRIDE: usize = 0x38;
/// The module (its name hash) for how much of the sky rains, which the title lays over the light's table: by that
/// the ground gets wet in the picture and puddles fill.
const TYPE_PRECIP: usize = 0x0C;
/// The free roam's rain has w_mod_precip_100_rain: it wets all of the ground. So does the one of its heavy rains and of the
/// hurricane, whose name is not known. With all others that gets wet in patches at the most, and in thunder and most
/// drizzle hardly or not at all: the title lets no rain fall there, but we do.
const PRECIP_RAIN: u32 = 0x2045_4440;
const PRECIP_HEAVY: u32 = 0x60CE_51BB;
const TYPE_PRESET: usize = 0x28;
const TYPE_KIND: usize = 0x30;
const PRESET_RAIN: usize = 0x18;
/// What such a look takes of the rainy base type's preset ([`Preset::with_rain`]): how hard it falls, and the rings of
/// the drops in puddles.
const FROM_RAINY: [std::ops::Range<usize>; 2] = [PRESET_RAIN..PRESET_RAIN + 4, 0x134..0x14C];
/// The wind: how strong (from, to, m/s), from where, and how it turns and comes in gusts.
const PRESET_WIND: [std::ops::Range<usize>; 2] = [0x08..0x18, 0x50..0x98];
const PRESET_WIND_TO: usize = 0x0C;
const PRESET_SIZE: usize = 0x170;
/// The cycle's types start here; below are the base types (by their own name).
const FIRST_CYCLE_TYPE: usize = 17;
const MAX_TYPES: u32 = 512;

const RAINY_BASE_TYPES: [usize; 5] = [7, 8, 10, 11, 12];
/// The one of them that has a blue sky with some clouds all the same.
const DRIZZLE: usize = 7;

/// The base type that rains for a wet kind (its name hash), if it is one.
fn rainy_base(kind: u32) -> Option<usize> {
    Some(match kind {
        0x54A6_9840 => 8,  // rain -> rain
        0x7D71_0BF6 => 10, // heavyrain -> thunderstorm
        0xE726_79D5 => 12, // shower -> shower
        0x031E_5073 => 12, // showers -> shower
        0xE7CB_5783 => 10, // heavyshower -> thunderstorm
        0x995C_7F44 => DRIZZLE,
        0x7C1C_4A13 => 10, // thunderstorm -> thunderstorm
        0x6515_D1FA => 11, // tropicalstorm -> hurricane
        0x320D_0951 => 11, // hurricane -> hurricane
        0xB677_829F => 8,  // thunder -> rain (the game's own thunder is dry)
        0x606D_FA69 => 10, // thunderlightning -> thunderstorm
        _ => return None,
    })
}

/// The free roam's own presets with a closed cloud cover, by their name.
const OVERCAST: u32 = 0x147A_144F;
const HEAVY_CLOUDS: u32 = 0xD117_1F87;
const TROPICAL_STORM: u32 = 0xFBA8_0676;

/// Which of them the free roam itself gives a wet kind (its name hash), where it does not leave it an open sky.
fn grey_sky(kind: u32) -> u32 {
    match kind {
        0xE726_79D5 | 0x031E_5073 | 0x995C_7F44 | 0xB677_829F => OVERCAST, // shower, showers, drizzle, thunder
        _ => HEAVY_CLOUDS,
    }
}

fn sanitize_interp(interp: f32) -> f32 {
    if interp.is_finite() {
        interp.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Rain gets stronger and weaker all the time, by the game's own clock: it stays as it is while that stands, and is
/// the same again after a load. How long it is from one strength to the next (in-game seconds: the first is about 80
/// seconds, the other 22), and how much of it each has.
const WAVES: [(i64, f32); 2] = [(40 * 60, 0.7), (11 * 60, 0.3)];
/// So much of a weather's rain falls at the least, and at the most.
const LEAST: f32 = 0.5;
const MOST: f32 = 1.3;
/// The steps of what is asked for: none is seen, and there are so few of them that ours is known again
/// ([`State::written`]).
const STEPS: f32 = 64.0;

/// How strong a rain of this `amount` (0 to 1) is at in-game second `now`.
fn wave(amount: f32, now: i64) -> f32 {
    // As far apart as can be for one that comes after the other.
    let drawn = |n: i64, every: i64| {
        let mut x = (n as u64 ^ (every as u64) << 40).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        x = (x ^ x >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ x >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
        (x >> 40) as f32 / (1u32 << 24) as f32
    };
    let smooth = |p: f32| p * p * (3.0 - 2.0 * p);
    let part: f32 = WAVES
        .iter()
        .map(|&(every, of)| {
            let (n, p) = (now.div_euclid(every), smooth(now.rem_euclid(every) as f32 / every as f32));
            of * (drawn(n, every) * (1.0 - p) + drawn(n + 1, every) * p)
        })
        .sum();
    step((amount * (LEAST + (MOST - LEAST) * smooth(part))).min(1.0))
}

/// The one of [`STEPS`] next to that, but never none.
fn step(strong: f32) -> f32 {
    (strong * STEPS).round().max(1.0) / STEPS
}

fn blend_rain(prev: f32, next_idx: i32, next: f32, interp: f32) -> f32 {
    if next_idx < 0 {
        prev
    } else {
        prev * (1.0 - interp) + next * interp
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MappedRegion {
    base: usize,
    end: usize,
    writable: bool,
}

impl MappedRegion {
    const EMPTY: Self = Self {
        base: 0,
        end: 0,
        writable: false,
    };
}

/// Small cache of committed Win32 virtual-memory regions verified via
/// `VirtualQuery`. Avoids calling `VirtualQuery` on every weather tick (which
/// contends on the process-wide Windows VAD lock with GPU page-watch/pager
/// `VirtualProtect`/`VirtualAlloc` calls and stalls the update thread).
/// Invalidated whenever the title's weather table or atmosphere manager root
/// pointer changes or becomes null.
struct MappedCache {
    entries: [MappedRegion; 16],
    len: usize,
    next: usize,
}

impl MappedCache {
    const fn new() -> Self {
        Self {
            entries: [MappedRegion::EMPTY; 16],
            len: 0,
            next: 0,
        }
    }

    fn clear(&mut self) {
        self.len = 0;
        self.next = 0;
    }

    fn record(&mut self, region: MappedRegion) {
        for slot in &mut self.entries[..self.len] {
            if slot.base == region.base && slot.end == region.end {
                slot.writable |= region.writable;
                return;
            }
        }
        if self.len < self.entries.len() {
            self.entries[self.len] = region;
            self.len += 1;
        } else {
            self.entries[self.next] = region;
            self.next = (self.next + 1) % self.entries.len();
        }
    }

    fn check(&mut self, addr: usize, len: usize, write: bool) -> bool {
        let Some(end) = addr.checked_add(len) else {
            return false;
        };
        if addr < 0x10000 || len == 0 {
            return false;
        }
        for entry in &self.entries[..self.len] {
            if entry.base <= addr && end <= entry.end && (!write || entry.writable) {
                return true;
            }
        }
        let Some(region) = query_mapped_region(addr, len, write) else {
            return false;
        };
        self.record(region);
        true
    }
}

impl Default for MappedCache {
    fn default() -> Self {
        Self::new()
    }
}

// Count even probes that bypass the cache, without counting parallel tests.
#[cfg(test)]
thread_local! {
    static REGION_PROBES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

// Check dynamic title pointers before forming references. The weather thread
// owns the lifetime of the active table and its records throughout this hook.
fn query_mapped_region(addr: usize, len: usize, write: bool) -> Option<MappedRegion> {
    #[repr(C)]
    struct MemoryBasicInformation {
        base_address: usize,
        allocation_base: usize,
        allocation_protect: u32,
        partition_id: u16,
        region_size: usize,
        state: u32,
        protect: u32,
        kind: u32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn VirtualQuery(
            address: *const core::ffi::c_void,
            buffer: *mut MemoryBasicInformation,
            length: usize,
        ) -> usize;
    }
    const MEM_COMMIT: u32 = 0x1000;
    const PAGE_GUARD: u32 = 0x100;
    const READ: u32 = 0x02 | 0x04 | 0x08 | 0x20 | 0x40 | 0x80;
    const WRITE: u32 = 0x04 | 0x08 | 0x40 | 0x80;
    let end = addr.checked_add(len)?;
    if addr < 0x10000 || len == 0 {
        return None;
    }
    let mut info = std::mem::MaybeUninit::<MemoryBasicInformation>::uninit();
    let size = size_of::<MemoryBasicInformation>();
    #[cfg(test)]
    REGION_PROBES.set(REGION_PROBES.get() + 1);
    // SAFETY: VirtualQuery only probes the address. The output has the Win64 layout.
    if unsafe { VirtualQuery(addr as *const _, info.as_mut_ptr(), size) } != size {
        return None;
    }
    // SAFETY: the complete structure was returned.
    let info = unsafe { info.assume_init() };
    let limit = info.base_address.checked_add(info.region_size)?;
    let writable = info.protect & WRITE != 0;
    let readable = info.protect & READ != 0;
    (info.state == MEM_COMMIT
        && info.protect & PAGE_GUARD == 0
        && if write { writable } else { readable }
        && info.base_address <= addr
        && end <= limit)
        .then_some(MappedRegion {
            base: info.base_address,
            end: limit,
            writable,
        })
}

fn mapped(addr: usize, len: usize, write: bool) -> bool {
    query_mapped_region(addr, len, write).is_some()
}

/// Read an aligned word from a live, checked title range.
///
/// # Safety
/// `addr` must be 4-byte aligned and readable for the duration of the call.
unsafe fn word(addr: usize) -> u32 {
    unsafe { (addr as *const u32).read_volatile() }
}

/// # Safety
/// `addr` must be pointer-aligned and readable for the duration of the call.
unsafe fn pointer(addr: usize) -> usize {
    unsafe { (addr as *const usize).read_volatile() }
}

/// # Safety
/// `addr` must be readable for the duration of the call.
unsafe fn byte(addr: usize) -> u8 {
    unsafe { (addr as *const u8).read_volatile() }
}

fn preset_rain_with(preset: usize, cache: &mut MappedCache) -> Option<f32> {
    if preset == 0 {
        return Some(0.0);
    }
    if !preset.is_multiple_of(4) || !cache.check(preset, PRESET_RAIN + 4, false) {
        return None;
    }
    // SAFETY: the weather update holds this preset live, checked through the rain field.
    let value = f32::from_bits(unsafe { word(preset + PRESET_RAIN) });
    value.is_finite().then(|| value.max(0.0))
}

#[cfg(test)]
fn preset_rain(preset: usize) -> Option<f32> {
    let mut cache = MappedCache::new();
    preset_rain_with(preset, &mut cache)
}

/// What a weather type is like. How much it rains is one number of many: above all a preset names the
/// table of the light, the sky and the colours by the time of day (+0x14C) and two pictures for the
/// clouds (+0x154, +0x158), and it has the wind. Of the free roam's wet types most have that of a dry
/// weather, with an open sky, and all but the hurricanes have no rain in it.
///
/// So what falls as rain gets the one of the rainy base type, the title's own, as a whole. But the base
/// type for drizzle has an open sky itself ([`DRIZZLE`]), and snow is flat and white in the light of the
/// base types. A drizzle, and what falls as snow, gets a copy of its own preset, or of one with a
/// [`grey_sky`] where its own is open, and only [`FROM_RAINY`] is the base type's, and [`PRESET_WIND`]
/// where that is stronger: the free roam's thunderstorms have hardly any (2 m/s, those with rain 16).
///
/// They need no more than that: how wet the ground gets, thunder and lightning come from the
/// modules a type's record names, which the title puts over whatever table is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, align(16))]
struct Preset([u32; PRESET_SIZE / 4]);

impl Preset {
    /// The title's at `at`. None: it cannot be read in whole.
    fn read(at: usize, cache: &mut MappedCache) -> Option<Self> {
        (at.is_multiple_of(4) && cache.check(at, PRESET_SIZE, false))
            // SAFETY: checked. The title fills its presets in once, when it loads the weathers.
            .then(|| Self(unsafe { (at as *const [u32; PRESET_SIZE / 4]).read_volatile() }))
    }

    /// Whether its clouds are closed.
    fn is_grey(&self) -> bool {
        [OVERCAST, HEAVY_CLOUDS, TROPICAL_STORM].contains(&self.0[0])
    }

    /// Where there is one like this, but with the rain of `rainy`. `made`: those made before. None of
    /// them is changed or freed again: another of the title's threads may still read it when the weather
    /// is long another. A weather that comes back gets the one it had, so there are no more than there
    /// are wet weathers.
    fn with_rain(mut self, rainy: &Self, made: &mut Vec<&'static Self>) -> usize {
        let wind = |of: &Self| f32::from_bits(of.0[PRESET_WIND_TO / 4]);
        let windier = wind(rainy) > wind(&self);
        for range in FROM_RAINY.into_iter().chain(PRESET_WIND.into_iter().filter(|_| windier)) {
            let words = range.start / 4..range.end / 4;
            self.0[words.clone()].copy_from_slice(&rainy.0[words]);
        }
        let one = made.iter().copied().find(|p| **p == self).unwrap_or_else(|| {
            let new: &'static Self = Box::leak(Box::new(self));
            made.push(new);
            new
        });
        std::ptr::from_ref(one) as usize
    }

}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Types {
    table: usize,
    count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Patch {
    index: usize,
    kind: u32,
    original: usize,
    /// The rainy base type's, or one of ours for a drizzle and for what falls as snow ([`Preset`]).
    replacement: usize,
    snow: bool,
    /// The module it had in place of [`PRECIP_RAIN`], which it has with that.
    precip: Option<u32>,
}

/// For each weather of a [`Blend`].
type Patches = [Option<Patch>; 3];

impl Types {
    fn checked_with(table: usize, count: u32, cache: &mut MappedCache) -> Option<Self> {
        let count = count as usize;
        if count <= FIRST_CYCLE_TYPE || count > MAX_TYPES as usize {
            return None;
        }
        (table.is_multiple_of(align_of::<AtomicUsize>())
            && cache.check(table, count * TYPE_STRIDE, true))
        .then_some(Self { table, count })
    }

    #[cfg(test)]
    fn checked(table: usize, count: u32) -> Option<Self> {
        let mut cache = MappedCache::new();
        Self::checked_with(table, count, &mut cache)
    }

    fn record(&self, index: usize) -> Option<usize> {
        (index < self.count).then(|| self.table + index * TYPE_STRIDE)
    }

    fn kind(&self, index: usize, cache: &mut MappedCache) -> Option<u32> {
        let record = self.record(index)?;
        // SAFETY: checked, aligned record within the current table.
        let named = unsafe { pointer(record + TYPE_KIND) };
        if named == 0 {
            return Some(if index < FIRST_CYCLE_TYPE {
                unsafe { word(record) }
            } else {
                0
            });
        }
        if !named.is_multiple_of(4) || !cache.check(named, 4, false) {
            return None;
        }
        // SAFETY: the kind's name hash is live and readable.
        Some(unsafe { word(named) })
    }

    fn slot(&self, index: usize) -> Option<&AtomicUsize> {
        let record = self.record(index)?;
        // SAFETY: checked for read/write, aligned, and never retained beyond this tick.
        Some(unsafe { AtomicUsize::from_ptr((record + TYPE_PRESET) as *mut usize) })
    }

    fn preset(&self, index: usize) -> Option<usize> {
        Some(self.slot(index)?.load(Ordering::Relaxed))
    }

    /// As [`Self::slot`].
    fn precip(&self, index: usize) -> Option<&AtomicU32> {
        let record = self.record(index)?;
        // SAFETY: as there.
        Some(unsafe { AtomicU32::from_ptr((record + TYPE_PRECIP) as *mut u32) })
    }

    /// Puts [`PRECIP_RAIN`] in for its `own` module, or that back, only where the other still is.
    fn wet(&self, index: usize, own: u32, on: bool) {
        let (from, to) = if on { (own, PRECIP_RAIN) } else { (PRECIP_RAIN, own) };
        let _ = self.precip(index).map(|p| p.compare_exchange(from, to, Ordering::Relaxed, Ordering::Relaxed));
    }

    /// Whether neither weather of `blend` has any rain of its own (none at all,
    /// not one that only ramps out): only then is a falling rain one left behind.
    fn dry(&self, blend: Blend, cache: &mut MappedCache) -> bool {
        let rain = |idx: i32, cache: &mut MappedCache| {
            usize::try_from(idx).ok().and_then(|i| self.preset(i)).and_then(|p| preset_rain_with(p, cache))
        };
        let Some(prev) = rain(blend.prev, &mut *cache) else { return false };
        let next = if blend.next < 0 || blend.next == blend.prev { Some(0.0) } else { rain(blend.next, &mut *cache) };
        prev <= 0.0 && next.is_some_and(|n| n <= 0.0)
    }

    /// The free roam's preset of that name: the title's, so with no rain. One of ours that is in has some.
    fn named(&self, name: u32, cache: &mut MappedCache) -> Option<Preset> {
        let mut is = |i: usize| Preset::read(self.preset(i)?, cache).filter(|p| p.0[0] == name && p.0[PRESET_RAIN / 4] == 0);
        (FIRST_CYCLE_TYPE..self.count).find_map(&mut is)
    }

    /// What a drizzle, or a weather that falls as snow, gets in place of its own preset, `original` ([`Preset`]). Where
    /// the title has no grey sky for it: `rainy` as it is, as for rain.
    fn under_grey_sky(&self, original: usize, kind: u32, rainy: usize, made: &mut Vec<&'static Preset>, cache: &mut MappedCache) -> Option<usize> {
        let own = if original == 0 { None } else { Some(Preset::read(original, cache)?) };
        let look = own.filter(Preset::is_grey).or_else(|| self.named(grey_sky(kind), cache));
        Some(match look {
            Some(look) => look.with_rain(&Preset::read(rainy, cache)?, made),
            None => rainy,
        })
    }

    // Compute all changes before writing any. If the weather table is
    // partially constructed, retry on the next tick without a partial patch.
    fn sample(
        &self,
        index: usize,
        snow: bool,
        old: &Patches,
        made: &mut Vec<&'static Preset>,
        cache: &mut MappedCache,
    ) -> Option<(f32, Option<Patch>)> {
        let current = self.preset(index)?;
        let kind = self.kind(index, cache)?;
        let ours = old
            .iter()
            .flatten()
            .find(|p| p.index == index && p.kind == kind && p.replacement == current);
        let base = rainy_base(kind);
        if ours.is_none() {
            let rain = preset_rain_with(current, cache)?;
            if rain > 0.0 || base.is_none() {
                return Some((rain, None));
            }
        }
        let original = ours.map_or(current, |p| p.original);
        let rainy = self.preset(base?)?;
        let amount = preset_rain_with(rainy, cache)?;
        if amount <= 0.0 || (ours.is_some() && preset_rain_with(original, cache)? > 0.0) {
            return None;
        }
        let grey = |snow: bool| snow || base == Some(DRIZZLE);
        let replacement = match ours {
            _ if !grey(snow) => rainy,
            Some(p) if grey(p.snow) => p.replacement,
            _ => self.under_grey_sky(original, kind, rainy, made, cache)?,
        };
        let is = self.precip(index)?.load(Ordering::Relaxed);
        let own = ours.and_then(|p| p.precip).or((![PRECIP_RAIN, PRECIP_HEAVY].contains(&is)).then_some(is));
        Some((
            amount,
            Some(Patch {
                index,
                kind,
                original,
                replacement,
                snow,
                precip: own.filter(|_| !snow),
            }),
        ))
    }

    fn plan(
        &self,
        blend: Blend,
        old: &Patches,
        made: &mut Vec<&'static Preset>,
        cache: &mut MappedCache,
    ) -> Option<Plan> {
        let types = blend.types();
        let (mut rain, mut patches) = ([0.0; 3], [None; 3]);
        for (i, &ty) in types.iter().enumerate() {
            if let Some(same) = types[..i].iter().position(|&t| t == ty) {
                rain[i] = rain[same];
            } else if i == 0 || ty != -1 {
                (rain[i], patches[i]) = self.sample(usize::try_from(ty).ok()?, blend.snow[i], old, made, cache)?;
            }
        }
        let amount = blend_rain(rain[0], blend.next, rain[1], sanitize_interp(blend.interp));
        // Under the third it stops as that one comes in: no rain from its clear sky. Its own rain begins with it, but not
        // where it is snow: that goes by the two alone.
        let third = if blend.snow[2] && amount <= 0.0 { 0.0 } else { rain[2] };
        let amount = blend_rain(amount, blend.over, third, sanitize_interp(blend.laid));
        if amount <= 0.0 && !patches.iter().flatten().any(|p: &Patch| p.index as i32 == blend.over) {
            return None;
        }
        if patches != *old && patches.iter().any(Option::is_some) {
            for base in RAINY_BASE_TYPES {
                if preset_rain_with(self.preset(base)?, cache)? <= 0.0 {
                    return None;
                }
            }
        }
        Some(Plan {
            patches,
            intensity: amount.min(1.0),
        })
    }

    /// Those of `old` that are still in, of weathers still on screen: they stay until these have gone, or the sky
    /// would jump as a mission takes the weather. None comes in anew, so what a mission puts on looks as the title
    /// made it.
    fn held(&self, old: &Patches, shown: Blend, cache: &mut MappedCache) -> Patches {
        old.map(|p| {
            p.filter(|p| {
                shown.types().contains(&(p.index as i32)) && self.preset(p.index) == Some(p.replacement) && self.kind(p.index, cache) == Some(p.kind)
            })
        })
    }

    fn restore(&self, patch: Patch, cache: &mut MappedCache) {
        // A load can rebuild a table in place. Never replace a different kind,
        // a new game-owned preset or a pointer whose old allocation is gone.
        if self.kind(patch.index, cache) == Some(patch.kind)
            && let Some(slot) = self.slot(patch.index)
            && slot.load(Ordering::Relaxed) == patch.replacement
            && preset_rain_with(patch.original, cache).is_some()
        {
            let _ = slot.compare_exchange(
                patch.replacement,
                patch.original,
                Ordering::Relaxed,
                Ordering::Relaxed,
            );
            if let Some(own) = patch.precip {
                self.wet(patch.index, own, false);
            }
        }
    }
}

/// What is on screen.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Blend {
    prev: i32,
    next: i32,
    interp: f32,
    /// The title's overtime weather (-1: none). It fades in over these two: when a script asks for it, after a mission,
    /// and as the menu's preview is held.
    over: i32,
    /// How much of the sky that one has by now.
    laid: f32,
    /// Which of the three fall as snow.
    snow: [bool; 3],
}

impl Blend {
    const NOTHING: Self = Self { prev: -1, next: -1, interp: 0.0, over: -1, laid: 0.0, snow: [false; 3] };

    fn types(&self) -> [i32; 3] {
        [self.prev, self.next, self.over]
    }
}

impl Default for Blend {
    fn default() -> Self {
        Self::NOTHING
    }
}

struct Plan {
    patches: Patches,
    intensity: f32,
}

#[derive(Default)]
struct State {
    table: Option<Types>,
    patches: Patches,
    /// The presets for snow made so far.
    made: Vec<&'static Preset>,
    /// What is on screen, also while a mission has the weather ([`Types::held`]). Nothing while the fix is off: then
    /// all goes back at once.
    shown: Blend,
    // Original and last written bits, so even a nonstandard override round-trips exactly.
    fx: Option<(u32, u32)>,
    // Last logged engagement state: Some((prev, next, patched_count)) when active, None when idle.
    logged_active: Option<(i32, i32, u8)>,
    // The game's "no rain" value seen when we first drove the rain, and the
    // intensities we wrote since: the game and VODKA's copy of this fix can put
    // one of them back after the rain, which then falls on in dry weather.
    sentinel: Option<u32>,
    written: Vec<u32>,
    /// The in-game second, for the waves; none: it rains as strong all the time.
    time: Option<i64>,
    // Root pointers (`WEATHER_TYPES_PTR`, `atmos_preset_mgr_ptr`) for `mapped_cache` invalidation.
    last_roots: (usize, usize),
    mapped_cache: MappedCache,
}

impl State {
    /// In dry weather: a falling rain we wrote earlier, left behind, goes back
    /// to the game's "no rain". Anyone else's value stays.
    fn clear_left(&mut self, fx: &AtomicU32) {
        let Some(sentinel) = self.sentinel else { return };
        let now = fx.load(Ordering::Relaxed);
        if now != sentinel
            && self.written.contains(&now)
            && fx.compare_exchange(now, sentinel, Ordering::Relaxed, Ordering::Relaxed).is_ok()
        {
            tracing::info!(intensity = f32::from_bits(now), "rain fix: cleared a rain left behind in dry weather");
        }
    }

    /// A rain that the launcher's rain fix left on ([`FOLLOWS`]) is ours from here on, to change and to end. Not while
    /// a mission is on: what falls then can be its own.
    ///
    /// # Safety
    /// As [`tick`].
    unsafe fn take_over(&mut self, site: &Site, follows: &AtomicBool) {
        // SAFETY: `valid_image` has checked both.
        let (mission, left) = unsafe { (byte(site.base + site.globals.on_mission_flag), word(site.base + RAIN_FX_OVERRIDE)) };
        if mission != 0 || !follows.swap(false, Ordering::Relaxed) {
            return;
        }
        // It puts on some, and all at the most. What was there before is the game's "no rain".
        if self.fx.is_none() && f32::from_bits(left) > 0.0 && f32::from_bits(left) <= 1.0 {
            self.fx = Some(((-1.0f32).to_bits(), left));
            tracing::info!(intensity = f32::from_bits(left), "rain fix: the launcher's own left a rain on, it is ours now");
        }
    }

    fn release_fx(&mut self, fx: &AtomicU32) {
        if let Some((original, mine)) = self.fx.take() {
            let _ = fx.compare_exchange(mine, original, Ordering::Relaxed, Ordering::Relaxed);
        }
    }

    /// `blend`: what is to rain. None: something else has the weather, or the fix is off.
    fn update(&mut self, types: Option<Types>, blend: Option<Blend>, fx: &AtomicU32) {
        let Some(types) = types else {
            // A transient invalid table or count drops our FX override but keeps
            // remembered preset patches so disabling later can still restore them
            // if the same table returns.
            self.release_fx(fx);
            return;
        };
        if self.table.is_some_and(|old| old.table != types.table) {
            self.release_fx(fx);
            self.patches = [None; 3];
        }
        self.table = Some(types);
        let plan = blend.and_then(|b| types.plan(b, &self.patches, &mut self.made, &mut self.mapped_cache));
        let wanted = match (&plan, blend) {
            (Some(plan), _) => plan.patches,
            (None, Some(_)) => [None; 3],
            (None, None) => types.held(&self.patches, self.shown, &mut self.mapped_cache),
        };
        let mut kept_unresolved = [None; 3];
        let mut unresolved_n = 0usize;
        for &patch in self.patches.iter().flatten() {
            if !wanted.iter().flatten().any(|w| (w.index, w.kind, w.original) == (patch.index, patch.kind, patch.original)) {
                if patch.index < types.count {
                    types.restore(patch, &mut self.mapped_cache);
                } else if unresolved_n < kept_unresolved.len() {
                    kept_unresolved[unresolved_n] = Some(patch);
                    unresolved_n += 1;
                }
            }
        }
        if unresolved_n != 0 {
            // A transiently shrunk count hid an owned patch at the same table
            // address. Restore any remaining owned patches that are still in
            // bounds, release FX, and keep only the unresolved patches until
            // the table count recovers so disabling/missions can still restore
            // every slot we touched.
            for &patch in self.patches.iter().flatten() {
                if patch.index < types.count {
                    types.restore(patch, &mut self.mapped_cache);
                }
            }
            self.patches = kept_unresolved;
            self.release_fx(fx);
            return;
        }
        for (i, change) in wanted.iter().enumerate() {
            let Some(patch) = *change else { continue };
            let Some(slot) = types.slot(patch.index) else {
                continue;
            };
            // From one look of ours to the other at once: its own in between could be seen.
            let is = slot.load(Ordering::Relaxed);
            let ours = self.patches.iter().flatten().find(|p| (p.index, p.kind, p.original, p.replacement) == (patch.index, patch.kind, patch.original, is));
            let from = if ours.is_some() { is } else { patch.original };
            if from != patch.replacement
                && slot
                    .compare_exchange(
                        from,
                        patch.replacement,
                        // Whoever finds it there finds all of it filled in.
                        Ordering::Release,
                        Ordering::Relaxed,
                    )
                    .is_err()
            {
                // Roll back only slots we acquired or already owned. A game
                // write that won this comparison must be left alone.
                for &p in wanted[..i].iter().chain(&self.patches).flatten() {
                    types.restore(p, &mut self.mapped_cache);
                }
                self.patches = [None; 3];
                self.release_fx(fx);
                return;
            }
            let had = ours.and_then(|p| p.precip);
            if had != patch.precip
                && let Some(own) = had.or(patch.precip)
            {
                types.wet(patch.index, own, patch.precip.is_some());
            }
        }
        self.patches = wanted;
        let Some(plan) = plan.filter(|p| p.intensity > 0.0) else {
            self.release_fx(fx);
            if blend.is_some_and(|b| types.dry(b, &mut self.mapped_cache)) {
                self.clear_left(fx);
            }
            return;
        };
        let now = fx.load(Ordering::Relaxed);
        // The title keeps what stands there over some of its scenes and puts it back after them. The waves have gone
        // on by then, but it is ours all the same: left alone it would fall as hard until all is dry.
        let back = || self.sentinel.filter(|_| self.written.contains(&now)).map(|none| (none, now));
        let owned = self.fx.filter(|&(_, mine)| mine == now).or_else(back);
        if owned.is_none() {
            self.fx = None;
            let current = f32::from_bits(now);
            // Acquire only from the game's finite negative inactive sentinel (e.g. -1.0).
            if !(current.is_finite() && current < 0.0) {
                return;
            }
        }
        let original = owned.map_or(now, |(saved, _)| saved);
        let mine = self.time.map_or_else(|| step(plan.intensity), |now| wave(plan.intensity, now)).to_bits();
        if self.fx == Some((original, mine)) && now == mine {
            return;
        }
        if fx
            .compare_exchange(now, mine, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
        {
            self.fx = Some((original, mine));
            if self.sentinel.is_none() && f32::from_bits(original) < 0.0 {
                self.sentinel = Some(original);
            }
            if !self.written.contains(&mine) {
                if self.written.len() > STEPS as usize {
                    self.written.remove(0);
                }
                self.written.push(mine);
            }
        }
    }
}

struct Site {
    base: usize,
    globals: WeatherGlobals,
}

static SITE: OnceLock<Site> = OnceLock::new();
static STATE: Mutex<State> = Mutex::new(State {
    table: None,
    patches: [None; 3],
    made: Vec::new(),
    shown: Blend::NOTHING,
    fx: None,
    logged_active: None,
    sentinel: None,
    written: Vec::new(),
    time: None,
    last_roots: (0, 0),
    mapped_cache: MappedCache::new(),
});

/// Set when ours takes the place of the launcher's weather fix. Its rain fix ran in that one's hook and has stopped with
/// it, in the middle of a rain perhaps, which falls for good then.
pub(crate) static FOLLOWS: AtomicBool = AtomicBool::new(false);

fn valid_image(base: usize, size: usize, w: &Weather) -> bool {
    let g = &w.globals;
    let fields = [
        (WEATHER_TYPES_PTR, 8),
        (WEATHER_TYPE_COUNT, 4),
        (PREV_TYPE_IDX, 4),
        (NEXT_TYPE_IDX, 4),
        (INTERP, 4),
        (RAIN_FX_OVERRIDE, 4),
        (RAIN_FX_OVERRIDE + SNOW, 4),
        (g.on_mission_flag, 1),
        (g.atmos_preset_mgr_ptr, 8),
        (g.force_type_idx, 4),
        (g.override_type_idx, 4),
        (g.over_type_idx, 4),
        (g.over_dur_ms, 4),
        (g.over_rem_ms, 4),
        (g.freeze_weather, 1),
        (g.script_trans_prev, 4),
        (g.script_trans_next, 4),
    ];
    let f = w.update_dynamic;
    base >= 0x10000
        && base.checked_add(size).is_some()
        && f.rva
            .checked_add(f.entry.len())
            .is_some_and(|end| end <= size)
        && mapped(base + f.rva, f.entry.len(), false)
        && fields.into_iter().all(|(rva, len)| {
            rva.checked_add(len).is_some_and(|end| end <= size)
                && (base + rva).is_multiple_of(len)
                && mapped(base + rva, len, rva == RAIN_FX_OVERRIDE)
        })
}

impl Site {
    /// True only when a story mission or cutscene atmosphere manager owns weather.
    /// A mission owns it once it puts its own weather on (a lock, a freeze, an
    /// override or a scripted change): one that leaves the weather alone keeps
    /// the falling drops, so nothing changes on screen as it starts or ends.
    /// Free-roam weather locks (`force_type_idx`, `override_type_idx`, `over_type_idx`,
    /// `freeze_weather`) are intentionally allowed so player/trainer weather selection
    /// still receives working rain presets and falling drops.
    fn mission_or_cutscene_with(&self, cache: &mut MappedCache) -> bool {
        let g = &self.globals;
        // SAFETY: valid_image checked each fixed global before installation.
        unsafe {
            if byte(self.base + g.on_mission_flag) != 0 && self.weather_set() {
                return true;
            }
            let mgr = pointer(self.base + g.atmos_preset_mgr_ptr);
            mgr != 0
                && (!mgr.is_multiple_of(4) || !cache.check(mgr, 8, false) || word(mgr + 4) != 0)
        }
    }

    /// Whether the weather is set by a script: locked, frozen, overridden or in
    /// a scripted change.
    fn weather_set(&self) -> bool {
        let g = &self.globals;
        // SAFETY: valid_image checked each fixed global before installation.
        unsafe {
            word(self.base + g.force_type_idx) as i32 >= 0
                || word(self.base + g.override_type_idx) as i32 >= 0
                || word(self.base + g.over_type_idx) as i32 != -1
                || byte(self.base + g.freeze_weather) != 0
                || (word(self.base + g.script_trans_prev) as i32 != -1
                    && word(self.base + g.script_trans_next) as i32 != -1)
        }
    }

    #[cfg(test)]
    fn mission_or_cutscene(&self) -> bool {
        let mut cache = MappedCache::new();
        self.mission_or_cutscene_with(&mut cache)
    }

    /// What is on screen: what the title's light, clouds and wind go by. A forced or overriding
    /// weather is in there too, as the title puts it in. The other way round it is not so: while
    /// the menu's preview fades from one weather to the next, the first is still forced.
    fn active_blend(&self) -> Blend {
        // SAFETY: valid_image checked each fixed global before installation.
        unsafe {
            Blend {
                prev: word(self.base + PREV_TYPE_IDX) as i32,
                next: word(self.base + NEXT_TYPE_IDX) as i32,
                interp: f32::from_bits(word(self.base + INTERP)),
                over: word(self.base + self.globals.over_type_idx) as i32,
                laid: 1.0 - f32::from_bits(word(self.base + self.globals.over_rem_ms)) / f32::from_bits(word(self.base + self.globals.over_dur_ms)),
                ..Blend::NOTHING
            }
        }
    }
}

/// # Safety
/// Call only synchronously on the title's weather thread immediately after the
/// dynamic weather update, while the title owns and keeps the active records live.
/// `STATE` serializes only Rust-side bookkeeping, not foreign game writers.
/// `now`: the in-game second, if the clock is known. `snow`: whether what falls
/// in a weather type is snow now.
pub(crate) unsafe fn tick(now: Option<i64>, snow: impl Fn(i32) -> bool) {
    let Some(site) = SITE.get() else { return };
    let enabled = crate::settings::rain_fix();
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: as below.
    unsafe { state.take_over(site, &FOLLOWS) };
    // Snow falls as strong as its weather has it.
    // SAFETY: checked with the word before it, 16 bytes of the title's own.
    let snows = f32::from_bits(unsafe { word(site.base + RAIN_FX_OVERRIDE + SNOW) }) > 0.0;
    state.time = now.filter(|_| !snows);
    // SAFETY: SITE was validated at install and the caller keeps the records live.
    unsafe { tick_at(site, &mut state, enabled, snow) }
}

// Same safety requirements as tick, with a validated site and exclusive state.
unsafe fn tick_at(site: &Site, state: &mut State, enabled: bool, snow: impl Fn(i32) -> bool) {
    if !enabled && state.fx.is_none() && state.patches == [None; 3] && state.written.is_empty() {
        return;
    }
    // SAFETY: on the weather thread after its update. All globals were checked
    // at install. Only this tick holds references into the live weather table.
    unsafe {
        let base = site.base;
        let raw_table = pointer(base + WEATHER_TYPES_PTR);
        let raw_mgr = pointer(base + site.globals.atmos_preset_mgr_ptr);
        if raw_table == 0 || (raw_table, raw_mgr) != state.last_roots {
            state.mapped_cache.clear();
            state.last_roots = (raw_table, raw_mgr);
        }
        let types = Types::checked_with(
            raw_table,
            word(base + WEATHER_TYPE_COUNT),
            &mut state.mapped_cache,
        );
        let mission = site.mission_or_cutscene_with(&mut state.mapped_cache);
        state.shown = if enabled { site.active_blend() } else { Blend::NOTHING };
        let blend = (enabled && !mission).then(|| {
            state.shown.snow = state.shown.types().map(|ty| types.is_some() && ty >= 0 && snow(ty));
            state.shown
        });
        let fx = AtomicU32::from_ptr((base + RAIN_FX_OVERRIDE) as *mut u32);
        state.update(types, blend, fx);
        // The launcher's fix can have taken one of ours for the game's, to put back once it stops itself. So that is
        // looked for while ours has stopped, too: in a mission's weather, where neither lets it rain, else in a dry one.
        if blend.is_none() && (mission || types.is_some_and(|t| t.dry(site.active_blend(), &mut state.mapped_cache))) {
            state.clear_left(fx);
        }
        let active_key = state.fx.map(|(_, mine)| {
            let patched = state.patches.iter().flatten().count() as u8;
            (state.shown.prev, state.shown.next, patched, f32::from_bits(mine))
        });
        let compact = active_key.map(|(p, n, c, _)| (p, n, c));
        if compact != state.logged_active {
            state.logged_active = compact;
            if let Some((prev, next, patched, intensity)) = active_key {
                tracing::info!(
                    prev,
                    next,
                    patched,
                    intensity,
                    "rain fix: driving falling rain"
                );
            } else {
                let reason = if !enabled {
                    "disabled"
                } else if mission {
                    "mission_or_cutscene"
                } else {
                    "dry_or_external"
                };
                tracing::info!(reason, "rain fix: released");
            }
        }
    }
}

/// Sets the rain fix up for the title at `base`; `weather`'s hook calls
/// [`tick`]. VODKA hooks the weather update for its own rain fix even while that
/// is off, so a hook says nothing about it: ours always runs, first. Theirs then
/// finds the weather raining and leaves it, and takes over when ours is switched
/// off (with the whole preset of a rainy base type for snow as well).
pub(crate) fn install(w: &Weather, base: usize, size: usize) {
    if !valid_image(base, size, w) {
        tracing::warn!("rain fix: invalid weather image ranges");
        return;
    }
    let _ = SITE.set(Site { base, globals: w.globals });
    tracing::info!("rain fix: ready");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interp_and_missing_next_type_preserve_rain() {
        assert_eq!(sanitize_interp(f32::NAN), 0.0);
        assert_eq!(sanitize_interp(1.5), 1.0);
        assert_eq!(sanitize_interp(-0.2), 0.0);
        assert_eq!(blend_rain(0.75, -1, 0.0, 1.0), 0.75);
        assert_eq!(blend_rain(0.75, 8, 0.25, 0.5), 0.5);
    }

    #[test]
    fn rain_comes_in_waves() {
        for amount in [0.2f32, 0.4, 0.6, 0.8, 1.0] {
            let day = 20_000 * 86_400i64;
            let all: Vec<f32> = (0..20 * 86_400).map(|s| wave(amount, day + s)).collect();
            let (least, most) = all.iter().fold((9.0f32, 0.0f32), |(a, b), &v| (a.min(v), b.max(v)));
            let mean = all.iter().map(|&v| f64::from(v)).sum::<f64>() / all.len() as f64;
            println!("{amount}: {least:.3} to {most:.3}, {mean:.3} as a rule");
            // Never next to none, never more than the title knows, and as a rule about as much as the weather's.
            assert!(least > amount * 0.45 && most <= (amount * MOST).min(1.0) + 1.0 / STEPS && most > (amount * 1.1).min(0.99));
            assert!((0.75..1.05).contains(&(mean / f64::from(amount))));
            // No jump, and no long time without a change.
            assert!(all.windows(2).all(|w| (w[0] - w[1]).abs() <= 1.0 / STEPS + 1e-6));
            let by = |h: &[f32]| h.iter().fold(0.0f32, |a, &v| a.max(v)) - h.iter().fold(9.0f32, |a, &v| a.min(v));
            let still = all.chunks(3 * 3600).filter(|h| by(h) < amount * 0.15).count();
            println!("   {still} of {} times three hours all but the same", all.len() / (3 * 3600));
            assert!(still <= all.len() / (3 * 3600) / 8);
            // The same clock, the same rain.
            assert_eq!(wave(amount, day + 12_345), all[12_345]);
        }
        // Before 1970, too.
        assert!((-100_000..0).all(|s| (0.2..0.8).contains(&wave(0.6, s))));
    }

    /// Snow has no waves, but steps all the same: whatever a long fade has asked for is known again.
    #[test]
    fn a_fade_in_snow_is_known_again() {
        let world = World::new();
        let types = world.fill();
        let mut state = knows(&[&world]);
        let mut seen = std::collections::BTreeSet::new();
        for i in 1..=2000 {
            state.update(Some(types), Some(Blend { prev: 0, next: 17, interp: i as f32 / 2000.0, ..Blend::NOTHING }), &world.fx);
            assert!((world.intensity() - 0.75 * i as f32 / 2000.0).abs() <= 1.0 / STEPS);
            seen.insert(world.fx.load(Ordering::Relaxed));
        }
        for left in seen {
            state.update(Some(types), Some(DRY), &world.fx);
            world.fx.store(left, Ordering::Relaxed);
            state.update(Some(types), Some(DRY), &world.fx);
            assert_eq!(world.intensity(), -1.0, "{}", f32::from_bits(left));
        }
    }

    /// As it goes up and down what is asked for goes with it, and all of it is known as ours again.
    #[test]
    fn what_is_asked_for_goes_with_the_waves() {
        let world = World::new();
        let types = world.fill();
        let mut state = knows(&[&world]);
        let mut seen = std::collections::BTreeSet::new();
        for s in (0..40 * 3600).step_by(20) {
            state.time = Some(s);
            state.update(Some(types), Some(WET), &world.fx);
            assert_eq!(world.intensity(), wave(0.75, s));
            assert!(world.rains(&types, 17));
            seen.insert(world.fx.load(Ordering::Relaxed));
        }
        assert!(seen.len() > 20 && seen.iter().all(|v| state.written.contains(v)));
        // Snow comes: as strong as the weather has it. Then it is over, and nothing is left of it.
        state.time = None;
        state.update(Some(types), Some(WET), &world.fx);
        assert_eq!(world.intensity(), 0.75);
        state.update(Some(types), Some(DRY), &world.fx);
        assert_eq!(world.intensity(), -1.0);
        // One that somebody put back later goes, too.
        world.fx.store(*seen.iter().next().unwrap(), Ordering::Relaxed);
        state.update(Some(types), Some(DRY), &world.fx);
        assert_eq!(world.intensity(), -1.0);
    }

    /// The title keeps what is asked for over some of its scenes and puts it back after them. By then the waves have
    /// gone on, but it is ours again: it goes on with them, and out with the weather.
    #[test]
    fn what_the_title_puts_back_is_ours_again() {
        let world = World::new();
        let types = world.fill();
        let mut state = knows(&[&world]);
        let mut rain = |s: i64, blend: Blend| {
            state.time = Some(s);
            state.update(Some(types), Some(blend), &world.fx);
            world.intensity()
        };
        let kept = rain(0, WET);
        let later = (0..).step_by(60).find(|&s| (wave(0.75, s) - kept).abs() > 0.1).unwrap();
        let goes = Blend { next: 0, interp: 0.9, ..WET };
        for blend in [WET, goes] {
            assert_ne!(rain(later, WET), kept);
            world.fx.store(kept.to_bits(), Ordering::Relaxed);
            assert_eq!(rain(later, blend), wave(blend_rain(0.75, blend.next, 0.0, blend.interp), later));
        }
        assert_eq!(rain(later, DRY), -1.0);
        // Somebody else's is left alone, as ever.
        world.fx.store(0.3f32.to_bits(), Ordering::Relaxed);
        assert_eq!((rain(later, WET), rain(later, DRY)), (0.3, 0.3));
    }

    #[test]
    fn every_wet_kind_has_a_rainy_base_type() {
        for kind in [
            0x54A6_9840,
            0x7D71_0BF6,
            0xE726_79D5,
            0x995C_7F44,
            0x7C1C_4A13,
            0x6515_D1FA,
            0xB677_829F,
            0x606D_FA69,
        ] {
            assert!(
                rainy_base(kind).is_some_and(|b| (7..=12).contains(&b) && b != 9),
                "{kind:#x}"
            );
        }
        assert_eq!(rainy_base(0x614A_1F91), None); // Sunny
    }

    const WET: Blend = Blend {
        prev: 17,
        next: -1,
        interp: 1.0,
        ..Blend::NOTHING
    };
    const SNOW: Blend = Blend { snow: [true; 3], ..WET };
    const DRY: Blend = Blend {
        prev: 0,
        next: -1,
        interp: 0.0,
        ..Blend::NOTHING
    };

    // Synthetic title layout, including real pointers and the field offsets used by the hook.
    struct World {
        records: [AtomicUsize; 19 * TYPE_STRIDE / 8],
        wet: [AtomicU32; PRESET_SIZE / 4],
        dry: [AtomicU32; PRESET_SIZE / 4],
        kind: AtomicU32,
        fx: AtomicU32,
    }

    impl World {
        fn new() -> Self {
            Self {
                records: std::array::from_fn(|_| AtomicUsize::new(0)),
                // No wind: each has its own.
                wet: std::array::from_fn(|w| AtomicU32::new(if PRESET_WIND.iter().any(|r| r.contains(&(w * 4))) { 0 } else { 0.75f32.to_bits() })),
                // Each number another, to know it again. It does not rain.
                dry: std::array::from_fn(|w| AtomicU32::new(if w == PRESET_RAIN / 4 { 0 } else { 0x1000 + w as u32 })),
                kind: AtomicU32::new(0x54A6_9840),
                fx: AtomicU32::new((-1.0f32).to_bits()),
            }
        }

        fn init(&self) -> Types {
            let types = self.fill();
            assert_eq!(Types::checked(types.table, 19), Some(types));
            types
        }

        /// The same, but asks the system nothing.
        fn fill(&self) -> Types {
            let types = Types { table: self.records.as_ptr() as usize, count: 19 };
            for i in RAINY_BASE_TYPES {
                types
                    .slot(i)
                    .unwrap()
                    .store(self.wet.as_ptr() as usize, Ordering::Relaxed);
            }
            for i in [17, 18] {
                self.records[(i * TYPE_STRIDE + TYPE_KIND) / 8]
                    .store(self.kind.as_ptr() as usize, Ordering::Relaxed);
                types
                    .slot(i)
                    .unwrap()
                    .store(self.dry.as_ptr() as usize, Ordering::Relaxed);
            }
            types
        }

        fn intensity(&self) -> f32 {
            f32::from_bits(self.fx.load(Ordering::Relaxed))
        }

        /// Whether type `i` has the rainy base types' own preset.
        fn rains(&self, types: &Types, i: usize) -> bool {
            types.preset(i) == Some(self.wet.as_ptr() as usize)
        }

        /// Whether it is as wet as that, and what it is like else ([`FROM_RAINY`]) is this world's own.
        fn snows(&self, types: &Types, i: usize) -> bool {
            let mut own: [u32; PRESET_SIZE / 4] = std::array::from_fn(|w| self.dry[w].load(Ordering::Relaxed));
            FROM_RAINY.into_iter().flat_map(|r| r.start / 4..r.end / 4).for_each(|w| own[w] = self.wet[w].load(Ordering::Relaxed));
            words(types.preset(i).unwrap()) == own
        }

        /// Its sky is a grey one of the free roam's.
        fn grey(self) -> Self {
            self.dry[0].store(HEAVY_CLOUDS, Ordering::Relaxed);
            self
        }
    }

    fn words(preset: usize) -> [u32; PRESET_SIZE / 4] {
        // SAFETY: a world's or one of ours: live, and as large.
        unsafe { (preset as *const [u32; PRESET_SIZE / 4]).read() }
    }

    /// A state that knows the memory of these already. It asks the system nothing, so that a test
    /// with it runs on any.
    fn knows(worlds: &[&World]) -> State {
        let mut state = State::default();
        for world in worlds {
            let base = std::ptr::from_ref(*world) as usize;
            state.mapped_cache.record(MappedRegion { base, end: base + size_of::<World>(), writable: true });
        }
        state
    }

    /// All but the rain stays the weather's own where that falls as snow, for two at once as well. The title's
    /// presets are never written to, and each weather has its own back when it is over.
    #[test]
    fn a_weather_that_snows_keeps_its_look() {
        let (world, second) = (World::new().grey(), World::new().grey());
        let types = world.fill();
        second.dry[0x14C / 4].store(0xCAFE, Ordering::Relaxed);
        let own = [world.dry.as_ptr() as usize, second.dry.as_ptr() as usize];
        types.slot(18).unwrap().store(own[1], Ordering::Relaxed);
        let titles = [own[0], own[1], world.wet.as_ptr() as usize];
        let were = titles.map(words);

        let mut state = knows(&[&world, &second]);
        let blend = Blend { next: 18, interp: 0.25, ..SNOW };
        let mut had = None;
        for _ in 0..3 {
            state.update(Some(types), Some(blend), &world.fx);
            assert!(world.snows(&types, 17) && second.snows(&types, 18));
            assert_eq!(world.intensity(), 0.75);
            // When they come back they have the same as before.
            let now = [17, 18].map(|i| types.preset(i).unwrap());
            assert_eq!(*had.get_or_insert(now), now);
            state.update(Some(types), Some(DRY), &world.fx);
            assert_eq!([17, 18].map(|i| types.preset(i).unwrap()), own);
            assert_eq!(world.intensity(), -1.0);
        }
        assert!(titles.map(words) == were);
        assert_eq!(state.made.len(), 2);

        // The weathers loaded anew, in the same place, look otherwise: so does the snow. What was in
        // before is as it was, for a thread that still reads it.
        let (before, was) = (had.unwrap()[0], words(had.unwrap()[0]));
        state.update(Some(types), Some(SNOW), &world.fx);
        world.dry[0x154 / 4].store(0xBEEF, Ordering::Relaxed);
        world.fill();
        state.update(Some(types), Some(SNOW), &world.fx);
        assert!(world.snows(&types, 17) && types.preset(17) != Some(before) && words(before) == was);
        state.update(Some(types), None, &world.fx);
        assert_eq!(types.preset(17), Some(own[0]));
    }

    /// With VODKA's fix on as well, which is as ours for rain: it runs after ours, finds a weather that rains, and
    /// the look stays ours. Only what it had before ours was switched on is as it has it, until the weather changes.
    #[test]
    fn vodkas_fix_beside_ours_leaves_the_look() {
        let world = World::new().grey();
        let types = world.fill();
        let (mut ours, mut theirs) = (knows(&[&world]), knows(&[&world]));
        let mut tick = |on: bool, blend: Blend| {
            ours.update(Some(types), on.then_some(blend), &world.fx);
            theirs.update(Some(types), Some(Blend { snow: [false; 3], ..blend }), &world.fx);
        };
        for _ in 0..3 {
            for _ in 0..3 {
                tick(true, SNOW);
                assert!(world.snows(&types, 17) && world.intensity() == 0.75);
            }
            for on in [false, false, true] {
                tick(on, SNOW);
                assert!(world.rains(&types, 17) && world.intensity() == 0.75);
            }
            tick(true, DRY);
            assert_eq!((types.preset(17), world.intensity()), (Some(world.dry.as_ptr() as usize), -1.0));
        }
    }

    /// Snow in a storm that had hardly any wind has that of the one that rains, all of it; one that had more
    /// keeps its own. The rest is its own in either.
    #[test]
    fn a_storm_has_its_wind() {
        let preset = |own: u32, wind: [f32; 2], rain: f32| {
            let mut p = Preset(std::array::from_fn(|w| own + w as u32));
            (p.0[0x08 / 4], p.0[0x0C / 4], p.0[PRESET_RAIN / 4]) = (wind[0].to_bits(), wind[1].to_bits(), rain.to_bits());
            p
        };
        let (rainy, mut made) = (preset(0x2000, [13.5, 16.0], 0.6), Vec::new());
        for (wind, blows) in [([1.6, 2.4], true), ([16.0, 20.0], false), ([13.5, 16.0], false)] {
            let own = preset(0x1000, wind, 0.0);
            let is = words(own.with_rain(&rainy, &mut made));
            for (w, is) in is.iter().enumerate() {
                let its = FROM_RAINY.iter().chain(PRESET_WIND.iter().filter(|_| blows)).any(|r| r.contains(&(w * 4)));
                assert_eq!(*is, if its { rainy.0[w] } else { own.0[w] }, "{:x} {wind:?}", w * 4);
            }
        }
        assert_eq!(made.len(), 3);
    }

    /// The weather types of build 1.0.2.1 as far as they count here, as a log of the title has them.
    struct Table {
        presets: Vec<Preset>,
        kinds: Vec<u32>,
        records: Vec<[AtomicUsize; TYPE_STRIDE / 8]>,
        fx: AtomicU32,
    }

    /// Presets: name, sun, rain, and the wind from and to. First those of the base types from drizzle to shower.
    const PRESETS: [(u32, f32, f32, [f32; 2]); 13] = [
        (0x995C_7F44, 0.1, 0.4, [0.5, 1.0]),
        (0x54A6_9840, 0.1, 0.6, [5.5, 8.0]),
        (0xB677_829F, 0.0, 0.0, [0.5, 2.0]),
        (0x7C1C_4A13, 0.0, 1.0, [13.5, 16.0]),
        (0x320D_0951, 0.0, 0.8, [26.0, 32.0]),
        (0xE726_79D5, 0.2, 0.2, [1.0, 2.3]),
        (0xA2DB_479F, 1.0, 0.0, [0.5, 2.0]),
        (0x6C98_F28E, 0.8, 0.0, [1.6, 2.4]),
        (0x591D_C3DA, 0.8, 0.0, [1.6, 2.4]),
        (0x40EF_5BD1, 0.3, 0.0, [1.0, 3.0]),
        (OVERCAST, 0.3, 0.0, [1.0, 3.0]),
        (HEAVY_CLOUDS, 0.0, 0.0, [8.0, 10.0]),
        (TROPICAL_STORM, 0.0, 0.0, [8.0, 10.0]),
    ];

    /// The wet types, one for each kind and preset: its kind, its preset, the base type whose rain it gets, and the
    /// sky it has as snow. The first is a base type, the only one of these that is dry.
    const WET_TYPES: [(usize, u32, u32, usize, u32); 19] = [
        (9, 0xB677_829F, 0xB677_829F, 8, OVERCAST),
        (36, 0x54A6_9840, HEAVY_CLOUDS, 8, HEAVY_CLOUDS),
        (73, 0x54A6_9840, 0x591D_C3DA, 8, HEAVY_CLOUDS),
        (35, 0x7D71_0BF6, HEAVY_CLOUDS, 10, HEAVY_CLOUDS),
        (74, 0x7D71_0BF6, 0x591D_C3DA, 10, HEAVY_CLOUDS),
        (37, 0xE726_79D5, 0x6C98_F28E, 12, OVERCAST),
        (39, 0xE726_79D5, 0x591D_C3DA, 12, OVERCAST),
        (76, 0xE726_79D5, 0xA2DB_479F, 12, OVERCAST),
        (78, 0xE726_79D5, HEAVY_CLOUDS, 12, HEAVY_CLOUDS),
        (79, 0xE726_79D5, 0x40EF_5BD1, 12, OVERCAST),
        (80, 0xE726_79D5, OVERCAST, 12, OVERCAST),
        (40, 0x995C_7F44, OVERCAST, 7, OVERCAST),
        (60, 0x995C_7F44, 0x6C98_F28E, 7, OVERCAST),
        (72, 0x995C_7F44, 0x40EF_5BD1, 7, OVERCAST),
        (41, 0xB677_829F, 0x591D_C3DA, 8, OVERCAST),
        (115, 0xB677_829F, OVERCAST, 8, OVERCAST),
        (42, 0x606D_FA69, 0x591D_C3DA, 10, HEAVY_CLOUDS),
        (43, 0x7C1C_4A13, HEAVY_CLOUDS, 10, HEAVY_CLOUDS),
        (44, 0x6515_D1FA, TROPICAL_STORM, 11, TROPICAL_STORM),
    ];

    impl Table {
        /// Without the types that have `gone`.
        fn new(gone: u32) -> Self {
            let presets: Vec<Preset> = PRESETS
                .iter()
                .enumerate()
                .map(|(n, &(name, sun, rain, wind))| {
                    // All else is another in each.
                    let mut p = Preset(std::array::from_fn(|w| (n as u32 + 1) << 16 | w as u32));
                    (p.0[0], p.0[1], p.0[PRESET_RAIN / 4]) = (name, sun.to_bits(), rain.to_bits());
                    (p.0[0x08 / 4], p.0[PRESET_WIND_TO / 4]) = (wind[0].to_bits(), wind[1].to_bits());
                    p
                })
                .collect();
            let kinds = WET_TYPES.iter().map(|t| t.1).chain([crate::sky::joaat("clear")]).collect();
            let new = Self { presets, kinds, records: (0..168).map(|_| std::array::from_fn(|_| AtomicUsize::new(0))).collect(), fx: AtomicU32::new((-1.0f32).to_bits()) };
            for i in 0..168 {
                let wet = WET_TYPES.iter().position(|t| t.0 == i && t.0 >= FIRST_CYCLE_TYPE);
                let preset = match (i, wet) {
                    (7..=12, _) => PRESETS[i - 7].0,
                    (_, Some(n)) => WET_TYPES[n].2,
                    // The dry ones with a grey sky: heavy clouds and overcast.
                    (29, _) => HEAVY_CLOUDS,
                    (31, _) => OVERCAST,
                    _ => 0xA2DB_479F,
                };
                let word = |at: usize, to: usize| new.records[i][at / 8].store(to, Ordering::Relaxed);
                word(TYPE_PRESET, new.titles(if preset == gone { 0xA2DB_479F } else { preset }));
                if i >= FIRST_CYCLE_TYPE {
                    word(TYPE_KIND, std::ptr::from_ref(&new.kinds[wet.unwrap_or(new.kinds.len() - 1)]) as usize);
                } else {
                    word(0, PRESETS.get(i.wrapping_sub(7)).map_or(1, |p| p.0) as usize);
                }
            }
            new
        }

        /// The title's own preset of that name.
        fn titles(&self, name: u32) -> usize {
            std::ptr::from_ref(self.presets.iter().find(|p| p.0[0] == name).unwrap()) as usize
        }

        fn types(&self) -> Types {
            Types::checked(self.records.as_ptr() as usize, self.records.len() as u32).unwrap()
        }

        fn intensity(&self) -> f32 {
            f32::from_bits(self.fx.load(Ordering::Relaxed))
        }
    }

    /// Every wet weather of the title, as rain and as snow: as rain it has the base type's sky, light and wind, as
    /// snow (and as drizzle) a grey one of the free roam's with the base type's rain, and the stronger wind. Nothing of
    /// the title's is changed, and all have their own again afterwards.
    #[test]
    fn no_wet_weather_falls_from_an_open_sky() {
        let table = Table::new(0);
        let (types, were) = (table.types(), table.presets.clone());
        let own: Vec<_> = (0..168).map(|i| types.preset(i)).collect();
        let of = |name: u32| PRESETS.iter().find(|p| p.0 == name).unwrap();
        let mut state = State::default();
        for round in 0..2 {
            for (i, _, had, base, sky) in WET_TYPES {
                let rainy = PRESETS[base - 7];
                let on = |snow: bool| Blend { prev: i as i32, snow: [snow; 3], ..DRY };
                state.update(Some(types), Some(on(false)), &table.fx);
                let as_rain = types.preset(i);
                assert_eq!((as_rain == types.preset(base), table.intensity()), (base != DRIZZLE, step(rainy.2)), "#{i} as rain");
                state.update(Some(types), Some(on(true)), &table.fx);
                assert_eq!(as_rain == types.preset(i), base == DRIZZLE, "#{i} as rain and as snow");
                let (is, look) = (words(types.preset(i).unwrap()), of(sky));
                let wind = if rainy.3[1] > look.3[1] { rainy } else { *look };
                assert_eq!((is[0], is[1], is[PRESET_RAIN / 4]), (sky, look.1.to_bits(), rainy.2.to_bits()), "#{i} as snow");
                assert_eq!([is[2], is[3]], wind.3.map(f32::to_bits), "#{i}'s wind");
                // All the rest is that sky's own.
                let its = |name: u32| words(table.titles(name));
                let of = |ranges: &[std::ops::Range<usize>], w: usize| ranges.iter().any(|r| r.contains(&(w * 4)));
                for w in 4..PRESET_SIZE / 4 {
                    let from = if of(&FROM_RAINY, w) { rainy.0 } else if of(&PRESET_WIND, w) { wind.0 } else { sky };
                    assert_eq!(is[w], its(from)[w], "#{i} at {:#x}", w * 4);
                }
                assert!((had == sky) == [OVERCAST, HEAVY_CLOUDS, TROPICAL_STORM].contains(&had), "#{i} keeps a grey sky");
                assert_eq!(table.intensity(), step(rainy.2));
                state.update(Some(types), Some(DRY), &table.fx);
                assert_eq!((types.preset(i), table.intensity()), (own[i], -1.0));
            }
            assert!((0..168).all(|i| types.preset(i) == own[i]) && table.presets == were);
            // Those that are alike share one, and the second time all are there: overcast with the rain of 7, 8 and 12,
            // heavy clouds with that of 8, 10 and 12, and the tropical storm.
            assert_eq!(state.made.len(), 7, "{round}");
        }
    }

    /// A drizzle has an overcast sky as rain and as snow, and the same one: with the other only the module changes. Under
    /// a shower or a rain it stays what it is, and so do they.
    #[test]
    fn a_drizzle_is_grey_whatever_falls() {
        let table = Table::new(0);
        let (types, mut state) = (table.types(), State::default());
        let (overcast, blue) = (words(table.titles(OVERCAST)), words(table.titles(0x995C_7F44)));
        for i in [40, 60, 72] {
            types.precip(i).unwrap().store(PRECIP_DRIZZLE, Ordering::Relaxed);
            let own = types.preset(i);
            let mut had = None;
            for snow in [false, true, false, false, true] {
                let on = Blend { prev: i as i32, snow: [snow; 3], ..DRY };
                state.update(Some(types), Some(on), &table.fx);
                let is = words(types.preset(i).unwrap());
                assert_eq!(*had.get_or_insert(types.preset(i)), types.preset(i), "#{i}: no other look with the other");
                for at in [0x0usize, 0x04, 0x08, 0x0C, 0x14C, 0x154, 0x158] {
                    assert_eq!(is[at / 4], overcast[at / 4], "#{i} at {at:#x}");
                }
                for at in [0x18usize, 0x134, 0x138, 0x13C, 0x140, 0x144, 0x148] {
                    assert_eq!(is[at / 4], blue[at / 4], "#{i} at {at:#x}");
                }
                assert_eq!(table.intensity(), step(0.4));
                assert_eq!(types.precip(i).unwrap().load(Ordering::Relaxed), if snow { PRECIP_DRIZZLE } else { PRECIP_RAIN });
            }
            for (next, base, hard) in [(37, 12, 0.2f32), (36, 8, 0.6), (35, 10, 1.0)] {
                let had = types.preset(i);
                let over = |interp: f32| Blend { prev: i as i32, next, interp, ..DRY };
                for interp in [0.0, 0.5, 1.0] {
                    state.update(Some(types), Some(over(interp)), &table.fx);
                    assert_eq!((types.preset(i), types.preset(next as usize)), (had, types.preset(base)));
                    assert_eq!(table.intensity(), step(0.4 * (1.0 - interp) + hard * interp));
                }
            }
            state.update(Some(types), Some(DRY), &table.fx);
            assert_eq!((types.preset(i), types.precip(i).unwrap().load(Ordering::Relaxed)), (own, PRECIP_DRIZZLE));
        }
        assert_eq!(state.made.len(), 1);
    }

    /// Two in one blend: one with a sky of its own and one with another's, and two with the same. One of ours that is
    /// in is never taken for the title's.
    #[test]
    fn two_snows_in_one_blend_have_their_own_rain_and_wind() {
        let table = Table::new(0);
        let types = table.types();
        let mut state = State::default();
        let mut look = |prev: usize, next: usize| {
            let blend = Blend { prev: prev as i32, next: next as i32, interp: 0.5, snow: [true; 3], ..DRY };
            state.update(Some(types), Some(blend), &table.fx);
            [prev, next].map(|i| {
                let p = words(types.preset(i).unwrap());
                (p[0], f32::from_bits(p[PRESET_RAIN / 4]), f32::from_bits(p[PRESET_WIND_TO / 4]))
            })
        };
        assert_eq!(look(36, 37), [(HEAVY_CLOUDS, 0.6, 10.0), (OVERCAST, 0.2, 3.0)]);
        assert_eq!(look(37, 41), [(OVERCAST, 0.2, 3.0), (OVERCAST, 0.6, 8.0)]);
        assert_eq!(look(42, 73), [(HEAVY_CLOUDS, 1.0, 16.0), (HEAVY_CLOUDS, 0.6, 10.0)]);
        assert_eq!(look(37, 39), [(OVERCAST, 0.2, 3.0); 2]);
        assert_eq!(types.preset(37), types.preset(39));
        // With the dry one of that name gone the first is a storm, and ours is in there: not that.
        types.slot(29).unwrap().store(table.titles(0xA2DB_479F), Ordering::Relaxed);
        assert_eq!(look(35, 35), [(HEAVY_CLOUDS, 1.0, 16.0); 2]);
        assert_eq!(look(35, 73), [(HEAVY_CLOUDS, 1.0, 16.0), (HEAVY_CLOUDS, 0.6, 10.0)]);
    }

    /// The title has no such sky: the rainy base type's whole preset, as for rain, until the weather has gone.
    #[test]
    fn snow_without_a_grey_sky_has_the_base_types() {
        let table = Table::new(OVERCAST);
        let types = table.types();
        let mut state = State::default();
        let on = |i: usize| Blend { prev: i as i32, snow: [true; 3], ..DRY };
        for _ in 0..3 {
            state.update(Some(types), Some(on(37)), &table.fx);
            assert_eq!((types.preset(37), table.intensity()), (types.preset(12), step(0.2)));
        }
        // The other one is there.
        state.update(Some(types), Some(on(42)), &table.fx);
        assert_eq!((words(types.preset(42).unwrap())[0], types.preset(37)), (HEAVY_CLOUDS, Some(table.titles(0x6C98_F28E))));
        assert_eq!(state.made.len(), 1);
    }

    /// The season or the menu makes snow of the rain that is falling, or rain of the snow: the look goes with it
    /// at once, and nobody ever sees the weather's own in between.
    #[test]
    fn a_look_goes_with_what_falls() {
        let world = World::new().grey();
        let (types, own) = (world.fill(), world.dry.as_ptr() as usize);
        let mut state = knows(&[&world]);
        state.update(Some(types), Some(WET), &world.fx);
        let done = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|s| {
            let seen = s.spawn(|| {
                let (mut own_seen, mut looks) = (0, std::collections::BTreeSet::new());
                while !done.load(Ordering::Acquire) {
                    let is = types.preset(17).unwrap();
                    own_seen += usize::from(is == own);
                    looks.insert(is);
                }
                (own_seen, looks.len())
            });
            for n in 0..20_000 {
                state.update(Some(types), Some(if n % 2 == 0 { SNOW } else { WET }), &world.fx);
                assert!(if n % 2 == 0 { world.snows(&types, 17) } else { world.rains(&types, 17) });
                assert_eq!(world.intensity(), 0.75);
            }
            done.store(true, Ordering::Release);
            let (own_seen, looks) = seen.join().unwrap();
            assert!(own_seen == 0 && looks <= 2, "{own_seen} {looks}");
        });
        assert_eq!(state.made.len(), 1);
        state.update(Some(types), Some(DRY), &world.fx);
        assert_eq!(types.preset(17), Some(own));
    }

    /// w_mod_precip_0, as a dry weather has it, but the free roam's thunder too; and what its drizzle has.
    const PRECIP_NONE: u32 = 0x03AB_85B6;
    const PRECIP_DRIZZLE: u32 = 0x2C20_7B4E;

    /// The free roam's thunder has the module of dry weather for how much of the sky rains, its drizzle one of its own.
    /// Where it falls as rain they get that of the rain, and have their own back in all the ways they have their preset
    /// back. One that wets all of the ground by itself is left alone.
    #[test]
    fn every_rain_wets_the_ground() {
        assert_eq!([PRECIP_NONE, PRECIP_RAIN], ["w_mod_precip_0", "w_mod_precip_100_rain"].map(crate::sky::joaat));
        for (dry, rain) in [
            ([PRECIP_NONE, PRECIP_HEAVY], [PRECIP_RAIN, PRECIP_HEAVY]),
            ([PRECIP_DRIZZLE, PRECIP_NONE], [PRECIP_RAIN; 2]),
            ([PRECIP_NONE, PRECIP_RAIN], [PRECIP_RAIN; 2]),
        ] {
            wets(dry, rain);
        }
    }
    fn wets(dry: [u32; 2], rain: [u32; 2]) {
        let world = World::new().grey();
        let types = world.fill();
        let load = |modules: [u32; 2]| {
            world.fill();
            [17, 18].into_iter().zip(modules).for_each(|(i, m)| types.precip(i).unwrap().store(m, Ordering::Relaxed));
        };
        let mut state = knows(&[&world]);
        let both = Blend { next: 18, interp: 0.5, ..WET };
        let mut go = |blend: Option<Blend>, shown: Blend| {
            state.shown = shown;
            state.update(Some(types), blend, &world.fx);
            [17, 18].map(|i| types.precip(i).unwrap().load(Ordering::Relaxed))
        };
        load(dry);
        for _ in 0..2 {
            // Over, or switched off.
            assert_eq!((go(Some(both), both), go(Some(both), both), go(Some(DRY), DRY)), (rain, rain, dry));
            assert_eq!((go(Some(both), both), go(None, Blend::NOTHING)), (rain, dry));
            // A mission has the weather: it goes with the sky, once that has left the screen.
            assert_eq!((go(Some(both), both), go(None, both), go(Some(both), both), go(None, both), go(None, DRY)), (rain, rain, rain, rain, dry));
            // Snow, and rain again.
            let snow = Blend { snow: [true; 3], ..both };
            assert_eq!((go(Some(snow), both), go(Some(both), both), go(Some(snow), both), go(Some(DRY), DRY)), (dry, rain, dry, dry));
            // Loaded anew while it is in.
            assert_eq!(go(Some(both), both), rain);
            load([PRECIP_NONE; 2]);
            assert_eq!((go(Some(both), both), go(Some(DRY), DRY)), ([PRECIP_RAIN; 2], [PRECIP_NONE; 2]));
            // One that has it by itself keeps it, and one that somebody else puts in stays.
            load(rain);
            assert_eq!((go(Some(both), both), go(Some(DRY), DRY)), (rain, rain));
            load(dry);
            assert_eq!(go(Some(both), both), rain);
            types.precip(17).unwrap().store(PRECIP_HEAVY, Ordering::Relaxed);
            assert_eq!(go(Some(DRY), DRY), [PRECIP_HEAVY, dry[1]]);
            load(dry);
        }
        // No grey sky for snow: it has the base type's preset, as rain has, but the ground is not to get wet.
        world.dry[0].store(0x1000, Ordering::Relaxed);
        let snow = Blend { snow: [true; 3], ..both };
        assert_eq!((go(Some(both), both), go(Some(snow), both)), (rain, dry));
        assert!(world.rains(&types, 17) && go(Some(both), both) == rain && go(Some(DRY), DRY) == dry);
    }

    /// The title gives the second weather another preset while both are put in: neither is ours then, and the first
    /// has all of its own back.
    #[test]
    fn a_failed_second_weather_gives_the_first_back() {
        let world = World::new().grey();
        let (types, own) = (world.fill(), world.dry.as_ptr() as usize);
        let other = World::new();
        types.precip(17).unwrap().store(PRECIP_NONE, Ordering::Relaxed);
        let mut state = knows(&[&world, &other]);
        let done = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|s| {
            s.spawn(|| {
                while !done.load(Ordering::Acquire) {
                    for to in [other.dry.as_ptr() as usize, own] {
                        types.slot(18).unwrap().store(to, Ordering::Relaxed);
                    }
                }
            });
            let (mut failed, mut n) = (0, 0);
            while failed < 100 && n < 5_000_000 {
                n += 1;
                state.update(Some(types), Some(Blend { next: 18, interp: 0.5, ..WET }), &world.fx);
                let is = (types.preset(17), types.precip(17).unwrap().load(Ordering::Relaxed));
                if state.patches == [None; 3] {
                    failed += 1;
                    assert_eq!((is, world.intensity()), ((Some(own), PRECIP_NONE), -1.0));
                } else {
                    assert_eq!(is, (types.preset(8), PRECIP_RAIN));
                }
                state.update(Some(types), Some(DRY), &world.fx);
                assert_eq!((types.preset(17), types.precip(17).unwrap().load(Ordering::Relaxed)), (Some(own), PRECIP_NONE));
            }
            done.store(true, Ordering::Release);
            assert_eq!(failed, 100, "of {n}");
        });
    }

    /// A mission takes the weather: the sky that is on screen stays until its weather has gone, only the drops are the
    /// title's again. What comes on meanwhile is as the title has it.
    #[test]
    fn a_look_stays_until_its_weather_has_gone() {
        for (on, snow) in [(WET, false), (SNOW, true)] {
            let world = World::new().grey();
            let (types, own) = (world.fill(), Some(world.dry.as_ptr() as usize));
            let mut state = knows(&[&world]);
            let looks = |i: usize| if snow { world.snows(&types, i) } else { world.rains(&types, i) };
            let mut go = |blend: Blend, free: bool| {
                state.shown = blend;
                state.update(Some(types), free.then_some(blend), &world.fx);
                (world.intensity(), looks(17), looks(18))
            };
            for _ in 0..3 {
                assert_eq!(go(on, true), (0.75, true, false));
                assert_eq!(go(on, false), (-1.0, true, false));
                // The weather goes on to another wet one: that is the title's.
                assert_eq!(go(Blend { next: 18, interp: 0.5, ..on }, false), (-1.0, true, false));
                assert_eq!(go(Blend { prev: 18, ..on }, false), (-1.0, false, false));
                assert_eq!(([17, 18].map(|i| types.preset(i))), [own; 2]);
                // It has gone, and is no longer ours if it comes back.
                assert_eq!(go(on, false), (-1.0, false, false));
                assert_eq!(go(Blend { next: 18, interp: 0.5, ..on }, true), (0.75, true, true));
                assert_eq!(go(Blend { next: 18, interp: 0.5, ..on }, false), (-1.0, true, true));
                assert_eq!(go(DRY, false), (-1.0, false, false));
            }
            // What falls may change while a mission has it: the sky does not.
            go(on, true);
            assert_eq!(go(Blend { snow: [!snow; 3], ..on }, false), (-1.0, true, false));
            // The title's weathers loaded anew meanwhile: they are its own.
            world.fill();
            assert_eq!(go(on, false), (-1.0, false, false));
            assert_eq!(([17, 18].map(|i| types.preset(i))), [own; 2]);
        }
    }

    /// The title fades to a wet weather over the two that are on, or holds one so: it has its look as soon as it
    /// comes in, and keeps it as it is handed on. How hard it rains goes by all three: less and less under a dry one.
    #[test]
    fn the_overtime_weather_has_its_look_as_well() {
        for (snow, over) in [(false, DRY), (true, Blend { snow: [true; 3], ..DRY })] {
            let world = World::new().grey();
            let (types, own) = (world.fill(), Some(world.dry.as_ptr() as usize));
            let mut state = knows(&[&world]);
            let looks = |i: usize| if snow { world.snows(&types, i) } else { world.rains(&types, i) };
            let mut go = |blend: Blend| {
                state.update(Some(types), Some(blend), &world.fx);
                (world.intensity(), looks(17), looks(18))
            };
            assert_eq!(go(Blend { over: 17, ..over }), (-1.0, true, false));
            assert_eq!(go(Blend { prev: 17, ..over }), (0.75, true, false));
            assert_eq!(go(Blend { prev: 17, over: 18, ..over }), (0.75, true, true));
            assert_eq!(go(Blend { prev: 17, over: 17, ..over }), (0.75, true, false));
            // As the preview is held: for some ticks the plan's weathers are under it.
            assert_eq!(go(Blend { next: 18, over: 17, ..over }), (-1.0, true, true));
            assert_eq!(go(Blend { over: 0, ..over }), (-1.0, false, false));
            assert_eq!([17, 18].map(|i| types.preset(i)), [own; 2]);
            // As it comes in the rain under it goes, and its own begins. Snow of its own only comes once it is one of the two.
            assert_eq!(go(Blend { prev: 17, over: 0, laid: 0.5, ..over }), (0.375, true, false));
            assert_eq!(go(Blend { prev: 17, over: 18, laid: 0.5, ..over }), (0.75, true, true));
            assert_eq!(go(Blend { prev: 17, over: 0, laid: 1.0, ..over }).0, -1.0);
            assert_eq!(go(Blend { over: 17, laid: 0.5, ..over }), (if snow { -1.0 } else { 0.375 }, true, false));
            // Nobody knows how far it is.
            assert_eq!(go(Blend { prev: 17, over: 0, laid: f32::NAN, ..over }).0, 0.75);
            // One that rains by itself is left as it is.
            assert_eq!(go(Blend { over: 8, ..over }), (-1.0, false, false));
        }
    }

    /// Ours and VODKA's, one after the other every tick, whichever is on: the
    /// same rain as from one alone, and nothing left behind.
    #[test]
    fn two_rain_fixes_do_not_mind_each_other() {
        let (both, alone) = (World::new(), World::new());
        let (a, b) = (both.fill(), alone.fill());
        let (mut ours, mut theirs, mut one) = (knows(&[&both]), knows(&[&both]), knows(&[&alone]));
        let mut x = 0x9E37_79B9_7F4A_7C15u64;
        let mut dice = |n: u64| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 20) % n
        };
        // What falls is now rain, now snow for ours; theirs does not know of that.
        let (mut falls, mut n) = ([false; 3], 0u32);
        let see = |w: &World, t: &Types, zero: usize| {
            let raining = |i: usize| t.preset(i).unwrap() != zero;
            (w.intensity(), raining(17), raining(18))
        };
        let (dry_a, dry_b) = (both.dry.as_ptr() as usize, alone.dry.as_ptr() as usize);
        let mut rained = 0;
        for _ in 0..20_000 {
            let pick = |n| [17, 18, 0, -1][n as usize];
            n += 1;
            if n.is_multiple_of(7) {
                falls = [dice(2) == 0, dice(2) == 0, false];
            }
            let blend = Blend { prev: pick(dice(3)), next: pick(dice(4)), interp: dice(101) as f32 / 100.0, snow: falls, ..Blend::NOTHING };
            let (on, their_on) = (dice(4) != 0, dice(2) != 0);
            let mission = dice(8) == 0;
            let go = |on: bool| (on && !mission).then_some(blend);
            // The first may hand over to the second only on the next tick.
            for _ in 0..2 {
                ours.update(Some(a), go(on), &both.fx);
                theirs.update(Some(a), go(their_on).map(|b| Blend { snow: [false; 3], ..b }), &both.fx);
                one.update(Some(b), go(on || their_on), &alone.fx);
            }
            let got = see(&both, &a, dry_a);
            assert_eq!(got, see(&alone, &b, dry_b), "{blend:?} ours {on} theirs {their_on} mission {mission}");
            rained += u32::from(got.0 > 0.0);
        }
        assert!(rained > 5_000, "{rained}");
        for state in [&mut ours, &mut theirs] {
            state.update(Some(a), None, &both.fx);
        }
        assert_eq!(see(&both, &a, dry_a), (-1.0, false, false));
    }

    /// The launcher's rain fix has stopped in the middle of a rain: that is ours, to change and to end, with ours
    /// switched off as well. Not in a mission, and what the launcher's never puts on is left alone for good.
    #[test]
    fn a_rain_the_launchers_fix_left_on_is_ours() {
        let (world, mission) = (World::new(), std::sync::atomic::AtomicU8::new(0));
        let base = world.fx.as_ptr() as usize - RAIN_FX_OVERRIDE;
        let globals = WeatherGlobals { on_mission_flag: mission.as_ptr() as usize - base, ..crate::hooks::WEATHER.globals };
        let site = Site { base, globals };
        for left in [0.6, 1.0, -1.0, 0.0, 1.5, f32::INFINITY, f32::NAN] {
            for blend in [Some(WET), Some(DRY), None] {
                let types = world.fill();
                let (mut state, follows) = (knows(&[&world]), AtomicBool::new(true));
                world.fx.store(left.to_bits(), Ordering::Relaxed);
                let mut tick = |on_mission: u8, blend| {
                    mission.store(on_mission, Ordering::Relaxed);
                    // SAFETY: the two it reads are these.
                    unsafe { state.take_over(&site, &follows) };
                    state.update(Some(types), blend, &world.fx);
                    world.intensity()
                };
                assert_eq!(tick(1, None).to_bits(), left.to_bits());
                let ours = if blend == Some(WET) { 0.75f32 } else { -1.0 };
                let is = if left == -1.0 || left > 0.0 && left <= 1.0 { ours } else { left };
                assert_eq!(tick(0, blend).to_bits(), is.to_bits(), "{left} {blend:?}");
            }
        }
    }

    #[test]
    fn exact_build_and_checked_addresses_only() {
        let w = crate::hooks::WEATHER;
        assert!(!valid_image(usize::MAX - 1, usize::MAX, &w));
        assert!(!valid_image(0x10000, 32, &w));
        for addr in [0, 1, 0x10000 - 8, usize::MAX - 7, usize::MAX] {
            assert!(Types::checked(addr, 19).is_none());
        }
        let world = World::new();
        let types = world.init();
        assert!(Types::checked(types.table, MAX_TYPES + 1).is_none());
        assert!(Types::checked(types.table, 17).is_none());
        assert!(Types::checked(types.table + 1, 19).is_none());
        assert!(types.record(usize::MAX).is_none());
        assert!(types.record(19).is_none());
        assert!(preset_rain(usize::MAX - 3).is_none());
    }

    #[test]
    fn wet_blend_releases_both_presets_and_fx_on_dry_or_disable() {
        let world = World::new();
        let types = world.init();
        let mut state = State::default();
        for stop in [Some(DRY), None] {
            state.update(
                Some(types),
                Some(Blend {
                    next: 0,
                    interp: 0.5,
                    ..WET
                }),
                &world.fx,
            );
            assert_eq!(world.intensity(), 0.375);
            assert!(world.rains(&types, 17));
            assert_eq!(types.preset(18), Some(world.dry.as_ptr() as usize));
            state.update(Some(types), Some(Blend { next: 18, ..WET }), &world.fx);
            assert!(world.rains(&types, 18));
            assert_eq!(world.intensity(), 0.75);
            state.update(Some(types), stop, &world.fx);
            for index in [17, 18] {
                assert_eq!(types.preset(index), Some(world.dry.as_ptr() as usize));
            }
            assert_eq!(world.intensity(), -1.0);
        }
    }

    #[test]
    fn load_rechecks_rebuilt_records_and_never_restores_into_another_table() {
        let a = World::new();
        let b = World::new();
        let mut state = State::default();
        let first = a.init();
        state.update(Some(first), Some(WET), &a.fx);
        a.init();
        state.update(Some(first), Some(WET), &a.fx);
        assert!(a.rains(&first, 17));
        let second = b.init();
        state.update(Some(second), Some(WET), &a.fx);
        assert!(b.rains(&second, 17));
        state.update(Some(second), None, &a.fx);
        assert_eq!(second.preset(17), Some(b.dry.as_ptr() as usize));
        assert!(a.rains(&first, 17));
        assert_eq!(a.intensity(), -1.0);
        state.update(Some(second), Some(WET), &a.fx);
        state.update(None, None, &a.fx);
        assert_eq!(a.intensity(), -1.0);
    }

    #[test]
    fn shrunk_count_at_same_table_preserves_patch_until_recovery() {
        let world = World::new();
        let full = world.init();
        let mut state = State::default();
        // Patch index 18 at count = 19.
        state.update(Some(full), Some(Blend { prev: 18, ..DRY }), &world.fx);
        assert!(world.rains(&full, 18));
        assert_eq!(world.intensity(), 0.75);
        // Transiently shrunk count = 18 at the same table address hides index 18.
        let shrunk = Types::checked(full.table, 18).unwrap();
        state.update(Some(shrunk), None, &world.fx);
        assert_eq!(world.intensity(), -1.0);
        // Count recovers to 19 while disabled/in-mission: index 18 restores cleanly.
        state.update(Some(full), None, &world.fx);
        assert_eq!(full.preset(18), Some(world.dry.as_ptr() as usize));
        assert_eq!(world.intensity(), -1.0);
    }

    #[test]
    fn transient_unavailable_table_preserves_patches_until_restore() {
        let world = World::new();
        let types = world.init();
        let mut state = State::default();
        // valid -> unavailable (None) -> same table -> off
        state.update(Some(types), Some(WET), &world.fx);
        assert!(world.rains(&types, 17));
        assert_eq!(world.intensity(), 0.75);
        state.update(None, Some(WET), &world.fx);
        assert_eq!(world.intensity(), -1.0);
        // Same table returns while Rain Fix is now disabled: original preset restores.
        state.update(Some(types), None, &world.fx);
        assert_eq!(types.preset(17), Some(world.dry.as_ptr() as usize));
        assert_eq!(world.intensity(), -1.0);
    }

    #[test]
    fn new_game_owned_values_survive_release_and_wet_updates() {
        let world = World::new();
        let types = world.init();
        let mut state = State::default();
        // Pre-existing external or non-finite FX overrides are never stomped during wet weather.
        for special in [0.25f32, f32::INFINITY, f32::NAN] {
            let bits = special.to_bits();
            world.fx.store(bits, Ordering::Relaxed);
            state.update(Some(types), Some(WET), &world.fx);
            assert_eq!(world.fx.load(Ordering::Relaxed), bits);
            state.update(Some(types), None, &world.fx);
            assert_eq!(world.fx.load(Ordering::Relaxed), bits);
        }

        // Once the game clears its override back to -1.0, Rain Fix drives it,
        // then yields immediately if the game writes a new non-negative value mid-rain.
        world.fx.store((-1.0f32).to_bits(), Ordering::Relaxed);
        state.update(Some(types), Some(WET), &world.fx);
        assert_eq!(world.intensity(), 0.75);
        types.slot(17).unwrap().store(0, Ordering::Relaxed);
        world.fx.store(0.1f32.to_bits(), Ordering::Relaxed);
        state.update(Some(types), Some(WET), &world.fx);
        // It has no look of its own now: the other one's as a whole.
        assert_eq!(types.preset(17), types.preset(8));
        assert_eq!(world.intensity(), 0.1);
        state.update(Some(types), None, &world.fx);
        assert_eq!(types.preset(17), Some(0));
        assert_eq!(world.intensity(), 0.1);
        // Once the game resets FX back to -1.0, Rain Fix resumes cleanly.
        world.fx.store((-1.0f32).to_bits(), Ordering::Relaxed);
        state.update(Some(types), Some(WET), &world.fx);
        assert_eq!(world.intensity(), 0.75);
        state.update(Some(types), None, &world.fx);
        assert_eq!(world.intensity(), -1.0);
        assert_eq!(types.preset(17), Some(0));
    }

    #[test]
    fn invalid_or_partial_weather_never_leaves_a_partial_patch() {
        let world = World::new();
        let types = world.init();
        let mut state = State::default();
        let bad = usize::MAX - 3;
        for index in [12, 18] {
            types.slot(index).unwrap().store(bad, Ordering::Relaxed);
            state.update(Some(types), Some(Blend { next: 18, ..WET }), &world.fx);
            assert_eq!(types.preset(17), Some(world.dry.as_ptr() as usize));
            assert_eq!(world.intensity(), -1.0);
            world.init();
        }
        state.update(Some(types), Some(WET), &world.fx);
        state.update(Some(types), Some(Blend { next: 19, ..WET }), &world.fx);
        assert_eq!(world.intensity(), -1.0);
        assert_eq!(types.preset(17), Some(world.dry.as_ptr() as usize));
        world.wet[6].store(f32::NAN.to_bits(), Ordering::Relaxed);
        state.update(Some(types), Some(WET), &world.fx);
        assert_eq!(world.intensity(), -1.0);
    }

    #[test]
    fn working_rain_is_left_in_place_and_particle_intensity_is_capped() {
        let world = World::new();
        let types = world.init();
        world.wet[6].store(1.5f32.to_bits(), Ordering::Relaxed);
        let mut state = State::default();
        state.update(Some(types), Some(Blend { prev: 8, ..WET }), &world.fx);
        assert_eq!(state.patches, [None; 3]);
        assert_eq!(world.intensity(), 1.0);
        state.update(Some(types), Some(DRY), &world.fx);
        assert_eq!(world.intensity(), -1.0);
    }

    #[test]
    fn mission_and_cutscene_own_weather_while_forced_freeroam_stays_active() {
        use std::sync::atomic::AtomicU8;
        let mission = AtomicU8::new(0);
        let frozen = AtomicU8::new(1);
        let release_pending = AtomicU8::new(1);
        let manager = [AtomicU32::new(0), AtomicU32::new(0)];
        let mgr = AtomicUsize::new(manager.as_ptr() as usize);
        let force = AtomicU32::new(17);
        let over = AtomicU32::new(17);
        let override_type = AtomicU32::new(u32::MAX);
        let script_prev = AtomicU32::new(17);
        let script_next = AtomicU32::new(17);
        let globals = WeatherGlobals {
            on_mission_flag: mission.as_ptr() as usize,
            freeze_weather: frozen.as_ptr() as usize,
            release_pending: release_pending.as_ptr() as usize,
            atmos_preset_mgr_ptr: mgr.as_ptr() as usize,
            force_type_idx: force.as_ptr() as usize,
            over_type_idx: over.as_ptr() as usize,
            override_type_idx: override_type.as_ptr() as usize,
            script_trans_prev: script_prev.as_ptr() as usize,
            script_trans_next: script_next.as_ptr() as usize,
            ..crate::hooks::WEATHER.globals
        };
        let site = Site {
            base: 0,
            globals,
        };
        // Trainer/player forced weather + freeze in free roam must NOT disable Rain Fix.
        assert!(!site.mission_or_cutscene());

        // Mission flag and cutscene atmosphere manager DO yield ownership.
        mission.store(1, Ordering::Relaxed);
        assert!(site.mission_or_cutscene());
        mission.store(0, Ordering::Relaxed);
        assert!(!site.mission_or_cutscene());

        // ... but a mission only once it puts its own weather on.
        for clear in [&force, &over, &override_type, &script_prev, &script_next] {
            clear.store(u32::MAX, Ordering::Relaxed);
        }
        frozen.store(0, Ordering::Relaxed);
        mission.store(1, Ordering::Relaxed);
        assert!(!site.mission_or_cutscene());
        for set in [&force, &over, &override_type] {
            set.store(5, Ordering::Relaxed);
            assert!(site.mission_or_cutscene());
            set.store(u32::MAX, Ordering::Relaxed);
            assert!(!site.mission_or_cutscene());
        }
        // A scripted change needs both ends.
        script_prev.store(5, Ordering::Relaxed);
        assert!(!site.mission_or_cutscene());
        script_next.store(6, Ordering::Relaxed);
        assert!(site.mission_or_cutscene());
        script_prev.store(u32::MAX, Ordering::Relaxed);
        assert!(!site.mission_or_cutscene());
        script_next.store(u32::MAX, Ordering::Relaxed);
        frozen.store(1, Ordering::Relaxed);
        assert!(site.mission_or_cutscene());
        frozen.store(0, Ordering::Relaxed);
        mission.store(0, Ordering::Relaxed);
        assert!(!site.mission_or_cutscene());

        manager[1].store(1, Ordering::Relaxed);
        assert!(site.mission_or_cutscene());
        manager[1].store(0, Ordering::Relaxed);
        assert!(!site.mission_or_cutscene());

        mgr.store(usize::MAX - 3, Ordering::Relaxed);
        assert!(site.mission_or_cutscene());
    }

    #[test]
    fn shrink_and_blend_change_with_two_owned_patches_restores_in_bounds_slot() {
        let world = World::new();
        let types = world.init();
        let mut state = State::default();
        let orig_17 = types.preset(17);
        let orig_18 = types.preset(18);
        assert_ne!(orig_17, types.preset(8));
        assert_ne!(orig_18, types.preset(8));

        // Acquire two owned patches simultaneously: index 17 and index 18.
        state.update(
            Some(types),
            Some(Blend { next: 18, interp: 0.5, ..WET }),
            &world.fx,
        );
        assert!(world.rains(&types, 17));
        assert!(world.rains(&types, 18));

        // Same tick: table shrinks to hide index 18 while blend changes to keep
        // only index 17 wanted. Index 17 must be restored before bailing out,
        // and index 18 must remain tracked until the count recovers.
        let shrunk = Types { count: 18, ..types };
        state.update(
            Some(shrunk),
            Some(WET),
            &world.fx,
        );
        assert_eq!(types.preset(17), orig_17);
        assert!(world.rains(&types, 18));
        assert_eq!(world.intensity(), -1.0);

        // Once count recovers and weather clears, index 18 is restored too.
        state.update(
            Some(types),
            Some(DRY),
            &world.fx,
        );
        assert_eq!(types.preset(17), orig_17);
        assert_eq!(types.preset(18), orig_18);
    }

    #[test]
    fn all_region_probes_use_the_counted_call_site() {
        let calls = include_str!("rain.rs")
            .lines()
            .filter(|line| !line.trim_start().starts_with("fn VirtualQuery"))
            .map(|line| line.matches(concat!("VirtualQuery", "(")).count())
            .sum::<usize>();
        assert_eq!(calls, 1);
    }

    #[test]
    fn weather_ticks_probe_only_on_warmup_and_root_changes() {
        let world = World::new();
        let replacement = World::new();
        let table = world.init().table;
        let other_table = replacement.init().table;
        let managers = [const { [const { AtomicU32::new(0) }; 2] }; 2];
        let mgr = managers[0].as_ptr() as usize;
        let other_mgr = managers[1].as_ptr() as usize;
        let mut state = State::default();

        // Back just the span between the first and last fixed RVAs. Keep the
        // installed SITE and process-wide settings untouched during tests.
        let mut image = vec![0u64; (INTERP - RAIN_FX_OVERRIDE) / 8 + 1];
        let site = Site {
            base: image.as_mut_ptr() as usize - RAIN_FX_OVERRIDE,
            globals: WeatherGlobals {
                on_mission_flag: RAIN_FX_OVERRIDE + 4,
                atmos_preset_mgr_ptr: RAIN_FX_OVERRIDE + 8,
                force_type_idx: RAIN_FX_OVERRIDE + 16,
                override_type_idx: RAIN_FX_OVERRIDE + 20,
                over_type_idx: RAIN_FX_OVERRIDE + 24,
                freeze_weather: RAIN_FX_OVERRIDE + 28,
                script_trans_prev: RAIN_FX_OVERRIDE + 32,
                script_trans_next: RAIN_FX_OVERRIDE + 36,
                over_dur_ms: RAIN_FX_OVERRIDE + 40,
                over_rem_ms: RAIN_FX_OVERRIDE + 44,
                ..crate::hooks::WEATHER.globals
            },
        };
        // SAFETY: aligned, disjoint fields in image. Both tables and managers
        // remain live on this thread through the last tick.
        let field = |rva| unsafe { AtomicU32::from_ptr((site.base + rva) as *mut u32) };
        field(WEATHER_TYPE_COUNT).store(19, Ordering::Relaxed);
        field(site.globals.force_type_idx).store(u32::MAX, Ordering::Relaxed);
        field(site.globals.override_type_idx).store(u32::MAX, Ordering::Relaxed);
        field(site.globals.over_type_idx).store(u32::MAX, Ordering::Relaxed);
        field(site.globals.script_trans_prev).store(u32::MAX, Ordering::Relaxed);
        field(site.globals.script_trans_next).store(u32::MAX, Ordering::Relaxed);
        field(RAIN_FX_OVERRIDE).store((-1.0f32).to_bits(), Ordering::Relaxed);
        let mut run = |table: usize, manager: usize, prev: u32, next: u32, interp: f32, expected: f32| {
            field(PREV_TYPE_IDX).store(prev, Ordering::Relaxed);
            field(NEXT_TYPE_IDX).store(next, Ordering::Relaxed);
            field(INTERP).store(interp.to_bits(), Ordering::Relaxed);
            REGION_PROBES.set(0);
            unsafe {
                ((site.base + WEATHER_TYPES_PTR) as *mut usize).write(table);
                ((site.base + site.globals.atmos_preset_mgr_ptr) as *mut usize).write(manager);
                tick_at(&site, &mut state, true, |_| false);
            }
            assert_eq!(field(RAIN_FX_OVERRIDE).load(Ordering::Relaxed), expected.to_bits());
            REGION_PROBES.get()
        };
        assert!(run(table, mgr, 17, 18, 0.5, 0.75) > 0);
        for _ in 0..32 {
            assert_eq!(run(table, mgr, 17, 18, 0.25, 0.75), 0);
            assert_eq!(run(table, mgr, 18, 0, 0.5, 0.375), 0);
            assert_eq!(run(table, mgr, 0, u32::MAX, 0.0, -1.0), 0);
            assert_eq!(run(table, mgr, 0, 17, 0.75, 0.5625), 0);
        }
        // Changing either root independently must invalidate even when the
        // new address lies inside an already cached region.
        for (table, manager) in [(other_table, mgr), (other_table, other_mgr), (other_table, 0), (other_table, mgr)] {
            assert!(run(table, manager, 17, 18, 0.5, 0.75) > 0);
            assert_eq!(run(table, manager, 17, 18, 0.5, 0.75), 0);
        }
        assert!(run(0, mgr, 17, 18, 0.5, -1.0) > 0);
        assert_eq!(run(0, 0, 17, 18, 0.5, -1.0), 0);
        assert!(run(other_table, mgr, 17, 18, 0.5, 0.75) > 0);
        assert_eq!(run(other_table, mgr, 17, 18, 0.5, 0.75), 0);

        // Keep both roots warm while ownership changes and patches are restored.
        let tick = |state: &mut State, enabled| {
            REGION_PROBES.set(0);
            // SAFETY: same live image, table and manager as above.
            unsafe { tick_at(&site, state, enabled, |_| false) };
            assert_eq!(REGION_PROBES.get(), 0);
        };
        // Each is asked for whether it falls as snow.
        // SAFETY: as above.
        unsafe { tick_at(&site, &mut state, true, |ty| ty == 18) };
        assert!(state.patches.iter().flatten().map(|p| (p.index, p.snow)).eq([(17, false), (18, true)]));
        // What is on screen counts, not what is forced (the preview goes on to another weather), and the overtime
        // weather is on screen.
        let [prev, next, force, over] = [PREV_TYPE_IDX, NEXT_TYPE_IDX, site.globals.force_type_idx, site.globals.over_type_idx].map(field);
        let looks = |state: &State| state.patches.iter().flatten().map(|p| p.index).collect::<Vec<_>>();
        let types = Types { table: other_table, count: 19 };
        force.store(0, Ordering::Relaxed);
        tick(&mut state, true);
        assert!(replacement.rains(&types, 17) && replacement.rains(&types, 18) && state.fx.is_some());
        prev.store(0, Ordering::Relaxed);
        next.store(0, Ordering::Relaxed);
        force.store(17, Ordering::Relaxed);
        over.store(18, Ordering::Relaxed);
        tick(&mut state, true);
        assert_eq!((looks(&state), state.fx, replacement.rains(&types, 18)), (vec![18], None, true));
        // A quarter of it is still to come.
        for (ms, is) in [(site.globals.over_dur_ms, 4000.0f32), (site.globals.over_rem_ms, 1000.0)] {
            field(ms).store(is.to_bits(), Ordering::Relaxed);
        }
        tick(&mut state, true);
        assert_eq!(state.fx.map(|(_, mine)| f32::from_bits(mine)), Some(step(0.75 * 0.75)));
        for (at, is) in [(prev, 17), (next, 18), (force, u32::MAX), (over, u32::MAX)] {
            at.store(is, Ordering::Relaxed);
        }
        tick(&mut state, true);
        assert_eq!(looks(&state), [17, 18]);
        // Switched off, all is the title's at once, whatever is on screen.
        let own = Some(replacement.dry.as_ptr() as usize);
        tick(&mut state, false);
        assert_eq!((state.patches, state.fx, [17, 18].map(|i| types.preset(i))), ([None; 3], None, [own; 2]));
        tick(&mut state, true);
        assert_eq!(looks(&state), [17, 18]);
        // A mission that leaves the weather alone keeps the falling drops.
        let mission = field(site.globals.on_mission_flag);
        mission.store(1, Ordering::Relaxed);
        for _ in 0..8 {
            tick(&mut state, true);
            assert!(state.patches.iter().any(Option::is_some));
            assert!(state.fx.is_some());
        }
        mission.store(0, Ordering::Relaxed);
        // One with its own weather (here frozen) and a cutscene preset own it: the drops go, the sky on screen stays.
        let freeze = field(site.globals.freeze_weather);
        for owners in [&[mission, freeze][..], &[&managers[0][1]][..]] {
            let looks = state.patches;
            assert!(looks.iter().any(Option::is_some));
            for owner in owners {
                owner.store(1, Ordering::Relaxed);
            }
            for _ in 0..8 {
                tick(&mut state, true);
                assert_eq!(state.patches, looks);
                assert!(state.fx.is_none());
            }
            for owner in owners {
                owner.store(0, Ordering::Relaxed);
            }
            tick(&mut state, true);
        }

        // A temporarily hidden slot prevents the disabled fast path from
        // skipping the tick. Keep retrying, then restore it on count recovery.
        field(WEATHER_TYPE_COUNT).store(18, Ordering::Relaxed);
        for _ in 0..8 {
            tick(&mut state, false);
            assert!(state.patches.iter().flatten().any(|p| p.index == 18));
            assert!(state.fx.is_none());
        }
        field(WEATHER_TYPE_COUNT).store(19, Ordering::Relaxed);
        tick(&mut state, false);
        assert_eq!(state.patches, [None; 3]);

        // One of ours that the launcher's fix puts back while ours has stopped goes all the same: in a mission's
        // weather, and with ours switched off in a dry one. But not while the launcher's lets it rain, and nobody else's.
        replacement.records[(17 * TYPE_STRIDE + TYPE_PRESET) / 8].store(replacement.wet.as_ptr() as usize, Ordering::Relaxed);
        field(NEXT_TYPE_IDX).store(u32::MAX, Ordering::Relaxed);
        for (left, prev, held, on, stays) in
            [(0.75f32, 0, 0, false, false), (0.75, 17, 0, false, true), (0.3, 0, 0, false, true), (0.75, 17, 1, true, false), (0.75, 17, 1, false, false), (0.3, 17, 1, true, true)]
        {
            field(PREV_TYPE_IDX).store(prev, Ordering::Relaxed);
            [mission, freeze].iter().for_each(|f| f.store(held, Ordering::Relaxed));
            field(RAIN_FX_OVERRIDE).store(left.to_bits(), Ordering::Relaxed);
            tick(&mut state, on);
            assert_eq!(f32::from_bits(field(RAIN_FX_OVERRIDE).load(Ordering::Relaxed)), if stays { left } else { -1.0 }, "{left} {prev} {held} {on}");
        }
    }

    #[test]
    fn mapped_cache_rechecks_permissions_and_cleared_regions() {
        let world = World::new();
        let types = world.init();
        REGION_PROBES.set(0);
        // Read-only cached region must not satisfy a write=true request without probing.
        let mut cache = MappedCache::new();
        cache.record(MappedRegion {
            base: types.table,
            end: types.table + 0x1000,
            writable: false,
        });
        assert!(cache.check(types.table, 8, false));
        assert_eq!(REGION_PROBES.get(), 0);
        assert!(cache.check(types.table, 8, true));
        assert_eq!(REGION_PROBES.get(), 1);

        // Invalid/unmapped addresses are never cached.
        assert!(!cache.check(0, 4, false));
        assert!(!cache.check(usize::MAX - 3, 4, false));

        // Clearing forces a fresh probe.
        let before_clear = REGION_PROBES.get();
        cache.clear();
        assert!(cache.check(types.table, 8, true));
        assert_eq!(REGION_PROBES.get(), before_clear + 1);
    }
}
