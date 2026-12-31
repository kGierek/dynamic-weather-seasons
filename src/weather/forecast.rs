//! What the weather will be so many hours from now, for whoever asks the title: the phone's Weather
//! app. The title has two natives for its scripts, for the weather and for the rain to come, and
//! both look it up in its day plan. What this mod puts on screen is not what is planned there, so
//! it is answered here ([`ahead`]):
//!
//! - **With the Weather flow** a copy of it is run ahead and each change written down ([`Course`]).
//!   Its dice are part of it, so that is what comes, as long as nobody sleeps, loads or changes a
//!   choice. Another copy goes along with it: once the two are not the same, all is written anew.
//! - **Without it** the plan is gone through minute by minute, as the tick will, with the menu's
//!   changes on it ([`Plan`]): with what [`shown_in`] goes by, but in a copy.
//!
//! Nothing here changes what will be on screen.

use super::*;

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
/// Nobody is told more than that; the title's own plan has no end.
const MOST: i64 = 10 * DAY;
/// So much is written down at a time, as far as somebody asks for it.
const PART: i64 = 12 * HOUR;

/// What was written down.
#[derive(Default)]
pub(super) struct Cast {
    course: Option<Box<Course>>,
    plan: Option<Box<Plan>>,
}

/// What will be on screen `hours` from now: from what, to what and how far. `None`: the title's own
/// answer is right, or it cannot be said now. A script asks this, on its own thread and with a lock
/// of the title's: it does not wait for a tick that has the weather at that moment.
///
/// # Safety
/// `t` is the title.
pub(in crate::weather) unsafe fn ahead(t: &At, hours: f32) -> Option<(i32, i32, f32)> {
    let ahead = (hours * 3600.0) as i64;
    if !(-MOST..=MOST).contains(&ahead) {
        return None;
    }
    try_with(|c| unsafe { look_up(t, c, ahead) })?
}

/// [`ahead`] by seconds.
///
/// # Safety
/// As [`lead`].
pub(super) unsafe fn look_up(t: &At, c: &mut Climate, ahead: i64) -> Option<(i32, i32, f32)> {
    let mut cast = std::mem::take(&mut c.cast);
    let told = unsafe {
        match &c.flow {
            Some(flow) => Some(Course::of(&mut cast.course, t, flow, c.shuffle_days).at(t, flow.last + ahead)),
            None => Plan::of(&mut cast.plan, t, c).map(|(plan, now)| plan.at(t, now + ahead)),
        }
    };
    c.cast = cast;
    told
}

/// The weather flow's next days.
struct Course {
    /// Goes along with the flow.
    along: Flow,
    /// Is run ahead: until its `last`.
    ahead: Flow,
    /// The change on now and those to come: the chain as each begins, and its two types, all with a
    /// name.
    changes: Vec<(Chain, [i32; 2])>,
    outside: Outside,
}

/// What the flow goes by that is not its own: the menu's hurricanes, the days a shuffle moved it on
/// and the season that is to come.
type Outside = (Hurricanes, i32, Option<usize>);

