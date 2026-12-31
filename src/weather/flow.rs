//! The "Weather flow" option: the weather goes along a map of its own instead of the title's
//! day patterns, from one weather only to one next to it.
//!
//! What it should be like is in two tables, [`NATURAL`] and [`EVENTFUL`]: how much of the time
//! each family of weathers has, by the time of year and the hour. The menu's choices change
//! these shares ([`Odds::new`]); when the weather goes on, and where to, follows from them
//! ([`Odds::leave`], [`Chain::next`]). The eventful weather goes in rounds instead, from a clear
//! sky to one thing and back ([`Chain::goes_round`]): its table says what that is. Nothing here
//! knows the title: reading a season's types and putting the weather on screen is `climate`'s part.

use std::ops::Range;

use crate::settings::{FlowStyle, Types};

/// What a weather is on the map.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Family {
    Clear,
    /// A few clouds, or haze.
    Few,
    /// Many clouds with blue sky between.
    Many,
    Overcast,
    /// Drizzle or showers.
    Shower,
    Rain,
    Storm,
    /// Fog and mist; the heavy haze where a season has none.
    Fog,
    /// Dry, with more wind than the season's others.
    Wind,
    /// Only by its own option.
    Hurricane,
}
use Family::*;

/// All but the hurricane. The first [`STEPS`] go from fair to foul, each next to the one before it.
pub(super) const ALL: [Family; 9] = [Clear, Few, Many, Overcast, Shower, Rain, Storm, Fog, Wind];
const N: usize = ALL.len();
const STEPS: usize = 7;
/// What fog and wind come from and go to.
const BESIDE: [(Family, [Family; 4]); 2] = [(Fog, [Clear, Few, Overcast, Shower]), (Wind, [Clear, Few, Many, Overcast])];
/// How easily it goes over to each and back: heavy rain and storms are short, fog and wind have
/// several beside them.
const EASE: [f32; N] = [1.0, 1.0, 1.0, 1.0, 1.2, 1.5, 2.5, 0.5, 0.5];
/// What stands in for a family that a season has no weather for: the first it has.
const NEAREST: [[Family; 3]; N] = [
    [Few, Many, Overcast],
    [Clear, Many, Overcast],
    [Few, Overcast, Clear],
    [Many, Few, Clear],
    [Rain, Overcast, Many],
    [Shower, Storm, Overcast],
    [Rain, Shower, Overcast],
    [Few, Overcast, Clear],
    [Many, Few, Clear],
];

/// Parts in 100 of the time for each of [`ALL`], at 0:00, 3:00, 6:00 and so on; in between it
/// goes over evenly. What comes out is near it, not exactly it. A column's sum need not be 100.
type Table = [[u8; 8]; N];

/// Winter is calm: fog in the morning, now and then a front. Spring and late autumn are dry
/// with more wind. In early summer showers after noon. In the rainy seasons clouds build up till
/// noon, most days there is a storm in the afternoon, and it clears in the evening.
const NATURAL: [Table; 4] = [
    // Winter 1 and 2.
    //0h  3   6   9  12  15  18  21
    [
        [48, 42, 32, 42, 40, 38, 46, 50], // clear
        [22, 20, 18, 24, 27, 28, 24, 22], // few clouds
        [8, 8, 8, 11, 14, 15, 11, 9],     // many clouds
        [7, 8, 9, 8, 8, 8, 8, 7],         // overcast
        [3, 3, 3, 3, 3, 3, 3, 3],         // drizzle, showers
        [2, 2, 2, 2, 2, 2, 2, 2],         // rain
        [1, 1, 1, 1, 1, 1, 1, 1],         // storm
        [6, 13, 22, 6, 1, 1, 2, 3],       // fog
        [3, 3, 3, 3, 4, 4, 3, 3],         // wind
    ],
    // Spring 1 and 2, Autumn 2.
    [
        [42, 40, 34, 38, 30, 26, 34, 42],
        [24, 22, 20, 26, 28, 26, 24, 24],
        [10, 9, 10, 14, 18, 18, 14, 11],
        [8, 8, 9, 8, 9, 10, 10, 8],
        [4, 4, 4, 4, 5, 7, 6, 4],
        [3, 3, 3, 3, 3, 5, 5, 3],
        [2, 1, 1, 1, 2, 5, 4, 2],
        [3, 8, 14, 4, 1, 1, 1, 2],
        [4, 4, 5, 5, 6, 6, 5, 4],
    ],
    // Summer 1.
    [
        [42, 42, 36, 34, 22, 14, 22, 36],
        [26, 24, 24, 30, 28, 20, 22, 26],
        [9, 9, 10, 16, 24, 22, 18, 12],
        [7, 7, 7, 7, 10, 13, 12, 8],
        [5, 5, 5, 5, 8, 14, 12, 7],
        [4, 4, 3, 3, 5, 11, 10, 5],
        [2, 1, 1, 1, 3, 13, 10, 4],
        [2, 6, 11, 4, 0, 0, 0, 1],
        [3, 3, 3, 3, 4, 4, 3, 3],
    ],
    // Summer 2 and Autumn 1.
    [
        [36, 38, 32, 28, 14, 6, 12, 26],
        [26, 24, 24, 30, 26, 12, 16, 24],
        [10, 9, 10, 18, 28, 20, 18, 14],
        [8, 7, 8, 8, 12, 14, 14, 10],
        [6, 5, 5, 5, 10, 17, 15, 9],
        [5, 4, 3, 3, 6, 15, 13, 7],
        [2, 1, 1, 1, 3, 16, 13, 5],
        [2, 6, 12, 4, 0, 0, 0, 1],
        [2, 2, 2, 2, 3, 3, 2, 2],
    ],
];

/// A clear sky is rare and short, and there is more of all the rest at every hour. But it is no wetter than the
/// other: a rain comes about once a day, or it would seem to rain all the time.
const EVENTFUL: [Table; 4] = [
    [
        [12, 9, 7, 11, 13, 13, 12, 12],
        [14, 11, 9, 14, 17, 17, 15, 14],
        [20, 18, 17, 24, 28, 27, 24, 21],
        [19, 18, 17, 17, 17, 18, 19, 19],
        [8, 8, 8, 7, 7, 7, 8, 8],
        [5, 5, 5, 4, 4, 4, 4, 5],
        [1, 1, 1, 1, 1, 2, 2, 1],
        [11, 22, 32, 10, 3, 3, 6, 8],
        [8, 7, 6, 12, 12, 11, 9, 8],
    ],
    [
        [11, 9, 8, 11, 10, 9, 10, 11],
        [14, 12, 10, 16, 16, 14, 14, 14],
        [21, 20, 19, 26, 29, 24, 22, 21],
        [19, 18, 16, 16, 17, 18, 18, 19],
        [9, 8, 7, 6, 7, 10, 10, 9],
        [5, 4, 4, 4, 5, 6, 7, 5],
        [2, 1, 1, 1, 2, 4, 3, 2],
        [8, 17, 26, 8, 2, 2, 2, 5],
        [8, 7, 7, 12, 13, 12, 9, 8],
    ],
    [
        [12, 11, 10, 11, 8, 6, 8, 12],
        [15, 14, 14, 18, 16, 12, 13, 14],
        [23, 23, 21, 29, 32, 24, 21, 21],
        [18, 16, 15, 15, 17, 18, 17, 17],
        [8, 8, 7, 7, 8, 12, 11, 10],
        [5, 4, 4, 4, 4, 7, 8, 6],
        [2, 2, 1, 2, 3, 6, 6, 4],
        [7, 14, 21, 7, 1, 1, 1, 4],
        [7, 6, 6, 9, 9, 7, 6, 6],
    ],
    [
        [11, 11, 9, 10, 6, 4, 6, 11],
        [15, 15, 14, 18, 14, 9, 11, 14],
        [24, 24, 21, 31, 32, 21, 20, 21],
        [17, 15, 15, 15, 18, 17, 16, 17],
        [8, 8, 7, 6, 8, 13, 11, 10],
        [5, 5, 4, 4, 5, 8, 9, 7],
        [3, 2, 1, 2, 4, 9, 8, 4],
        [5, 12, 20, 6, 1, 1, 1, 4],
        [5, 5, 5, 8, 7, 5, 4, 5],
    ],
];

/// For a shower, a rain and a storm: how often a rain gets that bad and no worse, against the share of each, and how
/// long it stays so then (hours, more or less). And each step up to that and back down.
const WORST: [f32; 3] = [1.0, 1.3, 1.8];
const AT_WORST: [f32; 3] = [1.0, 1.2, 1.0];
const ON_THE_WAY: f32 = 0.3;

/// How long what a clear sky goes to is on in a round, in minutes of play: from, to and how often. That is from when it is
/// half there until it is half gone. So one rain is over soon and another one lasts for half an hour.
type Lasts = [(f32, f32, f32)];
/// Drizzle and rain; showers and heavy rain, which are brief; a storm; fog and wind.
const STEADY: &Lasts = &[(4.0, 7.0, 0.25), (8.0, 15.0, 0.45), (16.0, 30.0, 0.25), (30.0, 40.0, 0.05)];
const SHOWERS: &Lasts = &[(3.0, 8.0, 0.8), (8.0, 15.0, 0.2)];
const DOWNPOURS: &Lasts = &[(4.0, 12.0, 0.8), (12.0, 20.0, 0.2)];
const STORMS: &Lasts = &[(5.0, 15.0, 0.8), (15.0, 25.0, 0.2)];
const DRY_ONES: &Lasts = &[(5.0, 15.0, 0.8), (15.0, 30.0, 0.2)];
/// So many of these an hour on the title's clock takes, about, with the day as long as it has it.
const HOUR_TAKES: f32 = 5.7;
/// How often a rain goes over into another one, and how often at the most, one after the other; how long each of these is,
/// against one by itself; and how long it rains at the most in all (minutes).
const RAINS_ON: f32 = 1.0 / 3.0;
const RAINS_ON_MOST: u8 = 2;
const RAINS_ON_FOR: f32 = 0.6;
const RAINS_AT_MOST: f32 = 40.0;
/// Which one a shower, a rain and a storm go over into then. (Of its own kind another weather, where there is one.)
const RAINS_ON_AS: [[f32; 3]; 3] = [[0.15, 0.6, 0.25], [0.35, 0.4, 0.25], [0.35, 0.55, 0.1]];

/// The length that `roll` (0.0 to 1.0) draws (minutes).
fn drawn(lasts: &Lasts, roll: f32) -> f32 {
    let mut left = roll;
    for &(from, to, often) in lasts {
        if left < often {
            return from + (to - from) * left / often;
        }
        left -= often;
    }
    lasts.last().map_or(0.0, |l| l.1)
}

/// How much the sun helps to dry the ground by day in the weather type of that name, from 0.0 to 1.0. What the menu calls Sunny
/// has the most, then Clear and High pressure, then Scattered clouds and Clouds; any other weather has none of it. (Storm
/// clouds that build up are scattered ones in the menu.)
pub(super) fn sun_dries(name: &str) -> f32 {
    let name = name.strip_prefix("am_").unwrap_or(name);
    const BY_NAME: [(f32, &[&str]); 3] = [(1.0, &["sunny", "extrasunny"]), (0.75, &["clear", "highpressure"]), (0.5, &["scattered", "convection", "cloud"])];
    BY_NAME.iter().find(|by| by.1.iter().any(|n| name.starts_with(n))).map_or(0.0, |by| by.0)
}

