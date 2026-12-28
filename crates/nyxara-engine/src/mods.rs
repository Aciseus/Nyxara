//! The installed mods, and the archives that are built from them.
//!
//! In the mods folder there are:
//!
//! - `nyxara/packages/<name>`: the files of each mod
//! - `nyxara/mods.json`: the list of the mods in their order, and of the archives (`List`)
//! - `nyxara/lock`: taken by the one command that may change something
//! - `rpf`: the new archives, which the loader gives the game instead of its own
//!
//! An archive has the changes of all mods in it, made in their order, so the last mod wins. With each change of the list
//! the archives it is about are built anew from the game's own.
//!
//! A command does all it should or nothing, even if the computer goes off in the middle (`change`). It builds the archives
//! first, next to their places. Then it notes in the list which ones it will replace, keeps the old ones aside and puts the
//! new ones in place. Only the new list makes this last. As long as the note is there, the next command undoes the change.

pub mod about;
mod loader;

pub use loader::{default_root, loader, no_loader, set_layer, Layer};

use about::About;
use nyxara_core::error::{bail, ensure, Context, Result};
use nyxara_core::rpf::Archive;
use nyxara_core::{Ctx, NoEntry};
use nyxara_engine::pack::{self, form_of};
use nyxara_engine::package;
use nyxara_formats::{back, ttpf};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, OpenOptions, TryLockError};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const FOLDER: &str = "nyxara";
const LIST: &str = "mods.json";
const PACKAGES: &str = "packages";
const ARCHIVES: &str = "rpf";
/// Behind the name of a mod's folder while a new version of it is installed. No name of a mod has this letter.
const NEW: &str = "~new";
const OLD: &str = "~old";

