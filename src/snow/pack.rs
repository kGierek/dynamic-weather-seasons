//! Our shaders for the layers that run the game as a finished PC program: Darner, Tequila's native version and others of their kind.
//!
//! They draw with finished PC programs alone, those in their `render.pack`, which they made on the player's PC from the game's own
//! shaders. A pipeline with any other program is taken without a word (hr 0) and never drawn: with ours there was no snow at all,
//! and no grass or fields far off. So ours are put into the pack too, made here from what [`super::builder`] rebuilt out of the
//! game's, by Darner's converter (its crate `darner-shader`, GPL-3.0-or-later; `binds` is from its `darner-pack`). Nothing of
//! the game is shipped.
//!
//! All of them have the pack and its binding data in the same form. Their converters differ, so what one makes of the game's own
//! program is looked at first ([`way`]): ours go in only where they are bound as that one is.
//!
//! The pack is read once, as the game starts: what is put in counts from the next start on. Until then the game's own shader stays.
//! The list at its front has room for 65,536 programs and holds some 38,000. Ours go into what is left there, so the file stays as
//! long as it was and keeps its time: the layer takes it for the one it made, and makes nothing anew. When that is full, those of
//! earlier versions of the mod go.

use std::collections::HashSet;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use darner_shader::emit;
use darner_shader::{Container, FourCC, HwStage};

#[path = "binds.rs"]
mod binds;

pub(super) const TAG: &[u8; 8] = b"HUSTLER2";
const HEAD: usize = 16;
const ENTRY: usize = 56;
type Row = [u8; ENTRY];
/// Where the layer's first program lies: behind room for so many rows. What a row has from before that is ours.
const FIRST: u64 = (HEAD + (ENTRY << 16)) as u64;
/// Its numbers of a pixel program's two forms: with the quad mask, and as it is.
const FORMS: [(u8, bool); 2] = [(2, false), (0, true)];
/// Where its view heap ends, and its view of nothing (`darner-pack`).
const LAST_VIEW: u32 = 999_999;
const NULL_VIEW: u32 = 606_782;
/// The converter goes deep.
const STACK: usize = 64 << 20;
/// Another process (a virus scanner, a backup) may hold the file for a while: it is opened again so many times, so long apart.
const AGAIN: (u32, Duration) = (60, Duration::from_millis(if cfg!(test) { 20 } else { 5000 }));

/// The kind of card the pack is for: the converter makes other programs for each.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Card {
    nvidia: bool,
    /// For AMD's, which kind, if the pack is from a layer that tells them apart.
    amd: bool,
    kind: Option<emit::Radeon>,
    lanes: u32,
    rays: bool,
}

impl Card {
    /// From the first line of the note: the game's hash, the card (Darner's `nvidia-32`, `amd-64-later`, Tequila's `nvidia-32+half`,
    /// `amd-64+half+rdna2`), the step's version, the pack's length, and behind that who made it, if it says so. What the version is does
    /// not matter: [`way`] looks at what the pack has.
    fn of(note: &str, bytes: u64) -> Result<Card, &'static str> {
        let words: Vec<&str> = note.lines().next().unwrap_or_default().split_whitespace().collect();
        let [_, card, _, len, ..] = words[..] else { return Err("its note is another one") };
        if len.parse() != Ok(bytes) {
            return Err("its note is for another one");
        }
        let unknown = "its card is not known";
        let mut words = card.split(['-', '+']);
        let (maker, lanes) = (words.next().unwrap_or_default(), words.next().and_then(|l| l.parse().ok()).ok_or(unknown)?);
        let rest: Vec<&str> = words.collect();
        let kind = [("rdna2", emit::Radeon::Rdna2), ("later", emit::Radeon::Later)].into_iter().find(|k| rest.contains(&k.0)).map(|k| k.1);
        // (Tequila names the older of AMD's alone.)
        let kind = kind.or((maker == "amd" && card.contains('+')).then_some(emit::Radeon::Later));
        let card = Card { nvidia: maker == "nvidia", amd: maker == "amd", kind, lanes, rays: !rest.contains(&"without") };
        matches!(maker, "nvidia" | "amd" | "other").then_some(card).ok_or(unknown)
    }
}

/// The pack as it was when the game started.
struct Pack {
    path: PathBuf,
    card: Card,
    /// Its programs: hash and stage, of those as they are.
    has: HashSet<(u64, u8)>,
}

static PACK: OnceLock<Result<Pack, String>> = OnceLock::new();
/// One of ours at a time.
static ONE: Mutex<()> = Mutex::new(());

