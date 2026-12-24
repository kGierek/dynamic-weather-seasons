//! The names of the weather types (each type's own name hash, the first
//! field of its record), with which season or mission each is for. Taken
//! from what Kerosene writes to ViceHook.log (game build 1.0.2.1), the others
//! put together from the same words; every hash is checked to be the joaat of
//! its name.

pub(crate) const TYPE_NAMES: &[(u32, &str, &str)] = &[
    (0x01596B6E, "Showers, Heavy Clouds (autumn)", "am_shower_mixedh_au"),
    (0x03653F47, "Hurricane", "am_hurricane"),
    (0x03B6A39B, "Clear (spring)", "am_clear_sp"),
    (0x03F7CF58, "Fog (spring)", "am_fog_sp"),
    (0x065B91AE, "Sunny (winter)", "am_sunny_w"),
    (0x06695AA4, "Tropical Storm", "am_tropical_storm"),
    (0x098EF45B, "Patchy Mist (autumn)", "am_patchymist_au"),
    (0x09A18F8E, "Showers (autumn)", "am_shower_au"),
    (0x0B40AF36, "Tropical Storm (autumn)", "am_tropical_storm_au"),
    (0x0F245231, "Overcast (summer)", "am_overcast_su"),
    (0x12704DF4, "Thunder, Thick Clouds (autumn)", "am_thunder_thick_au"),
    (0x15E652CD, "Showers, Thin Clouds (spring)", "am_shower_thin_sp"),
    (0x194E77F6, "Clear, Cool (summer)", "am_clear_cool_su"),
    (0x1A537E25, "Drizzle", "am_drizzle"),
    (0x1A562D08, "Bright Overcast, Cool (summer)", "am_overcast_bright_cool_su"),
    (0x1CC021E0, "Storm Clouds Building (summer)", "am_convection_su"),
    (0x1FE6D881, "Haze", "am_haze"),
    (0x1FEF95B5, "Clear, Cool (autumn)", "am_clear_cool_au"),
    (0x2392C7AC, "Hurricane (autumn)", "am_hurricane_au"),
    (0x28591695, "Showers (summer)", "am_shower_su"),
    (0x29FEDF36, "Showers (winter)", "am_shower_w"),
    (0x2ADBAD80, "High Pressure, Cool Nights (winter)", "am_highpressure_cooln_w"),
    (0x2CEDDAA8, "Heavy Rain (spring)", "am_heavyrain_sp"),
    (0x2F55E2BE, "Rain", "am_rain"),
    (0x2FA24E77, "Rain (autumn)", "am_rain_au"),
    (0x33001E02, "Showers, Thick Clouds (spring)", "am_shower_thick_sp"),
    (0x338D5A98, "Bright Overcast (spring)", "am_overcast_bright_sp"),
    (0x36B0AE4D, "Showers, Mixed Clouds (spring)", "am_shower_mixed_sp"),
    (0x379A9462, "Haze, Cool", "am_haze_cool"),
    (0x39B6473A, "Haze (autumn)", "am_haze_au"),
    (0x3A274B89, "Taken Deal (mission)", "am_mission_takendeal"),
    (0x3A56B2B2, "Mixed Clouds (summer)", "am_mixed_su"),
    (0x3FD1FE72, "Heavy Showers 2 (autumn)", "am_heavyshowerb_au"),
    (0x4049FA3A, "Showers, Clearing (summer)", "am_shower_clear_su"),
    (0x414EA9A1, "Showers, Thin Clouds (summer)", "am_shower_thin_su"),
    (0x42E1B4E4, "Drizzle (winter)", "am_drizzle_w"),
    (0x4329EF95, "Overcast (autumn)", "am_overcast_au"),
    (0x437DDD7D, "Thunder and Lightning (autumn)", "am_thunder_lightning_au"),
    (0x43F7D610, "Scattered Clouds (autumn)", "am_scattered_clouds_au"),
    (0x45FE30AC, "Showers", "am_shower"),
    (0x4686F736, "Showers, Thin Clouds (autumn)", "am_shower_thin_au"),
    (0x48277893, "Tropical Storm (summer)", "am_tropical_storm_su"),
    (0x4965BB04, "Clear, Cool Nights (winter)", "am_clear_cooln_w"),
    (0x4C4EFB9C, "High Pressure (spring)", "am_highpressure_sp"),
    (0x4C624F34, "Scattered Clouds", "am_scattered_clouds"),
    (0x4C70F697, "Heavy Showers", "am_heavyshowera"),
    (0x504870D9, "Heavy Rain (autumn)", "am_heavyrain_au"),
    (0x510B3E60, "Confrontation (mission)", "am_mission_confront"),
    (0x5299CDA2, "Heavy Haze", "am_veryhaze"),
    (0x536616C0, "Patchy Mist (spring)", "am_patchymist_sp"),
    (0x53C9E2F1, "Rain (spring)", "am_rain_sp"),
    (0x552C0D4B, "Kidnap (mission)", "am_mission_kidnap"),
    (0x57F53C65, "Sunny", "am_sunny"),
    (0x58882776, "Heavy Showers (autumn)", "am_heavyshowera_au"),
    (0x5B0FC684, "Thunder and Lightning (summer)", "am_thunder_lightning_su"),
    (0x5C46EF51, "Sunny (spring)", "am_sunny_sp"),
    (0x5D5771EB, "Mixed Clouds (autumn)", "am_mixed_au"),
    (0x5EBC0DF0, "Overcast", "am_overcast"),
    (0x5F161BE1, "Heavy Showers 2", "am_heavyshowerb"),
    (0x5F207315, "Scattered Clouds, Cool (autumn)", "am_scattered_clouds_cool_au"),
    (0x5F2A5843, "Sea Fog (spring)", "am_seafog_sp"),
    (0x5FC97822, "Penthouse (mission)", "am_mission_penthouse"),
    (0x600EB461, "Misty", "am_misty"),
    (0x6014DE95, "High Pressure, Cool", "am_highpressure_cool"),
    (0x628E100A, "Steal the Safe (mission)", "am_mission_stealsafe"),
    (0x631A746F, "High Pressure", "am_highpressure"),
    (0x638B5A04, "Heavy Showers 2 (summer)", "am_heavyshowerb_su"),
    (0x649B7554, "Patchy Mist (winter)", "am_patchymist_w"),
    (0x65579A43, "Thunder", "am_thunder"),
    (0x6563BA05, "Thick Fog", "am_veryfoggy"),
    (0x666C0C6D, "Escort (mission)", "am_mission_escort"),
    (0x66A5C215, "High Pressure (autumn)", "am_highpressure_au"),
    (0x67523C6F, "Drizzle (summer)", "am_drizzle_su"),
    (0x675355EA, "Thick Fog (spring)", "am_veryfoggy_sp"),
    (0x69826357, "Heavy Showers (summer)", "am_heavyshowera_su"),
    (0x6C34436A, "Mixed Clouds (winter)", "am_mixed_w"),
    (0x73E28C8A, "Sunny (autumn)", "am_sunny_au"),
    (0x744768B7, "Cloudy", "am_clouds"),
    (0x748A55E2, "Drizzle (autumn)", "am_drizzle_au"),
    (0x75565573, "Misty (autumn)", "am_misty_au"),
    (0x770D508E, "Thunderstorm (summer)", "am_thunder_storm_su"),
    (0x7CA23E01, "Heavy Clouds (summer)", "am_mixed_heavy_su"),
    (0x7CB2C46A, "Confrontation 3 (mission)", "am_mission_confront03"),
    (0x7FD1ED76, "Drizzle (spring)", "am_drizzle_sp"),
    (0x8063D721, "Clear, Cool", "am_clear_cool"),
    (0x825BB78A, "Haze, Cool (summer)", "am_haze_cool_su"),
    (0x839EF13C, "Misty (winter)", "am_misty_w"),
    (0x84AFB8DC, "Scattered Clouds (winter)", "am_scattered_clouds_w"),
    (0x84FD42DC, "Thunder, Thick Clouds (summer)", "am_thunder_thick_su"),
    (0x8A190DDB, "Showers, Clearing (spring)", "am_shower_clear_sp"),
    (0x8A3BC54C, "Showers, Clearing (autumn)", "am_shower_clear_au"),
    (0x8AE060C5, "Confrontation 2 (mission)", "am_mission_confront02"),
    (0x8B0F7305, "Sea Fog (winter)", "am_seafog_w"),
    (0x8C065E51, "Cloudy (summer)", "am_clouds_su"),
    (0x8F5BD925, "Wheelchair (mission)", "am_mission_wheelchair"),
    (0x9033FF87, "Fog", "am_fog"),
    (0x92B2C984, "Showers, Thick Clouds (autumn)", "am_shower_thick_au"),
    (0x93874CE2, "High Pressure (winter)", "am_highpressure_w"),
    (0x939FDE02, "Sunny (summer)", "am_sunny_su"),
    (0x9837EAC2, "Sea Fog (autumn)", "am_seafog_au"),
    (0x99B2C992, "High Pressure, Cool Nights (spring)", "am_highpressure_cooln_sp"),
    (0x9B48E592, "Patchy Mist", "am_patchymist"),
    (0xA0730CC0, "Clear (autumn)", "am_clear_au"),
    (0xA12D089E, "Cloudy (spring)", "am_clouds_sp"),
    (0xA16949BE, "Scattered Clouds, Cool (summer)", "am_scattered_cool_clouds_su"),
    (0xA3B49346, "Heavy Clouds", "am_mixed_heavy"),
    (0xA710CC6B, "Scattered Clouds (spring)", "am_scattered_clouds_sp"),
    (0xA8ABA221, "Misty (spring)", "am_misty_sp"),
    (0xA981634B, "Cloudy (autumn)", "am_clouds_au"),
    (0xAAF11679, "Storm Clouds Building (autumn)", "am_convection_au"),
    (0xABF218CE, "Showers, Mixed Clouds (summer)", "am_shower_mixed_su"),
    (0xAEB5CE91, "Sea Fog", "am_seafog"),
    (0xB277204A, "Rain (summer)", "am_rain_su"),
    (0xB2AF5041, "Thick Fog (autumn)", "am_veryfoggy_au"),
    (0xB5DE659A, "Airport Finale (mission)", "am_mission_airportfinale"),
    (0xB6D609DB, "Clear (summer)", "am_clear_su"),
    (0xB6FBE7B4, "Heavy Clouds (autumn)", "am_mixed_heavy_au"),
    (0xBCA2F75C, "Bright Overcast", "am_overcast_bright"),
    (0xBDE8630A, "Keys Cookout (mission)", "am_mission_keyscookout"),
    (0xC08AA363, "Launch Party (mission)", "am_mission_launchparty"),
    (0xC1806B5A, "Storm Clouds Building (spring)", "am_convection_sp"),
    (0xC804E97E, "Showers, Heavy Clouds (summer)", "am_shower_mixedh_su"),
    (0xC8702166, "Fog (winter)", "am_fog_w"),
    (0xC989B7CA, "Heavy Rain", "am_heavyrain"),
    (0xC9FDCC1F, "Showers, Thick Clouds (summer)", "am_shower_thick_su"),
    (0xCAE7FD46, "Thunderstorm (autumn)", "am_thunder_storm_au"),
    (0xCC230BC1, "Bright Overcast (summer)", "am_overcast_bright_su"),
    (0xCE56F454, "Thunder (autumn)", "am_thunder_au"),
    (0xCF3A0F21, "Clear", "am_clear"),
    (0xCF40F840, "Thunder (summer)", "am_thunder_su"),
    (0xCFC8C858, "Heavy Haze (summer)", "am_veryhaze_su"),
    (0xD3219601, "Thunder and Lightning", "am_thunder_lightning"),
    (0xD544E88C, "Mixed Clouds (spring)", "am_mixed_sp"),
    (0xD7247F6A, "Showers, Mixed Clouds (autumn)", "am_shower_mixed_au"),
    (0xD8EB1714, "Storm Clouds Building (winter)", "am_convection_w"),
    (0xE20F6B29, "Thick Fog (winter)", "am_veryfoggy_w"),
    (0xE606165B, "Mixed Clouds", "am_mixed"),
    (0xE6BD6234, "Fog (autumn)", "am_fog_au"),
    (0xE7392360, "Clear (winter)", "am_clear_w"),
    (0xEB29AE48, "Mixed Clouds, Cool (summer)", "am_mixed_cool_su"),
    (0xEB89E1AB, "Bright Overcast (autumn)", "am_overcast_bright_au"),
    (0xF0D2DFEE, "Scattered Clouds (summer)", "am_scattered_clouds_su"),
    (0xF1444588, "High Pressure (summer)", "am_highpressure_su"),
    (0xF54C62EE, "Storm Clouds Building", "am_convection"),
    (0xF5D36C70, "Heavy Rain (summer)", "am_heavyrain_su"),
    (0xF9355365, "Haze (summer)", "am_haze_su"),
    (0xFA4D667F, "Thunderstorm", "am_thunder_storm"),
    (0xFB24BC2D, "Showers (spring)", "am_shower_sp"),
    (0xFFC32DA9, "Bright Overcast (winter)", "am_overcast_bright_w"),
    (0xFFD5D8B7, "Showers, Heavy Clouds (spring)", "am_shower_mixedh_sp"),
];