/// Does something with a file or folder that another program may have open, such as a virus scanner, which looks at
/// everything that is new. Windows refuses it then, so it is tried for some seconds.
pub fn patient<T>(mut action: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    const SHARING_VIOLATION: i32 = 32;
    let end = Instant::now() + Duration::from_secs(3);
    loop {
        let result = action();
        let refused = result.as_ref().is_err_and(|error| error.kind() == std::io::ErrorKind::PermissionDenied || error.raw_os_error() == Some(SHARING_VIOLATION));
        if !refused || Instant::now() > end {
            return result;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn read_json(file: &Path) -> Result<Value> {
    let text = back::read_text(file)?;
    serde_json::from_str(&text).with_context(|| format!("{} is not right JSON", file.display()))
}

/// Writes a file so that it is never there in part.
fn write_json(file: &Path, value: &Value) -> Result<()> {
    let mut draft = file.as_os_str().to_owned();
    draft.push(pack::DRAFT);
    let write = || {
        std::fs::create_dir_all(file.parent().unwrap_or(file))?;
        std::fs::write(&draft, format!("{value:#}\n"))?;
        patient(|| std::fs::rename(&draft, file))
    };
    write().inspect_err(|_| drop(std::fs::remove_file(&draft))).with_context(|| format!("writing {}", file.display()))
}

/// The version of the game, from the file that says what it is for Windows.
pub fn game_build(game: &Path) -> Result<String> {
    let file = game.join("appxmanifest.xml");
    let text = back::read_text(&file)?;
    let version = || {
        let document = roxmltree::Document::parse(&text)?;
        let identity = document.root_element().children().find(|node| node.tag_name().name() == "Identity").context("it has no Identity")?;
        Ok::<_, nyxara_core::error::Error>(identity.attribute("Version").context("its Identity has no Version")?.to_string())
    };
    version().with_context(|| format!("looking for the version of the game in {}", file.display()))
}

/// The endings of the files that the plugins make.
pub fn plugin_endings(ctx: &Ctx) -> Vec<&str> {
    ctx.plugins.iter().map(|plugin| &plugin.ext[..]).collect()
}

fn has(list: &[String], path: &str) -> bool {
    list.iter().any(|one| one.eq_ignore_ascii_case(path))
}

/// Whether the game has a file with this path.
fn in_game(ctx: &Ctx, game: &Path, path: &str) -> Result<bool> {
    if ttpf::split(path).is_some() {
        return Ok(false);
    }
    match ctx.open(&format!("{}/{path}", game.display())) {
        Ok((_, entry)) => Ok(entry.is_some()),
        Err(error) if error.is::<NoEntry>() => Ok(false),
        Err(error) => Err(error.context(format!("looking for {path} in the game"))),
    }
}

/// The archives and stores of the game that a mod changes, in small letters.
fn archives_of(game: &Path, about: &About) -> BTreeSet<String> {
    about.files().filter_map(|file| pack::cut(game, file)).map(|(archive, _)| archive.to_ascii_lowercase()).collect()
}

/// The right to change a mods folder, which only one command has at a time. If no mod is installed in the end, nothing
/// stays of what was made for them.
struct Held {
    root: PathBuf,
    /// The folder was not there before.
    new: bool,
    _lock: File,
}

impl Held {
    fn new(root: &Path) -> Result<Held> {
        loader::modernize(root);
        let new = !root.exists();
        let file = root.join(FOLDER).join("lock");
        let open = || {
            std::fs::create_dir_all(root.join(FOLDER))?;
            OpenOptions::new().write(true).create(true).truncate(false).open(&file)
        };
        let lock = open().with_context(|| format!("opening {}", file.display()))?;
        match lock.try_lock() {
            Ok(()) => Ok(Held { root: root.to_path_buf(), new, _lock: lock }),
            Err(TryLockError::WouldBlock) => bail!("something else is changing the mods in {} right now: try again when it is done", root.display()),
            Err(TryLockError::Error(error)) => Err(error).with_context(|| format!("taking {}", file.display())),
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let folder = self.root.join(FOLDER);
        if folder.join(LIST).exists() {
            return;
        }
        let _ = std::fs::remove_file(folder.join("lock"));
        // only those that are empty go
        let mut folders = vec![folder.join(PACKAGES), folder, self.root.join(ARCHIVES)];
        folders.extend(self.new.then(|| self.root.clone()));
        for folder in folders {
            let _ = std::fs::remove_dir(folder);
        }
    }
}

/// What is installed.
#[derive(Default)]
struct List {
    root: PathBuf,
    /// From the first, whose changes count least, to the last.
    mods: Vec<About>,
    /// The archives and stores that were built, by their paths in the game.
    built: Vec<String>,
    /// The version of the game that they were built from.
    version: String,
    /// The mods' files that replace a file of the game, but would pass for a form by their names: the game has files like
    /// `w_fog.xml` itself.
    whole: Vec<String>,
    /// The endings of the game's types of files.
    types: Vec<String>,
    /// What a change is about to replace or remove, and whether it was there before. Only in the file while there is one.
    undo: Vec<(String, bool)>,
}

impl List {
    fn read(root: &Path) -> Result<List> {
        loader::modernize(root);
        let file = root.join(FOLDER).join(LIST);
        if !file.is_file() {
            return Ok(List { root: root.to_path_buf(), ..List::default() });
        }
        let saved = read_json(&file)?;
        // to take it for an empty list would mean to remove all mods
        let mods = saved["mods"].as_array().with_context(|| format!("{} has no list of mods in it, so it is damaged. Nothing was changed", file.display()))?;
        let texts = |key: &str| saved[key].as_array().into_iter().flatten().filter_map(|text| text.as_str().map(str::to_string)).collect();
        let undo = |step: &Value| Some((step[0].as_str()?.to_string(), step[1].as_bool()?));
        Ok(List {
            root: root.to_path_buf(),
            mods: mods.iter().cloned().map(About).collect(),
            built: texts("deployed"),
            // an older version could put other files into the archives (`live`), so these have to be built again
            version: saved["built_for"].as_str().filter(|_| saved["live"].is_null()).unwrap_or_default().to_string(),
            whole: texts("entries"),
            types: texts("types"),
            undo: saved["undo"].as_array().into_iter().flatten().filter_map(undo).collect(),
        })
    }

    fn write(&self) -> Result<()> {
        let file = self.root.join(FOLDER).join(LIST);
        if self.mods.is_empty() && self.built.is_empty() && self.undo.is_empty() {
            return if file.exists() { patient(|| std::fs::remove_file(&file)).with_context(|| format!("removing {}", file.display())) } else { Ok(()) };
        }
        let mods: Vec<&Value> = self.mods.iter().map(|about| &about.0).collect();
        write_json(&file, &json!({ "mods": mods, "deployed": self.built, "built_for": self.version, "entries": self.whole, "types": self.types, "undo": self.undo }))
    }

    fn find(&self, name: &str) -> Option<usize> {
        self.mods.iter().position(|about| about.is(name))
    }

    fn installed(&self, name: &str) -> Result<usize> {
        self.find(name).with_context(|| format!("there is no installed mod called {name}"))
    }

    fn package(&self, name: &str) -> PathBuf {
        self.root.join(FOLDER).join(PACKAGES).join(name)
    }

    /// The folders of the mods, with others that may be left there.
    fn packages(&self) -> Vec<(String, PathBuf)> {
        let folders = std::fs::read_dir(self.root.join(FOLDER).join(PACKAGES)).into_iter().flatten().flatten();
        folders.map(|folder| (folder.file_name().to_string_lossy().into_owned(), folder.path())).collect()
    }

    /// Undoes a change that did not get to its end, and removes everything that is not in the list.
    fn clean(&mut self, tell: bool) -> Result<()> {
        let archives = self.root.join(ARCHIVES);
        let undo = std::mem::take(&mut self.undo);
        for (path, had) in &undo {
            pack::restore(&archives.join(path), *had).with_context(|| format!("bringing back {path} as it was before a change that did not get to its end"))?;
        }
        let mut removed = Vec::new();
        for (name, folder) in self.packages() {
            match name.strip_suffix(OLD) {
                // the change was undone, so the mod's folder is that of the version before
                Some(name) if !undo.is_empty() && self.find(name).is_some() => {
                    let place = self.package(name);
                    let exchange = || {
                        if place.exists() {
                            patient(|| std::fs::remove_dir_all(&place))?;
                        }
                        patient(|| std::fs::rename(&folder, &place))
                    };
                    exchange().with_context(|| format!("bringing back the files of {name}"))?;
                }
                _ if self.find(&name).is_some() => {}
                _ => removed.extend(patient(|| std::fs::remove_dir_all(&folder)).is_ok().then_some(folder)),
            }
        }
        if !undo.is_empty() {
            self.write()?;
            if tell {
                eprintln!("a change that did not get to its end was undone in: {}", undo.iter().map(|(path, _)| &path[..]).collect::<Vec<_>>().join(", "));
            }
        }
        let mut rests = if archives.is_dir() { pack::files_in(&archives)? } else { Vec::new() };
        rests.retain(|(path, _)| path.ends_with(pack::DRAFT) || path.ends_with(pack::ASIDE));
        for (_, file) in rests {
            if patient(|| std::fs::remove_file(&file)).is_ok() {
                let folders = file.ancestors().skip(1).take_while(|folder| *folder != archives);
                folders.map_while(|folder| std::fs::remove_dir(folder).ok()).for_each(drop);
                removed.push(file);
            }
        }
        for rest in removed.iter().filter(|_| tell) {
            eprintln!("{} was left from a change that did not get to its end, and is removed", rest.display());
        }
        Ok(())
    }

    /// Builds archives with all mods and puts them in place, so that only `write` is left to do. `touched` are the ones
    /// that a change is about, without it all are. The files of `fresh`, which is not installed yet, are in this folder.
    fn build(&mut self, ctx: &Ctx, game: &Path, touched: Option<BTreeSet<String>>, fresh: Option<(&str, &Path)>) -> Result<()> {
        let archives = self.root.join(ARCHIVES);
        let version = game_build(game)?;
        let usable = self.version == version && self.built.iter().all(|path| archives.join(path).is_file());
        let touched = touched.filter(|_| usable);
        let is_touched = |path: &str| touched.as_ref().is_none_or(|touched| touched.contains(&path.to_ascii_lowercase()));

        let endings = plugin_endings(ctx);
        let (mut files, mut whole) = (Vec::new(), Vec::new());
        for about in &self.mods {
            let folder = fresh.filter(|(name, _)| about.name() == *name).map_or_else(|| self.package(about.name()), |(_, folder)| folder.to_path_buf());
            for file in about.files() {
                if pack::cut(game, file).is_none_or(|(archive, _)| is_touched(archive)) {
                    files.push((file.to_string(), folder.join(file)));
                }
                if form_of(file, &endings).is_some() && !has(&whole, file) && in_game(ctx, game, file)? {
                    whole.push(file.to_string());
                }
            }
        }
        let drafts = if files.is_empty() { Vec::new() } else { pack::build(ctx, game, files, &archives)? };

        let others = std::mem::take(&mut self.built).into_iter().filter(|path| !drafts.iter().any(|draft| draft.path.eq_ignore_ascii_case(path)));
        let (unused, mut built): (Vec<String>, Vec<String>) = others.partition(|path| is_touched(path));
        let mut before = List::read(&self.root)?;
        let changed = drafts.iter().map(|draft| &draft.path).chain(&unused);
        before.undo = changed.map(|path| (path.clone(), archives.join(path).is_file())).collect();
        before.write()?;

        built.extend(pack::put(ctx, drafts)?);
        for path in unused {
            let file = archives.join(&path);
            if let Err(error) = if file.is_file() { patient(|| std::fs::rename(&file, pack::aside(&file))) } else { Ok(()) } {
                eprintln!("warning: no mod needs {} any more, but it cannot be removed now ({error}). The next change of the mods tries it again", file.display());
                built.push(path);
            }
        }
        built.sort_by_key(|path| path.to_ascii_lowercase());
        let types = (0..=u8::MAX).filter_map(|ty| ctx.exe.ext(ty).map(str::to_string)).collect();
        (self.built, self.version, self.whole, self.types) = (built, version, whole, types);
        self.show_clashes(ctx);
        Ok(())
    }

    /// The files of the game that several mods change, each with the numbers of these mods and whether they do it with a
    /// form.
    fn clashes(&self, plugins: &[&str]) -> BTreeMap<String, Vec<(usize, bool)>> {
        let mut users: BTreeMap<String, Vec<(usize, bool)>> = BTreeMap::new();
        for (number, about) in self.mods.iter().enumerate() {
            for file in about.files() {
                let form = form_of(file, plugins).filter(|_| !has(&self.whole, file));
                let (users, user) = (users.entry(form.unwrap_or(file).to_ascii_lowercase()).or_default(), (number, form.is_some()));
                if !users.contains(&user) {
                    users.push(user);
                }
            }
        }
        // a file can also be named without the ending of its type
        let short = |path: &str| path.rsplit_once('.').filter(|(_, ending)| self.types.iter().any(|ty| ty == ending)).map(|(stem, _)| stem.to_string());
        let named_twice: Vec<(String, String)> = users.keys().filter_map(|path| Some((short(path)?, path.clone()))).collect();
        for (short, path) in named_twice {
            if let Some(more) = users.remove(&short) {
                let users = users.entry(path).or_default();
                users.extend(more);
                users.sort_by_key(|(number, _)| *number);
            }
        }
        users.retain(|_, users| users.iter().any(|(number, _)| *number != users[0].0));
        users
    }

    fn show_clashes(&self, ctx: &Ctx) {
        for (path, users) in self.clashes(&plugin_endings(ctx)) {
            let users: Vec<(&str, bool)> = users.into_iter().map(|(number, form)| (self.mods[number].name(), form)).collect();
            let (result, names) = (outcome(&users), names(&users));
            if ctx.json {
                println!("{}", json!({ "conflict": path, "mods": names, "wins": names.last(), "outcome": result }));
            } else {
                eprintln!("{path} is changed by {}: {result}", names.join(", "));
            }
        }
    }
}

/// The names of these mods, each once.
fn names<'a>(users: &[(&'a str, bool)]) -> Vec<&'a str> {
    let mut names: Vec<&str> = users.iter().map(|(name, _)| *name).collect();
    names.dedup();
    names
}

