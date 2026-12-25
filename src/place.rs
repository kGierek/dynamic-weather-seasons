//! Where the player put the mod, and who loads it there: ViceHook, VISE, or the game's layer itself.

use std::io::Write;
use std::path::{Path, PathBuf};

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

    #[test]
    fn a_log_names_no_more_than_the_last_folder() {
        assert_eq!(short(Path::new("/home/somebody/game/mods/ViceHook.dll")), "mods\\ViceHook.dll");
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