/// Programs of ours, by hash.
struct Known {
    /// This run has asked for them.
    asked: Vec<u64>,
    /// They were in the pack as the game started and are no more: the layer still looks for them where they were.
    gone: Vec<u64>,
}

static KNOWN: Mutex<Known> = Mutex::new(Known { asked: Vec::new(), gone: Vec::new() });

fn known() -> MutexGuard<'static, Known> {
    KNOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Something was put in, and the player does not know it yet.
static NEW: AtomicBool = AtomicBool::new(false);

/// What a program is called there: the first bytes of the BLAKE3 of the whole container.
pub(super) fn hash(container: &[u8]) -> u64 {
    u64::from_be_bytes(*blake3::hash(container).as_bytes().first_chunk().expect("thirty-two are more"))
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().expect("four bytes"))
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().expect("eight bytes"))
}

/// `what` with the file, again and again while the system does not let us have it. What we say of it ourselves stands at once.
fn patiently<T>(mut what: impl FnMut() -> io::Result<T>) -> Result<T, String> {
    let mut left = AGAIN.0;
    loop {
        match what() {
            Err(e) if e.kind() != io::ErrorKind::Other && left > 0 => left -= 1,
            done => return done.map_err(|e| e.to_string()),
        }
        std::thread::sleep(AGAIN.1);
    }
}

/// The list at the front of the file: its rows.
fn rows(file: &mut (impl Read + Seek)) -> io::Result<Vec<Row>> {
    let mut head = [0; HEAD];
    file.seek(SeekFrom::Start(0))?;
    file.read_exact(&mut head)?;
    let count = u32_at(&head, 8) as usize;
    if &head[..8] != TAG || !(1..1 << 16).contains(&count) {
        return Err(io::Error::other("it is no pack as we know it"));
    }
    let mut list = vec![0; count * ENTRY];
    file.read_exact(&mut list)?;
    Ok(list.as_chunks::<ENTRY>().0.to_vec())
}

fn open(folders: &[PathBuf]) -> Result<Pack, String> {
    // (`DARNER_PC_RENDER_PACK`, `LARP_PC_RENDER_PACK`: each layer has a name of its own for it.)
    let named = std::env::vars_os().find(|(name, _)| name.to_string_lossy().ends_with("_PC_RENDER_PACK")).map(|(_, path)| PathBuf::from(path));
    let all = named.into_iter().chain(folders.iter().map(|f| f.join("render.pack")));
    let path = all.into_iter().find(|p| p.is_file()).ok_or("there is no render.pack")?;
    let mut file = File::open(&path).map_err(|e| e.to_string())?;
    let bytes = file.metadata().map_err(|e| e.to_string())?.len();
    let note = std::fs::read_to_string(path.with_file_name("render.pack.from")).map_err(|_| "it has no note")?;
    let card = Card::of(&note, bytes)?;
    let has = rows(&mut file).map_err(|e| e.to_string())?.iter().filter(|r| r[9] == 0).map(|r| (u64_at(r, 0), r[8])).collect();
    Ok(Pack { path, card, has })
}

/// Reads what the pack has, once, before the game makes its first pipeline. (While mods load, these layers have them see their program one
/// folder higher than it is.)
pub(super) fn begin(exe: Option<PathBuf>) {
    let folder = exe.as_deref().and_then(Path::parent).map(Path::to_owned);
    let folders: Vec<PathBuf> = folder.into_iter().flat_map(|f| [f.join("native"), f]).collect();
    let _ = PACK.set(open(&folders));
}

/// How it stands, for the log.
pub(super) fn state() -> String {
    match PACK.get() {
        Some(Ok(p)) => format!("{} programs, for {:?}", p.has.len(), p.card),
        Some(Err(e)) => format!("not usable: {e}"),
        None => "not looked at".to_owned(),
    }
}

/// Whether the game may draw with `container` now. If not it is put into the pack, on a thread of its own, for the next start.
/// `games`: the game's own program, in whose place it is to be.
pub(super) fn ready(name: &'static str, games: &[u8], container: &'static [u8]) -> bool {
    let Some(Ok(pack)) = PACK.get() else { return false };
    keep(&pack.path, games);
    let hash = hash(container);
    let mut known = known();
    known.asked.push(hash);
    if FORMS.iter().all(|f| pack.has.contains(&(hash, f.0))) && !known.gone.contains(&hash) {
        return true;
    }
    drop(known);
    let games = games.to_vec();
    let work = move || {
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let done = std::panic::catch_unwind(|| way(&pack.path, &games, pack.card).and_then(|way| convert(container, pack.card, way)).and_then(|made| put(&pack.path, hash, &made)));
        match done.unwrap_or_else(|_| Err("the converter gave up".to_owned())) {
            Ok(()) => {
                tracing::info!("snow: {name} shader {hash:016x} is in the pack now: it is used from the next start on");
                NEW.store(true, Ordering::Release);
            }
            Err(e) => tracing::warn!("snow: {name} shader {hash:016x} is not put into the pack: {e}"),
        }
    };
    let _ = std::thread::Builder::new().name("dws-pack".into()).stack_size(STACK).spawn(work);
    false
}

