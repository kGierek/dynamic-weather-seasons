//! What the sky is doing now: names and looks of the title's weather types, how
//! wet it is, and the weather and season line under the F10 panel's title.
//!
//! Reads the title's weather tables (1.0.2.1) on its thread, after its dynamic
//! weather update; the rain fix itself is [`crate::rain`]. Used by the weather
//! fix (`weather`, `weather::climate`).

use std::sync::Mutex;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use crate::names::Group;

const WEATHER_TYPE_COUNT: usize = 0x0AB4_5E80;
const WEATHER_TYPES_PTR: usize = 0x0AB4_5EB8;
const PREV_TYPE_IDX: usize = 0x0AB4_6190;
const NEXT_TYPE_IDX: usize = 0x0AB4_6194;
const INTERP: usize = 0x0AB4_6198;
/// A weather type's record.
const TYPE_STRIDE: usize = 0x38;
const TYPE_PRESET: usize = 0x28;
const TYPE_KIND: usize = 0x30;
const PRESET_RAIN: usize = 0x18;
/// The most wind it has, but for gusts (m/s).
const PRESET_WIND: usize = 0x0C;
/// The cycle's types start here; below are the base types (by their own name).
const FIRST_CYCLE_TYPE: usize = 17;
/// The base type for drizzle rains from a blue sky with some clouds. The rain fix leaves the base types as they are.
const BLUE_DRIZZLE: usize = 7;
const MAX_TYPES: u32 = 512;

struct Site {
    base: usize,
    force_type_idx: usize,
    active_cycle_idx: usize,
    active_season_idx: usize,
    /// The title's clock (weekday, day, month, year, hour, minute, ...: i32s).
    clock: usize,
}

/// How often the F10 line is made again.
const STATUS_EVERY: Duration = Duration::from_millis(250);

/// The seasons by rank (cycle * 2 + half), as the game's tables have them.
pub(crate) const SEASONS: [&str; 8] = ["Winter 1", "Winter 2", "Spring 1", "Spring 2", "Summer 1", "Summer 2", "Autumn 1", "Autumn 2"];

/// Weather names: the game keeps only the joaat hash of each (lowercase)
/// name; a type is named by its kind's hash, a base type by its own.
const NAMES: &[(&str, &str)] = &[
    ("extrasunny", "Extra sunny"), ("sunny", "Sunny"), ("clear", "Clear"), ("clearing", "Clearing"),
    ("haze", "Haze"), ("smog", "Smog"), ("misty", "Misty"), ("mist", "Mist"), ("fog", "Fog"), ("foggy", "Foggy"),
    ("scatteredclouds", "Scattered clouds"), ("scattered_clouds", "Scattered clouds"), ("clouds", "Clouds"), ("cloudy", "Cloudy"),
    ("overcast_light", "Light overcast"), ("overcast", "Overcast"), ("overcastdark", "Dark overcast"),
    ("windy", "Windy"), ("wind", "Wind"), ("dust", "Dust"), ("sandstorm", "Sandstorm"),
    ("drizzle", "Drizzle"), ("shower", "Shower"), ("showers", "Showers"), ("rain", "Rain"),
    ("heavyrain", "Heavy rain"), ("heavy_rain", "Heavy rain"), ("thunder", "Thunder"), ("storm", "Storm"),
    ("thunderstorm", "Thunderstorm"), ("thunder_storm", "Thunderstorm"), ("thunderlightning", "Thunder & lightning"),
    ("tropicalstorm", "Tropical storm"), ("tropical_storm", "Tropical storm"), ("hurricane", "Hurricane"),
    ("hail", "Hail"), ("frost", "Frost"), ("cold", "Cold"), ("snowlight", "Light snow"), ("light_snow", "Light snow"),
    ("snow", "Snow"), ("heavy_snow", "Heavy snow"), ("blizzard", "Blizzard"), ("xmas", "Christmas snow"),
    ("leaves", "Leaves"), ("heatwave", "Heat wave"), ("hot", "Hot"), ("halloween", "Halloween"), ("neutral", "Neutral"),
];

