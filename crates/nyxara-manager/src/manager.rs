//! The manager: the one object that the window and the command line talk to. Its parts are in modules of their own: `deployer` puts mods
//! in place, `mirror` reads the mods folder, `handover` tells the launcher, `ready` checks, `session` runs the game, `archives` is the
//! RPF Manager.

use indexmap::IndexMap;
use nyxara_core::error::{anyhow, bail, Result};
use nyxara_manager::adapters::{Adapter, AdapterStore};
use nyxara_manager::archives::Archives;
use nyxara_manager::catalog::Entry as Page;
use nyxara_manager::config::{self, own_folder, Build, Paths, Settings, GAME_EXE};
use nyxara_manager::deployer::{outside, Action, InUse, Item, PROGRAM, VISE};
use nyxara_manager::disk::{self, About};
use nyxara_manager::gamefiles::GameFiles;
use nyxara_manager::ingestion::{self, picture_ending, Request};
use nyxara_manager::library::{self, find_frameworks, Seen, Shown, Update, CATEGORIES};
use nyxara_manager::log::{Kind, Log};
use nyxara_manager::merger::{can_merge, merge_files, Merged};
use nyxara_manager::picks;
use nyxara_manager::places::VISE_CORE;
use nyxara_manager::profiles::{Entry as Listed, Pick, Profile, ProfileStore};
use nyxara_manager::records::Mod;
use nyxara_manager::resolver::{self, Resolution};
use nyxara_manager::saves::{self, SaveStore};
use nyxara_manager::session::{End, Session, LAUNCH_FLAGS};
use nyxara_manager::stage::Stage;
use nyxara_manager::state::State;
use nyxara_manager::trust::{assess_file, runs, HashRegistry, Verdict};
use nyxara_manager::util::{self, cut, is_within, read_json, same_path, sha256, sha256_file, slug, write_json};
use nyxara_manager::vault::Vault;
use nyxara_manager::world::World;
use nyxara_manager::{diagnosis, downloads, finder, runners};
use parking_lot::{Mutex, ReentrantMutex, ReentrantMutexGuard, RwLock};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::SystemTime;

/// Anything older in the temporary folders is left over from an earlier run.
static STARTED: LazyLock<SystemTime> = LazyLock::new(SystemTime::now);

pub type Mods = IndexMap<String, Mod>;

pub struct Manager {
    pub paths: Paths,
    pub state: State,
    pub adapters: AdapterStore,
    pub profiles: ProfileStore,
    pub archives: Archives,
    pub files: GameFiles,
    pub world: World,
    pub stage: Stage,
    pub journal: Log,
    settings: RwLock<Arc<Settings>>,
    changing: ReentrantMutex<()>,
    combined: Mutex<HashMap<String, Merged>>,
}

/// The mods that were on at a deploy, and their order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Setup {
    profile: String,
    mods: Vec<Listed>,
}

/// Where two mods differ in a file. `rows` is nothing when it cannot be shown line by line.
#[derive(Clone, Debug, PartialEq)]
pub struct Differences {
    pub mods: Vec<String>,
    pub rows: Option<Vec<picks::Row>>,
    /// For each row whether the later mod's version is used.
    pub picked: Vec<bool>,
    pub saved: bool,
}

