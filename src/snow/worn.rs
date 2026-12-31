//! How a wheel's track grows old, how it begins and ends, and how it goes on between two looks far apart.
//!
//! Each end of a wheel's line has a time of its own, so that a pass is one track however it was cut into lines: two
//! lines that meet have the same time there, and in between it goes over from the one to the other. What begins or ends
//! where no wheel would (a car the game puts there or takes away) has an end that is long over.
//!
//! What others' wheels left is not gone after its time but stays as a shallow old track, for as long as cars are
//! likely to have gone there: so roads look driven on before anybody is seen there. What lay for some seconds is no line
//! any more but part of the ground ([`layer`]).
//!
//! A way between two looks is made up only where all that is known of the vehicle says that it drove there ([`went`]).

use super::*;

/// How far the snow has closed in on an old track (0 to 1), and how long that stays (ms), in the second half of it less
/// and less. While snow falls it goes in the time a new one does.
pub(super) const WORN: f32 = 0.48;
pub(super) const WORN_STAYS: u64 = 10 * 60_000;
/// How much of its time is over once it is as old as that, and once the snow closes in on it again. From 2 on it is gone.
pub(super) const WORN_FROM: f64 = 0.5 + WORN as f64 * 0.5;
pub(super) const WORN_TILL: f64 = 1.5;
pub(super) const GONE_AT: f64 = 2.0;
/// Over so many m a track comes and goes where it begins or ends for no reason, but goes on nearby: the game moved the vehicle on by
/// some m, or one of its wheels had no ground for a while.
pub(super) const FADES: f32 = 3.0;
/// The same where the game put the vehicle on the road or took it away. Nobody is to see the place, as no wheel can have come down or
/// left the ground there: so it is as long as that, but no longer than half as far as it is from the camera.
pub(super) const FADES_LONG: f32 = 24.0;

/// Over how many m the track of a vehicle comes that the game puts there, so far (m) from the camera, or goes where it takes it away.
pub(super) fn fades_over(off: f32) -> f32 {
    (off * 0.5).clamp(FADES, FADES_LONG)
}
/// Lines are counted this often (ms), and one that was there at so many of these looks is part of the ground from then on: as
/// its vehicle may be gone by then, the end of its track is a line for so long.
const COUNTS: u64 = 5000;
const COUNTED: u64 = 3;
/// So many go over at each look at the wheels, and of many a part, which takes less than a ms.
pub(super) const AT_A_TIME: usize = 12;
pub(super) const OF_ALL: usize = 512;
/// How long the old ones stay now (0: there are none), as [`STAY_NOW`].
pub(super) static WORN_NOW: AtomicU64 = AtomicU64::new(0);

/// When an end of a line was rolled, by the time in the bubble or out of it (see [`IN`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Time {
    pub(super) inside: bool,
    pub(super) at: i64,
}

impl Time {
    fn of(at: u64) -> Time {
        let inside = is_in(at);
        Time { inside, at: if inside { at.wrapping_sub(IN) } else { at % OUT } as i64 }
    }

    /// As a line has it, whose time was `was`.
    fn whole(self, was: u64) -> u64 {
        if self.inside { IN.wrapping_add_signed(self.at) } else { self.at.max(1) as u64 | if is_in(was) { 0 } else { was & OUT } }
    }
}

/// How far the snow has closed in on a track (0 to 1) of whose time so much is over, if it stays on as an old one or not.
pub(super) fn late_at(used: f64, worn: bool) -> f32 {
    let late = (used * 2.0 - 1.0).clamp(0.0, 1.0) as f32;
    if worn { late.min(WORN) + (1.0 - WORN) * ((used - WORN_TILL) * 2.0).clamp(0.0, 1.0) as f32 } else { late }
}

/// How long a wheel's track stays, out of the bubble and in it: as it is, and then as an old one (0: it does not).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Life {
    pub(super) fresh: Stay,
    pub(super) worn: [u64; 2],
}