/// Whether to tell the player that a new start brings more. Once for all that came meanwhile, and no sooner than the last of them can have
/// come: the ground snow's, with the first snow. Without any there is nothing of ours to be seen.
pub(crate) fn news() -> bool {
    NEW.load(Ordering::Acquire) && super::all_came() && ONE.try_lock().is_ok() && NEW.swap(false, Ordering::AcqRel)
}

/// The game's programs that ours are made of, beside the pack: each, and behind it what it is called. The ground snow's comes with the first
/// snow and no sooner: kept, ours of a new version is made of it in that one's first start, not in the first with snow.
fn beside(path: &Path) -> PathBuf {
    path.with_file_name("render.pack.snow")
}

/// Those that are kept, as far as the file is whole.
fn kept_at(path: &Path) -> Vec<Vec<u8>> {
    let all = std::fs::read(beside(path)).unwrap_or_default();
    let (mut out, mut at) = (Vec::new(), 0);
    // (A container says how long it is.)
    while let Some(size) = all.get(at..at + 28).map(|head| u32_at(head, 24) as usize)
        && let Some(one) = all.get(at..at + size)
        && all.get(at + size..at + size + 8) == Some(&hash(one).to_le_bytes())
    {
        out.push(one.to_vec());
        at += size + 8;
    }
    out
}

fn keep(path: &Path, games: &[u8]) {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut all = kept_at(path);
    if all.iter().any(|one| one == games) {
        return;
    }
    all.push(games.to_vec());
    let out: Vec<u8> = all.iter().flat_map(|one| [&one[..], &hash(one).to_le_bytes()].concat()).collect();
    if let Err(e) = std::fs::write(beside(path), out) {
        tracing::warn!("snow: the game's shaders are not kept: {e}");
    }
}

/// Those of earlier starts.
pub(super) fn kept() -> Vec<Vec<u8>> {
    PACK.get().and_then(|p| p.as_ref().ok()).map_or_else(Vec::new, |p| kept_at(&p.path))
}

/// A program for the pack: its stage's number, its binding data, its code.
type Made = (u8, Vec<u8>, Vec<u8>);

/// How a layer makes its programs, where one, or one version of it, does it otherwise than another.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Way {
    /// Lanes that take turns in a loop ask their own half of the console's wave alone.
    turns: bool,
    /// A table's constants are read at rows the driver does not know: in the programs that may stand behind a mesh program.
    rows: bool,
    /// All views a program reads through tables of descriptors are in one table (Tequila), not only those that are read least.
    one_table: bool,
}

const WAYS: [Way; 4] = [
    Way { turns: true, rows: true, one_table: false },
    Way { turns: true, rows: false, one_table: false },
    Way { turns: false, rows: false, one_table: false },
    Way { turns: false, rows: false, one_table: true },
];

/// Both forms of a pixel program, as Darner makes them of the game's (`darner-pack`, `set_card` and `form`).
fn convert(container: &[u8], card: Card, way: Way) -> Result<Vec<Made>, String> {
    emit::set_view_heap_limit(LAST_VIEW);
    emit::set_view_title_limit(NULL_VIEW);
    emit::set_no_root_lists();
    emit::set_host_nvidia(card.nvidia);
    emit::set_host_amd(card.amd);
    emit::set_radeon(card.kind);
    emit::set_host_max_wave(card.lanes);
    emit::set_lean(card.nvidia);
    emit::set_host_ray_queries(card.rays);
    let whole = Container::parse(container).map_err(|e| e.to_string())?;
    let part = whole.part(FourCC::DXIL).ok_or("no program in it")?;
    let all = darner_shader::native_programs(part.data).map_err(|e| e.to_string())?;
    let native = all.into_iter().find(|p| matches!(p.stage, HwStage::Ps)).ok_or("no pixel program in it")?;
    let form = |(stage, quad): (u8, bool)| {
        let made = || if quad { emit::translate_quad_masked(container) } else { emit::translate(container) };
        let bound = || emit::with_unknown_rows(way.rows, || emit::with_rooted(true, || emit::with_tables(true, made)));
        let host = if way.turns { emit::with_own_turns(bound) } else { bound() }.map_err(|e| e.to_string())?;
        Ok((stage, binds::written(&host, &native, &[], way.one_table)?, host.dxil))
    };
    FORMS.into_iter().map(form).collect()
}

