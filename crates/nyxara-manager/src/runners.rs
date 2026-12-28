//! Programs that run the game, and the folder that each of them loads mods from. The folders are the ones that ViceHook and Kerosene
//! document for these programs.

use nyxara_core::error::Result;
use nyxara_manager::util::{env_path, norm};
use nyxara_manager::{disk, util, windows};
use parking_lot::Mutex;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

/// File name and what people call it. A launcher comes before the layer it starts, because it has the user's graphics settings.
pub const PROGRAMS: [(&str, &str); 5] = [("foxhound.exe", "VIctory"), ("victory.exe", "VIctory"), ("darner.exe", "darner"), ("larp.exe", "larp"), ("vodka.exe", "VODKA")];
/// The window of a layer, which starts it with the user's own settings. Started by itself, VODKA ends at once with code 101.
pub const STARTERS: [(&str, &str); 2] = [("vodka.exe", "vodka-launcher.exe"), ("victory.exe", "foxhound.exe")];
/// These load .asi files themselves; the others leave that to ViceHook.
pub const LOADS_PLUGINS: [&str; 2] = ["larp", "VODKA"];
/// The variable that names one more mods folder.
pub const VARIABLE: &str = "LARP_MODS_DIR";
/// Folders that no search has to look into.
pub const SKIP: [&str; 14] = ["windows", "$recycle.bin", "system volume information", "programdata", "winsxs", "node_modules", "steamapps", "microsoft", "packages",
                              "temp", "cache", "onedrivetemp", "recovery", ".git"];

fn local() -> Option<PathBuf> {
    env_path("LOCALAPPDATA")
}

/// What people call a program, by its file name. Empty when it does not run the game.
pub fn title(program: &Path) -> &'static str {
    let name = disk::name(program);
    PROGRAMS.iter().find(|(file, _)| name.eq_ignore_ascii_case(file)).map_or("", |(_, title)| title)
}

/// The folder where VIctory or darner keeps its things.
fn home_of(title: &str) -> Option<PathBuf> {
    env_path(&format!("{}_HOME", title.to_uppercase())).or_else(|| Some(local()?.join(title.to_lowercase())))
}

