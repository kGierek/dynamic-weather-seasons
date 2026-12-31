//! The ground of the town, read from the mesh the game's pedestrians find their way on, and never written. The mesh lies in
//! cells of 128 m, of which the game has those about the player, as polygons with corners: each says whether it is a pavement
//! and how many people the game puts there, and whether it lies below something, as a roof, an awning or a bridge: where people
//! go when it rains ([`Pavements`]). For [`super::ruts`], which has the snow trodden on the first and none on the second.

use std::collections::HashMap;

use super::super::rd_all;
use super::rd;

const RVA_MESHES: usize = 0xA9E_8898; // where the cells that are loaded are kept
const CAPACITY: usize = 0x68; // in it: the size of a hash table, and the table: each cell's number and its entry's
const TABLE: usize = 0x70;
const ENTRIES: usize = 0x78; // the entries, 16 bytes each: the cell, and another entry that counts instead
const MANY: usize = 0x80;
const NO_ENTRY: u32 = 0x3F_FFFF;

/// The side of a cell (m), how many are across, and which one has the middle of the map.
pub(super) const CELL: f32 = 128.0;
const ACROSS: i32 = 512;
const MIDDLE: f32 = 256.0;

const FLAGS: usize = 0x10; // in a cell
const PACKED: u32 = 1; // its corners are numbers of 16 bits, parts of its size, and not places; it moves with something
const MOVES: u32 = 4;
const SIZE: usize = 0x60;
const PLACES: usize = 0x70;
const PLAIN: usize = 0x78;
const CORNERS: usize = 0x80;
const POLYGONS: usize = 0x98;
const HOW_MANY: usize = 0xC4;
const FROM: usize = 0xE0;
/// Each of these three tables is in parts of 16 KB: so many of its things are in one.
const PLACES_EACH: usize = 2730;
const CORNERS_EACH: usize = 0x2000;
const POLYGONS_EACH: usize = 372;
const POLYGON: usize = 0x2C;

/// Of a polygon's flags: it is water; something is over it; it is indoors; how many people are there; it is a pavement.
const WATER: (usize, u8) = (0x08, 0x80);
const BELOW: (usize, u8) = (0x08, 8);
const INDOORS: (usize, u8) = (0x19, 2);
const PEOPLE: usize = 0x1A;
const PAVEMENT: (usize, u8) = (0x1B, 8);

/// What a polygon is that is kept: in the lowest bits how many people the game puts there (0 to 7), and whether it is a pavement, and below something.
const MANY_WALK: u8 = 7;
const PAVED: u8 = 8;
const SHELTERED: u8 = 16;
/// Of all others, which just lie open, only those so near one below something are kept (m), and so near the edge of the cell, as nobody has looked
/// beyond it.
const OPEN: f32 = 4.0;

/// So often it is looked which cells are there (ms), and up to so far from the camera (m).
const LOOKS: u64 = 500;
const ABOUT: f32 = 300.0;
const KEPT: f32 = 600.0;
const MOST: usize = 60_000;

/// The ground of a cell, as far as it is kept.
#[derive(Default)]
pub(super) struct Cell {
    /// Of each polygon what it is ([`MANY_WALK`], [`PAVED`], [`SHELTERED`]), and where its corners end.
    each: Vec<(u8, u32)>,
    corners: Vec<[f32; 3]>,
}

impl Cell {
    /// What each of its polygons is, and their corners, one after the other round it.
    fn all(&self) -> impl Iterator<Item = (u8, &[[f32; 3]])> {
        let mut from = 0;
        self.each.iter().map(move |&(is, to)| {
            let corners = &self.corners[from..to as usize];
            from = to as usize;
            (is, corners)
        })
    }

    /// How many people there are on each of its pavements, and their corners.
    pub(super) fn pavements(&self) -> impl Iterator<Item = (u8, &[[f32; 3]])> {
        self.all().filter(|p| p.0 & PAVED != 0).map(|(is, corners)| (is & MANY_WALK, corners))
    }

    /// The corners of all that lies below something, or of all that lies open beside that.
    pub(super) fn ground(&self, sheltered: bool) -> impl Iterator<Item = &[[f32; 3]]> {
        self.all().filter(move |p| (p.0 & SHELTERED != 0) == sheltered).map(|p| p.1)
    }