/// How the layer that made this pack makes its programs: as it made the game's own, `games`, which stands in there. Neither the layer nor its
/// version has to be known for that. If nothing we can do binds the same as what it made, ours would not be drawn, or drawn wrong: then they
/// stay out.
fn way(path: &Path, games: &[u8], card: Card) -> Result<Way, String> {
    let hash = hash(games);
    let its = patiently(|| theirs(path, hash))?;
    let (way, same) = closest(&its, |way| convert(games, card, way)).ok_or("this layer makes its programs otherwise")?;
    tracing::info!("snow: the pack's own {hash:016x} is made as we do it: {way:?}, {}", if same { "to the last byte" } else { "it binds the same" });
    Ok(way)
}

/// Both forms of the game's program `hash` as they stand in the pack.
fn theirs(path: &Path, hash: u64) -> io::Result<Vec<Made>> {
    let mut file = File::open(path)?;
    let list = rows(&mut file)?;
    let mut its = Vec::new();
    for (stage, _) in FORMS {
        let row = list.iter().find(|r| (u64_at(*r, 0), r[8], r[9]) == (hash, stage, 0)).ok_or_else(|| io::Error::other("the game's own is not in the pack"))?;
        let mut binds = vec![0; u32_at(row, 48) as usize];
        let mut code = vec![0; u32_at(row, 12) as usize];
        file.seek(SeekFrom::Start(u64_at(row, 16)))?;
        file.read_exact(&mut binds)?;
        file.read_exact(&mut code)?;
        its.push((stage, binds, code));
    }
    Ok(its)
}

/// The first way that makes the same as `its`, else the first that binds the same, and whether all is the same.
fn closest(its: &[Made], made: impl Fn(Way) -> Result<Vec<Made>, String>) -> Option<(Way, bool)> {
    let all: Vec<(Way, Vec<Made>)> = WAYS.into_iter().filter_map(|way| Some((way, made(way).ok()?))).collect();
    let binds = |m: &[Made]| m.len() == its.len() && m.iter().zip(its).all(|(a, b)| a.0 == b.0 && (a.1 == b.1 || binds::in_order(&a.1) == binds::in_order(&b.1)));
    let same = all.iter().find(|(_, m)| m == its).map(|(way, _)| (*way, true));
    same.or_else(|| all.iter().find(|(_, m)| binds(m)).map(|(way, _)| (*way, false)))
}

/// Where programs of these lengths go: into the room in front of the layer's first one, from its end, or between ours that are there.
fn places(list: &[Row], sizes: &[u64]) -> Option<Vec<u64>> {
    let top = if list.iter().any(|r| u64_at(r, 16) == FIRST) { FIRST } else { list.iter().map(|r| u64_at(r, 16)).min()? };
    // (So much is left for the list to grow.)
    let low = (HEAD + (list.len() + sizes.len()) * ENTRY) as u64 + 4096;
    let end = |r: &Row| u64_at(r, 16) + u64::from(u32_at(r, 12)) + u64::from(u32_at(r, 48));
    let mut taken: Vec<_> = list.iter().map(|r| (u64_at(r, 16), end(r))).filter(|r| r.0 < top).chain([(0, low)]).collect();
    let one = |&size: &u64| {
        taken.sort_unstable();
        let mut to = top;
        // From the end of the room: the first gap that is wide enough.
        let from = taken.iter().rev().find_map(|&(at, end)| {
            let from = to.checked_sub(size).filter(|from| *from >= end);
            to = to.min(at);
            from
        })?;
        taken.push((from, from + size));
        Some(from)
    };
    sizes.iter().map(one).collect()
}

/// Puts the programs into the room behind the list.
fn put(path: &Path, hash: u64, made: &[Made]) -> Result<(), String> {
    patiently(|| {
        let mut file = File::options().read(true).write(true).open(path)?;
        let time = file.metadata()?.modified()?;
        let done = put_into(&mut file, hash, made);
        // As it was, whatever came of it: the layer goes by it whether its pipelines are made for this pack.
        file.set_modified(time).and_then(|()| file.sync_all()).and(done)
    })
}

