//! The folders that Nyxara works with: the game, the launcher, the mods folder and VISE.

use nyxara_core::error::{bail, Result};
use nyxara_manager::app::{App, Kinds};
use nyxara_manager::config::{detect_game_dir, has_game, own_folder, storefront, GAME_EXE};
use nyxara_manager::finder::{self, Found};
use nyxara_manager::places::VISE_CORE;
use nyxara_manager::util::{norm, same_path};
use nyxara_manager::{disk, runners};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const PROGRAMS: Kinds = &[("Programs", &["exe"])];
/// Rows of one kind that the window shows.
const MOST: usize = 60;

/// What is in use now, by the letter that the page has for each kind.
pub(super) struct Now {
    g: String,
    m: String,
    pub(super) l: String,
    v: String,
}

fn exists(folder: &str) -> String {
    if Path::new(folder).is_dir() { folder.into() } else { String::new() }
}

/// What is in a folder, in a word or two.
fn tags(folder: &Path, kind: &str) -> Vec<(String, &'static str)> {
    let own = folder == own_folder().join("mods");
    let called_mods = disk::name(folder).eq_ignore_ascii_case("mods");
    let Ok(inside) = disk::list(folder) else {
        return match kind {
            "m" if own => vec![("Nyxara's folder".into(), "ok"), ("New folder".into(), "dim")],       // it is made when the folders are saved
            "m" if called_mods && folder.parent().is_some_and(Path::is_dir) => vec![("Launcher mods folder".into(), "dim"), ("New folder".into(), "dim")],
            _ => vec![("Not there".into(), "warn")],
        };
    };
    let names: HashSet<String> = inside.iter().map(|path| disk::name(path).to_lowercase()).collect();
    let mut tags = Vec::new();
    match kind {
        "g" if has_game(folder) => tags.push((Some(storefront(&folder.to_string_lossy())).filter(|store| !store.is_empty()).unwrap_or("Game").into(), "ok")),
        "g" => tags.push((format!("No {GAME_EXE}"), "warn")),
        "l" => {
            for title in runners::PROGRAMS.iter().filter(|(name, _)| names.contains(*name)).map(|(_, title)| title.to_string()) {
                if !tags.iter().any(|(known, _)| *known == title) { tags.push((title, "ok")); }
            }
            if tags.is_empty() { tags.push(("No launcher".into(), "warn")); }
        }
        "v" => tags.push(if names.contains(VISE_CORE) { ("VISE".into(), "ok") } else { (format!("No {VISE_CORE}"), "warn") }),
        _ => {
            let hooked = names.contains(finder::HOOK);
            if hooked { tags.push(("ViceHook".into(), "ok")); }
            if own { tags.push(("Nyxara's folder".into(), "ok")); } else if called_mods { tags.push(("Launcher mods folder".into(), "dim")); }
            let plugins = names.iter().filter(|name| name.ends_with(".asi")).count();
            if plugins > 0 { tags.push((nyxara_manager::app::several(plugins, "plugin"), "dim")); }
            if !hooked && !own { tags.push(("No ViceHook".into(), "warn")); }       // in Nyxara's own folder each mod says what it needs
        }
    }
    if finder::is_backup(folder) { tags.push(("Backup copy".into(), "dim")); }
    tags
}

impl App {
    pub(super) fn now(&self) -> Now {
        let mine = self.manager.settings();
        let runner = Path::new(&mine.runner_exe).parent().filter(|_| !mine.runner_exe.is_empty()).map_or(mine.runner_dir.clone(), |folder| folder.to_string_lossy().into_owned());
        Now { g: mine.game_dir.clone(), m: mine.mods_dir.clone(), l: runner, v: mine.vise_dir.clone() }
    }

    /// What the user chose and what is still there. Anything else stays empty until it is searched for or chosen.
    fn chosen_folders(&self) -> Now {
        if !self.manager.settings().mods_dir_chosen {
            return Now { g: String::new(), m: String::new(), l: String::new(), v: String::new() };
        }
        let now = self.now();
        Now { g: if has_game(&now.g) { now.g } else { String::new() }, m: now.m, l: exists(&now.l), v: exists(&now.v) }
    }

    /// {g, m, l, v: [[path, tags]]} with what is in use now first, each folder once.
    fn folder_rows(&self, found: &Found) -> Value {
        let (now, own) = (self.chosen_folders(), own_folder().join("mods"));
        let rows = |kind: &str, mine: &str, more: &[&PathBuf], found: &[PathBuf]| {
            let (mut seen, mut rows) = (HashSet::new(), Vec::new());
            for path in (!mine.is_empty()).then(|| PathBuf::from(mine)).iter().chain(more.iter().copied()).chain(found) {
                if seen.insert(norm(path)) && rows.len() < MOST { rows.push(json!([path, tags(path, kind)])); }
            }
            rows
        };
        json!({"g": rows("g", &now.g, &[], &found.game), "m": rows("m", &now.m, &[&own], &found.mods), "l": rows("l", &now.l, &[], &found.launcher), "v": rows("v", &now.v, &[], &found.vise)})
    }

    /// The folder of each kind to fill in: Nyxara's own mods folder, unless the user has chosen another one.
    fn pick(&self, found: &Found) -> Value {
        let (choice, mine) = (found.choice(), self.chosen_folders().m);
        let text = |folder: Option<PathBuf>| folder.map(|folder| folder.to_string_lossy().into_owned()).unwrap_or_default();
        json!({"g": text(choice.game), "l": text(choice.launcher), "v": text(choice.vise), "m": if mine.is_empty() { text(Some(own_folder().join("mods"))) } else { mine }})
    }

