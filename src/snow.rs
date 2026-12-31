//! Snow (the menu's Snow page): when and where it snows. Native snow
//! ([`native`]): the game's own snow on the ground and its own snow particles
//! falling in place of the rain. The game's white hail flakes (its timecycle
//! module `w_mod_misc_hail`) are only a fallback should native snow not start.
//! What is decided here is put on by the weather code after each of the
//! title's weather updates (`weather::climate`).

/// When it snows (the menu's "Falling snow").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum When {
    Off,
    /// Winter 1 and Winter 2.
    Winter,
    Always,
}

/// A weather type as the snow sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sky {
    /// Sun, clouds or fog.
    Dry,
    /// Rain, showers, storms, the hurricane.
    Wet,
    /// Never snow (the sandstorm).
    Never,
}

/// What the menu has chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Choice {
    pub when: When,
    /// How often in 100 a dry or cloudy weather brings snow.
    pub dry: u32,
    /// How often in 100 a rain is snow instead.
    pub rain: u32,
    /// White Christmas: snow all day from 24 to 26 December in real life.
    pub christmas: bool,
    /// Missions and cutscenes get the snow too.
    pub missions: bool,
}

/// 24 to 26 December.
fn christmas_day(month: u16, day: u16) -> bool {
    month == 12 && (24..=26).contains(&day)
}

/// Whether it is Christmas in real life: by the PC's own date, not the game's.
pub(crate) fn is_christmas() -> bool {
    // SAFETY: fills the struct it is given.
    let now = unsafe {
        let mut st = std::mem::zeroed::<windows_sys::Win32::Foundation::SYSTEMTIME>();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut st);
        st
    };
    christmas_day(now.wMonth, now.wDay)
}

/// Whether a weather of `sky` brings snow, `roll` (0 to 99) having been drawn
/// for it. `season`: the season lets it snow; `christmas`: White Christmas now.
pub(crate) fn snows(sky: Sky, c: &Choice, roll: u32, season: bool, christmas: bool) -> bool {
    if sky == Sky::Never {
        return false;
    }
    if christmas {
        return true;
    }
    if !season {
        return false;
    }
    match sky {
        Sky::Dry => roll < c.dry,
        Sky::Wet => roll < c.rain,
        Sky::Never => false,
    }
}

/// Whether the flakes are on for the two weathers on now, each `(snows, wet,
/// weight)`: while there is snow, and at least as much as rain that stays
/// rain (a rain coming in after snow shows from halfway on).
pub(crate) fn flakes(on: [(bool, bool, f32); 2]) -> bool {
    let snow: f32 = on.iter().filter(|o| o.0).map(|o| o.2).sum();
    let rain: f32 = on.iter().filter(|o| !o.0 && o.1).map(|o| o.2).sum();
    snow > 0.0 && snow >= rain
}

mod builder;
pub(crate) use builder::fnv1a;
/// Native snow: the game's own snow on the ground and its own falling snow.
pub(crate) mod native;
mod patch;

#[cfg(test)]
mod tests {
    use super::*;

    fn choice(dry: u32, rain: u32) -> Choice {
        Choice { when: When::Always, dry, rain, christmas: false, missions: false }
    }

    #[test]
    fn snow_comes_as_often_as_asked() {
        let some = choice(15, 50);
        assert!(snows(Sky::Dry, &some, 14, true, false) && !snows(Sky::Dry, &some, 15, true, false));
        assert!(snows(Sky::Wet, &some, 49, true, false) && !snows(Sky::Wet, &some, 50, true, false));
        // 0%: never, rain stays rain; 100%: always.
        let never = choice(0, 0);
        assert!(!snows(Sky::Dry, &never, 0, true, false) && !snows(Sky::Wet, &never, 0, true, false));
        let rain = choice(0, 100);
        assert!(snows(Sky::Wet, &rain, 99, true, false) && !snows(Sky::Dry, &rain, 0, true, false));
        // Out of its season none, at Christmas always, never in a sandstorm.
        assert!(!snows(Sky::Wet, &rain, 0, false, false));
        assert!(snows(Sky::Dry, &never, 99, false, true) && snows(Sky::Wet, &never, 99, false, true));
        assert!(!snows(Sky::Never, &rain, 0, true, true));
        assert!(christmas_day(12, 24) && christmas_day(12, 26));
        assert!(!christmas_day(12, 23) && !christmas_day(12, 27) && !christmas_day(1, 25) && !christmas_day(11, 25));
    }

    #[test]
    fn flakes_follow_the_blend() {
        // Dry to a snowy one: from the start. Snowy to dry: to the end.
        assert!(flakes([(false, false, 0.9), (true, false, 0.1)]));
        assert!(flakes([(true, false, 0.01), (false, false, 0.99)]));
        assert!(!flakes([(true, false, 0.0), (false, false, 1.0)]));
        // Snow to rain that stays rain: rain from halfway.
        assert!(flakes([(true, false, 0.5), (false, true, 0.5)]));
        assert!(!flakes([(true, false, 0.4), (false, true, 0.6)]));
        // Rain to snow in its place: no rain shows at all.
        assert!(flakes([(true, true, 0.2), (true, true, 0.8)]));
        assert!(!flakes([(false, true, 1.0), (false, false, 0.0)]));
    }
}