pub(crate) fn joaat(name: &str) -> u32 {
    let mut h: u32 = 0;
    for b in name.bytes() {
        h = h.wrapping_add(u32::from(b.to_ascii_lowercase()));
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

/// Kinds the game's cycle uses whose names are not known, by their hash, with
/// what they look like in game (seen with the F10 preview tool, build 1.0.2.1).
const SEEN_KINDS: &[(u32, &str)] = &[
    // `highpressure`: sunny, thin clouds, pink-blue sky with a hint of violet (#17).
    (0xF5A8_7B65, "High pressure"),
    (0xD978_B73F, "Partly cloudy"), // blue sky, many clouds, a light breeze (#28)
    (0xE772_2212, "Fair"),          // blue sky, some clouds (#32)
    // Base types only, in no season's cycle: the game never puts them on itself.
    (0xA528_5968, "High pressure (cloudy)"), // High pressure with more clouds (#15)
    (0xCD48_9A71, "Cirrocumulus"),     // many small clouds close together (#16)
];

fn name_of_hash(hash: u32) -> Option<&'static str> {
    static BY_HASH: OnceLock<std::collections::HashMap<u32, &'static str>> = OnceLock::new();
    BY_HASH
        .get_or_init(|| {
            NAMES.iter().map(|&(key, shown)| (joaat(key), shown)).chain(SEEN_KINDS.iter().copied()).collect()
        })
        .get(&hash)
        .copied()
}

static SITE: OnceLock<Site> = OnceLock::new();

#[derive(Default)]
struct State {
    last_status: Option<Instant>,
    status: String,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// # Safety
/// `addr` must be readable for `T`.
unsafe fn get<T: Copy>(addr: usize) -> T {
    unsafe { (addr as *const T).read_unaligned() }
}

/// # Safety
/// `addr` must be writable for `T`.
unsafe fn put<T>(addr: usize, value: T) {
    unsafe { (addr as *mut T).write_unaligned(value) }
}

/// The base type that rains for a wet kind (its name hash), if it is one.
fn rainy_base(kind: u32) -> Option<usize> {
    Some(match kind {
        0x54A6_9840 => 8,  // rain -> rain
        0x7D71_0BF6 => 10, // heavyrain -> thunderstorm
        0xE726_79D5 => 12, // shower -> shower
        0x995C_7F44 => 7,  // drizzle -> drizzle
        0x7C1C_4A13 => 10, // thunderstorm -> thunderstorm
        0x6515_D1FA => 11, // tropicalstorm -> hurricane
        0xB677_829F => 8,  // thunder -> rain (the game's own thunder is dry)
        0x606D_FA69 => 10, // thunderlightning -> thunderstorm
        _ => return None,
    })
}

const MIN_PLAUSIBLE_PTR: usize = 0x1_0000;

fn plausible_ptr(addr: usize) -> bool {
    addr >= MIN_PLAUSIBLE_PTR
}

fn sanitize_interp(interp: f32) -> f32 {
    if interp.is_finite() { interp.clamp(0.0, 1.0) } else { 0.0 }
}

fn blend_rain(prev: f32, next_idx: i32, next: f32, interp: f32) -> f32 {
    if next_idx < 0 { prev } else { prev * (1.0 - interp) + next * interp }
}

struct Types {
    table: usize,
    count: usize,
}

impl Types {
    /// # Safety
    /// `base` is the mapped title.
    unsafe fn now(base: usize) -> Option<Self> {
        let table = unsafe { get::<usize>(base + WEATHER_TYPES_PTR) };
        let count = unsafe { get::<u32>(base + WEATHER_TYPE_COUNT) }.min(MAX_TYPES) as usize;
        (plausible_ptr(table) && count > FIRST_CYCLE_TYPE).then_some(Self { table, count })
    }

    fn rec(&self, idx: usize) -> Option<usize> {
        (idx < self.count).then(|| self.table + idx * TYPE_STRIDE)
    }

    /// # Safety
    /// The table is live.
    unsafe fn kind(&self, idx: usize) -> u32 {
        let Some(r) = self.rec(idx) else { return 0 };
        let named = unsafe { get::<usize>(r + TYPE_KIND) };
        if plausible_ptr(named) {
            return unsafe { get::<u32>(named) };
        }
        // The base types name no kind: by their own name hash.
        if idx < FIRST_CYCLE_TYPE { unsafe { get::<u32>(r) } } else { 0 }
    }

    /// # Safety
    /// The table is live.
    /// The type's own name, where it is known ("Fog (winter)").
    ///
    /// # Safety
    /// The table is live.
    unsafe fn own_name(&self, idx: usize) -> Option<&'static str> {
        let r = self.rec(idx)?;
        let own = unsafe { get::<u32>(r) };
        crate::names::TYPE_NAMES.iter().find(|n| n.0 == own).map(|n| n.1)
    }

    /// # Safety
    /// The table is live.
    unsafe fn preset(&self, idx: usize) -> usize {
        self.rec(idx).map_or(0, |r| unsafe { get::<usize>(r + TYPE_PRESET) })
    }

    /// How much a type rains (-1 without a preset).
    ///
    /// # Safety
    /// The table is live.
    unsafe fn rain(&self, idx: usize) -> f32 {
        unsafe { preset_rain(self.preset(idx)) }
    }
}

/// # Safety
/// `preset` is 0 or a live preset.
unsafe fn preset_rain(preset: usize) -> f32 {
    if !plausible_ptr(preset) { -1.0 } else { unsafe { get::<f32>(preset + PRESET_RAIN) } }
}

/// How wet the weather is now, 0 to 1: the blend of the two current types,
/// each 1 when it is a wet kind or its preset rains. `None` before the table
/// is loaded. For the longer rain (`weather::climate`).
///
/// # Safety
/// On the title's thread; `base` is the mapped title (1.0.2.1).
pub(crate) unsafe fn wet_level(base: usize) -> Option<f32> {
    let on = unsafe { [PREV_TYPE_IDX, NEXT_TYPE_IDX].map(|at| get::<i32>(base + at)) };
    unsafe { wet_of(base, (on[0], on[1], get::<f32>(base + INTERP))) }
}

/// The same of any two of them, and how far it is from the one to the other.
///
/// # Safety
/// As [`wet_level`].
pub(crate) unsafe fn wet_of(base: usize, (prev, next, interp): (i32, i32, f32)) -> Option<f32> {
    let types = unsafe { Types::now(base) }?;
    let wet = |idx: i32| {
        usize::try_from(idx).ok().filter(|&i| i < types.count).map_or(0.0, |i| {
            let by_kind = rainy_base(unsafe { types.kind(i) }).is_some();
            if by_kind || unsafe { types.rain(i) } > 0.0 { 1.0 } else { 0.0 }
        })
    };
    Some(blend_rain(wet(prev), next, wet(next), sanitize_interp(interp)))
}

/// How hard an ordinary rain is, as the base types have it.
const ORDINARY: f32 = 0.6;

/// How hard it rains in the wet of two weathers and how far it is from the one to the other, against an ordinary rain (1:
/// as hard, or none of them is wet). It is what the rain fix lets fall, whether that is on or not.
///
/// # Safety
/// As [`wet_level`].
pub(crate) unsafe fn how_hard(base: usize, (prev, next, interp): (i32, i32, f32)) -> f32 {
    let Some(types) = (unsafe { Types::now(base) }) else { return 1.0 };
    let hard = |idx: i32| {
        let i = usize::try_from(idx).ok().filter(|&i| i < types.count)?;
        let rain = unsafe { types.rain(rainy_base(types.kind(i)).unwrap_or(i)) };
        (rain > 0.0 && rain.is_finite()).then(|| rain.clamp(0.1, 1.0) / ORDINARY)
    };
    let p = sanitize_interp(interp);
    match (hard(prev), if next < 0 { None } else { hard(next) }) {
        (Some(a), Some(b)) => a + (b - a) * p,
        (a, b) => a.or(b).unwrap_or(1.0),
    }
}

/// What a weather type looks like, for the F10 weather type choices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Look {
    Fog,
    Clouds,
    /// Sun, clear sky, light clouds.
    Dry,
    Wet,
    /// Thunder.
    Storm,
    /// The hurricane: the game's own is left as it is.
    Hurricane,
    Other,
}