impl Life {
    /// By the times out of the bubble that hold now.
    pub(super) fn now(whose: Whose) -> Life {
        let worn = if whose == Whose::Others { WORN_NOW.load(Ordering::Relaxed) } else { 0 };
        Life { fresh: stay(whose).into(), worn: [worn; 2] }
    }

    fn end(&self, inside: bool) -> f64 {
        if self.worn[usize::from(inside)] == 0 { 1.0 } else { GONE_AT }
    }

    /// How much of it is over: up to 1 as it is, up to 2 as an old one.
    pub(super) fn used(&self, t: Time, now: u64) -> f64 {
        let i = usize::from(t.inside);
        let (over, fresh, worn) = ((now as i64 - t.at) as f64, self.fresh.0[i] as f64, self.worn[i] as f64);
        if worn == 0.0 || over <= fresh { over / fresh } else { 1.0 + (over - fresh) / worn }
    }

    /// The time (ms) by which so much of it is over.
    pub(super) fn over(&self, used: f64, inside: bool) -> i64 {
        let i = usize::from(inside);
        let (fresh, worn) = (self.fresh.0[i] as f64, self.worn[i] as f64);
        if worn == 0.0 || used <= 1.0 { used * fresh } else { fresh + (used - 1.0) * worn }.round() as i64
    }

    pub(super) fn is_gone(&self, t: Time, now: u64) -> bool {
        self.used(t, now) >= self.end(t.inside)
    }

    /// The time an end has from now on if it is in the bubble (`is`) or not, and all goes by `to`: as much of it is over
    /// as before ([`Stay::turn`]). `out`: it does not come in again.
    fn turn(&self, t: Time, is: bool, out: bool, to: &Life, now: u64) -> Time {
        let used = self.used(t, now).min(GONE_AT);
        let is = is && (t.inside || !out && used < to.end(true));
        let i = usize::from(is);
        if is == t.inside && self.fresh.0[i] == to.fresh.0[i] && self.worn[i] == to.worn[i] {
            return t;
        }
        Time { inside: is, at: now as i64 - to.over(used, is) }
    }

    /// How far the snow has closed in on it (0 to 1).
    pub(super) fn late(&self, t: Time, now: u64) -> f32 {
        late_at(self.used(t, now), self.worn[usize::from(t.inside)] != 0)
    }

    /// How much of it is over where only this part of it (0 to 1) is to be seen.
    fn fades(&self, part: f32) -> f64 {
        let late = f64::from((1.0 - part.clamp(0.0, 1.0)).powf(1.0 / FILLS));
        if self.worn[0] == 0 || late <= f64::from(WORN) { 0.5 + late * 0.5 } else { WORN_TILL + (late - f64::from(WORN)) / (1.0 - f64::from(WORN)) * 0.5 }
    }

    /// How old (ms) a new track is made that begins for no reason, after such a part (0 to 1) of the way over which it does.
    pub(super) fn begins(&self, part: f32) -> i64 {
        if part >= 1.0 { 0 } else { self.over(self.fades(part), false) }
    }

    /// When it looks another way than at a time before: once the snow closes in, and then in steps of such a `part` of
    /// its time, less some `slack`. An old one stays as it is for long.
    pub(super) fn turns(&self, t: Time, since: u64, part: u64, slack: u64) -> u64 {
        let i = usize::from(t.inside);
        let at = |used: f64| (t.at + self.over(used, t.inside)).max(0) as u64;
        let step = |of: u64| since + (of / part).saturating_sub(slack);
        if self.worn[i] == 0 {
            return at(0.5).max(step(self.fresh.0[i]));
        }
        match self.used(t, since) {
            GONE_AT.. => u64::MAX,
            WORN_TILL.. => step(self.worn[i]).min(at(GONE_AT)).max(since + 1),
            WORN_FROM.. => at(WORN_TILL).max(since + 1),
            _ => at(0.5).max(step(self.fresh.0[i])),
        }
    }
}

/// Above a line's pass: whether its beginning is in the bubble, at how many looks it was there ([`COUNTED`]), and the time
/// of its beginning (0: that of the line).
const INSIDE: u64 = 1 << 16;
const LOOKED: u32 = 17;
const BEGAN: u32 = 19;