    /// Whether anything in it lies below something.
    pub(super) fn has_shelter(&self) -> bool {
        self.each.iter().any(|p| p.0 & SHELTERED != 0)
    }

    pub(super) fn many(&self) -> usize {
        self.each.len()
    }

    /// Lets go of what only lies open, but for what is near something that does not ([`OPEN`]). `from`: its south-west corner.
    fn keeps(&mut self, from: [f32; 2]) {
        const SIDE: usize = (CELL / OPEN) as usize + 4;
        // Squares of so many m, with two more on each side: those that something sheltered is on or beside, and those at the edge.
        let on = |corners: &[[f32; 3]]| {
            [0, 1].map(|i| {
                let of = |v: f32| ((v - from[i]) / OPEN + 2.0).clamp(0.0, SIDE as f32 - 1.0) as usize;
                corners.iter().fold([SIDE, 0], |[lo, hi], c| [lo.min(of(c[i])), hi.max(of(c[i]))])
            })
        };
        let mut near: Vec<bool> = (0..SIDE * SIDE).map(|i| [i % SIDE, i / SIDE].iter().any(|v| *v < 3 || *v > SIDE - 4)).collect();
        for (_, corners) in self.all().filter(|p| p.0 & SHELTERED != 0) {
            let [x, y] = on(corners);
            for y in y[0].saturating_sub(1)..=(y[1] + 1).min(SIDE - 1) {
                near[y * SIDE + x[0].saturating_sub(1)..=y * SIDE + (x[1] + 1).min(SIDE - 1)].fill(true);
            }
        }
        let is_near = |corners: &[[f32; 3]]| {
            let [x, y] = on(corners);
            (y[0]..=y[1]).any(|y| near[y * SIDE + x[0]..=y * SIDE + x[1]].contains(&true))
        };
        *self = self.only(|is, corners| is & (PAVED | SHELTERED) != 0 || is_near(corners));
    }

    fn only(&self, keeps: impl Fn(u8, &[[f32; 3]]) -> bool) -> Cell {
        let mut kept = Cell::default();
        for (is, corners) in self.all().filter(|(is, corners)| keeps(*is, corners)) {
            kept.corners.extend_from_slice(corners);
            kept.each.push((is, kept.corners.len() as u32));
        }
        kept
    }

    fn bytes(&self) -> usize {
        self.each.capacity() * size_of::<(u8, u32)>() + self.corners.capacity() * size_of::<[f32; 3]>()
    }
}

/// The number of the cell a place is in.
pub(super) fn cell_of(p: [f32; 2]) -> Option<u32> {
    let [x, y] = p.map(|v| (v / CELL + MIDDLE).floor() as i32);
    ([x, y].iter().all(|v| (0..ACROSS).contains(v)) && (x | y) != 0).then(|| (y as u32) << 9 | x as u32)
}

fn corner_of(cell: u32) -> [f32; 2] {
    [cell & 511, cell >> 9].map(|v| (v as f32 - MIDDLE) * CELL)
}

/// Where the game has the cell with this number, if it is loaded.
fn mesh(base: usize, cell: u32) -> Option<usize> {
    let far = |p: &usize| (0x10000..1 << 47).contains(p);
    let all = rd::<usize>(base + RVA_MESHES).filter(far)?;
    let (capacity, table) = (rd::<u32>(all + CAPACITY)?, rd::<usize>(all + TABLE).filter(far)?);
    if !capacity.is_power_of_two() || capacity > 1 << 20 {
        return None;
    }
    // Its place in the table, or one of the next ones.
    let mut at = cell ^ cell >> 16;
    at = at.wrapping_mul(0x85EB_CA6B);
    at = (at ^ at >> 13).wrapping_mul(0xC2B2_AE35);
    at ^= at >> 16;
    let entry = (0..capacity.min(4096)).find_map(|i| {
        let [key, entry] = rd::<[u32; 2]>(table + (at.wrapping_add(i) & (capacity - 1)) as usize * 8).unwrap_or_default();
        (key == cell || key == 0).then(|| (key == cell).then_some(entry & NO_ENTRY))
    })??;
    let (entries, many) = (rd::<usize>(all + ENTRIES).filter(far)?, u32::from(rd::<u16>(all + MANY)?));
    let read = |entry: u32| rd::<[u64; 2]>(entries + entry as usize * 16).filter(|_| entry < many);
    let [mut at, other] = read(entry)?;
    let other = other as u32 & NO_ENTRY;
    if other != NO_ENTRY {
        [at, _] = read(other)?;
    }
    Some(at as usize).filter(far)
}

