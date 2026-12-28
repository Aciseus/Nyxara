//! Mods that somebody put into the game or mods folder without Nyxara: whether they can work there, and how to take them over.

use nyxara_core::error::{bail, Result};
use nyxara_manager::deployer::MODS;
use nyxara_manager::disk;
use nyxara_manager::downloads::ARCHIVES;
use nyxara_manager::ingestion::Request;
use nyxara_manager::library::is_hook;
use nyxara_manager::manager::Manager;
use nyxara_manager::records::Mod;
use nyxara_manager::trust::needed_dlls;
use nyxara_manager::util::{self, human_size, slug};
use parking_lot::Mutex;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub const LOADER: &str = "nyxara_mods.dll";
const PLUGINS: [&str; 2] = [".asi", ".dll"];

/// Names of the DLLs that other files in this folder cannot start without.
pub fn needed_in(folder: &Path) -> HashSet<String> {
    static KNOWN: LazyLock<Mutex<HashMap<(PathBuf, u64, i64), Vec<String>>>> = LazyLock::new(Default::default);
    let mut needed = HashSet::new();
    for path in disk::list(folder).unwrap_or_default().into_iter().filter(|path| PLUGINS.contains(&disk::ending(path).as_str())) {
        let Ok(about) = disk::about(&path) else { continue };
        let (own, key) = (disk::name(&path).to_lowercase(), (path.clone(), about.len(), disk::changed(&about)));
        let known = KNOWN.lock().get(&key).cloned();
        let names = known.unwrap_or_else(|| {
            let names = needed_dlls(&path).unwrap_or_default();
            KNOWN.lock().insert(key, names.clone());
            names
        });
        needed.extend(names.into_iter().filter(|name| *name != own));
    }
    needed
}

/// Whether this DLL is a part of other mods instead of a mod.
pub fn is_library(path: &Path, needed: &HashSet<String>) -> bool {
    // parts that plugins bring along, and that are never a mod of their own
    let part = pattern!(r"(?i)^(lib)?(ggml([-_.].*)?|llama|mtmd|whisper|onnxruntime.*|directml|cublas.*|cudart.*|cudnn.*|openvino.*|tbb\d*|lua5\d|luajit|minhook.*|sdl[23].*|glfw3|glew32|openal32|soft_oal|bass.*|fmod.*|avcodec.*|avformat.*|avutil.*|swresample.*|swscale.*|sqlite3|zlib\d*|zstd|lz4|brotli.*|curl.*|ssl.*|crypto.*|libcrypto.*|libssl.*|websockets|discord_game_sdk|discord-rpc|steam_api64|python3\d*|vcruntime.*|msvcp.*|concrt.*|vcomp.*|ucrtbase|d3dcompiler_47|dxcompiler|dxil|imgui.*|tracy.*|nvngx_.*|sl\..*|libxe.*|amd_fidelityfx.*|ffx_.*|espeak.*|piper.*|portaudio.*|sentencepiece.*|tokenizers.*)(-?x64|64)?\.dll$");
    let name = disk::name(path);
    disk::ending(path) == ".dll" && !is_hook(&name) && (needed.contains(&name.to_lowercase()) || part.is_match(&name))
}

/// Why Windows could not load this .dll or .asi; empty when it looks sound. Nothing is run.
pub fn plugin_problem(path: &Path) -> Result<&'static str> {
    const NONE: &str = "This is not a Windows plugin. The download may have gone wrong.";
    let (size, head) = (disk::size(path)?, disk::head(path, 1 << 16)?);
    let number = |at: usize, bytes: usize| head.get(at..at + bytes).map(|part| part.iter().rev().fold(0usize, |sum, &byte| sum << 8 | byte as usize));
    let start = number(60, 4).filter(|_| head.starts_with(b"MZ")).unwrap_or(usize::MAX >> 1);
    if head.get(start..start.saturating_add(4)) != Some(b"PE\0\0") {
        return Ok(NONE);
    }
    let (Some(machine), Some(sections), Some(optional), Some(flags)) = (number(start + 4, 2), number(start + 6, 2), number(start + 20, 2), number(start + 22, 2)) else { return Ok(NONE) };
    if machine != 0x8664 {
        return Ok("This plugin is not 64-bit, so the game cannot load it.");
    }
    if flags & 0x2000 == 0 {
        return Ok("This is a program, not a plugin.");
    }
    let ends = (0..sections).map(|at| start + 24 + optional + 40 * at).map(|row| Some((number(row + 16, 4)? + number(row + 20, 4)?) as u64));
    Ok(if ends.into_iter().all(|end| end.is_some_and(|end| end <= size)) { "" } else { "This file is cut short. Download it again." })
}