/// Whether the weather type of that name is a brief rain.
pub(super) fn is_brief(name: &str) -> bool {
    let name = name.strip_prefix("am_").unwrap_or(name);
    ["shower", "heavy"].iter().any(|n| name.starts_with(n))
}

/// How long each of [`ALL`] is on in a round, once it is fully there: the least and the most (hours). What a clear sky goes
/// to lasts as [`Lasts`] has it: this says how often each comes ([`Odds::event`]).
const STAYS: [[f32; 2]; N] = [
    [1.0, 2.5], // clear
    [1.0, 2.0],
    [1.0, 2.0],
    [1.0, 2.0],  // overcast
    [0.75, 1.5], // showers
    [1.0, 2.5],
    [0.75, 1.75], // storm
    [1.0, 2.0],
    [1.0, 2.0],
];
/// In a round: how often it gets overcast before the rain that comes out of many clouds, how much less a rain or a
/// storm is what it goes to than the table has it, and how soon each comes after the clear sky (hours).
const OVERCAST_FIRST: f32 = 0.7;
const WET_LESS: f32 = 0.6;
const COMES_AFTER: [f32; 2] = [1.0, 3.5];

/// Which of a style's tables season `rank` goes by.
const TIME_OF_YEAR: [usize; 8] = [0, 0, 1, 1, 2, 3, 3, 1];

/// The longest one weather stays (hours, for [`ALL`]).
fn longest(style: FlowStyle) -> [i64; N] {
    match style {
        FlowStyle::Natural => [9, 7, 5, 6, 4, 5, 4, 6, 6],
        FlowStyle::Eventful => [2, 3, 3, 4, 3, 4, 4, 4, 4],
    }
}

/// How often an hour two families go over to each other that both have what they should
/// (of the time of the rarer one).
fn lively(style: FlowStyle) -> f32 {
    match style {
        FlowStyle::Natural => 0.2,
        FlowStyle::Eventful => 0.14,
    }
}

fn wet_season(rank: usize) -> bool {
    rank == 5 || rank == 6
}

fn wet(f: usize) -> bool {
    (Shower as usize..=Storm as usize).contains(&f)
}

/// The family of a weather type by its name in the title's files ("am_shower_thin_su", or
/// "shower" for a base type). `None` for those that are no weather of the free roam.
pub(super) fn family(name: &str) -> Option<Family> {
    let name = name.strip_prefix("am_").unwrap_or(name);
    // In this order: "veryhaze" is no haze, "heavyshower" no shower.
    const BY_NAME: [(Family, &[&str]); 9] = [
        (Fog, &["veryhaze", "veryfog", "fog", "mist", "patchymist", "seafog"]),
        (Clear, &["clear", "sunny", "extrasunny", "highpressure"]),
        (Few, &["scattered", "haze"]),
        (Many, &["mixed", "convection"]),
        (Overcast, &["overcast", "cloud"]),
        (Rain, &["rain", "heavy"]),
        (Shower, &["shower", "drizzle"]),
        (Storm, &["thunder", "tropical"]),
        (Hurricane, &["hurricane"]),
    ];
    BY_NAME.iter().find(|f| f.1.iter().any(|n| name.starts_with(n))).map(|f| f.0)
}

/// The weather types a season has for each family, each with how much of the day (all the days of
/// the season's pattern together) the title has it on in each eighth of the day.
#[derive(Clone, Default, Debug, PartialEq)]
pub(super) struct Season(Vec<(Family, i32, [f32; 8])>);

/// A wind from this on (m/s) can be the windy weather, if the season's others have this much less.
const WINDY: f32 = 8.0;
const WINDIER: f32 = 1.25;

impl Season {
    /// The title has `ty` on from `from` to `to` (0 to 1) on one of the days, which counts for `weight`.
    pub(super) fn add(&mut self, family: Family, ty: i32, from: f32, to: f32, weight: f32) {
        let at = self.0.iter().position(|t| t.1 == ty).unwrap_or_else(|| {
            self.0.push((family, ty, [0.0; 8]));
            self.0.len() - 1
        });
        for (k, part) in self.0[at].2.iter_mut().enumerate() {
            let (a, b) = (k as f32 / 8.0, (k + 1) as f32 / 8.0);
            *part += (to.min(b) - from.max(a)).max(0.0) * weight;
        }
    }

    /// `ty` alone stands for `family`.
    pub(super) fn only(&mut self, family: Family, ty: i32) {
        self.0.retain(|t| t.0 != family);
        self.0.push((family, ty, [1.0; 8]));
    }

    /// The dry types with clearly more wind than the others are the windy weather. A family's
    /// last type stays there as well.
    pub(super) fn find_wind(&mut self, wind: impl Fn(i32) -> f32) {
        let dry = |f: Family| (f as usize) <= Overcast as usize;
        let on = |t: &(Family, i32, [f32; 8])| t.2.iter().sum::<f32>() + 0.01;
        let (mut sum, mut all) = (0.0, 0.0);
        for t in self.0.iter().filter(|t| dry(t.0)) {
            sum += wind(t.1) * on(t);
            all += on(t);
        }
        for i in 0..self.0.len() {
            let t = self.0[i];
            if dry(t.0) && wind(t.1) >= WINDY.max(sum / all * WINDIER) {
                if self.0.iter().filter(|o| o.0 == t.0).count() > 1 {
                    self.0[i].0 = Wind;
                } else {
                    self.0.push((Wind, t.1, t.2));
                }
            }
        }
    }

    pub(super) fn has(&self) -> [bool; N] {
        std::array::from_fn(|f| self.0.iter().any(|t| t.0 == ALL[f]))
    }

    /// What `ty` is in this season, if it has it.
    pub(super) fn family_of(&self, ty: i32) -> Option<Family> {
        self.0.iter().find(|t| t.1 == ty).map(|t| t.0)
    }

    pub(super) fn types(&self, family: Family) -> impl Iterator<Item = i32> {
        self.0.iter().filter(move |t| t.0 == family).map(|t| t.1)
    }

    pub(super) fn all(&self) -> impl Iterator<Item = i32> {
        self.0.iter().map(|t| t.1)
    }

    /// A type for `family` coming at in-game second `at`: rather one the title has on at that
    /// time of the day, and not `but` if there is another. `roll`: 0.0 to 1.0.
    pub(super) fn pick(&self, family: Family, at: i64, but: i32, roll: f32) -> Option<i32> {
        // It is there an hour later.
        let k = (at + HOUR).rem_euclid(24 * HOUR) / (3 * HOUR);
        let of = |but: Option<i32>| self.0.iter().filter(move |t| t.0 == family && Some(t.1) != but).map(|t| (t.1, t.2[k as usize] + t.2.iter().sum::<f32>() / 40.0 + 1e-4));
        let but = of(Some(but)).next().map(|_| but);
        let mut x = roll * of(but).map(|t| t.1).sum::<f32>();
        of(but).find(|t| { x -= t.1; x <= 0.0 }).or_else(|| of(but).last()).map(|t| t.0)
    }
}

/// What the flow goes by in one season, with the menu's choices.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Odds {
    style: FlowStyle,
    /// The part of the time each family has at each full hour.
    shares: [[f32; N]; 24],
    /// The families that come at all. The others are left out: what was next to them is next to
    /// each other.
    there: [bool; N],
    /// What is next to what and how easily it goes over: from fair to foul, then fog and wind.
    links: Vec<(usize, usize, f32)>,
    /// The menu wants this much of these: they may stay longer than usual.
    set: [bool; N],
    /// How many times longer each wet weather lasts.
    wet_length: f32,
    /// The menu has a share for rain or storms: then these last as long as that takes ([`Chain::rain_goes_on`]).
    wet_set: bool,
    /// After rain mostly no new one for so many hours (winter in the Florida overhaul).
    pause: Option<i64>,
    /// It goes in rounds ([`Chain::goes_round`]). Not with shares that the menu wants: these take what they take.
    rounds: bool,
    /// How often it gets overcast there on the way.
    overcast_first: f32,
    /// How many times as long as [`CHANGE`] has it a change takes.
    slower: f32,
}

impl Odds {
    /// For season `rank`, which `has` weather for these families. With those of `every` season it rains as much as ever
    /// in this one, but as badly as where it rains most.
    pub(super) fn new(style: FlowStyle, rank: usize, menu: Types, wet_length: f32, has: [bool; N], every: bool) -> Self {
        let tables = match style {
            FlowStyle::Natural => &NATURAL,
            FlowStyle::Eventful => &EVENTFUL,
        };
        let table = tables[TIME_OF_YEAR[rank & 7]];
        let sum = |of: &[u8]| of.iter().map(|&v| f32::from(v)).sum::<f32>();
        let bad: [f32; N] = std::array::from_fn(|f| if wet(f) { sum(&tables[3][f]) } else { 0.0 });
        let part = |f: usize, k: usize| match (every && wet(f)).then(|| bad[f] / bad.iter().sum::<f32>()) {
            Some(of) => (Shower as usize..=Storm as usize).map(|w| f32::from(table[w][k])).sum::<f32>() * of,
            None => f32::from(table[f][k]),
        };
        // The menu's share of rain where it applies; else the dry seasons' rain is scaled.
        let rain = menu.rain.filter(|_| !menu.rain_wet_season || wet_season(rank));
        let dry_rain = menu.dry_rain.filter(|_| rain.is_none() && menu.florida && !wet_season(rank)).unwrap_or(100);
        let scale = |f: usize| match ALL[f] {
            Shower | Rain => dry_rain as f32 / 100.0,
            Fog if menu.less_fog => 0.5,
            Overcast if menu.less_clouds => 0.5,
            _ => 1.0,
        };
        let mut shares = [[0.0; N]; 24];
        for (hour, row) in shares.iter_mut().enumerate() {
            for f in 0..N {
                let [a, b] = [part(f, hour / 3), part(f, (hour / 3 + 1) % 8)];
                let part = (a + (b - a) * (hour % 3) as f32 / 3.0) * scale(f);
                let to = if has[f] { Some(f) } else { NEAREST[f].iter().map(|&n| n as usize).find(|&n| has[n]) };
                if let Some(to) = to {
                    row[to] += part;
                }
            }
        }
        let wanted: [(&[Family], Option<u32>); 4] = [(&[Storm], menu.storms), (&[Shower, Rain], rain), (&[Fog], menu.fog), (&[Overcast], menu.clouds)];
        share_out(&mut shares, &wanted, has);
        let set = std::array::from_fn(|f| wanted.iter().any(|w| w.1.is_some() && w.0.contains(&ALL[f])));
        let there: [bool; N] = std::array::from_fn(|f| shares.iter().map(|row| row[f]).sum::<f32>() > 0.01);
        let steps: Vec<usize> = (0..STEPS).filter(|&f| there[f]).collect();
        let mut links: Vec<(usize, usize, f32)> = steps.windows(2).map(|s| (s[0], s[1], EASE[s[1]])).collect();
        for (f, beside) in BESIDE.map(|(f, beside)| (f as usize, beside.map(|b| b as usize))) {
            let near: Vec<usize> = beside.into_iter().filter(|&b| there[b]).collect();
            // None of these comes: beside all that do.
            let near = if near.is_empty() { (0..f).filter(|&b| there[b]).collect() } else { near };
            links.extend(near.into_iter().filter(|_| there[f]).map(|b| (b, f, EASE[f])));
        }
        if style == FlowStyle::Eventful {
            links.iter_mut().filter(|l| l.0 == Clear as usize).for_each(|l| l.2 *= 3.0);
            links.iter_mut().filter(|l| wet(l.1)).for_each(|l| l.2 *= 1.25);
        }
        let florida_winter = style == FlowStyle::Natural && menu.florida && rank < 2 && rain.is_none() && dry_rain > 0;
        let wet_set = menu.storms.is_some() || rain.is_some();
        let rounds = style == FlowStyle::Eventful && wanted.iter().all(|w| w.1.is_none());
        let overcast_first = OVERCAST_FIRST * if menu.less_clouds { 0.5 } else { 1.0 };
        let pause = florida_winter.then(|| 48 * 100 / i64::from(dry_rain));
        Self { style, shares, there, links, set, wet_length, wet_set, pause, rounds, overcast_first, slower: 1.0 }
    }