    pub fn folders(self: &Arc<Self>) -> Result<Value> {
        let now = self.chosen_folders();
        Ok(json!({"found": self.folder_rows(&Found::default()), "now": {"g": now.g, "m": now.m, "l": now.l, "v": now.v}}))
    }

    /// Look for the game, the programs that run it, their mods folders and VISE.
    pub fn search_folders(self: &Arc<Self>) -> Result<Value> {
        let tell = |text: &str, share: f64| self.tell("search", json!({"t": text, "p": share}));
        tell("Checking where games are usually installed", 0.02);
        let game = detect_game_dir(&self.manager.settings());
        let known = Found { mods: runners::mods_folders(game.as_deref()).into_iter().map(|(_, folder)| folder).collect(), game: game.into_iter().collect(), ..Found::default() };
        let seen = finder::search(&tell, &self.downloads_folder().to_string_lossy(), 25.0, &|| self.is_closing());
        let found = finder::join([known, seen]);
        let mut result = self.folder_rows(&found);
        result["pick"] = self.pick(&found);
        Ok(result)
    }

    pub fn pick_folder(self: &Arc<Self>, title: Option<String>) -> Result<String> {
        let title: String = title.unwrap_or_else(|| "Choose a folder".into()).chars().take(80).collect();
        Ok(self.host.folder(&title).map(|folder| folder.to_string_lossy().into_owned()).unwrap_or_default())
    }

    /// What a folder that was picked or dropped holds, in all its folders: the game, launchers, mods and VISE.
    pub fn inspect_folder(self: &Arc<Self>, path: String) -> Result<Value> {
        let top = Path::new(&path);
        if !top.is_dir() {
            bail!("That isn't a folder. Drop the whole game folder here.");
        }
        self.tell("search", json!({"t": "Checking every file inside", "p": 0.4}));
        let (seen, files) = finder::inside(top, &|| self.is_closing());
        let (found, mut missing) = (finder::join([seen]), Vec::new());
        if found.game.is_empty() { missing.push(["The game isn't in this folder".to_string(), format!("Nyxara looks for a file called {GAME_EXE}.")]); }
        if found.launcher.is_empty() { missing.push(["No launcher found".into(), "You need a program that runs the game, such as vodka.exe or larp.exe.".into()]); }
        let name = Some(disk::name(top)).filter(|name| !name.is_empty()).unwrap_or(path.clone());
        Ok(json!({"name": name, "n": files, "found": self.folder_rows(&found), "miss": missing, "pick": self.pick(&found),
                  "got": {"g": found.game, "m": found.mods, "l": found.launcher, "v": found.vise}}))
    }

    pub fn tags(self: &Arc<Self>, path: String, kind: String) -> Result<Value> {
        Ok(json!(tags(Path::new(&path), &kind)))
    }

    pub fn save_folders(self: &Arc<Self>, game: String, mods: String, launcher: String, vise: Option<String>) -> Result<()> {
        let (vise, folder) = (vise.unwrap_or_default(), Path::new(&mods));
        if !mods.is_empty() && !folder.is_dir() && (folder.parent().is_some_and(Path::is_dir) || folder == own_folder().join("mods")) {
            disk::make_dir(folder)?;                     // nobody made it yet
        }
        if !vise.is_empty() && !Path::new(&vise).join(VISE_CORE).is_file() {
            bail!("{VISE_CORE} isn't in this folder, so VISE mods won't load.");
        }
        {
            let (mm, _only) = (&self.manager, self.manager.alone());
            if game.is_empty() {
                mm.change(|mine| mine.game_dir.clear())?;
            } else if !mm.settings().game().is_some_and(|now| same_path(now, &game)) {
                mm.set_game(Path::new(&game))?;
            }
            if launcher.is_empty() {
                mm.change(|mine| { mine.runner_dir.clear(); mine.runner_exe.clear(); })?;
            } else {
                // larp keeps its program in bin
                let folder = Path::new(&launcher);
                match runners::program_in(folder).or_else(|| runners::program_in(&folder.join("bin"))) {
                    Some(program) => mm.use_runner(&program)?,
                    None => mm.set_runner(Some(folder))?,
                }
            }
            mm.set_mods_folder((!mods.is_empty()).then_some(folder))?;
            mm.set_vise_folder(&vise)?;
            mm.change(|mine| mine.mods_dir_chosen = true)?;
        }
        self.look_again();
        Ok(())
    }

    /// The folders are others now: show what is in them.
    pub(super) fn look_again(self: &Arc<Self>) {
        self.mirror(false);
        self.look_by_hand();
        self.push();
    }

    pub fn choose_runner(self: &Arc<Self>) -> Result<bool> {
        let Some(program) = self.host.files("Choose the program that runs your game", PROGRAMS, false).pop() else { return Ok(false) };
        {
            let _only = self.manager.alone();
            self.manager.use_runner(&program)?;
            self.manager.change(|mine| mine.mods_dir_chosen = true)?;
        }
        self.look_again();
        Ok(true)
    }

    pub fn choose_game(self: &Arc<Self>) -> Result<bool> {
        let Some(folder) = self.host.folder("Choose your game folder") else { return Ok(false) };
        {
            let _only = self.manager.alone();
            self.manager.set_game(&folder)?;
        }
        self.look_by_hand();
        self.push();
        Ok(true)
    }
}
