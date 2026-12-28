//! Folders, settings that are kept, finding the game and telling its versions apart.

use nyxara_core::error::Result;
use nyxara_manager::util::{env_path, read_json, sha256_file, write_json};
use nyxara_manager::{disk, windows};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, OnceLock};

/// The only game file that Nyxara accepts.
pub const GAME_EXE: &str = "game_scarlett_master.exe";
pub const APP_NAME: &str = "Nyxara";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Whether the folder holds the game file with exactly this name, capitals included.
pub fn has_game(folder: impl AsRef<Path>) -> bool {
    let folder = folder.as_ref();
    !folder.as_os_str().is_empty() && std::fs::read_dir(folder).is_ok_and(|all| all.flatten().any(|one| one.file_name() == GAME_EXE && one.path().is_file()))
}

/// The folder that Nyxara itself runs from.
pub fn program_dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|program| program.parent().map(Path::to_path_buf)).unwrap_or_default()
}

fn is_portable() -> bool {
    program_dir().join("portable.flag").is_file()
}

/// Where Nyxara keeps its data: %APPDATA%/Nyxara, or beside the program if that is a portable copy.
pub fn data_dir() -> PathBuf {
    if let Some(chosen) = env_path("NYXARA_DATA") {
        return chosen;
    }
    if is_portable() {
        return program_dir().join("NyxaraData");
    }
    moved_here(env_path("APPDATA").unwrap_or_else(|| nyxara_manager::util::home().join(".local/share")).join("Nyxara"))
}

/// Where the mods that are in use are, in folders called mods, scripts and plugins: %LOCALAPPDATA%/Nyxara. Every launcher is pointed
/// to it (`handover`). A portable copy has them with its other data.
pub fn own_folder() -> PathBuf {
    match env_path("LOCALAPPDATA") {
        Some(local) if !is_portable() => local.join("Nyxara"),
        _ => data_dir(),
    }
}

/// What the data folder was called before.
const OLD_FOLDERS: [&str; 2] = ["NyxaraModdingTool", "GTA6ModManager"];

/// Mods, settings and the index of the game from a version that used another folder name move along, by one rename. While an older
/// Nyxara is still open its folder cannot be renamed: then it is used where it is, and moves the next time.
fn moved_here(folder: PathBuf) -> PathBuf {
    let used = |folder: &Path| folder.join("state.db").exists() || folder.join("settings.json").exists();
    if used(&folder) {
        return folder;
    }
    for old in OLD_FOLDERS.map(|name| folder.with_file_name(name)) {
        if !used(&old) {
            continue;
        }
        let _ = std::fs::remove_dir(&folder);            // only works when it is empty, so nothing can get lost
        if std::fs::rename(&old, &folder).is_err() {
            return old;
        }
        for name in ["settings.json", "set_aside.json"] {   // they hold whole paths
            if let Some(data) = read_json::<Value>(folder.join(name)) {
                let _ = write_json(folder.join(name), &pointed(data, &old.to_string_lossy(), &folder.to_string_lossy()));
            }
        }
        return folder;
    }
    folder
}

fn pointed(value: Value, old: &str, new: &str) -> Value {
    match value {
        Value::String(text) => {
            let inside = text.get(..old.len()).is_some_and(|start| start.eq_ignore_ascii_case(old)) && matches!(text[old.len()..].chars().next(), None | Some('\\' | '/'));
            Value::String(if inside { format!("{new}{}", &text[old.len()..]) } else { text })
        }
        Value::Array(all) => all.into_iter().map(|one| pointed(one, old, new)).collect(),
        Value::Object(all) => all.into_iter().map(|(key, one)| (key, pointed(one, old, new))).collect(),
        other => other,
    }
}

/// Where the files lie that come with Nyxara, such as the loader for changed archives. The window sets it at the start.
pub static RESOURCES: OnceLock<PathBuf> = OnceLock::new();

pub fn resource_dir() -> PathBuf {
    RESOURCES.get().cloned().unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets"))
}

/// Every place in Nyxara's data folder.
#[derive(Debug)]
pub struct Paths {
    pub root: PathBuf,
    staging: Mutex<Option<PathBuf>>,                     // mods may live on another drive
}

macro_rules! places {
    ($($name:ident: $path:literal,)*) => {
        $(pub fn $name(&self) -> PathBuf {
            self.root.join($path)
        })*
    };
}

impl Paths {
    pub fn new(root: PathBuf) -> Self {
        Self { root, staging: Mutex::new(None) }
    }

    places! {
        profiles: "profiles",
        catalog: "catalog",
        merged: "merged",
        vault: "vault",
        saves: "saves",
        backups: "backups",
        quarantine: "quarantine",
        diagnostics: "diagnostics",
        logs: "logs",
        adapters: "adapters",
        known_hashes: "known_hashes.json",
        tmp: "tmp",
        db: "state.db",
        settings: "settings.json",
        set_aside: "set_aside.json",
    }