/// What a weather type is for: each has a page of its own in the weather preview.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Group {
    Winter,
    Spring,
    Summer,
    Autumn,
    Missions,
    /// None in its name. The game's schedule has such ones in Winter 1.
    NoSeason,
    /// The base types: no season's schedule has them.
    Basic,
}

/// A type's name ("Fog (winter) #56") without the season or "mission" in it, and what
/// it is for by that.
pub(crate) fn group(name: &str) -> (String, Group) {
    const IN: [(&str, Group); 5] = [
        (" (winter)", Group::Winter),
        (" (spring)", Group::Spring),
        (" (summer)", Group::Summer),
        (" (autumn)", Group::Autumn),
        (" (mission)", Group::Missions),
    ];
    let found = IN.iter().find(|g| name.contains(g.0));
    found.map_or_else(|| (name.to_owned(), Group::NoSeason), |g| (name.replace(g.0, ""), g.1))
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_hash_is_its_name() {
        for &(hash, _, code) in super::TYPE_NAMES {
            assert_eq!(crate::sky::joaat(code), hash, "{code}");
        }
    }

    #[test]
    fn a_name_says_what_a_type_is_for() {
        use super::{Group, group};
        assert_eq!(group("Clear, Cool (summer) #90"), ("Clear, Cool #90".to_owned(), Group::Summer));
        assert_eq!(group("High pressure (cloudy) #15"), ("High pressure (cloudy) #15".to_owned(), Group::NoSeason));
        // The names have it as their hashes' own do.
        for &(_, name, code) in super::TYPE_NAMES {
            let of = if code.starts_with("am_mission_") { Group::Missions } else {
                match code.rsplit('_').next() {
                    Some("w") => Group::Winter,
                    Some("sp") => Group::Spring,
                    Some("su") => Group::Summer,
                    Some("au") => Group::Autumn,
                    _ => Group::NoSeason,
                }
            };
            assert_eq!(group(name).1, of, "{code}");
        }
    }
}