/// What a file has in it after these mods, each with whether it has a form of the file or a whole one.
fn outcome(users: &[(&str, bool)]) -> String {
    let Some(last_whole) = users.iter().rposition(|(_, form)| !form) else {
        let last = users.last().map_or("", |(name, _)| name);
        return format!("the changes of all are in it, and {last} wins where they change the same");
    };
    let mut result = format!("the file of {} is taken", users[last_whole].0);
    if last_whole > 0 {
        result += ", so the changes before it are gone";
    }
    let later = names(&users[last_whole + 1..]);
    if !later.is_empty() {
        result += &format!(", with the changes of {}", later.join(", "));
    }
    result
}

/// Changes what is installed: all that `work` does, or nothing if it fails.
fn change(root: &Path, work: impl FnOnce(&mut List) -> Result<()>) -> Result<()> {
    let _held = Held::new(root)?;
    let mut list = List::read(root)?;
    list.clean(true)?;
    if let Some((_, folder)) = list.packages().into_iter().find(|(name, _)| name.ends_with(OLD)) {
        // if this change was undone, it would be taken for what was there before
        bail!("{} is left from an older change, and Windows does not let it be removed, perhaps because a file in it is open. Remove it, then try again", folder.display());
    }
    let done = work(&mut list);
    // what is in the file now decides: with a note in it the change is undone, else what was put aside goes
    let cleaned = List::read(root).and_then(|mut list| list.clean(false));
    match (done, cleaned) {
        (Err(error), Err(second)) => Err(error.context(format!("this went wrong, and it could not be undone yet ({second:#}). The next change of the mods tries that again"))),
        (done, cleaned) => done.and(cleaned),
    }
}