/// A table of a cell, in parts that are read as they are needed.
struct Parts {
    parts: usize,
    each: usize,
    size: usize,
    read: HashMap<usize, Option<Vec<u8>>>,
}

impl Parts {
    fn new(mesh: usize, table: usize, each: usize, size: usize) -> Option<Parts> {
        let parts = rd::<usize>(rd::<usize>(mesh + table).filter(|p| *p > 0x10000)? + 0x10).filter(|p| *p > 0x10000)?;
        Some(Parts { parts, each, size, read: HashMap::new() })
    }

    /// One of its things. `all`: how many there are, if that is known: the last part has no more.
    fn get(&mut self, i: usize, all: usize) -> Option<&[u8]> {
        let (part, at) = (i / self.each, i % self.each * self.size);
        let (parts, each, size) = (self.parts, self.each, self.size);
        let read = || {
            let from = rd::<usize>(parts + part * 16).filter(|p| *p > 0x10000)?;
            // Where it is not known the last page may be the end of it.
            let most = each.min(all.saturating_sub(part * each)) * size;
            let mut to = vec![0u8; most];
            if rd_all(from, &mut to) {
                return Some(to);
            }
            let mut had = 0;
            while had < most {
                let by = (most - had).min(1024 - (from + had) % 1024);
                if !rd_all(from + had, &mut to[had..had + by]) {
                    break;
                }
                had += by;
            }
            to.truncate(had);
            Some(to)
        };
        self.read.entry(part).or_insert_with(read).as_ref()?.get(at..at + size)
    }
}

/// Whether these are the corners of a polygon without dents, as all of the mesh are: seen from above it turns the same way at each.
fn is_even(corners: &[[f32; 3]]) -> bool {
    let n = corners.len();
    let side = |i: usize| [0, 1].map(|k| corners[(i + 1) % n][k] - corners[i][k]);
    let turns = (0..n).map(|i| {
        let ([ax, ay], [bx, by]) = (side(i), side((i + 1) % n));
        (ax * by - ay * bx) / (ax.hypot(ay) * bx.hypot(by)).max(1e-6)
    });
    let [least, most] = turns.fold([0.0f32; 2], |[lo, hi], t| [lo.min(t), hi.max(t)]);
    // (Its corners are a few mm off: along a straight side it may turn a little both ways.)
    least > -0.05 || most < 0.05
}

fn number<const N: usize>(of: &[u8], at: usize) -> [u8; N] {
    std::array::from_fn(|i| of[at + i])
}

