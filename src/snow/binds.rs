//! What a program reads, written as the renderer reads it (`hustler-pc`, `render/bindings.rs`: tag `VSH5`).
use darner_shader::emit::sites::{RTAS_VIEWS, SLOT_RTAS, USER_RTAS};
use darner_shader::emit::{EVERY_ENTRY, HostShader, ROOTED_CBV, SLOT_FAULTS, USER_GROUP_BASE, USER_QUAD_MASK, USER_RAW_SHIFTS, USER_VIEW_ADDRESS, WHOLE_LIST};
use darner_shader::{HwStage, NativeProgram, ResourceType, RootType};

/// Words of a view's record in a table.
const RECORD: u32 = 8;
const FROM_US: u32 = 6;
/// The renderer's word of nought.
const ZERO: u32 = FROM_US + 0x10a;
/// The renderer's word of how early the raw views begin that a program's own registers show.
const RAW_SHIFTS: u32 = FROM_US + 0x10b;

/// A structure for rays a program traces: `t<248 + k>`, at an entry of a table. `places`: it looks up the triangles it hits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Structure {
    pub k: u8,
    pub slot: u8,
    pub entry: u32,
    pub places: bool,
}

struct Words(Vec<u8>);

impl Words {
    fn word(&mut self, w: u32) {
        self.0.extend(w.to_le_bytes());
    }

    fn rows<const N: usize>(&mut self, rows: &[[u32; N]]) {
        self.word(rows.len() as u32);
        rows.iter().flatten().for_each(|&w| self.word(w));
    }

    fn bytes(&mut self, b: &[u8]) {
        self.word(b.len() as u32);
        self.0.extend(b);
    }
}

/// The entries of the views in table `slot` the game's program says it uses, without those of constants.
fn entries(native: &NativeProgram, slot: u8) -> impl Iterator<Item = u32> + '_ {
    let views = native.used.iter().filter(move |u| u.root == RootType::Table && u.slot == slot && matches!(u.kind, ResourceType::Srv | ResourceType::Uav));
    views.map(|u| u.table_offset_dwords / RECORD)
}

/// So many views can be in one table where all of them are (Tequila's `compact_bundle`).
const IN_ONE: std::ops::RangeInclusive<usize> = 3..=48;