/// Installs the mod in `folder`, or replaces an older version of it.
pub fn install(ctx: &Ctx, game: &Path, root: &Path, folder: &Path, force: bool) -> Result<()> {
    let mut about = About::read(folder)?;
    let name = about.name().to_string();
    let version = game_build(game)?;
    ensure!(force || about.build() == version, "{name} is for version {} of the game, and this is {version}. With --force it is installed anyway", about.build());
    let (useful, lost): (Vec<&str>, Vec<&str>) = about.files().partition(|file| pack::cut(game, file).is_some());
    let lost = lost.into_iter().map(|file| pack::nowhere(&folder.join(file)));
    for warning in pack::files_of(folder)?.1.into_iter().chain(lost) {
        eprintln!("warning: {warning}");
    }
    ensure!(!useful.is_empty(), "{name} has no file in a folder that is called like an archive or a texture store of the game, so there is nothing to install");
    about.0["files"] = json!(useful);

    change(root, |list| {
        let mut touched = archives_of(game, &about);
        let number = match list.find(&name) {
            Some(number) => {
                let other = list.mods[number].name();
                ensure!(other == name, "{other} is installed, and Windows takes {name} for the same folder. Call it {other} to replace that one, or something else");
                touched.extend(archives_of(game, &list.mods[number]));
                list.mods[number] = about.clone();
                number
            }
            None => {
                let number = about.place().map_or(list.mods.len(), |place| place.min(list.mods.len()));
                list.mods.insert(number, about.clone());
                number
            }
        };
        let place = list.package(&name);
        let [new, old] = [NEW, OLD].map(|ending| list.package(&(name.clone() + ending)));
        for file in about.files() {
            let copy = new.join(file);
            let made = std::fs::create_dir_all(copy.parent().unwrap_or(&new)).and_then(|_| std::fs::copy(folder.join(file), &copy));
            made.with_context(|| format!("copying {file} into the mods folder"))?;
        }
        write_json(&new.join(about::FILE), &about.0)?;
        // messages should name the files that the player knows, so they are taken from where the mod comes from
        list.build(ctx, game, Some(touched), Some((&name, folder))).with_context(|| format!("{name} could not be put into the archives, so nothing was changed"))?;
        let swap = || {
            if place.exists() {
                patient(|| std::fs::rename(&place, &old))?;
            }
            patient(|| std::fs::rename(&new, &place))
        };
        swap().with_context(|| format!("replacing {}", place.display()))?;
        list.write()?;
        println!("{name} is installed, as number {} of {}", number + 1, list.mods.len());
        Ok(())
    })?;
    if let Some(warning) = no_loader(root) {
        eprintln!("warning: {warning}");
    }
    Ok(())
}