impl Line {
    /// Whether a wheel rolled it, that did not dig.
    pub(super) fn is_rolled(&self) -> bool {
        self.pass as u16 != 0 && !self.pressed
    }

    /// The times of both its ends.
    pub(super) fn times(&self) -> [Time; 2] {
        let (end, at) = (Time::of(self.at), self.pass as i64 >> BEGAN);
        [if at == 0 { end } else { Time { inside: self.pass & INSIDE != 0, at } }, end]
    }

    pub(super) fn timed(self, [a, b]: [Time; 2]) -> Line {
        let low = self.pass & (0xFFFF | COUNTED << LOOKED);
        let its = if a.at == 0 { 1 } else { a.at } << BEGAN;
        Line { at: b.whole(self.at), pass: if a == b { low } else { low | its as u64 | if a.inside { INSIDE } else { 0 } }, ..self }
    }

    /// The same from its other end.
    fn turned(self) -> Line {
        let [a, b] = self.times();
        Line { a: self.b, b: self.a, z: [self.z[1], self.z[0]], tread: [self.tread[1], self.tread[0]], ..self }.timed([b, a])
    }

    /// Goes by other times (`to`) from now on, each end by whether it is in the bubble.
    pub(super) fn go_by(&mut self, was: &Life, bubble: &Bubble, to: &Life, now: u64) {
        let out = !is_in(self.at) && self.at >= OUT;
        let (times, ends) = (self.times(), [self.a, self.b]);
        *self = self.timed([0, 1].map(|i| was.turn(times[i], bubble.holds(ends[i], times[i].inside), out, to, now)));
    }

    /// Goes out of the bubble for good ([`Stay::goes_out`]).
    pub(super) fn go_out(&mut self, life: &Life, now: u64) {
        let times = self.times().map(|t| Time { inside: false, at: now as i64 - life.over(life.used(t, now).clamp(0.5, GONE_AT), false) });
        *self = self.timed(times);
        self.at |= OUT;
    }

    /// It goes by the time of others' from now on, looking as it does by `was`, and is part of the ground soon.
    pub(super) fn joins(&mut self, was: &Life, to: &Life, now: u64) {
        let times = self.times().map(|t| {
            let late = f64::from(was.late(t, now));
            let used = if late <= 0.0 { was.used(t, now).min(0.5) } else if late <= f64::from(WORN) { 0.5 + late * 0.5 } else { WORN_TILL + (late - f64::from(WORN)) / (1.0 - f64::from(WORN)) * 0.5 };
            Time { at: now as i64 - to.over(used, t.inside), ..t }
        });
        *self = Line { whose: Whose::Others, ..*self }.timed(times);
        self.pass |= COUNTED << LOOKED;
    }

    /// Of one of its ends no more than such a `part` (0 to 1) is seen from now on.
    fn fade(&mut self, end: usize, part: f32, life: &Life, now: u64) {
        let mut times = self.times();
        let used = life.fades(part);
        if part < 1.0 && life.used(times[end], now) < used {
            times[end].at = now as i64 - life.over(used, times[end].inside);
            // The time of a line is not before all time; that of its beginning may be.
            let before = times[1].at < 1 && !times[1].inside;
            *self = if before { self.turned().timed([times[1], times[0]]) } else { self.timed(times) };
        }
    }
}

impl Bubble {
    pub(super) fn life(&self, whose: Whose) -> Life {
        Life { fresh: self.stay(whose), worn: self.worn_for(whose) }
    }

    /// How long an old one stays: in the bubble no shorter than all does.
    pub(super) fn worn_for(&self, whose: Whose) -> [u64; 2] {
        if whose != Whose::Others || self.worn == 0 { [0; 2] } else { [self.worn, self.worn.max(self.stays.of(whose))] }
    }
}

impl Store {
    /// The line a wheel ended there, that is not the one it went on with from there (`on`: where that one ends).
    fn ended(&mut self, p: [f32; 2], on: Option<[f32; 2]>) -> Option<&mut Line> {
        self.squares.get_mut(&Store::square(p))?.iter_mut().rev().find(|l| l.is_rolled() && l.b == p && l.a != p && Some(l.a) != on)
    }