pub fn archive_problem(path: &Path) -> Result<&'static str> {
    Ok(match &disk::head(path, 4)?[..] {
        b"9FPR" => "",
        b"7FPR" => "This archive is for GTA V, not GTA VI.",
        b"8FPR" => "This archive is for Red Dead Redemption 2.",
        _ => "This is not a GTA VI archive.",
    })
}

fn script_problem(path: &Path) -> Result<&'static str> {
    let data = disk::head(path, 200_000)?;
    Ok(if data.iter().all(u8::is_ascii_whitespace) { "This script is empty." } else if data.contains(&0) { "This is not a text script." } else { "" })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    Broken,
    /// It lies in the wrong place.
    Move,
    /// Still packed.
    Archive,
    Good,
    /// A part that something else needs. It can stay.
    Helper,
}

impl State {
    pub fn name(self) -> &'static str {
        ["broken", "move", "archive", "good", "helper"][self as usize]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub key: String,
    /// The file or folder that is acted on, and the file that was judged.
    pub path: PathBuf,
    pub file: PathBuf,
    pub name: String,
    pub in_mods: bool,
    pub folder: String,
    pub state: State,
    pub note: String,
    /// The right place.
    pub place: &'static str,
    pub size: String,
}

fn judge(path: &Path, rel: &str, in_mods: bool, has_mods: bool) -> Result<(State, &'static str, &'static str)> {
    let (ending, top) = (disk::ending(path), !rel.contains('/'));
    if ARCHIVES.contains(&ending.as_str()) {
        return Ok((State::Archive, "Still packed, so the game cannot use it.", ""));
    }
    let problem = match ending.as_str() {
        ".asi" | ".dll" => plugin_problem(path)?,
        ".rpf" => archive_problem(path)?,
        _ => script_problem(path)?,
    };
    Ok(if !problem.is_empty() {
        (State::Broken, problem, "")
    } else if ending == ".lua" {
        if (in_mods || !has_mods) && rel.matches('/').count() >= 2 && rel.to_lowercase().starts_with("scripts/") {
            (State::Good, "In the right place.", "")
        } else {
            (State::Move, "Scripts need a folder of their own inside scripts.", if has_mods { "mods folder, scripts" } else { "game folder, scripts" })
        }
    } else if ending == ".rpf" {
        if has_mods { (State::Move, "The game does not look for archives here.", "mods folder, rpf") } else { (State::Good, "In the game folder.", "") }
    } else if ending == ".dll" && !in_mods && has_mods && !is_hook(&disk::name(path)) {
        (State::Helper, "A library beside the game, such as an upscaler. It can stay here.", "")
    } else if in_mods && !top {
        (State::Move, "Plugins are only loaded from the mods folder itself.", "mods folder")
    } else if !in_mods && has_mods {
        (State::Move, "Your launcher loads plugins from its mods folder.", "mods folder")
    } else if !top {
        (State::Move, "Plugins are only loaded from the game folder itself.", "game folder")
    } else {
        (State::Good, "In the right place.", "")
    })
}

/// What a search through one folder needs to know.
struct Look<'a> {
    root: &'a Path,
    in_mods: bool,
    /// Another folder in there that is looked at on its own.
    but: Option<&'a Path>,
    has_mods: bool,
    /// Whether it is known how the clean game looked. Without that, its own libraries cannot be told from added ones.
    known: bool,
    clean: &'a HashSet<String>,
    managed: &'a HashSet<String>,
    needed: &'a HashSet<String>,
    ignored: &'a [String],
}

#[derive(Default)]
struct Results {
    found: Vec<Found>,
    /// DLLs that lie in folders, by the folder at the top.
    libraries: Vec<(String, PathBuf, bool, Vec<PathBuf>)>,
}

fn key_of(in_mods: bool, rel: &str) -> String {
    format!("{}{rel}", if in_mods { MODS } else { "" })
}