pub fn uninstall(ctx: &Ctx, game: &Path, root: &Path, name: &str) -> Result<()> {
    change(root, |list| {
        let about = list.mods.remove(list.installed(name)?);
        let name = about.name();
        list.build(ctx, game, Some(archives_of(game, &about)), None).with_context(|| format!("the archives could not be built without {name}, so it stays installed"))?;
        list.write()?;
        println!("{name} is no longer installed");
        Ok(())
    })
}

/// Gives a mod another place in the order, counted from 1.
pub fn order(ctx: &Ctx, game: &Path, root: &Path, name: &str, place: usize) -> Result<()> {
    change(root, |list| {
        let number = list.installed(name)?;
        ensure!((1..=list.mods.len()).contains(&place), "there is no place {place}, only 1 to {}", list.mods.len());
        let touched = archives_of(game, &list.mods[number]);
        let about = list.mods.remove(number);
        list.mods.insert(place - 1, about);
        list.build(ctx, game, Some(touched), None)?;
        list.write()
    })
}

/// Builds all archives again, which is needed after an update of the game.
pub fn redeploy(ctx: &Ctx, game: &Path, root: &Path) -> Result<()> {
    let version = game_build(game)?;
    change(root, |list| {
        for about in list.mods.iter().filter(|about| about.build() != version) {
            eprintln!("warning: {} was made for version {} of the game, so look whether it still does what it should", about.name(), about.build());
        }
        list.build(ctx, game, None, None)?;
        list.write()
    })
}