/// The ground of a cell, as long as it is there and is what it is taken for.
fn read(base: usize, cell: u32) -> Option<Cell> {
    let mesh_at = mesh(base, cell)?;
    let head = || Some((rd::<u32>(mesh_at + FLAGS)?, rd::<u32>(mesh_at + HOW_MANY)? as usize));
    let is @ (flags, many) = head()?;
    if flags & MOVES != 0 || many == 0 || many > MOST {
        return None;
    }
    let size = rd::<[f32; 3]>(mesh_at + SIZE)?;
    let from = rd::<[f32; 3]>(rd::<usize>(mesh_at + FROM).filter(|p| *p > 0x10000)?)?;
    let own = corner_of(cell);
    // (No number is no less than another.)
    let within = |i: usize| size[i] > 0.0 && from[i] > own[i] - 2.0 && from[i] + size[i] < own[i] + CELL + 2.0;
    if !(within(0) && within(1) && size[2].abs() < 1e4 && from[2].abs() < 1e4) {
        return None;
    }
    let mut polygons = Parts::new(mesh_at, POLYGONS, POLYGONS_EACH, POLYGON)?;
    let mut corners = Parts::new(mesh_at, CORNERS, CORNERS_EACH, 2)?;
    let mut places = if flags & PACKED != 0 { Some(Parts::new(mesh_at, PLACES, PLACES_EACH, 6)?) } else { None };
    let plain = rd::<usize>(mesh_at + PLAIN).unwrap_or_default();
    // How many of those that are no pavements, and of those that are, have dents.
    let (mut out, mut odd) = (Cell::default(), [0; 2]);
    for i in 0..many {
        let p = polygons.get(i, many)?;
        if p[WATER.0] & WATER.1 != 0 || p[INDOORS.0] & INDOORS.1 != 0 {
            continue;
        }
        let has = |(at, bit): (usize, u8), is: u8| if p[at] & bit != 0 { is } else { 0 };
        let (says, is) = (u32::from_le_bytes(number(p, 4)), p[PEOPLE] >> 4 & MANY_WALK | has(PAVEMENT, PAVED) | has(BELOW, SHELTERED));
        let (n, first) = ((says & 15) as usize, (says >> 4 & 0xF_FFFF) as usize);
        let place = |k: usize| {
            let v = usize::from(u16::from_le_bytes(number(corners.get(first + k, usize::MAX)?, 0)));
            let Some(places) = &mut places else { return rd::<[f32; 3]>(plain + v * 16) };
            let v = places.get(v, usize::MAX)?;
            let p: [f32; 3] = std::array::from_fn(|i| f32::from(u16::from_le_bytes(number(v, i * 2))) / 65536.0 * size[i] + from[i]);
            Some(p)
        };
        if n < 3 {
            continue;
        }
        let had = out.corners.len();
        for corner in (0..n).map(place) {
            out.corners.push(corner?);
        }
        odd[usize::from(is & PAVED != 0)] += usize::from(!is_even(&out.corners[had..]));
        out.each.push((is, out.corners.len() as u32));
    }
    let [rest, paved] = [0, PAVED].map(|is| odd[usize::from(is != 0)] * 10 <= out.each.iter().filter(|p| p.0 & PAVED == is).count());
    if !paved {
        return None; // the numbers mean something else
    }
    if !rest {
        out = out.only(|is, _| is & PAVED != 0);
    }
    out.keeps(own);
    (out.each.shrink_to_fit(), out.corners.shrink_to_fit()).0;
    // It was there all the time.
    (mesh(base, cell) == Some(mesh_at) && head() == Some(is)).then_some(out)
}

/// What there is of a cell, for the log.
fn what(base: usize, cell: u32) -> String {
    let all = rd::<usize>(base + RVA_MESHES).unwrap_or_default();
    let table = (rd::<u32>(all + CAPACITY).unwrap_or_default(), rd::<u16>(all + MANY).unwrap_or_default());
    let Some(at) = mesh(base, cell) else { return format!("cell {cell} not in {table:?}") };
    let head = [FLAGS, HOW_MANY].map(|i| rd::<u32>(at + i).unwrap_or_default());
    let from = rd::<usize>(at + FROM).and_then(rd::<[f32; 3]>).unwrap_or_default();
    // The beginning of each of its tables.
    let first = [POLYGONS, CORNERS, PLACES].map(|t| rd::<usize>(at + t).and_then(|p| rd::<usize>(p + 0x10)).and_then(rd::<usize>).and_then(rd::<[u32; 11]>).unwrap_or_default());
    format!("cell {cell} in {table:?}: {head:X?}, {:?} from {from:?}, {first:X?}", rd::<[f32; 3]>(at + SIZE).unwrap_or_default())
}

/// The ground about, each cell as it was when the game first had it.
#[derive(Default)]
pub(super) struct Pavements {
    pub(super) cells: HashMap<u32, Cell>,
    next: u64,
}

/// How many people walk on a pavement of which the mesh does not say it: that is so of most, in whole parts of the town.
const USUAL: u8 = 3;

