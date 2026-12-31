//! Who the player is, and which vehicle is his, as his own tracks can stay for another time than
//! all others. Found the way the game's own functions for its scripts do it (who the player is,
//! his last vehicle, a vehicle's driver and its trailer), but only by reading its memory. What
//! cannot be read is nobody's: then all tracks are others'.

use std::collections::HashMap;

use super::super::{rd, rd_all};
use super::feet::{IN_VEHICLE, PERSON, RVA_POOLS, RVA_ROWS, RVA_SLOTS as RVA_PEOPLE, RVA_SLOTS_PER as RVA_PARTS, SLOT_BODY, SLOT_STATE, one_of};
use super::{RVA_SLOTS, RVA_SLOTS_PER, RVA_WHEELS, WHEEL_SLOT, Whose};

const RVA_PLAYER: usize = 0xAB5_6E38; // -> who the player is now
const RVA_PLAYERS: usize = 0x7C3_31C8; // -> a byte for each person: 2 in its lowest two bits is the player
/// Of what kind of entity: how many parts each can have, the parts' numbers, and their pools.
const PEOPLE: [usize; 3] = [RVA_PARTS, RVA_PEOPLE, RVA_POOLS];
const VEHICLES: [usize; 3] = [RVA_SLOTS_PER, RVA_SLOTS, RVA_WHEELS];
/// The table of the vehicle kind: the same three again, and which part has the seats.
const RVA_KIND: usize = 0xABB_F820;
const KIND_TABLES: [usize; 3] = [0x14, 0x20, 0x30];
const KIND_SEATS: usize = 0x77;
const VEHICLE: usize = 2;
/// In a person's state: the vehicle.
const STATE_VEHICLE: usize = 0x898;
/// And the one he was in last, for who is on foot.
const STATE_LAST: usize = 0x8A8;
/// In the seats: which one drives, and who sits in each (an id; NOBODY for none).
const SEAT_DRIVES: usize = 0x40;
const SEATS: usize = 0x84;
const MOST_SEATS: usize = 16;
const NOBODY: usize = 0x1_FFFF;
/// A vehicle's part with what it pulls: -> the hook, and there -> the trailer.
const SLOT_HOOK: usize = 0x2D;
const HOOK: usize = 0x88;
const PULLED: usize = 0x108;
/// Looked at this often (ms).
const LOOK: u64 = 50;
/// No more people than this are looked at, this often (ms), or so soon where a vehicle is first seen.
const MOST_PEOPLE: usize = 4096;
const PEOPLE_LOOK: u64 = 500;
const PEOPLE_SOON: u64 = 100;
/// So far within a vehicle's box (m) somebody sits in it: who stands at its door is not.
const INSIDE: f32 = 0.2;
/// What somebody has so long (ms) after he was first seen he had from the first: the game makes him before it puts him in.
const AT_FIRST: u64 = 1500;

/// Reads a number of 1, 2, 4 or 8 bytes.
type Read<'a> = &'a dyn Fn(usize, usize) -> Option<usize>;

fn number(at: usize, bytes: usize) -> Option<usize> {
    match bytes {
        1 => rd::<u8>(at).map(usize::from),
        2 => rd::<u16>(at).map(usize::from),
        4 => rd::<u32>(at).map(|v| v as usize),
        _ => rd::<usize>(at),
    }
}

fn ptr(read: Read, at: usize) -> Option<usize> {
    read(at, 8).filter(|&p| p > 0x10000)
}

/// Which one of its kind an entity is, if it is of this kind.
fn which(read: Read, entity: usize, kind: usize) -> Option<usize> {
    let id = read(entity + 0x9C, 4)?;
    (read(entity + 0x30, 1)? == kind && id >> 17 & 31 == kind && id & NOBODY != NOBODY).then_some(id & NOBODY)
}

/// A part of the `n`th of a kind.
fn part(read: Read, [per, numbers, pools]: [usize; 3], n: usize, slot: usize) -> Option<usize> {
    let per = read(per, 4).filter(|per| (slot + 1..=4096).contains(per))?;
    let i = read(ptr(read, numbers)? + (n * per + slot) * 2, 2).filter(|&i| i != 0xFFFF)?;
    let pool = ptr(read, pools)? + slot * 0x10;
    let (first, size) = (ptr(read, pool)?, read(pool + 8, 8)?);
    (1..1 << 20).contains(&size).then_some(first + i * size)
}

/// Whether a part is this entity's.
fn of(read: Read, part: usize, entity: usize) -> bool {
    ptr(read, part + 8).is_some_and(|e| e & !0xF == entity)
}

