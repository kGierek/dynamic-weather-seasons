//! The pictures, by their names: the scenes at the left of the menu, the badges beside the title, and small drawings.

macro_rules! files {
    ($($name:literal),* $(,)?) => { &[$(($name, include_bytes!(concat!($name, ".png")))),*] };
}

pub(super) const FILES: &[(&str, &[u8])] = files![
    "sunny", "storm", "snow",
    "badge-sunny", "badge-cloud", "badge-fog", "badge-rain", "badge-storm", "badge-snow",
    "left", "right", "open-pink", "open-cyan", "open-white", "star-pink", "star-cyan", "star-white", "cross", "square", "ring", "disc",
];
