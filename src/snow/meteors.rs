//! When which meteors of the picture in the sky are seen ([`super::sights`]). The shader has up to three of them in each slot of its time, and by chance when they
//! come, where they go and how bright they are. That chance goes by the slot and by the sky's number, so it can be told here before: the time is led from one slot
//! to another in which they are where the camera looks and burn out high enough over the horizon, with pauses as they are to be.

/// How many slots the shader's time has till it begins again (4096 s), and how long one is (s).
const SLOTS: f32 = 341.0;
const SLOT: f32 = 4096.0 / SLOTS;
/// Slots with small numbers: with larger ones that chance would hang on how a graphics card rounds.
const FIRST: u64 = 8;
/// How many come, as the shader is told: a few of a slot's three, or all of them. And whether they are the large green ones: none, or all.
const FEW: f32 = 0.85;
const ALL: f32 = 1.65;
const SMALL: f32 = -30.0;
const LARGE: f32 = 30.0;

/// From one large one to the next (s), and how long nothing comes after it, so that it is seen by itself.
const LARGE_EACH: [f32; 2] = [35.0, 55.0];
const LARGE_ALONE: [f32; 2] = [2.5, 4.0];
/// The pauses in quiet times and while many come (s). Many come soon after the first and then every so often, for so long (s).
const PAUSE: [f32; 2] = [1.2, 4.2];
const PAUSE_MANY: [f32; 2] = [0.1, 0.8];
const MANY_FROM: f32 = 14.0;
const MANY_EACH: f32 = 48.0;
const MANY_FOR: f32 = 15.0;

/// How far to the sides and up and down what the camera sees reaches, at the least (as tangents), and how high over the horizon a meteor has to be all the way (a sine).
const WIDE: f32 = 0.75;
const HIGH: f32 = 0.42;
const LOWEST: f32 = 0.17;
/// The time goes on again so long before one comes (s): twice that is the most it may be led from one place to another by.
const BEFORE: f32 = 0.08;
/// So often others are looked for.
const TRIES: u32 = 220;

/// One of a slot.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Meteor {
    /// When it comes in the slot, how long it burns and how long its trail is seen after that (s).
    comes: f32,
    burns: f32,
    fades: f32,
    /// How far from the radiant it comes (rad), how fast it goes away from it (rad/s), and which way about it (turns).
    from: f32,
    fast: f32,
    way: f32,
    /// It is there if so many are to come, or more.
    of: f32,
}

fn fract(x: f32) -> f32 {
    x - x.floor()
}

impl Meteor {
    /// The one with this number (0 to 2), by the shader's own chance.
    fn of(slot: f32, seed: f32, which: usize, large: bool) -> Meteor {
        let c = which as f32;
        let a = fract(slot * 0.618_034 + (0.17 + c * 0.12) + seed);
        let b = fract(slot * 0.754_877_7 + (0.53 + c * 0.137));
        let d = fract((a + 1.37) * (b + 2.11) * (41.7 + c * 9.3));
        let e = fract((b + 1.91) * (d + 1.13) * (53.1 + c * 7.7));
        let more = if large { 1.0 } else { 0.0 };
        Meteor {
            comes: a * (SLOT - 4.6),
            burns: 0.24 + 0.32 * e + 0.35 * more,
            fades: 0.025 + 0.03 * b + 0.03 * more,
            from: 0.22 + 0.95 * e,
            fast: 0.22 + 0.34 * d,
            way: fract(a * 8.0 + b),
            of: d * 0.999 / 0.62,
        }
    }

    fn ends(&self) -> f32 {
        self.comes + self.burns + self.fades * 6.0
    }