fn look_of_kind(kind: u32) -> Look {
    static LOOKS: OnceLock<std::collections::HashMap<u32, Look>> = OnceLock::new();
    let looks = LOOKS.get_or_init(|| {
        let mut m = std::collections::HashMap::new();
        for n in ["fog", "foggy", "mist", "misty"] {
            m.insert(joaat(n), Look::Fog);
        }
        for n in ["clouds", "cloudy", "overcast", "overcast_light", "overcastdark"] {
            m.insert(joaat(n), Look::Clouds);
        }
        for n in ["extrasunny", "sunny", "clear", "clearing", "scatteredclouds", "scattered_clouds"] {
            m.insert(joaat(n), Look::Dry);
        }
        // Fair weather with some clouds: the clouds choice leaves them.
        for &(hash, _) in SEEN_KINDS {
            m.insert(hash, Look::Dry);
        }
        m.insert(joaat("hurricane"), Look::Hurricane);
        m
    });
    if rainy_base(kind).is_some() {
        let storm = ["thunder", "thunderstorm", "thunder_storm", "thunderlightning", "tropicalstorm"];
        return if storm.iter().any(|n| joaat(n) == kind) { Look::Storm } else { Look::Wet };
    }
    looks.get(&kind).copied().unwrap_or(Look::Other)
}

/// The look of weather type `idx`.
///
/// # Safety
/// As [`wet_level`].
pub(crate) unsafe fn look_of(base: usize, idx: i32) -> Option<Look> {
    let types = unsafe { Types::now(base) }?;
    let i = usize::try_from(idx).ok().filter(|&i| i < types.count)?;
    Some(look_of_kind(unsafe { types.kind(i) }))
}

/// The type to show for `look`: a base type, as a script would choose, else the
/// first of that kind in the cycle.
///
/// # Safety
/// As [`wet_level`].
pub(crate) unsafe fn type_for(base: usize, look: Look) -> Option<usize> {
    let names: &[&str] = match look {
        Look::Storm => &["thunderstorm", "thunderlightning"],
        Look::Wet => &["shower", "rain"],
        Look::Fog => &["fog", "foggy", "misty", "mist"],
        Look::Clouds => &["overcast", "cloudy", "clouds", "overcast_light"],
        Look::Hurricane => &["hurricane"],
        _ => &["clear", "sunny", "extrasunny"],
    };
    let types = unsafe { Types::now(base) }?;
    let find = |range: std::ops::Range<usize>| {
        names.iter().find_map(|n| range.clone().find(|&i| unsafe { types.kind(i) } == joaat(n)))
    };
    find(0..FIRST_CYCLE_TYPE.min(types.count)).or_else(|| find(FIRST_CYCLE_TYPE..types.count))
}

/// The hurricane for the weather type `near`: the one of the same cycle (the
/// nearest of that kind among the cycle types, so it has that season's
/// light), else the base type.
///
/// # Safety
/// As [`wet_level`].
pub(crate) unsafe fn hurricane_near(base: usize, near: i32) -> Option<usize> {
    let types = unsafe { Types::now(base) }?;
    let want = joaat("hurricane");
    let near = usize::try_from(near).unwrap_or(0);
    (FIRST_CYCLE_TYPE..types.count)
        .filter(|&i| unsafe { types.kind(i) } == want)
        .min_by_key(|&i| i.abs_diff(near))
        .or_else(|| (0..FIRST_CYCLE_TYPE.min(types.count)).find(|&i| unsafe { types.kind(i) } == want))
}

/// The two weathers on now (where the weather comes from and goes to) and
/// their looks. `None` before the table is loaded.
///
/// # Safety
/// As [`wet_level`].
pub(crate) unsafe fn current_looks(base: usize) -> Option<[(i32, Look); 2]> {
    let types = unsafe { Types::now(base) }?;
    let look = |idx: i32| {
        usize::try_from(idx).ok().filter(|&i| i < types.count).map_or(Look::Other, |i| {
            let kind = unsafe { types.kind(i) };
            let look = look_of_kind(kind);
            if look == Look::Other && name_of_hash(kind).is_none() {
                note_unknown(i, kind, unsafe { types.rain(i) });
            }
            look
        })
    };
    let prev = unsafe { get::<i32>(base + PREV_TYPE_IDX) };
    let next = unsafe { get::<i32>(base + NEXT_TYPE_IDX) };
    Some([(prev, look(prev)), (next, look(next))])
}