    /// A track ends here for no reason: it comes to that bit by bit, `over` so many m. Its lines that are others now.
    pub(super) fn ends(&mut self, mut p: [f32; 2], over: f32, now: u64) -> Vec<Line> {
        let (mut far, mut out, lives) = (0.0, Vec::new(), [Whose::Others, Whose::Player].map(|whose| self.bubble.life(whose)));
        let mut on = None;
        // (Round a bend its lines are short.)
        while far < over && out.len() < 64 {
            let Some(l) = self.ended(p, on) else { break };
            let (from, long, life) = (l.a, (l.a[0] - l.b[0]).hypot(l.a[1] - l.b[1]), lives[usize::from(l.whose == Whose::Player)]);
            l.fade(0, (far + long) / over, &life, now);
            let end = usize::from(l.b == p);
            l.fade(end, far / over, &life, now);
            out.push(*l);
            (on, p, far) = (Some(p), from, far + long);
        }
        out
    }

    /// What lay there for some seconds becomes part of the ground, looking as it does; while the snow closes in on it that has to
    /// wait. The narrow groove of a round tyre stays a line: the ground's points have no room for it. The end of a track whose wheel is still there (`live`: where the lines not kept yet begin) does so only once that
    /// went on: it may yet come to nothing. No more than so many do at once.
    pub(super) fn settle(&mut self, now: u64, most: usize) {
        let life = self.bubble.life(Whose::Others);
        if life.worn[0] == 0 {
            return;
        }
        let counts = now >= self.next_count;
        if counts {
            self.next_count = now + COUNTS;
            for mut p in std::mem::take(&mut self.live) {
                let (mut far, mut on) = (0.0, None);
                while far < FADES_LONG && let Some(l) = self.ended(p, on) {
                    l.pass &= !(COUNTED << LOOKED);
                    far += (l.a[0] - l.b[0]).hypot(l.a[1] - l.b[1]).max(0.01);
                    (on, p) = (Some(p), l.a);
                }
            }
        }
        let closes = |t: &Time| !t.inside && (0.5..WORN_FROM).contains(&life.used(*t, now));
        let mut goes = Vec::new();
        for v in self.squares.values_mut() {
            v.retain_mut(|l| {
                if !l.is_rolled() || l.is_round() || l.whose != Whose::Others {
                    return true;
                }
                let looks = l.pass >> LOOKED & COUNTED;
                if looks == COUNTED && goes.len() < most && !l.times().iter().any(closes) {
                    goes.push(*l);
                    return false;
                }
                if counts && looks < COUNTED {
                    l.pass += 1 << LOOKED;
                }
                true
            });
        }
        if goes.is_empty() {
            return;
        }
        self.squares.retain(|_, v| !v.is_empty());
        self.count[0] -= goes.len();
        for l in &goes {
            self.layer.draw(l, l.times().map(|t| life.used(t, now)), &self.bubble, now);
        }
    }

    /// Whether a new line is kept, if it changed so `little` for others to be: with many about none is that did, but for
    /// what wheels roll, as those become part of the ground.
    pub(super) fn keeps(&mut self, l: &Line, little: bool) -> bool {
        let little = little && !(l.is_rolled() && self.bubble.worn > 0) && self.crowded(l);
        if l.is_sole() { self.makes_room(l, little) } else { !little }
    }
}

