//! RPF Manager: look inside the game's archives, take files out, change them and install the result as a mod.
//!
//! The format is the engine's matter (`engine`). It reads the keys from the user's own game file each time, and keeps none. The game's
//! archives are only ever read: a changed archive is a new file in the mods folder.

use indexmap::IndexMap;
use nyxara_core::error::{anyhow, bail, Result};
use nyxara_manager::args;
use nyxara_manager::config::resource_dir;
use nyxara_manager::disk::{self, About};
use nyxara_manager::downloads::{self, Cancelled};
use nyxara_manager::engine::{rows, Desk, Failed, Watch};
use nyxara_manager::found::LOADER;
use nyxara_manager::ingestion;
use nyxara_manager::manager::Manager;
use nyxara_manager::util::{self, natural, read_json, safe_rel, sha256_file, thousands, write_json};
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const MANIFEST: &str = "nyxara-mod.json";
/// Names only, under the MIT licence.
const NAMES_LIST: &str = "https://raw.githubusercontent.com/rpfexplorer/ViceViewerVI/main/src/names.txt.gz";
const PICTURES: [&str; 2] = [".png", ".dds"];
const SOUNDS: [&str; 2] = [".opus", ".wav"];
const TEXTS: [&str; 2] = [".xml", ".json"];
/// What a sound can be replaced with.
const SOUND_FILES: [&str; 5] = [".opus", ".wav", ".ogg", ".flac", ".mp3"];
const SHAPES: [&str; 3] = [".zdr", ".zdd", ".zft"];
pub const PREVIEW_LIMIT: u64 = 64 << 20;
const TEXT_LIMIT: usize = 2_000_000;
/// Lists of archives that are kept.
const LISTS: usize = 6;

/// How far a long job is: what it does now, and the share of 1 that is done (less than 0: not known).
pub type Tell<'a> = &'a (dyn Fn(&str, f64) + Sync);
pub type Stopped<'a> = &'a (dyn Fn() -> bool + Sync);

/// One file of the game.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Item {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub size: u64,
    pub stored: u64,
    pub offset: Option<u64>,
    pub hash: String,
    /// Whether the name is known, or only its number.
    pub known: bool,
    pub encrypted: bool,
    /// What a texture is: its size and form.
    pub picture: String,
    /// Its whole place in the game, and the folder of that.
    pub path: String,
    pub folder: String,
    /// In a list of one kind: the group it belongs to, a better name for it, and how many files are parts of it.
    pub group: String,
    pub title: String,
    pub parts: usize,
}

impl Item {
    pub fn is_archive(&self) -> bool {
        self.name.to_lowercase().ends_with(".rpf") || self.kind == "rpf"
    }

    /// What it is called in a list.
    pub fn shown(&self) -> &str {
        if self.title.is_empty() { &self.name } else { &self.title }
    }
}

pub struct Archives {
    /// Readable names for the numbers in the archives.
    pub names: PathBuf,
    /// Files of the mod that is being made, and how they looked when they were taken out.
    pub work: PathBuf,
    notes: PathBuf,
    seen: Mutex<VecDeque<(String, Arc<Vec<Item>>)>>,
    pub(crate) desk: Mutex<Option<Arc<Desk>>>,
}

/// What to show for a file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    /// pictures, model, sound, text, hex or none
    pub kind: &'static str,
    pub files: Vec<PathBuf>,
    pub text: String,
}

/// A file of the mod that is being made.
#[derive(Clone, Debug, PartialEq)]
pub struct Edited {
    pub place: String,
    pub path: PathBuf,
    pub size: u64,
    /// False for a copy that still is what the game has.
    pub changed: bool,
}

pub fn is_store(path: &str) -> bool {
    path.to_lowercase().ends_with(".ttpf")
}

fn holds_files(name: &str) -> bool {
    let name = name.to_lowercase();
    name.ends_with(".rpf") || name.ends_with(".ttpf")
}

/// A file that lies in the game folder itself, not in an archive or a texture store.
pub fn is_loose(path: &str) -> bool {
    !path.rsplit_once('/').is_some_and(|(folder, _)| folder.split('/').any(holds_files))
}

/// The folders before the first archive or texture store of a path, and the path from there on.
fn split_at_archive(path: &str) -> (&str, &str) {
    let mut start = 0;
    for part in path.split('/') {
        if holds_files(part) {
            return (path[..start].trim_end_matches('/'), &path[start..]);
        }
        start += part.len() + 1;
    }
    ("", path)
}