    /// The same with changes that take so many times as long.
    pub(super) fn slowly(self, slower: f32) -> Self {
        Self { slower, ..self }
    }

    /// How much longer a change takes for that, on the whole, where `slow` is what it takes at the most without it: a weather is fully there for that much less, and so on for as
    /// long as with quick changes, from when it is half there until it is half gone.
    fn longer(&self, slow: i64) -> f32 {
        (CHANGE[0] + slow) as f32 / 2.0 * (self.slower - 1.0)
    }

    /// The shares at `hour`, none quite 0.
    fn at(&self, hour: f32) -> [f32; N] {
        let hour = hour.rem_euclid(24.0);
        let (a, b, p) = (hour as usize % 24, (hour as usize + 1) % 24, hour.fract());
        std::array::from_fn(|f| (self.shares[a][f] * (1.0 - p) + self.shares[b][f] * p).max(0.002))
    }

    /// How often an hour the weather goes on from `at` to each of the others, at `hour`. `came`:
    /// where it was before.
    fn leave(&self, at: usize, came: usize, hour: f32) -> [f32; N] {
        let (now, before, after) = (self.at(hour), self.at(hour - 0.5), self.at(hour + 0.5));
        let rarer = |a: usize, b: usize| now[a].min(now[b]);
        // What goes over from `at`, in parts of all the time in an hour.
        let mut out = [0.0f32; N];
        let mut goes = |a: usize, b: usize, part: f32| {
            if a == at && part > 0.0 {
                out[b] += part;
            } else if b == at && part < 0.0 {
                out[a] -= part;
            }
        };
        // What each family needs more at this hour of the day. Fog and wind get it from all beside
        // them,
        let mut need: [f32; N] = std::array::from_fn(|f| if self.there[f] { after[f] - before[f] } else { 0.0 });
        for f in STEPS..N {
            let beside = || self.links.iter().filter(move |l| l.1 == f).map(|l| l.0);
            let all: f32 = beside().map(|b| rarer(b, f)).sum();
            for b in beside() {
                let part = need[f] * rarer(b, f) / all;
                goes(b, f, part);
                need[b] += part;
            }
        }
        // the others step by step: what the fairer ones have too much goes on to the next one.
        let mut much = 0.0;
        for &(a, b, _) in self.links.iter().filter(|l| l.1 < STEPS) {
            much -= need[a];
            goes(a, b, much);
        }
        // And as much both ways, or nothing would happen where the hours are alike.
        let mut both = [0.0; N];
        for &(a, b, ease) in self.links.iter().filter(|l| l.0 == at || l.1 == at) {
            both[if a == at { b } else { a }] = ease * lively(self.style) * rarer(a, b);
        }
        let all: f32 = out.iter().chain(&both).sum();
        // Not back to where it was if there is enough ahead: so it goes on to something instead of
        // to and fro. Less so where the hour has it going anyway.
        let (others, going) = (both.iter().sum::<f32>() - both[came], out.iter().sum::<f32>());
        let ahead = others + both[came];
        both[came] = (both[came] - others * ahead / (ahead + 2.0 * going).max(1e-9)).max(0.0);
        let left: f32 = out.iter().chain(&both).sum();
        let often = all / left.max(1e-9) / now[at] / if wet(at) { self.wet_length } else { 1.0 };
        std::array::from_fn(|f| (out[f] + both[f]) * often)
    }

    /// Whether `f` frees the way to the next clear sky ([`FlowStyle::Eventful`]).
    fn is_event(&self, f: Family) -> bool {
        let comes = |e: usize| self.there[e];
        match (Shower as usize..N).any(comes) {
            true => f as usize >= Shower as usize,
            // All switched off: the foulest there is.
            false => (0..STEPS).rev().find(|&s| comes(s)) == Some(f as usize),
        }
    }

    /// Whether it goes in rounds.
    pub(super) fn rounds(&self) -> bool {
        self.rounds
    }

    /// What a round goes to from a clear sky: a rain, a storm, fog or wind, each as often as its time takes. Where it
    /// never rains, the greyest sky there is, too. `hours`: when fog or wind would be there, and when a rain. Not `but`,
    /// if there is another. `roll`: 0.0 to 1.0.
    fn event(&self, hours: [f32; 2], but: Option<usize>, roll: f32) -> usize {
        let there = |&f: &usize| self.there[f];
        let mut some: Vec<usize> = (Shower as usize..N).filter(there).collect();
        if !some.iter().any(|&f| wet(f)) {
            some.extend((0..=Overcast as usize).rev().find(there));
        }
        if some.len() > 1 {
            some.retain(|&f| Some(f) != but);
        }
        let of = |f: usize| {
            let takes = (STAYS[f][0] + STAYS[f][1]) / 2.0 + (CHANGE[0] + CHANGE[1]) as f32 / 2.0 / HOUR as f32;
            self.at(hours[usize::from(wet(f))])[f] / takes * if wet(f) { WET_LESS } else { 1.0 }
        };
        let mut x = roll * some.iter().map(|&f| of(f)).sum::<f32>();
        some.iter().copied().find(|&f| { x -= of(f); x <= 0.0 }).or(some.last().copied()).unwrap_or(0)
    }

    /// A family for second `at` by chance alone. `roll`: 0.0 to 1.0.
    pub(super) fn draw(&self, at: i64, roll: f32) -> Family {
        let shares = self.at(hour_of(at));
        let comes = || (0..N).filter(|&f| self.there[f]);
        let mut x = roll * comes().map(|f| shares[f]).sum::<f32>();
        ALL[comes().find(|&f| { x -= shares[f]; x <= 0.0 }).or_else(|| comes().last()).unwrap_or(0)]
    }

    /// `f`, or what comes nearest to it of those there are.
    pub(super) fn at_hand(&self, f: Family) -> Family {
        let step = |f: usize| if f < STEPS { f } else { Few as usize };
        let near = |&o: &usize| (o != f as usize, step(o).abs_diff(step(f as usize)), o);
        (0..N).filter(|&o| self.there[o]).min_by_key(near).map_or(Clear, |o| ALL[o])
    }
}

/// Changes `shares` so that over the day these families have these parts in 100 of the time, more
/// at the hours that had more, and the others the rest. More than 100 in all is shared out.
fn share_out(shares: &mut [[f32; N]; 24], wanted: &[(&[Family], Option<u32>); 4], has: [bool; N]) {
    let mut groups: Vec<(Vec<usize>, f32)> = Vec::new();
    for (of, part) in wanted {
        let of: Vec<usize> = of.iter().map(|&f| f as usize).filter(|&f| has[f]).collect();
        if let Some(part) = part.filter(|_| !of.is_empty()) {
            groups.push((of, part as f32));
        }
    }
    let chosen = !groups.is_empty();
    let sum: f32 = groups.iter().map(|g| g.1).sum();
    let rest = (0..N).filter(|f| !groups.iter().any(|g| g.0.contains(f))).collect();
    groups.push((rest, (100.0 - sum).max(0.0)));
    for (of, part) in groups.iter_mut().filter(|_| chosen) {
        *part /= sum.max(100.0);
        // At an hour with none of it, a large share could not be reached.
        for row in shares.iter_mut().filter(|_| *part > 0.0) {
            of.iter().filter(|&&f| has[f]).for_each(|&f| row[f] = row[f].max(0.3));
        }
    }
    for round in 0..80 {
        for row in shares.iter_mut() {
            let all: f32 = row.iter().sum();
            row.iter_mut().for_each(|v| *v /= all.max(1e-6));
        }
        for (of, part) in groups.iter().filter(|_| chosen && round < 79) {
            let has: f32 = shares.iter().flat_map(|row| of.iter().map(|&f| row[f])).sum::<f32>() / 24.0;
            for row in shares.iter_mut() {
                of.iter().for_each(|&f| row[f] *= part / has.max(1e-6));
            }
        }
    }
}

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
/// How often it is seen whether the weather goes on (in-game seconds, as all here).
const LOOK: i64 = 10 * MINUTE;
/// How long a change takes: the least where the weather is on its way to something, and the most. To a rain and away from
/// it in a round, the most.
const CHANGE: [i64; 2] = [30 * MINUTE, 60 * MINUTE];
const RAIN_CHANGES: i64 = 40 * MINUTE;
/// In the game changes take so many times as long, so that clouds, rain and fog come and go slowly ([`Odds::slowly`]).
pub(super) const SLOWER: f32 = 2.0;
/// Before that nothing new begins.
const SETTLE: i64 = 20 * MINUTE;
/// A change and settling, in hours, with changes so many times as long: what a weather lasts at the least.
fn least(slower: f32) -> f32 {
    ((CHANGE[0] + CHANGE[1]) as f32 * slower + 2.0 * SETTLE as f32) / 2.0 / HOUR as f32
}
/// So much of a longer jump of the clock is gone through.
const CATCH_UP: i64 = 48 * HOUR;

fn hour_of(at: i64) -> f32 {
    at.rem_euclid(24 * HOUR) as f32 / HOUR as f32
}

/// A change comes on and ends over so much of its time each, and goes on evenly in between. Clouds grow the most while it is half done: with a middle much quicker than the rest
/// they would fill the sky all at once.
const EASES: f32 = 0.2;

/// How much of a change is done after so much of its time (0.0 to 1.0).
fn eased(p: f32) -> f32 {
    let near = p.min(1.0 - p).max(0.0);
    let done = if near < EASES { near * near / (2.0 * EASES) } else { near - EASES / 2.0 } / (1.0 - EASES);
    if p < 0.5 { done } else { 1.0 - done }
}

/// The other way round: after how much of its time so much is done.
fn when(done: f32) -> f32 {
    let near = done.min(1.0 - done).max(0.0) * (1.0 - EASES);
    let p = if near < EASES / 2.0 { (near * 2.0 * EASES).sqrt() } else { near + EASES / 2.0 };
    if done < 0.5 { p } else { 1.0 - p }
}

/// How long the day and the night last in the menu, against the usual. The rounds go by the minutes somebody plays: a
/// [`Chain`] has its own hours, which are the clock's at the usual pace. By the clock a rain would last half an hour with
/// a day of 400%, and with one of 50% two minutes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Pace {
    day: f64,
    night: f64,
}

impl Pace {
    /// The clock's own.
    pub(super) const CLOCK: Self = Self { day: 1.0, night: 1.0 };
    /// From when to when it is day (seconds).
    const LIGHT: [f64; 2] = [6.0 * HOUR as f64, 20.0 * HOUR as f64];
    const WHOLE: f64 = 24.0 * HOUR as f64;

    pub(super) fn new((day, night): (f32, f32)) -> Self {
        Self { day: f64::from(day.clamp(0.1, 100.0)), night: f64::from(night.clamp(0.1, 100.0)) }
    }