impl Pavements {
    /// Now and then, on any thread: reads the cells the game has now and did not have before. Whether there are any.
    pub(super) fn look(&mut self, base: usize, cam: [f32; 2], now: u64) -> bool {
        if now < self.next {
            return false;
        }
        self.next = now + LOOKS;
        let off = |cell: u32| {
            let at = corner_of(cell);
            [0, 1].map(|i| (at[i] + CELL * 0.5 - cam[i]).abs() - CELL * 0.5).into_iter().fold(0.0, f32::max)
        };
        self.cells.retain(|cell, _| off(*cell) < KEPT);
        let (by, had) = ((ABOUT / CELL).ceil() as i32, self.cells.len());
        for cell in (-by..=by).flat_map(|y| (-by..=by).filter_map(move |x| cell_of([cam[0] + x as f32 * CELL, cam[1] + y as f32 * CELL]))) {
            if off(cell) < ABOUT && !self.cells.contains_key(&cell) {
                self.cells.extend(read(base, cell).map(|all| (cell, all)));
            }
        }
        self.cells.len() > had
    }

    /// How many people walk where a polygon says that so many do.
    pub(super) fn walk(people: u8) -> u8 {
        if people == 0 { USUAL } else { people.min(7) }
    }

    /// For the log: how many cells there are, how many polygons by how many people they have, and what there is of the camera's own cell if it was not read.
    pub(super) fn says(&self, base: usize, cam: [f32; 2]) -> String {
        let mut people = [0u32; 8];
        let all = || self.cells.values().flat_map(|c| &c.each);
        all().filter(|p| p.0 & PAVED != 0).for_each(|p| people[usize::from(p.0 & MANY_WALK)] += 1);
        let below = [SHELTERED | PAVED, SHELTERED, 0].map(|is| all().filter(|p| p.0 & (SHELTERED | PAVED) == is).count());
        let own = cell_of(cam).filter(|c| !self.cells.contains_key(c)).map_or(String::new(), |c| format!("; {}", what(base, c)));
        let mb = self.cells.values().map(Cell::bytes).sum::<usize>() as f32 / 1e6;
        format!("pavements in {} cells, by how many people {people:?}; below something {} of them and {} others, {} open ones beside; {mb:.1} MB{own}", self.cells.len(), below[0], below[1], below[2])
    }
}

/// Pavements in made-up memory.
#[cfg(test)]
pub(super) mod made {
    use super::super::super::mem::there;
    use super::*;

    /// Beside how many people there are: it is no pavement but some other ground, and it lies below something.
    pub(in super::super) const GROUND: u8 = 8;
    pub(in super::super) const ROOFED: u8 = 16;

