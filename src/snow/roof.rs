//! Whether something is above a vehicle that stands: below a canopy or in a garage no snow lands on it.
//!
//! The worker asks for each vehicle once ([`Roofs::of`]), again where it stands elsewhere, and the script's thread has the
//! game look for the map and for objects straight above it ([`frame`]). The game answers a frame or more later, so
//! nothing here waits: until the answer is there it is [`Above::Waits`], for so long at most.

use std::collections::HashMap;
#[cfg(not(test))]
use std::sync::Mutex;

use crate::vh::Api;

/// (from, to, what, entity to leave out, options): a ray; its number, or 0.
const START: u64 = 0xC22B_06F1_8116_0A27;
/// (number, -> hit, -> where, -> which way it faces, -> entity, 0): 2 once it is done, 1 before that, 0 if there is none.
/// It is to be asked for in each frame, or it is dropped.
const RESULT: u64 = 0xAEF7_04E2_1217_5383;
/// The map, objects and glass. Leaves have a number of their own (0x100), as have vehicles and people.
const WHAT: u64 = 1 | 0x10 | 0x40;
/// What can be seen through does not count.
const OPTIONS: u64 = 2;
/// It looks from so far over the vehicle up to so far over that (m).
const OVER: f32 = 0.3;
const HIGH: f32 = 12.0;
/// At these places along it (parts of its length from the middle): only what is above all of them is a roof, not a lamp's arm or
/// a cable.
const ALONG: [f32; 2] = [-0.3, 0.3];
/// So many vehicles are looked at in one frame, and one is tried so often.
const AT_ONCE: usize = 3;
const TRIES: u8 = 3;
/// No answer for so long (ms): it is taken to have none above it until there is one.
const WAITS: u64 = 1500;
/// From farther than this (m) nothing is asked. The map may not be there yet from afar, so that nothing was found counts only
/// from `near` on; before that it is asked again each time it is nearer by this part.
const FROM: f32 = 120.0;
const NEARER: f32 = 0.6;
/// Farther off than this (m) from where it was asked it stands elsewhere.
const SAME: f32 = 1.0;
/// So many answers are kept.
const MOST: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Above {
    Roof,
    Nothing,
    Waits,
}

/// Which vehicle, where it stood, and from where to look up.
#[derive(Clone, Copy)]
struct Job {
    id: u32,
    at: [f32; 3],
    from: [[f32; 3]; 2],
    /// How far from the camera that is (m).
    far: f32,
    tries: u8,
}

#[derive(Default)]
struct Queue {
    /// The script's thread answers.
    ready: bool,
    asked: Vec<Job>,
    /// Those the game looks at now: the rays' numbers, and what they hit once that is known.
    runs: Vec<(Job, [(u64, Option<bool>); 2])>,
    done: Vec<(u32, [f32; 3], bool)>,
}

#[cfg(not(test))]
static QUEUE: Mutex<Option<Queue>> = Mutex::new(None);
#[cfg(test)]
thread_local! {
    static QUEUE: std::cell::RefCell<Queue> = std::cell::RefCell::default();
}

#[cfg(not(test))]
fn with<T>(f: impl FnOnce(&mut Queue) -> T) -> T {
    f(QUEUE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get_or_insert_default())
}
#[cfg(test)]
fn with<T>(f: impl FnOnce(&mut Queue) -> T) -> T {
    QUEUE.with_borrow_mut(f)
}

trait Natives {
    fn ask(&self, id: u64, cells: &[u64]) -> u64;
    fn has(&self, id: u64) -> bool;
}

impl Natives for Api {
    fn ask(&self, id: u64, cells: &[u64]) -> u64 {
        self.native(id, cells)
    }
    fn has(&self, id: u64) -> bool {
        self.has_native(id)
    }
}

/// On the script's thread, once a frame.
pub(crate) fn frame(api: &Api) {
    with(|q| q.step(api));
}

/// The game writes 16 bytes at once.
#[repr(C, align(16))]
#[derive(Default)]
struct Out([u64; 2]);

fn vec3(v: [f32; 3]) -> [u64; 2] {
    // The fourth float must be 0: the game takes squares of the map from it.
    let bits = v.map(|v| u64::from(v.to_bits()));
    [bits[0] | bits[1] << 32, bits[2]]
}