    /// A whole day.
    fn whole(self) -> f64 {
        let light = Self::LIGHT[1] - Self::LIGHT[0];
        light * self.day + (Self::WHOLE - light) * self.night
    }

    /// The chain's second at the clock's.
    fn of(self, clock: i64) -> i64 {
        let (days, s) = (clock.div_euclid(24 * HOUR), clock.rem_euclid(24 * HOUR) as f64);
        let light = (s.min(Self::LIGHT[1]) - Self::LIGHT[0]).max(0.0);
        (days as f64 * self.whole() + light * self.day + (s - light) * self.night).round() as i64
    }

    /// The clock's second at the chain's.
    fn clock(self, own: i64) -> i64 {
        let days = (own as f64 / self.whole()).floor();
        let s = own as f64 - days * self.whole();
        let [dawn, dusk] = [Self::LIGHT[0] * self.night, Self::LIGHT[0] * self.night + (Self::LIGHT[1] - Self::LIGHT[0]) * self.day];
        let s = match s {
            _ if s < dawn => s / self.night,
            _ if s < dusk => Self::LIGHT[0] + (s - dawn) / self.day,
            _ => Self::LIGHT[1] + (s - dusk) / self.night,
        };
        days as i64 * 24 * HOUR + s.round() as i64
    }
}

/// A change that begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Change {
    pub from: Family,
    pub to: Family,
    /// When (seconds since 1970, in the game), how long it takes, and how long `from` was fully there.
    pub at: i64,
    pub len: i64,
    pub held: i64,
}

/// Where the weather is on the map.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Chain {
    /// All its times are its own, which go by this. It is told the clock's, and tells the clock's.
    pace: Pace,
    /// The last change, over after `start + len`.
    from: Family,
    to: Family,
    start: i64,
    len: i64,
    /// What is on is not one of this season's types.
    foreign: bool,
    look: i64,
    /// Since the last clear sky there was something ([`Odds::is_event`]).
    event: bool,
    /// When the change away from what was wet last began, and when it was over.
    wet: Option<[i64; 2]>,
    /// How bad the rain gets that is on (one of [`ALL`]), and whether it has been that bad and lets up now.
    worst: usize,
    lets_up: bool,
    /// What this round goes to (one of [`ALL`]), once that is known.
    toward: Option<usize>,
    /// What is on is a brief rain ([`is_brief`]).
    brief: bool,
    /// How many rains came before the one that is on without a dry weather between them, and for how long it rained
    /// then (minutes).
    rains: u8,
    rained: f32,
    /// Grows from 0 as [`Odds::leave`] says; at `bar` the weather goes on.
    ripe: f32,
    bar: f32,
    dice: u64,
}

impl Chain {
    /// The weather goes over from the one to the other and is `done` (0.0 to 1.0) of the way.
    pub(super) fn begin(from: Family, to: Family, done: f32, now: i64, seed: u64) -> Self {
        let len = (CHANGE[0] + CHANGE[1]) / 2;
        // How far in time that is.
        let start = now - (when(done) * len as f32).ceil() as i64;
        let mut new = Self { pace: Pace::CLOCK, from, to, start, len, foreign: false, look: now, event: to != Clear, wet: None, worst: to as usize, lets_up: wet(from as usize) && from as usize > to as usize, toward: None, brief: false, rains: 0, rained: 0.0, ripe: 0.0, bar: 1.0, dice: seed | 1 };
        // Not quite random at first.
        (0..8).for_each(|_| _ = new.roll());
        new.bar = new.how_long();
        new
    }

    pub(super) fn to(&self) -> Family {
        self.to
    }

    /// In how long it looks again whether it goes on (s of its own time).
    #[cfg(test)]
    pub(super) fn waits(&self, now: i64) -> i64 {
        self.look - self.pace.of(now)
    }

    /// It goes at that pace from `now` on, from where it is.
    pub(super) fn set_pace(&mut self, pace: Pace, now: i64) {
        self.put_off(pace.of(now) - self.pace.of(now));
        self.pace = pace;
    }

    /// The clock was set from `was` to `now`: it goes on from there as it would have.
    pub(super) fn set_clock(&mut self, was: i64, now: i64) {
        self.put_off(self.pace.of(now) - self.pace.of(was));
    }

    /// All that it has or looks for comes so much later.
    fn put_off(&mut self, by: i64) {
        self.start += by;
        self.look += by;
        self.wet = self.wet.map(|w| w.map(|at| at + by));
    }

    /// When the last change began.
    pub(super) fn began(&self) -> i64 {
        self.pace.clock(self.start)
    }

    /// How far the last change is, slowly at both ends.
    pub(super) fn done(&self, now: i64) -> f32 {
        eased((self.pace.of(now) - self.start) as f32 / self.len as f32)
    }

    /// The last change is over now, if it was not.
    pub(super) fn arrive(&mut self, now: i64) {
        self.start = self.start.min(self.pace.of(now) - self.len);
        self.from = self.to;
    }

    /// For how long nothing wet has been on at `now`, by the clock (0: it is).
    pub(super) fn dry_for(&self, now: i64) -> i64 {
        let wets = |f: Family| wet(f as usize) || f == Hurricane;
        let since = match self.wet {
            _ if wets(self.to) => return 0,
            _ if wets(self.from) => self.start + self.len,
            Some([_, over]) => over,
            None => return i64::MAX,
        };
        (now - self.pace.clock(since)).max(0)
    }

    /// Whether the type on now is none of the season's: then one of its own follows soon.
    pub(super) fn set_foreign(&mut self, foreign: bool) {
        self.foreign = foreign;
    }

    /// Whether the type on now is a brief rain ([`is_brief`]).
    pub(super) fn set_brief(&mut self, brief: bool) {
        self.brief = brief;
    }

