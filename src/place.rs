//! Where the player put the mod, and who loads it there: ViceHook, VISE, or the game's layer itself. And how its files are written.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use crate::vh::Wrong;

const VICEHOOK: &str = "https://github.com/0x000NULL/vicehook";

/// The last two parts of a path. Logs get shown around, and the rest of it can tell who the player is.
pub(crate) fn short(path: &Path) -> String {
    let part = |p: Option<&Path>| p.and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    format!("{}\\{}", part(path.parent()), part(Some(path)))
}

/// The settings and the season for the first time the mod runs from the folder `to`: copied from the first of
/// `places` with settings, and nothing there is touched. Which one that was.
pub(crate) fn bring(to: &Path, mut places: impl Iterator<Item = PathBuf>, name: &str) -> Option<PathBuf> {
    let file = |dir: &Path, kind: &str| dir.join(format!("{name}.{kind}"));
    // Every start leaves a log: with one, the settings are gone because somebody wanted that.
    if file(to, "ini").exists() || file(to, "log").exists() {
        return None;
    }
    let from = places.find(|p| file(p, "ini").exists())?;
    for kind in ["ini", "season"] {
        if let Ok(kept) = std::fs::read(file(&from, kind)) {
            let _ = std::fs::File::create_new(file(to, kind)).and_then(|mut f| f.write_all(&kept));
        }
    }
    Some(from)
}

/// The text of one of the small files that are kept from one start to the next: no more than the first 64 KB, whatever became of the file, and what is no text in it is
/// taken for another letter. None if there is no such file.
pub(crate) fn kept(file: &Path) -> Option<String> {
    const MOST: u64 = 64 * 1024;
    let mut all = Vec::new();
    std::fs::File::open(file).ok()?.take(MOST).read_to_end(&mut all).ok()?;
    Some(String::from_utf8_lossy(&all).into_owned())
}

/// Writes `file` anew, with the text that `make` gives for it, on a thread of its own: a slow disk must not hold up the game. It is written beside and moved
/// over, so a crash never leaves half a file. Of more than one at a time for the same file, counted by `last`, only the last is written. `what`: for the
/// log if that fails.
pub(crate) fn keep(file: &Path, last: &'static AtomicU32, what: &'static str, make: impl FnOnce(&Path) -> String + Send + 'static) {
    static ONE: Mutex<()> = Mutex::new(());
    let (file, n) = (file.to_path_buf(), last.fetch_add(1, Ordering::AcqRel) + 1);
    let write = move || {
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        if last.load(Ordering::Acquire) != n {
            return;
        }
        let mut beside = file.clone().into_os_string();
        beside.push(".tmp");
        if let Err(e) = std::fs::write(&beside, make(&file)).and_then(|()| put_in_place(Path::new(&beside), &file)) {
            tracing::warn!("{what} is not kept: {e}");
        }
    };
    if let Err(e) = std::thread::Builder::new().name("dws-files".into()).spawn(write) {
        tracing::warn!("{what} is not kept: {e}");
    }
}

