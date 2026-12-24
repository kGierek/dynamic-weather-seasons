//! The "Weather flow" option: the weather goes along a map of its own instead of the title's
//! day patterns, from one weather only to one next to it.
//!
//! What it should be like is in two tables, [`NATURAL`] and [`EVENTFUL`]: how much of the time
//! each family of weathers has, by the time of year and the hour. The menu's choices change
//! these shares ([`Odds::new`]); when the weather goes on, and where to, follows from them
//! ([`Odds::leave`], [`Chain::next`]). Nothing here knows the title: reading a season's types
//! and putting the weather on screen is `climate`'s part.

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
        [4, 2, 1, 1, 5, 26, 21, 9],
        [2, 6, 12, 4, 0, 0, 0, 1],
        [2, 2, 2, 2, 3, 3, 2, 2],
    ],
];

/// A clear sky is rare and short, and there is more of all the rest at every hour.
const EVENTFUL: [Table; 4] = [
    [
        [12, 9, 7, 11, 13, 13, 12, 12],
        [14, 11, 9, 14, 17, 17, 15, 14],
        [17, 15, 14, 21, 25, 24, 21, 18],
        [16, 15, 14, 14, 14, 15, 16, 16],
        [10, 10, 10, 9, 9, 9, 10, 10],
        [8, 8, 8, 7, 7, 7, 7, 8],
        [3, 3, 2, 2, 3, 4, 4, 3],
        [11, 22, 32, 10, 3, 3, 6, 8],
        [8, 7, 6, 12, 12, 11, 9, 8],
    ],
    [
        [11, 9, 8, 11, 10, 9, 10, 11],
        [14, 12, 10, 16, 16, 14, 14, 14],
        [18, 17, 16, 23, 26, 21, 19, 18],
        [16, 15, 13, 13, 14, 15, 15, 16],
        [12, 10, 9, 8, 9, 13, 13, 12],
        [8, 7, 7, 7, 8, 10, 11, 9],
        [4, 3, 3, 3, 5, 9, 8, 6],
        [8, 17, 26, 8, 2, 2, 2, 5],
        [8, 7, 7, 12, 13, 12, 9, 8],
    ],
    [
        [12, 11, 10, 11, 8, 6, 8, 12],
        [15, 14, 14, 18, 16, 12, 13, 14],
        [20, 20, 18, 26, 29, 21, 18, 18],
        [15, 13, 12, 12, 14, 15, 14, 14],
        [11, 10, 9, 9, 10, 16, 15, 13],
        [8, 7, 6, 6, 7, 11, 13, 10],
        [5, 4, 3, 4, 7, 15, 15, 9],
        [7, 14, 21, 7, 1, 1, 1, 4],
        [7, 6, 6, 9, 9, 7, 6, 6],
    ],
    [
        [11, 11, 9, 10, 6, 4, 6, 11],
        [15, 15, 14, 18, 14, 9, 11, 14],
        [21, 21, 18, 28, 29, 18, 17, 18],
        [14, 12, 12, 12, 15, 14, 13, 14],
        [11, 10, 9, 8, 11, 17, 15, 13],
        [9, 8, 6, 6, 8, 14, 15, 11],
        [7, 5, 3, 4, 9, 23, 21, 11],
        [5, 12, 20, 6, 1, 1, 1, 4],
        [5, 5, 5, 8, 7, 5, 4, 5],
    ],
];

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
    /// The title has `ty` on from `from` to `to` (0 to 1) on one of the days.
    pub(super) fn add(&mut self, family: Family, ty: i32, from: f32, to: f32) {
        let at = self.0.iter().position(|t| t.1 == ty).unwrap_or_else(|| {
            self.0.push((family, ty, [0.0; 8]));
            self.0.len() - 1
        });
        for (k, part) in self.0[at].2.iter_mut().enumerate() {
            let (a, b) = (k as f32 / 8.0, (k + 1) as f32 / 8.0);
            *part += (to.min(b) - from.max(a)).max(0.0);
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
    /// After rain mostly no new one for so many hours (winter in the Florida overhaul).
    pause: Option<i64>,
}

impl Odds {
    /// For season `rank`, which `has` weather for these families.
    pub(super) fn new(style: FlowStyle, rank: usize, menu: Types, wet_length: f32, has: [bool; N]) -> Self {
        let table = match style {
            FlowStyle::Natural => &NATURAL,
            FlowStyle::Eventful => &EVENTFUL,
        }[TIME_OF_YEAR[rank & 7]];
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
            for (f, of) in table.iter().enumerate() {
                let [a, b] = [of[hour / 3], of[(hour / 3 + 1) % 8]].map(f32::from);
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
        }
        let florida_winter = style == FlowStyle::Natural && menu.florida && rank < 2 && rain.is_none() && dry_rain > 0;
        Self { style, shares, there, links, set, wet_length, pause: florida_winter.then(|| 48 * 100 / i64::from(dry_rain)) }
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
/// How long a change takes: the least where the weather is on its way to something, and the most.
const CHANGE: [i64; 2] = [30 * MINUTE, 60 * MINUTE];
/// Before that nothing new begins.
const SETTLE: i64 = 20 * MINUTE;
/// A change and settling, in hours: what a weather lasts at the least.
const LEAST: f32 = (CHANGE[0] + CHANGE[1] + 2 * SETTLE) as f32 / 2.0 / HOUR as f32;
/// So much of a longer jump of the clock is gone through.
const CATCH_UP: i64 = 48 * HOUR;

fn hour_of(at: i64) -> f32 {
    at.rem_euclid(24 * HOUR) as f32 / HOUR as f32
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
    /// When it was wet last.
    wet: Option<i64>,
    /// Grows from 0 as [`Odds::leave`] says; at `bar` the weather goes on.
    ripe: f32,
    bar: f32,
    dice: u64,
}

impl Chain {
    /// The weather goes over from the one to the other and is `done` (0.0 to 1.0) of the way.
    pub(super) fn begin(from: Family, to: Family, done: f32, now: i64, seed: u64) -> Self {
        let len = (CHANGE[0] + CHANGE[1]) / 2;
        // How far in time that is ([`Self::done`] the other way round).
        let gone = 0.5 - ((1.0 - 2.0 * done.clamp(0.0, 1.0)).asin() / 3.0).sin();
        let start = now - (gone * len as f32).ceil() as i64;
        let mut new = Self { from, to, start, len, foreign: false, look: now, event: to != Clear, wet: None, ripe: 0.0, bar: 1.0, dice: seed | 1 };
        // Not quite random at first.
        (0..8).for_each(|_| _ = new.roll());
        new.bar = new.how_long();
        new
    }

    pub(super) fn to(&self) -> Family {
        self.to
    }

    /// When the last change began.
    pub(super) fn began(&self) -> i64 {
        self.start
    }

    /// How far the last change is, slowly at both ends.
    pub(super) fn done(&self, now: i64) -> f32 {
        let p = ((now - self.start) as f32 / self.len as f32).clamp(0.0, 1.0);
        p * p * (3.0 - 2.0 * p)
    }

    /// The last change is over now, if it was not.
    pub(super) fn arrive(&mut self, now: i64) {
        self.start = self.start.min(now - self.len);
        self.from = self.to;
    }

    /// Whether the type on now is none of the season's: then one of its own follows soon.
    pub(super) fn set_foreign(&mut self, foreign: bool) {
        self.foreign = foreign;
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
        self.look = self.look.max(now - CATCH_UP);
        while self.look <= now {
            let at = self.look;
            self.look += LOOK;
            let Some((to, len)) = self.goes_on(at, odds, hurricane(at)) else { continue };
            let change = Change { from: self.to, to, at, len, held: at - self.start - self.len };
            if wet(self.to as usize) || self.to == Hurricane {
                self.wet = Some(at);
            }
            self.event = to != Clear && (self.event || odds.is_event(to));
            if to != self.to {
                (self.ripe, self.bar) = (0.0, self.how_long());
            }
            (self.from, self.to, self.start, self.len, self.foreign) = (self.to, to, at, len, false);
            return Some(change);
        }
        None
    }

    /// Whether the weather goes on at second `at`: to what, and how long that takes.
    fn goes_on(&mut self, at: i64, odds: &Odds, hurricane: Option<Range<i64>>) -> Option<(Family, i64)> {
        let there = at - self.start - self.len;
        let (on, [quick, slow]) = (self.to as usize, CHANGE);
        if there < LOOK {
            return None;
        }
        if self.to == Hurricane {
            let over = hurricane.is_none_or(|w| at >= w.end);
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
        // The hour in the middle of the change.
        let came = if self.from == Hurricane { on } else { self.from as usize };
        let mut to = odds.leave(on, came, hour_of(at) + 0.4);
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
            let waits = self.wet.is_some_and(|w| at - w < pause * HOUR);
            (0..N).filter(|&f| wet(f)).for_each(|f| to[f] *= if waits { 0.1 } else { 2.2 });
        }
        let often: f32 = to.iter().sum();
        self.ripe += often / (1.0 - often * LEAST).max(0.02) * LOOK as f32 / HOUR as f32;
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
                let next = a == b || odds.links.iter().any(|l| (l.0.min(l.1), l.0.max(l.1)) == (a.min(b), a.max(b)));
                seen.wrong += usize::from(!next || !odds.there[b] || c.held < SETTLE || !(CHANGE[0]..=CHANGE[1]).contains(&c.len));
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
        Odds::new(style, rank, menu, 1.0, [true; N])
    }

    #[test]
    fn every_season_has_its_weather() {
        for (style, rank) in STYLES.into_iter().flat_map(|s| (0..8).map(move |r| (s, r))) {
            let odds = odds(style, rank, FLORIDA);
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
            assert!(less.all(Fog) < 0.75 * base.all(Fog) && less.all(Overcast) < 0.85 * base.all(Overcast));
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
            let [one, three] = [1.0, 3.0].map(|long| see(&Odds::new(style, rank, FLORIDA, long, [true; N]), 400));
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
        let odds = Odds::new(FlowStyle::Eventful, 1, FLORIDA, 1.0, has);
        let full = super::tests::odds(FlowStyle::Eventful, 1, FLORIDA);
        let sum = |of: &[Family]| of.iter().map(|&f| wanted(&full, f)).sum::<f32>();
        assert!((wanted(&odds, Shower) - sum(&[Shower, Rain, Storm])).abs() < 0.01 && (wanted(&odds, Many) - sum(&[Many, Wind])).abs() < 0.01);
        let seen = see(&odds, 300);
        assert!(seen.wrong == 0 && seen.dull == 0 && seen.all(Shower) > 10.0);
        // Overcast left out: a shower comes out of many clouds.
        let odds = super::tests::odds(FlowStyle::Natural, 5, Types { clouds: Some(0), ..FLORIDA });
        assert!(odds.links.iter().any(|l| (l.0, l.1) == (Many as usize, Shower as usize)) && odds.at_hand(Overcast) == Many);
        // Only fair weather: anything will do.
        let odds = Odds::new(FlowStyle::Eventful, 5, FLORIDA, 1.0, std::array::from_fn(|f| f < 2));
        assert!(see(&odds, 50).changes > 100 && odds.at_hand(Storm) == Few);
        let odds = Odds::new(FlowStyle::Natural, 5, FLORIDA, 1.0, std::array::from_fn(|f| f == Storm as usize));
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
        season.add(Clear, 1, 0.25, 0.75);
        season.add(Clear, 2, 0.75, 1.0);
        season.add(Clear, 2, 0.0, 0.25);
        season.add(Few, 3, 0.2, 0.6);
        season.add(Many, 4, 0.2, 0.6);
        season.add(Many, 5, 0.0, 0.1);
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