impl Look<'_> {
    fn add(&self, out: &mut Results, path: &Path, unit: &Path, name: String, count: usize) {
        let key = key_of(self.in_mods, &disk::below(unit, self.root));
        if self.ignored.contains(&key) || out.found.iter().any(|item| item.key == key) {
            return;
        }
        let size = || if unit.is_dir() { Ok(disk::walk(unit).iter().filter_map(|file| disk::size(file).ok()).sum()) } else { disk::size(path) };
        let (state, note, place, size) = match judge(path, &disk::below(path, self.root), self.in_mods, self.has_mods).and_then(|(state, note, place)| Ok((state, note.into(), place, size()?))) {
            Ok(done) => done,
            Err(error) => (State::Broken, format!("This file could not be read: {error}"), "", 0),
        };
        out.found.push(Found {
            key, path: unit.into(), file: path.into(), name: if count > 1 { format!("{} ({count} plugins)", disk::name(unit)) } else { name }, in_mods: self.in_mods,
            folder: path.parent().map(|folder| disk::below(folder, self.root)).filter(|folder| !folder.is_empty()).unwrap_or_else(|| ".".into()), state, note, place, size: human_size(size as f64),
        });
    }

    fn folder(&self, here: &Path, out: &mut Results) {
        let inside = disk::below(here, self.root);
        let parts: Vec<&str> = inside.split('/').filter(|part| !part.is_empty()).collect();
        if self.in_mods && parts.first().is_some_and(|top| ["rpf", "nyxara"].contains(&top.to_lowercase().as_str())) {
            return;                                      // written and tracked by Nyxara
        }
        let (mut folders, mut files) = (Vec::new(), Vec::new());
        for path in disk::list(here).unwrap_or_default() {
            if path.is_dir() { if !disk::is_link(&path) && !disk::is_junction(&path) && self.but != Some(&path) { folders.push(path); } } else { files.push(path); }
        }
        let ending = |path: &PathBuf| disk::ending(path);
        let sure = self.in_mods || self.known;
        let new: Vec<&PathBuf> = files.iter().filter(|path| {
            let rel = disk::below(path, self.root).to_lowercase();
            !self.managed.contains(&key_of(self.in_mods, &rel)) && (self.in_mods || ending(path) == ".asi" || !self.clean.contains(&rel))
        }).collect();
        let in_scripts = parts.first().is_some_and(|top| top.eq_ignore_ascii_case("scripts"));
        let plugins: Vec<&&PathBuf> = new.iter().filter(|path| ending(path) == ".asi").collect();
        if !parts.is_empty() && !plugins.is_empty() && !in_scripts {
            if new.len() == files.len() && sure {        // nothing here is the game's or Nyxara's; the folders below belong to the plugin
                return self.add(out, plugins[0], here, disk::name(plugins[0]), plugins.len());
            }
            plugins.iter().for_each(|path| self.add(out, path, path, disk::name(path), 1));
        }
        if in_scripts && parts.len() >= 2 {              // a Lua mod counts once
            if let Some(script) = new.iter().find(|path| ending(path) == ".lua") {
                let unit = self.root.join(parts[0]).join(parts[1]);
                self.add(out, script, &unit, parts[1].into(), 1);
            }
        } else if let Some(script) = new.iter().find(|path| parts.len() == 1 && !in_scripts && disk::name(path).eq_ignore_ascii_case("main.lua")) {
            return self.add(out, script, here, disk::name(here), 1);         // a Lua mod outside scripts
        } else {
            for path in new {
                let (name, kind) = (disk::name(path), ending(path));
                if kind == ".dll" && !parts.is_empty() && !in_scripts && sure {
                    let key = key_of(self.in_mods, parts[0]);
                    match out.libraries.iter_mut().find(|(known, ..)| *known == key) {
                        Some((.., all)) => all.push(path.clone()),
                        None => out.libraries.push((key, self.root.join(parts[0]), self.in_mods, vec![path.clone()])),
                    }
                } else if kind == ".dll" && parts.is_empty() && is_library(path, self.needed) {
                    continue;
                } else if kind == ".rpf" && sure || in_scripts && kind == ".lua"
                    || parts.is_empty() && (matches!(kind.as_str(), ".asi" | ".lua") || ARCHIVES.contains(&kind.as_str())
                        || kind == ".dll" && !name.eq_ignore_ascii_case(LOADER) && (sure || is_hook(&name))) {
                    self.add(out, path, path, name, 1);
                }
            }
        }
        folders.iter().for_each(|folder| self.folder(folder, out));
    }
}