impl Course {
    /// The one there is, if it still holds, or a new one.
    ///
    /// # Safety
    /// As [`lead`].
    unsafe fn of<'a>(was: &'a mut Option<Box<Self>>, t: &At, flow: &Flow, shuffle_days: i32) -> &'a mut Self {
        let outside = (crate::settings::hurricanes(), shuffle_days, crate::settings::next_season());
        let old = was.take().filter(|c| c.outside == outside).and_then(|c| unsafe { c.go_along(t, flow) });
        was.insert(old.unwrap_or_else(|| {
            #[cfg(test)]
            MADE.set(MADE.get() + 1);
            let types = unsafe { with_names(t, flow.types, &flow.season) };
            Box::new(Self { along: flow.clone(), ahead: flow.clone(), changes: vec![(flow.chain.clone(), types)], outside })
        }))
    }

    /// Lets `along` catch up with `flow`: `None` if that went another way.
    ///
    /// # Safety
    /// As [`lead`].
    unsafe fn go_along(mut self: Box<Self>, t: &At, flow: &Flow) -> Option<Box<Self>> {
        let by = |f: &Flow| (f.style, f.rank, f.menu, f.rain_length, f.from, f.pace);
        // The flow does not go through all of a jump of the clock that is too long.
        if by(&self.along) != by(flow) || !(0..DAY).contains(&(flow.last - self.along.last)) {
            return None;
        }
        while unsafe { self.along.next(t, flow.last, self.outside.1) }.is_some() {}
        self.along.last = flow.last;
        let begun = self.changes.partition_point(|c| c.0.began() <= flow.last);
        self.changes.drain(..begun.saturating_sub(1));
        (self.along.chain == flow.chain && self.along.types == flow.types).then_some(self)
    }

    /// The weather at in-game second `at`.
    ///
    /// # Safety
    /// As [`lead`].
    unsafe fn at(&mut self, t: &At, at: i64) -> (i32, i32, f32) {
        while self.ahead.last < at {
            unsafe { self.run(t) };
        }
        let on = self.changes.partition_point(|c| c.0.began() <= at).max(1) - 1;
        let (chain, [from, to]) = &self.changes[on];
        (*from, *to, chain.done(at))
    }

    /// Runs ahead a part further.
    ///
    /// # Safety
    /// As [`lead`].
    unsafe fn run(&mut self, t: &At) {
        let f = &mut self.ahead;
        let mut to = f.last + PART;
        // A new season waits for the night (unless he sleeps before, which nobody knows).
        if let Some(rank) = self.outside.2.map(|r| r as i32).filter(|&r| r != f.rank) {
            let night = if super::super::dark((f.last.rem_euclid(DAY) / MINUTE) as i32) {
                f.last
            } else {
                f.last.div_euclid(DAY) * DAY + i64::from(super::super::NIGHT_FROM) * MINUTE
            };
            if night > f.last {
                to = to.min(night);
            } else {
                unsafe { f.turn_to(t, rank) };
            }
        }
        while unsafe { f.next(t, to, self.outside.1) }.is_some() {
            self.changes.push((f.chain.clone(), unsafe { with_names(t, f.types, &f.season) }));
        }
        f.last = to;
    }
}

impl Flow {
    /// Season `rank` begins: it goes on from what is there, as [`take_flow`] has it.
    ///
    /// # Safety
    /// As [`lead`].
    unsafe fn turn_to(&mut self, t: &At, rank: i32) {
        self.rank = rank;
        let (season, tropical) = unsafe { season_types(t, rank, self.menu, self.from.every) };
        if season.has().contains(&true) {
            self.odds = Odds::new(self.style, rank as usize, self.menu, self.rain_length, season.has(), self.from.every).slowly(SLOWER);
            (self.season, self.tropical) = (season, tropical);
            let own = unsafe { self.is_own(t, self.types[1]) };
            self.chain.set_foreign(!own);
        }
    }
}

/// The types as the phone has a name for them, rather this season's.
///
/// # Safety
/// As [`lead`].
unsafe fn with_names(t: &At, types: [i32; 2], season: &Season) -> [i32; 2] {
    types.map(|ty| unsafe { crate::sky::with_name(t.base, ty, season.all().next().unwrap_or(ty)) })
}

/// The title's plan with the menu's changes on it.
struct Plan {
    goes_by: GoesBy,
    /// When the first minute is (in-game seconds since 1970).
    from: i64,
    /// What the changes are drawn in, and what time it is there.
    like: Climate,
    /// The types on there now, what is shown for them, and which of these are wet.
    on: [i32; 2],
    shown: [i32; 2],
    wet: [f32; 2],
    /// Each minute's weather.
    minutes: Vec<([i32; 2], f32)>,
}

/// The menu's choices of weather, hurricanes, which weathers each season has, the missions', how
/// long rain lasts, the title's own offset in time and days, a shuffle's days and the season.
type GoesBy = (Types, Hurricanes, crate::settings::WeathersFrom, bool, f32, f32, i32, i32, i32);