/// Logs a weather type whose kind has no known name, once per type: the hash
/// is what a name for it can be found from.
fn note_unknown(idx: usize, kind: u32, rain: f32) {
    static SEEN: Mutex<Vec<usize>> = Mutex::new(Vec::new());
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if !seen.contains(&idx) {
        seen.push(idx);
        tracing::info!("weather: type #{idx} has a kind with no known name: {kind:#010x} (rain {rain:.2})");
    }
}

/// One weather type per kind the cycle uses (types 17 on), the kinds without
/// a known name last in their group: (type, kind hash, name). For the weather preview.
///
/// # Safety
/// As [`wet_level`].
pub(crate) unsafe fn kinds_to_preview(base: usize) -> Vec<(usize, u32, Option<&'static str>)> {
    let Some(types) = (unsafe { Types::now(base) }) else { return Vec::new() };
    let mut out: Vec<(usize, u32, Option<&'static str>)> = Vec::new();
    for i in FIRST_CYCLE_TYPE..types.count {
        let kind = unsafe { types.kind(i) };
        if kind != 0 && !out.iter().any(|&(_, k, _)| k == kind) {
            out.push((i, kind, name_of_hash(kind)));
        }
    }
    // Fair weather first, then clouds, fog, rain and the rest, each by name.
    out.sort_by_key(|&(i, kind, name)| {
        let group = match look_of_kind(kind) {
            Look::Dry => 0,
            Look::Clouds => 1,
            Look::Fog => 2,
            Look::Wet | Look::Storm => 3,
            Look::Hurricane => 4,
            Look::Other => 5,
        };
        (group, name.is_none(), name.unwrap_or(""), i)
    });
    out
}

/// Every weather type, for the preview: the base types, then every cycle type
/// (the seasons' and the missions' own versions of a weather each have their
/// own light): (type, name without its season, what it is for).
///
/// # Safety
/// As [`wet_level`].
pub(crate) unsafe fn types_to_preview(base: usize) -> Vec<(usize, String, Group)> {
    let Some(types) = (unsafe { Types::now(base) }) else { return Vec::new() };
    let missions: Vec<usize> = unsafe { mission_types(base) }.into_iter().map(|m| m.0).collect();
    (0..types.count)
        .filter(|&i| unsafe { types.kind(i) } != 0)
        .map(|i| {
            let (name, by_name) = crate::names::group(&unsafe { label(&types, i) });
            // Not every mission's has a known name.
            let group = if i < FIRST_CYCLE_TYPE { Group::Basic } else if missions.contains(&i) { Group::Missions } else { by_name };
            (i, name, group)
        })
        .collect()
}

/// "Rain (spring) #73", "Fair #158".
///
/// # Safety
/// The table is live.
unsafe fn label(types: &Types, i: usize) -> String {
    let kind = unsafe { types.kind(i) };
    let name = unsafe { types.own_name(i) }.or_else(|| name_of_hash(kind)).map_or_else(|| format!("{kind:08X}"), str::to_owned);
    format!("{name} #{i}")
}

/// The missions' own weather types: the last ones of the table, from the
/// first named for a mission on (in 1.0.2.1 #155 to #167, one with no known
/// name): (type, its own name hash, name).
///
/// # Safety
/// As [`wet_level`].
pub(crate) unsafe fn mission_types(base: usize) -> Vec<(usize, u32, String)> {
    let Some(types) = (unsafe { Types::now(base) }) else { return Vec::new() };
    let named = |i: usize| unsafe { types.own_name(i) };
    let Some(first) = (FIRST_CYCLE_TYPE..types.count).find(|&i| named(i).is_some_and(|n| n.ends_with(" (mission)"))) else {
        return Vec::new();
    };
    (first..types.count)
        .filter(|&i| named(i).is_none_or(|n| n.ends_with(" (mission)")) && unsafe { types.kind(i) } != 0)
        .map(|i| {
            let own = unsafe { types.rec(i).map_or(0, |r| get::<u32>(r)) };
            let name = match named(i) {
                Some(n) => n.trim_end_matches(" (mission)").to_owned(),
                None => unsafe { label(&types, i) },
            };
            (i, own, name)
        })
        .collect()
}

/// Every weather type that is for no mission and looks like type `like` (the
/// base types and every season's), for the weathers from every season. A
/// tropical storm stands in only for another, so none comes to a season that
/// has none, unless `tropical_anywhere` (hurricanes on in every season). Never
/// a hurricane: none is of the same look. Nor the base type for drizzle ([`BLUE_DRIZZLE`]).
///
/// # Safety
/// As [`wet_level`].
pub(crate) unsafe fn types_like(base: usize, like: i32, tropical_anywhere: bool) -> Vec<usize> {
    let Some(types) = (unsafe { Types::now(base) }) else { return Vec::new() };
    let Some(like) = usize::try_from(like).ok().filter(|&i| i < types.count) else { return Vec::new() };
    let tropical = |kind: u32| kind == joaat("tropicalstorm") || kind == joaat("tropical_storm");
    let kind = unsafe { types.kind(like) };
    let look = look_of_kind(kind);
    let missions: Vec<usize> = unsafe { mission_types(base) }.into_iter().map(|m| m.0).collect();
    (0..types.count)
        .filter(|i| !missions.contains(i) && *i != BLUE_DRIZZLE)
        .filter(|&i| {
            let k = unsafe { types.kind(i) };
            look_of_kind(k) == look && (tropical_anywhere || tropical(k) == tropical(kind))
        })
        .collect()
}

/// The kinds of weather of every type that is for no mission and can bring
/// snow, for the menu's lists: (kind hash, name, wet). Wet as [`sky_of`] has
/// it for any type of the kind; by name, the dry ones first.
///
/// # Safety
/// As [`wet_level`].
pub(crate) unsafe fn snow_kinds(base: usize) -> Vec<(u32, String, bool)> {
    let Some(types) = (unsafe { Types::now(base) }) else { return Vec::new() };
    let missions: Vec<usize> = unsafe { mission_types(base) }.into_iter().map(|m| m.0).collect();
    let mut out: Vec<(u32, String, bool)> = Vec::new();
    for i in (0..types.count).filter(|i| !missions.contains(i)) {
        let kind = unsafe { types.kind(i) };
        let Some(sky) = (unsafe { sky_of(base, i as i32) }) else { continue };
        if kind == 0 || sky == crate::snow::Sky::Never {
            continue;
        }
        let wet = sky == crate::snow::Sky::Wet;
        match out.iter_mut().find(|k| k.0 == kind) {
            Some(k) => k.2 |= wet,
            None => out.push((kind, name_of_hash(kind).map_or_else(|| format!("{kind:08X}"), str::to_owned), wet)),
        }
    }
    out.sort_by(|a, b| (a.2, &a.1).cmp(&(b.2, &b.1)));
    out
}

/// The kind of weather type `idx` (its name hash; 0 when it names none).
///
/// # Safety
/// As [`wet_level`].
pub(crate) unsafe fn kind_of(base: usize, idx: i32) -> Option<u32> {
    let types = unsafe { Types::now(base) }?;
    let i = usize::try_from(idx).ok().filter(|&i| i < types.count)?;
    Some(unsafe { types.kind(i) })
}

/// `idx`, or for a base type, which has no name, picture or temperature for the phone, the type
/// nearest to `near` that has them and is of its kind, or at least looks like it.
///
/// # Safety
/// As [`wet_level`].
pub(crate) unsafe fn with_name(base: usize, idx: i32, near: i32) -> i32 {
    let Some(types) = (unsafe { Types::now(base) }) else { return idx };
    let named = |i: usize| types.rec(i).is_some_and(|r| plausible_ptr(unsafe { get::<usize>(r + TYPE_KIND) }));
    let Some(i) = usize::try_from(idx).ok().filter(|&i| i < types.count && !named(i)) else { return idx };
    let kind = match unsafe { types.kind(i) } {
        PASTEL_CLOUDY => PASTEL,
        kind => kind,
    };
    let find = |like: &dyn Fn(u32) -> bool| {
        (FIRST_CYCLE_TYPE..types.count)
            .filter(|&i| named(i) && like(unsafe { types.kind(i) }))
            .min_by_key(|&i| i.abs_diff(near.max(0) as usize))
    };
    find(&|k| k == kind).or_else(|| find(&|k| look_of_kind(k) == look_of_kind(kind))).map_or(idx, |i| i as i32)
}

/// What the title's files call weather type `idx`, as far as that is known: "am_rain_su", or
/// "rain" for a base type (or one of a mission's, by its kind).
///
/// # Safety
/// As [`wet_level`].
pub(crate) unsafe fn file_name(base: usize, idx: i32) -> Option<&'static str> {
    // The kinds in [`SEEN_KINDS`], by what is most like them.
    const LIKE: [(u32, &str); 5] =
        [(PASTEL, "highpressure"), (PASTEL_CLOUDY, "highpressure"), (0xCD48_9A71, "scattered_clouds"), (0xD978_B73F, "mixed"), (0xE772_2212, "mixed")];
    let types = unsafe { Types::now(base) }?;
    let i = usize::try_from(idx).ok().filter(|&i| i < types.count)?;
    let own = types.rec(i).map_or(0, |r| unsafe { get::<u32>(r) });
    let kind = unsafe { types.kind(i) };
    let named = crate::names::TYPE_NAMES.iter().find(|n| n.0 == own).map(|n| n.2).filter(|n| !n.starts_with("am_mission_"));
    named.or_else(|| NAMES.iter().map(|n| n.0).find(|n| joaat(n) == kind)).or_else(|| LIKE.iter().find(|l| l.0 == kind).map(|l| l.1))
}