/// A plugin, and the settings file that belongs to it.
pub fn with_settings(path: &Path) -> Vec<PathBuf> {
    std::iter::once(path.to_path_buf()).chain(["ini", "json", "toml"].map(|ending| path.with_extension(ending)).into_iter().filter(|path| path.is_file())).collect()
}

impl Manager {
    /// What Nyxara did not put there, one entry for each mod rather than for each file.
    ///
    /// Only .asi files are plugins. A .dll in a folder is a library that some mod loads from exactly there, so such a folder is listed
    /// once, as something to leave alone. A folder that holds a misplaced plugin is moved as a whole.
    pub fn scan_found(&self) -> Result<Vec<Found>> {
        let mine = self.settings();
        let (game, mods) = (mine.game().filter(|folder| folder.is_dir()), mine.mods());
        let needed = mods.as_deref().map(needed_in).unwrap_or_default();
        let managed = self.state.journal()?.iter().map(|entry| entry.rel.to_lowercase()).collect();
        let clean: HashSet<String> = self.state.baseline()?.iter().map(|one| one.rel.to_lowercase()).collect();
        let look = |root, in_mods, but| Look { root, in_mods, but, has_mods: mods.is_some(), known: !clean.is_empty(), clean: &clean, managed: &managed, needed: &needed, ignored: &mine.ignored_files };
        let mut out = Results::default();
        if let Some(game) = &game {
            look(game, false, mods.as_deref()).folder(game, &mut out);
        }
        if let Some(mods) = mods.as_ref().filter(|mods| mods.is_dir()) {
            look(mods, true, None).folder(mods, &mut out);
        }
        for (key, path, in_mods, files) in out.libraries {
            if !mine.ignored_files.contains(&key) && !out.found.iter().any(|item| item.key == key) {
                let count = if files.len() == 1 { "1 library".into() } else { format!("{} libraries", files.len()) };
                let size: u64 = files.iter().filter_map(|file| disk::size(file).ok()).sum();
                out.found.push(Found {
                    name: disk::name(&path), key, path, file: files[0].clone(), in_mods, folder: ".".into(), state: State::Helper, note: format!("{count} that a mod needs here."),
                    place: "", size: human_size(size as f64),
                });
            }
        }
        out.found.sort_by_cached_key(|item| (item.state, item.name.to_lowercase()));
        Ok(out.found)
    }

    /// Move a file out of the game. It is kept in Nyxara's quarantine folder, never deleted.
    pub fn set_found_aside(&self, item: &Found) -> Result<PathBuf> {
        let folder = self.paths.quarantine().join(format!("{}_{}", util::now("%Y%m%d_%H%M%S"), slug(&item.name)));
        disk::make_dir(&folder)?;
        let alone = item.path.is_dir() || !PLUGINS.contains(&disk::ending(&item.path).as_str());
        for path in if alone { vec![item.path.clone()] } else { with_settings(&item.path) } {
            disk::shift(&path, folder.join(disk::name(&path)))?;
        }
        self.log(&format!("Moved {} to {}", item.name, folder.display()));
        Ok(folder)
    }

    /// Make a mod of the library of what was added by hand, switch it on, and take the loose copy away.
    pub fn take_found_over(&self, item: &Found) -> Result<Mod> {
        if matches!(item.state, State::Broken | State::Helper) {
            bail!("{}", item.note);
        }
        let path = &item.path;
        let record = if item.state == State::Archive {
            self.add_mod(Request::new(path))?
        } else {
            let holder = disk::Box::new(&self.paths.tmp(), "tmp")?;
            let (plugin, name) = (disk::ending(&item.file) == ".asi", if path.is_dir() { disk::name(path) } else { disk::stem(path) });
            let folder = holder.join(if plugin { disk::stem(&item.file) } else { name.clone() });
            if path.is_dir() {                           // a plugin comes with everything that lay beside it
                disk::copy_tree(path, &if plugin { folder.clone() } else { folder.join("scripts").join(name) })?;
            } else {
                let to = if disk::ending(path) == ".lua" { folder.join("scripts").join(name) } else { folder.clone() };
                for part in if PLUGINS.contains(&disk::ending(path).as_str()) { with_settings(path) } else { vec![path.clone()] } {
                    disk::copy(&part, to.join(disk::name(&part)))?;
                }
            }
            self.add_mod(Request::new(&folder))?
        };
        self.set_enabled(&record.id, true)?;
        self.set_found_aside(item)?;
        Ok(record)
    }
}