/// How the archives may know a name from the list. The ending of a typed file is not part of its name there (the list writes # for the
/// letter of the console), a file without a type keeps it, and archives in archives leave out the folders before it.
fn spellings(name: &str, found: &mut BTreeSet<String>) {
    let name = name.trim().to_lowercase().replace('\\', "/");
    if name.contains(' ') || !(2..256).contains(&name.chars().count()) {
        return;
    }
    let name = pattern!(r"[.](#[a-z0-9]+|awc|rpf)$").replace(&name, "").into_owned();
    let mut rest = name.as_str();
    while !rest.is_empty() {
        found.insert(rest.into());
        if let Some((stem, _)) = rest.rsplit_once('.').filter(|(stem, _)| !stem.is_empty() && !stem.ends_with('/')) {
            found.insert(stem.into());
        }
        rest = rest.split_once('/').map_or("", |(_, rest)| rest);
    }
}

/// A name that is not taken yet, so that saving never writes over something.
pub fn free(target: PathBuf) -> PathBuf {
    let (stem, ending) = (disk::stem(&target), target.extension().map(|ending| format!(".{}", ending.to_string_lossy())).unwrap_or_default());
    let mut out = target.clone();
    for number in 2.. {
        if !out.exists() { break; }
        out = target.with_file_name(format!("{stem} ({number}){ending}"));
    }
    out
}

/// A mods folder that was set up before the engine took Nyxara's name: its state folder (told by `packages` and `mods.json`) becomes
/// `nyxara`, a package's single `*-mod.json` becomes `nyxara-mod.json`, and an older copy of the loader (told by its own words inside)
/// gives way to `nyxara_mods.dll`. That one is replaced when it is not the one that comes with Nyxara. Nothing else is touched. What
/// does not work now, because the game runs, is tried again the next time.
fn migrate(mods: &Path, loader: &Path) -> Result<()> {
    if !mods.is_dir() {
        return Ok(());
    }
    let (ours, ours_dll) = (mods.join("nyxara"), mods.join(LOADER));
    if !ours.exists() {
        let old = disk::list(mods)?.into_iter().find(|folder| {
            folder.is_dir() && disk::name(folder) != "rpf" && folder.join("packages").is_dir() && read_json::<Value>(folder.join("mods.json")).is_some_and(|list| list["mods"].is_array())
        });
        if let Some(old) = old { disk::rename(old, &ours)?; }
    }
    let packages = ours.join("packages");
    for package in if packages.is_dir() { disk::list(&packages)? } else { Vec::new() } {
        if package.is_dir() && !package.join(MANIFEST).exists() {
            let named: Vec<PathBuf> = disk::list(&package)?.into_iter().filter(|path| path.is_file() && disk::name(path).ends_with("-mod.json")).collect();
            if let [one] = &named[..] { disk::rename(one, package.join(MANIFEST))?; }
        }
    }
    let marks = ["archive signature switch", "rebuilt files under"].map(|mark| mark.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>());
    for dll in disk::list(mods)?.into_iter().filter(|path| disk::ending(path) == ".dll" && !disk::name(path).eq_ignore_ascii_case(LOADER) && path.is_file()) {
        if disk::size(&dll)? > 4 << 20 {
            continue;
        }
        let data = disk::read(&dll)?;
        if !marks.iter().all(|mark| data.windows(mark.len()).any(|part| part == &mark[..])) {
            continue;
        }
        if !ours_dll.exists() && !loader.is_file() {
            disk::rename(&dll, &ours_dll)?;
            continue;
        }
        if !ours_dll.exists() { disk::copy(loader, &ours_dll)?; }
        disk::remove(&dll)?;
        disk::remove(dll.with_extension("log"))?;
    }
    if loader.is_file() && ours_dll.is_file() && disk::read(&ours_dll)? != disk::read(loader)? {
        disk::copy(loader, &ours_dll)?;                  // refused while the game runs: it uses the one that is there
    }
    Ok(())
}

impl Archives {
    pub fn new(root: &Path) -> Self {
        Self { names: root.join("rpf_names.txt"), work: root.join("archive_mod"), notes: root.join("archive_mod.json"), seen: Default::default(), desk: Default::default() }
    }

    /// The archive mods and their loader, from one mods folder into another. All of it or nothing: while the game runs it has the loader
    /// open, so that comes first.
    pub fn shift(old: &Path, new: &Path) -> Result<()> {
        let parts: Vec<&str> = [LOADER, "nyxara_mods.log", "nyxara", "rpf"].into_iter().filter(|name| old.join(name).exists() && !new.join(name).exists()).collect();
        if !parts.contains(&LOADER) && !parts.contains(&"nyxara") {
            return Ok(());
        }
        disk::make_dir(new)?;
        for (at, name) in parts.iter().enumerate() {
            if let Err(error) = disk::shift(old.join(name), new.join(name)) {
                for done in &parts[..at] { disk::shift(new.join(done), old.join(done))?; }
                return Err(error);
            }
        }
        Ok(())
    }