/// Wherever this is cut off the list is right: first what the programs are, then their rows, and at last how many there are.
fn put_into(file: &mut File, hash: u64, made: &[Made]) -> io::Result<()> {
    let mut list = rows(file)?;
    let made: Vec<&Made> = made.iter().filter(|m| !list.iter().any(|r| (u64_at(r, 0), r[8], r[9]) == (hash, m.0, 0))).collect();
    let sizes: Vec<u64> = made.iter().map(|m| (m.1.len() + m.2.len()) as u64).collect();
    let mut at = places(&list, &sizes);
    if at.is_none() {
        make_room(file, &mut list, hash)?;
        at = places(&list, &sizes);
    }
    let (at, stay) = (at.ok_or_else(|| io::Error::other("there is no room in the pack"))?, list.len());
    for ((stage, bindings, code), at) in made.into_iter().zip(at) {
        file.seek(SeekFrom::Start(at))?;
        file.write_all(bindings)?;
        file.write_all(code)?;
        let mut mark = blake3::Hasher::new();
        mark.update(bindings).update(code);
        let mut row = [0; ENTRY];
        row[..8].copy_from_slice(&hash.to_le_bytes());
        row[8] = *stage;
        row[12..16].copy_from_slice(&(code.len() as u32).to_le_bytes());
        row[16..24].copy_from_slice(&at.to_le_bytes());
        row[24..48].copy_from_slice(&mark.finalize().as_bytes()[..24]);
        row[48..52].copy_from_slice(&(bindings.len() as u32).to_le_bytes());
        list.push(row);
    }
    more(file, &list, stay)
}

/// The list goes on with these rows from the one numbered `from` on.
fn more(file: &mut File, list: &[Row], from: usize) -> io::Result<()> {
    file.seek(SeekFrom::Start((HEAD + from * ENTRY) as u64))?;
    file.write_all(list[from..].as_flattened())?;
    file.sync_all()?;
    ends(file, list.len())
}

fn ends(file: &mut File, count: usize) -> io::Result<()> {
    file.seek(SeekFrom::Start(8))?;
    file.write_all(&(count as u32).to_le_bytes())?;
    file.sync_all()
}