/// Name and mods folder of every runner on this computer. The folder itself may not be there yet.
pub fn mods_folders(game: Option<&Path>) -> Vec<(&'static str, PathBuf)> {
    let mut found: Vec<(&'static str, PathBuf)> = Vec::new();
    let homes = |all: &[(&'static str, Option<PathBuf>)]| all.iter().filter_map(|(name, home)| Some((*name, home.clone().filter(|home| home.is_dir())?.join("mods")))).collect::<Vec<_>>();
    found.extend(homes(&[("VIctory", home_of("VIctory")), ("darner", home_of("darner"))]));
    found.extend(env_path(VARIABLE).filter(|folder| folder.is_dir()).map(|folder| ("larp", folder)));
    if let Some(game) = game {                           // larp and VODKA also read the folder beside their program
        for folder in [Some(game.to_path_buf()), game.parent().map(Path::to_path_buf), Some(game.join("bin"))].into_iter().flatten() {
            found.extend([("larp", "larp.exe"), ("VODKA", "vodka.exe")].iter().filter(|(_, file)| folder.join(file).is_file()).map(|(name, _)| (*name, folder.join("mods"))));
        }
    }
    found.extend(homes(&[("larp", local().map(|local| local.join("larp"))), ("VODKA", local().map(|local| local.join("VODKA")))]));
    let mut seen = HashSet::new();
    found.retain(|(_, folder)| seen.insert(folder.to_string_lossy().to_lowercase()));
    found.sort_by_key(|(_, folder)| !folder.is_dir());   // one in use comes first
    found
}

/// The mods folder that this program reads.
pub fn folder_for(program: &Path) -> PathBuf {
    let folder = program.parent().unwrap_or(program);
    match title(program) {
        name @ ("VIctory" | "darner") => home_of(name).unwrap_or_else(|| folder.into()).join("mods"),
        "larp" if disk::name(folder).eq_ignore_ascii_case("bin") => {
            // larp keeps its program in bin and reads the folder above as well. The first ViceHook.dll that it finds is the one that
            // runs, and only plugins beside it are loaded by it.
            let above = folder.with_file_name("mods");
            let places = [Some(above.clone()), Some(folder.join("mods")), local().map(|local| local.join("larp/mods"))];
            places.into_iter().flatten().find(|place| place.join("ViceHook.dll").is_file()).unwrap_or(above)
        }
        _ => folder.join("mods"),
    }
}

/// Which runner a mods folder belongs to; empty when that cannot be told.
pub fn runner_name(mods: Option<&Path>, runner: Option<&Path>) -> &'static str {
    let Some(mods) = mods else { return "" };
    let above = mods.parent().unwrap_or(mods);
    [runner.map(Path::to_path_buf), Some(above.into()), Some(above.join("bin"))].into_iter().flatten()
        .find_map(|place| PROGRAMS.iter().find(|(file, _)| place.join(file).is_file()).map(|(_, title)| *title))
        .or_else(|| mods_folders(None).into_iter().find(|(_, folder)| util::same_path(folder, mods)).map(|(name, _)| name)).unwrap_or("")
}

/// Some builds of larp read a mods folder, others do not. Those that do know the variable that names one.
pub fn loads_mods(program: &Path) -> Result<bool> {
    static KNOWN: LazyLock<Mutex<HashMap<(PathBuf, u64, i64), bool>>> = LazyLock::new(Default::default);
    let about = disk::about(program)?;
    let key = (program.to_path_buf(), about.len(), disk::changed(&about));
    if let Some(known) = KNOWN.lock().get(&key) {
        return Ok(*known);
    }
    let data = disk::read(program)?;
    let wide: Vec<u8> = VARIABLE.bytes().flat_map(|letter| [letter, 0]).collect();
    let knows = nyxara_manager::places::contains(&data, VARIABLE.as_bytes()) || nyxara_manager::places::contains(&data, &wide);
    KNOWN.lock().insert(key, knows);
    Ok(knows)
}

/// The runner in a folder.
pub fn program_in(folder: &Path) -> Option<PathBuf> {
    if folder.as_os_str().is_empty() {
        return None;
    }
    PROGRAMS.iter().map(|(file, _)| folder.join(file)).find(|path| path.is_file())
}

/// What to start for this program: its launcher when that lies beside it (or above its bin folder), else the program itself.
pub fn starter(program: &Path) -> PathBuf {
    let (name, folder) = (disk::name(program), program.parent().unwrap_or(program));
    let above = folder.parent().filter(|_| disk::name(folder).eq_ignore_ascii_case("bin"));
    STARTERS.iter().find(|(layer, _)| name.eq_ignore_ascii_case(layer))
        .and_then(|(_, window)| [Some(folder), above].into_iter().flatten().map(|place| place.join(window)).find(|path| path.is_file())).unwrap_or_else(|| program.into())
}

/// The program that runs this game, from the places where launchers install themselves. VODKA writes down which game folder it uses, so
/// of several launchers the one that names this game comes first.
pub fn installed(game: Option<&Path>) -> Option<PathBuf> {
    let mut places: Vec<PathBuf> = ["VICTORY_HOME", "DARNER_HOME"].iter().filter_map(|name| env_path(name)).collect();
    if let Some(local) = local() {
        places.extend(["VODKA", "Programs/VODKA", "larp", "larp/bin", "victory", "darner"].map(|name| local.join(name)));
    }
    if let Some(game) = game {
        places.extend([Some(game.to_path_buf()), game.parent().map(Path::to_path_buf), Some(game.join("bin"))].into_iter().flatten());
    }
    places.extend(windows::install_places(&["vodka", "larp", "victory", "darner", "foxhound"]));
    let mut found: Vec<PathBuf> = Vec::new();
    for program in places.iter().filter_map(|place| program_in(place)) {
        if !found.contains(&program) { found.push(program); }
    }
    let names_it = |program: &&PathBuf| {
        let text = disk::read_text(program.with_file_name("game-dir.txt")).unwrap_or_default();
        let text = text.trim_start_matches('\u{feff}').trim().trim_matches('"');
        !text.is_empty() && game.is_some_and(|game| norm(text) == norm(game))
    };
    found.iter().find(names_it).or(found.first()).cloned()
}

/// Arguments and working folder that make this program run the game, as each project documents it. `game_scarlett_master.exe` itself is
/// a program for the Xbox, so Windows cannot start it without one of these.
pub fn start_command(program: &Path, game: &Path, console: &str, extra: &[String]) -> (Vec<String>, PathBuf) {
    let (name, mut folder) = (disk::name(program).to_lowercase(), program.parent().unwrap_or(program));
    if disk::name(folder).eq_ignore_ascii_case("bin") {
        folder = folder.parent().unwrap_or(folder);      // larp looks for its settings above its bin folder
    }
    let exe = game.to_string_lossy().into_owned();
    let mut arguments: Vec<String> = match name.as_str() {
        "foxhound.exe" => vec!["--play".into(), "--game".into(), game.parent().unwrap_or(game).to_string_lossy().into()],
        "vodka-launcher.exe" => vec!["--play".into()],
        "darner.exe" => vec!["play".into(), exe],
        _ if title(program).is_empty() && name != "bandaid.exe" => extra.iter().map(|part| part.replace("{game}", &exe)).collect(),    // another program: your own arguments
        _ => vec!["run".into(), exe, "--execute".into()],
    };
    if arguments.first().is_some_and(|first| first == "run") && (!title(program).is_empty() || name == "bandaid.exe") {
        if !console.is_empty() { arguments.extend(["--console".into(), console.into()]); }
        if !extra.is_empty() {
            arguments.push("--".into());
            arguments.extend(extra.iter().cloned());
        }
    }
    (arguments, folder.into())
}

/// Every runner on this computer. Only looks at names, nothing is opened.
pub fn search(roots: Option<Vec<PathBuf>>, depth: usize, time: Duration) -> Vec<(&'static str, PathBuf)> {
    let (end, mut found, mut seen) = (Instant::now() + time, Vec::new(), HashSet::new());
    let roots = roots.unwrap_or_else(|| std::iter::once(util::home()).chain(windows::drives()).collect());
    let mut queue: VecDeque<(PathBuf, usize)> = roots.into_iter().map(|root| (root, 0)).collect();
    while let Some((folder, level)) = queue.pop_front().filter(|_| Instant::now() < end) {
        if !seen.insert(folder.to_string_lossy().to_lowercase()) {
            continue;
        }
        for one in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let (path, name, kind) = (one.path(), one.file_name().to_string_lossy().to_lowercase(), one.file_type());
            if kind.as_ref().is_ok_and(|kind| kind.is_dir()) {
                if level < depth && !SKIP.contains(&name.as_str()) { queue.push_back((path, level + 1)); }
            } else if !title(&path).is_empty() && path.is_file() {
                found.push((title(&path), path));
            }
        }
    }
    found
}