    fn forget_lists(&self) {
        self.seen.lock().clear();
    }

    fn notes(&self) -> BTreeMap<String, String> {
        read_json(&self.notes).unwrap_or_default()
    }

    /// Put a file into the mod that is being made, as one that differs from the game's.
    pub fn put(&self, place: &str, write: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
        let target = self.work.join(place);
        disk::make_parent(&target)?;
        write(&target)?;
        let mut notes = self.notes();
        notes.remove(place);
        write_json(&self.notes, &notes)
    }

    pub fn changes(&self) -> Result<Vec<Edited>> {
        let notes = self.notes();
        disk::walk(&self.work).into_iter().map(|path| {
            let place = disk::below(&path, &self.work);
            Ok(Edited { size: disk::size(&path)?, changed: notes.get(&place) != Some(&sha256_file(&path)?), place, path })
        }).collect()
    }

    /// Take one file out of the mod, or everything.
    pub fn drop_change(&self, place: &str) -> Result<()> {
        if place.is_empty() {
            disk::remove_tree(&self.work)?;
            return disk::remove(&self.notes);
        }
        let mut path = self.work.join(safe_rel(place)?);
        disk::remove(&path)?;
        while let Some(folder) = path.parent().filter(|folder| *folder != self.work && disk::is_empty(folder)).map(Path::to_path_buf) {
            std::fs::remove_dir(&folder).about(&folder)?;
            path = folder;
        }
        Ok(())
    }
}

impl Manager {
    // ------------------------------------------------------------ names
    /// The archives only hold numbers. Without this list, files show as numbers.
    pub fn has_names(&self) -> bool {
        let names = &self.archives.names;
        if !names.is_file() {
            // made by Nyxara up to 1.2.3
            let older = util::env_path("LOCALAPPDATA").map(|folder| folder.join("nyxara").join("names.txt")).filter(|older| disk::size(older).is_ok_and(|size| size > 0));
            if let Some(older) = older { let _ = disk::copy(older, names); }
        }
        disk::size(names).is_ok_and(|size| size > 0)
    }

    /// The public list of file names. It is only text: the game is read by the engine, with or without it.
    pub fn get_names(&self, tell: Tell, stopped: Stopped) -> Result<bool> {
        tell("Getting the list of file names", -1.0);
        let fetch = || -> Result<Vec<u8>> {
            let (mut reply, mut data, mut block) = (downloads::open(NAMES_LIST, 30)?, Vec::new(), vec![0; 1 << 18]);
            loop {
                match reply.read(&mut block)? {
                    0 => break,
                    read => data.extend_from_slice(&block[..read]),
                }
                if stopped() { return Err(Cancelled.into()); }
                if data.len() > 64 << 20 { bail!("it is too large"); }
            }
            let mut text = Vec::new();
            flate2::read::GzDecoder::new(&data[..]).take(512 << 20).read_to_end(&mut text)?;
            Ok(text)
        };
        let text = match fetch() {
            Err(error) if error.is::<Cancelled>() => return Err(error),
            Err(error) => {
                self.warn(&format!("The public name list could not be read ({error}). Files show as numbers until your own game has been searched."));
                return Ok(false);
            }
            Ok(text) => text,
        };
        let mut names = BTreeSet::new();
        for line in String::from_utf8_lossy(&text).lines() {
            spellings(line.split('\t').next().unwrap_or(""), &mut names);
        }
        if names.is_empty() {
            return Ok(false);
        }
        let fresh = self.archives.names.with_extension("new");
        disk::write(&fresh, names.into_iter().fold(String::new(), |all, name| all + &name + "\n"))?;
        util::replace_with(&fresh, &self.archives.names)?;
        self.rest_engine();                              // the helper still has the old names
        self.archives.forget_lists();
        Ok(true)
    }

    /// Names from the user's own game alone: every file is searched for them, which takes long. Only needed without the public list.
    pub fn build_names(&self, tell: Tell, stopped: Stopped) -> Result<()> {
        let title = "Looking for file names in your game";
        tell(title, -1.0);
        let hears = |line: &str| if let Some(found) = pattern!(r"^progress (\d+) (\d+)$").captures(line) {
            let [done, whole] = [1, 2].map(|at| found[at].parse::<u64>().unwrap_or(0));
            tell(&format!("{title}: {} of {}", thousands(done), thousands(whole)), done as f64 / whole.max(1) as f64);
        };
        self.run_engine(args!["names", "build", ".", "--light"], Watch { on_line: Some(&hears), stopped: Some(stopped), limit: 0 })?;
        self.rest_engine();
        self.archives.forget_lists();
        Ok(())
    }