    /// The library: every mod in a folder of its own.
    pub fn staging(&self) -> PathBuf {
        self.staging.lock().clone().unwrap_or_else(|| self.root.join("staging"))
    }

    pub fn set_staging(&self, folder: PathBuf) {
        *self.staging.lock() = Some(folder);
    }

    /// The last version of each updated mod.
    pub fn previous(&self) -> PathBuf {
        self.staging().join(".previous")
    }

    /// The files of a mod in the library.
    pub fn files(&self, id: &str) -> PathBuf {
        self.staging().join(id).join("files")
    }

    pub fn ensure(&self) -> Result<()> {
        [self.profiles(), self.staging(), self.backups(), self.quarantine(), self.diagnostics(), self.logs(), self.adapters(), self.tmp()].iter().try_for_each(disk::make_dir)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub game_dir: String,
    pub exe_name: String,
    /// Where mods go: `mods` in `own_folder()`, unless the user chose another one.
    pub mods_dir: String,
    /// False: an earlier version has put the mods into the folders of the launcher.
    pub own_folders: bool,
    /// Folder of the program that runs the game, for mods that sit beside it, and that program itself.
    pub runner_dir: String,
    pub runner_exe: String,
    /// Folder with vise_core.dll, for mods made for VISE. Empty: not used.
    pub vise_dir: String,
    /// Which console the runner imitates: auto, series-s, series-x.
    pub console: String,
    /// What the main launch button does.
    pub launch_clean: bool,
    /// Put a mod into the game as soon as it is installed.
    pub auto_install: bool,
    /// The user picked or cleared `mods_dir`, so it is not searched again.
    pub mods_dir_chosen: bool,
    /// What the settings page says. `app::look` knows the choices.
    pub look: Map<String, Value>,
    /// Versions of the game program that are kept.
    pub exe_backups: i64,
    /// Added by hand, and fine as they are.
    pub ignored_files: Vec<String>,
    pub adapter_id: String,
    pub game_folder_names: Vec<String>,
    /// Folder for loose script files, such as `scripts`.
    pub loader_dir: String,
    /// copy, hardlink or symlink
    pub link_mode: String,
    /// Where mods are stored. Empty: in the data folder.
    pub staging_dir: String,
    pub saves_dir: String,
    pub separate_saves: bool,
    /// Keys of `launcher::LAUNCH_FLAGS`.
    pub launch_flags: Vec<String>,
    pub downloads_dir: String,
    pub active_profile: String,
    /// The game program that the mods are known to work with.
    pub build_hash: String,
    pub build_version: String,
    /// Name of a loader, and the files in the game folder that prove it is installed.
    pub loaders: HashMap<String, Vec<String>>,
    pub log_globs: Vec<String>,
    pub launch_args: Vec<String>,
    pub purge_on_exit: bool,
    pub hold_back_scripts_on_update: bool,
    pub require_offline_acknowledgement: bool,
    pub max_extract_gb: f64,
}

impl Default for Settings {
    fn default() -> Self {
        let words = |all: &[&str]| all.iter().map(|one| one.to_string()).collect();
        Self {
            game_dir: String::new(), exe_name: GAME_EXE.into(), mods_dir: String::new(), own_folders: false, runner_dir: String::new(), runner_exe: String::new(),
            vise_dir: String::new(), console: "auto".into(), launch_clean: false, auto_install: true, mods_dir_chosen: false, look: Map::new(), exe_backups: 5,
            ignored_files: Vec::new(), adapter_id: "scarlett".into(), game_folder_names: words(&["Grand Theft Auto VI", "GTA VI", "GTAVI", "GTA6"]),
            loader_dir: String::new(), link_mode: "copy".into(), staging_dir: String::new(), saves_dir: String::new(), separate_saves: false, launch_flags: Vec::new(),
            downloads_dir: String::new(), active_profile: "default".into(), build_hash: String::new(), build_version: String::new(), loaders: HashMap::new(),
            log_globs: words(&["*.log", "logs/*.log", "scripts/*.log"]), launch_args: Vec::new(), purge_on_exit: false, hold_back_scripts_on_update: true,
            require_offline_acknowledgement: true, max_extract_gb: 30.0,
        }
    }
}

impl Settings {
    /// What was saved. A value that is damaged or was edited by mistake is left at its default.
    pub fn load(path: &Path) -> Self {
        let raw: Map<String, Value> = read_json(path).unwrap_or_default();
        let mut kept = json!(Self::default());
        for (name, value) in raw {
            if !kept.as_object().is_some_and(|known| known.contains_key(&name)) {
                continue;
            }
            let before = std::mem::replace(&mut kept[&name], value);
            if serde_json::from_value::<Self>(kept.clone()).is_err() {
                kept[&name] = before;
            }
        }
        serde_json::from_value(kept).unwrap_or_default()
    }

