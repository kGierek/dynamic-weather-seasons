//! Our shaders for Darner's native build.
//!
//! It draws with finished PC programs alone, those in its `render.pack`, which it made on the player's PC from the game's own
//! shaders. A pipeline with any other program is taken without a word (hr 0) and never drawn: with ours there was no snow at all,
//! and no grass or fields far off. So ours are put into the pack too, made here from what [`super::builder`] rebuilt out of the
//! game's, by Darner's own converter (its crate `darner-shader`, GPL-3.0-or-later; `binds` is from its `darner-pack`). Nothing of
//! the game is shipped.
//!
//! The pack is read once, as the game starts: what is put in counts from the next start on. Until then the game's own shader stays.
//! The list at its front has room for 65,536 programs and holds some 38,000. Ours go into what is left there, so the file stays as
//! long as it was and keeps its time: Darner takes it for the one it made, and makes nothing anew.

use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

use darner_shader::emit;
use darner_shader::{Container, FourCC, HwStage};

#[path = "binds.rs"]
mod binds;

const TAG: &[u8; 8] = b"HUSTLER2";
const HEAD: usize = 16;
const ENTRY: usize = 56;
/// The version of Darner's step that makes the pack, in the note beside it: another one may want other programs.
const STEP: &str = "3";
/// Its numbers of a pixel program's two forms: with the quad mask, and as it is.
const FORMS: [(u8, bool); 2] = [(2, false), (0, true)];
/// Where its view heap ends, and its view of nothing (`darner-pack`).
const LAST_VIEW: u32 = 999_999;
const NULL_VIEW: u32 = 606_782;
/// The converter goes deep.
const STACK: usize = 64 << 20;

/// The kind of card the pack is for: the converter makes other programs for each.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Card {
    nvidia: bool,
    amd: bool,
    lanes: u32,
}

impl Card {
    /// From the note: the game's hash, the card (`nvidia-32`), the step's version, the pack's length.
    fn of(note: &str, bytes: u64) -> Result<Card, &'static str> {
        let words: Vec<&str> = note.split_whitespace().collect();
        let [_, card, step, len] = words[..] else { return Err("its note is another one") };
        if step != STEP {
            return Err("it is of another version");
        }
        if len.parse() != Ok(bytes) {
            return Err("its note is for another one");
        }
        let (maker, lanes) = card.split_once('-').ok_or("its card is not known")?;
        let lanes = lanes.parse().map_err(|_| "its card is not known")?;
        matches!(maker, "nvidia" | "amd" | "other").then_some(Card { nvidia: maker == "nvidia", amd: maker == "amd", lanes }).ok_or("its card is not known")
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
/// Something was put in, and the player does not know it yet.
static NEW: AtomicBool = AtomicBool::new(false);

/// What Darner calls a program: the first bytes of the BLAKE3 of the whole container.
pub(super) fn hash(container: &[u8]) -> u64 {
    u64::from_be_bytes(*blake3::hash(container).as_bytes().first_chunk().expect("thirty-two are more"))
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().expect("four bytes"))
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().expect("eight bytes"))
}

/// The list at the front of the file: its rows.
fn rows(file: &mut (impl Read + Seek)) -> Result<Vec<[u8; ENTRY]>, String> {
    let said = |e: std::io::Error| e.to_string();
    let mut head = [0; HEAD];
    file.seek(SeekFrom::Start(0)).and_then(|_| file.read_exact(&mut head)).map_err(said)?;
    let count = u32_at(&head, 8) as usize;
    if &head[..8] != TAG || !(1..1 << 16).contains(&count) {
        return Err("it is no pack as we know it".to_owned());
    }
    let mut list = vec![0; count * ENTRY];
    file.read_exact(&mut list).map_err(said)?;
    Ok(list.as_chunks::<ENTRY>().0.to_vec())
}

fn open(folders: &[PathBuf]) -> Result<Pack, String> {
    let named = std::env::var_os("DARNER_PC_RENDER_PACK").map(PathBuf::from);
    let all = named.into_iter().chain(folders.iter().map(|f| f.join("render.pack")));
    let path = all.into_iter().find(|p| p.is_file()).ok_or("there is no render.pack")?;
    let mut file = File::open(&path).map_err(|e| e.to_string())?;
    let bytes = file.metadata().map_err(|e| e.to_string())?.len();
    let note = std::fs::read_to_string(path.with_file_name("render.pack.from")).map_err(|_| "it has no note")?;
    let card = Card::of(&note, bytes)?;
    let has = rows(&mut file)?.iter().filter(|r| r[9] == 0).map(|r| (u64_at(r, 0), r[8])).collect();
    Ok(Pack { path, card, has })
}

/// Reads what the pack has, once, before the game makes its first pipeline. (While mods load, Darner has them see its program one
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
pub(super) fn ready(name: &'static str, container: &'static [u8]) -> bool {
    let Some(Ok(pack)) = PACK.get() else { return false };
    let hash = hash(container);
    if FORMS.iter().all(|f| pack.has.contains(&(hash, f.0))) {
        return true;
    }
    let work = move || {
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let done = std::panic::catch_unwind(|| convert(hash, container, pack.card).and_then(|made| put(&pack.path, hash, &made)));
        match done.unwrap_or_else(|_| Err("the converter gave up".to_owned())) {
            Ok(()) => {
                tracing::info!("snow: {name} shader {hash:016x} made for Darner: it is used from the next start on");
                NEW.store(true, Ordering::Release);
            }
            Err(e) => tracing::warn!("snow: {name} shader {hash:016x} not made for Darner: {e}"),
        }
    };
    let _ = std::thread::Builder::new().name("dws-pack".into()).stack_size(STACK).spawn(work);
    false
}