    /// Names of fields, sounds and parameters, which are numbers in the game's files. Once for each version of the game.
    pub fn build_words(&self, tell: Tell, stopped: Stopped) -> Result<()> {
        let title = "Looking for names in your game";
        tell(title, -1.0);
        let hears = |line: &str| if let Some(found) = pattern!(r"^progress (\d+) (\d+)$").captures(line) {
            let [done, whole] = [1, 2].map(|at| found[at].parse::<u64>().unwrap_or(0));
            tell(&format!("{title}: {} of {}", thousands(done), thousands(whole)), done as f64 / whole.max(1) as f64);
        };
        self.run_engine(args!["names", "words", ".", "--light"], Watch { on_line: Some(&hears), stopped: Some(stopped), limit: 0 })?;
        disk::write(&self.archives.names.with_file_name("words.version"), self.game_version())?;
        self.rest_engine();
        Ok(())
    }

    // ------------------------------------------------------------ looking around
    /// Every file of the game by its path in the game folder, with its size and date. The mods folder is left out.
    pub fn loose_files(&self) -> Result<Vec<(Item, i64)>> {
        let (game, mods) = (self.game_folder()?, self.settings().mods().map(util::resolve));
        let (mut found, mut left) = (Vec::new(), vec![game.clone()]);
        while let Some(folder) = left.pop() {
            for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
                let (path, Ok(sort)) = (entry.path(), entry.file_type()) else { continue };
                if sort.is_dir() {
                    if mods.as_ref() != Some(&path) { left.push(path); }
                    continue;
                }
                // what the folder says is enough for a file; a link that leads nowhere is none
                let Ok(about) = (if sort.is_symlink() { std::fs::metadata(&path) } else { entry.metadata() }) else { continue };
                if about.is_file() {
                    let name = disk::below(&path, &game);
                    found.push((Item { path: name.clone(), name, size: about.len(), known: true, ..Item::default() }, disk::changed(&about)));
                }
            }
        }
        found.sort_by_cached_key(|(item, _)| item.name.to_lowercase());
        Ok(found)
    }

    /// Everything in one archive or texture store. The lists last used are kept.
    fn entries(&self, archive: &str) -> Result<Arc<Vec<Item>>> {
        let kept = {
            let mut seen = self.archives.seen.lock();
            seen.iter().position(|(path, _)| path == archive).and_then(|at| seen.remove(at)).map(|one| { seen.push_back(one.clone()); one.1 })
        };
        if let Some(kept) = kept {
            return Ok(kept);
        }
        let items: Vec<Item> = if is_store(archive) {
            let output = self.run_task(args!["catalog", archive])?;
            String::from_utf8_lossy(&output).lines().filter_map(|line| {
                let [name, _, size, _, at, hash, known, shape] = line.split('\t').collect::<Vec<_>>().try_into().ok()?;
                let size = size.parse().ok()?;
                Some(Item { name: name.split_once('/').map_or("", |(_, name)| name).into(), kind: "texture".into(), size, stored: size, offset: at.parse().ok(), hash: hash.into(), known: known == "1", picture: shape.into(), ..Item::default() })
            }).collect()
        } else {
            let label = format!("{}/", split_at_archive(archive).1);      // the engine leaves out the folders before it
            rows(&self.run_task(args!["ls", archive])?).into_iter().map(|row| {
                let text = |key: &str| row[key].as_str().unwrap_or("").to_string();
                let path = text("path");
                Item {
                    name: path.strip_prefix(&label).unwrap_or(&path).into(), kind: text("type"), size: row["size"].as_u64().unwrap_or(0), stored: row["stored"].as_u64().unwrap_or(0), offset: row["offset"].as_u64(),
                    hash: text("hash"), known: row["name"].as_bool().unwrap_or(!text("name").is_empty()), encrypted: row["encrypted"] == true, ..Item::default()
                }
            }).collect()
        };
        let items = Arc::new(items);
        let mut seen = self.archives.seen.lock();
        seen.retain(|(path, _)| path != archive);
        seen.push_back((archive.into(), items.clone()));
        while seen.len() > LISTS { seen.pop_front(); }
        Ok(items)
    }

    /// The folders and files at one place. An empty `archive` is the game folder itself.
    pub fn archive_folder(&self, archive: &str, inside: &str) -> Result<(Vec<String>, Vec<Item>)> {
        let items = if archive.is_empty() { Arc::new(self.loose_files()?.into_iter().map(|(item, _)| item).collect()) } else { self.entries(archive)? };
        let prefix = if inside.is_empty() { String::new() } else { format!("{inside}/") };
        let (mut folders, mut files) = (BTreeSet::new(), Vec::new());
        for item in items.iter() {
            let Some(rest) = item.name.strip_prefix(&prefix) else { continue };
            match rest.split_once('/') {
                Some((head, _)) => { folders.insert(head.to_string()); }
                None => files.push(Item { path: if archive.is_empty() { item.name.clone() } else { format!("{archive}/{}", item.name) }, name: rest.into(), ..item.clone() }),
            }
        }
        let mut folders: Vec<String> = folders.into_iter().collect();
        folders.sort_by_cached_key(|name| natural(name));
        files.sort_by_cached_key(|item| natural(&item.name));
        Ok((folders, files))
    }

    /// Write the readable form of one file below `target`, at its path in the game. Empty when there is none.
    fn convert(&self, path: &str, target: &Path, how: &[&str]) -> Result<Vec<PathBuf>> {
        let holder = disk::Box::new(&self.paths.tmp(), "tmp")?;
        let mut arguments = args!["convert", path, "-o", &*holder];
        arguments.extend(how.iter().map(std::ffi::OsString::from));
        self.run_task(arguments)?;
        // the engine names the outermost archive only, so the folder it lies in is added here
        let target = target.join(split_at_archive(path).0);
        let mut results = disk::walk(&*holder).into_iter().map(|made| {
            let out = target.join(disk::below(&made, &holder));
            disk::make_parent(&out)?;
            disk::shift(made, &out)?;
            Ok(out)
        }).collect::<Result<Vec<_>>>()?;
        results.sort();
        Ok(results)
    }

    /// What a file looks like.
    pub fn view_file(&self, item: &Item) -> Result<Shown> {
        let mut made = Vec::new();
        if is_loose(&item.path) {
            if [".png", ".jpg", ".jpeg", ".bmp", ".ico"].contains(&disk::ending(&item.path).as_str()) {
                return Ok(Shown { kind: "pictures", files: vec![self.game_folder()?.join(&item.path)], ..Shown::default() });
            }
        } else if item.size > PREVIEW_LIMIT {
            return Ok(Shown { kind: "none", text: "This file is too large for a preview. You can still save a copy.".into(), ..Shown::default() });
        } else {
            let shelf = self.paths.tmp().join("archive_view");
            disk::make_dir(&shelf)?;
            let mut old = disk::list(&shelf)?;
            old.sort_by_cached_key(|place| disk::about(place).map_or(0, |about| disk::changed(&about)));
            for place in &old[..old.len().saturating_sub(4)] { let _ = disk::remove_tree(place); }
            // without a readable form it can still be shown as it is
            made = self.convert(&item.path, &disk::Box::new(&shelf, "view")?.keep(), &[]).unwrap_or_default();
        }
        for (kind, endings) in [("pictures", &PICTURES[..]), ("sound", &SOUNDS), ("text", &TEXTS), ("model", &[".glb"])] {
            let files: Vec<PathBuf> = made.iter().filter(|file| endings.contains(&disk::ending(file).as_str())).cloned().collect();
            if let Some(first) = files.first() {
                let text = if kind == "text" { String::from_utf8_lossy(&disk::head(first, TEXT_LIMIT as u64)?).into_owned() } else { String::new() };
                return Ok(Shown { kind, files, text });
            }
        }
        let (data, _) = self.file_piece(item, 0, TEXT_LIMIT, TEXT_LIMIT)?;
        if !data.is_empty() && !data.iter().take(4096).any(|&byte| byte < 9 || (14..32).contains(&byte)) {
            let text = match std::str::from_utf8(&data) {
                Ok(text) => Some(text),
                // the last letter may have been cut in two
                Err(error) if error.error_len().is_none() => std::str::from_utf8(&data[..error.valid_up_to()]).ok(),
                Err(_) => None,
            };
            if let Some(text) = text { return Ok(Shown { kind: "text", text: text.into(), ..Shown::default() }); }
        }
        Ok(Shown { kind: "hex", ..Shown::default() })
    }

    /// Bytes of any file, exactly as the game has them, and how many it has. With a `limit`, no more than those are read out of an
    /// archive.
    pub fn file_piece(&self, item: &Item, start: u64, count: usize, limit: usize) -> Result<(Vec<u8>, u64)> {
        let part = |path: &Path, start: u64, count: u64| -> Result<Vec<u8>> {
            let (mut file, mut data) = (std::fs::File::open(path).about(path)?, Vec::new());
            file.seek(SeekFrom::Start(start)).about(path)?;
            file.take(count).read_to_end(&mut data).about(path)?;
            Ok(data)
        };
        if is_loose(&item.path) {
            let path = self.game_folder()?.join(&item.path);
            return Ok((part(&path, start, count as u64)?, disk::size(&path)?));
        }
        if item.size > PREVIEW_LIMIT && limit == 0 {
            bail!("This file is too large to show here. You can still save a copy.");
        }
        let parts: Vec<&str> = item.path.split('/').collect();
        if let Some(store) = parts.iter().position(|part| is_store(part)) {       // a texture inside a store: its place in that file
            let left = item.size.saturating_sub(start).min(count as u64);
            return Ok((part(&self.game_folder()?.join(parts[..=store].join("/")), item.offset.unwrap_or(0) + start, left)?, item.size));
        }
        let data = self.run_engine(args!["cat", &item.path], Watch { limit, ..Watch::default() })?;
        let start = data.len().min(start as usize);
        Ok((data[start..data.len().min(start + count)].to_vec(), data.len() as u64))
    }

    /// The readable names in a file of any kind, one on each line.
    pub fn file_words(&self, item: &Item) -> Result<String> {
        if item.size > 8 * PREVIEW_LIMIT {
            bail!("This file is too large to search for names.");
        }
        let place = if is_loose(&item.path) { self.game_folder()?.join(&item.path) } else { item.path.clone().into() };
        Ok(String::from_utf8_lossy(&self.run_engine(args!["strings", place], Watch { limit: 4_000_000, ..Watch::default() })?).into_owned())
    }

    /// A file exactly as the game has it, written to `target`.
    pub fn save_original(&self, path: &str, target: &Path) -> Result<()> {
        if is_loose(path) { disk::copy(self.game_folder()?.join(path), target) } else { disk::write(target, self.run_task(args!["cat", path])?) }
    }

    /// Save a readable copy of a file below a folder outside the game, or the file as it is when there is none. `worn`: of a weapon, in
    /// percent.
    pub fn export_file(&self, path: &str, target: &Path, worn: u32) -> Result<Vec<PathBuf>> {
        self.exported(path, target, &["--worn", &worn.to_string()])
    }

    /// The forms of a file that `how` asks for, or the file itself if it has none.
    fn exported(&self, path: &str, target: &Path, how: &[&str]) -> Result<Vec<PathBuf>> {
        let made = self.convert(path, target, how)?;
        if !made.is_empty() {
            return Ok(made);
        }
        let out = target.join(safe_rel(path)?);
        disk::make_parent(&out)?;
        self.save_original(path, &out)?;
        Ok(vec![out])
    }

    // ------------------------------------------------------------ the mod that is being made
    /// Copy a file into the mod, in a form that other programs can change. Returns what to open.
    pub fn edit_file(&self, item: &Item) -> Result<PathBuf> {
        if is_store(&item.path) || item.is_archive() {
            bail!("Open this first, then edit a file inside it.");
        }
        if is_loose(&item.path) {
            bail!("This file is not in an archive. To change it, make a mod that holds your own version of it.");
        }
        let (work, mut notes) = (&self.archives.work, self.archives.notes());
        let made = self.exported(&item.path, work, &["--editable"])?;
        for file in &made { notes.insert(disk::below(file, work), sha256_file(file)?); }
        write_json(&self.archives.notes, &notes)?;
        Ok(if let [one] = &made[..] { one.clone() } else { made[0].parent().unwrap_or(work).into() })
    }

    /// Use the user's own file instead of one of the game. Returns its place in the mod.
    pub fn replace_file(&self, item: &Item, source: &Path) -> Result<String> {
        let path = safe_rel(&item.path)?;
        let (ending, own) = (disk::ending(source), disk::ending(&path));
        let (ending, own) = (ending.as_str(), own.as_str());
        if is_loose(&path) && !item.is_archive() && !is_store(&path) {
            bail!("This file is not in an archive. To change it, make a mod that holds your own version of it.");
        }
        let in_store = !is_loose(&path) && path.rsplit_once('/').is_some_and(|(folder, _)| is_store(folder));
        if (is_store(&path) || in_store) && !PICTURES.contains(&ending) {
            bail!("A texture store takes .png and .dds files.");
        }
        let place = if in_store {
            format!("{path}{ending}")                    // it keeps the name of the picture it replaces
        } else if PICTURES.contains(&ending) && !PICTURES.contains(&own) {
            format!("{path}/{}", safe_rel(&disk::name(source))?)
        } else if (TEXTS.contains(&ending) || SOUND_FILES.contains(&ending)) && own != ending || ending == ".glb" && SHAPES.contains(&own) {
            format!("{path}{ending}")
        } else {
            path
        };
        self.archives.put(&place, |target| disk::copy(source, target))?;
        Ok(place)
    }

    // ------------------------------------------------------------ installing
    fn mods_folder(&self) -> Result<PathBuf> {
        self.settings().mods().ok_or_else(|| anyhow!("Choose a mods folder first. You can do that in Settings."))
    }

    /// The mods folder, in the form that this version uses.
    fn migrated(&self) -> Option<PathBuf> {
        let mods = self.settings().mods()?;
        let _ = migrate(&mods, &resource_dir().join(LOADER));
        Some(mods)
    }

    pub fn has_loader(&self) -> bool {
        self.migrated().is_some_and(|mods| mods.join(LOADER).is_file())
    }

    /// What the engine says about a mod folder: `errors` and `warnings`.
    pub fn check_archive_mod(&self, folder: &Path) -> Result<Value> {
        let output = match self.run_task(args!["mod", "check", self.game_folder()?, folder, "--mods", self.mods_folder()?]) {
            Err(error) => match error.downcast_ref::<Failed>() {
                Some(failed) if !rows(&failed.output).is_empty() => failed.output.clone(),
                _ => return Err(error),
            },
            Ok(output) => output,
        };
        rows(&output).pop().ok_or_else(|| anyhow!("The mod could not be checked."))
    }

    /// Give a mod folder its description, if it has none.
    pub fn describe_archive_mod(&self, folder: &Path, name: &str, version: &str, author: &str) -> Result<()> {
        if folder.join(MANIFEST).is_file() {
            return Ok(());
        }
        self.run_task(args!["mod", "init", folder, format!("--name={name}"), format!("--version={version}"), format!("--author={author}"), "--game", self.game_folder()?]).map(|_| ())
    }

    /// Check a mod folder and install it. Returns warnings. The engine undoes everything if a step fails.
    pub fn install_archive_folder(&self, folder: &Path, name: &str, version: &str, author: &str) -> Result<Vec<String>> {
        let (mods, game) = (self.mods_folder()?, self.game_folder()?);
        if !self.has_loader() {
            // without the loader the game stops at the first changed archive, so it always comes first
            disk::make_dir(&mods)?;
            self.run_task(args!["mod", "loader", "--mods", &mods])?;
        }
        self.describe_archive_mod(folder, name, version, author)?;
        let report = self.check_archive_mod(folder)?;
        let list = |key: &str| report[key].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>();
        let errors = list("errors");
        if !errors.is_empty() {
            bail!("{}", errors[..errors.len().min(8)].join("\n"));
        }
        self.run_task(args!["mod", "install", game, folder, "--mods", &mods])?;
        self.relink()?;
        self.log(&format!("Installed {name} into {}", mods.display()));
        Ok(list("warnings"))
    }

    pub fn install_archive_changes(&self, name: &str, author: &str) -> Result<Vec<String>> {
        let changed: Vec<Edited> = self.archives.changes()?.into_iter().filter(|one| one.changed).collect();
        if changed.is_empty() {
            bail!("Nothing has been changed yet. Edit or replace a file first.");
        }
        let holder = disk::Box::new(&self.paths.tmp(), "tmp")?;
        for one in changed {
            let target = holder.join(&one.place);
            disk::make_parent(&target)?;
            disk::copy(&one.path, target)?;
        }
        self.install_archive_folder(&holder, name, "1.0", author)
    }

    /// Install a finished archive mod: a folder or archive with nyxara-mod.json or with the game's layout.
    pub fn install_archive_package(&self, source: &Path) -> Result<Vec<String>> {
        let holder = disk::Box::new(&self.paths.tmp(), "tmp")?;
        ingestion::extract(source, &holder, self.settings().extract_limit())?;
        // mods made before the engine took Nyxara's name call their manifest by another "<name>-mod.json"
        let depth = |path: &PathBuf| path.components().count();
        let manifest = disk::walk(&*holder).into_iter().filter(|path| disk::name(path).ends_with("-mod.json")).min_by_key(|path| (disk::name(path) != MANIFEST, depth(path)));
        let folder = match manifest {
            Some(manifest) => {
                let folder = manifest.parent().unwrap_or(&holder).to_path_buf();
                if disk::name(&manifest) != MANIFEST && !folder.join(MANIFEST).exists() { disk::rename(&manifest, folder.join(MANIFEST))?; }
                folder
            }
            None => {
                let inner = disk::folders(&*holder).into_iter().filter(|path| holds_files(&disk::name(path))).min_by_key(depth);
                let inner = inner.ok_or_else(|| anyhow!("This is not an archive mod. Add it on the Mods page instead."))?;
                inner.parent().unwrap_or(&holder).into()
            }
        };
        let name = if source.is_file() { disk::stem(source) } else { disk::name(source) };
        self.install_archive_folder(&folder, &name, "1.0", "")
    }

    /// The archive mods that are installed, as the engine lists them.
    pub fn archive_mods(&self) -> Result<Vec<Value>> {
        let Some(mods) = self.migrated().filter(|mods| mods.join("nyxara").join("mods.json").is_file()) else { return Ok(Vec::new()) };
        let output = self.run_task(args!["mod", "list", "--mods", mods, "--game", self.game_folder()?])?;
        Ok(rows(&output).into_iter().filter(|row| row["name"].as_str().is_some_and(|name| !name.is_empty())).collect())
    }

    fn listed_mods(&self) -> Vec<Value> {
        let list = self.migrated().and_then(|mods| read_json::<Value>(mods.join("nyxara").join("mods.json")));
        list.and_then(|list| list["mods"].as_array().cloned()).unwrap_or_default()
    }

    /// Whether any archive mod is installed. Works without the engine.
    pub fn archives_in_use(&self) -> bool {
        !self.listed_mods().is_empty()
    }

    pub fn uninstall_archive_mod(&self, name: &str) -> Result<()> {
        self.run_task(args!["mod", "uninstall", "--mods", self.mods_folder()?, "--", self.game_folder()?, name])?;
        self.relink()?;
        self.log(&format!("Removed {name}"));
        Ok(())
    }

    /// Files inside the game's archives that more than one installed mod changes, with those mods. The last one wins.
    pub fn archive_overlaps(&self) -> Vec<(String, Vec<String>)> {
        let mut users: IndexMap<String, Vec<String>> = IndexMap::new();
        for one in self.listed_mods() {
            let name = one["name"].as_str().unwrap_or("").to_string();
            for file in one["files"].as_array().into_iter().flatten() {
                let place = file.as_str().or_else(|| file["path"].as_str()).unwrap_or("").to_lowercase();
                let names = users.entry(place).or_default();
                if !names.contains(&name) { names.push(name.clone()); }
            }
        }
        let mut found: Vec<_> = users.into_iter().filter(|(place, names)| !place.is_empty() && names.len() > 1).collect();
        found.sort();
        found
    }
}