/// The weather type with this name in the title's files ("am_rain_su", or "hail" for a base type), if there is one.
///
/// # Safety
/// As [`wet_level`].
pub(crate) unsafe fn type_named(base: usize, name: &str) -> Option<i32> {
    let types = unsafe { Types::now(base) }?;
    let own = joaat(name);
    (0..types.count).find(|&i| types.rec(i).is_some_and(|r| unsafe { get::<u32>(r) } == own)).map(|i| i as i32)
}

/// How strong the wind of weather type `idx` gets (m/s).
///
/// # Safety
/// As [`wet_level`].
pub(crate) unsafe fn wind_of(base: usize, idx: i32) -> f32 {
    let preset = unsafe { Types::now(base) }.zip(usize::try_from(idx).ok()).map_or(0, |(types, i)| unsafe { types.preset(i) });
    let wind = if plausible_ptr(preset) { unsafe { get::<f32>(preset + PRESET_WIND) } } else { 0.0 };
    if wind.is_finite() { wind } else { 0.0 }
}

/// What weather type `idx` is for the falling snow: wet as [`wet_level`] has
/// it (rain, showers, storms, the hurricane, the hail), never the sandstorm.
///
/// # Safety
/// As [`wet_level`].
pub(crate) unsafe fn sky_of(base: usize, idx: i32) -> Option<crate::snow::Sky> {
    let types = unsafe { Types::now(base) }?;
    let i = usize::try_from(idx).ok().filter(|&i| i < types.count)?;
    let kind = unsafe { types.kind(i) };
    Some(if rainy_base(kind).is_some() || unsafe { types.rain(i) } > 0.0 {
        crate::snow::Sky::Wet
    } else if look_of_kind(kind) == Look::Other {
        crate::snow::Sky::Never
    } else {
        crate::snow::Sky::Dry
    })
}