impl Queue {
    fn step(&mut self, n: &impl Natives) {
        if !self.ready {
            self.ready = n.has(START) && n.has(RESULT);
            if !self.ready {
                self.asked.clear();
                return;
            }
        }
        let Queue { asked, runs, done, .. } = self;
        runs.retain_mut(|(job, rays)| {
            let mut failed = false;
            for (ray, hit) in rays.iter_mut().filter(|r| r.1.is_none()) {
                let mut out = [const { Out([0; 2]) }; 4];
                let to = out.each_mut().map(|o| o as *mut Out as usize as u64);
                match n.ask(RESULT, &[*ray, to[0], to[1], to[2], to[3], 0]) as u32 {
                    1 => {}
                    // SAFETY: it is there; read as what another one wrote.
                    2 => *hit = Some(unsafe { std::ptr::read_volatile(&raw const out[0].0[0]) } as u32 != 0),
                    _ => failed = true,
                }
            }
            if failed {
                if job.tries + 1 < TRIES {
                    asked.push(Job { tries: job.tries + 1, ..*job });
                } else {
                    done.push((job.id, job.at, false));
                }
                return false;
            }
            let known = rays.iter().all(|r| r.1.is_some());
            if known {
                done.push((job.id, job.at, rays.iter().all(|r| r.1 == Some(true))));
            }
            !known
        });
        // The nearest first.
        while runs.len() < AT_ONCE
            && let Some(next) = (0..asked.len()).min_by(|&a, &b| asked[a].far.total_cmp(&asked[b].far))
        {
            let job = asked.swap_remove(next);
            let rays = job.from.map(|from| {
                let ([a, b], [c, d]) = (vec3(from), vec3([from[0], from[1], from[2] + HIGH]));
                (n.ask(START, &[a, b, c, d, WHAT, 0, 0, OPTIONS]), None)
            });
            runs.push((job, rays));
        }
    }
}

struct Known {
    at: [f32; 3],
    /// Since when (ms) it waits for an answer, and from how far off that was asked (m).
    waits: Option<u64>,
    from: f32,
    roof: bool,
}

/// What is known, by the vehicle's number.
#[derive(Default)]
pub(super) struct Roofs(HashMap<u32, Known>);

fn apart(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1]).hypot(a[2] - b[2])
}

impl Roofs {
    pub(super) fn clear(&mut self) {
        self.0.clear();
    }

    /// Takes the answers there are.
    pub(super) fn news(&mut self) {
        if self.0.is_empty() {
            return;
        }
        for (id, at, roof) in with(|q| std::mem::take(&mut q.done)) {
            // It may stand elsewhere by now: that was asked for anew.
            if let Some(k) = self.0.get_mut(&id).filter(|k| apart(k.at, at) < 0.01) {
                (k.waits, k.roof) = (None, roof);
            }
        }
    }

    /// Whether it is known to have one there.
    pub(super) fn has(&self, id: u32, at: [f32; 3]) -> bool {
        self.0.get(&id).is_some_and(|k| k.roof && apart(k.at, at) < SAME)
    }

    /// What is above the vehicle with this number that stands there, `far` from the camera (m), and is asked for if that is not
    /// known. `shape`: which way it faces, half its length, and how far its top is over that place. `near`: from there on it
    /// counts that there is nothing.
    pub(super) fn of(&mut self, id: u32, at: [f32; 3], far: f32, near: f32, now: u64, shape: impl FnOnce() -> Option<([f32; 2], f32, f32)>) -> Above {
        if let Some(k) = self.0.get(&id).filter(|k| apart(k.at, at) < SAME) {
            if k.roof {
                return Above::Roof;
            }
            if let Some(since) = k.waits {
                return if now.saturating_sub(since) < WAITS { Above::Waits } else { Above::Nothing };
            }
            if k.from <= near || far > near && far > k.from * NEARER {
                return Above::Nothing;
            }
        }
        if far > FROM {
            return Above::Nothing;
        }
        let Some(from) = shape().map(|(ahead, half, top)| ALONG.map(|by| [at[0] + ahead[0] * half * 2.0 * by, at[1] + ahead[1] * half * 2.0 * by, at[2] + top + OVER])) else { return Above::Nothing };
        let asked = with(|q| {
            if q.ready {
                q.asked.retain(|j| j.id != id);
                q.asked.push(Job { id, at, from, far, tries: 0 });
            }
            q.ready
        });
        if !asked {
            return Above::Nothing;
        }
        if self.0.len() > MOST {
            self.0.clear();
        }
        self.0.insert(id, Known { at, waits: Some(now), from: far, roof: false });
        Above::Waits
    }
}

/// For the tests of a whole world: roofs over places (east and north, from and to), and the game that finds them.
#[cfg(test)]
pub(super) mod made {
    use std::cell::RefCell;

    use super::*;

    /// Its rays, with so many frames until each is done.
    #[derive(Default)]
    pub(in super::super) struct Game {
        pub(in super::super) roofs: Vec<[[f32; 2]; 2]>,
        pub(in super::super) takes: u32,
        pub(super) lost: u32,
        pub(super) rays: RefCell<Vec<(bool, u32)>>,
    }