    /// Puts cells with these polygons (how many people, with [`GROUND`] and [`ROOFED`]; corners) into the memory of the game that is at `base`, and no
    /// others.
    pub(in super::super) fn meshes(base: usize, all: &[(u8, Vec<[f32; 3]>)]) {
        let store = base + 0x200_0000_0000;
        there(base + RVA_MESHES, store);
        let (table, entries) = (store + 0x1000, store + 0x10_0000);
        let mut cells: Vec<u32> = all.iter().filter_map(|(_, c)| cell_of([c[0][0], c[0][1]])).collect();
        cells.sort_unstable();
        cells.dedup();
        there(store + CAPACITY, 64u32);
        there(store + TABLE, table);
        there(store + ENTRIES, entries);
        there(store + MANY, cells.len() as u16 + 3);
        (0..64).for_each(|i| there(table + i * 8, [0u32; 2]));
        for (n, &cell) in cells.iter().enumerate() {
            let mut h = cell ^ cell >> 16;
            h = h.wrapping_mul(0x85EB_CA6B);
            h = (h ^ h >> 13).wrapping_mul(0xC2B2_AE35);
            h ^= h >> 16;
            let at = (0..64).map(|i| table + ((h + i) & 63) as usize * 8).find(|at| rd::<u32>(*at) == Some(0)).unwrap();
            there(at, [cell, n as u32 + 3]);
            let mesh = store + 0x100_0000 * (n + 1);
            there(entries + (n + 3) * 16, [mesh as u64, u64::from(NO_ENTRY)]);
            let from = corner_of(cell);
            there(mesh + FLAGS, PACKED);
            there(mesh + SIZE, [CELL, CELL, 100.0, 0.0f32]);
            there(mesh + FROM, mesh + 0x800);
            there(mesh + 0x800, [from[0], from[1], -20.0, 0.0f32]);
            for (k, table) in [PLACES, CORNERS, POLYGONS].into_iter().enumerate() {
                there(mesh + table, mesh + 0x1000 + k * 0x100);
                there(mesh + 0x1000 + k * 0x100 + 0x10, mesh + 0x2000 + k * 0x1000);
                (0..64).for_each(|part| there(mesh + 0x2000 + k * 0x1000 + part * 16, mesh + 0x10_0000 * (k + 1) + part * 0x4000));
            }
            // (All of a part is there from the first one in it on.)
            let part = |k: usize, i: usize, each: usize, size: usize| {
                let at = mesh + 0x10_0000 * (k + 1) + i / each * 0x4000;
                if i.is_multiple_of(each) {
                    there(at, [0u8; 0x4000]);
                }
                at + i % each * size
            };
            let (mut many, mut corners) = (0, 0);
            // Between them there is water, and what is a pavement indoors.
            for (is, c) in all.iter().filter(|(_, c)| cell_of([c[0][0], c[0][1]]) == Some(cell)) {
                for (water, inside) in [(true, false), (false, true), (false, false)] {
                    let at = part(2, many, POLYGONS_EACH, POLYGON);
                    there(at, [0u8; POLYGON]);
                    there(at + 4, c.len() as u32 | (corners as u32) << 4);
                    there(at + WATER.0, u8::from(water) * WATER.1 | u8::from(is & ROOFED != 0) * BELOW.1);
                    there(at + INDOORS.0, u8::from(inside) * INDOORS.1);
                    there(at + PEOPLE, (is & MANY_WALK) << 4);
                    there(at + PAVEMENT.0, u8::from(is & GROUND == 0) * PAVEMENT.1);
                    many += 1;
                }
                for p in c {
                    there(part(1, corners, CORNERS_EACH, 2), corners as u16);
                    let v: [u16; 3] = [(p[0] - from[0]) / CELL, (p[1] - from[1]) / CELL, (p[2] + 20.0) / 100.0].map(|v| (v * 65536.0).round().min(65535.0) as u16);
                    there(part(0, corners, PLACES_EACH, 6), v);
                    corners += 1;
                }
            }
            there(mesh + HOW_MANY, many as u32);
        }
    }