/// The weather's timecycle module now (1.0.2.1): -1 none; Kerosene puts the
/// hail module's index there for its falling snow (found with a memory
/// snapshot beside it).
const TC_MODULE: usize = 0x0AB4_BB04;
pub(crate) const TC_NONE: i32 = -1;
/// `w_mod_misc_hail`'s index (Kerosene's log, every start so far).
pub(crate) const TC_HAIL: i32 = 3341;

/// # Safety
/// `base` is the mapped title (1.0.2.1).
pub(crate) unsafe fn tc_module(base: usize) -> i32 {
    unsafe { get::<i32>(base + TC_MODULE) }
}

/// # Safety
/// As [`tc_module`].
pub(crate) unsafe fn set_tc_module(base: usize, index: i32) {
    unsafe { put::<i32>(base + TC_MODULE, index) };
}

const PASTEL: u32 = 0xF5A8_7B65;
const PASTEL_CLOUDY: u32 = 0xA528_5968;

/// Whether weather type `idx` is a High pressure (not the cloudy one).
///
/// # Safety
/// As [`wet_level`].
pub(crate) unsafe fn is_pastel(base: usize, idx: i32) -> bool {
    let Some(types) = (unsafe { Types::now(base) }) else { return false };
    usize::try_from(idx).ok().filter(|&i| i < types.count).is_some_and(|i| unsafe { types.kind(i) } == PASTEL)
}

/// The cloudy High pressure (base type #15 in 1.0.2.1).
///
/// # Safety
/// As [`wet_level`].
pub(crate) unsafe fn pastel_cloudy_type(base: usize) -> Option<usize> {
    let types = unsafe { Types::now(base) }?;
    (0..FIRST_CYCLE_TYPE.min(types.count)).find(|&i| unsafe { types.kind(i) } == PASTEL_CLOUDY)
}

/// Puts `to` in place of the current weather `slot` (0: where it comes from,
/// 1: where it goes), as the title itself does for a script's override.
///
/// # Safety
/// As [`wet_level`]; right after the title's weather update.
pub(crate) unsafe fn replace_current(base: usize, slot: usize, to: usize) {
    let addr = base + if slot == 0 { PREV_TYPE_IDX } else { NEXT_TYPE_IDX };
    unsafe { put::<i32>(addr, to as i32) };
}

/// The weather on now: (where it comes from, where it goes, how far). `None`
/// before the table is loaded.
///
/// # Safety
/// As [`wet_level`].
pub(crate) unsafe fn blend_now(base: usize) -> Option<(i32, i32, f32)> {
    unsafe { Types::now(base) }?;
    let prev = unsafe { get::<i32>(base + PREV_TYPE_IDX) };
    let next = unsafe { get::<i32>(base + NEXT_TYPE_IDX) };
    let interp = sanitize_interp(unsafe { get::<f32>(base + INTERP) });
    Some((prev, next, interp))
}

/// Sets the weather on now: from `prev` to `next`, `interp` of the way (the
/// transitions test).
///
/// # Safety
/// As [`replace_current`].
pub(crate) unsafe fn set_blend(base: usize, prev: usize, next: usize, interp: f32) {
    unsafe {
        put::<i32>(base + PREV_TYPE_IDX, prev as i32);
        put::<i32>(base + NEXT_TYPE_IDX, next as i32);
        put::<f32>(base + INTERP, sanitize_interp(interp));
    }
}

/// A weather type's name for the log: "Rain #8".
///
/// # Safety
/// As [`wet_level`].
pub(crate) unsafe fn type_label(base: usize, idx: i32) -> String {
    let Some(types) = (unsafe { Types::now(base) }) else { return format!("#{idx}") };
    match usize::try_from(idx) {
        Ok(i) if i < types.count => {
            let name = unsafe { types.own_name(i) }.or_else(|| name_of_hash(unsafe { types.kind(i) })).unwrap_or("?");
            format!("{name} #{i}")
        }
        _ => "none".to_owned(),
    }
}

/// A save was loaded: make the F10 line again at once.
pub(crate) fn on_load() {
    if let Some(state) = STATE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        state.last_status = None;
    }
}

/// Refreshes the F10 world status line (at most every `STATUS_EVERY`).
pub(crate) fn refresh_status() {
    let Some(site) = SITE.get() else { return };
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let state = guard.get_or_insert_with(State::default);
    let now = Instant::now();
    if state.last_status.is_none_or(|t| now.saturating_duration_since(t) >= STATUS_EVERY) {
        state.last_status = Some(now);
        // SAFETY: as above.
        let line = unsafe { status_line(site) };
        if line != state.status {
            if season_of(&line) != season_of(&state.status) {
                if let Some(season) = season_of(&line) {
                    tracing::info!("weather: season now {season}");
                }
            }
            state.status = line.clone();
            crate::settings::set_world_line(line);
        }
    }
}

/// The season named in a status line, if any.
fn season_of(line: &str) -> Option<&str> {
    let at = line.find("Season: ")? + "Season: ".len();
    let rest = line[at..].split('\n').next().unwrap_or_default();
    Some(rest.split("   ").next().unwrap_or_default())
}