    /// Where it is so long after it came, for a radiant that is there.
    fn place(&self, radiant: [f32; 3], since: f32) -> [f32; 3] {
        let [x, y, z] = radiant;
        let i = 1.0 / (x * x + y * y + 1e-5).sqrt();
        let (e, f) = ([y * i, -x * i, 0.0], [-x * z * i, -y * z * i, (x * x + y * y) * i]);
        let (s, c) = (self.way * std::f32::consts::TAU).sin_cos();
        let (sa, ca) = (self.from + since.min(self.burns) * self.fast).sin_cos();
        std::array::from_fn(|k| radiant[k] * ca + (e[k] * c + f[k] * s) * sa)
    }
}

/// What the shader is told: the time, the sky's number, the radiant, how many come, and whether they are the large ones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Told {
    pub(super) time: f32,
    pub(super) seed: f32,
    pub(super) radiant: [f32; 3],
    pub(super) many: f32,
    pub(super) large: f32,
}

/// A slot whose meteors come now.
#[derive(Clone, Copy, Debug)]
struct Set {
    slot: f32,
    seed: f32,
    radiant: [f32; 3],
    many: f32,
    large: bool,
    /// Those that are there, by when they come.
    are: [Option<Meteor>; 3],
}

pub(super) struct Meteors {
    set: Option<Set>,
    /// The time in the slot, and how long nothing is to come yet (s).
    at: f32,
    waits: f32,
    /// How long it has gone on, and when the next large one is due (s).
    age: f32,
    large: f32,
    /// The radiant of the last ones.
    before: Option<[f32; 3]>,
    dice: u64,
}

impl Meteors {
    pub(super) const NONE: Meteors = Meteors { set: None, at: 0.0, waits: 0.0, age: 0.0, large: 22.0, before: None, dice: 1 };

    pub(super) fn new(seed: u64) -> Meteors {
        Meteors { dice: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1, waits: 1.0, ..Meteors::NONE }
    }

    fn draw(&mut self, [from, to]: [f32; 2]) -> f32 {
        self.dice ^= self.dice << 13;
        self.dice ^= self.dice >> 7;
        self.dice ^= self.dice << 17;
        from + (to - from) * ((self.dice >> 40) as f32 / (1u32 << 24) as f32)
    }

    fn many_come(&self) -> bool {
        self.age > MANY_FROM && (self.age - MANY_FROM).rem_euclid(MANY_EACH) < MANY_FOR
    }

    /// `took` s later. `strength`: how much of the shower there is (0 to 1); `ahead`: where the camera looks.
    pub(super) fn next(&mut self, took: f32, strength: f32, ahead: [f32; 3]) -> Told {
        self.age += took;
        if self.waits > 0.0 {
            self.waits -= took;
        } else if let Some(set) = self.set {
            self.at += took;
            let are = || set.are.iter().flatten();
            if !are().any(|m| (m.comes - BEFORE..m.ends()).contains(&self.at)) {
                let next = are().map(|m| m.comes - BEFORE * 0.5).filter(|c| *c > self.at).fold(f32::INFINITY, f32::min);
                if next.is_finite() {
                    // What is left of the slot till the next one is no longer a pause than others are.
                    self.waits = self.draw(PAUSE_MANY).min(next - self.at);
                    self.at = next;
                } else {
                    self.set = None;
                    self.waits = self.draw(if set.large { LARGE_ALONE } else if self.many_come() { PAUSE_MANY } else { PAUSE });
                }
            }
        }
        if self.set.is_none() && self.waits <= 0.0 && strength > 0.25 {
            let set = self.look_for(ahead);
            self.at = set.are.iter().flatten().map(|m| m.comes).fold(SLOT, f32::min) - BEFORE * 0.5;
            self.set = Some(set);
        }
        match self.set {
            Some(s) => Told { time: s.slot * SLOT + self.at.clamp(0.0, SLOT * 0.9999), seed: s.seed, radiant: s.radiant, many: s.many, large: if s.large { LARGE } else { SMALL } },
            None => Told { time: 0.0, seed: 0.0, radiant: [0.0, 0.6, 0.8], many: 0.0, large: SMALL },
        }
    }