    /// 0.0 to 1.0.
    pub(super) fn roll(&mut self) -> f32 {
        self.dice ^= self.dice << 13;
        self.dice ^= self.dice >> 7;
        self.dice ^= self.dice << 17;
        (self.dice.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32 / (1u64 << 24) as f32
    }

    /// How long the next weather stays, against what is usual.
    fn how_long(&mut self) -> f32 {
        0.4 + 1.2 * self.roll()
    }

    /// The next change that has begun by `now`: to be called until there is none. `hurricane`: from
    /// when to when the day of a moment has one, if it has.
    pub(super) fn next(&mut self, now: i64, odds: &Odds, hurricane: impl Fn(i64) -> Option<Range<i64>>) -> Option<Change> {
        let (pace, now) = (self.pace, self.pace.of(now));
        self.look = self.look.max(now - CATCH_UP);
        while self.look <= now {
            let at = self.look;
            self.look += LOOK;
            let clock = pace.clock(at);
            // It begins by the clock, and lasts as long as at the usual pace.
            let window = hurricane(clock).map(|w| { let from = pace.of(w.start); from..from + (w.end - w.start) });
            // (Up to a hurricane it goes by the clock, and one that is not to be there any more goes soon.)
            let hurried = window.is_some() || self.to == Hurricane || self.foreign || !odds.there[self.to as usize];
            let Some((to, len)) = self.goes_on(at, odds, window) else { continue };
            let len = if hurried { len } else { (len as f32 * odds.slower) as i64 };
            let there = pace.clock(self.start + self.len);
            let change = Change { from: self.to, to, at: clock, len: pace.clock(at + len) - clock, held: clock - there };
            if wet(self.to as usize) || self.to == Hurricane {
                self.wet = Some([at, at + len]);
            }
            self.event = to != Clear && (self.event || odds.is_event(to));
            if wet(to as usize) && !wet(self.to as usize) && !odds.wet_set {
                self.worst = if self.to == Hurricane { to as usize } else { self.how_bad(at, to as usize, odds) };
            }
            self.lets_up = wet(to as usize) && wet(self.to as usize) && (self.lets_up || (to as usize) < self.to as usize);
            if to != self.to || odds.rounds {
                (self.ripe, self.bar) = (0.0, self.how_long());
            }
            if !wet(to as usize) {
                (self.rains, self.rained) = (0, 0.0);
            }
            self.brief = false;
            (self.from, self.to, self.start, self.len, self.foreign) = (self.to, to, at, len, false);
            return Some(change);
        }
        None
    }

    /// How bad a rain gets that begins at second `at` as `least`: drawn by what there is of each at that time of the day.
    fn how_bad(&mut self, at: i64, least: usize, odds: &Odds) -> usize {
        let shares = odds.at(hour_of(self.pace.clock(at)) + 1.5);
        let there = |&f: &usize| odds.there[f];
        let of = |f: usize| shares[f] * WORST[f - Shower as usize];
        let mut x = self.roll() * (least..=Storm as usize).filter(there).map(of).sum::<f32>();
        (least..=Storm as usize).filter(there).find(|&f| { x -= of(f); x <= 0.0 }).unwrap_or(least)
    }

    /// How a rain goes on that has been `on` for `there` seconds: up step by step to its worst, for a while so, and back
    /// down. It does not get worse again before it was dry: by the shares alone it went up and down for half a day at a
    /// time. `fog`: how much of what comes after it is fog. `None`: there is nothing to go to.
    fn rain_goes_on(&mut self, on: usize, there: i64, fog: f32, odds: &Odds) -> Option<Option<(Family, i64)>> {
        let is_there = |&f: &usize| odds.there[f];
        let up = (on + 1..STEPS).find(is_there).filter(|&up| !self.lets_up && up <= self.worst);
        let next = up.or_else(|| (0..on).rev().find(is_there))?;
        let stays = if self.lets_up || up.is_some() { ON_THE_WAY } else { AT_WORST[on - Shower as usize] };
        if there < (stays * self.bar * odds.wet_length * HOUR as f32 - odds.longer(RAIN_CHANGES)) as i64 {
            return Some(None);
        }
        let next = if !wet(next) && self.roll() < fog { Fog as usize } else { next };
        let [quick, slow] = CHANGE;
        Some(Some((ALL[next], quick + ((slow - quick) as f32 * 0.35 * self.roll()) as i64)))
    }

    /// The eventful weather, one thing at a time: from a clear sky over a few or many clouds, mostly overcast then, to a
    /// shower, a rain or a storm; or at once to fog or wind. Then it is clear again, after a rain sometimes foggy first. Some
    /// rains go over into another, but not again and again: it seemed to rain all day.
    fn goes_round(&mut self, at: i64, there: i64, odds: &Odds) -> Option<(Family, i64)> {
        const LAST_CLOUD: usize = Overcast as usize;
        let on = self.to as usize;
        // What [`Self::how_long`] gives, as a number from 0 to 1.
        let roll = (self.bar - 0.4) / 1.2;
        let rains = match self.to {
            Shower => Some(if self.brief { SHOWERS } else { STEADY }),
            Rain => Some(if self.brief { DOWNPOURS } else { STEADY }),
            Storm => Some(STORMS),
            _ => None,
        };
        let minutes = match (rains, self.to) {
            (Some(lasts), _) => (drawn(lasts, roll) * if self.rains > 0 { RAINS_ON_FOR } else { 1.0 }).min(RAINS_AT_MOST - self.rained),
            (None, Fog | Wind) => drawn(DRY_ONES, roll),
            _ => 0.0,
        };
        let stays = if minutes > 0.0 {
            // Half of the change to it, and half of the one after it, are in that.
            let slow = if rains.is_some() { RAIN_CHANGES } else { CHANGE[1] };
            minutes / HOUR_TAKES * if rains.is_some() { odds.wet_length } else { 1.0 } * HOUR as f32 - (CHANGE[0] + slow) as f32 / 2.0 - odds.longer(slow)
        } else {
            (STAYS[on][0] + (STAYS[on][1] - STAYS[on][0]) * roll) * HOUR as f32 - odds.longer(CHANGE[1])
        };
        if there < stays as i64 {
            return None;
        }
        let is_there = |&f: &usize| odds.there[f];
        let hours = COMES_AFTER.map(|h| hour_of(self.pace.clock(at + (h * HOUR as f32) as i64)));
        let rolls = [self.roll(), self.roll(), self.roll()];
        let quick = CHANGE[0];
        if wet(on) && self.rains < RAINS_ON_MOST && self.rained + minutes < RAINS_AT_MOST - 3.0 && rolls[2] < RAINS_ON {
            let of = |f: usize| RAINS_ON_AS[on - Shower as usize][f - Shower as usize];
            let rains = || (Shower as usize..=Storm as usize).filter(is_there);
            let mut x = rolls[1] * rains().map(of).sum::<f32>();
            let next = rains().find(|&f| { x -= of(f); x <= 0.0 }).unwrap_or(on);
            (self.rains, self.rained) = (self.rains + 1, self.rained + minutes);
            return Some((ALL[next], quick + ((RAIN_CHANGES - quick) as f32 * self.roll()) as i64));
        }
        let fair = (0..=LAST_CLOUD).find(is_there);
        let foulest = (0..STEPS).rev().find(is_there);
        let is_event = on > LAST_CLOUD || Some(on) != fair && Some(on) == foulest;
        let next = if is_event {
            self.toward = None;
            // Fog in the hours that have it.
            let foggy = odds.at(hours[0])[Fog as usize];
            match fair {
                _ if wet(on) && odds.there[Fog as usize] && rolls[0] < foggy / (foggy + 0.15) => Fog as usize,
                Some(fair) => fair,
                None => odds.event(hours, Some(on), rolls[1]),
            }
        } else {
            // (One that it was on the way to where it never rains can be there already, where it does.)
            let to = self.toward.filter(|to| is_there(to) && *to > on).unwrap_or_else(|| odds.event(hours, None, rolls[1]));
            self.toward = Some(to);
            let clouds: Vec<usize> = (on + 1..=LAST_CLOUD).filter(|f| is_there(f) && *f < to).collect();
            match clouds[..] {
                _ if !wet(to) && to > LAST_CLOUD => to,
                [] => to,
                [one] => if on < Many as usize || rolls[2] < odds.overcast_first { one } else { to },
                // Not overcast at once from a clear sky.
                [a, b] if on < Few as usize && b == LAST_CLOUD => a,
                [a, b, ..] => if rolls[2] < 0.5 { a } else { b },
            }
        };
        let slow = if wet(on) || wet(next) { RAIN_CHANGES } else { CHANGE[1] };
        Some((ALL[next], quick + ((slow - quick) as f32 * self.roll()) as i64))
    }

    /// Whether the weather goes on at second `at`: to what, and how long that takes.
    fn goes_on(&mut self, at: i64, odds: &Odds, hurricane: Option<Range<i64>>) -> Option<(Family, i64)> {
        let there = at - self.start - self.len;
        let (on, [quick, slow]) = (self.to as usize, CHANGE);
        if there < LOOK {
            return None;
        }
        if self.to == Hurricane {
            // (Past midnight it may be the next day's, which is still to come.)
            let over = hurricane.is_none_or(|w| at >= w.end || at + slow < w.start);
            let foulest = (0..STEPS).rev().find(|&f| odds.there[f]).unwrap_or(0);
            return over.then_some((ALL[foulest], slow));
        }
        if let Some(w) = hurricane.filter(|w| at < w.end) {
            // Up to it step by step, begun so early that it is there in time; before that the calm.
            let steps = |on: usize| (on + 1..STEPS).filter(|&f| odds.there[f]);
            let soon = |steps: usize| at + (steps as i64 + 2) * (quick + LOOK) >= w.start;
            let rung = if on < STEPS { on } else { Few as usize };
            match steps(rung).next() {
                None if at + slow >= w.start => return Some((Hurricane, slow)),
                Some(f) if soon(steps(rung).count()) => return Some((ALL[f], quick)),
                _ if soon(steps(0).count()) => return None,
                _ => {}
            }
        }
        if self.foreign || !odds.there[on] {
            return Some((odds.at_hand(self.to), quick));
        }
        if there < SETTLE {
            return None;
        }
        if odds.rounds {
            return self.goes_round(at, there, odds);
        }
        // The hour in the middle of the change.
        let came = if self.from == Hurricane { on } else { self.from as usize };
        let mut to = odds.leave(on, came, hour_of(self.pace.clock(at)) + 0.4);
        if wet(on) && !odds.wet_set {
            let beside = to[Fog as usize] / (to[Fog as usize] + to[Overcast as usize].max(0.05));
            if let Some(goes) = self.rain_goes_on(on, there, beside, odds) {
                return goes;
            }
        }
        if odds.style == FlowStyle::Eventful && to[Clear as usize] > 0.0 {
            // As much in all: what may not go to the clear sky goes elsewhere, and later more to it.
            let all: f32 = to.iter().sum();
            to[Clear as usize] *= if self.event { 2.5 } else { 0.0 };
            let left: f32 = to.iter().sum();
            if !self.event {
                to.iter_mut().for_each(|w| *w *= all / left.max(1e-9));
            }
        }
        if let Some(pause) = odds.pause.filter(|_| !wet(on)) {
            let waits = self.wet.is_some_and(|[gone, _]| at - gone < pause * HOUR + odds.longer(RAIN_CHANGES) as i64);
            (0..N).filter(|&f| wet(f)).for_each(|f| to[f] *= if waits { 0.1 } else { 2.2 });
        }
        if !wet(on) {
            // A rain comes and goes in steps, and with slow changes it lasts longer for that: then there are fewer.
            (0..N).filter(|&f| wet(f)).for_each(|f| to[f] *= odds.slower.powf(-0.35));
        }
        let often: f32 = to.iter().sum();
        self.ripe += often / (1.0 - often * least(odds.slower)).max(0.02) * LOOK as f32 / HOUR as f32;
        if self.ripe < self.bar {
            let long = longest(odds.style)[on] as f32 * if wet(on) { odds.wet_length } else { 1.0 };
            if there < (long * HOUR as f32) as i64 {
                return None;
            }
            // So much of it is wanted that it has to stay: another one of its kind. That time counts too.
            if often <= 0.0 || odds.set[on] && often * long < 1.0 {
                self.ripe += often * (slow + SETTLE) as f32 / HOUR as f32;
                return Some((self.to, slow));
            }
        }
        let mut x = self.roll() * often;
        let next = (0..N).filter(|&f| to[f] > 0.0).find(|&f| { x -= to[f]; x <= 0.0 })?;
        // The sooner it goes on, the quicker it changes.
        let calm = (1.0 - often).max(0.0) * (0.4 + 0.6 * self.roll());
        Some((ALL[next], quick + ((slow - quick) as f32 * calm) as i64))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 24 * HOUR;
    const STYLES: [FlowStyle; 2] = [FlowStyle::Natural, FlowStyle::Eventful];

    /// What some days were like.
    #[derive(Default)]
    struct Seen {
        /// Hours of each family (the hurricane last) by the hour of the day.
        time: [[f32; N + 1]; 24],
        /// The longest it was there at a stretch, half of the changes with it, and its usual time (hours).
        longest: [f32; N + 1],
        usual: [f32; N + 1],
        changes: usize,
        /// Changes to what is not next to it, or is left out.
        wrong: usize,
        /// Clear skies with nothing since the last.
        dull: usize,
        wet_days: usize,
    }

    impl Seen {
        /// Parts in 100 of the time, at these hours.
        fn at(&self, hours: Range<usize>, f: Family) -> f32 {
            let of = |f: &dyn Fn(&[f32; N + 1]) -> f32| self.time[hours.clone()].iter().map(f).sum::<f32>();
            of(&|row| row[f as usize]) / of(&|row| row.iter().sum()) * 100.0
        }
        fn all(&self, f: Family) -> f32 {
            self.at(0..24, f)
        }
        fn wet(&self) -> f32 {
            self.all(Shower) + self.all(Rain) + self.all(Storm)
        }
    }

    /// Whether the weather may go from the one to the other.
    fn may_go(odds: &Odds, a: usize, b: usize) -> bool {
        if !odds.rounds {
            return a == b || odds.links.iter().any(|l| (l.0.min(l.1), l.0.max(l.1)) == (a.min(b), a.max(b)));
        }
        let fair = (0..N).find(|&f| odds.there[f]).unwrap();
        match (ALL[a], ALL[b]) {
            // Up: clouds, then one rain. Or at once to fog or wind.
            (Clear, Few | Many | Fog | Wind) | (Few, Many | Overcast) | (Many, Overcast) | (Many | Overcast, Shower | Rain | Storm) => true,
            // Back, or first to another rain.
            (Shower | Rain | Storm, Fog | Shower | Rain | Storm) => true,
            (Shower | Rain | Storm | Fog | Wind | Overcast, _) => b == fair,
            _ => false,
        }
    }

    fn see(odds: &Odds, days: i64) -> Seen {
        let mut seen = Seen::default();
        let first = odds.draw(0, 0.4);
        let mut chain = Chain::begin(first, first, 1.0, 0, 7);
        let (mut on, mut stay, mut times) = ([first; 2], 0.0, [0.0; N + 1]);
        let (mut event, mut wet_day) = (true, -1);
        for look in 0..days * 144 {
            let now = look * LOOK;
            while let Some(c) = chain.next(now, odds, |_| None) {
                let (a, b) = (c.from as usize, c.to as usize);
                // A round may begin in the middle.
                let first = odds.rounds && seen.changes == 0;
                let long = (CHANGE[0] as f32 * odds.slower) as i64..=(CHANGE[1] as f32 * odds.slower) as i64;
                seen.wrong += usize::from(!(first || may_go(odds, a, b)) || !odds.there[b] || c.held < SETTLE || !long.contains(&c.len));
                stay += (c.held + c.len) as f32 / HOUR as f32;
                if a != b {
                    seen.longest[a] = seen.longest[a].max(stay);
                    seen.usual[a] += stay;
                    times[a] += 1.0;
                    stay = 0.0;
                }
                seen.dull += usize::from(c.to == Clear && c.from != Clear && !event);
                event = if c.to == Clear { false } else { event || odds.is_event(c.to) };
                seen.changes += 1;
                on = [c.from, c.to];
            }
            let done = chain.done(now);
            let hour = (now.rem_euclid(DAY) / HOUR) as usize;
            seen.time[hour][on[0] as usize] += 1.0 - done;
            seen.time[hour][on[1] as usize] += done;
            if wet(on[usize::from(done > 0.5)] as usize) && wet_day != now / DAY {
                wet_day = now / DAY;
                seen.wet_days += 1;
            }
        }
        (0..N).for_each(|f| seen.usual[f] /= f32::max(times[f], 1.0));
        seen
    }

    fn wanted(odds: &Odds, f: Family) -> f32 {
        odds.shares.iter().map(|row| row[f as usize]).sum::<f32>() / 24.0 * 100.0
    }

    const FLORIDA: Types = Types { storms: None, rain: None, fog: None, clouds: None, less_fog: false, less_clouds: false, rain_wet_season: false, florida: true, dry_rain: None };

    fn odds(style: FlowStyle, rank: usize, menu: Types) -> Odds {
        Odds::new(style, rank, menu, 1.0, [true; N], false)
    }

    /// The eventful weather, one thing at a time: a clear sky, clouds, a rain or storm or a few of them, and clear again, or
    /// fog or wind between two clear skies.
    #[test]
    fn the_eventful_weather_goes_in_rounds() {
        for rank in 0..8 {
            let odds = odds(FlowStyle::Eventful, rank, FLORIDA);
            let seen = see(&odds, 700);
            let says = format!("{rank}: {:?}, usual {:?}, longest {:?}", ALL.map(|f| seen.all(f)), seen.usual, seen.longest);
            assert_eq!((seen.wrong, seen.dull), (0, 0), "{says}");
            // It rains a seventh to a quarter of the time, some of them for hours on the clock, but never all day.
            let usual = if matches!(rank, 4..=6) { 16.0..25.0 } else { 12.0..20.0 };
            assert!(usual.contains(&seen.wet()) && (1..=3).all(|f| seen.all(ALL[f]) > 3.0), "{says}");
            assert!((4..=6).all(|f| (1.3..3.2).contains(&seen.usual[f]) && seen.longest[f] < 8.0), "{says}");
            assert!((25.0..45.0).contains(&seen.all(Clear)) && seen.longest[0] < 4.5, "{says}");
            // At its hours.
            assert!(seen.at(4..8, Fog) > 2.0 * seen.at(11..20, Fog), "{says}");
            if matches!(rank, 4..=6) {
                assert!(seen.at(14..19, Storm) > 2.0 * seen.at(3..10, Storm), "{says}");
            }
            // Three times as long, if the menu wants that; and as much less of the rest.
            let long = see(&Odds::new(FlowStyle::Eventful, rank, FLORIDA, 3.0, [true; N], false), 300);
            assert!(long.wrong == 0 && long.usual[Rain as usize] > 1.8 * seen.usual[Rain as usize] && long.wet() > 1.5 * seen.wet(), "{says}");
        }
        // What there is none of: the round goes past it. Where it never rains, a grey sky is what it goes to.
        let with = |there: &[Family]| see(&Odds::new(FlowStyle::Eventful, 5, FLORIDA, 1.0, std::array::from_fn(|f| there.contains(&ALL[f])), false), 200);
        for there in [&[Clear, Many, Storm][..], &[Clear, Rain], &[Few, Overcast, Shower, Fog], &[Clear, Few, Many, Overcast, Fog, Wind], &[Clear, Overcast], &[Rain, Fog], &[Storm]] {
            let seen = with(there);
            let got: Vec<Family> = ALL.into_iter().filter(|&f| seen.all(f) > 0.0).collect();
            assert!(got == there && seen.changes > 200, "{there:?}: {got:?}, {}", seen.changes);
        }
    }

    /// No sky is there for good: not where a season has only one and fog or wind, nor after some days that had no rain
    /// at all, by the menu or the season, once there is some again.
    #[test]
    fn no_sky_stays_for_good() {
        let of = |there: &dyn Fn(Family) -> bool| Odds::new(FlowStyle::Eventful, 0, FLORIDA, 1.0, std::array::from_fn(|f| there(ALL[f])), false);
        let (all, dry) = (of(&|_| true), of(&|f| !wet(f as usize)));
        let few: Vec<Odds> = [&[Clear, Fog][..], &[Few, Wind], &[Clear, Few], &[Overcast, Fog], &[Clear, Rain]].map(|there| of(&|f| there.contains(&f))).into();
        let turns = [(&dry, &all), (&all, &dry)].into_iter().chain(few.iter().map(|f| (f, f)));
        for (n, (before, after)) in turns.enumerate() {
            // With two weathers only, the rarer one has its share as well, but some days it does not come.
            let days = if n < 2 { 4 } else { 15 };
            for seed in 1..=60 {
                let mut chain = Chain::begin(Clear, Clear, 1.0, 0, seed * 7919);
                let turn = 2 * DAY + seed as i64 * HOUR;
                let (mut on, mut since) = (chain.to(), 0);
                for now in (0..turn + 25 * DAY).step_by(LOOK as usize) {
                    while let Some(c) = chain.next(now, if now < turn { before } else { after }, |_| None) {
                        if c.to != on {
                            (on, since) = (c.to, c.at);
                        }
                    }
                    assert!(now - since < days * DAY, "{n}, {seed}: {on:?} for {days} days");
                }
            }
        }
    }

    /// However long the menu makes the day and the night, a round takes as many minutes of somebody's time. Some rains are
    /// short and some last for half an hour, and one in three goes over into another one, but it always gets dry again.
    #[test]
    fn rounds_go_by_the_minutes_played() {
        let odds = odds(FlowStyle::Eventful, 5, FLORIDA);
        /// Of the time in 100 it rains, how long usually and at the most, and what is between two rains usually (minutes). Then
        /// how many rains in 100 last for less than 8 of them and for more than 20, and how many go over into another.
        fn play(odds: &Odds, pace: Pace) -> [f32; 7] {
            let mut chain = Chain::begin(Clear, Clear, 1.0, 0, 5);
            chain.set_pace(pace, 0);
            let (mut on, mut was, mut since, mut spells, mut gaps) = ([Clear; 2], false, 0.0, Vec::new(), Vec::new());
            // 1000 hours of play, looked at every other second.
            let (mut clock, mut wets, mut more) = (0.0f64, 0, 0);
            const LOOKS: usize = 1000 * 1800;
            for look in 0..LOOKS {
                let now = clock as i64;
                while let Some(c) = chain.next(now, odds, |_| None) {
                    assert!(may_go(odds, c.from as usize, c.to as usize) && c.at <= now && (now - c.at) < 3 * HOUR);
                    on = [c.from, c.to];
                    more += usize::from(wet(c.from as usize) && wet(c.to as usize) && chain.rains == 1);
                }
                let is = wet(on[usize::from(chain.done(now) > 0.5)] as usize);
                wets += usize::from(is);
                let minute = look as f32 / 30.0;
                if is != was {
                    if was { spells.push(minute - since) } else { gaps.push(minute - since) }
                    (was, since) = (is, minute);
                }
                let day = (6.0..20.0).contains(&hour_of(now));
                clock += 120.0 / f64::from(HOUR_TAKES) / if day { pace.day } else { pace.night };
            }
            spells.sort_by(f32::total_cmp);
            gaps.sort_by(f32::total_cmp);
            let of = |n: usize| n as f32 / spells.len() as f32 * 100.0;
            [wets as f32 / LOOKS as f32 * 100.0, spells[spells.len() / 2], spells[spells.len() - 1], gaps[gaps.len() / 2],
                of(spells.iter().filter(|s| **s < 8.0).count()), of(spells.iter().filter(|s| **s > 20.0).count()), of(more)]
        }
        for pace in [(1.0, 1.0), (0.5, 0.5), (4.0, 4.0), (4.0, 0.5), (0.75, 3.0)] {
            let [part, usual, most, dry, short, long, more] = play(&odds, Pace::new(pace));
            let says = format!("{pace:?}: {part:.1}%, {usual:.1} min, at most {most:.1}, {dry:.1} dry; {short:.0}% short, {long:.0}% long, {more:.0}% go over");
            assert!((15.0..25.0).contains(&part) && (12.0..20.0).contains(&usual) && most < 50.0 && (45.0..70.0).contains(&dry), "{says}");
            assert!((10.0..25.0).contains(&short) && (25.0..45.0).contains(&long) && (28.0..40.0).contains(&more), "{says}");
        }
    }

    /// Each length comes as often as its table says, and what is drawn goes over all of it.
    #[test]
    fn lengths_are_drawn_from_their_tables() {
        for lasts in [STEADY, SHOWERS, DOWNPOURS, STORMS, DRY_ONES] {
            assert!((lasts.iter().map(|l| l.2).sum::<f32>() - 1.0).abs() < 1e-6 && lasts.windows(2).all(|l| l[0].1 <= l[1].0));
            let all: Vec<f32> = (0..10_000).map(|i| drawn(lasts, i as f32 / 10_000.0)).collect();
            assert!(all.windows(2).all(|w| w[0] <= w[1]) && all[0] == lasts[0].0 && (drawn(lasts, 1.0) - lasts[lasts.len() - 1].1).abs() < 0.01);
            for &(from, to, often) in lasts {
                let n = all.iter().filter(|m| (from..to).contains(*m)).count();
                assert!((n as f32 / 10_000.0 - often).abs() < 0.001, "{from} to {to}: {n}");
            }
        }
        for (name, brief) in [("am_shower_su", true), ("shower", true), ("am_heavyrain_su", true), ("am_heavyshowera", true), ("am_drizzle_w", false), ("am_rain_su", false), ("am_thunder_storm_su", false)] {
            assert_eq!(is_brief(name), brief, "{name}");
        }
    }

    #[test]
    fn a_pace_goes_there_and_back() {
        for pace in [(1.0, 1.0), (0.5, 0.5), (4.0, 4.0), (4.0, 0.5), (0.75, 3.0)].map(Pace::new) {
            let mut last = i64::MIN;
            for clock in (20_000 * DAY - 7..20_002 * DAY).step_by(97) {
                let own = pace.of(clock);
                // (At half the length two of the clock's seconds are one.)
                assert!(own >= last && (pace.clock(own) - clock).abs() <= 1, "{pace:?} {clock}: {own}, {}", pace.clock(own));
                last = own;
            }
            let day = pace.of(20_001 * DAY) - pace.of(20_000 * DAY);
            assert!((day as f64 - (14.0 * pace.day + 10.0 * pace.night) * HOUR as f64).abs() <= 1.0);
        }
        assert!((0..3 * DAY).all(|at| Pace::CLOCK.of(at) == at && Pace::CLOCK.clock(at) == at));
        // Changed while it goes over from one to the other: it goes on from there, and takes as long as it had left.
        let odds = odds(FlowStyle::Eventful, 5, FLORIDA);
        let mut chain = Chain::begin(Few, Many, 0.3, 20_000 * DAY + 11 * HOUR, 3);
        let mut now = 20_000 * DAY + 11 * HOUR;
        for pace in [(4.0, 1.0), (0.5, 0.5), (1.0, 1.0)].map(Pace::new) {
            let was = (chain.done(now), chain.next(now, &odds, |_| None));
            chain.set_pace(pace, now);
            assert!((chain.done(now) - was.0).abs() < 0.001 && was.1.is_none() && chain.next(now, &odds, |_| None).is_none());
            now += (120.0 / pace.day) as i64;
            assert!(chain.done(now) > was.0);
        }
        assert!((chain.done(now) - Chain::begin(Few, Many, 0.3, 0, 3).done(360)).abs() < 0.01);
        // A hurricane begins by the clock, and is there for as many minutes.
        for pace in [(1.0, 1.0), (4.0, 4.0), (0.5, 0.5)] {
            let mut chain = Chain::begin(Clear, Clear, 1.0, 0, 3);
            chain.set_pace(Pace::new(pace), 0);
            let window = |at: i64| { let day = at.div_euclid(DAY) * DAY; Some(day + 12 * HOUR..day + 17 * HOUR) };
            let (mut came, mut there) = (Vec::new(), 0.0);
            for clock in (0..20 * DAY).step_by(30) {
                while let Some(c) = chain.next(clock, &odds, window) {
                    came.extend((c.to == Hurricane).then(|| hour_of(c.at + c.len)));
                }
                there += if chain.to() == Hurricane { 30.0 * pace.0 / HOUR as f32 / 20.0 } else { 0.0 };
            }
            assert!(came.len() == 20 && came.iter().all(|h| (10.5..13.0).contains(h)) && (4.5..7.5).contains(&there), "{pace:?}: {came:?}, {there} h");
        }
        // One that is longer than its day, and one each day: it ends at midnight, and the next comes when it is due.
        let mut chain = Chain::begin(Clear, Clear, 1.0, 0, 3);
        chain.set_pace(Pace::new((0.5, 0.5)), 0);
        let window = |at: i64| { let day = at.div_euclid(DAY) * DAY; Some(day + 15 * HOUR..day + 22 * HOUR) };
        let mut last = None;
        for clock in (0..20 * DAY).step_by(30) {
            while let Some(c) = chain.next(clock, &odds, window) {
                if c.from == Hurricane {
                    assert!(c.at.rem_euclid(DAY) < HOUR, "over at {}", hour_of(c.at));
                }
                last = (c.to == Hurricane).then_some(c.at).or(last);
            }
        }
        assert!(last.is_some_and(|at| at > 19 * DAY));
    }

    /// One rain never gets worse again once it lets up, also when the clock is run on fast, so that each change is over
    /// at once.
    #[test]
    fn a_rain_gets_worse_only_once() {
        let odds = odds(FlowStyle::Natural, 5, FLORIDA);
        for hurry in [false, true] {
            let mut chain = Chain::begin(Clear, Clear, 1.0, 0, 9);
            let (mut let_up, mut storms) = (false, 0);
            for look in 0..400 * 144 {
                let now = look * LOOK;
                while let Some(c) = chain.next(now, &odds, |_| None) {
                    let (a, b) = (c.from as usize, c.to as usize);
                    storms += usize::from(b == Storm as usize && a != b);
                    if !wet(b) {
                        let_up = false;
                    } else if wet(a) && a != b {
                        assert!(b < a || !let_up, "{a} to {b} at {now}");
                        let_up |= b < a;
                    }
                }
                if hurry {
                    chain.arrive(now);
                }
            }
            assert!(storms > 50, "{storms}");
        }
    }

    #[test]
    fn every_season_has_its_weather() {
        for (style, rank) in STYLES.into_iter().flat_map(|s| (0..8).map(move |r| (s, r))) {
            // The eventful one as it goes with a share that the menu wants: by the table, not in rounds.
            let odds = Odds { rounds: false, ..odds(style, rank, FLORIDA) };
            let seen = see(&odds, 700);
            let says = |f: Family| format!("{style:?} {rank} {f:?}: {:.1} of {:.1}, usual {:.1} h, longest {:.1} h", seen.all(f), wanted(&odds, f), seen.usual[f as usize], seen.longest[f as usize]);
            for f in ALL {
                assert!((seen.all(f) - wanted(&odds, f)).abs() < 4.0, "{}", says(f));
                assert!(seen.longest[f as usize] <= longest(style)[f as usize] as f32 + 1.5, "{}", says(f));
                assert!(style == FlowStyle::Natural || f == Clear || seen.usual[f as usize] > seen.usual[0], "a clear sky is short: {}", says(f));
            }
            assert_eq!(seen.wrong, 0, "{style:?} {rank}");
            assert!((5..15).contains(&(seen.changes / 700)), "{style:?} {rank}: {}", seen.changes);
            assert!(style == FlowStyle::Natural || seen.dull == 0, "{style:?} {rank}: {}", seen.dull);
            // Florida's day.
            assert!(seen.at(4..8, Fog) > 2.0 * seen.at(11..20, Fog), "{}", says(Fog));
            if matches!(rank, 4..=6) {
                assert!(seen.at(14..19, Storm) > 4.0 * seen.at(3..10, Storm) && seen.at(22..24, Clear) > 1.5 * seen.at(14..18, Clear), "{style:?} {rank}");
                assert!(seen.at(9..13, Many) > seen.at(0..6, Many), "{style:?} {rank}");
            }
            if style == FlowStyle::Natural {
                // On days in 100. In winter a front now and then.
                let days = seen.wet_days / 7;
                let usual = match rank { 0 | 1 => 15..45, 5 | 6 => 65..95, 4 => 45..80, _ => 30..60 };
                assert!(usual.contains(&days), "{rank}: {days}");
            }
        }
    }

    #[test]
    fn the_menus_shares_are_kept() {
        let of = |style, rank, menu| see(&odds(style, rank, menu), 300);
        for (style, rank) in STYLES.into_iter().flat_map(|s| [0, 5].map(|r| (s, r))) {
            let none = of(style, rank, Types { rain: Some(0), ..FLORIDA });
            assert_eq!((none.all(Rain), none.all(Shower), none.wrong), (0.0, 0.0, 0), "{style:?} {rank}: dry");
            assert!(none.dull == 0 || style == FlowStyle::Natural);
            let all = of(style, rank, Types { rain: Some(100), ..FLORIDA });
            assert!(all.all(Rain) + all.all(Shower) > 99.99 && all.wrong == 0, "{style:?} {rank}: wet");
            for n in [10, 25, 50, 75] {
                let part = Some(n);
                let near = |got: f32, what: &str| assert!((got - n as f32).abs() < 8.0, "{style:?} {rank} {what} {n}: {got:.1}");
                let rain = of(style, rank, Types { rain: part, ..FLORIDA });
                near(rain.all(Rain) + rain.all(Shower), "rain");
                near(of(style, rank, Types { storms: part, ..FLORIDA }).all(Storm), "storms");
                near(of(style, rank, Types { fog: part, ..FLORIDA }).all(Fog), "fog");
                near(of(style, rank, Types { clouds: part, ..FLORIDA }).all(Overcast), "clouds");
            }
            // One kind only: it stays, but not always the same weather of it.
            let fog = of(style, rank, Types { fog: Some(100), ..FLORIDA });
            assert!(fog.all(Fog) > 99.99 && fog.changes > 600, "{}", fog.changes);
            // Storms with no rain come out of an overcast sky.
            let dry = of(style, rank, Types { rain: Some(0), storms: Some(50), ..FLORIDA });
            assert!((dry.all(Storm) - 50.0).abs() < 9.0 && dry.wrong == 0, "{:.1}", dry.all(Storm));
            // More than 100 in all: shared out.
            let much = of(style, rank, Types { rain: Some(100), storms: Some(100), ..FLORIDA });
            assert!((much.all(Storm) - 50.0).abs() < 6.0 && much.wet() > 99.99, "{:.1}", much.all(Storm));
            // Nothing at all: still something to go to.
            let fair = of(style, rank, Types { rain: Some(0), storms: Some(0), fog: Some(0), clouds: Some(0), ..FLORIDA });
            assert!(fair.wet() + fair.all(Fog) + fair.all(Overcast) == 0.0 && fair.wrong == 0 && fair.dull <= if style == FlowStyle::Eventful { 0 } else { 9999 });
            let base = of(style, rank, FLORIDA);
            let less = of(style, rank, Types { less_fog: true, less_clouds: true, ..FLORIDA });
            assert!(less.all(Fog) < 0.8 * base.all(Fog) && less.all(Overcast) < 0.85 * base.all(Overcast), "{style:?} {rank}: {} {}, {} {}", less.all(Fog), base.all(Fog), less.all(Overcast), base.all(Overcast));
        }
    }

    #[test]
    fn rain_goes_by_the_season_and_its_length() {
        let shares = |rank, menu| { let odds = odds(FlowStyle::Natural, rank, menu); wanted(&odds, Shower) + wanted(&odds, Rain) };
        let own = |rank| shares(rank, FLORIDA);
        // As the menu says of the Florida overhaul: winter 5%, spring 7 to 10%, summer 15%.
        assert!((4.0..6.0).contains(&own(0)) && (7.0..10.0).contains(&own(2)) && (12.0..16.0).contains(&own(4)) && own(5) > 14.0, "{} {} {} {}", own(0), own(2), own(4), own(5));
        // A % for the rainy seasons only: the others have their own.
        let some = Types { rain: Some(50), rain_wet_season: true, ..FLORIDA };
        assert!((shares(5, some) - 50.0).abs() < 0.5 && (shares(2, some) - own(2)).abs() < 0.01);
        // Dry season rain: for the Florida overhaul, outside the rainy seasons.
        let more = Types { dry_rain: Some(200), ..FLORIDA };
        assert!(shares(2, more) > 1.7 * own(2) && shares(5, more) == own(5) && shares(2, Types { florida: false, ..more }) == own(2));
        assert_eq!(shares(2, Types { dry_rain: Some(0), ..FLORIDA }), 0.0);
        // Longer rain: each wet weather, so more of it in all.
        for (style, rank) in STYLES.into_iter().flat_map(|s| [2, 5].map(|r| (s, r))) {
            let [one, three] = [1.0, 3.0].map(|long| see(&Odds::new(style, rank, FLORIDA, long, [true; N], false), 400));
            for f in [Shower, Rain] {
                assert!(three.usual[f as usize] > 1.6 * one.usual[f as usize], "{style:?} {rank} {f:?}: {} {}", one.usual[f as usize], three.usual[f as usize]);
            }
            assert!(three.wet() > 1.3 * one.wet(), "{style:?} {rank}: {} {}", one.wet(), three.wet());
        }
    }

    #[test]
    fn what_a_season_does_not_have_goes_to_the_nearest() {
        let mut has = [true; N];
        for f in [Rain, Storm, Wind] {
            has[f as usize] = false;
        }
        let odds = Odds::new(FlowStyle::Eventful, 1, FLORIDA, 1.0, has, false);
        let full = super::tests::odds(FlowStyle::Eventful, 1, FLORIDA);
        let sum = |of: &[Family]| of.iter().map(|&f| wanted(&full, f)).sum::<f32>();
        assert!((wanted(&odds, Shower) - sum(&[Shower, Rain, Storm])).abs() < 0.01 && (wanted(&odds, Many) - sum(&[Many, Wind])).abs() < 0.01);
        let seen = see(&odds, 300);
        assert!(seen.wrong == 0 && seen.dull == 0 && seen.all(Shower) > 6.0);
        // Overcast left out: a shower comes out of many clouds.
        let odds = super::tests::odds(FlowStyle::Natural, 5, Types { clouds: Some(0), ..FLORIDA });
        assert!(odds.links.iter().any(|l| (l.0, l.1) == (Many as usize, Shower as usize)) && odds.at_hand(Overcast) == Many);
        // Only fair weather: anything will do.
        let odds = Odds::new(FlowStyle::Eventful, 5, FLORIDA, 1.0, std::array::from_fn(|f| f < 2), false);
        assert!(see(&odds, 50).changes > 100 && odds.at_hand(Storm) == Few);
        let odds = Odds::new(FlowStyle::Natural, 5, FLORIDA, 1.0, std::array::from_fn(|f| f == Storm as usize), false);
        assert!(see(&odds, 50).all(Storm) > 99.99);
    }

    #[test]
    fn a_hurricane_comes_step_by_step_and_in_time() {
        // Every other day, 10:00 to 16:00.
        let on = |at: i64| (at.div_euclid(DAY) % 2 == 1).then(|| { let day = at.div_euclid(DAY) * DAY; day + 10 * HOUR..day + 16 * HOUR });
        for (style, menu) in STYLES.into_iter().flat_map(|s| [FLORIDA, Types { rain: Some(0), storms: Some(0), ..FLORIDA }].map(|m| (s, m))) {
            let odds = odds(style, 5, menu);
            let foulest = if menu.rain.is_none() { Storm } else { Overcast };
            let mut chain = Chain::begin(Clear, Clear, 1.0, 0, 3);
            let mut n = 0;
            for look in 0..200 * 144 {
                let now = look * LOOK;
                while let Some(c) = chain.next(now, &odds, on) {
                    if c.to == Hurricane {
                        n += 1;
                        let hour = hour_of(c.at + c.len);
                        assert!(c.from == foulest && (9.0..11.6).contains(&hour), "{c:?} {hour}");
                    }
                    assert!(c.from != Hurricane || c.to == foulest && hour_of(c.at) >= 16.0, "{c:?}");
                }
                assert!(chain.to() != Hurricane || on(now).is_some());
            }
            assert_eq!(n, 100, "one on each of these days");
        }
    }

    #[test]
    fn a_change_is_as_far_as_it_says() {
        for i in 0..=1000 {
            let p = i as f32 / 1000.0;
            assert!((when(eased(p)) - p).abs() < 0.002, "{p}: {} {}", eased(p), when(eased(p)));
            // It never goes back, and nowhere much quicker than on the whole.
            assert!((0.0..=1.26 / 1000.0).contains(&(eased(p + 0.001) - eased(p))), "{p}");
        }
        assert_eq!([-1.0, 0.0, 0.5, 1.0, 2.0].map(eased), [0.0, 0.0, 0.5, 1.0, 1.0]);
    }

    /// Changes that take longer leave the weathers about as much of the time, and it rains about as often: they take of what a weather is on for, half of it before and half
    /// after it.
    #[test]
    fn slow_changes_leave_the_weather_as_it_is() {
        let mut bad = Vec::new();
        for style in STYLES {
            for rank in [0, 2, 5] {
                let [quick, slow, slower] = [1.0, 2.0, 3.0].map(|by| see(&odds(style, rank, FLORIDA).slowly(by), 1500));
                let all = |s: &Seen| ALL.into_iter().take(N).map(|f| format!("{f:?} {:.1}", s.all(f))).collect::<Vec<_>>().join(", ");
                println!("{style:?} {rank}: {} changes: {}\n  {}: {}\n  {}: {}", quick.changes, all(&quick), slow.changes, all(&slow), slower.changes, all(&slower));
                for s in [&slow, &slower] {
                    assert_eq!(s.wrong, 0, "{style:?} {rank}");
                    for f in ALL.into_iter().take(N) {
                        if (s.all(f) - quick.all(f)).abs() >= 4.0 { bad.push(format!("{style:?} {rank} {f:?}: {} for {}", s.all(f), quick.all(f))); }
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn the_clock_can_jump() {
        let odds = odds(FlowStyle::Natural, 5, FLORIDA);
        let mut chain = Chain::begin(Clear, Clear, 1.0, 8 * HOUR, 11);
        let mut gone = |now: i64| { let mut n = 0; while chain.next(now, &odds, |_| None).is_some() { n += 1; } (n, chain.done(now), chain.look > now) };
        assert_eq!(gone(8 * HOUR), (0, 1.0, true));
        let (n, _, ahead) = gone(20 * HOUR);
        assert!((3..15).contains(&n) && ahead, "a sleep: {n}");
        let (n, _, ahead) = gone(20 * HOUR + 28 * DAY);
        assert!((8..40).contains(&n) && ahead, "no more than two days of it: {n}");
        assert_eq!(gone(20 * HOUR + 28 * DAY).0, 0);
        // Begun half way, it is there in half the time of a change.
        let mut chain = Chain::begin(Few, Many, 0.5, 0, 1);
        assert!((chain.done(0) - 0.5).abs() < 0.02 && chain.done(23 * MINUTE) > 0.999 && chain.done(-23 * MINUTE) < 0.001);
        chain.arrive(60);
        assert_eq!((chain.done(60), chain.from, chain.start), (1.0, Many, 60 - chain.len));
        chain.arrive(9 * HOUR);
        assert_eq!(chain.start, 60 - chain.len, "it has been there since then");
        for (a, p) in [(0.0, 0.0), (0.25, 0.1), (1.0, 1.0), (0.9, 0.7)] {
            let chain = Chain::begin(Few, Many, a, 1000, 1);
            assert!((chain.done(1000) - a).abs() < 0.02, "{a} {p}");
        }
        // Set back, it is as far as it was and goes on in the same way, at any pace.
        for pace in [Pace::CLOCK, Pace::new((1.0, 3.0))] {
            let mut chain = Chain::begin(Rain, Clear, 1.0, 20 * HOUR, 5);
            chain.set_pace(pace, 20 * HOUR);
            while chain.next(26 * HOUR, &odds, |_| None).is_some() {}
            let (is, dry) = (chain.done(26 * HOUR), chain.look - pace.of(26 * HOUR));
            chain.set_clock(26 * HOUR, 3 * HOUR);
            assert_eq!((chain.done(3 * HOUR), chain.look - pace.of(3 * HOUR)), (is, dry));
            assert!(chain.next(3 * HOUR, &odds, |_| None).is_none());
        }
        // Another season's weather goes soon, to one of its kind.
        let mut chain = Chain::begin(Overcast, Overcast, 1.0, 0, 1);
        chain.set_foreign(true);
        assert_eq!(chain.next(LOOK, &odds, |_| None).map(|c| (c.from, c.to, c.at, c.len)), Some((Overcast, Overcast, LOOK, CHANGE[0])));
        assert!(!chain.foreign);
        // One that was switched off too.
        let dry = super::tests::odds(FlowStyle::Natural, 5, Types { rain: Some(0), storms: Some(0), ..FLORIDA });
        let mut chain = Chain::begin(Storm, Storm, 1.0, 0, 1);
        assert_eq!(chain.next(LOOK, &dry, |_| None).map(|c| c.to), Some(Overcast));
    }

    /// How long it has been dry it knows at every minute, and just as well when the clock has jumped over the night.
    #[test]
    fn it_knows_when_it_was_wet_last() {
        for style in STYLES {
            let odds = odds(style, 5, FLORIDA);
            let mut chain = Chain::begin(Rain, Rain, 1.0, 0, 7);
            let go = |chain: &mut Chain, now: i64| while chain.next(now, &odds, |_| None).is_some() {};
            let (mut last, mut slept, mut dry_nights) = (0, chain.clone(), 0);
            for now in (0..60 * DAY).step_by(MINUTE as usize) {
                go(&mut chain, now);
                let wets = |f: Family| wet(f as usize);
                if wets(chain.to) || wets(chain.from) && chain.done(now) < 1.0 {
                    last = now;
                    assert_eq!(chain.dry_for(now), 0);
                }
                let off = chain.dry_for(now) - (now - last);
                assert!(off.abs() <= 16 * MINUTE, "{now}: {off}");
                match now % DAY / MINUTE {
                    1380 => slept = chain.clone(),
                    420 if now > DAY => {
                        go(&mut slept, now);
                        assert_eq!(slept.dry_for(now), chain.dry_for(now));
                        dry_nights += usize::from(chain.dry_for(now) >= 2 * HOUR);
                    }
                    _ => {}
                }
            }
            assert!((10..58).contains(&dry_nights), "{dry_nights}");
        }
        assert_eq!(Chain::begin(Clear, Few, 0.5, 0, 1).dry_for(HOUR), i64::MAX);
    }

    #[test]
    fn weather_types_have_their_family_by_name() {
        for &(_, shown, name) in crate::names::TYPE_NAMES {
            assert_eq!(family(name).is_none(), name.starts_with("am_mission_"), "{shown}");
        }
        let of = |season: &str| {
            let mut n = [0; N + 1];
            for t in crate::names::TYPE_NAMES.iter().filter(|t| t.2.ends_with(season)) {
                n[family(t.2).unwrap() as usize] += 1;
            }
            n
        };
        //                       clear few many overcast shower rain storm fog wind hurricane
        assert_eq!(of("_w"), [5, 1, 2, 1, 2, 0, 0, 5, 0, 0]);
        assert_eq!(of("_sp"), [4, 1, 2, 2, 7, 2, 0, 5, 0, 0]);
        assert_eq!(of("_su"), [4, 4, 4, 4, 7, 4, 5, 1, 0, 0]);
        let base = ["highpressure", "sunny", "misty", "fog", "clouds", "overcast", "overcastdark", "drizzle", "rain", "thunder", "thunderstorm", "hurricane", "shower", "scattered_clouds", "sandstorm"];
        assert_eq!(base.map(family), [Some(Clear), Some(Clear), Some(Fog), Some(Fog), Some(Overcast), Some(Overcast), Some(Overcast), Some(Shower), Some(Rain), Some(Storm), Some(Storm), Some(Hurricane), Some(Shower), Some(Few), None]);
        assert_eq!([family("am_heavyshowera_au"), family("am_veryhaze_su"), family("am_haze_cool")], [Some(Rain), Some(Fog), Some(Few)]);
    }

    #[test]
    fn a_seasons_types_come_when_the_title_has_them() {
        let mut season = Season::default();
        // Sunny by day, clear by night, clouds with one that is windy.
        season.add(Clear, 1, 0.25, 0.75, 1.0);
        season.add(Clear, 2, 0.75, 1.0, 1.0);
        season.add(Clear, 2, 0.0, 0.25, 1.0);
        season.add(Few, 3, 0.2, 0.6, 1.0);
        season.add(Many, 4, 0.2, 0.6, 1.0);
        season.add(Many, 5, 0.0, 0.1, 1.0);
        assert_eq!(season.0[1].2, [1.0 / 8.0, 1.0 / 8.0, 0.0, 0.0, 0.0, 0.0, 1.0 / 8.0, 1.0 / 8.0]);
        let often = |season: &Season, family, hour: i64, but, ty| (0..1000).filter(|&i| season.pick(family, hour * HOUR, but, i as f32 / 1000.0) == Some(ty)).count();
        assert!(often(&season, Clear, 11, -1, 1) > 900 && often(&season, Clear, 22, -1, 2) > 900);
        assert_eq!((often(&season, Clear, 11, 1, 2), often(&season, Few, 11, 3, 3)), (1000, 1000), "another one, if there is another");
        assert_eq!((season.pick(Rain, 0, -1, 0.5), season.has()), (None, [true, true, true, false, false, false, false, false, false]));
        // Wind: more than the others have, and enough.
        let mut windy = season.clone();
        windy.find_wind(|ty| [0.0, 4.0, 4.0, 4.0, 5.0, 12.0][ty as usize]);
        assert_eq!((windy.types(Wind).collect::<Vec<_>>(), windy.types(Many).collect::<Vec<_>>(), windy.family_of(5)), (vec![5], vec![4], Some(Wind)));
        let mut alone = season.clone();
        alone.find_wind(|ty| if ty == 3 { 12.0 } else { 4.0 });
        assert_eq!((alone.types(Wind).collect::<Vec<_>>(), alone.types(Few).collect::<Vec<_>>()), (vec![3], vec![3]), "its family's only one stays there");
        for same in [4.0, 12.0] {
            let mut same_all = season.clone();
            same_all.find_wind(|_| same);
            assert_eq!(same_all, season);
        }
        season.only(Many, 9);
        assert_eq!((season.types(Many).collect::<Vec<_>>(), season.all().count()), (vec![9], 4));
    }
}