/// What the F10 panel shows: the weather now (and where it is going), the
/// season, and the rain fix's falling rain.
///
/// # Safety
/// On the title's thread, after its weather update.
unsafe fn status_line(site: &Site) -> String {
    let Some(types) = (unsafe { Types::now(site.base) }) else {
        return "Weather: waiting for the world (load a save)".to_owned();
    };
    let name = |idx: i32| -> String {
        match usize::try_from(idx) {
            Ok(i) if i < types.count => {
                name_of_hash(unsafe { types.kind(i) }).map_or_else(|| format!("#{i}"), str::to_owned)
            }
            _ => "none".to_owned(),
        }
    };
    let prev = unsafe { get::<i32>(site.base + PREV_TYPE_IDX) };
    let next = unsafe { get::<i32>(site.base + NEXT_TYPE_IDX) };
    let interp = sanitize_interp(unsafe { get::<f32>(site.base + INTERP) });
    let forced = unsafe { get::<i32>(site.base + site.force_type_idx) };
    // Snow by its own name, with the weather's behind it, unless that stands there as the one held.
    let shown = |idx: i32| match unsafe { crate::weather::snow_name(idx) } {
        Some(snow) if forced < 0 => format!("{snow} ({})", name(idx)),
        Some(snow) => snow.to_owned(),
        None => name(idx),
    };
    let mut line = if prev == next || next < 0 || interp >= 0.995 {
        format!("Weather: {}", shown(if interp >= 0.995 && next >= 0 { next } else { prev }))
    } else {
        format!("Weather: {} -> {} {:.0}%", shown(prev), shown(next), interp * 100.0)
    };
    if forced >= 0 {
        line.push_str(&format!(" (held: {})", name(forced)));
    }
    let cycle = unsafe { get::<u32>(site.base + site.active_cycle_idx) };
    let half = unsafe { get::<u32>(site.base + site.active_season_idx) };
    let rank = cycle.saturating_mul(2).saturating_add(half) as usize;
    let season = SEASONS.get(rank).map_or_else(|| format!("rank {rank}"), |s| (*s).to_owned());
    line.push_str(&format!("   Season: {season}"));
    // The in-game time, for the season gate's hours.
    let hour = unsafe { get::<i32>(site.base + site.clock + 16) };
    let minute = unsafe { get::<i32>(site.base + site.clock + 20) };
    if (0..24).contains(&hour) && (0..60).contains(&minute) {
        line.push_str(&format!("   Time: {hour:02}:{minute:02}"));
    }
    // Second line: the fix's name, the rain fix, and the F10 extras.
    let mut second = crate::weather::fix_version().map(str::to_owned).unwrap_or_default();
    second.push_str(&crate::weather::fix_extras());
    let mut out = pack(&line);
    let rest = pack(second.trim_start());
    if !rest.is_empty() {
        out.push('\n');
        out.push_str(&rest);
    }
    out
}

/// The F10 panel's width for the weather line, in characters.
const LINE_WIDTH: usize = 72;

/// Breaks `text` ("a   b   c") into lines of at most [`LINE_WIDTH`] characters at
/// its three-space gaps, so the F10 panel shows every part instead of cutting the
/// end off.
fn pack(text: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for part in text.split("   ").filter(|p| !p.is_empty()) {
        match lines.last_mut() {
            Some(last) if last.chars().count() + 3 + part.chars().count() <= LINE_WIDTH => {
                last.push_str("   ");
                last.push_str(part);
            }
            _ => lines.push(part.to_owned()),
        }
    }
    lines.join("\n")
}

