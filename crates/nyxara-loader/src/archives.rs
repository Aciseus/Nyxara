//! The changed archives in the folder `rpf`. They have the same places there as in the game's folder.

use nyxara_mods::journal::note;
use std::collections::BTreeMap;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// A changed file that the game gets instead of its own.
#[derive(Debug, PartialEq)]
pub struct Changed {
    pub path: PathBuf,
    /// The same as Windows wants it, with a 0 at the end.
    pub wide: Vec<u16>,
}

static CHANGED: OnceLock<BTreeMap<String, Changed>> = OnceLock::new();
/// The place of the game's folder on its drive.
static GAME: OnceLock<String> = OnceLock::new();

/// Lists what is in the folder now. What is added later only counts from the next start of the game.
pub fn list(folder: &Path) {
    let mut changed = BTreeMap::new();
    collect(folder, "", &mut changed);
    note!("{} changed files in {}", changed.len(), folder.display());
    changed.keys().for_each(|place| note!("  {place}"));
    let _ = CHANGED.set(changed);
}

fn collect(folder: &Path, place: &str, changed: &mut BTreeMap<String, Changed>) {
    // deeper than any archive of the game, for a folder that links to one it is in
    const DEEPEST: usize = 32;
    for item in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let (path, place) = (item.path(), format!("{place}\\{}", item.file_name().to_string_lossy()));
        if !path.is_dir() {
            let wide = path.as_os_str().encode_wide().chain([0]).collect();
            changed.insert(place_of(&place), Changed { path, wide });
        } else if place.matches('\\').count() < DEEPEST {
            collect(&path, &place, changed);
        }
    }
}

pub fn any() -> bool {
    CHANGED.get().is_some_and(|changed| !changed.is_empty())
}

pub fn set_game(folder: &Path) {
    let _ = GAME.set(place_of(&folder.to_string_lossy()));
}

/// The changed file for a path that the game opens. Some programs give the game its folder as a drive of its own
/// (`G:\common.rpf`, `G:\.\data\x.ttpf`), others by its real path, and it may name a file without either.
pub fn instead_of(path: &str) -> Option<&'static Changed> {
    find(CHANGED.get()?, GAME.get().map_or("", String::as_str), path)
}

fn find<'a>(changed: &'a BTreeMap<String, Changed>, game: &str, path: &str) -> Option<&'a Changed> {
    let place = place_of(path);
    let inside = place.strip_prefix(game).and_then(|rest| rest.strip_prefix('\\'));
    changed.get(inside.unwrap_or(&place))
}

/// A path as it is compared: without its drive, in small letters, with one backslash between the parts.
fn place_of(path: &str) -> String {
    let path = path.strip_prefix(r"\\?\").or_else(|| path.strip_prefix(r"\??\")).unwrap_or(path);
    let path = path.split_once(':').map_or(path, |(_, rest)| rest).to_lowercase();
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split(['\\', '/']) {
        match part {
            "" | "." => {}
            ".." => drop(parts.pop()),
            _ => parts.push(part),
        }
    }
    parts.join("\\")
}

#[cfg(test)]
mod tests {
    use nyxara_mods::archives::*;

    #[test]
    fn places() {
        for path in [r"G:\Data\ttdb\X.ttpf", r"G:\.\data\ttdb\x.ttpf", r"\\?\C:\data\ttdb\x.ttpf", r"\??\c:\data/ttdb//x.ttpf", r".\data\a\..\ttdb\x.ttpf", r"g:data\ttdb\x.ttpf"] {
            assert_eq!(place_of(path), r"data\ttdb\x.ttpf", "{path}");
        }
        assert_eq!(place_of(r"C:\..\..\Ä.RPF"), "ä.rpf");
        assert_eq!(place_of("G:"), "");
    }

    #[test]
    fn finds_by_the_whole_place() {
        let folder = std::env::temp_dir().join(format!("nyxara-loader-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("data")).unwrap();
        for file in ["Common.rpf", "data/x.ttpf"] {
            std::fs::write(folder.join(file), "").unwrap();
        }
        let mut changed = BTreeMap::new();
        collect(&folder, "", &mut changed);
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(changed.keys().collect::<Vec<_>>(), ["common.rpf", r"data\x.ttpf"]);

        let game = place_of(r"C:\Games\GTA VI");
        let place = |path: &str| find(&changed, &game, path).map(|changed| changed.path.strip_prefix(&folder).unwrap().to_str().unwrap());
        for path in [r"G:\common.rpf", "COMMON.RPF", r"C:\games\gta vi\common.rpf", r"\\?\D:\Games\GTA VI\.\common.rpf"] {
            assert_eq!(place(path), Some("Common.rpf"), "{path}");
        }
        assert_eq!(place(r"G:\data/x.ttpf"), Some(r"data\x.ttpf"));
        for path in [r"G:\pack\data\x.ttpf", r"G:\x.ttpf", r"C:\Games\GTA VIcommon.rpf", r"C:\Games\GTA VI", r"C:\Games\common.rpf", ""] {
            assert_eq!(place(path), None, "{path}");
        }
        assert_eq!(find(&changed, "", r"C:\common.rpf").map(|changed| changed.wide.last()), Some(Some(&0)));
    }
}
