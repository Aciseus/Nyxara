//! Looks for the folders that Nyxara needs: the game, a launcher, its mods folder, and VISE.

use nyxara_manager::config::{own_folder, GAME_EXE};
use nyxara_manager::places::VISE_CORE;
use nyxara_manager::util::{self, env_path, norm};
use nyxara_manager::{disk, runners, windows};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const DEEP: usize = 12;
const SKIP: [&str; 4] = ["node_modules", "windows", "$recycle.bin", "system volume information"];
pub const HOOK: &str = "vicehook.dll";
/// The game's program is far larger; an empty or cut-off file is not it.
const GAME_LEAST: u64 = 1 << 20;
/// What a folder called mods holds when it belongs to this game. Many other games have such a folder too.
const MODS_NEED: [&str; 4] = [".asi", ".luau", ".rpf", ".ttpf"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub game: Vec<PathBuf>,
    pub mods: Vec<PathBuf>,
    pub launcher: Vec<PathBuf>,
    pub vise: Vec<PathBuf>,
}

pub fn is_backup(folder: &Path) -> bool {
    pattern!(r"(?i)backup|\.bak|\$recycle").is_match(&folder.to_string_lossy())
}

/// What is below a folder, and how many files there are. The nearest folders come first, so a search that runs out of time has the
/// likely ones.
pub fn walk(top: &Path, deep: usize, time: Duration, skip: &[&str], stopped: &dyn Fn() -> bool) -> (Found, usize) {
    let (mut found, mut files, end) = (Found::default(), 0, Instant::now() + time);
    let mut queue = VecDeque::from([(top.to_path_buf(), 0)]);
    while let Some((folder, level)) = queue.pop_front().filter(|_| Instant::now() < end && !stopped()) {
        let mut names: HashMap<String, String> = HashMap::new();
        for one in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let (name, kind) = (one.file_name().to_string_lossy().into_owned(), one.file_type());
            if kind.as_ref().is_ok_and(|kind| kind.is_dir()) {
                if level < deep && !skip.contains(&name.to_lowercase().as_str()) { queue.push_back((one.path(), level + 1)); }
            } else if kind.is_ok_and(|kind| !kind.is_symlink()) || one.path().is_file() {
                names.insert(name.to_lowercase(), name);
            }
        }
        files += names.len();
        if names.get(GAME_EXE).is_some_and(|name| name == GAME_EXE) {
            found.game.push(folder.clone());
        }
        if let Some(program) = runners::PROGRAMS.iter().find_map(|(name, _)| names.get(*name)) {
            found.launcher.push(folder.clone());
            found.mods.push(runners::folder_for(&folder.join(program)));
        }
        if names.contains_key(VISE_CORE) {
            found.vise.push(folder.clone());
        }
        let called_mods = disk::name(&folder).eq_ignore_ascii_case("mods");
        if names.contains_key(HOOK) || called_mods && (beside(&folder) || names.keys().any(|name| MODS_NEED.iter().any(|ending| name.ends_with(ending)))) {
            found.mods.push(folder);
        }
    }
    (found, files)
}

fn has_runner(folder: &Path) -> bool {
    runners::program_in(folder).is_some()
}

/// Whether a launcher is in the folder around this one, or in its bin folder.
pub fn beside(folder: &Path) -> bool {
    folder.parent().is_some_and(|above| has_runner(above) || has_runner(&above.join("bin")))
}

/// How sure it is that the game itself is in here: 2 with its archives, 1 with its program alone, 0 with a file that only has the name.
pub fn complete(folder: &Path) -> u8 {
    if disk::size(folder.join(GAME_EXE)).is_ok_and(|size| size >= GAME_LEAST) {
        let packed = |path: &PathBuf| disk::ending(path) == ".rpf";
        let inside = disk::list(folder).unwrap_or_default();
        1 + u8::from(inside.iter().any(|path| packed(path) || path.is_dir() && disk::list(path).unwrap_or_default().iter().any(packed)))
    } else {
        0
    }
}

/// When the program of a launcher was last changed: of two copies the newer one is in use.
fn used(folder: &Path) -> i64 {
    runners::PROGRAMS.iter().filter_map(|(name, _)| disk::about(folder.join(name)).ok()).filter(|about| about.is_file()).map(|about| disk::changed(&about)).max().unwrap_or(0)
}

fn sorted<K: Ord>(folders: Vec<PathBuf>, order: impl Fn(&Path) -> K) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut unique: Vec<PathBuf> = folders.into_iter().filter(|folder| seen.insert(norm(folder))).collect();
    // copies that somebody made to be safe come last
    unique.sort_by_cached_key(|folder| (is_backup(folder), order(folder), folder.to_string_lossy().to_lowercase()));
    unique
}