/// Whether to tell the player that a new start brings more. Once for all that came meanwhile.
pub(crate) fn news() -> bool {
    NEW.load(Ordering::Acquire) && ONE.try_lock().is_ok() && NEW.swap(false, Ordering::AcqRel)
}

/// A program for the pack: its stage's number, its binding data, its code.
type Made = (u8, Vec<u8>, Vec<u8>);

/// Both forms of a pixel program, as Darner makes them of the game's (`darner-pack`, `set_card` and `form`).
fn convert(_hash: u64, container: &[u8], card: Card) -> Result<Vec<Made>, String> {
    emit::set_view_heap_limit(LAST_VIEW);
    emit::set_view_title_limit(NULL_VIEW);
    emit::set_no_root_lists();
    emit::set_host_nvidia(card.nvidia);
    emit::set_host_amd(card.amd);
    emit::set_host_max_wave(card.lanes);
    emit::set_lean(card.nvidia);
    emit::set_host_ray_queries(true);
    let whole = Container::parse(container).map_err(|e| e.to_string())?;
    let part = whole.part(FourCC::DXIL).ok_or("no program in it")?;
    let all = darner_shader::native_programs(part.data).map_err(|e| e.to_string())?;
    let native = all.into_iter().find(|p| matches!(p.stage, HwStage::Ps)).ok_or("no pixel program in it")?;
    let form = |(stage, quad): (u8, bool)| {
        let made = || if quad { emit::translate_quad_masked(container) } else { emit::translate(container) };
        let host = emit::with_rooted(true, || emit::with_tables(true, made)).map_err(|e| e.to_string())?;
        Ok((stage, binds::written(&host, &native, &[])?, host.dxil))
    };
    FORMS.into_iter().map(form).collect()
}

/// Puts the programs into the room behind the list: first what they are, from its end, then their rows, and at last how many there are.
fn put(path: &Path, hash: u64, made: &[Made]) -> Result<(), String> {
    let said = |e: std::io::Error| e.to_string();
    let mut file = File::options().read(true).write(true).open(path).map_err(said)?;
    let time = file.metadata().and_then(|m| m.modified()).map_err(said)?;
    let list = rows(&mut file)?;
    let made: Vec<&Made> = made.iter().filter(|m| !list.iter().any(|r| (u64_at(r, 0), r[8], r[9]) == (hash, m.0, 0))).collect();
    // Where the first program lies: what is before it is free up to the list.
    let mut at = list.iter().map(|r| u64_at(r, 16)).min().ok_or("it is empty")?;
    let end = (HEAD + (list.len() + made.len()) * ENTRY) as u64;
    let size: u64 = made.iter().map(|m| (m.1.len() + m.2.len()) as u64).sum();
    // (So much is left for the list to grow.)
    if at.checked_sub(size).is_none_or(|from| from < end + 4096) {
        return Err("there is no room in the pack".to_owned());
    }
    let mut new = Vec::new();
    for (stage, bindings, code) in made.iter().copied() {
        at -= (bindings.len() + code.len()) as u64;
        file.seek(SeekFrom::Start(at)).and_then(|_| file.write_all(bindings)).and_then(|()| file.write_all(code)).map_err(said)?;
        let mut mark = blake3::Hasher::new();
        mark.update(bindings).update(code);
        let mut row = [0; ENTRY];
        row[..8].copy_from_slice(&hash.to_le_bytes());
        row[8] = *stage;
        row[12..16].copy_from_slice(&(code.len() as u32).to_le_bytes());
        row[16..24].copy_from_slice(&at.to_le_bytes());
        row[24..48].copy_from_slice(&mark.finalize().as_bytes()[..24]);
        row[48..52].copy_from_slice(&(bindings.len() as u32).to_le_bytes());
        new.extend(row);
    }
    let behind = (HEAD + list.len() * ENTRY) as u64;
    file.seek(SeekFrom::Start(behind)).and_then(|_| file.write_all(&new)).and_then(|()| file.sync_all()).map_err(said)?;
    let count = (list.len() + made.len()) as u32;
    file.seek(SeekFrom::Start(8)).and_then(|_| file.write_all(&count.to_le_bytes())).map_err(said)?;
    // As it was: Darner goes by it whether its pipelines are made for this pack.
    file.set_modified(time).and_then(|()| file.sync_all()).map_err(said)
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
    fn a_full_pack_is_left_alone() {
        let path = folder("full").join("render.pack");
        let before = pack(2, &[(7, 2, 0, b"binds", b"the code"), (7, 0, 0, b"b", b"c")]);
        std::fs::write(&path, &before).unwrap();
        assert!(put(&path, 5, &[(2, b"b".to_vec(), b"c".to_vec())]).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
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
        assert_eq!((pack.card, pack.has), (Card { nvidia: true, amd: false, lanes: 32 }, HashSet::from([(7, 2), (7, 0)])));
        for note in [format!("0123abcd nvidia-32 4 {}", bytes.len()), "0123abcd nvidia-32 3 5".to_owned(), format!("0123abcd voodoo-1 3 {}", bytes.len()), String::new()] {
            assert!(with(note).is_err());
        }
    }
}