impl Plan {
    /// The one there is, if it still holds, or a new one, and what time it is. `None`: all is as the
    /// title has it, or there was no tick yet.
    ///
    /// # Safety
    /// As [`shown_in`].
    unsafe fn of<'a>(was: &'a mut Option<Box<Self>>, t: &At, c: &Climate) -> Option<(&'a mut Self, i64)> {
        use crate::settings as s;
        let (clk, own) = (c.last_clock?, c.own_offset.filter(|o| o.is_finite())?);
        let day_offset = unsafe { get::<i32>(t.g(t.w.globals.day_offset)) };
        let goes_by = (s::weather_types(), s::hurricanes(), s::weathers_from(), s::mission_weathers(), s::rain_length(), own, day_offset, c.shuffle_days, unsafe { rank_now(t) });
        if goes_by.0 == Types::default() && goes_by.1 == Hurricanes::Off && !goes_by.2.every && goes_by.2.lists == 0 && !goes_by.3 && goes_by.4 <= 1.0 {
            return None;
        }
        let now = unsafe { game_sec(t, &clk) };
        // It is made anew now and then: it does not know of missions.
        let old = was.take().filter(|p| p.goes_by == goes_by && (-MINUTE..HOUR).contains(&(now - p.from)));
        let plan = was.insert(old.unwrap_or_else(|| {
            #[cfg(test)]
            MADE.set(MADE.get() + 1);
            let mut then = clk;
            let wait = (60 - clk.second) % 60;
            unsafe { t.add_seconds(&mut then, wait) };
            let like = Climate {
                types: c.types,
                drawn: c.drawn.clone(),
                pastel: c.pastel.clone(),
                mixed: c.mixed.clone(),
                last_winter_wet: c.last_winter_wet,
                shuffle_days: c.shuffle_days,
                drift_sec: c.drift_sec,
                then: Some(then),
                ..Climate::default()
            };
            Box::new(Self { goes_by, from: now + i64::from(wait), like, on: [-1; 2], shown: [-1; 2], wet: [0.0; 2], minutes: Vec::new() })
        }));
        Some((plan, now))
    }

    /// The weather at in-game second `at`.
    ///
    /// # Safety
    /// As [`shown_in`].
    unsafe fn at(&mut self, t: &At, at: i64) -> (i32, i32, f32) {
        let i = ((at - self.from).max(0) / MINUTE) as usize;
        if i >= self.minutes.len() {
            // It draws as the tick does, but without a word.
            tracing::dispatcher::with_default(&tracing::Dispatch::none(), || {
                while i >= self.minutes.len() {
                    unsafe { self.minute(t) };
                }
            });
        }
        let ([from, to], p) = self.minutes[i];
        (from, to, p)
    }

    /// Writes down the next minute: what the title's update, [`remap_menu`] and [`longer_rain`] make of it.
    ///
    /// # Safety
    /// As [`shown_in`].
    unsafe fn minute(&mut self, t: &At) {
        let c = &mut self.like;
        let mut then = c.then.unwrap_or_default();
        let (length, own) = (self.goes_by.4, self.goes_by.5);
        let offset = own - c.drift_sec / 86_400.0 + c.shuffle_days as f32;
        let (mut day, mut out) = (SeasonDayState::default(), WeatherEvalOut::default());
        let mut at = then;
        unsafe {
            t.add_seconds(&mut at, (offset * 24.0 * 3600.0) as i32);
            t.eval_dynamic_at_date(&mut at, &mut day, &mut out);
        }
        let on = [out.prev_type as i32, out.next_type as i32];
        if on != self.on {
            self.on = on;
            let shown = on.map(|ty| unsafe { shown_in(t, c, ty) });
            c.drawn.retain(|d| on.contains(&d.0));
            c.pastel.retain(|p| on.contains(&p.0));
            c.mixed.retain(|m| on.contains(&m.0) || on.contains(&m.1));
            self.wet = shown.map(|ty| f32::from(u8::from(unsafe { crate::sky::sky_of(t.base, ty) } == Some(crate::snow::Sky::Wet))));
            self.shown = [0, 1].map(|i| unsafe { crate::sky::with_name(t.base, shown[i], on[i]) });
        }
        let wet = self.wet[0] * (1.0 - out.interp) + self.wet[1] * out.interp;
        if self.goes_by.0.florida && winter(self.goes_by.8) && wet >= 0.5 {
            c.last_winter_wet = Some(unsafe { game_sec(t, &then) });
        }
        c.drift_sec = held_back(c.drift_sec, MINUTE as f32, length, wet);
        self.minutes.push((self.shown, out.interp));
        unsafe { t.add_seconds(&mut then, MINUTE as i32) };
        c.then = Some(then);
    }
}

#[cfg(test)]
thread_local! {
    /// How often all was written anew.
    pub(super) static MADE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