/// Lets go of those of ours this run has not asked for, which are of earlier versions (all but `hash`'s). They are out of the list before anything
/// is written over them, and none that has gone is drawn with ([`ready`]).
fn make_room(file: &mut File, list: &mut Vec<Row>, hash: u64) -> io::Result<()> {
    let mut known = known();
    let old = |r: &Row| u64_at(r, 16) < FIRST && u64_at(r, 0) != hash && !known.asked.contains(&u64_at(r, 0));
    let (Some(stay), true) = (list.iter().position(old), list.iter().any(|r| u64_at(r, 16) == FIRST)) else { return Ok(()) };
    let (go, left): (Vec<Row>, Vec<Row>) = list.iter().copied().partition(old);
    known.gone.extend(go.iter().map(|r| u64_at(r, 0)));
    drop(known);
    *list = left;
    ends(file, stay)?;
    more(file, list, stay)?;
    tracing::info!("snow: {} programs of earlier versions gave their room in the pack", go.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pack with room for `room` programs and these: hash, stage, form, binding data and code.
    fn pack(room: usize, programs: &[(u64, u8, u8, &[u8], &[u8])]) -> Vec<u8> {
        let mut out = vec![0; HEAD + room * ENTRY];
        out[..8].copy_from_slice(TAG);
        out[8..12].copy_from_slice(&(programs.len() as u32).to_le_bytes());
        for (n, (hash, stage, form, bindings, code)) in programs.iter().enumerate() {
            let (row, at) = (HEAD + n * ENTRY, out.len() as u64);
            out[row..row + 8].copy_from_slice(&hash.to_le_bytes());
            (out[row + 8], out[row + 9]) = (*stage, *form);
            out[row + 12..row + 16].copy_from_slice(&(code.len() as u32).to_le_bytes());
            out[row + 16..row + 24].copy_from_slice(&at.to_le_bytes());
            out[row + 48..row + 52].copy_from_slice(&(bindings.len() as u32).to_le_bytes());
            out.extend([*bindings, *code].concat());
        }
        out
    }

    fn folder(name: &str) -> PathBuf {
        let at = std::env::temp_dir().join(format!("dws-pack-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&at);
        std::fs::create_dir_all(&at).unwrap();
        at
    }

    /// What the pack has under a key.
    fn found(file: &[u8], key: (u64, u8)) -> Option<Vec<u8>> {
        let rows = rows(&mut std::io::Cursor::new(file)).unwrap();
        let r = rows.iter().find(|r| (u64_at(*r, 0), r[8]) == key && r[9] == 0)?;
        let at = u64_at(r, 16) as usize;
        Some(file[at..at + (u32_at(r, 12) + u32_at(r, 48)) as usize].to_vec())
    }

    #[test]
    fn ours_go_into_the_room_behind_the_list() {
        let path = folder("put").join("render.pack");
        let before = pack(200, &[(7, 2, 0, b"binds", b"the code"), (7, 0, 0, b"b", b"c"), (9, 3, 0, b"", b"compute"), (7, 2, 2, b"", b"half")]);
        std::fs::write(&path, &before).unwrap();
        let time = std::fs::metadata(&path).unwrap().modified().unwrap();
        put(&path, 5, &[(2, b"ours binds".to_vec(), b"ours".to_vec()), (0, b"quad binds".to_vec(), b"quad".to_vec())]).unwrap();
        put(&path, 6, &[(2, b"x".to_vec(), b"another".to_vec())]).unwrap();
        // A second time it is there already.
        put(&path, 5, &[(2, b"ours binds".to_vec(), b"ours".to_vec())]).unwrap();
        let after = std::fs::read(&path).unwrap();
        assert_eq!((after.len(), std::fs::metadata(&path).unwrap().modified().unwrap()), (before.len(), time));
        assert_eq!(u32_at(&after, 8), 7);
        assert_eq!(found(&after, (5, 2)).unwrap(), b"ours bindsours");
        assert_eq!(found(&after, (5, 0)).unwrap(), b"quad bindsquad");
        assert_eq!(found(&after, (6, 2)).unwrap(), b"xanother");
        // All that was there is as before.
        for key in [(7, 2), (7, 0), (9, 3)] {
            assert_eq!(found(&after, key), found(&before, key));
        }
        assert_eq!(after[HEAD + 200 * ENTRY..], before[HEAD + 200 * ENTRY..]);
    }

    #[test]
    fn ours_are_made_as_the_layer_made_the_games() {
        let of = |binds: &[u8], code: &[u8]| vec![(2, binds.to_vec(), code.to_vec()), (0, binds.to_vec(), code.to_vec())];
        let its = of(b"binds", b"code");
        let made = |all: [Option<Vec<Made>>; 4]| closest(&its, move |way| all[WAYS.iter().position(|w| *w == way).unwrap()].clone().ok_or_else(String::new));
        let (same, binds, no) = (Some(of(b"binds", b"code")), Some(of(b"binds", b"other")), Some(of(b"others", b"code")));
        assert_eq!(made([binds.clone(), same.clone(), None, None]), Some((WAYS[1], true)));
        assert_eq!(made([no.clone(), None, binds.clone(), None]), Some((WAYS[2], false)));
        assert_eq!(made([no.clone(), None, no.clone(), binds]), Some((WAYS[3], false)));
        assert_eq!(made([no.clone(), no, None, None]), None);
        // One whose program is not in there says so.
        let path = folder("way").join("render.pack");
        std::fs::write(&path, pack(200, &[(7, 2, 0, b"binds", b"the code"), (7, 0, 0, b"b", b"c")])).unwrap();
        let card = Card { nvidia: true, amd: false, kind: None, lanes: 32, rays: true };
        assert!(way(&path, b"nothing", card).unwrap_err().contains("not in the pack"));
    }

    #[test]
    fn a_full_pack_is_left_alone() {
        let path = folder("full").join("render.pack");
        let before = pack(2, &[(7, 2, 0, b"binds", b"the code"), (7, 0, 0, b"b", b"c")]);
        std::fs::write(&path, &before).unwrap();
        assert!(put(&path, 5, &[(2, b"b".to_vec(), b"c".to_vec())]).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    /// If another process holds the file as ours are ready they go in as soon as it is free, not in the next start.
    #[test]
    fn a_file_that_is_held_is_waited_for() {
        let path = folder("held").join("render.pack");
        let away = path.with_extension("away");
        std::fs::write(&away, pack(200, &[(7, 2, 0, b"binds", b"the code")])).unwrap();
        let (from, to) = (away.clone(), path.clone());
        let back = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(100));
            std::fs::rename(from, to).unwrap();
        });
        assert_eq!(put(&path, 5, &[(2, b"b".to_vec(), b"ours".to_vec())]), Ok(()));
        back.join().unwrap();
        assert_eq!(found(&std::fs::read(&path).unwrap(), (5, 2)).unwrap(), b"bours");
    }

    /// The renderer takes all of a pack or nothing: every row's program inside the file and behind the list, none twice, none over another.
    /// And each is what was written there.
    fn whole(file: &[u8]) {
        let rows = rows(&mut std::io::Cursor::new(file)).unwrap();
        let mut keys: Vec<_> = rows.iter().map(|r| (u64_at(r, 0), r[8], r[9])).collect();
        let mut at: Vec<_> = rows.iter().map(|r| (u64_at(r, 16), u64_at(r, 16) + u64::from(u32_at(r, 12) + u32_at(r, 48)))).collect();
        (keys.sort_unstable(), at.sort_unstable());
        assert!(keys.windows(2).all(|k| k[0] != k[1]) && at.windows(2).all(|a| a[0].1 <= a[1].0));
        assert!(at[0].0 >= (HEAD + rows.len() * ENTRY) as u64 && at[at.len() - 1].1 <= file.len() as u64);
        for r in rows.iter().filter(|r| r[24..48] != [0; 24]) {
            let from = u64_at(r, 16) as usize;
            assert_eq!(blake3::hash(&file[from..from + (u32_at(r, 12) + u32_at(r, 48)) as usize]).as_bytes()[..24], r[24..48]);
        }
    }

    /// Each version of the mod brings some of them anew, and all of them lie in the room behind the list: when that is full those of earlier
    /// versions make room, and nothing of the layer's is touched.
    #[test]
    fn a_new_version_always_finds_room() {
        let path = folder("versions").join("render.pack");
        let before = pack(1 << 16, &[(7, 2, 0, b"binds", b"the code"), (7, 0, 0, b"b", b"c"), (9, 3, 0, b"", b"compute")]);
        std::fs::write(&path, &before).unwrap();
        let time = std::fs::metadata(&path).unwrap().modified().unwrap();
        for version in 0..20u8 {
            let of = |form: u8| vec![version ^ form; 200_000 + usize::from(version)];
            put(&path, 100 + u64::from(version), &[(2, of(1), of(2)), (0, of(3), of(4))]).unwrap();
            let after = std::fs::read(&path).unwrap();
            whole(&after);
            assert_eq!((after.len(), std::fs::metadata(&path).unwrap().modified().unwrap()), (before.len(), time));
            assert_eq!(found(&after, (100 + u64::from(version), 2)).unwrap(), [of(1), of(2)].concat());
            assert_eq!(found(&after, (100 + u64::from(version), 0)).unwrap(), [of(3), of(4)].concat());
            assert_eq!(after[HEAD..HEAD + 3 * ENTRY], before[HEAD..HEAD + 3 * ENTRY]);
            assert_eq!(after[HEAD + (ENTRY << 16)..], before[HEAD + (ENTRY << 16)..]);
        }
    }

    /// What this run draws with stays where it is, and what goes is not drawn with any more: the layer has read where all of them were.
    #[test]
    fn what_is_drawn_with_keeps_its_room() {
        let path = folder("asked").join("render.pack");
        std::fs::write(&path, pack(1 << 16, &[(7, 2, 0, b"binds", b"the code"), (7, 0, 0, b"b", b"c")])).unwrap();
        known().asked.extend([202, 204]);
        let of = |version: u8| vec![(2, vec![version; 100_000], vec![version ^ 0xFF; 400_000])];
        for version in 1..=7 {
            put(&path, 200 + u64::from(version), &of(version)).unwrap();
        }
        let before = std::fs::read(&path).unwrap();
        // An eighth does not fit: it goes where one lay that went.
        put(&path, 208, &of(8)).unwrap();
        let after = std::fs::read(&path).unwrap();
        whole(&after);
        for key in [(7, 2), (7, 0), (202, 2), (204, 2)] {
            assert_eq!(found(&after, key), found(&before, key));
        }
        let place = |file: &[u8], hash: u64| rows(&mut std::io::Cursor::new(file)).unwrap().iter().find(|r| u64_at(*r, 0) == hash).map(|r| u64_at(r, 16));
        assert_eq!([202, 204].map(|h| place(&after, h)), [202, 204].map(|h| place(&before, h)));
        assert_eq!(found(&after, (208, 2)).unwrap().len(), 500_000);
        let there: Vec<u64> = (201..=208).filter(|h| place(&after, *h).is_some()).collect();
        let gone: Vec<u64> = (201..=208).filter(|h| known().gone.contains(h)).collect();
        assert_eq!((there, gone), (vec![202, 204, 208], vec![201, 203, 205, 206, 207]));
    }

    /// The ground snow's shader comes with the first snow only: ours of a new version is made of what an earlier start had.
    #[test]
    fn the_games_shaders_are_kept() {
        let at = folder("kept");
        let path = at.join("render.pack");
        let one = |of: u8, size: u32| {
            let mut c = vec![of; size as usize];
            c[24..28].copy_from_slice(&size.to_le_bytes());
            c
        };
        assert_eq!(kept_at(&path), Vec::<Vec<u8>>::new());
        for games in [one(1, 40), one(2, 6056), one(1, 40)] {
            keep(&path, &games);
        }
        assert_eq!(kept_at(&path), [one(1, 40), one(2, 6056)]);
        // Truncated or damaged: what is whole before that is kept, and the rest is written again.
        let mut file = std::fs::read(beside(&path)).unwrap();
        for harm in [file.len() - 1, 48 + 20] {
            file[harm] ^= 1;
            std::fs::write(beside(&path), &file).unwrap();
            assert_eq!(kept_at(&path), [one(1, 40)]);
        }
        keep(&path, &one(2, 6056));
        assert_eq!(kept_at(&path), [one(1, 40), one(2, 6056)]);
        std::fs::write(beside(&path), &file[..100]).unwrap();
        assert_eq!(kept_at(&path), [one(1, 40)]);
    }

    /// Pixels that are thrown away go on with their neighbours on some cards, and in the programs of a pack they read, too: with whatever the
    /// register of the place in the buffer had before. So that is one the game's program never has, and not the one a number of the plant came
    /// in: those bits as a place are up to 2 GB behind the buffer.
    #[test]
    fn no_plant_far_off_reads_far_outside_its_buffer() {
        use crate::snow::patch::{FAR_FIELDS, FAR_FIELDS_BURN};
        for (p, games) in [(&FAR_FIELDS, 50), (&FAR_FIELDS_BURN, 51)] {
            let words: Vec<u32> = p.tail.as_chunks::<4>().0.iter().map(|w| u32::from_le_bytes(*w)).collect();
            // v_interp_mov_f32, and buffer_load_dword with an index.
            let came: Vec<u32> = words.iter().filter(|w| *w >> 26 == 0x32 && *w >> 16 & 3 == 2).map(|w| w >> 18 & 0xFF).collect();
            let places: Vec<u32> = words.windows(2).filter(|w| w[0] >> 18 == 0xE030_2000 >> 18 && w[0] & 1 << 13 != 0).map(|w| w[1] & 0xFF).collect();
            assert_eq!((came.len(), places.len()), (1, 2));
            assert!(places.iter().all(|v| !came.contains(v) && (games..p.vgprs).contains(v)), "{came:?} {places:?}");
        }
    }

    #[test]
    fn the_pack_is_known_by_its_note() {
        let at = folder("note");
        let bytes = pack(200, &[(7, 2, 0, b"binds", b"the code"), (7, 0, 0, b"b", b"c"), (8, 2, 2, b"", b"half")]);
        std::fs::write(at.join("render.pack"), &bytes).unwrap();
        let with = |note: String| {
            std::fs::write(at.join("render.pack.from"), note).unwrap();
            open(&[at.join("native"), at.clone()])
        };
        let pack = with(format!("0123abcd nvidia-32 3 {}\n", bytes.len())).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((pack.card, pack.has), (Card { nvidia: true, amd: false, kind: None, lanes: 32, rays: true }, HashSet::from([(7, 2), (7, 0)])));
        // Whatever version it is from, and for each card any of them knows.
        assert!(with(format!("0123abcd nvidia-32 4 {}", bytes.len())).is_ok());
        // Tequila's says more: other marks of the card, who made the pack, and from what.
        let its = |card: &str| format!("0123abcd {card} 1 {} cfe9f05a2d8b0262\nall 67a1cbee\n002e93a6cc2aa355 1cc2a4e7f6d2566b\n", bytes.len());
        let card = |word: &str| with(its(word)).unwrap_or_else(|e| panic!("{e}")).card;
        assert_eq!(card("nvidia-32+half"), Card { nvidia: true, amd: false, kind: None, lanes: 32, rays: true });
        assert_eq!(card("nvidia-32+half+without-rays"), Card { nvidia: true, amd: false, kind: None, lanes: 32, rays: false });
        assert_eq!(card("amd-64+half+rdna2"), Card { nvidia: false, amd: true, kind: Some(emit::Radeon::Rdna2), lanes: 64, rays: true });
        assert_eq!(card("amd-64+half+rx9000"), Card { nvidia: false, amd: true, kind: Some(emit::Radeon::Later), lanes: 64, rays: true });
        for (word, kind, rays) in [("amd-64", None, true), ("amd-64-later", Some(emit::Radeon::Later), true), ("amd-64-rdna2-without-rays", Some(emit::Radeon::Rdna2), false)] {
            let card = with(format!("0123abcd {word} 3 {}", bytes.len())).unwrap_or_else(|e| panic!("{e}")).card;
            assert_eq!(card, Card { nvidia: false, amd: true, kind, lanes: 64, rays });
        }
        for note in ["0123abcd nvidia-32 3 5".to_owned(), format!("0123abcd voodoo-1 3 {}", bytes.len()), String::new()] {
            assert!(with(note).is_err());
        }
    }
}
