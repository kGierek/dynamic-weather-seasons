//! The names of the weather types (each type's own name hash, the first
//! field of its record), with which season or mission each is for. Taken
//! from what Kerosene writes to ViceHook.log (game build 1.0.2.1); every hash
//! is checked to be the joaat of its name.

pub(crate) const TYPE_NAMES: &[(u32, &str, &str)] = &[
    (0x03F7CF58, "Fog (spring)", "am_fog_sp"),
    (0x098EF45B, "Patchy Mist (autumn)", "am_patchymist_au"),
    (0x0B40AF36, "Tropical Storm (autumn)", "am_tropical_storm_au"),
    (0x12704DF4, "Thunder, Thick Clouds (autumn)", "am_thunder_thick_au"),
    (0x15E652CD, "Showers, Thin Clouds (spring)", "am_shower_thin_sp"),
    (0x194E77F6, "Clear, Cool (summer)", "am_clear_cool_su"),
    (0x1A537E25, "Drizzle", "am_drizzle"),
    (0x2392C7AC, "Hurricane (autumn)", "am_hurricane_au"),
    (0x29FEDF36, "Showers (winter)", "am_shower_w"),
    (0x2CEDDAA8, "Heavy Rain (spring)", "am_heavyrain_sp"),
    (0x2F55E2BE, "Rain", "am_rain"),
    (0x33001E02, "Showers, Thick Clouds (spring)", "am_shower_thick_sp"),
    (0x338D5A98, "Bright Overcast (spring)", "am_overcast_bright_sp"),
    (0x36B0AE4D, "Showers, Mixed Clouds (spring)", "am_shower_mixed_sp"),
    (0x3A274B89, "Taken Deal (mission)", "am_mission_takendeal"),
    (0x3A56B2B2, "Mixed Clouds (summer)", "am_mixed_su"),
    (0x42E1B4E4, "Drizzle (winter)", "am_drizzle_w"),
    (0x437DDD7D, "Thunder and Lightning (autumn)", "am_thunder_lightning_au"),
    (0x4C4EFB9C, "High Pressure (spring)", "am_highpressure_sp"),
    (0x510B3E60, "Confrontation (mission)", "am_mission_confront"),
    (0x536616C0, "Patchy Mist (spring)", "am_patchymist_sp"),
    (0x53C9E2F1, "Rain (spring)", "am_rain_sp"),
    (0x552C0D4B, "Kidnap (mission)", "am_mission_kidnap"),
    (0x5F2A5843, "Sea Fog (spring)", "am_seafog_sp"),
    (0x5FC97822, "Penthouse (mission)", "am_mission_penthouse"),
    (0x628E100A, "Steal the Safe (mission)", "am_mission_stealsafe"),
    (0x649B7554, "Patchy Mist (winter)", "am_patchymist_w"),
    (0x666C0C6D, "Escort (mission)", "am_mission_escort"),
    (0x675355EA, "Thick Fog (spring)", "am_veryfoggy_sp"),
    (0x75565573, "Misty (autumn)", "am_misty_au"),
    (0x7CB2C46A, "Confrontation 3 (mission)", "am_mission_confront03"),
    (0x7FD1ED76, "Drizzle (spring)", "am_drizzle_sp"),
    (0x825BB78A, "Haze, Cool (summer)", "am_haze_cool_su"),
    (0x8A190DDB, "Showers, Clearing (spring)", "am_shower_clear_sp"),
    (0x8AE060C5, "Confrontation 2 (mission)", "am_mission_confront02"),
    (0x8B0F7305, "Sea Fog (winter)", "am_seafog_w"),
    (0x8C065E51, "Cloudy (summer)", "am_clouds_su"),
    (0x8F5BD925, "Wheelchair (mission)", "am_mission_wheelchair"),
    (0x939FDE02, "Sunny (summer)", "am_sunny_su"),
    (0x9837EAC2, "Sea Fog (autumn)", "am_seafog_au"),
    (0x99B2C992, "High Pressure, Cool Nights (spring)", "am_highpressure_cooln_sp"),
    (0xA12D089E, "Cloudy (spring)", "am_clouds_sp"),
    (0xA16949BE, "Scattered Clouds, Cool (summer)", "am_scattered_cool_clouds_su"),
    (0xA8ABA221, "Misty (spring)", "am_misty_sp"),
    (0xAAF11679, "Storm Clouds Building (autumn)", "am_convection_au"),
    (0xB2AF5041, "Thick Fog (autumn)", "am_veryfoggy_au"),
    (0xB5DE659A, "Airport Finale (mission)", "am_mission_airportfinale"),
    (0xBDE8630A, "Keys Cookout (mission)", "am_mission_keyscookout"),
    (0xC08AA363, "Launch Party (mission)", "am_mission_launchparty"),
    (0xC1806B5A, "Storm Clouds Building (spring)", "am_convection_sp"),
    (0xC8702166, "Fog (winter)", "am_fog_w"),
    (0xC989B7CA, "Heavy Rain", "am_heavyrain"),
    (0xCAE7FD46, "Thunderstorm (autumn)", "am_thunder_storm_au"),
    (0xCFC8C858, "Heavy Haze (summer)", "am_veryhaze_su"),
    (0xD544E88C, "Mixed Clouds (spring)", "am_mixed_sp"),
    (0xD8EB1714, "Storm Clouds Building (winter)", "am_convection_w"),
    (0xE6BD6234, "Fog (autumn)", "am_fog_au"),
    (0xF0D2DFEE, "Scattered Clouds (summer)", "am_scattered_clouds_su"),
    (0xF9355365, "Haze (summer)", "am_haze_su"),
    (0xFB24BC2D, "Showers (spring)", "am_shower_sp"),
    (0xFFC32DA9, "Bright Overcast (winter)", "am_overcast_bright_w"),
    (0xFFD5D8B7, "Showers, Heavy Clouds (spring)", "am_shower_mixedh_sp"),
];

#[cfg(test)]
mod tests {
    #[test]
    fn every_hash_is_its_name() {
        for &(hash, _, code) in super::TYPE_NAMES {
            assert_eq!(crate::sky::joaat(code), hash, "{code}");
        }
    }
}