/// The binding data of `s`, made from `native`. An error where the renderer has nothing for what the program reads. `one_table`: all views
/// that are read through tables of descriptors are in one, as far as their registers follow each other. (The program is the same: only the
/// root signature the renderer makes from this is another.)
pub fn written(s: &HostShader, native: &NativeProgram, structures: &[Structure], one_table: bool) -> Result<Vec<u8>, String> {
    let stage = match s.stage {
        HwStage::Vs => 4,
        HwStage::Ps => 5,
        HwStage::Ms => 6,
        HwStage::Cs => 7,
        other => return Err(format!("a program of stage {other:?}")),
    };
    if s.root_uavs.contains(&SLOT_FAULTS) {
        return Err("it reads the game's memory by address, which the renderer has no list for".to_owned());
    }
    // The structures its own walks were replaced by, and those its replacement declares.
    let mut structures = structures.to_vec();
    let mut user = Vec::with_capacity(s.user_data.len());
    for u in &s.user_data {
        let (from, dword) = match u.root {
            RootType::Constants => (0, u.dword),
            RootType::Table => (2, u.dword),
            RootType::Other(n) if (USER_RTAS..USER_RTAS + u32::from(RTAS_VIEWS)).contains(&n) => {
                let k = (n - USER_RTAS) as u8;
                if !structures.iter().any(|t| t.k == k) {
                    structures.push(Structure { k, slot: u.slot, entry: u.dword / RECORD, places: false });
                }
                (ZERO, 0)
            }
            RootType::Other(USER_RAW_SHIFTS) => (RAW_SHIFTS, 0),
            RootType::Other(n @ (USER_GROUP_BASE | USER_QUAD_MASK)) => (FROM_US + n, 0),
            RootType::Other(n) if n == USER_VIEW_ADDRESS || n == USER_VIEW_ADDRESS + 1 => (FROM_US + n, u.dword),
            // How far a root view begins early: nought, the renderer binds the very address. Darner's reflections, glass and screen effects:
            // nought is the game's own way.
            RootType::Other(_) => (ZERO, 0),
            other => return Err(format!("a word from {other:?}")),
        };
        user.push([u.index, u32::from(u.slot), from, dword]);
    }
    structures.retain(|t| s.root_srvs.contains(&(SLOT_RTAS + t.k)));
    if s.rooted.iter().any(|r| r.1 == WHOLE_LIST) {
        return Err("a list behind a root view".to_owned());
    }
    let rooted: Vec<[u32; 3]> = s.rooted.iter().zip(u32::from(ROOTED_CBV)..).map(|(&(slot, entry), b)| [b, u32::from(slot), entry]).collect();
    let mut cbvs = s.root_cbvs.clone();
    cbvs.extend(rooted.iter().map(|r| r[0] as u8));
    cbvs.sort_unstable();
    cbvs.dedup();
    let mut uavs = s.root_uavs.clone();
    // (Darner names them for its own binding; the renderer has what each structure wants from its row.)
    uavs.retain(|&u| u < SLOT_RTAS);
    if structures.iter().any(|t| t.places) {
        uavs.extend(structures.iter().filter(|t| t.places).map(|t| SLOT_RTAS + t.k));
        uavs.push(254);
    }
    let mut slot_views = Vec::new();
    for &(slot, entry) in &s.slot_views {
        if entry != EVERY_ENTRY {
            slot_views.push([u32::from(slot), entry]);
        } else {
            slot_views.extend(entries(native, slot).map(|e| [u32::from(slot), e]));
        }
    }
    slot_views.sort_unstable();
    slot_views.dedup();

    let mut out = Words(b"VSH5".to_vec());
    out.word(stage);
    out.bytes(&[]);
    out.rows(&user);
    out.rows(&s.samplers);
    let samplers: Vec<[u32; 10]> = s
        .static_samplers
        .iter()
        .map(|t| {
            let [u, v, w] = t.address;
            [t.filter, u, v, w, t.mip_lod_bias.to_bits(), t.max_anisotropy, t.comparison, t.border, t.min_lod.to_bits(), t.max_lod.to_bits()]
        })
        .collect();
    out.rows(&samplers);
    out.bytes(&cbvs);
    out.bytes(&s.root_srvs);
    out.bytes(&uavs);
    // (Views chosen by a root constant: every view is in its slot at all times here, so nobody has to know them before.)
    out.rows::<5>(&[]);
    out.rows(&s.half_views.iter().map(|&(slot, word)| [u32::from(slot), word]).collect::<Vec<_>>());
    out.word(s.half_accesses);
    out.word(s.lds_meetings[0]);
    out.word(s.lds_meetings[1]);
    out.rows(&s.constant_reads.iter().map(|&(slot, word, end, more)| [u32::from(slot), word, end, more]).collect::<Vec<_>>());
    out.rows(&slot_views);
    out.rows(&rooted);
    // (Raw buffers bound by their address, and the structures.)
    let mut addressed: Vec<[u32; 4]> = s.tables.raw.iter().map(|&(t, slot, entry, end)| [u32::from(t), u32::from(slot), entry, end]).collect();
    addressed.extend(structures.iter().map(|t| [u32::from(SLOT_RTAS + t.k), u32::from(t.slot), t.entry, u32::from(t.places)]));
    out.rows(&addressed);
    let four = |rows: &[(u8, u8, u32, u8)]| -> Vec<[u32; 4]> {
        rows.iter().map(|&(register, slot, entry, kind)| [u32::from(register), u32::from(slot), entry, u32::from(kind)]).collect()
    };
    out.rows(&four(&s.tables.views));
    let views = &s.tables.views;
    let follow = views.windows(2).all(|v| u16::from(v[0].0) + 1 == u16::from(v[1].0));
    let shared = if one_table && follow && IN_ONE.contains(&views.len()) { views.len() as u32 } else { u32::from(s.tables.shared) };
    out.word(shared);
    out.rows(&four(&s.tables.samplers));
    out.rows(&four(&s.tables.unordered));
    out.word(u32::from(s.tables.packed));
    out.word(u32::from(s.tables.unordered_shift_base));
    // (A digest with the key of the tool that made the first pack, which nobody checks.)
    out.0.extend([0; 32]);
    Ok(out.0)
}

/// Binding data with the registers of its root views in rising order: the renderer takes each of these three lists as a set, and one
/// converter writes them as the program comes to them, another one by their numbers. As it is where it cannot be read.
pub fn in_order(data: &[u8]) -> Vec<u8> {
    let word = |at: usize| data.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let sorted = || {
        let mut out = data.to_vec();
        // The tag and the stage; the code; then three lists of rows, so many bytes each.
        let mut at = 8;
        for size in [1, 16, 16, 40] {
            at = word(at)?.checked_mul(size)?.checked_add(at + 4)?;
        }
        for _ in 0..3 {
            let end = word(at)?.checked_add(at + 4)?;
            out.get_mut(at + 4..end)?.sort_unstable();
            at = end;
        }
        Some(out)
    };
    sorted().unwrap_or_else(|| data.to_vec())
}

#[cfg(test)]
mod tests {
    use super::in_order;

    #[test]
    fn the_order_of_root_views_says_nothing() {
        let of = |views: [&[u8]; 3], last: u8| {
            let mut out = Vec::from(*b"VSH5");
            // The stage, no code, one word of 16 bytes, no console samplers, one sampler of 40.
            [5u32, 0, 1].iter().for_each(|w| out.extend(w.to_le_bytes()));
            out.extend([9; 16]);
            [0u32, 1].iter().for_each(|w| out.extend(w.to_le_bytes()));
            out.extend([7; 40]);
            for v in views {
                out.extend((v.len() as u32).to_le_bytes());
                out.extend(v);
            }
            out.push(last);
            out
        };
        let (one, other) = (of([&[131, 130, 128], &[], &[2, 1]], 3), of([&[128, 130, 131], &[], &[1, 2]], 3));
        assert_eq!((in_order(&one), in_order(&other)), (other.clone(), other.clone()));
        assert_ne!(in_order(&of([&[128, 130, 131], &[], &[1, 2]], 4)), other);
        // What ends too early, or says so, stays as it is.
        for n in 0..one.len() - 1 {
            assert_eq!(in_order(&one[..n]), one[..n]);
        }
    }
}