/// A step between two looks no longer than this (m) is what the wheels rolled: nobody could tell. A longer one has to be as
/// long as the vehicle is fast. From the second on it is made up of parts of about so many m, for the way may bend.
pub(super) const NUDGE: f32 = 0.5;
const SPARSE: f32 = 2.5;
const SPARSE_PARTS: f32 = 1.0;
/// The farthest vehicles are looked at each 60 to 120 ms, a frame may be held up as long again, and the game itself moves
/// those far off on only each some frames. What took longer than this (ms), or went farther (m), is not known well enough.
const LATEST: u64 = 650;
pub(super) const FARTHEST: f32 = 18.0;
/// It went there if that is as far as its speed says, but for so many m, the way of so many s (each place is up to a frame old)
/// and such a part of it; and if it faced no more than this beside its way at both ends (radians). Where it is not known to
/// face so, sliding, it may be so far beside the way it went before (m, and that part of the way).
const OFF: f32 = 0.3;
const OFF_S: f32 = 0.06;
const OFF_PART: f32 = 0.1;
const BESIDE: f32 = 0.35;
const ASIDE_OF: [f32; 2] = [0.2, 0.25];
/// Far off the game moves cars on in uneven steps, so their speed does not say how far one goes at a time. One that drives (faster than so many m/s) and faced along
/// its way at both ends, but for so much (radians), went straight on: for no longer than this (ms), no farther than that (m), and no farther than so many times the way
/// of its speed and so many m.
const DRIVES: f32 = 2.0;
const STRAIGHT: f32 = 0.08;
const STRAIGHT_LATEST: u64 = 2000;
const STRAIGHT_FARTHEST: f32 = 45.0;
const STRAIGHT_TIMES: f32 = 2.5;
const STRAIGHT_OFF: f32 = 8.0;
/// No vehicle is faster (m/s). How fast it goes by its places is measured over so many ms.
const FASTEST: f32 = 80.0;
const MEASURES: u64 = 90;
/// A wheel whose step is so much another one than that of all of them (m) was put there, or is no more on its vehicle.
pub(super) const ODD: f32 = 1.0;
/// So long (ms) a wheel far off may be without the ground under it: the game does not always say what is there. And so long
/// one of others near the camera, as it hops over a kerb.
pub(super) const WITHOUT: u64 = LATEST;
pub(super) const HOPS: u64 = 80;

/// Why a way is not made up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Why {
    /// It was seen there too long ago, or too far off.
    Late,
    Far,
    /// It does not go as fast as that, or another way.
    Speed,
    Aside,
}

/// How a vehicle went on from one look to the next one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Went {
    /// As its wheels say.
    On,
    /// Far: it faced these ways then and now, and so many parts are made of it.
    Far([[f32; 2]; 2], usize),
    /// It did not, as far as is known: the game put it there.
    Put(Why),
}

/// What is known of a vehicle from the looks before.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Seen {
    /// Which one it is, by its number and how often that was given.
    pub(super) id: Option<u32>,
    /// When it was looked at last.
    pub(super) looked: u64,
    /// Which way and how fast it went by its places lately (m/s), if that is known, and what is measured of the next moments.
    pub(super) goes: Option<[f32; 2]>,
    pub(super) by: [f32; 2],
    pub(super) ms: u64,
    /// It was there for no reason: how much it came since (from 1 on all) of the way over which all its wheels' tracks begin bit by
    /// bit, and how long that way is (m).
    pub(super) begun: f32,
    pub(super) over: f32,
    /// For the log: when and where it was found, and when and where its first wheel was last before they all lost the ground.
    pub(super) found: (u64, [f32; 2]),
    pub(super) left: Option<(u64, [f32; 2])>,
}

impl Seen {
    /// One that was looked at now for the first time.
    pub(super) fn new(id: Option<u32>, now: u64) -> Seen {
        Seen { id, looked: now, over: FADES, ..Seen::default() }
    }

    /// It is there for no reason that is to be seen, and its tracks begin over so many m from here on.
    pub(super) fn appears(&mut self, over: f32) {
        (self.begun, self.over) = (0.0, over);
    }

    /// Why its track begins there now.
    pub(super) fn why(&mut self, at: [f32; 2], now: u64) -> String {
        let since = |(when, p): (u64, [f32; 2])| (now.saturating_sub(when) as f32 / 1000.0, (p[0] - at[0]).hypot(p[1] - at[1]));
        match self.left.take().map(since) {
            Some((s, m)) => format!("its wheels had no ground, or it was too far off, for {s:.1} s and {m:.0} m"),
            None => {
                let (s, m) = since(self.found);
                format!("its vehicle was first seen {s:.1} s before, {m:.0} m from there")
            }
        }
    }