/// Shows the installed mods, and with the game's folder whether they fit its version.
pub fn list(ctx: &Ctx, root: &Path, game: Option<&Path>) -> Result<()> {
    let mut list = List::read(root)?;
    if root.join(FOLDER).is_dir() {
        match Held::new(root) {
            Ok(_held) => {
                list = List::read(root)?;
                list.clean(true)?;
            }
            Err(error) => eprintln!("this is how it was before, for {error:#}"),
        }
    }
    let version = game.map(game_build).transpose()?;
    if let Some(version) = version.filter(|version| !list.built.is_empty() && *version != list.version) {
        eprintln!("warning: the archives of the mods are for version {} of the game, and it is {version} now. `Nyxara.exe --engine mod redeploy` builds them again", list.version);
    }
    for (number, about) in list.mods.iter().enumerate() {
        let (place, files) = (number + 1, about.files().count());
        if ctx.json {
            println!("{}", json!({ "order": place, "name": about.name(), "version": about.version(), "build": about.build(), "files": files }));
        } else {
            println!("{place:3}  {} {}, {files} files, for version {} of the game", about.name(), about.version(), about.build());
        }
    }
    if list.mods.is_empty() && !ctx.json {
        println!("there are no mods in {}", root.display());
    }
    list.show_clashes(ctx);
    Ok(())
}

/// Files that Windows and macOS put into folders by themselves.
const LITTER: [&str; 3] = ["thumbs.db", "desktop.ini", ".ds_store"];

/// Makes the folder a mod: writes what `about` says into it, with a list of the files that go into the game.
pub fn init(folder: &Path, about: Value, game: Option<&Path>) -> Result<()> {
    let mut about = About(about);
    let mut listed = Vec::new();
    for (path, file) in pack::files_in(folder)?.into_iter().filter(|(path, _)| path != about::FILE) {
        let name = path.rsplit('/').next().unwrap_or(&path);
        if LITTER.iter().any(|litter| litter.eq_ignore_ascii_case(name)) {
            eprintln!("warning: {} is left out, because it does not belong to the mod", file.display());
        } else if game.map_or_else(|| path.contains('/'), |game| pack::cut(game, &path).is_some()) {
            listed.push(path);
        } else {
            eprintln!("warning: {}", pack::nowhere(&file));
        }
    }
    let count = listed.len();
    ensure!(count > 0, "there are no files for the game in {}", folder.display());
    about.0["files"] = json!(listed);
    about.check(folder)?;
    let file = folder.join(about::FILE);
    write_json(&file, &about.0)?;
    println!("{} lists {count} files", file.display());
    Ok(())
}

/// What an update of the game means for the installed mods.
pub fn affected(ctx: &Ctx, root: &Path, diff: &package::Diff) -> Result<Vec<String>> {
    let lines = hit(&List::read(root)?.mods, diff, &plugin_endings(ctx));
    lines.iter().for_each(|line| eprintln!("{line}"));
    Ok(lines)
}