/// Keeps the addresses for the mapped title at `base`.
pub(crate) fn install(w: &crate::hooks::Weather, base: usize) {
    let _ = SITE.set(Site {
        base,
        force_type_idx: w.globals.force_type_idx,
        active_cycle_idx: w.globals.active_cycle_idx,
        active_season_idx: w.globals.active_season_idx,
        clock: w.globals.clock,
    });
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Every name a weather can have in the menu.
    pub(crate) fn names() -> Vec<&'static str> {
        NAMES.iter().map(|n| n.1).chain(SEEN_KINDS.iter().map(|k| k.1)).collect()
    }

    /// What the preview gets from a table such as build 1.0.2.1 has: 17 base types, every
    /// type with a known name, the missions' last, and one of these without a name.
    pub(crate) fn types() -> Vec<(usize, String, Group)> {
        const BASE: [&str; 15] = [
            "highpressure", "sunny", "misty", "fog", "clouds", "overcast", "overcastdark", "drizzle", "rain", "thunder", "thunderstorm",
            "hurricane", "shower", "hail", "sandstorm",
        ];
        static KIND: u32 = 0xE772_2212;
        let mission = |n: &&(u32, &str, &str)| n.1.ends_with(" (mission)");
        let known = crate::names::TYPE_NAMES;
        let own = BASE.iter().map(|n| joaat(n)).chain([PASTEL_CLOUDY, 0xCD48_9A71]).chain(known.iter().filter(|n| !mission(n)).map(|n| n.0));
        let own: Vec<u32> = own.chain(known.iter().filter(mission).map(|n| n.0)).chain([0x8547_D6E5]).collect();
        let mut table = vec![0u8; own.len() * TYPE_STRIDE];
        for (i, (hash, rec)) in own.iter().zip(table.chunks_exact_mut(TYPE_STRIDE)).enumerate() {
            rec[..4].copy_from_slice(&hash.to_le_bytes());
            if i >= FIRST_CYCLE_TYPE {
                rec[TYPE_KIND..][..8].copy_from_slice(&(std::ptr::from_ref(&KIND) as usize).to_le_bytes());
            }
        }
        const PTR: usize = WEATHER_TYPES_PTR - WEATHER_TYPE_COUNT;
        let mut head = [0u8; PTR + 8];
        head[..4].copy_from_slice(&(own.len() as u32).to_le_bytes());
        head[PTR..].copy_from_slice(&(table.as_ptr() as usize).to_le_bytes());
        // SAFETY: only these two are read of the title, then the table they give.
        unsafe { types_to_preview((head.as_ptr() as usize).wrapping_sub(WEATHER_TYPE_COUNT)) }
    }

    #[test]
    fn every_type_is_for_something() {
        let all = types();
        let of = |g: Group| all.iter().filter(|t| t.2 == g).map(|t| t.1.as_str()).collect::<Vec<_>>();
        use Group::*;
        assert_eq!([Winter, Spring, Summer, Autumn, Missions, NoSeason, Basic].map(|g| of(g).len()), [16, 23, 33, 35, 13, 31, 17]);
        assert_eq!((all.len(), of(Basic)[8], *of(Missions).last().unwrap()), (168, "Rain #8", "Fair #167"));
        assert!(of(Winter).iter().any(|n| n.starts_with("Bright Overcast #")) && of(NoSeason).iter().any(|n| n.starts_with("Heavy Rain #")));
        // Where two have one name, they are for something else.
        let bare = |t: &(usize, String, Group)| (t.1.split(" #").next().unwrap().to_owned(), t.2);
        assert!(all.iter().filter(|t| t.2 != Basic).all(|t| all.iter().filter(|o| bare(o) == bare(t)).count() == 1));
    }

    #[test]
    fn interp_and_missing_next_type_preserve_rain() {
        assert_eq!(sanitize_interp(f32::NAN), 0.0);
        assert_eq!(sanitize_interp(1.5), 1.0);
        assert_eq!(sanitize_interp(-0.2), 0.0);
        assert_eq!(blend_rain(0.75, -1, 0.0, 1.0), 0.75);
        assert_eq!(blend_rain(0.75, 8, 0.25, 0.5), 0.5);
    }

    #[test]
    fn names_come_from_their_hashes() {
        assert_eq!(joaat("sunny"), 0x614A_1F91);
        assert_eq!(joaat("rain"), 0x54A6_9840);
        assert_eq!(name_of_hash(0x7C1C_4A13), Some("Thunderstorm"));
        // Seen in 1.0.2.1's cycle types.
        assert_eq!(name_of_hash(0x7E85_4040), Some("Scattered clouds"));
        assert_eq!(name_of_hash(0x2547_E9AC), Some("Mist"));
        assert_eq!((joaat("highpressure"), name_of_hash(0xF5A8_7B65)), (0xF5A8_7B65, Some("High pressure")), "the game's own name");
        assert_eq!((name_of_hash(0xA528_5968), name_of_hash(0xCD48_9A71)), (Some("High pressure (cloudy)"), Some("Cirrocumulus")));
    }

    #[test]
    fn the_season_is_read_back_from_a_line() {
        assert_eq!(season_of("Weather: Rain   Season: Spring 1   Rain fix: dry"), Some("Spring 1"));
        assert_eq!(season_of("Weather: Sunny   Season: Winter 2"), Some("Winter 2"));
        assert_eq!(season_of("Weather: Sunny   Season: Winter 2   Time: 01:30"), Some("Winter 2"));
        assert_eq!(season_of("Weather: waiting"), None);
    }

    #[test]
    fn every_wet_kind_has_a_rainy_base_type() {
        for kind in [0x54A6_9840, 0x7D71_0BF6, 0xE726_79D5, 0x995C_7F44, 0x7C1C_4A13, 0x6515_D1FA, 0xB677_829F, 0x606D_FA69] {
            assert!(rainy_base(kind).is_some_and(|b| (7..=12).contains(&b) && b != 9), "{kind:#x}");
        }
        assert_eq!(rainy_base(0x614A_1F91), None); // Sunny
    }

    #[test]
    fn long_weather_lines_wrap_at_the_gaps() {
        let text = "Dynamic Weather & Seasons   Rain fix: falling 0.60   Rain x2   Day 150% Night 100%   Fog none   Clouds less   Wet rain all day   Hurricanes on";
        let packed = pack(text);
        assert!(packed.lines().all(|l| l.chars().count() <= LINE_WIDTH), "{packed}");
        assert_eq!(packed.replace('\n', "   "), text, "nothing lost");
        assert_eq!(pack("Weather: Clear   Season: Winter 2"), "Weather: Clear   Season: Winter 2");
        assert_eq!(season_of(&pack("Weather: Partly cloudy -> Thunderstorm 45% (held: Hurricane)   Season: Autumn 1")), Some("Autumn 1"));
    }

    #[test]
    fn weather_kinds_have_their_looks() {
        assert_eq!(look_of_kind(joaat("fog")), Look::Fog);
        assert_eq!(look_of_kind(joaat("misty")), Look::Fog);
        assert_eq!(look_of_kind(joaat("overcastdark")), Look::Clouds);
        assert_eq!(look_of_kind(joaat("extrasunny")), Look::Dry);
        assert_eq!(look_of_kind(joaat("thunder")), Look::Storm);
        assert_eq!(look_of_kind(0x606D_FA69), Look::Storm);
        assert_eq!(look_of_kind(joaat("shower")), Look::Wet);
        assert_eq!(look_of_kind(joaat("heavyrain")), Look::Wet);
        assert_eq!(look_of_kind(joaat("hurricane")), Look::Hurricane);
        assert_eq!(look_of_kind(0xD978_B73F), Look::Dry);
        assert_eq!(name_of_hash(0xE772_2212), Some("Fair"));
    }
}