    /// It went on so far (m).
    pub(super) fn went(&mut self, by: f32) {
        self.begun += by / self.over.max(0.01);
    }

    /// Its wheels went so far (m, in the mean) since they came to where they were, or were put there.
    pub(super) fn moved(&mut self, by: [f32; 2], ms: u64, put: bool) {
        if put {
            // Not on from before: only this says how it goes from here on.
            (self.by, self.ms) = ([0.0; 2], 0);
        }
        (self.by, self.ms) = ([self.by[0] + by[0], self.by[1] + by[1]], self.ms + ms);
        if put || self.ms >= MEASURES {
            let goes = self.by.map(|v| v * 1000.0 / self.ms.max(1) as f32);
            self.goes = Some(goes).filter(|v| v[0].hypot(v[1]) < FASTEST);
            (self.by, self.ms) = ([0.0; 2], 0);
        }
    }

    /// They have not gone on for so long (ms).
    pub(super) fn stands(&mut self, ms: u64) {
        if ms > LATEST {
            (self.goes, self.by, self.ms) = (Some([0.0; 2]), [0.0; 2], 0);
        }
    }
}

/// How fast a vehicle goes (m/s) by two of its wheels, the first and the last: as they are at opposite corners, how it turns
/// is not in it. The game gives each wheel its vehicle's own speed, whether there is ground under it or not.
pub(super) fn fast(wheels: &[(usize, Contact)]) -> Option<f32> {
    let of = |w: usize| rd::<[f32; 2]>(rd::<usize>(w + WHEEL_TURNS).filter(|&s| s > 0x10000)? + 0x50);
    let (a, b) = (of(wheels.first()?.0)?, of(wheels.last()?.0)?);
    Some((a[0] + b[0]).hypot(a[1] + b[1]) * 0.5).filter(|v| *v < FASTEST * 1.5)
}

/// Which vehicle a set of wheels is of: another one may have the same number later, but not as often given.
pub(super) fn id_of(set: usize) -> Option<u32> {
    rd::<u32>(marks::entity_of(set)? + 0x9C)
}