    /// The best of many slots for whoever looks this way.
    fn look_for(&mut self, ahead: [f32; 3]) -> Set {
        let long = ahead.iter().map(|v| v * v).sum::<f32>().sqrt();
        let ahead = if (0.5..2.0).contains(&long) { ahead.map(|v| v / long) } else { [0.0, 1.0, 0.0] };
        // Whoever looks down still sees some of the sky at the top of the picture, if anywhere.
        let (heading, pitch) = (ahead[0].atan2(ahead[1]), ahead[2].clamp(-1.0, 1.0).asin().clamp(-0.1, 1.4));
        let look = to(heading, pitch);
        let (right, up) = ([heading.cos(), -heading.sin(), 0.0], to(heading, pitch + std::f32::consts::FRAC_PI_2));
        let large = self.age >= self.large;
        let many = if self.many_come() && !large { ALL } else { FEW };
        let mut best: Option<(f32, Set)> = None;
        for i in 0..TRIES {
            // They go on coming from where the last ones came, as long as that will do.
            let radiant = match self.before.filter(|_| i < TRIES / 2) {
                Some(r) => r,
                None => {
                    let (a, e) = (self.draw([-0.9, 0.9]), self.draw([0.6, 1.25]));
                    to(heading + a, e)
                }
            };
            let slot = ((self.draw([0.0, 1.0]) * FIRST as f32) as u64).min(FIRST - 1) as f32;
            let seed = self.draw([0.0, 1.0]);
            let mut are: [Option<Meteor>; 3] = std::array::from_fn(|c| Some(Meteor::of(slot, seed, c, large)).filter(|m| m.of < many));
            are.sort_by(|a, b| a.map_or(f32::INFINITY, |m| m.comes).total_cmp(&b.map_or(f32::INFINITY, |m| m.comes)));
            let there = are.iter().flatten().count();
            if there == 0 || (large && there != 1) {
                continue;
            }
            let good: f32 = are.iter().flatten().map(|m| {
                let ways = [0.1, 0.5, 1.0].map(|p| m.place(radiant, m.burns * p));
                if ways.iter().any(|w| w[2] < LOWEST) {
                    return -10.0;
                }
                let dot = |a: &[f32; 3], b: &[f32; 3]| (0..3).map(|k| a[k] * b[k]).sum::<f32>();
                let seen = ways.iter().filter(|w| {
                    let z = dot(w, &look);
                    z > 0.1 && (dot(w, &right) / z).abs() < WIDE && (dot(w, &up) / z).abs() < HIGH
                });
                let path = m.burns * m.fast;
                seen.count() as f32 / 3.0 * (0.7 + path.min(0.5)) - 0.2
            }).sum();
            if best.as_ref().is_none_or(|b| good > b.0) {
                best = Some((good, Set { slot, seed, radiant, many, large, are }));
            }
        }
        if large {
            self.large = self.age + self.draw(LARGE_EACH);
        }
        let set = best.map_or_else(|| Set { slot: 0.0, seed: 0.0, radiant: to(heading, 0.9), many: ALL, large: false, are: std::array::from_fn(|c| Some(Meteor::of(0.0, 0.0, c, false))) }, |b| b.1);
        self.before = Some(set.radiant);
        set
    }
}