    /// A pavement of this width along a line, in pieces of 5 m.
    pub(in super::super) fn along(from: [f32; 2], to: [f32; 2], wide: f32, z: f32, people: u8) -> Vec<(u8, Vec<[f32; 3]>)> {
        let d = [to[0] - from[0], to[1] - from[1]];
        let long = d[0].hypot(d[1]);
        let (way, n) = ([d[0] / long, d[1] / long], (long / 5.0).ceil() as usize);
        let at = |i: usize, side: f32| [from[0] + d[0] * i as f32 / n as f32 - way[1] * side, from[1] + d[1] * i as f32 / n as f32 + way[0] * side, z];
        (0..n).map(|i| (people, vec![at(i, -wide * 0.5), at(i + 1, -wide * 0.5), at(i + 1, wide * 0.5), at(i, wide * 0.5)])).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::mem::there;
    use super::made::{GROUND, ROOFED, along, meshes};
    use super::*;

    const AT: usize = 0x6300_0000_0000;

    /// All polygons of pavements under the open sky are read, with their corners where they are, from the cells that are there, and each once.
    #[test]
    fn pavements_are_read_from_the_mesh() {
        let mut all = along([10.0, 20.0], [110.0, 30.0], 3.0, 5.0, 4);
        // More than one part has room for: 3 polygons and 4 corners for each of these.
        (0..60).for_each(|i| all.extend(along([5.0, 40.0 + i as f32 * 1.2], [120.0, 40.0 + i as f32 * 1.2], 1.0, 6.0, 1)));
        all.extend(along([140.0, 20.0], [200.0, 20.0], 2.0, 7.0, 7));
        meshes(AT, &all);
        let mut p = Pavements::default();
        assert!(p.look(AT, [100.0, 60.0], 1000) && p.cells.len() == 2 && !p.look(AT, [100.0, 60.0], 1100) && !p.look(AT, [100.0, 60.0], 3000));
        let found: Vec<(u8, &[[f32; 3]])> = p.cells.values().flat_map(Cell::pavements).collect();
        assert_eq!((found.len(), p.cells.values().map(Cell::many).sum::<usize>()), (all.len(), all.len()));
        for (people, corners) in &all {
            let same = |f: &&(u8, &[[f32; 3]])| f.0 == *people && f.1.len() == corners.len() && f.1.iter().zip(corners).all(|(a, b)| (0..3).all(|i| (a[i] - b[i]).abs() < 0.005));
            assert!(found.iter().any(|f| same(&f)), "{corners:?}");
        }
        let says = p.says(AT, [100.0, 60.0]);
        assert!(says.contains("2 cells") && says.contains("[0, 1380, 0, 0, 21, 0, 0, 12]") && !says.contains("cell 1"), "{says}");
        assert!(p.says(AT, [-300.0, 60.0]).contains("not in (64, 5)"));
        // One that is there and not taken for what it is.
        let own = cell_of([100.0, 60.0]).unwrap();
        there(mesh(AT, own).unwrap() + FLAGS, PACKED | MOVES);
        let says = Pavements::default().says(AT, [100.0, 60.0]);
        assert!(says.contains(&format!("cell {own} in (64, 5): [5, 106B], [128.0, 128.0, 100.0] from [0.0, 0.0, -20.0], [[0, 4, ")), "{says}");
        there(mesh(AT, own).unwrap() + FLAGS, PACKED);
        // Its entry can name another one that counts instead, and its corners can be places as they are.
        let (entries, at) = (rd::<usize>(rd::<usize>(AT + RVA_MESHES).unwrap() + ENTRIES).unwrap(), mesh(AT, own).unwrap());
        let which = (3..5).find(|i| rd::<u64>(entries + i * 16) == Some(at as u64)).unwrap();
        (there(entries, [at as u64, u64::from(NO_ENTRY)]), there(entries + which * 16, [0u64, 0xFFC0_0000]));
        assert_eq!(mesh(AT, own), Some(at));
        there(at + FLAGS, 0u32);
        there(at + PLAIN, AT + 0x3_0000_0000);
        (0..8192).for_each(|i| there(AT + 0x3_0000_0000 + i * 16, [i as f32 * 0.01, 7.0, 8.0, 1.0f32]));
        let mut plain = Pavements::default();
        plain.look(AT, [100.0, 60.0], 1000);
        // (All in one line: as good as no polygons, but none of them has a dent.)
        assert!(plain.cells[&own].pavements().next().is_some_and(|(_, c)| c == [[0.0, 7.0, 8.0], [0.01, 7.0, 8.0], [0.02, 7.0, 8.0], [0.03, 7.0, 8.0]]));
        meshes(AT, &all);
        // They are gone far off, and there again when one comes back.
        assert!(!p.look(AT, [2000.0, 60.0], 5000) && p.cells.is_empty() && p.look(AT, [300.0, 60.0], 7000) && p.cells.len() == 2);
    }

    /// What lies below something is known, and of what just lies open that beside it and that at the cell's edge.
    #[test]
    fn what_is_below_a_roof_is_known() {
        // Squares of 4 m, a roof over some of them; and one more over a pavement.
        let square = |x: f32, y: f32| vec![[x, y, 5.0], [x + 4.0, y, 5.0], [x + 4.0, y + 4.0, 5.0], [x, y + 4.0, 5.0]];
        let roofed = |x: usize, y: usize| (12..16).contains(&x) && (10..13).contains(&y);
        let mut all: Vec<(u8, Vec<[f32; 3]>)> = (0..32 * 32).map(|i| (GROUND | if roofed(i % 32, i / 32) { ROOFED } else { 0 }, square((i % 32) as f32 * 4.0, (i / 32) as f32 * 4.0))).collect();
        all.push((ROOFED | 3, vec![[100.0, 100.0, 9.0], [102.0, 100.0, 9.0], [102.0, 103.0, 9.0]]));
        meshes(AT, &all);
        let mut p = Pavements::default();
        assert!(p.look(AT, [60.0, 60.0], 1000));
        let cell = &p.cells[&cell_of([60.0, 60.0]).unwrap()];
        assert!(cell.has_shelter() && cell.ground(true).count() == 13 && cell.pavements().map(|p| p.0).eq([3]));
        let from: Vec<[usize; 2]> = cell.ground(false).map(|c| [0, 1].map(|i| (c[0][i] / 4.0).round() as usize)).collect();
        let is_edge = |v: &usize| *v == 0 || *v == 31;
        // (Those that touch a square beside it count, too: their corners are on the line between two.)
        let near = |[x, y]: [usize; 2]| (10..18).contains(&x) && (8..15).contains(&y);
        let far = |[x, y]: [usize; 2]| !(9..19).contains(&x) || !(7..16).contains(&y);
        assert!((0..32 * 32).map(|i| [i % 32, i / 32]).filter(|a| near(*a) && !roofed(a[0], a[1]) || a.iter().any(is_edge)).all(|a| from.contains(&a)));
        assert!(from.iter().all(|a| !far(*a) || a.iter().any(|v| *v < 2 || *v > 29) || a[0].abs_diff(25) < 4 && a[1].abs_diff(25) < 4), "{from:?}");
        let says = p.says(AT, [60.0, 60.0]);
        assert!(says.contains("below something 1 of them and 12 others"), "{says}");
    }

    /// Where the memory has something else nothing is read.
    #[test]
    fn what_is_no_mesh_is_not_read() {
        let all = along([10.0, 20.0], [110.0, 20.0], 3.0, 5.0, 4);
        let read = |change: &dyn Fn(usize)| {
            meshes(AT, &all);
            change(mesh(AT, cell_of([10.0, 20.0]).unwrap()).unwrap());
            Pavements::default().look(AT, [0.0, 0.0], 1000)
        };
        assert!(read(&|_| {}));
        assert!(!read(&|m| there(m + HOW_MANY, u32::MAX)) && !read(&|m| there(m + FLAGS, PACKED | MOVES)));
        assert!(read(&|m| there(m + SIZE, [100.0f32, 90.0, 20.0])) && !read(&|m| there(m + SIZE, [512.0f32; 3])) && !read(&|m| there(m + SIZE, [f32::NAN; 3])) && !read(&|m| there(m + 0x800, [f32::NAN; 3])) && !read(&|m| there(m + POLYGONS, 0usize)));
        // Corners that are in no order.
        assert!(!read(&|m| (0..80usize).for_each(|i| there(m + 0x20_0000 + i * 2, (i * 37 % 80) as u16))));
        assert!(!read(&|_| there(AT + RVA_MESHES, 0usize)) && mesh(AT, 7).is_none() && cell_of([-40_000.0, 0.0]).is_none());
    }

    /// Where only the corners of other ground are in no order the pavements are there all the same, and none of the rest.
    #[test]
    fn pavements_do_not_depend_on_other_ground() {
        let mut all = along([10.0, 20.0], [110.0, 20.0], 3.0, 5.0, 4);
        let walks = all.len();
        all.extend((0..60).map(|i| (GROUND | ROOFED, [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]].map(|[x, y]| [10.0 + i as f32 * 1.5 + x, 60.0 + y, 5.0]).to_vec())));
        let read = |change: &dyn Fn(usize)| {
            meshes(AT, &all);
            change(mesh(AT, cell_of([10.0, 20.0]).unwrap()).unwrap());
            let mut p = Pavements::default();
            p.look(AT, [0.0, 0.0], 1000);
            p.cells.values().map(|c| [c.pavements().count(), c.ground(true).count()]).next()
        };
        assert_eq!(read(&|_| {}), Some([walks, 60]));
        // Each square's second and third corner in the wrong order.
        let first = all[..walks].iter().map(|p| p.1.len()).sum::<usize>();
        let crossed = |m: usize| (0..60).for_each(|i| [1, 2].into_iter().zip([2, 1]).for_each(|(k, is)| there(m + 0x20_0000 + (first + i * 4 + k) * 2, (first + i * 4 + is) as u16)));
        assert_eq!(read(&crossed), Some([walks, 0]));
    }
}