/// `steps`: from where to where its wheels went; `ahead`: which way it faces, if that is known; `last`: when its wheels came
/// to where they were; `fast`: how fast it goes now by its wheels (m/s), if they say so; `his`: the player's own is there to
/// be seen all the time, and nothing is made up of its way.
pub(super) fn went(steps: &[[[f32; 2]; 2]], ahead: [f32; 2], seen: &Seen, (last, now): (u64, u64), fast: Option<f32>, his: bool) -> Went {
    let mean = |of: &dyn Fn(&[[f32; 2]; 2]) -> [f32; 2]| [0, 1].map(|i| steps.iter().map(|s| of(s)[i]).sum::<f32>() / steps.len().max(1) as f32);
    let most = steps.iter().map(|[a, b]| (b[0] - a[0]).hypot(b[1] - a[1])).fold(0.0, f32::max);
    if most < NUDGE {
        return Went::On;
    }
    let (from, to) = (mean(&|s| s[0]), mean(&|s| s[1]));
    let by = [to[0] - from[0], to[1] - from[1]];
    let long = by[0].hypot(by[1]);
    if long < most * 0.5 {
        return Went::Put(Why::Aside); // turned about where it is
    }
    // Since it was looked at last, or since it was moved on last if the game does that only now and then.
    let times = [now.saturating_sub(seen.looked), now.saturating_sub(last)].map(|ms| ms.max(5));
    let before = seen.goes.map(|v| v[0].hypot(v[1]));
    let speeds = [fast, before, fast.zip(before).map(|(a, b)| (a + b) * 0.5)];
    let along = by.map(|v| v / long);
    // How its wheels lie to each other says better which way it faced than the way it went lately.
    let near = if ahead == [0.0; 2] { along } else { let back = (ahead[0] * by[0] + ahead[1] * by[1]).signum(); ahead.map(|v| v * back) };
    let pairs = steps.iter().enumerate().flat_map(|(i, a)| steps[i + 1..].iter().map(move |b| [b[0][0] - a[0][0], b[0][1] - a[0][1]]));
    let faces = pairs.map(|v| (v, v[0].hypot(v[1]))).filter(|(_, l)| *l > 1.0).map(|(v, l)| { let on = (v[0] * near[0] + v[1] * near[1]) / l; (v.map(|v| v / l * on.signum()), on.abs()) });
    let by_wheels = faces.max_by(|a, b| a.1.total_cmp(&b.1)).filter(|f| f.1 > 0.94);
    let from_there = by_wheels.map_or(near, |f| f.0);
    let (mut across, mut with) = (0.0, 0.0);
    for [p, q] in steps {
        let (p, q) = ([p[0] - from[0], p[1] - from[1]], [q[0] - to[0], q[1] - to[1]]);
        across += p[0] * q[1] - p[1] * q[0];
        with += p[0] * q[0] + p[1] * q[1];
    }
    let (sin, cos) = across.atan2(with).sin_cos();
    let here = [from_there[0] * cos - from_there[1] * sin, from_there[0] * sin + from_there[1] * cos];
    let beside = |v: [f32; 2]| (v[0] * along[1] - v[1] * along[0]).atan2(v[0] * along[0] + v[1] * along[1]).abs();
    let most_beside = beside(from_there).max(beside(here));
    let drives = speeds.iter().flatten().copied().fold(0.0, f32::max);
    let in_time = |ms: u64| ms <= STRAIGHT_LATEST && long <= STRAIGHT_TIMES * drives * ms as f32 / 1000.0 + STRAIGHT_OFF;
    let straight = !his && drives > DRIVES && by_wheels.is_some() && most_beside <= STRAIGHT && long <= STRAIGHT_FARTHEST && times.into_iter().any(in_time);
    if !straight {
        if long > if his { JUMP } else { FARTHEST } {
            return Went::Put(Why::Far);
        }
        if times.iter().all(|ms| *ms > LATEST) {
            return Went::Put(Why::Late);
        }
        let fits = |ms: u64, fast: f32| ms <= LATEST && (long - fast * ms as f32 / 1000.0).abs() <= OFF + OFF_S * fast + OFF_PART * long;
        if !speeds.iter().flatten().any(|fast| times.iter().any(|ms| fits(*ms, *fast))) {
            return Went::Put(Why::Speed);
        }
    }
    let faced = most_beside <= BESIDE;
    if his || long < SPARSE {
        // One that slides goes on as it did.
        let slid = seen.goes.is_some_and(|v| v[0] * by[0] + v[1] * by[1] > 0.0 && (v[0] * by[1] - v[1] * by[0]).abs() <= (ASIDE_OF[0] + ASIDE_OF[1] * long) * v[0].hypot(v[1]));
        return if faced || slid { Went::On } else { Went::Put(Why::Aside) };
    }
    if faced { Went::Far([from_there, here], (long / SPARSE_PARTS).ceil() as usize) } else { Went::Put(Why::Aside) }
}

/// What the log is told of the ways made up between two looks, each minute there were any, and only so many times.
#[derive(Default)]
pub(super) struct MadeUp {
    many: u32,
    long: f32,
    longest: f32,
    latest: u64,
    refused: [u32; 4],
    /// How many vehicles went though their wheels said they stood, and how far (m) they went where only their bodies said so.
    still: u32,
    pub(super) by_body: f32,
    next: u64,
    said: u32,
    /// What the ground has of tracks (bytes).
    pub(super) ground: usize,
}

impl MadeUp {
    const EVERY: u64 = 60_000;
    const TIMES: u32 = 30;

    /// How one went on, so far (m) in so many ms, and how fast its wheels say it is (m/s).
    pub(super) fn count(&mut self, went: &Went, long: f32, ms: u64, fast: Option<f32>) {
        match went {
            Went::Far(..) => {
                (self.many, self.long) = (self.many + 1, self.long + long);
                (self.longest, self.latest) = (self.longest.max(long), self.latest.max(ms));
            }
            Went::Put(why) => self.refused[*why as usize] += 1,
            Went::On => {}
        }
        self.still += u32::from(!matches!(went, Went::Put(_)) && long * 1000.0 > ms as f32 * 3.0 && fast.is_some_and(|fast| fast * ms as f32 * 4.0 < long * 1000.0));
    }