    /// One choice of the settings page.
    pub fn look(&self, key: &str) -> &str {
        self.look.get(key).and_then(Value::as_str).unwrap_or("")
    }

    pub fn path(text: &str) -> Option<PathBuf> {
        (!text.is_empty()).then(|| PathBuf::from(text))
    }

    pub fn game(&self) -> Option<PathBuf> {
        Self::path(&self.game_dir)
    }

    pub fn mods(&self) -> Option<PathBuf> {
        Self::path(&self.mods_dir)
    }

    pub fn runner(&self) -> Option<PathBuf> {
        Self::path(&self.runner_dir)
    }

    pub fn extract_limit(&self) -> u64 {
        (self.max_extract_gb * 1024f64.powi(3)) as u64
    }
}

// ------------------------------------------------------------ versions of the game
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Build {
    pub hash: String,
    pub version: String,
    pub size: u64,
}

/// Fingerprint and version of the game program. It is read again only when its date or size changed.
pub fn game_build(game: Option<&Path>, exe: &str) -> Build {
    static KNOWN: LazyLock<Mutex<HashMap<(PathBuf, i64, u64), Build>>> = LazyLock::new(Default::default);
    let Some(exe) = game.map(|folder| folder.join(exe)) else { return Build::default() };
    let Ok(about) = std::fs::metadata(&exe) else { return Build::default() };
    if !about.is_file() {
        return Build::default();
    }
    let key = (exe.clone(), disk::changed(&about), about.len());
    if let Some(known) = KNOWN.lock().get(&key) {
        return known.clone();
    }
    let Ok(hash) = sha256_file(&exe) else { return Build::default() };
    let build = Build { hash, version: windows::file_version(&exe), size: about.len() };
    KNOWN.lock().insert(key, build.clone());
    build
}

// ------------------------------------------------------------ finding the game
fn steam_libraries() -> Vec<PathBuf> {
    let mut found = Vec::new();
    for root in windows::steam_folders() {
        if let Ok(text) = disk::read_text(root.join("steamapps/libraryfolders.vdf")) {
            found.extend(nyxara_manager::pattern!(r#""path"\s+"([^"]+)""#).captures_iter(&text).map(|one| PathBuf::from(one[1].replace(r"\\", r"\"))));
        }
        found.insert(0, root);
    }
    found
}

pub fn candidate_game_dirs(names: &[String]) -> Vec<PathBuf> {
    let mut names = names.to_vec();
    let mut bases: Vec<PathBuf> = steam_libraries().iter().map(|one| one.join("steamapps/common")).collect();
    for place in ["ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(|name| env_path(name)) {
        bases.extend(["Rockstar Games", "Epic Games", "Steam/steamapps/common"].map(|name| place.join(name)));
    }
    for drive in 'C'..='H' {
        bases.extend(["Games", "SteamLibrary/steamapps/common", "Epic Games"].map(|name| PathBuf::from(format!("{drive}:/{name}"))));
    }
    let manifests = env_path("ProgramData").unwrap_or_else(|| "C:/ProgramData".into()).join("Epic/EpicGamesLauncher/Data/Manifests");
    for item in disk::list(manifests).unwrap_or_default().iter().filter(|path| disk::ending(path) == ".item") {
        let Some(data) = read_json::<Value>(item) else { continue };
        let (shown, place) = (nyxara_manager::util::text(&data, "DisplayName").to_lowercase(), Path::new(nyxara_manager::util::text(&data, "InstallLocation")));
        if let (true, Some(parent)) = (names.iter().any(|name| shown.contains(&name.to_lowercase())), place.parent()) {
            bases.push(parent.to_path_buf());
            names.push(disk::name(place));
        }
    }
    bases.iter().flat_map(|base| names.iter().map(move |name| base.join(name))).collect()
}

/// Which store an installation belongs to, judging by its folder.
pub fn storefront(game: &str) -> &'static str {
    let parts: Vec<String> = Path::new(game).components().map(|part| part.as_os_str().to_string_lossy().to_lowercase()).collect();
    let has = |name: &str| parts.iter().any(|part| part == name);
    if has("steamapps") { "Steam" } else if has("epic games") { "Epic Games" } else if has("rockstar games") { "Rockstar Games Launcher" } else { "" }
}

pub fn detect_game_dir(settings: &Settings) -> Option<PathBuf> {
    candidate_game_dirs(&settings.game_folder_names).into_iter().find(|folder| has_game(folder))
}