impl Found {
    fn add(&mut self, other: Found) {
        self.game.extend(other.game);
        self.mods.extend(other.mods);
        self.launcher.extend(other.launcher);
        self.vise.extend(other.vise);
    }

    /// The likely ones first: what a launcher here really reads, ViceHook's own folder, then those nearest to the top.
    pub fn ranked(self) -> Self {
        let depth = |folder: &Path| folder.components().count();
        let read: HashSet<String> = self.launcher.iter().flat_map(|place| runners::PROGRAMS.iter().map(move |(name, _)| place.join(name))).filter(|path| path.is_file())
            .map(|path| norm(runners::folder_for(&path))).collect();
        Self {
            game: sorted(self.game, |folder| (Reverse(complete(folder)), depth(folder))),
            // one that is set up has a mods folder; a copy that was just unpacked has none
            launcher: sorted(self.launcher, |folder| (!runners::program_in(folder).is_some_and(|program| runners::folder_for(&program).is_dir()), Reverse(used(folder)))),
            mods: sorted(self.mods, |folder| {
                let mine = read.contains(&norm(folder));
                let hooked = mine && disk::list(folder).unwrap_or_default().iter().any(|path| disk::name(path).eq_ignore_ascii_case(HOOK));
                (!mine, !hooked, !pattern!(r"(?i)vicehook[\\/]bin$").is_match(&folder.to_string_lossy()), depth(folder))
            }),
            vise: sorted(self.vise, |folder| (!has_runner(folder), depth(folder))),        // it only works beside the launcher; elsewhere it is a download
        }
    }

    /// The folder of each kind to fill in. Nothing is better than a wrong one: those stay in the list to choose from. Mods go into
    /// Nyxara's own folder; those of launchers are only shown.
    pub fn choice(&self) -> Choice {
        let sure = |all: &[PathBuf]| all.iter().filter(|folder| !is_backup(folder)).cloned().collect::<Vec<_>>();
        let launcher = sure(&self.launcher).into_iter().find(|folder| has_runner(folder));
        let places = launcher.clone().map_or_else(|| sure(&self.vise).into_iter().filter(|folder| has_runner(folder)).collect(), |one| vec![one]);
        Choice {
            game: sure(&self.game).into_iter().next(), vise: places.into_iter().find(|folder| folder.join(VISE_CORE).is_file()), launcher, mods: own_folder().join("mods"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    pub game: Option<PathBuf>,
    pub mods: PathBuf,
    pub launcher: Option<PathBuf>,
    pub vise: Option<PathBuf>,
}

pub fn join(parts: impl IntoIterator<Item = Found>) -> Found {
    let mut all = Found::default();
    parts.into_iter().for_each(|part| all.add(part));
    all.ranked()
}

/// Automatic Search: the places where these folders usually are, one after the other. `tell` hears what is looked at, and how far it is.
pub fn search(tell: &dyn Fn(&str, f64), downloads: &str, seconds: f64, stopped: &dyn Fn() -> bool) -> Found {
    let home = util::home();
    let everywhere = [&SKIP[..], &runners::SKIP].concat();
    let downloads = if downloads.is_empty() { home.join("Downloads") } else { downloads.into() };
    let known = |names: &[&str]| names.iter().filter_map(|name| env_path(name)).collect::<Vec<_>>();
    let rest = ["Desktop", "Documents", "Games"].map(|name| home.join(name)).into_iter().chain(windows::drives()).collect();
    let steps = [
        ("Looking in your Downloads folder", vec![downloads], 8, seconds, &SKIP[..]),
        ("Looking in your app data", known(&["LOCALAPPDATA"]), 5, seconds, &everywhere),
        ("Looking for installed launchers", known(&["ProgramFiles", "ProgramFiles(x86)"]), 4, seconds, &everywhere),
        ("Looking through your drives", rest, 5, seconds * 4.0, &everywhere),
    ];
    let (mut parts, count) = (Vec::new(), steps.len() as f64);
    for (number, (text, mut places, deep, most, skip)) in steps.into_iter().enumerate() {
        tell(text, (number as f64 + 0.2) / count);
        places.retain(|place| place.is_dir());
        let end = Instant::now() + Duration::from_secs_f64(most);
        for (at, place) in places.iter().enumerate() {   // what a quick place leaves over goes to the ones after it
            let left = end.saturating_duration_since(Instant::now()).max(Duration::from_secs(1)) / (places.len() - at) as u32;
            parts.push(walk(place, deep, left, skip, stopped).0);
            tell(text, (number as f64 + 0.2 + 0.8 * (at + 1) as f64 / places.len() as f64) / count);
        }
    }
    join(parts)
}

/// What is in a folder that the user chose.
pub fn inside(folder: &Path, stopped: &dyn Fn() -> bool) -> (Found, usize) {
    walk(folder, DEEP, Duration::from_secs(30), &SKIP, stopped)
}
