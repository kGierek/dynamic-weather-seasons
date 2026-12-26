//! Who the player is, and which vehicle is his, as his own tracks can stay for another time than
//! all others. Found the way the game's own functions for its scripts do it (who the player is,
//! his last vehicle, a vehicle's driver and its trailer), but only by reading its memory. What
//! cannot be read is nobody's: then all tracks are others'.

use super::super::rd;
use super::feet::{IN_VEHICLE, PERSON, RVA_POOLS, RVA_SLOTS as RVA_PEOPLE, RVA_SLOTS_PER as RVA_PARTS, SLOT_STATE};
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

/// The vehicle this person is in, at the wheel or not.
fn vehicle_of(base: usize, read: Read, ped: usize, n: usize) -> Option<usize> {
    let state = part(read, PEOPLE.map(|at| base + at), n, SLOT_STATE).filter(|&s| of(read, s, ped))?;
    let inside = read(state + 0x10, 4)? as u32 & IN_VEHICLE != 0;
    inside.then(|| ptr(read, state + STATE_VEHICLE))?.filter(|&v| which(read, v, VEHICLE).is_some())
}

/// The one he is in or was in last.
fn last_of(base: usize, read: Read, ped: usize, n: usize) -> Option<usize> {
    let state = part(read, PEOPLE.map(|at| base + at), n, SLOT_STATE).filter(|&s| of(read, s, ped))?;
    ptr(read, state + STATE_VEHICLE).filter(|&v| which(read, v, VEHICLE).is_some())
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
    let seats = part(read, KIND_TABLES.map(|at| table + at), which(read, vehicle, VEHICLE)?, slot)?;
    let drives = read(seats + SEAT_DRIVES, 1)?;
    if drives >= MOST_SEATS { Some(NOBODY) } else { Some(read(seats + SEATS + drives * 4, 4)? & NOBODY) }
}

/// Whether nobody is at the wheel of a vehicle, by its set of wheels, as far as that can be read.
pub(super) fn empty(base: usize, set: usize) -> bool {
    ptr(&number, set + 8).is_some_and(|v| nobody(base, v & !0xF))
}

/// The same by the vehicle itself.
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
    /// Its wheels, and those of what it pulls; 0 for none.
    wheels: [usize; 2],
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
            self.wheels = [of(Some(v)), of(pulled(base, read, v))];
        } else if self.vehicle != 0 {
            let still = read(self.vehicle + 0x9C, 4) == Some(self.id) && driver(base, read, self.vehicle).is_some_and(|d| d == NOBODY || d == n);
            if !still {
                (self.vehicle, self.wheels) = (0, [0; 2]);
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
        m.put(0x7200_0000 + PULLED, 8, 0);
        m.see(&mut p);
        assert_eq!((p.whose(car), p.whose(other)), (Whose::Others, Whose::Player));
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