/// The player and which person that is.
fn player(base: usize, read: Read) -> Option<(usize, usize)> {
    let ped = ptr(read, base + RVA_PLAYER)?;
    Some((ped, which(read, ped, usize::from(PERSON))?))
}

/// Where the player is in memory, as soon as there is one.
pub(super) fn who(base: usize) -> Option<usize> {
    Some(player(base, &number)?.0)
}

/// The vehicle this person is in, at the wheel or not.
fn vehicle_of(base: usize, read: Read, ped: usize, n: usize) -> Option<usize> {
    let state = part(read, PEOPLE.map(|at| base + at), n, SLOT_STATE).filter(|&s| of(read, s, ped))?;
    let inside = read(state + 0x10, 4)? as u32 & IN_VEHICLE != 0;
    inside.then(|| ptr(read, state + STATE_VEHICLE))?.filter(|&v| which(read, v, VEHICLE).is_some())
}

/// The one he is in or was in last.
fn last_of(base: usize, read: Read, ped: usize, n: usize) -> Option<usize> {
    let state = part(read, PEOPLE.map(|at| base + at), n, SLOT_STATE).filter(|&s| of(read, s, ped))?;
    let its = |at: usize| ptr(read, state + at).filter(|&v| which(read, v, VEHICLE).is_some());
    vehicle_of(base, read, ped, n).or_else(|| its(STATE_LAST)).or_else(|| its(STATE_VEHICLE))
}

/// Somebody who is about, and the vehicle he is in or was in last: where it is in memory, its number, and whether he is in it.
struct Driver {
    id: u32,
    first: u64,
    look: u32,
    vehicle: Option<(usize, u32, bool)>,
    /// Where he was then.
    at: Option<[f32; 3]>,
    /// He had it as he was first seen, or sat where it is before the game said so.
    had: bool,
}

/// How people about know a vehicle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Used {
    /// Somebody had it as he was first seen, and is in it (`true`) or was in it last: he came in it.
    Came(bool),
    /// Somebody who had been about without it got in: it stood there.
    Taken,
}

/// All people about, the player apart, and the vehicles they have; also what those pull.
#[derive(Default)]
pub(super) struct Drivers {
    people: HashMap<usize, Driver>,
    used: HashMap<(usize, u32), Used>,
    next: u64,
    soon: u64,
    /// So often they were looked at.
    pub(super) looks: u32,
}

impl Drivers {
    /// All are new to us: a game was loaded, or he slept.
    pub(super) fn clear(&mut self) {
        *self = Drivers { looks: self.looks, ..Drivers::default() };
    }

    /// Looks at them now and then; `soon`: a vehicle is there that was not before, maybe with somebody in it.
    pub(super) fn look(&mut self, base: usize, now: u64, soon: bool) {
        if now < if soon { self.soon } else { self.next } {
            return;
        }
        (self.next, self.soon, self.looks) = (now + PEOPLE_LOOK, now + PEOPLE_SOON, self.looks.wrapping_add(1));
        if self.all(base, now).is_none() {
            (self.people, self.used) = Default::default();
        }
    }

    /// Looks at them once more, if that was not done at this very time: somebody is in a vehicle whom the last look did not find there.
    pub(super) fn look_again(&mut self, base: usize, now: u64) {
        if self.next != now + PEOPLE_LOOK {
            self.soon = 0;
            self.look(base, now, true);
        }
    }

    pub(super) fn used(&self, vehicle: usize, id: u32) -> Option<Used> {
        self.used.get(&(vehicle, id)).copied()
    }

    /// The same by its wheels' set: whether somebody got in who had been about without it.
    pub(super) fn took(&self, set: usize) -> bool {
        let is = || {
            let vehicle = ptr(&number, set + 8)? & !0xF;
            self.used(vehicle, rd::<u32>(vehicle + 0x9C)?)
        };
        is() == Some(Used::Taken)
    }

    /// How many there are, and how many vehicles they have.
    pub(super) fn many(&self) -> [usize; 2] {
        [self.people.len(), self.used.len()]
    }