/// Puts one file in the place of another. A program that has just looked at one of them, as a scanner does, may still hold it: then again, for up to a second.
fn put_in_place(new: &Path, old: &Path) -> std::io::Result<()> {
    for _ in 0..20 {
        if std::fs::rename(new, old).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    std::fs::rename(new, old)
}

/// The log of a mod that has not started after a minute, for the player. `hooks`: every ViceHook.dll in the game.
/// `vise`: `None` without VISE, else whether the `mods` folder has a ViceHook.dll that nobody loaded.
pub(crate) fn note(hooks: &[(String, Wrong)], vise: Option<bool>) -> String {
    let (name, own) = (crate::NAME, env!("CARGO_PKG_VERSION"));
    let why = match (hooks, vise) {
        ([], None) => format!(
            "There is no ViceHook in the game, and this mod needs one. VISE brings its own.\n\
             Without VISE, put ViceHook.dll beside {name}.asi and start the game again: {VICEHOOK}"
        ),
        ([], Some(false)) => "VISE is there, but its own ViceHook.dll is not.\nInstall VISE again, with all its files.".to_owned(),
        ([], Some(true)) => "VISE leaves its own ViceHook out when the `mods` folder has a ViceHook.dll, and nothing has loaded that one.\n\
             Move ViceHook.dll out of `mods` and start the game again."
            .to_owned(),
        ([(hook, Wrong::Lacks)], _) => {
            format!("{hook} is too old for this mod, or another program's file.\nGet the newest ViceHook: {VICEHOOK}")
        }
        ([(hook, Wrong::Off)], _) => {
            format!("{hook} is there, but it has not found the game, or has switched itself off.\nThe log beside it says why.")
        }
        ([(hook, Wrong::Silent)], _) => format!(
            "{hook} is there, but it has not started this mod yet. While the game is loading that is as it should be.\n\
             Otherwise the log beside it says why."
        ),
        (more, _) => {
            let more = more.iter().map(|(hook, _)| hook.as_str()).collect::<Vec<_>>().join(", ");
            format!("There is more than one ViceHook in the game, and only one can run: {more}.\nKeep one and start the game again.")
        }
    };
    format!(
        "{name} {own} had not started a minute after it was loaded.\n\n{why}\n\n\
         If it starts later, its log is beside ViceHook.dll.\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Of a file that is far too large only its beginning is read, and what is no text in it takes nothing of the rest away.
    #[test]
    fn no_more_than_the_beginning_of_a_file_is_read() {
        let file = std::env::temp_dir().join(format!("dws-large-{}", std::process::id()));
        std::fs::write(&file, b"1 2\n\xFF\xFE\n3 4\n").unwrap();
        assert_eq!(kept(&file).unwrap(), "1 2\n\u{FFFD}\u{FFFD}\n3 4\n");
        // (Where the disk has no room for that it is no larger.)
        let _ = std::fs::File::options().write(true).open(&file).unwrap().set_len(1 << 40);
        let text = kept(&file).unwrap();
        assert!(text.starts_with("1 2\n") && text.len() < 70_000, "{}", text.len());
        std::fs::remove_file(&file).unwrap();
        assert_eq!(kept(&file), None);
    }

    #[test]
    fn a_log_names_no_more_than_the_last_folder() {
        assert_eq!(short(Path::new("/home/somebody/game/mods/ViceHook.dll")), "mods\\ViceHook.dll");
    }

    /// Whoever writes does not wait for the disk. What was given last is in the file in the end, and nothing is left beside it.
    #[test]
    fn of_many_texts_the_last_is_kept() {
        static LAST: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("dws-keep-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.ini");
        std::fs::write(&file, "kept 1").unwrap();
        let ((go, wait), (begins, begun)) = (std::sync::mpsc::channel::<()>(), std::sync::mpsc::channel::<()>());
        keep(&file, &LAST, "a test", move |file| {
            begins.send(()).unwrap();
            wait.recv().unwrap();
            std::fs::read_to_string(file).unwrap() + ", 0"
        });
        begun.recv().unwrap();
        for i in 1..=20 {
            keep(&file, &LAST, "a test", move |file| format!("{}, {i}", std::fs::read_to_string(file).unwrap()));
        }
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "kept 1");
        go.send(()).unwrap();
        let is = || std::fs::read_to_string(&file).unwrap();
        let began = std::time::Instant::now();
        while !is().ends_with(", 20") && began.elapsed().as_secs() < 20 {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(is(), "kept 1, 0, 20");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn settings_come_along_the_first_time_only() {
        let all = std::env::temp_dir().join(format!("dws-place-{}", std::process::id()));
        let [root, mods, plugins] = ["game", "game/mods", "game/plugins"].map(|d| all.join(d));
        for dir in [&mods, &plugins] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let put = |dir: &Path, file: &str, text: &str| std::fs::write(dir.join(file), text).unwrap();
        let get = |dir: &Path, file: &str| std::fs::read_to_string(dir.join(file)).unwrap_or_default();
        let bring = || bring(&root, [plugins.clone(), mods.clone(), root.clone()].into_iter(), "Mod");

        // Nothing anywhere.
        assert_eq!(bring(), None);
        // From where they are, which keeps them.
        put(&mods, "Mod.ini", "mine");
        put(&mods, "Mod.season", "winter");
        put(&mods, "Mod.log", "old");
        assert_eq!(bring(), Some(mods.clone()));
        assert_eq!(["Mod.ini", "Mod.season", "Mod.log"].map(|f| get(&root, f)), ["mine", "winter", ""]);
        assert_eq!(["Mod.ini", "Mod.season", "Mod.log"].map(|f| get(&mods, f)), ["mine", "winter", "old"]);
        // Not over settings that are there.
        put(&root, "Mod.ini", "newer");
        assert_eq!(bring(), None);
        assert_eq!(get(&root, "Mod.ini"), "newer");
        // Not when somebody deleted them to start afresh.
        put(&root, "Mod.log", "new");
        std::fs::remove_file(root.join("Mod.ini")).unwrap();
        assert_eq!(bring(), None);
        assert!(!root.join("Mod.ini").exists());
        // The first place that has some, and never over a season.
        std::fs::remove_file(root.join("Mod.log")).unwrap();
        put(&root, "Mod.season", "summer");
        put(&plugins, "Mod.ini", "nearest");
        assert_eq!(bring(), Some(plugins.clone()));
        assert_eq!(["Mod.ini", "Mod.season"].map(|f| get(&root, f)), ["nearest", "summer"]);
        std::fs::remove_dir_all(all).unwrap();
    }

    #[test]
    fn the_log_says_what_to_do() {
        let hook = |wrong| ("mods\\ViceHook.dll".to_owned(), wrong);
        let two = [hook(Wrong::Off), ("game\\ViceHook.dll".to_owned(), Wrong::Silent)];
        for (hooks, vise, says) in [
            (&[][..], None, "put ViceHook.dll beside DynamicWeatherSeasons.asi"),
            (&[], Some(false), "Install VISE again"),
            (&[], Some(true), "Move ViceHook.dll out of `mods`"),
            (&[hook(Wrong::Lacks)], None, "mods\\ViceHook.dll is too old"),
            (&[hook(Wrong::Off)], Some(true), "switched itself off.\nThe log beside it"),
            (&[hook(Wrong::Silent)], None, "While the game is loading"),
            (&two, None, "only one can run: mods\\ViceHook.dll, game\\ViceHook.dll.\nKeep one"),
        ] {
            let note = note(hooks, vise);
            assert!(note.contains(says), "{note}");
            assert!(note.starts_with("DynamicWeatherSeasons ") && note.ends_with("beside ViceHook.dll.\n"), "{note}");
        }
    }
}