fn hit(mods: &[About], diff: &package::Diff, plugins: &[&str]) -> Vec<String> {
    let changed = diff.changed.iter().map(|(old, _)| (old.path.to_ascii_lowercase(), "changed"));
    let removed = diff.removed.iter().map(|old| (old.path.to_ascii_lowercase(), "removed"));
    let updated: BTreeMap<String, &str> = changed.chain(removed).collect();
    let mut lines = Vec::new();
    for about in mods {
        for file in about.files() {
            // the game has files with the endings of forms as well
            let found = [Some(file), form_of(file, plugins)].into_iter().flatten().find_map(|path| Some((path, updated.get(&path.to_ascii_lowercase())?)));
            let line = found.map(|(path, what)| format!("{}: the update {what} {path}, so look at the mod with `Nyxara.exe --engine mod check` before `Nyxara.exe --engine mod redeploy`", about.name()));
            lines.extend(line.filter(|line| !lines.contains(line)));
        }
    }
    lines
}

/// Shows which files of the new archives the game has read so far. The loader writes that down, as lines of the form
/// `read <archive> 0x<from> +0x<length>`.
pub fn reads(ctx: &Ctx, game: &Path, root: &Path) -> Result<()> {
    let log = root.join("nyxara_mods.log");
    let text = std::fs::read_to_string(&log).with_context(|| format!("reading {}", log.display()))?;
    let mut reads: BTreeMap<&str, Vec<Range<u64>>> = BTreeMap::new();
    for (path, range) in text.lines().filter_map(read_line) {
        reads.entry(path).or_default().push(range);
    }
    ensure!(!reads.is_empty(), "{} says nothing about new archives: the game has read none, or the loader is too old", log.display());
    for (path, ranges) in reads {
        let file = Path::new(path);
        let place = file.strip_prefix(root.join(ARCHIVES)).unwrap_or(file).to_string_lossy().replace('\\', "/");
        if place.to_ascii_lowercase().ends_with(".ttpf") {
            println!("{place}: read {} times. Which textures these were is not known", ranges.len());
            continue;
        }
        let own = Archive::open(&ctx.exe, &game.join(&place)).ok();
        let mut found = Vec::new();
        find_reads(ctx, &Archive::open(&ctx.exe, file)?, own.as_ref(), &ranges, &mut found)?;
        let changed: Vec<&String> = found.iter().filter(|(_, changed)| *changed).map(|(path, _)| path).collect();
        println!("{place}: read {} times, {} files, of which mods changed {}", ranges.len(), found.len(), changed.len());
        changed.iter().for_each(|path| println!("  {path}"));
    }
    Ok(())
}

fn read_line(line: &str) -> Option<(&str, Range<u64>)> {
    let number = |text: &str| u64::from_str_radix(text.trim_start_matches("0x").trim_start_matches("0X"), 16).ok();
    let (rest, length) = line.strip_prefix("read ")?.rsplit_once(" +")?;
    let (path, start) = rest.rsplit_once(' ')?;
    let start = number(start)?;
    Some((path, start..start.checked_add(number(length)?)?))
}

/// The files of `archive` and those in it that lie in these ranges of the file on disk, and whether they are other ones
/// than in `own`, the game's archive.
fn find_reads(ctx: &Ctx, archive: &Archive, own: Option<&Archive>, ranges: &[Range<u64>], found: &mut Vec<(String, bool)>) -> Result<()> {
    for entry in &archive.entries {
        let start = archive.start + entry.at;
        if !ranges.iter().any(|range| range.start < start + entry.stored && start < range.end) {
            continue;
        }
        let (name, same) = (ctx.name(entry), own.and_then(|own| Some((own, own.entries.iter().find(|same| (same.name, same.kind) == (entry.name, entry.kind))?))));
        if archive.is_archive(entry) {
            let own = same.and_then(|(own, same)| own.nested(&ctx.exe, same, &name).ok());
            find_reads(ctx, &archive.nested(&ctx.exe, entry, &name)?, own.as_ref(), ranges, found)?;
        } else {
            let changed = same.is_none_or(|(_, same)| (same.size, same.digest) != (entry.size, entry.digest));
            found.push((format!("{}/{name}", archive.label), changed));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