    /// A line for the log, if it is time for one.
    pub(super) fn says(&mut self, now: u64) -> Option<String> {
        if now < self.next || self.said >= Self::TIMES || self.many == 0 && self.refused == [0; 4] && self.by_body == 0.0 {
            return None;
        }
        let [late, far, speed, aside] = self.refused;
        let says = format!(
            "{} ways between two looks made up (mean {:.1} m, longest {:.1} m, {} ms at most), {} refused: {late} too long ago, {far} too far, {speed} not as fast as it goes, {aside} not the way it goes; {} looks at one that went while its wheels said it stood; {:.0} m of ways with no ground under any wheel; {:.1} MB of tracks in the ground",
            self.many, self.long / self.many.max(1) as f32, self.longest, self.latest, self.refused.iter().sum::<u32>(), self.still, self.by_body, self.ground as f32 / 1_048_576.0
        );
        *self = MadeUp { next: now + Self::EVERY, said: self.said + 1, ground: self.ground, ..MadeUp::default() };
        Some(says)
    }
}

/// Where tracks begin and end for no reason, and why: the log is told of one once the camera comes close to it.
#[derive(Default)]
pub(super) struct Loose {
    /// Where, whether it begins there, when that was, how far it was from the camera then (m), and why.
    all: VecDeque<([f32; 2], bool, u64, f32, String)>,
    said: u32,
}

impl Loose {
    const CLOSE: f32 = 15.0;
    const MOST: usize = 500;
    const TIMES: u32 = 30;
    /// The wheels of one vehicle are no farther from each other than this (m).
    const ONE: f32 = 15.0;

    pub(super) fn add(&mut self, at: [f32; 2], begins: bool, now: u64, cam: [f32; 3], why: impl FnOnce() -> String) {
        let off = |p: [f32; 2]| (p[0] - at[0]).hypot(p[1] - at[1]);
        if self.said >= Self::TIMES || self.all.back().is_some_and(|l| (l.1, l.2) == (begins, now) && off(l.0) < Self::ONE) {
            return;
        }
        if self.all.len() >= Self::MOST {
            self.all.pop_front();
        }
        self.all.push_back((at, begins, now, off([cam[0], cam[1]]), why()));
    }

    #[cfg(test)]
    pub(super) fn all(&self) -> Vec<String> {
        self.all.iter().map(|l| format!("{:.0} {} {:.0} m: {}", l.0[0], if l.1 { "begins" } else { "ends" }, l.3, l.4)).collect()
    }

    /// A line for the log, if the camera is close to one.
    pub(super) fn says(&mut self, cam: [f32; 3], now: u64) -> Option<String> {
        let off = |p: [f32; 2]| (p[0] - cam[0]).hypot(p[1] - cam[1]);
        let i = self.all.iter().position(|l| off(l.0) < Self::CLOSE)?;
        let (at, begins, when, was, why) = self.all.remove(i)?;
        self.said += 1;
        Some(format!("{:.0} m from the camera a track {} {:.0} s ago, {was:.0} m from it then: {why}", off(at), if begins { "began" } else { "ended" }, now.saturating_sub(when) as f32 / 1000.0))
    }
}

/// Where a wheel was on its way from `a` to `b`, after such a part of it, as its vehicle faced these ways at both.
pub(super) fn between(a: [f32; 2], b: [f32; 2], faces: [[f32; 2]; 2], t: f32) -> [f32; 2] {
    let long = (b[0] - a[0]).hypot(b[1] - a[1]);
    let (t2, t3) = (t * t, t * t * t);
    [0, 1].map(|i| a[i] * (2.0 * t3 - 3.0 * t2 + 1.0) + b[i] * (3.0 * t2 - 2.0 * t3) + long * (faces[0][i] * (t3 - 2.0 * t2 + t) + faces[1][i] * (t3 - t2)))
}