/// The direction with this heading (from the north to the east) and so high over the horizon.
fn to(heading: f32, high: f32) -> [f32; 3] {
    [heading.sin() * high.cos(), heading.cos() * high.cos(), high.sin()]
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: f32 = 1.0 / 60.0;

    /// Which of a slot's are seen at this time.
    fn seen(t: &Told) -> Vec<(usize, Meteor, [f32; 3])> {
        let (slot, at) = ((t.time / SLOT).floor(), t.time.rem_euclid(SLOT));
        (0..3)
            .map(|c| (c, Meteor::of(slot, t.seed, c, t.large > 0.0)))
            .filter(|(_, m)| m.of < t.many && at > m.comes && at < m.ends())
            .map(|(c, m)| (c, m, m.place(t.radiant, at - m.comes)))
            .collect()
    }

    /// The camera looks at each of these for ten minutes: most of them are in its picture, none goes down to the horizon, there is one every few seconds,
    /// and what is seen goes on without a jump.
    #[test]
    fn they_come_where_the_camera_looks() {
        for (heading, pitch) in [(0.3f32, 0.2f32), (2.5, 0.0), (-1.4, 0.5), (4.0, -0.3), (1.0, 1.0)] {
            let look = to(heading, pitch);
            let (right, up) = ([heading.cos(), -heading.sin(), 0.0], to(heading, pitch + std::f32::consts::FRAC_PI_2));
            let dot = |a: &[f32; 3], b: &[f32; 3]| (0..3).map(|k| a[k] * b[k]).sum::<f32>();
            let mut m = Meteors::new(77);
            let (mut was, mut all, mut within, mut large, mut last, mut longest): (Option<Told>, u32, u32, Vec<f32>, f32, f32) = (None, 0, 0, Vec::new(), 0.0, 0.0);
            for i in 0..36_000 {
                let now = i as f32 * STEP;
                let t = m.next(STEP, (now / 10.0).min(1.0), look);
                assert!((0.0..4096.0).contains(&t.time) && t.radiant.iter().map(|v| v * v).sum::<f32>() - 1.0 < 1e-4);
                let is = seen(&t);
                assert!(is.iter().all(|s| s.2[2] > 0.1), "{heading} {pitch} {now}: {is:?}");
                if let Some(w) = was.as_ref().filter(|w| !seen(w).is_empty()) {
                    // Whatever is seen stays the same one and goes on.
                    let by = t.time - w.time;
                    let ended = seen(w).iter().all(|s| w.time.rem_euclid(SLOT) + 2.0 * STEP > s.1.ends());
                    assert!(ended || (t.seed == w.seed && t.radiant == w.radiant && t.large == w.large && (by - STEP).abs() < 2e-3), "{now}: {w:?} {t:?}");
                }
                let new: Vec<_> = is.iter().filter(|s| was.is_none_or(|w| !(w.seed == t.seed && seen(&w).iter().any(|o| o.0 == s.0)))).collect();
                for (_, one, place) in new {
                    all += 1;
                    longest = longest.max(now - last);
                    last = now;
                    let z = dot(place, &look);
                    within += u32::from(z > 0.1 && (dot(place, &right) / z).abs() < 0.9 && (dot(place, &up) / z).abs() < 0.47);
                    if t.large > 0.0 {
                        assert_eq!(is.len(), 1, "{now}");
                        large.push(now);
                    }
                    assert!(one.burns * one.fast < 1.0);
                }
                was = Some(t);
            }
            let a_minute = all as f32 / 10.0;
            assert!((14.0..45.0).contains(&a_minute) && longest < 13.0, "{heading} {pitch}: {a_minute} a minute, the longest without one {longest} s");
            // Whoever looks at the horizon sees only the lowest of the sky, and whoever looks down none of it.
            let least = if pitch < -0.2 { 0.0 } else if pitch < 0.1 { 0.4 } else { 0.7 };
            assert!(within as f32 >= all as f32 * least, "{heading} {pitch}: {within} of {all}");
            assert!((9..=18).contains(&large.len()) && large.windows(2).all(|w| w[1] - w[0] > 25.0), "{large:?}");
        }
    }

    /// Nothing comes before some of the shower is there, and a camera that looks nowhere is no harm.
    #[test]
    fn nothing_without_strength() {
        let mut m = Meteors::new(5);
        assert!((0..2000).all(|_| m.next(STEP, 0.0, [0.0; 3]).many == 0.0));
        assert!((0..2000).any(|_| m.next(STEP, 1.0, [f32::NAN, 0.0, 0.0]).many > 0.0));
    }
}