    impl Natives for Game {
        fn ask(&self, id: u64, cells: &[u64]) -> u64 {
            let mut rays = self.rays.borrow_mut();
            let float = |v: u64| f32::from_bits(v as u32);
            if id == START {
                assert!(cells.len() == 8 && cells[1] >> 32 == 0 && float(cells[3]) - float(cells[1]) == HIGH);
                let p = [float(cells[0]), float(cells[0] >> 32)];
                rays.push((self.roofs.iter().any(|[a, b]| (0..2).all(|i| (a[i]..b[i]).contains(&p[i]))), 0));
                return rays.len() as u64;
            }
            assert!(id == RESULT && cells.len() == 6 && cells[1..5].iter().all(|p| p % 16 == 0));
            if rays.len() as u32 <= self.lost {
                return 0;
            }
            let ray = &mut rays[cells[0] as usize - 1];
            ray.1 += 1;
            if ray.1 <= self.takes {
                return 1;
            }
            // SAFETY: a place to write to, as the caller says.
            unsafe { std::ptr::write_volatile(cells[1] as usize as *mut u32, u32::from(ray.0)) };
            2
        }
        fn has(&self, _: u64) -> bool {
            true
        }
    }

    impl Game {
        pub(in super::super) fn frame(&self) {
            with(|q| q.step(self));
        }
    }

    pub(in super::super) fn forget() {
        with(|q| *q = Queue::default());
    }
}

#[cfg(test)]
mod tests {
    use super::made::{Game, forget};
    use super::*;

    const SHAPE: Option<([f32; 2], f32, f32)> = Some(([1.0, 0.0], 2.3, 1.0));

    #[test]
    fn a_roof_is_asked_for_once_and_known_a_few_frames_later() {
        forget();
        let (game, mut r) = (Game { roofs: vec![[[0.0, 0.0], [10.0, 10.0]]], takes: 2, ..Game::default() }, Roofs::default());
        let (below, half) = ([5.0, 5.0, 1.0], [10.0, 5.0, 1.0]);
        // Without the script nothing waits.
        assert_eq!(r.of(1, below, 20.0, 40.0, 0, || SHAPE), Above::Nothing);
        game.frame();
        let look = |r: &mut Roofs, now| (r.news(), [(1, below), (2, half)].map(|(id, at)| r.of(id, at, 20.0, 40.0, now, || SHAPE))).1;
        for now in 0..3 {
            assert_eq!(look(&mut r, now), [Above::Waits; 2], "{now}");
            game.frame();
        }
        game.frame();
        (0..5).for_each(|n| assert_eq!(look(&mut r, 5 + n), [Above::Roof, Above::Nothing]));
        assert!(game.rays.borrow().len() == 4 && r.has(1, below) && !r.has(2, half));
        // Elsewhere it is asked anew; the answer for the place it left does not count.
        assert_eq!(r.of(1, [30.0, 5.0, 1.0], 20.0, 40.0, 10, || SHAPE), Above::Waits);
        with(|q| q.done.push((1, below, true)));
        r.news();
        assert_eq!(r.of(1, [30.0, 5.0, 1.0], 20.0, 40.0, 11, || SHAPE), Above::Waits);
        assert_eq!(r.of(1, [30.0, 5.0, 1.0], 20.0, 40.0, 10 + WAITS, || SHAPE), Above::Nothing);
        (0..5).for_each(|_| game.frame());
        r.news();
        assert_eq!(r.of(1, [30.0, 5.0, 1.0], 20.0, 40.0, 12, || SHAPE), Above::Nothing);
    }

    /// The map far off may not be there yet: that nothing was found there is asked again from nearer by. Rays the game lost
    /// are sent again, and not for ever.
    #[test]
    fn from_afar_it_is_asked_again() {
        for (lost, rays) in [(0, [2, 2, 4, 6, 6]), (99, [6, 6, 12, 18, 18])] {
            forget();
            let (game, mut r) = (Game { lost, ..Game::default() }, Roofs::default());
            game.frame();
            for (n, far) in [100.0, 70.0, 55.0, 39.0, 10.0].into_iter().enumerate() {
                for now in 0..9 {
                    r.of(1, [0.0; 3], far, 40.0, now, || SHAPE);
                    (game.frame(), r.news());
                }
                assert_eq!((r.of(1, [0.0; 3], far, 40.0, 9, || SHAPE), game.rays.borrow().len()), (Above::Nothing, rays[n]), "{lost} {far}");
            }
            assert_eq!(r.of(2, [0.0; 3], FROM + 1.0, 40.0, 0, || SHAPE), Above::Nothing);
        }
    }
}