/// One change that the next deploy would make.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Change {
    pub action: &'static str,
    pub rel: String,
    #[serde(rename = "mod")]
    pub id: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Operation {
    pub action: String,
    pub source: String,
    pub destination: String,
    pub rel: String,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Risk {
    pub id: String,
    pub file: String,
    pub verdict: Verdict,
}

#[derive(Clone, Debug)]
pub struct Diagnosis {
    pub logs: IndexMap<String, Vec<String>>,
    pub events: Vec<String>,
    pub culprit: Option<diagnosis::Lead>,
}

impl Manager {
    pub fn open(folder: PathBuf) -> Result<Arc<Self>> {
        LazyLock::force(&STARTED);
        let paths = Paths::new(folder);
        let custom = read_json::<Value>(paths.settings()).map(|saved| util::text(&saved, "staging_dir").to_string()).unwrap_or_default();
        if !custom.is_empty() {
            if !Path::new(&custom).is_dir() {
                bail!("Your mod storage folder is missing: {custom}. Reconnect that drive, then start Nyxara again.");
            }
            paths.set_staging(custom.into());
        }
        paths.ensure()?;
        let mut mine = Settings::load(&paths.settings());
        let adapters = AdapterStore::new(paths.adapters(), config::resource_dir())?;
        HashRegistry::open(&paths.known_hashes())?;
        let (state, profiles) = (State::open(&paths.db())?, ProfileStore::new(paths.profiles())?);
        let mut active = profiles.load(&mine.active_profile)?;
        let wanted = if active.runner_id.is_empty() { &mine.adapter_id } else { &active.runner_id };
        let adapter = adapters.known(wanted)?;
        if !active.runner_id.is_empty() && active.runner_id != adapter.id {
            active.runner_id.clone_from(&adapter.id);    // its runner is gone or was for another file
            profiles.save(&active)?;
        }
        (mine.adapter_id, mine.exe_name) = (adapter.id, adapter.executable);
        if !mine.own_folders && mine.mods_dir.is_empty() && state.journal()?.is_empty() {
            mine.own_folders = true;                     // nothing has been placed by an earlier version
        }
        Ok(Arc::new(Self {
            archives: Archives::new(&paths.root), files: GameFiles::new(&paths.root), world: World::new(&paths.root), stage: Stage::default(), journal: Log::new(&paths.logs()), paths, state, adapters, profiles, settings: RwLock::new(Arc::new(mine)), changing: Default::default(), combined: Default::default(),
        }))
    }

    /// Jobs run beside each other, but only one may change mod files or the game at any moment. The one that holds this may.
    pub fn alone(&self) -> ReentrantMutexGuard<'_, ()> {
        self.changing.lock()
    }

    pub fn log(&self, text: &str) {
        self.journal.write(Kind::Info, text);
    }

    pub fn warn(&self, text: &str) {
        self.journal.write(Kind::Warning, text);
    }

    pub fn error(&self, text: &str) {
        self.journal.write(Kind::Error, text);
    }

    // ------------------------------------------------------------ settings
    /// The settings as they are now.
    pub fn settings(&self) -> Arc<Settings> {
        self.settings.read().clone()
    }

    /// Change settings, and write them down.
    pub fn change(&self, how: impl FnOnce(&mut Settings)) -> Result<()> {
        let mut now = self.settings.write();
        let mut new = Settings::clone(&now);
        how(&mut new);
        *now = Arc::new(new);
        write_json(self.paths.settings(), &**now)
    }

    pub fn adapter(&self) -> Result<Adapter> {
        self.adapters.known(&self.settings().adapter_id)
    }

    pub fn game_ready(&self) -> bool {
        config::has_game(&self.settings().game_dir)
    }

    /// Whether mods could go somewhere. They never go into the game folder; without a mods folder they wait, and `check_ready` says so.
    pub fn can_place(&self) -> bool {
        self.game_ready() || self.settings().mods().is_some_and(|mods| mods.is_dir() || mods.parent().is_some_and(Path::is_dir))
    }

    pub fn build(&self) -> Build {
        let mine = self.settings();
        config::game_build(mine.game().as_deref(), &mine.exe_name)
    }

    pub fn detect_game(&self) -> Result<Option<PathBuf>> {
        let found = config::detect_game_dir(&self.settings());
        if let Some(folder) = &found { self.set_game(folder)?; }
        Ok(found)
    }

    pub fn set_game(&self, folder: &Path) -> Result<()> {
        let _only = self.alone();
        if !config::has_game(folder) {
            bail!("This folder does not contain {GAME_EXE}.");
        }
        let old = self.settings().game().filter(|old| old.is_dir() && util::resolve(old) != util::resolve(folder));
        if old.is_some() && !self.state.journal()?.is_empty() {
            self.leave_mods_folder()?;
            self.purge()?;                               // leave the old folder as it was
        }
        self.change(|mine| mine.game_dir = folder.to_string_lossy().into())?;
        self.log(&format!("Game folder: {}", folder.display()));
        self.find_runner()?;
        if self.settings().mods_dir.is_empty() { self.find_mods_folder()?; }
        Ok(())
    }

    /// Remember the launcher that runs this game, so that the game can be started from here. A choice of the user stays.
    pub fn find_runner(&self) -> Result<bool> {
        let mine = self.settings();
        if nyxara_manager::handover::program(&mine).is_some() || runners::program_in(Path::new(&mine.runner_dir)).is_some() {
            return Ok(true);
        }
        let found = runners::installed(mine.game().as_deref());
        if let Some(program) = &found { self.use_runner(program)?; }
        Ok(found.is_some())
    }

    /// Use Nyxara's own mods folder, and look for the program that has to find the mods in it.
    pub fn find_mods_folder(&self) -> Result<()> {
        self.set_mods_folder(Some(&own_folder().join("mods")))?;
        let mine = self.settings();
        if mine.runner_dir.is_empty() {
            let near = runners::mods_folders(mine.game().as_deref());
            let found = near.iter().filter_map(|(_, folder)| folder.parent()).find_map(|place| runners::program_in(place).or_else(|| runners::program_in(&place.join("bin"))));
            if let Some(program) = found { self.use_runner(&program)?; }
        }
        Ok(())
    }

    /// Whether a mods folder is one that a launcher reads by itself.
    fn of_launcher(&self, folder: &Path) -> bool {
        let mine = self.settings();
        finder::beside(folder) || runners::mods_folders(mine.game().as_deref()).iter().any(|(_, known)| same_path(known, folder))
            || runners::program_in(Path::new(&mine.runner_dir)).is_some_and(|program| same_path(runners::folder_for(&program), folder))
    }

    /// Once: what an earlier version put into the folders of the launcher moves into Nyxara's own. Files that Nyxara does not know stay
    /// where they are, and the launcher goes on loading them.
    pub fn move_in(&self) -> Result<bool> {
        let _only = self.alone();
        if self.settings().own_folders {
            return Ok(false);
        }
        self.mods_back()?;
        self.sync_config_edits()?;
        let (old, new, placed) = (self.settings().mods(), own_folder().join("mods"), !self.state.journal()?.is_empty());
        for mut one in self.mods()?.into_values() {      // settings that were changed there, by hand or by the mod itself, stay as they are
            self.read_back(&mut one, true)?;
        }
        let moved = self.purge().and_then(|_| match old.as_deref().filter(|old| self.of_launcher(old)) {
            Some(old) => {
                Archives::shift(old, &new)?;
                self.change(|mine| mine.mods_dir = new.to_string_lossy().into())
            }
            None => Ok(()),
        });
        if let Err(error) = moved {                      // the game is running: everything stays in use where it is, until the next start
            if !error.is::<InUse>() && disk::cause(&error).is_none() { return Err(error); }
            self.warn(&format!("Your mods could not be moved into Nyxara's own folder yet: {error}"));
            if placed { self.deploy(true)?; }
            return Ok(false);
        }
        self.change(|mine| mine.own_folders = true)?;
        if placed { self.deploy(true)?; }
        self.log(&format!("Your mods are in {} now", self.settings().mods().unwrap_or(new).display()));
        Ok(old.is_some())
    }

    pub fn set_mods_folder(&self, folder: Option<&Path>) -> Result<()> {
        let _only = self.alone();
        let text = folder.map(|folder| folder.to_string_lossy().into_owned()).unwrap_or_default();
        if text == self.settings().mods_dir {
            return Ok(());
        }
        if let Some(folder) = folder {
            if folder == own_folder().join("mods") { disk::make_dir(folder)?; }
            if !folder.parent().is_some_and(Path::is_dir) { bail!("This folder does not exist: {text}"); }
        }
        self.leave_launcher()?;
        self.leave_mods_folder()?;                       // what lies in the old folder without Nyxara's help stays there
        if !self.state.journal()?.is_empty() { self.purge()?; }      // the next deploy puts files into their new place
        self.change(|mine| mine.mods_dir = text)?;
        self.sync_links(true).map(|_| ())
    }

    /// The folder with vise_core.dll. Mods made for VISE go there.
    pub fn set_vise_folder(&self, folder: &str) -> Result<()> {
        let _only = self.alone();
        if folder == self.settings().vise_dir {
            return Ok(());
        }
        if self.state.journal()?.iter().any(|entry| entry.rel.starts_with(VISE)) { self.purge()?; }
        self.change(|mine| mine.vise_dir = folder.into())
    }

    /// VISE itself only works beside the launcher. When it is there, that is the folder to use, and a copy somewhere else is only a
    /// download.
    pub fn find_vise(&self) -> Result<()> {
        let mine = self.settings();
        if mine.runner().is_some_and(|runner| runner.join(VISE_CORE).is_file()) {
            self.set_vise_folder(&mine.runner_dir)
        } else if !mine.vise_dir.is_empty() && !mine.runner_dir.is_empty() && !disk::list(&mine.vise_dir).unwrap_or_default().iter().any(|path| disk::ending(path) == ".exe") {
            self.set_vise_folder("")
        } else {
            Ok(())
        }
    }

    /// Folder of the program that runs the game. Some mods are only loaded from beside it.
    pub fn set_runner(&self, folder: Option<&Path>) -> Result<()> {
        let _only = self.alone();
        let text = folder.map(|folder| folder.to_string_lossy().into_owned()).unwrap_or_default();
        if text == self.settings().runner_dir {
            return Ok(());
        }
        if folder.is_some_and(|folder| !folder.is_dir()) {
            bail!("This folder does not exist: {text}");
        }
        self.leave_launcher()?;
        if self.state.journal()?.iter().any(|entry| entry.rel.starts_with(PROGRAM)) { self.purge()?; }
        self.change(|mine| {
            if Path::new(&mine.runner_exe).parent() != folder {
                mine.runner_exe = runners::program_in(Path::new(&text)).map(|program| program.to_string_lossy().into()).unwrap_or_default();
            }
            mine.runner_dir = text;
        })
    }

    /// Use this runner, and let it find the mods.
    pub fn use_runner(&self, program: &Path) -> Result<()> {
        self.set_runner(program.parent())?;
        self.change(|mine| mine.runner_exe = program.to_string_lossy().into())?;
        if self.settings().mods_dir.is_empty() { self.set_mods_folder(Some(&own_folder().join("mods")))?; }
        self.relink()?;
        self.log(&format!("Runner: {}", program.display()));
        Ok(())
    }

    pub fn set_adapter(&self, id: &str) -> Result<()> {
        let adapter = self.adapters.get(id)?;
        let mut profile = self.active_profile()?;
        profile.runner_id.clone_from(&adapter.id);
        self.profiles.save(&profile)?;
        self.change(|mine| (mine.adapter_id, mine.exe_name) = (adapter.id, adapter.executable))?;
        self.log(&format!("Runner adapter: {}", adapter.name));
        Ok(())
    }

    // ------------------------------------------------------------ what a runner keeps
    fn runner_cache(&self) -> Result<PathBuf> {
        let (adapter, game) = (self.adapter()?, self.settings().game());
        if adapter.cache_dir.is_empty() {
            bail!("No shader cache path is configured for {}.", adapter.name);
        }
        let game = game.ok_or_else(|| anyhow!("Select the game folder before managing runner caches."))?;
        let cache = game.join(&adapter.cache_dir);
        if !is_within(&cache, &game) || util::resolve(&cache) == util::resolve(&game) {
            bail!("Runner cache path must be a subdirectory of the game folder.");
        }
        if disk::is_link(&cache) || disk::is_junction(&cache) {
            bail!("Refusing to manage a cache directory that is a symbolic link.");
        }
        Ok(cache)
    }

    pub fn runner_cache_size(&self) -> Result<u64> {
        Ok(disk::walk(self.runner_cache()?).iter().filter(|path| !disk::is_link(path)).filter_map(|path| disk::size(path).ok()).sum())
    }

    pub fn clear_runner_cache(&self) -> Result<u64> {
        let (cache, size) = (self.runner_cache()?, self.runner_cache_size()?);
        for path in if cache.is_dir() { disk::list(&cache)? } else { Vec::new() } {
            if path.is_dir() { disk::remove_tree(&path)? } else { disk::remove(&path)? }       // of a link only the link goes
        }
        self.log(&format!("Cleared {size} bytes from runner cache {}", cache.display()));
        Ok(size)
    }

    /// Once a run: what earlier runs left behind and nothing will use again. Previews and exports of archives, recordings that were never
    /// saved, downloads that were cut off, mods of an install that was stopped, and a map that was half built when Nyxara closed. Only
    /// one Nyxara is open, so whatever is older than this run is no one's. Returns the bytes that are free again.
    pub fn sweep_leftovers(&self, before: Option<SystemTime>) -> u64 {
        let before = before.unwrap_or(*STARTED);
        let places = disk::list(self.paths.tmp()).unwrap_or_default().into_iter().chain([self.paths.root.join("world.new")]);
        places.filter(|place| !disk::is_link(place) && place.metadata().and_then(|about| about.modified()).is_ok_and(|date| date < before)).map(|place| {
            let size = if place.is_dir() { disk::walk(&place).iter().filter_map(|path| disk::size(path).ok()).sum() } else { disk::size(&place).unwrap_or(0) };
            let _ = if place.is_dir() { disk::remove_tree(&place) } else { disk::remove(&place) };
            if place.exists() { 0 } else { size }
        }).sum()
    }

    /// Undo what was cut short, and say what the user has to know.
    pub fn startup_check(&self) -> Result<Vec<String>> {
        let mut notes = Vec::new();
        if let Err(error) = self.mods_back() {
            notes.push(error.to_string());
        }
        self.sweep_aside()?;
        if self.forget_wrong_saves()? {
            notes.push("The folder chosen for save games belongs to Nyxara itself. Save games for each profile is off now.".into());
        }
        let mine = self.settings();
        if !mine.game_dir.is_empty() {
            if self.recover()? {
                notes.push("An interrupted deployment was rolled back.".into());
            }
            let build = self.build();
            if !mine.build_hash.is_empty() && !build.hash.is_empty() && build.hash != mine.build_hash {
                notes.push("The game executable changed (game update?). Script mods are held back until you mark them compatible or re-snapshot the baseline.".into());
            }
        }
        Ok(notes)
    }

    /// Whether a loader is there, going by its files. Nothing when that is not known.
    pub fn loader_state(&self, name: &str) -> Option<bool> {
        let mine = self.settings();
        let (marks, game) = (mine.loaders.get(name).filter(|marks| !marks.is_empty())?, mine.game()?);
        let places = [Some(game), mine.mods()];
        Some(marks.iter().all(|mark| places.iter().flatten().any(|place| place.join(mark).exists())))
    }

    // ------------------------------------------------------------ mods
    pub fn mods(&self) -> Result<Mods> {
        self.state.all_mods()
    }

    pub fn get_mod(&self, id: &str) -> Result<Mod> {
        self.state.get_mod(id)?.ok_or_else(|| anyhow!("No such mod: {id}"))
    }

    /// Install an archive or folder. It is off at first.
    pub fn add_mod(&self, ask: Request) -> Result<Mod> {
        let _only = self.alone();
        self.sync_config_edits()?;
        let adapter = self.adapter()?;
        let (mut one, replaced) = ingestion::ingest(ask, &self.paths, &self.settings(), &self.mods()?, Some(&adapter), &self.state)?;
        one.adapter_id = adapter.id;
        if replaced && one.previous.is_some() { self.keep_config_edits(&mut one)?; }
        self.state.save_mod(&one)?;
        self.log(&format!("{} '{}' v{} ({} files{}{}). Disabled by default.", if replaced { "Updated" } else { "Added" }, one.name, one.version, one.files.len(),
                          if one.has_scripts { ", scripts" } else { "" }, if one.inferred { ", no manifest: inferred" } else { "" }));
        self.active_profile()?;                          // the new mod joins the profile
        Ok(one)
    }

    /// Show a mod the way its own page does: name, author, description and picture. True when something changed.
    pub fn describe(&self, id: &str, page: &Page, url: &str, cover: Option<&Path>) -> Result<bool> {
        let _only = self.alone();
        let Some(before) = self.state.get_mod(id)? else { return Ok(false) };
        let mut one = before.clone();
        for (field, said) in [(&mut one.name, &page.title), (&mut one.author, &page.author), (&mut one.description, &page.summary)] {
            if !said.is_empty() { field.clone_from(said); }
        }
        if !page.category.is_empty() && !one.category_chosen { one.category.clone_from(&page.category); }
        for (key, said) in [("title", page.title.as_str()), ("author", &page.author), ("summary", &page.summary), ("url", url), ("repo", &page.repo)] {
            if !said.is_empty() { one.origin.insert(key.into(), said.into()); }
        }
        one.more.shift_remove("no_page");
        if let Some(cover) = cover.filter(|cover| cover.is_file()) {
            let data = disk::read(cover)?;
            let (name, docs) = (format!("page-{}{}", cut(&sha256(&data), 10), picture_ending(&data)), self.paths.staging().join(id).join("docs"));
            if !docs.join(&name).is_file() { disk::write_in(docs.join(&name), &data)?; }
            if let Some(old) = one.thumbnail.as_ref().filter(|old| old.starts_with("page-") && **old != name) { disk::remove(docs.join(old))?; }
            one.thumbnail = Some(name);
        }
        if one == before {
            return Ok(false);
        }
        self.state.save_mod(&one)?;
        Ok(true)
    }

    /// Make a mod of the user's own files. Without files it starts as an empty Lua script.
    pub fn create_mod(&self, name: &str, files: &[PathBuf], author: &str, about: &str) -> Result<Mod> {
        let name = name.trim();
        if name.is_empty() {
            bail!("Give your mod a name.");
        }
        if self.mods()?.contains_key(&slug(name)) {
            bail!("You already have a mod called {name}.");
        }
        let holder = disk::Box::new(&self.paths.tmp(), "tmp")?;
        let folder = holder.join(slug(name));
        disk::make_dir(&folder)?;
        for source in files {
            let target = folder.join(disk::name(source));
            if source.is_dir() { disk::copy_tree(source, &target)? } else { disk::copy(source, target)? }
        }
        if files.is_empty() {
            disk::write(folder.join("main.lua"), format!("-- {name}\n-- ViceMenu runs this file. Write your script below.\n"))?;
        }
        let origin = [("title", name), ("version", "1.0.0"), ("author", author.trim()), ("summary", about.trim())].into_iter().map(|(key, value)| (key.to_string(), value.into())).collect();
        self.add_mod(Request { origin, ..Request::new(&folder) })
    }

    /// Save a mod as a zip with a mod.json, so that others can install it.
    pub fn export_mod(&self, id: &str, target: &Path) -> Result<()> {
        let (one, folder) = (self.get_mod(id)?, self.paths.files(id));
        let mut about = Map::from_iter([("id".to_string(), Value::from(id))]);
        for (key, value) in [("name", &one.name), ("version", &one.version), ("author", &one.author), ("description", &one.description)] {
            if !value.is_empty() { about.insert(key.into(), value.as_str().into()); }
        }
        if !one.requires.is_empty() { about.insert("requires".into(), json!(one.requires)); }
        let options = zip::write::SimpleFileOptions::default().large_file(true);
        let mut out = zip::ZipWriter::new(std::fs::File::create(target).about(target)?);
        out.start_file("mod.json", options)?;
        out.write_all(serde_json::to_string_pretty(&about)?.as_bytes())?;
        for rel in one.files.keys() {
            out.start_file(rel, options)?;
            std::io::copy(&mut std::fs::File::open(folder.join(rel)).about(folder.join(rel))?, &mut out)?;
        }
        out.finish()?;
        Ok(())
    }

    /// Carry settings the user changed over to the new version of a mod.
    fn keep_config_edits(&self, one: &mut Mod) -> Result<()> {
        let (old, new) = (self.paths.previous().join(&one.id), self.paths.staging().join(&one.id));
        let edited: Vec<String> = one.previous.iter().flat_map(|before| &before.files).filter(|(_, file)| file.user_edited).map(|(rel, _)| rel.clone()).collect();
        for rel in edited {
            let (mine, fresh, original) = (old.join("files").join(&rel), new.join("files").join(&rel), old.join("original").join(&rel));
            if !one.files.contains_key(&rel) || !mine.is_file() {
                continue;
            }
            let (default, edited) = (disk::read(&fresh)?, disk::read(&mine)?);
            let base = if original.is_file() { disk::read(&original)? } else { default.clone() };
            if edited == base {
                continue;                                // opened but never changed
            }
            let mut result = edited.clone();
            if base != default && can_merge(&rel) {      // the mod's author changed this file as well
                match merge_files(&rel, &[("new version", &default), ("your changes", &edited)], Some(&base)) {
                    Ok(merged) => result = merged.data,
                    Err(_) => self.warn(&format!("Kept your own {rel}; it could not be combined with the new one.")),
                }
            }
            disk::write_in(new.join("original").join(&rel), &default)?;
            disk::write(&fresh, &result)?;
            if let Some(file) = one.files.get_mut(&rel) {
                (file.sha, file.hash_algorithm, file.size, file.user_edited) = (sha256(&result), "sha256".into(), result.len() as u64, true);
            }
            self.log(&format!("Kept your changes to {}/{rel}", one.id));
        }
        Ok(())
    }

    pub fn can_go_back(&self, one: &Mod) -> bool {
        one.previous.is_some() && self.paths.previous().join(&one.id).join("files").is_dir()
    }

    /// Swap a mod with the version that was installed before its last update.
    pub fn go_back(&self, id: &str) -> Result<()> {
        let _only = self.alone();
        self.sync_config_edits()?;
        let mut current = self.get_mod(id)?;
        let Some(mut before) = current.previous.take().filter(|_| self.paths.previous().join(id).join("files").is_dir()) else {
            bail!("There is no earlier version of this mod to go back to.");
        };
        let (live, kept) = (self.paths.staging().join(id), self.paths.previous().join(id));
        let spare = self.paths.previous().join(format!("{id}.swap"));
        disk::remove_tree(&spare)?;
        disk::rename(&live, &spare)?;
        if let Err(error) = disk::rename(&kept, &live) {
            disk::rename(&spare, &live)?;
            return Err(error);
        }
        disk::rename(&spare, &kept)?;
        before.previous = Some(Box::new(current));
        self.state.save_mod(&before)?;
        self.log(&format!("{} is back to version {}. Deploy to apply it.", before.name, before.version));
        Ok(())
    }

    /// Change what is noted about a mod.
    pub fn edit_mod(&self, id: &str, how: impl FnOnce(&mut Mod)) -> Result<()> {
        let mut one = self.get_mod(id)?;
        how(&mut one);
        self.state.save_mod(&one)
    }

    pub fn remove_mod(&self, id: &str) -> Result<()> {
        let _only = self.alone();
        self.get_mod(id)?;
        if self.state.journal()?.iter().any(|entry| entry.mod_id == id) {
            bail!("This mod is currently deployed: purge first.");
        }
        for folder in [self.paths.staging(), self.paths.previous()] {
            let _ = disk::remove_tree(folder.join(id));
        }
        self.state.delete_mod(id)?;
        self.profiles.remove_mod_everywhere(id)?;
        self.log(&format!("Removed {id}"));
        Ok(())
    }

    /// The user says that this mod works with the game as it is now.
    pub fn mark_compatible(&self, id: &str) -> Result<()> {
        let hash = self.build().hash;
        self.edit_mod(id, |one| if !hash.is_empty() && !one.compatible_builds.contains(&hash) { one.compatible_builds.push(hash.clone()) })?;
        self.log(&format!("{id} marked compatible with build {}", cut(&hash, 12)));
        Ok(())
    }

    pub fn set_category(&self, id: &str, category: &str) -> Result<()> {
        if !CATEGORIES.contains(&category) {
            bail!("Unknown category '{category}'");
        }
        self.edit_mod(id, |one| (one.category, one.category_chosen) = (category.into(), true))
    }

    // ------------------------------------------------------------ settings files of mods
    /// Prepare a settings file in the library for editing. Only files opened this way may change after the installation; any other file
    /// that is different is still refused as corrupt.
    pub fn begin_config_edit(&self, id: &str, rel: &str) -> Result<PathBuf> {
        let mut one = self.get_mod(id)?;
        let Some(file) = one.files.get_mut(rel).filter(|file| file.kind == "config") else { bail!("{rel} is not a config file of {id}") };
        let path = self.paths.files(id).join(rel);
        if nyxara_manager::windows::names_of(&path) > 1 {         // a hard link shares its data with the file that is in use
            let copy = path.with_file_name(format!("{}.edit", disk::name(&path)));
            disk::copy(&path, &copy)?;
            util::replace_with(&copy, &path)?;
        }
        let original = self.paths.staging().join(id).join("original").join(rel);
        if !original.exists() { disk::copy(&path, &original)?; }     // lets an update tell the user's changes from the author's
        file.user_edited = true;
        self.state.save_mod(&one)?;
        Ok(path)
    }

    /// Note what the user changed in files that were opened through Nyxara.
    pub fn sync_config_edits(&self) -> Result<Vec<String>> {
        let _only = self.alone();
        let mut changed = Vec::new();
        for mut one in self.mods()?.into_values().filter(|one| one.files.values().any(|file| file.user_edited)) {
            let (before, folder) = (changed.len(), self.paths.files(&one.id));
            for (rel, file) in one.files.iter_mut().filter(|(rel, file)| file.user_edited && folder.join(rel).is_file()) {
                let sha = sha256_file(folder.join(rel))?;
                if sha != file.sha {
                    (file.sha, file.hash_algorithm, file.size) = (sha, "sha256".into(), disk::size(folder.join(rel))?);
                    changed.push(format!("{}/{rel}", one.id));
                }
            }
            if changed.len() > before { self.state.save_mod(&one)?; }
        }
        for name in &changed {
            self.log(&format!("Saved your changes to {name}. Deploy to apply them."));
        }
        Ok(changed)
    }

    // ------------------------------------------------------------ profiles and order
    pub fn active_profile(&self) -> Result<Profile> {
        let mine = self.settings();
        let profile = self.profiles.load_with(&mine.active_profile, &self.mods()?)?;
        self.profiles.save(&profile)?;
        if profile.runner_id != mine.adapter_id {
            let adapter = self.adapters.get(&profile.runner_id)?;
            self.change(|mine| (mine.adapter_id, mine.exe_name) = (adapter.id, adapter.executable))?;
        }
        Ok(profile)
    }

    /// Change the profile that is in use.
    pub fn edit_profile(&self, how: impl FnOnce(&mut Profile)) -> Result<()> {
        let mut profile = self.active_profile()?;
        how(&mut profile);
        self.profiles.save(&profile)
    }

    pub fn set_enabled(&self, id: &str, on: bool) -> Result<()> {
        self.edit_profile(|profile| profile.set_enabled(id, on))
    }

    pub fn auto_sort(&self) -> Result<()> {
        let sorted = resolver::auto_sort(&self.mods()?, &self.active_profile()?.mods)?;
        self.edit_profile(|profile| profile.mods = sorted)
    }

    pub fn resolve(&self) -> Result<Resolution> {
        self.resolve_in(&self.settings().active_profile, &self.mods()?)
    }

    pub fn resolve_in(&self, profile: &str, mods: &Mods) -> Result<Resolution> {
        let profile = self.profiles.load_with(profile, mods)?;
        Ok(resolver::resolve(mods, &profile.mods, &self.settings(), &self.build(), |name| self.loader_state(name)))
    }

    /// Whether Nyxara runs from this folder, from one inside it or from the one around it. The save games of a launcher that lies beside
    /// Nyxara are the launcher's.
    fn is_own_folder(&self, folder: &Path) -> bool {
        let (mine, program) = (self.settings(), config::program_dir());
        let launcher = mine.runner().or_else(|| Path::new(&mine.runner_exe).parent().map(Path::to_path_buf)).filter(|folder| !folder.as_os_str().is_empty());
        is_within(&program, folder) || is_within(folder, &program) && !launcher.is_some_and(|launcher| is_within(folder, launcher))
    }

    /// The folder where the game keeps its save games, if it can be that one.
    pub fn check_saves(&self, folder: &Path) -> Result<PathBuf> {
        if self.is_own_folder(folder) {
            bail!("This is Nyxara's own folder. Choose the folder where the game keeps its save games. Nyxara makes the copies for each profile by itself.");
        }
        let mine = self.settings();
        let beside = Path::new(&mine.runner_exe).parent().map(Path::to_path_buf).unwrap_or_default();
        saves::check_folder(folder, &[self.paths.root.clone(), mine.game().unwrap_or_default(), self.paths.staging(), mine.mods().unwrap_or_default()],
                            &[mine.runner().unwrap_or_default(), beside, PathBuf::from(&mine.vise_dir)])
    }

    pub fn choose_saves(&self, folder: &Path) -> Result<()> {
        let _only = self.alone();
        let folder = self.check_saves(folder)?;
        if disk::walk(&folder).is_empty() {
            bail!("There are no save games in this folder. Choose the folder where the game keeps its save games.");
        }
        self.change(|mine| (mine.saves_dir, mine.separate_saves) = (folder.to_string_lossy().into(), true))
    }

    /// Earlier versions took the folder of Nyxara itself for the save games. Every switch then stored a copy of the program, and could not
    /// put it back over the running one. What was stored is kept apart, so that it never gets among real save games.
    fn forget_wrong_saves(&self) -> Result<bool> {
        let _only = self.alone();
        let chosen = self.settings().saves_dir.clone();
        if chosen.is_empty() || !self.is_own_folder(Path::new(&chosen)) {
            return Ok(false);
        }
        let stored = self.paths.saves();
        // in use: tried again at the next start
        let apart = !stored.is_dir() || disk::rename(&stored, self.paths.root.join(format!("saves_not_used_{}", util::now("%Y%m%d_%H%M%S")))).is_ok();
        self.change(|mine| {
            mine.separate_saves = false;
            if apart { mine.saves_dir.clear(); }
        })?;
        Ok(true)
    }

    /// Change the profile. Everything that can fail is checked before anything is changed.
    pub fn switch_profile(&self, name: &str) -> Result<()> {
        let _only = self.alone();
        let (mine, profile) = (self.settings(), self.profiles.load_with(name, &self.mods()?)?);
        let adapter = self.adapters.get(if profile.runner_id.is_empty() { &mine.adapter_id } else { &profile.runner_id })?;
        if mine.separate_saves && !mine.saves_dir.is_empty() {
            let live = self.check_saves(Path::new(&mine.saves_dir))?;
            if SaveStore::new(self.paths.saves()).switch(&live, &mine.active_profile, name)? {
                self.log(&format!("Loaded the save games of profile '{name}'"));
            }
        }
        self.change(|mine| (mine.active_profile, mine.adapter_id, mine.exe_name) = (name.into(), adapter.id, adapter.executable))?;
        self.profiles.save(&profile)
    }

    // ------------------------------------------------------------ files that several mods change
    /// How a file of the game looks without mods, if there is one.
    fn original(&self, rel: &str) -> Result<Option<Vec<u8>>> {
        let path = match self.state.journal()?.into_iter().find(|entry| entry.rel.eq_ignore_ascii_case(rel)) {
            Some(entry) => entry.backup.map(|backup| self.paths.backups().join(backup)),
            None => self.settings().game().map(|game| game.join(rel)),
        };
        path.filter(|path| path.is_file()).map(disk::read).transpose()
    }

    /// Mod, fingerprint and contents of every mod that brings this file, in load order.
    fn versions(&self, key: &str, res: &Resolution, mods: &Mods) -> Result<Vec<(String, String, Vec<u8>)>> {
        res.conflicts.get(key).into_iter().flatten().map(|id| {
            let rel = mods[id].file_like(key).ok_or_else(|| anyhow!("{id} has no file {key}"))?;
            Ok((id.clone(), mods[id].files[rel].sha.clone(), disk::read(self.paths.files(id).join(rel))?))
        }).collect()
    }

    pub fn preview_merge(&self, key: &str, res: &Resolution, mods: &Mods) -> Result<Merged> {
        let versions = self.versions(key, res, mods)?;
        let base = self.original(res.rels.get(key).map_or(key, String::as_str))?;
        let mark = versions.iter().map(|(_, _, data)| sha256(data)).chain(base.as_ref().map(sha256)).fold(key.to_string(), |all, one| all + "\n" + &one);
        if let Some(known) = self.combined.lock().get(&mark) {
            return Ok(known.clone());
        }
        let named: Vec<(&str, &[u8])> = versions.iter().map(|(id, _, data)| (mods[id].name.as_str(), data.as_slice())).collect();
        let merged = merge_files(key, &named, base.as_deref())?;
        let mut known = self.combined.lock();
        if known.len() > 200 { known.clear(); }
        known.insert(mark, merged.clone());
        Ok(merged)
    }

    pub fn set_merge(&self, key: &str, on: bool) -> Result<()> {
        if on { self.preview_merge(key, &self.resolve()?, &self.mods()?)?; }       // says when these files cannot be combined
        self.edit_profile(|profile| {
            profile.merges.retain(|rel| rel != key);
            if on { profile.merges.push(key.into()); }
        })
    }

    pub fn differences(&self, key: &str, res: &Resolution, mods: &Mods) -> Result<Differences> {
        let versions = self.versions(key, res, mods)?;
        let texts: Vec<&str> = versions.iter().filter_map(|(_, _, data)| picks::text_of(data)).collect();
        let rows = if let ([one, two], 2) = (&texts[..], versions.len()) { picks::rows(one, two) } else { None };
        let mut sha: Vec<&str> = versions.iter().map(|(_, sha, _)| sha.as_str()).collect();
        sha.sort();
        let saved = self.active_profile()?.picks.remove(key).filter(|saved| rows.as_ref().is_some_and(|rows| saved.sha == sha && saved.picked.len() == rows.len()));
        // what happens without a choice: the later mod wins
        let picked = saved.as_ref().map_or_else(|| vec![true; rows.as_ref().map_or(0, Vec::len)], |saved| saved.picked.iter().map(|id| *id == versions[1].0).collect());
        Ok(Differences { mods: versions.into_iter().map(|(id, _, _)| id).collect(), rows, picked, saved: saved.is_some() })
    }

    /// Remember, for each difference, whether the later mod's version is used. Nothing forgets the choice.
    pub fn set_picks(&self, key: &str, picked: Option<&[bool]>) -> Result<()> {
        let pick = picked.map(|picked| {
            let (res, mods) = (self.resolve()?, self.mods()?);
            let about = self.differences(key, &res, &mods)?;
            if about.rows.is_none_or(|rows| rows.len() != picked.len()) {
                bail!("These files changed in the meantime. Open the conflict again.");
            }
            let mut sha: Vec<String> = self.versions(key, &res, &mods)?.into_iter().map(|(_, sha, _)| sha).collect();
            sha.sort();
            Ok(Pick { sha, picked: picked.iter().map(|&later| about.mods[usize::from(later)].clone()).collect() })
        }).transpose()?;
        self.edit_profile(|profile| match pick {
            None => { profile.picks.remove(key); }
            Some(pick) => {
                profile.picks.insert(key.into(), pick);
                profile.merges.retain(|rel| rel != key);
            }
        })
    }

    /// The files that are put together from several mods: {file: where the result lies, and its fingerprint}.
    pub(crate) fn merged_files(&self, res: &Resolution, mods: &Mods) -> Result<HashMap<String, (PathBuf, String)>> {
        let (mut result, profile) = (HashMap::new(), self.profiles.load(&self.settings().active_profile)?);
        let wanted: HashSet<&String> = profile.merges.iter().chain(profile.picks.keys()).filter(|key| res.conflicts.contains_key(*key)).collect();
        for key in wanted {
            let (rel, versions) = (&res.rels[key], self.versions(key, res, mods)?);
            if let Some((id, ..)) = versions.iter().find(|(_, sha, data)| sha256(data) != *sha) {
                bail!("Staged file is corrupt or changed since install: {id}/{rel}");       // never from a damaged file
            }
            let data = if profile.picks.contains_key(key) {
                let about = self.differences(key, res, mods)?;
                if !about.saved {                        // one of the mods was updated: the load order decides again
                    self.warn(&format!("{rel} changed since you chose. Choose again on the Conflicts page."));
                    continue;
                }
                let texts: Vec<&str> = versions.iter().filter_map(|(_, _, data)| picks::text_of(data)).collect();
                picks::combine(texts[0], texts[1], &about.picked).into_bytes()
            } else {
                self.preview_merge(key, res, mods).map_err(|error| anyhow!("Could not combine {rel}: {error}"))?.data
            };
            let path = self.paths.merged().join(rel);
            if !path.is_file() || disk::read(&path)? != data {
                let fresh = path.with_file_name(format!("{}.new", disk::name(&path)));      // replaced, so old links keep their data
                disk::write_in(&fresh, &data)?;
                util::replace_with(&fresh, &path)?;
            }
            result.insert(key.clone(), (path, sha256(&data)));
        }
        Ok(result)
    }

    // ------------------------------------------------------------ new versions
    fn seen_file(&self) -> PathBuf {
        self.paths.root.join("updates_seen.json")
    }

    /// This mod was just installed, so what its source shows now is the version it has.
    pub fn forget_update_mark(&self, id: &str) -> Result<()> {
        let mut seen: IndexMap<String, Value> = read_json(self.seen_file()).unwrap_or_default();
        let count = seen.len();
        seen.retain(|key, _| key != id && key.strip_suffix("#file") != Some(id));
        if seen.len() != count { write_json(self.seen_file(), &seen)?; }
        Ok(())
    }

    pub fn check_mod_updates(&self, pages: &HashMap<String, Shown>) -> Result<Vec<Update>> {
        let kept: IndexMap<String, Value> = read_json(self.seen_file()).unwrap_or_default();
        let mut seen: Seen = kept.into_iter().filter_map(|(id, mark)| Some((id, serde_json::from_value(mark).ok()?))).collect();
        let found = library::check_updates(&self.mods()?, pages, &mut seen, downloads::releases);
        write_json(self.seen_file(), &seen)?;
        Ok(found)
    }

    /// Move the library to another folder or drive.
    pub fn move_staging(&self, target: &Path) -> Result<()> {
        let _only = self.alone();
        let source = self.paths.staging();
        if !self.state.journal()?.is_empty() {
            bail!("Purge your mods before moving the library.");
        }
        if !target.is_dir() || !disk::is_empty(target) {
            bail!("Choose an empty folder for your mod library.");
        }
        if is_within(target, &source) || self.settings().game().is_some_and(|game| is_within(target, game)) {
            bail!("The library cannot be inside the game folder or the current library.");
        }
        let names = |root: &Path| disk::walk(root).iter().map(|path| (disk::below(path, root), disk::size(path).unwrap_or(0))).collect::<Vec<_>>();
        disk::copy_tree(&source, target)?;
        if names(&source) != names(target) {
            bail!("Not every file was copied, so the old library is still in use.");
        }
        self.change(|mine| mine.staging_dir = target.to_string_lossy().into())?;
        self.paths.set_staging(target.into());
        let _ = disk::remove_tree(&source);
        self.log(&format!("Mod library moved to {}", target.display()));
        Ok(())
    }

    // ------------------------------------------------------------ versions of the game
    pub fn vault(&self) -> Vault {
        Vault::new(self.paths.vault(), self.settings().exe_backups.max(1) as usize)
    }

    fn game_program(&self) -> Result<PathBuf> {
        let mine = self.settings();
        mine.game().map(|game| game.join(&mine.exe_name)).filter(|path| path.is_file()).ok_or_else(|| anyhow!("Choose your game folder first."))
    }

    pub fn backup_exe(&self) -> Result<bool> {
        let (program, build) = (self.game_program()?, self.build());
        let stored = self.vault().store(&program, &build.hash, &build.version)?;
        if stored { self.log(&format!("Backed up game build {}", cut(&build.hash, 12))); }
        Ok(stored)
    }

    pub fn restore_exe(&self, digest: &str) -> Result<()> {
        self.backup_exe()?;                              // the current one can be brought back too
        let saved = self.vault().restore(digest, &self.game_program()?)?;
        self.log(&format!("Restored game build {}", cut(&saved.hash, 12)));
        Ok(())
    }

    /// What the logs and Windows say about the last crash.
    pub fn diagnose(&self, tail: &[String]) -> Result<Diagnosis> {
        let mine = self.settings();
        let mut logs = diagnosis::read_logs(mine.game().as_deref(), &mine.log_globs);
        logs.extend(diagnosis::read_logs(mine.mods().as_deref(), &mine.log_globs));
        let events = diagnosis::windows_crash_events(&mine.exe_name).unwrap_or_else(|error| vec![format!("Windows error reports could not be read: {error}")]);
        let lines: Vec<&str> = if tail.is_empty() { logs.values().flatten().map(String::as_str).collect() } else { tail.iter().map(String::as_str).collect() };
        let culprit = diagnosis::last_mentioned_mod(lines.into_iter(), &self.mods()?, &self.resolve()?.order);
        Ok(Diagnosis { logs, events, culprit })
    }

    /// Name of the mod that the log mentioned last. A lead, not proof.
    pub fn last_loaded(&self, lines: &[String]) -> Result<String> {
        let mods = self.mods()?;
        Ok(diagnosis::last_mentioned_mod(lines.iter().map(String::as_str), &mods, &self.resolve()?.order).map(|lead| mods[&lead.id].name.clone()).unwrap_or_default())
    }

    // ------------------------------------------------------------ mods into the game
    /// Put the mods that are on where the launcher finds them, and take out what is off.
    pub fn deploy(&self, force: bool) -> Result<Vec<Item>> {
        let _only = self.alone();
        self.relink()?;                                  // settings that were changed beside the launcher count too
        self.sync_config_edits()?;
        let risks = self.risk_report()?;
        let blocked: Vec<String> = risks.iter().filter(|one| ["Blocked", "Modified since scan", "Missing file"].contains(&one.verdict.badge.as_str())).map(|one| format!("{}/{}: {}", one.id, one.file, one.verdict.badge)).collect();
        if !blocked.is_empty() {
            bail!("Security checks blocked deployment:\n{}", blocked.join("\n"));
        }
        for one in risks.iter().filter(|one| !["Verified", "Unverified Script", "Unverified Binary"].contains(&one.verdict.badge.as_str())) {
            self.warn(&format!("Risk scan {}/{}: {} {}", one.id, one.file, one.verdict.badge, one.verdict.details));
        }
        self.mods_back()?;
        self.find_vise()?;
        let (before, vise): (Option<Setup>, _) = (self.state.note("setup"), self.settings().vise_dir.clone());
        let done = self.put_in_place(&self.resolve()?, &self.mods()?, force).and_then(|plan| {
            self.find_vise()?;
            // VISE has just been installed: mods that waited for it go there now
            if self.settings().vise_dir != vise { self.put_in_place(&self.resolve()?, &self.mods()?, force) } else { Ok(plan) }
        });
        let linked = self.relink();
        let plan = done?;
        linked?;
        let now = Setup { profile: self.settings().active_profile.clone(), mods: self.active_profile()?.mods };
        if before.as_ref() != Some(&now) {
            self.state.set_note("setup_before", &before)?;
            self.state.set_note("setup", &now)?;
        }
        Ok(plan)
    }

    fn setup_before(&self) -> Option<Setup> {
        self.state.note::<Setup>("setup_before").filter(|before| self.profiles.names().contains(&before.profile))
    }

    pub fn can_undo_deploy(&self) -> bool {
        self.setup_before().is_some()
    }

    /// Switch back to the mods and order of the deploy before the last one.
    pub fn undo_deploy(&self) -> Result<Vec<Item>> {
        let _only = self.alone();
        let before = self.setup_before().ok_or_else(|| anyhow!("There is no earlier setup to go back to."))?;
        if before.profile != self.settings().active_profile { self.switch_profile(&before.profile)?; }
        let mods = self.mods()?;
        self.edit_profile(|profile| {
            profile.mods = before.mods.into_iter().filter(|entry| mods.contains_key(&entry.id)).collect();
            let new: Vec<Listed> = mods.keys().filter(|id| !profile.mods.iter().any(|entry| entry.id == **id)).map(|id| Listed { id: id.clone(), enabled: false }).collect();
            profile.mods.extend(new);
        })?;
        self.deploy(false)
    }

    /// Put the mods that are on into the game. Returns why that has to wait, or nothing when it is done.
    pub fn install_into_game(&self) -> Result<String> {
        let _only = self.alone();
        if !self.can_place() {
            return Ok("It goes into your launcher as soon as you choose its folder.".into());
        }
        if let Some(issue) = self.resolve()?.errors().next() {
            let name = self.mods()?.get(&issue.id).map_or(issue.id.clone(), |one| one.name.clone());
            return Ok(format!("Not in the game yet: {name} {}.", issue.message));
        }
        self.deploy(false)?;
        Ok(String::new())
    }

    /// What the next deploy would change.
    pub fn pending_changes(&self, res: &Resolution, mods: &Mods) -> Result<Vec<Change>> {
        let plan = self.plan(res, mods)?;
        let wanted: IndexMap<String, &Item> = plan.iter().filter(|item| !item.action.waits()).map(|item| (item.rel.to_lowercase(), item)).collect();
        let journal = self.state.journal()?;
        let current: IndexMap<String, _> = journal.iter().filter(|entry| entry.status == "done").map(|entry| (entry.rel.to_lowercase(), entry)).collect();
        let change = |action, rel: &str, id: &str| Change { action, rel: rel.into(), id: id.into() };
        let mut changes: Vec<Change> = wanted.iter().filter_map(|(spot, item)| match current.get(spot) {
            None => Some(change("ADD", &item.rel, &item.id)),
            Some(entry) => (entry.sha != item.sha || entry.hash_algorithm != item.hash_algorithm || entry.mod_id != item.id).then(|| change("UPDATE", &item.rel, &item.id)),
        }).collect();
        changes.extend(current.iter().filter(|(spot, _)| !wanted.contains_key(*spot)).map(|(_, entry)| change("REMOVE", &entry.rel, &entry.mod_id)));
        Ok(changes)
    }

    /// Everything a deploy would do, step by step.
    pub fn deployment_preview(&self) -> Result<Vec<Operation>> {
        if !self.settings().game().is_some_and(|game| game.is_dir()) {
            bail!("Game folder is not set or does not exist.");
        }
        let (res, mods, mut steps) = (self.resolve()?, self.mods()?, Vec::new());
        let shown = |path: PathBuf| path.to_string_lossy().into_owned();
        for entry in self.state.journal()?.into_iter().rev() {
            steps.push(Operation {
                action: if entry.backup.is_some() { "RESTORE BACKUP" } else { "DELETE DEPLOYED FILE" }.into(), source: entry.backup.map(|backup| shown(self.paths.backups().join(backup))).unwrap_or_default(),
                destination: shown(self.place(&entry.rel)?), rel: entry.rel, id: entry.mod_id,
            });
        }
        let how = if self.settings().link_mode == "copy" { "COPY" } else { "LINK (copy fallback)" };
        for item in self.plan(&res, &mods)? {
            let action = match item.action {
                Action::New => how.into(),
                Action::Overwrite => format!("BACKUP + {how}"),
                Action::Held => "HOLD (build safety)".into(),
                Action::RefusedExe => "REFUSE (game executable)".into(),
                Action::NoRunner => "WAIT (launcher not known)".into(),
                Action::Taken => "SKIP (place taken)".into(),
                Action::Overridden => "SKIP (another mod wins)".into(),
                Action::GameFile => "SKIP (would change the game folder)".into(),
            };
            let nowhere = matches!(item.action, Action::NoRunner | Action::GameFile);
            steps.push(Operation {
                action, source: shown(item.source.unwrap_or_else(|| self.paths.files(&item.id).join(&item.file))),
                destination: if nowhere { String::new() } else { self.place(&item.rel).map(shown).unwrap_or_default() }, rel: item.rel, id: item.id,
            });
        }
        Ok(steps)
    }

    /// Look at the programs and scripts of the mods that are on, without running them.
    pub fn risk_report(&self) -> Result<Vec<Risk>> {
        let (registry, mods, mut report) = (HashRegistry::open(&self.paths.known_hashes())?, self.mods()?, Vec::new());
        for id in &self.resolve()?.order {
            for (rel, file) in mods[id].files.iter().filter(|(rel, _)| runs(&disk::ending(rel))) {
                let path = self.paths.files(id).join(rel);
                let verdict = if !path.is_file() {
                    Verdict::new("Missing file", "Staged file is missing")
                } else {
                    let sha = sha256_file(&path)?;
                    if sha == file.sha { assess_file(&path, Some(&sha), &registry)? } else { Verdict::new("Modified since scan", "SHA-256 differs from the ingest-time hash") }
                };
                report.push(Risk { id: id.clone(), file: rel.clone(), verdict });
            }
        }
        Ok(report)
    }

    /// The mods folder has changed without a deploy, for example by an archive mod.
    pub fn relink(&self) -> Result<()> {
        let _only = self.alone();
        self.sync_links(true).map(|_| ())
    }

    /// Take every mod out of the game.
    pub fn purge(&self) -> Result<usize> {
        let _only = self.alone();
        let done = self.take_all_out();
        self.relink()?;
        done
    }

    /// Note how the clean game looks, and keep a copy of its program.
    pub fn baseline(&self) -> Result<usize> {
        let count = self.snapshot_baseline()?;
        if !self.build().hash.is_empty() { self.backup_exe()?; }
        Ok(count)
    }

    // ------------------------------------------------------------ the game
    /// Start the game with the mods that are on. What is on in the library is put in place first.
    pub fn launch(self: &Arc<Self>, extra: &[String], on_log: impl Fn(&str) + Send + Sync + 'static, on_end: impl FnOnce(End) + Send + 'static) -> Result<Arc<Session>> {
        {
            let _only = self.alone();
            self.mods_back()?;
            if self.can_place() && (!self.pending_changes(&self.resolve()?, &self.mods()?)?.is_empty() || self.integrity()?.iter().any(|(_, why)| *why == "missing")) {
                self.deploy(false)?;
            }
        }
        let (mine, profile) = (self.settings(), self.active_profile()?);
        let own = profile.launch_args.unwrap_or_else(|| mine.launch_args.clone());
        let flags = LAUNCH_FLAGS.iter().filter(|(name, _)| mine.launch_flags.iter().any(|flag| flag == name)).map(|(_, flag)| flag.to_string());
        let arguments: Vec<String> = own.into_iter().chain(self.adapter()?.launch_args).chain(flags).chain(extra.iter().cloned()).collect();
        self.start_session(&arguments, false, Box::new(on_log), Box::new(on_end))
    }

    /// Hide every mod by renaming: the whole mods folder, and Nyxara's own DLLs beside the runner. Links go. Nothing is copied.
    pub(crate) fn mods_aside(&self) -> Result<()> {
        self.mods_back()?;
        self.sync_links(false)?;
        let mut moves: Vec<(PathBuf, PathBuf)> = Vec::new();
        let renamed = |path: PathBuf, mark: &str| { let new = path.with_file_name(format!("{}{mark}", disk::name(&path))); (path, new) };
        moves.extend(self.settings().mods().filter(|mods| mods.is_dir()).map(|mods| renamed(mods, " (off)")));
        for entry in self.state.journal()?.iter().filter(|entry| entry.rel.starts_with(PROGRAM) && disk::ending(&entry.rel) == ".dll") {
            moves.push(renamed(self.place(&entry.rel)?, ".off"));
        }
        write_json(self.paths.set_aside(), &moves)?;     // written first, so a crash cannot lose them
        if moves.iter().filter(|(old, _)| old.exists()).try_for_each(|(old, new)| std::fs::rename(old, new)).is_err() {
            self.mods_back()?;
            bail!("Your mods could not be switched off, because a program still uses them. Close the game and its launcher, then try again.");
        }
        Ok(())
    }

    /// Undo `mods_aside`. Also runs at the next start, in case Nyxara was closed while the game ran.
    pub fn mods_back(&self) -> Result<bool> {
        let _only = self.alone();
        let moves: Vec<(PathBuf, PathBuf)> = read_json(self.paths.set_aside()).unwrap_or_default();
        for (old, new) in moves.iter().filter(|(_, new)| new.exists()) {
            let _ = std::fs::remove_dir(old);            // the runner made an empty one in the meantime
            if old.exists() {
                bail!("Your mods are in {}, and {} exists as well. Move what you need into one of them.", new.display(), old.display());
            }
            disk::rename(new, old)?;
        }
        disk::remove(self.paths.set_aside())?;
        if !moves.is_empty() { self.relink()?; }
        Ok(!moves.is_empty())
    }

    /// Loaders and plugins that Nyxara did not install and that would still bring mods in.
    fn leftovers(&self) -> Result<Vec<String>> {
        let (mine, clean) = (self.settings(), self.state.baseline()?.iter().map(|one| one.rel.to_lowercase()).collect::<HashSet<_>>());
        let mut found: Vec<String> = find_frameworks(mine.game().as_deref()).into_iter().map(|one| one.file).filter(|file| disk::ending(file) == ".asi" || !clean.contains(&file.to_lowercase())).collect();
        if mine.mods_dir.is_empty() && self.archives_in_use() {
            found.push("archive mods (remove them in the RPF Manager)".into());
        }
        Ok(found)
    }

    /// Start the game without any mod, and refuse if a loader would still bring some in.
    pub fn launch_clean(self: &Arc<Self>, on_log: impl Fn(&str) + Send + Sync + 'static, on_end: impl FnOnce(End) + Send + 'static) -> Result<Arc<Session>> {
        let _only = self.alone();
        self.mods_back()?;
        if self.state.journal()?.iter().any(|entry| !outside(&entry.rel)) {
            self.purge()?;                               // these replaced files of the game, so the originals have to return
        }
        let left = self.leftovers()?;
        if !left.is_empty() {
            bail!("These files were not installed by Nyxara and can still load mods: {}. Remove them to start the game clean.", left.join(", "));
        }
        self.mods_aside()?;
        let started = self.adapter().and_then(|adapter| self.start_session(&adapter.launch_args, true, Box::new(on_log), Box::new(on_end)));
        if started.is_err() { self.mods_back()?; }
        started
    }
}