    /// Which part is whose is read at once, and of each no more than is needed, as there are many of them.
    fn all(&mut self, base: usize, now: u64) -> Option<()> {
        let [rows, per] = [RVA_ROWS, RVA_PARTS].map(|at| get::<u32>(base + at).map_or(0, |n| n as usize));
        if !(1..=MOST_PEOPLE).contains(&rows) || !(SLOT_STATE + 1..=4096).contains(&per) {
            return None;
        }
        let mut parts = vec![0xFFFFu16; rows * per];
        if !get_all(some(base + RVA_PEOPLE)?, &mut parts) {
            return None;
        }
        let pools = some(base + RVA_POOLS)?;
        let pool = [SLOT_BODY, SLOT_STATE].map(|slot| get::<[usize; 2]>(pools + slot * 0x10).unwrap_or_default());
        let he = some(base + RVA_PLAYER);
        for n in 0..rows {
            let [body, state] = [0, 1].map(|i| one_of(pool[i], parts[n * per + [SLOT_BODY, SLOT_STATE][i]]));
            // Whose it is, and what he does.
            let Some([ped, does]) = state.or(body).and_then(|part| get::<[usize; 2]>(part + 8)) else { continue };
            let ped = ped & !0xF;
            if ped <= 0x10000 || Some(ped) == he {
                continue;
            }
            // His place and his number are close together.
            let both = get::<[u32; 12]>(ped + 0x70);
            let Some(id) = both.map(|v| v[11]).or_else(|| get(ped + 0x9C)).filter(|id| is_the(*id, PERSON.into(), n)) else { continue };
            let at = both.map(|v| super::feet::place([0, 1, 2, 3].map(|i| f32::from_bits(v[i]))));
            let vehicle = state.and_then(|state| {
                let vehicle = some(state + STATE_VEHICLE)?;
                let id = get::<u32>(vehicle + 0x9C).filter(|id| is_the(*id, VEHICLE, *id as usize & NOBODY))?;
                Some((vehicle, id, does as u32 & IN_VEHICLE != 0))
            });
            let is = |v: &Option<(usize, u32, bool)>| v.map(|v| (v.0, v.1));
            let p = self.people.entry(n).or_insert(Driver { id, first: now, look: 0, vehicle, at, had: true });
            if p.id != id {
                *p = Driver { id, first: now, look: 0, vehicle, at, had: true };
            } else if is(&p.vehicle) != is(&vehicle) {
                p.had = now.saturating_sub(p.first) < AT_FIRST || p.at.zip(vehicle).is_some_and(|(at, v)| sat(base, v.0, at));
            }
            (p.look, p.vehicle, p.at) = (self.looks, vehicle, at);
        }
        self.people.retain(|_, p| p.look == self.looks);
        self.used.clear();
        let trailers = Trailers::of(base);
        for p in self.people.values() {
            let Some((mut vehicle, mut id, inside)) = p.vehicle else { continue };
            let is = if p.had { Used::Came(inside) } else { Used::Taken };
            // And what it pulls, and what that does.
            for _ in 0..3 {
                let was = self.used.entry((vehicle, id)).or_insert(is);
                // Whoever came in it says more than who got in later.
                if matches!((is, *was), (Used::Came(_), Used::Taken) | (Used::Came(true), Used::Came(false))) {
                    *was = is;
                }
                let Some(next) = trailers.as_ref().and_then(|t| t.behind(id)) else { break };
                (vehicle, id) = next;
            }
        }
        Some(())
    }
}

/// Whether a place is within a vehicle: who gets in was beside it a moment before, not where its seats are.
fn sat(base: usize, vehicle: usize, at: [f32; 3]) -> bool {
    let is = || {
        let ([lo, hi], [right, ahead, _, mid]) = (super::marks::box_of(base, vehicle)?, get::<[[f32; 4]; 4]>(vehicle + 0x40)?);
        let mid = super::feet::place(mid);
        let along = |way: [f32; 4]| (0..3).map(|i| (at[i] - mid[i]) * way[i]).sum::<f32>();
        Some([(0, along(right)), (1, along(ahead))].into_iter().all(|(i, v)| (lo[i] + INSIDE..hi[i] - INSIDE).contains(&v)))
    };
    is().unwrap_or(false)
}

/// Whether a number is that of the `n`th of a kind.
fn is_the(id: u32, kind: usize, n: usize) -> bool {
    id as usize >> 17 & 31 == kind && id as usize & NOBODY == n && n != NOBODY
}

/// Where the hooks of vehicles are.
struct Trailers {
    per: usize,
    numbers: usize,
    pool: [usize; 2],
}

impl Trailers {
    fn of(base: usize) -> Option<Trailers> {
        let per = get::<u32>(base + RVA_SLOTS_PER).map(|n| n as usize).filter(|per| (SLOT_HOOK + 1..=4096).contains(per))?;
        Some(Trailers { per, numbers: some(base + RVA_SLOTS)?, pool: get(some(base + RVA_WHEELS)? + SLOT_HOOK * 0x10)? })
    }