/// How often each name is there.
pub fn counted<'a>(names: impl IntoIterator<Item = &'a str>) -> HashMap<&'a str, usize> {
    names.into_iter().fold(HashMap::new(), |mut all, name| { *all.entry(name).or_default() += 1; all })
}

#[cfg(test)]
mod tests {
    use nyxara_manager::archives::*;

    #[test]
    fn a_name_from_the_list_is_known_in_every_form() {
        let mut found = BTreeSet::new();
        spellings(r"Levels\Props\Bench_01.#dr", &mut found);
        assert_eq!(found.iter().map(String::as_str).collect::<Vec<_>>(), ["bench_01", "levels/props/bench_01", "props/bench_01"]);
        spellings("two words", &mut found);
        assert_eq!(found.len(), 3);
        spellings("data/peds.meta", &mut found);
        assert!(found.contains("peds.meta") && found.contains("peds") && found.contains("data/peds"));
    }

    #[test]
    fn paths_are_split_at_the_first_archive() {
        assert_eq!(split_at_archive("pack/a.rpf/b.rpf/c.zdr"), ("pack", "a.rpf/b.rpf/c.zdr"));
        assert_eq!(split_at_archive("a.rpf"), ("", "a.rpf"));
        assert_eq!(split_at_archive("pack/readme.txt"), ("", "pack/readme.txt"));
        assert!(is_loose("pack/a.rpf") && is_loose("x.txt") && !is_loose("a.rpf/x") && !is_loose("t.ttpf/x"));
    }

    #[test]
    fn saving_never_takes_a_name_twice() {
        let holder = disk::Box::new(&std::env::temp_dir(), "nyxara-free").unwrap();
        disk::write(holder.join("a.png"), b"1").unwrap();
        disk::write(holder.join("a (2).png"), b"2").unwrap();
        assert_eq!(free(holder.join("a.png")), holder.join("a (3).png"));
        assert_eq!(free(holder.join("b")), holder.join("b"));
    }
}