    /// What the vehicle with this number pulls, and the number of that.
    fn behind(&self, id: u32) -> Option<(usize, u32)> {
        let part = one_of(self.pool, get::<u16>(self.numbers + ((id as usize & NOBODY) * self.per + SLOT_HOOK) * 2)?)?;
        let pulled = some(some(part + HOOK)? + PULLED)?;
        Some((pulled, get::<u32>(pulled + 0x9C).filter(|id| is_the(*id, VEHICLE, *id as usize & NOBODY))?))
    }
}

#[cfg(test)]
thread_local! {
    /// How often the game's memory was read for them.
    static READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn get<T: Copy>(at: usize) -> Option<T> {
    #[cfg(test)]
    READS.set(READS.get() + 1);
    rd(at)
}

fn get_all<T: Copy>(at: usize, v: &mut [T]) -> bool {
    #[cfg(test)]
    READS.set(READS.get() + 1);
    rd_all(at, v)
}

fn some(at: usize) -> Option<usize> {
    get::<usize>(at).filter(|&p| p > 0x10000)
}

/// The set of wheels of a vehicle, as [`super`] knows vehicles by.
fn wheels(base: usize, read: Read, vehicle: usize) -> Option<usize> {
    part(read, VEHICLES.map(|at| base + at), which(read, vehicle, VEHICLE)?, WHEEL_SLOT).filter(|&set| of(read, set, vehicle))
}

/// The vehicle another one pulls.
fn pulled(base: usize, read: Read, vehicle: usize) -> Option<usize> {
    let part = part(read, VEHICLES.map(|at| base + at), which(read, vehicle, VEHICLE)?, SLOT_HOOK)?;
    ptr(read, ptr(read, part + HOOK)? + PULLED)
}

/// The set of wheels of what a vehicle pulls, by its own set of wheels.
pub(super) fn pulls(base: usize, set: usize) -> Option<usize> {
    let vehicle = ptr(&number, set + 8)? & !0xF;
    wheels(base, &number, pulled(base, &number, vehicle)?).filter(|&s| s != set)
}

/// Who is at the wheel of a vehicle: which person, or NOBODY.
fn driver(base: usize, read: Read, vehicle: usize) -> Option<usize> {
    let table = base + RVA_KIND;
    let slot = read(table + KIND_SEATS, 1).filter(|&s| s != 0xFF)?;
    let ([per, numbers, pools], n) = (KIND_TABLES.map(|at| table + at), which(read, vehicle, VEHICLE)?);
    // A trailer has no seats at all.
    let per_one = read(per, 4).filter(|per| (slot + 1..=4096).contains(per))?;
    if read(ptr(read, numbers)? + (n * per_one + slot) * 2, 2) == Some(0xFFFF) {
        return Some(NOBODY);
    }
    let seats = part(read, [per, numbers, pools], n, slot)?;
    let drives = read(seats + SEAT_DRIVES, 1)?;
    if drives >= MOST_SEATS { Some(NOBODY) } else { Some(read(seats + SEATS + drives * 4, 4)? & NOBODY) }
}

/// Whether nobody is at the wheel of a vehicle, by its set of wheels, as far as that can be read.
pub(super) fn empty(base: usize, set: usize) -> bool {
    ptr(&number, set + 8).is_some_and(|v| nobody(base, v & !0xF))
}

/// Whether somebody is there for sure. Of one the game is just making that may not be known yet: then neither is so.
pub(super) fn sits(base: usize, set: usize) -> bool {
    ptr(&number, set + 8).and_then(|v| driver(base, &number, v & !0xF)).is_some_and(|n| n != NOBODY)
}

/// Whether nobody is there, by the vehicle itself.
pub(super) fn nobody(base: usize, vehicle: usize) -> bool {
    driver(base, &number, vehicle) == Some(NOBODY)
}

#[derive(Default)]
pub(super) struct Player {
    /// Who he is, among people as [`super::feet`] knows them; 0: not known.
    pub(super) ped: usize,
    /// The vehicle he is in, or was in last as long as nobody else drives it, and its id.
    vehicle: usize,
    id: usize,
    /// What it pulls, its wheels, and the wheels of what it pulls; 0 for none.
    pulls: usize,
    wheels: [usize; 2],
    /// He only sits in it, and somebody else is at its wheel.
    rides: bool,
    /// The wheels of the one the game has as his last, also if he was in none since it was loaded.
    last: usize,
    next: u64,
    /// Told of him and of his vehicle in the log.
    said: [bool; 2],
}

impl Player {
    pub(super) fn look(&mut self, base: usize, now: u64) {
        if now >= self.next {
            self.next = now + LOOK;
            self.see(base, &number);
        }
    }

    fn see(&mut self, base: usize, read: Read) {
        let Some((ped, n)) = player(base, read) else {
            *self = Player { next: self.next, said: self.said, ..Player::default() };
            return;
        };
        self.ped = ped;
        self.last = last_of(base, read, ped, n).and_then(|v| wheels(base, read, v)).unwrap_or_default();
        if let Some(v) = vehicle_of(base, read, ped, n) {
            (self.vehicle, self.id) = (v, read(v + 0x9C, 4).unwrap_or_default());
            let of = |v: Option<usize>| v.and_then(|v| wheels(base, read, v)).unwrap_or_default();
            let behind = pulled(base, read, v);
            (self.pulls, self.wheels) = (behind.unwrap_or_default(), [of(Some(v)), of(behind)]);
            self.rides = driver(base, read, v).is_some_and(|d| d != NOBODY && d != n);
        } else if self.vehicle != 0 {
            self.rides = false;
            let still = read(self.vehicle + 0x9C, 4) == Some(self.id) && driver(base, read, self.vehicle).is_some_and(|d| d == NOBODY || d == n);
            if !still {
                (self.vehicle, self.pulls, self.wheels) = (0, 0, [0; 2]);
            }
        }
        if !self.said[0] {
            let marked = ptr(read, base + RVA_PLAYERS).and_then(|all| read(all + n, 1)).is_some_and(|b| b & 3 == 2);
            tracing::info!("snow tracks: the player is found: person {n}, marked as the player: {marked}, in a vehicle: {}, his last known: {}", self.vehicle != 0, self.last != 0);
        }
        if !self.said[1] && self.wheels[0] != 0 {
            tracing::info!("snow tracks: the player's vehicle is found, and its wheels; it pulls another: {}", self.wheels[1] != 0);
        }
        self.said = [true, self.said[1] || self.wheels[0] != 0];
    }

    /// The vehicle he is in or was in last; 0: none.
    pub(super) fn vehicle(&self) -> usize {
        self.vehicle
    }

    /// That one and what it pulls, unless somebody else drives them; 0 for none.
    pub(super) fn drives(&self) -> [usize; 2] {
        if self.rides { [0; 2] } else { [self.vehicle, self.pulls] }
    }

    /// The wheels of the one he is in or was in last, as the game has it; 0: none.
    pub(super) fn last(&self) -> usize {
        if self.wheels[0] != 0 { self.wheels[0] } else { self.last }
    }

    /// Whose a vehicle's tracks are, by its set of wheels.
    pub(super) fn whose(&self, set: usize) -> Whose {
        if set != 0 && self.wheels.contains(&set) { Whose::Player } else { Whose::Others }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::HashMap;

    use super::*;

    const BASE: usize = 0x1_4000_0000;
    const PED: usize = 0x5000_0000;
    const STATE: usize = 0x5100_0000;

    /// The game's memory: numbers with their size.
    #[derive(Default)]
    struct Memory(RefCell<HashMap<usize, (usize, usize)>>);

    impl Memory {
        fn put(&self, at: usize, bytes: usize, v: usize) {
            self.0.borrow_mut().insert(at, (bytes, v));
        }
        /// The parts' tables of a kind, each of 100 parts at most.
        fn tables(&self, [per, numbers, pools]: [usize; 3], to: usize) {
            self.put(per, 4, 100);
            self.put(numbers, 8, to);
            self.put(pools, 8, to + 0x10_0000);
        }
        /// Gives the `n`th of a kind a part, which is the owner's; where it is.
        fn part(&self, to: usize, n: usize, slot: usize, owner: usize) -> usize {
            let (first, size) = (to + 0x20_0000 + slot * 0x10_0000, 0x2000);
            self.put(to + (n * 100 + slot) * 2, 2, n + 5);
            self.put(to + 0x10_0000 + slot * 0x10, 8, first);
            self.put(to + 0x10_0000 + slot * 0x10 + 8, 8, size);
            self.put(first + (n + 5) * size + 8, 8, owner | 1);
            first + (n + 5) * size
        }
        fn entity(&self, at: usize, kind: usize, n: usize) {
            self.put(at + 0x30, 1, kind);
            self.put(at + 0x9C, 4, 7 << 22 | kind << 17 | n);
        }
        /// A vehicle with wheels and seats, nobody in it: its wheels and its seats.
        fn vehicle(&self, at: usize, n: usize) -> [usize; 2] {
            self.entity(at, 2, n);
            let seats = self.part(0x6000_0000, n, 40, at);
            self.put(seats + SEAT_DRIVES, 1, 1);
            self.put(seats + SEATS + 4, 4, NOBODY);
            [self.part(0x6000_0000, n, WHEEL_SLOT, at), seats]
        }
        /// The player, person 12, on foot.
        fn world() -> Memory {
            let m = Memory::default();
            m.tables(PEOPLE.map(|at| BASE + at), STATE);
            m.tables(VEHICLES.map(|at| BASE + at), 0x6000_0000);
            m.tables(KIND_TABLES.map(|at| BASE + RVA_KIND + at), 0x6000_0000);
            m.put(BASE + RVA_KIND + KIND_SEATS, 1, 40);
            m.put(BASE + RVA_PLAYER, 8, PED);
            m.entity(PED, 3, 12);
            m.get_in(0);
            m
        }
        fn state() -> usize {
            STATE + 0x20_0000 + SLOT_STATE * 0x10_0000 + 17 * 0x2000
        }
        fn get_in(&self, vehicle: usize) {
            assert_eq!(self.part(STATE, 12, SLOT_STATE, PED), Memory::state());
            self.put(Memory::state() + 0x10, 4, if vehicle != 0 { 0x8020 } else { 0x8000 });
            self.put(Memory::state() + STATE_VEHICLE, 8, vehicle);
        }
        fn see(&self, p: &mut Player) {
            // Asked for as many bytes as there are.
            p.see(BASE, &|at, bytes| self.0.borrow().get(&at).filter(|v| v.0 == bytes).map(|v| v.1));
        }
    }

    #[test]
    fn the_player_and_his_vehicle_are_found() {
        let (m, mut p) = (Memory::world(), Player::default());
        let ([car, _], [other, _]) = (m.vehicle(0x7000_0000, 3), m.vehicle(0x7100_0000, 4));
        assert_eq!((p.ped, p.whose(car), p.whose(0)), (0, Whose::Others, Whose::Others));
        m.see(&mut p);
        assert_eq!((p.ped, p.whose(car), p.whose(0)), (PED, Whose::Others, Whose::Others));
        m.get_in(0x7000_0000);
        m.see(&mut p);
        assert_eq!((p.ped, p.whose(car), p.whose(other)), (PED, Whose::Player, Whose::Others));
        // The other one now, which pulls the first.
        let hook = m.part(0x6000_0000, 4, SLOT_HOOK, 0x7100_0000);
        m.put(hook + HOOK, 8, 0x7200_0000);
        m.put(0x7200_0000 + PULLED, 8, 0x7000_0000);
        m.get_in(0x7100_0000);
        m.see(&mut p);
        assert_eq!((p.whose(car), p.whose(other)), (Whose::Player, Whose::Player));
        assert_eq!(p.drives(), [0x7100_0000, 0x7000_0000]);
        m.put(0x7200_0000 + PULLED, 8, 0);
        m.see(&mut p);
        assert_eq!((p.whose(car), p.whose(other)), (Whose::Others, Whose::Player));
        assert_eq!(p.drives(), [0x7100_0000, 0]);
    }

    /// The tracks of a car that takes him along are his, but another drives it.
    #[test]
    fn one_he_only_rides_in_is_driven_by_another() {
        let (m, mut p) = (Memory::world(), Player::default());
        let [car, seats] = m.vehicle(0x7000_0000, 3);
        m.get_in(0x7000_0000);
        let mut with = |at_the_wheel: usize| {
            m.put(seats + SEATS + 4, 4, at_the_wheel);
            m.see(&mut p);
            (p.whose(car), p.drives()[0])
        };
        assert_eq!([9 << 17 | 30, 9 << 17 | 12, NOBODY].map(&mut with), [(Whose::Player, 0), (Whose::Player, 0x7000_0000), (Whose::Player, 0x7000_0000)]);
        with(9 << 17 | 30);
        m.get_in(0);
        m.see(&mut p);
        assert_eq!((p.whose(car), p.drives()), (Whose::Others, [0; 2]), "it drives on without him");
    }

    /// The game keeps it apart from the one he is in: after a load he may stand beside it.
    #[test]
    fn his_last_vehicle_is_known_while_he_is_on_foot() {
        let (m, mut p) = (Memory::world(), Player::default());
        let ([car, _], [other, _]) = (m.vehicle(0x7000_0000, 3), m.vehicle(0x7100_0000, 4));
        m.see(&mut p);
        assert_eq!(p.last(), 0);
        m.put(Memory::state() + STATE_LAST, 8, 0x7000_0000);
        m.see(&mut p);
        assert_eq!((p.last(), p.whose(car)), (car, Whose::Others), "he was in none since");
        m.get_in(0x7100_0000);
        m.see(&mut p);
        assert_eq!((p.last(), p.whose(other)), (other, Whose::Player));
    }

    impl Memory {
        /// Somebody else is there, on foot or with a vehicle he is in, or was in last.
        fn somebody(&self, n: usize, rides: Option<(usize, bool)>) {
            let ped = 0x5200_0000 + n * 0x1000;
            self.entity(ped, 3, n);
            (0x70..0x9C).step_by(4).for_each(|at| self.put(ped + at, 4, 0));
            self.put(self.part(STATE, n, SLOT_BODY, ped) + 0x10, 8, 0);
            let state = self.part(STATE, n, SLOT_STATE, ped);
            if let Some((vehicle, inside)) = rides {
                (self.put(state + 0x10, 8, if inside { 0x8020 } else { 0x8000 }), self.put(state + STATE_VEHICLE, 8, vehicle));
            } else {
                self.put(STATE + (n * 100 + SLOT_STATE) * 2, 2, 0xFFFF);
            }
        }
        /// What the first one pulls (0: nothing).
        fn pulls(&self, n: usize, vehicle: usize, pulled: usize) {
            let hook = 0x7F00_0000 + n * 0x1000;
            self.put(self.part(0x6000_0000, n, SLOT_HOOK, vehicle) + HOOK, 8, hook);
            self.put(hook + PULLED, 8, pulled);
        }
        /// All of it where the game's memory is read from, with so many people at most.
        fn there(&self, rows: usize) {
            use super::super::super::there;
            self.put(BASE + RVA_ROWS, 4, rows);
            (0..rows * 100).for_each(|i| there(STATE + i * 2, 0xFFFFu16));
            (0..200 * 100).for_each(|i| there(0x6000_0000 + i * 2, 0xFFFFu16));
            for (&at, &(bytes, v)) in self.0.borrow().iter() {
                (0..bytes).for_each(|i| there(at + i, (v >> (i * 8)) as u8));
            }
        }
    }

    /// Whoever had a vehicle as he was first seen came in it, whether he sits in it or got out, and so did what it pulls.
    /// Who had been about without it and gets in took one that stood there; the game may take a moment to put somebody in.
    /// The player is not asked.
    #[test]
    fn who_came_in_a_vehicle_and_who_got_into_one_is_known() {
        const CARS: [usize; 4] = [0x7000_0000, 0x7100_0000, 0x7200_0000, 0x7300_0000];
        let (m, mut d) = (Memory::world(), Drivers::default());
        (0..4).for_each(|i| _ = m.vehicle(CARS[i], 3 + i));
        m.pulls(3, CARS[0], CARS[3]);
        m.get_in(CARS[2]);
        let mut look = |now: u64, people: &[(usize, Option<(usize, bool)>)]| {
            people.iter().for_each(|p| m.somebody(p.0, p.1));
            m.there(40);
            d.look(BASE, now, false);
            [0, 1, 2, 3].map(|i| d.used(CARS[i], (7 << 22 | 2 << 17 | (3 + i)) as u32))
        };
        use Used::{Came, Taken};
        assert_eq!(look(1000, &[(14, Some((CARS[0], true))), (15, None)]), [Some(Came(true)), None, None, Some(Came(true))]);
        // He gets out; the other one is put into the second a moment after he was made.
        assert_eq!(look(1500, &[(14, Some((CARS[0], false)))]), [Some(Came(false)), None, None, Some(Came(false))]);
        assert_eq!(look(2400, &[(15, Some((CARS[1], true)))]), [Some(Came(false)), Some(Came(true)), None, Some(Came(false))]);
        // Later the first goes over to the third, which nobody had; what he came in has nobody now.
        assert_eq!(look(9000, &[(14, Some((CARS[2], true)))]), [None, Some(Came(true)), Some(Taken), None]);
        // Both have it now: one came in it.
        assert_eq!(look(9500, &[(15, Some((CARS[2], true))), (16, Some((CARS[2], false)))]), [None, None, Some(Came(false)), None]);
        // Another vehicle in its place in memory is not that one.
        assert_eq!(d.used(CARS[2], 8 << 22 | 2 << 17 | 5), None);
        // Not at once again, but for what is first seen; after a load all are new.
        let was = d.looks;
        d.look(BASE, 9650, false);
        assert_eq!(d.looks, was);
        d.look(BASE, 9650, true);
        d.look(BASE, 9700, true);
        assert_eq!((d.looks, d.many()), (was + 1, [3, 1]));
        d.clear();
        d.look(BASE, 9700, false);
        assert_eq!(d.used(CARS[2], 7 << 22 | 2 << 17 | 5), Some(Came(true)));
        // Without the game's memory nobody came.
        d.look(BASE + 8, 20_000, false);
        assert_eq!(d.many(), [0, 0]);
    }

    /// All people of a busy place are looked at twice a second, on the snow's thread: that is few reads.
    #[test]
    fn all_people_are_few_reads() {
        let (m, mut d) = (Memory::world(), Drivers::default());
        let car = |n: usize| 0x7000_0000 + n * 0x10_0000;
        (0..60).for_each(|n| _ = m.vehicle(car(n), n));
        (0..5).for_each(|n| m.pulls(n, car(n), car(55 + n)));
        // Two in some, one in most, and as many on foot.
        (0..150).filter(|n| *n != 12).for_each(|n| m.somebody(n, (n < 75).then_some((car(n % 55), n % 3 != 0))));
        m.there(200);
        READS.set(0);
        d.look(BASE, 1000, false);
        println!("{} reads for {:?}", READS.get(), d.many());
        assert_eq!(d.many(), [149, 60]);
        assert!(READS.get() <= 600, "{}", READS.get());
    }

    /// A vehicle without any seats, as a trailer, has nobody at its wheel. One whose seats cannot be read is not known to
    /// have nobody.
    #[test]
    fn a_trailer_has_nobody_at_its_wheel() {
        let m = Memory::world();
        m.vehicle(0x7000_0000, 3);
        let of = || driver(BASE, &|at, bytes| m.0.borrow().get(&at).filter(|v| v.0 == bytes).map(|v| v.1), 0x7000_0000);
        assert_eq!(of(), Some(NOBODY));
        m.put(0x6000_0000 + (3 * 100 + 40) * 2, 2, 90);
        assert_eq!(of(), None);
        m.put(0x6000_0000 + (3 * 100 + 40) * 2, 2, 0xFFFF);
        assert_eq!(of(), Some(NOBODY));
    }

    /// A car he left is his until another drives it, or it is not there any more.
    #[test]
    fn a_car_he_left_stays_his_until_another_drives_it() {
        let left = || {
            let (m, mut p) = (Memory::world(), Player::default());
            let [car, seats] = m.vehicle(0x7000_0000, 3);
            m.get_in(0x7000_0000);
            m.put(seats + SEATS + 4, 4, 9 << 17 | 12);
            m.see(&mut p);
            m.get_in(0);
            m.see(&mut p); // still at the wheel, as it is told a moment later
            assert_eq!(p.whose(car), Whose::Player);
            m.put(seats + SEATS + 4, 4, NOBODY);
            m.see(&mut p);
            assert_eq!(p.whose(car), Whose::Player);
            (m, p, car, seats)
        };
        let (m, mut p, car, seats) = left();
        m.put(seats + SEATS + 4, 4, 9 << 17 | 30);
        m.see(&mut p);
        assert_eq!((p.ped, p.whose(car)), (PED, Whose::Others));
        m.put(seats + SEATS + 4, 4, NOBODY);
        m.see(&mut p);
        assert_eq!(p.whose(car), Whose::Others); // and does not come back to him
        // Another vehicle has its place in memory.
        let (m, mut p, car, _) = left();
        m.put(0x7000_0000 + 0x9C, 4, 8 << 22 | 2 << 17 | 3);
        m.see(&mut p);
        assert_eq!(p.whose(car), Whose::Others);
    }

    #[test]
    fn without_the_player_all_are_others() {
        let there = || {
            let (m, mut p) = (Memory::world(), Player::default());
            let [car, _] = m.vehicle(0x7000_0000, 3);
            m.get_in(0x7000_0000);
            m.see(&mut p);
            assert_eq!((p.ped, p.whose(car)), (PED, Whose::Player));
            (m, p, car)
        };
        // None, no person, a person's number that is none, no memory at all.
        for (at, bytes, v) in [(BASE + RVA_PLAYER, 8, 0), (PED + 0x30, 1, 2), (PED + 0x9C, 4, 3 << 17 | NOBODY), (PED + 0x9C, 1, 0)] {
            let (m, mut p, car) = there();
            m.put(at, bytes, v);
            m.see(&mut p);
            assert_eq!((p.ped, p.whose(car)), (0, Whose::Others), "{at:#x}");
        }
        // He is known, but his state is another's, or what he is in is no vehicle.
        for (at, bytes, v) in [(Memory::state() + 8, 8, 0x4000_0000), (Memory::state() + STATE_VEHICLE, 8, PED), (BASE + RVA_POOLS, 8, 0)] {
            let (m, _, car) = there();
            let mut p = Player::default();
            m.put(at, bytes, v);
            m.see(&mut p);
            assert_eq!((p.ped, p.whose(car)), (PED, Whose::Others), "{at:#x}");
        }
    }
}
